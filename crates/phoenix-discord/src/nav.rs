use std::collections::HashMap;

use base64::Engine;
use phoenix_api::{
    Cache, RestClient,
    gateway::{GatewayEvent, Ready},
    models::{self as api, ChannelType, RelationshipType},
};
use phoenix_api::rest::settings::read_varint;
use reqwest::Method;
use serde_json::{Value, json};

use super::convert::{self, id, sf};
use phoenix_backend::backend::AppEvent;
use phoenix_backend::backend::BackendError;
use phoenix_model::Id;
use phoenix_model::ImageRef;
use phoenix_backend::types::home::ChannelExtra;
use phoenix_backend::types::home::GuildFolder;
use phoenix_backend::types::home::InviteKind;
use phoenix_backend::types::home::InvitePreview;
use phoenix_backend::types::home::NavEvent;
use phoenix_backend::types::home::NavReply;
use phoenix_backend::types::home::NavRequest;
use phoenix_backend::types::home::RelAction;
use phoenix_backend::types::home::Relationship;
use phoenix_backend::types::home::RelationshipKind;

fn rel_kind(k: RelationshipType) -> Option<RelationshipKind> {
    Some(match k {
        RelationshipType::Friend => RelationshipKind::Friend,
        RelationshipType::Blocked => RelationshipKind::Blocked,
        RelationshipType::IncomingRequest => RelationshipKind::Incoming,
        RelationshipType::OutgoingRequest => RelationshipKind::Outgoing,
        _ => return None,
    })
}

fn relationship(r: &api::Relationship) -> Option<Relationship> {
    let kind = match rel_kind(r.kind) {
        Some(k) => k,
        None if r.user_ignored => RelationshipKind::None,
        None => return None,
    };
    Some(Relationship {
        user: id(r.user.as_ref().map(|u| u.id).or(r.user_id).unwrap_or(r.id)),
        kind,
        nickname: r.nickname.clone().filter(|n| !n.is_empty()).map(Into::into),
        since: r.since.as_deref().and_then(crate::presence_parse::iso_to_unix),
        ignored: r.user_ignored,
        spam: r.is_spam_request,
        note: r.note.clone().filter(|n| !n.is_empty()).map(Into::into),
    })
}

pub fn fields(b: &[u8]) -> Vec<(u64, u8, &[u8], u64)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let Some(key) = read_varint(b, &mut i) else { break };
        let (num, wt) = (key >> 3, (key & 7) as u8);
        match wt {
            0 => {
                let Some(v) = read_varint(b, &mut i) else { break };
                out.push((num, wt, &b[0..0], v));
            }
            1 => {
                let Some(s) = b.get(i..i + 8) else { break };
                i += 8;
                out.push((num, wt, s, u64::from_le_bytes(s.try_into().unwrap_or_default())));
            }
            2 => {
                let Some(len) = read_varint(b, &mut i) else { break };
                let Some(s) = usize::try_from(len).ok().and_then(|n| b.get(i..i.checked_add(n)?)) else { break };
                i += s.len();
                out.push((num, wt, s, 0));
            }
            5 => {
                let Some(s) = b.get(i..i + 4) else { break };
                i += 4;
                out.push((num, wt, s, u64::from(u32::from_le_bytes(s.try_into().unwrap_or_default()))));
            }
            _ => break,
        }
    }
    out
}

const SOUNDBOARD_NEW_SOUNDS_BADGE: u64 = 870;
const NEW_SOUNDS_SINCE_MS: u64 = 1_793_491_200_000;

pub fn sounds_dismissed(proto: &[u8]) -> HashMap<u64, u64> {
    let mut out = HashMap::new();
    for (n, w, guilds, _) in fields(proto) {
        if n != 3 || w != 2 {
            continue;
        }
        for (n, w, entry, _) in fields(guilds) {
            if n != 1 || w != 2 {
                continue;
            }
            let ef = fields(entry);
            let Some(g) = ef.iter().find(|f| f.0 == 1).map(|f| f.3) else { continue };
            let Some(gs) = ef.iter().find(|f| f.0 == 2 && f.1 == 2).map(|f| f.2) else { continue };
            for (n, w, st, _) in fields(gs) {
                if n != 12 || w != 2 {
                    continue;
                }
                let sf = fields(st);
                if sf.iter().find(|f| f.0 == 1).map(|f| f.3) != Some(SOUNDBOARD_NEW_SOUNDS_BADGE) {
                    continue;
                }
                let Some(v) = sf.iter().find(|f| f.0 == 2 && f.1 == 2).map(|f| f.2) else { continue };
                if let Some(o) = fields(v).iter().find(|f| f.0 == 4 && f.1 == 0).map(|f| f.3).filter(|o| *o != 0) {
                    out.insert(g, o);
                }
            }
        }
    }
    out
}

pub fn quest_onboarding_dismissed(proto: &[u8]) -> bool {
    let Some(uc) = fields(proto).into_iter().find(|f| f.0 == 4 && f.1 == 2).map(|f| f.2) else { return false };
    let contents = fields(uc).into_iter().find(|f| f.0 == 1 && f.1 == 2).map(|f| f.2).unwrap_or_default();
    phoenix_backend::rest::quests::dismissed(contents, phoenix_backend::rest::quests::QUEST_HOME_ENTRYPOINT_ONBOARDING)
}

pub fn sounds_seen(cache: &Cache, proto: &[u8]) -> Vec<(Id, u64)> {
    let dismissed = sounds_dismissed(proto);
    let since = phoenix_backend::types::inbox::snowflake_from_ms(NEW_SOUNDS_SINCE_MS);
    cache
        .guilds()
        .iter()
        .filter_map(|g| {
            let at = g.joined_at.as_deref()?;
            let ms = chrono::DateTime::parse_from_rfc3339(at).ok()?.timestamp_millis().max(0) as u64;
            let joined = phoenix_backend::types::inbox::snowflake_from_ms(ms);
            Some((id(g.id), since.max(joined).max(dismissed.get(&g.id.0).copied().unwrap_or(0))))
        })
        .collect()
}

fn wrapped_u64(b: &[u8]) -> Option<u64> {
    fields(b).into_iter().find(|f| f.0 == 1).map(|f| f.3)
}

fn wrapped_str(b: &[u8]) -> Option<String> {
    fields(b).into_iter().find(|f| f.0 == 1 && f.1 == 2).map(|f| String::from_utf8_lossy(f.2).into_owned())
}

pub fn folders_from_proto(b64: &str) -> Vec<GuildFolder> {
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64.trim()) else { return Vec::new() };
    let mut out = Vec::new();
    for (num, wt, payload, _) in fields(&bytes) {
        if num != 14 || wt != 2 {
            continue;
        }
        for (n, w, p, _) in fields(payload) {
            if n != 1 || w != 2 {
                continue;
            }
            let mut f = GuildFolder::default();
            for (fnum, fw, fp, fs) in fields(p) {
                match fnum {
                    1 if fw == 2 => {
                        f.guilds.extend(fp.as_chunks::<8>().0.iter().map(|c| Id(u64::from_le_bytes(*c))))
                    }
                    1 if fw == 1 => f.guilds.push(Id(fs)),
                    2 => f.id = wrapped_u64(fp).filter(|v| *v != 0),
                    3 => f.name = wrapped_str(fp).filter(|s| !s.is_empty()).map(Into::into),
                    4 => f.color = wrapped_u64(fp).map(|c| c as u32),
                    _ => {}
                }
            }
            if !f.guilds.is_empty() {
                out.push(f);
            }
        }
    }
    out
}

fn snowflake(v: &Value) -> Option<u64> {
    match v {
        Value::String(s) => s.parse().ok(),
        Value::Number(n) => n.as_u64(),
        _ => None,
    }
}

pub fn folders_from_json(v: Option<&Value>) -> Vec<GuildFolder> {
    let Some(Value::Array(fs)) = v.and_then(|v| v.get("guild_folders")) else { return Vec::new() };
    fs.iter()
        .map(|f| GuildFolder {
            id: f.get("id").and_then(snowflake).filter(|v| *v != 0),
            name: f.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).map(|s| s.to_owned().into()),
            color: f.get("color").and_then(Value::as_u64).map(|c| c as u32),
            guilds: f.get("guild_ids").and_then(Value::as_array).into_iter().flatten().filter_map(snowflake).map(Id).collect(),
        })
        .filter(|f| !f.guilds.is_empty())
        .collect()
}

pub(super) fn thread_member_mute(c: &api::Channel) -> (bool, Option<i64>) {
    let Some(m) = c.member.as_ref() else { return (false, None) };
    let end = m.get("mute_config").and_then(|c| c.get("end_time")).and_then(Value::as_str);
    let end = end.and_then(|e| chrono::DateTime::parse_from_rfc3339(e).ok()).map(|t| t.timestamp_millis());
    if !m.get("muted").and_then(Value::as_bool).unwrap_or(false) {
        return (false, end);
    }
    (end.is_none_or(|t| t > chrono::Utc::now().timestamp_millis()), end)
}

fn thread_member_muted(c: &api::Channel) -> bool {
    thread_member_mute(c).0
}

fn joined(cache: &Cache, c: &api::Channel) -> bool {
    c.member.is_some() || cache.channel(c.id).is_some_and(|x| x.member.is_some())
}

fn thread_event(cache: &Cache, c: &api::Channel) -> Option<NavEvent> {
    let t = thread(c)?;
    Some(if joined(cache, c) { NavEvent::ThreadUpsert(t) } else { NavEvent::ThreadActive(t) })
}

fn thread(c: &api::Channel) -> Option<phoenix_model::Channel> {
    if !c.kind.is_thread() || c.thread_metadata.as_ref().is_some_and(|m| m.archived) {
        return None;
    }
    Some(phoenix_model::Channel {
        id: id(c.id),
        guild: c.guild_id.map(id),
        parent: c.parent_id.map(id),
        name: c.display_name().into(),
        topic: None,
        kind: phoenix_model::ChannelKind::Text,
        position: 0,
        unread: false,
        muted: thread_member_muted(c),
        mentions: 0,
        voice_users: Vec::new(),
    })
}

pub fn is_everyone_denied(
    kind: ChannelType,
    everyone_base: api::Permissions,
    everyone_ow: Option<&api::PermissionOverwrite>,
) -> bool {
    if kind.is_voice() {
        let mut p = everyone_base;
        if let Some(o) = everyone_ow {
            p = (p - o.deny) | o.allow;
        }
        if !p.contains(api::Permissions::CONNECT) {
            return true;
        }
    }
    everyone_ow.is_some_and(|o| o.deny.contains(api::Permissions::VIEW_CHANNEL))
}

const HAS_ONLY_SYSTEM_MESSAGES: u64 = 1 << 23;
const SPOILER_CHANNEL: u64 = 1 << 21;

fn extra(cache: &Cache, c: &api::Channel) -> ChannelExtra {
    let everyone_denied = |ch: &api::Channel| {
        ch.guild_id.is_some_and(|g| {
            let ow = ch.permission_overwrites.iter().find(|o| o.id == g);
            let base = cache
                .guild(g)
                .and_then(|gd| gd.roles.iter().find(|r| r.id == g).map(|r| r.permissions))
                .unwrap_or_default();
            is_everyone_denied(ch.kind, base, ow)
        })
    };
    let group = c.kind == ChannelType::GroupDm;
    let perms = cache.permissions_in(c.id);
    let locked_thread = c.kind.is_thread() && c.thread_metadata.as_ref().is_some_and(|m| m.locked);
    let send_bit = if c.kind.is_thread() { api::Permissions::SEND_MESSAGES_IN_THREADS } else { api::Permissions::SEND_MESSAGES };
    ChannelExtra {
        slowmode: c.rate_limit_per_user.unwrap_or(0),
        bypass_slowmode: perms.contains(api::Permissions::BYPASS_SLOWMODE),
        send_blocked: c.guild_id.is_some()
            && !perms.is_empty()
            && (!perms.contains(send_bit) || (locked_thread && !perms.contains(api::Permissions::MANAGE_THREADS))),
        attach_blocked: c.guild_id.is_some() && !perms.is_empty() && !perms.contains(api::Permissions::ATTACH_FILES),
        react_blocked: c.guild_id.is_some() && !perms.is_empty() && !perms.contains(api::Permissions::ADD_REACTIONS),
        thread_archived: c.thread_metadata.as_ref().is_some_and(|m| m.archived),
        thread_locked: locked_thread,
        can_manage_threads: perms.contains(api::Permissions::MANAGE_THREADS),
        connect_denied: c.kind.is_voice() && !perms.is_empty() && !perms.contains(api::Permissions::CONNECT),
        media: c.kind == api::ChannelType::GuildMedia,
        only_system: c.flags & HAS_ONLY_SYSTEM_MESSAGES != 0,
        spoiler: c.flags & SPOILER_CHANNEL != 0,
        nsfw: c.nsfw,
        locked: everyone_denied(c),
        group_icon: c
            .icon
            .as_ref()
            .filter(|_| group)
            .map(|h| ImageRef::Url(format!("{}/channel-icons/{}/{h}.png?size=64", api::CDN_BASE, c.id).into())),
        recipients: if c.kind.is_private() { c.recipient_user_ids().len() } else { 0 },
        group_name: group.then(|| group_name(cache, c)).flatten(),
        group_named: group && c.name.as_deref().is_some_and(|n| !n.is_empty()),
        members: if group { c.recipient_user_ids().into_iter().map(id).collect() } else { Vec::new() },
        owner: c.owner_id.filter(|_| group || c.kind.is_thread()).map(id),
    }
}

fn recent_of(m: &api::Message) -> phoenix_model::thread_recent::Recent {
    let name = m.member.as_ref().and_then(|mb| mb.nick.as_deref()).filter(|n| !n.is_empty()).unwrap_or(m.author.display_name());
    phoenix_model::thread_recent::Recent {
        author: id(m.author.id),
        name: convert::collapse_ws(name).into(),
        avatar: convert::user(&m.author).avatar,
        content: m.content.clone().into(),
        ts: (m.id.timestamp_ms() / 1000) as i64,
    }
}

fn guild_extras(cache: &Cache, g: api::Snowflake) -> Vec<(Id, ChannelExtra)> {
    cache.guild_channels(g).iter().map(|c| (id(c.id), extra(cache, c))).collect()
}

fn group_name(cache: &Cache, c: &api::Channel) -> Option<gpui::SharedString> {
    if c.name.as_deref().is_some_and(|n| !n.is_empty()) {
        return None;
    }
    let names: Vec<String> = c
        .recipient_user_ids()
        .into_iter()
        .filter_map(|u| {
            let nick = cache.relationship(u).and_then(|r| r.nickname.clone()).filter(|n| !n.is_empty());
            nick.or_else(|| c.recipients.iter().find(|r| r.id == u).map(|r| r.display_name().to_owned()))
                .or_else(|| cache.user(u).map(|r| r.display_name().to_owned()))
        })
        .collect();
    (!names.is_empty()).then(|| names.join(", ").into())
}

pub fn snapshot(cache: &Cache, ready: &Ready) -> Vec<AppEvent> {
    let relationships = ready.relationships.iter().filter_map(relationship).collect();
    let mut folders = ready.user_settings_proto.as_deref().map(folders_from_proto).unwrap_or_default();
    if folders.is_empty() {
        folders = folders_from_json(ready.user_settings.as_ref());
    }
    let mut threads = Vec::new();
    let mut active = Vec::new();
    let mut extras = Vec::new();
    let mutes = convert::parse_mutes(ready.user_guild_settings.as_ref());
    for g in cache.guilds() {
        for c in cache.guild_channels(g.id) {
            if let Some(mut t) = thread(&c) {
                if joined(cache, &c) {
                    t.muted |= mutes.channels.contains(&c.id.0);
                    threads.push(t);
                } else {
                    active.push(AppEvent::Nav(NavEvent::ThreadActive(t)));
                }
            }
        }
        extras.extend(guild_extras(cache, g.id));
    }
    let banners = cache.guilds().iter().map(|g| (id(g.id), g.properties.banner.clone())).collect();
    extras.extend(cache.private_channels().iter().map(|c| (id(c.id), extra(cache, c))));
    let message_requests = cache.private_channels().iter().filter(|c| c.is_message_request && !c.is_spam).map(|c| id(c.id)).collect();
    let spam_requests = cache.private_channels().iter().filter(|c| c.is_spam).map(|c| id(c.id)).collect();
    let proto = ready.user_settings_proto.as_deref().and_then(|b| base64::engine::general_purpose::STANDARD.decode(b.trim()).ok()).unwrap_or_default();
    let games = api::GameRelationship::parse_all(ready.game_relationships.as_ref())
        .into_iter()
        .filter(|g| g.kind == RelationshipType::IncomingRequest)
        .map(|g| (id(g.id), g.application_id.map_or(Id(0), id)))
        .collect();
    let mut out = vec![
        AppEvent::Nav(NavEvent::Snapshot { relationships, folders, threads, extras, message_requests, spam_requests }),
        AppEvent::Nav(NavEvent::GameRequests(games)),
        AppEvent::Nav(NavEvent::Banners(banners)),
        AppEvent::Nav(NavEvent::SoundsSeen(sounds_seen(cache, &proto))),
        AppEvent::Nav(NavEvent::QuestOnboardingDismissed(quest_onboarding_dismissed(&proto))),
    ];
    out.extend(active);
    out
}

pub fn on_gateway(cache: &Cache, ev: &GatewayEvent) -> Vec<AppEvent> {
    let mut out = Vec::new();
    match ev {
        GatewayEvent::RelationshipAdd(r) => {
            if let Some(u) = &r.user {
                out.push(AppEvent::Users(vec![convert::user(u)]));
            }
            if let Some(r) = relationship(r) {
                out.push(AppEvent::Nav(NavEvent::RelationshipUpsert(r)));
            }
        }
        GatewayEvent::RelationshipRemove(r) => {
            out.push(AppEvent::Nav(NavEvent::RelationshipRemove(id(r.user_id.unwrap_or(r.id)))));
        }
        GatewayEvent::Unknown { name, data } if name == "RELATIONSHIP_UPDATE" => {
            if let Some(r) = data.get("id").and_then(Value::as_str).and_then(|x| x.parse().ok()).and_then(|u| cache.relationship(api::Snowflake(u)))
                && let Some(r) = relationship(&r)
            {
                out.push(AppEvent::Nav(NavEvent::RelationshipUpsert(r)));
            }
        }
        GatewayEvent::Unknown { name, data } if name == "GAME_RELATIONSHIP_ADD" || name == "GAME_RELATIONSHIP_REMOVE" => {
            if let (Some(user), app) = (data.get("id").and_then(snowflake), data.get("application_id").and_then(snowflake)) {
                let incoming = name == "GAME_RELATIONSHIP_ADD" && data.get("type").and_then(Value::as_u64) == Some(u64::from(RelationshipType::IncomingRequest.value()));
                out.push(AppEvent::Nav(NavEvent::GameRequest { user: Id(user), app: Id(app.unwrap_or(0)), incoming }));
            }
        }
        GatewayEvent::ThreadCreate(c) | GatewayEvent::ThreadUpdate(c) => {
            out.push(AppEvent::Nav(NavEvent::Extras(vec![(id(c.id), extra(cache, c))])));
            out.push(AppEvent::Nav(thread_event(cache, c).unwrap_or(NavEvent::ThreadDelete(id(c.id)))));
        }
        GatewayEvent::ThreadDelete(c) => out.push(AppEvent::Nav(NavEvent::ThreadDelete(id(c.id)))),
        GatewayEvent::Unknown { name, data } if name == "THREAD_MEMBER_UPDATE" || name == "THREAD_MEMBERS_UPDATE" => {
            if let Some(c) = data.get("id").and_then(snowflake).and_then(|t| cache.channel(api::Snowflake(t)))
                && let Some(ev) = thread_event(cache, &c)
            {
                if matches!(ev, NavEvent::ThreadActive(_)) {
                    out.push(AppEvent::Nav(NavEvent::ThreadDelete(id(c.id))));
                }
                out.push(AppEvent::Nav(ev));
            }
        }
        GatewayEvent::Unknown { name, data } if name == "USER_SETTINGS_PROTO_UPDATE" => {
            let s = data.get("settings");
            if s.and_then(|s| s.get("type")).and_then(Value::as_u64) == Some(2) {
                out.push(AppEvent::FrecencyChanged);
            }
            if s.and_then(|s| s.get("type")).and_then(Value::as_u64) == Some(1)
                && let Some(p) = s.and_then(|s| s.get("proto")).and_then(Value::as_str)
            {
                out.push(AppEvent::SettingsChanged);
                let f = folders_from_proto(p);
                if !f.is_empty() {
                    out.push(AppEvent::Nav(NavEvent::Folders(f)));
                }
                let bytes = base64::engine::general_purpose::STANDARD.decode(p.trim()).ok();
                let seen = bytes.as_deref().map(|b| sounds_seen(cache, b)).unwrap_or_default();
                if !seen.is_empty() {
                    out.push(AppEvent::Nav(NavEvent::SoundsSeen(seen)));
                }
                if let Some(b) = bytes.as_deref().filter(|b| fields(b).iter().any(|f| f.0 == 4)) {
                    out.push(AppEvent::Nav(NavEvent::QuestOnboardingDismissed(quest_onboarding_dismissed(b))));
                }
            }
        }
        GatewayEvent::MessageCreate(m) if cache.channel(m.channel_id).is_some_and(|c| c.kind.is_thread()) => {
            phoenix_model::thread_recent::set(id(m.channel_id), recent_of(m));
        }
        GatewayEvent::Unknown { name, data } if name == "THREAD_LIST_SYNC" => {
            for m in data.get("most_recent_messages").and_then(Value::as_array).into_iter().flatten() {
                if let Ok(m) = serde_json::from_value::<api::Message>(m.clone()) {
                    phoenix_model::thread_recent::set(id(m.channel_id), recent_of(&m));
                }
            }
            let joined: Vec<u64> =
                data.get("members").and_then(Value::as_array).into_iter().flatten().filter_map(|m| m.get("id").and_then(snowflake)).collect();
            for t in data.get("threads").and_then(Value::as_array).into_iter().flatten() {
                if let Ok(c) = serde_json::from_value::<api::Channel>(t.clone())
                    && let Some(t) = thread(&c)
                {
                    out.push(AppEvent::Nav(if joined.contains(&c.id.0) { NavEvent::ThreadUpsert(t) } else { NavEvent::ThreadActive(t) }));
                }
            }
        }
        GatewayEvent::ChannelCreate(c) | GatewayEvent::ChannelUpdate(c) => {
            out.push(AppEvent::Nav(NavEvent::Extras(vec![(id(c.id), extra(cache, c))])));
        }
        GatewayEvent::GuildUpdate(g) => {
            out.push(AppEvent::Nav(NavEvent::Banners(vec![(id(g.id), g.properties.banner.clone())])));
        }
        GatewayEvent::GuildCreate(g) => {
            out.push(AppEvent::Nav(NavEvent::Banners(vec![(id(g.id), g.properties.banner.clone())])));
            out.push(AppEvent::Nav(NavEvent::Extras(guild_extras(cache, g.id))));
            for c in cache.guild_channels(g.id) {
                if let Some(ev) = thread_event(cache, &c) {
                    out.push(AppEvent::Nav(ev));
                }
            }
        }
        GatewayEvent::PresenceUpdate(p) if p.guild_id.is_none() => {
            out.push(AppEvent::Nav(NavEvent::Activity { user: id(p.user.id), activity: convert::activity(&p.activities) }));
        }
        GatewayEvent::ReadySupplemental(r) => {
            out.push(AppEvent::PresenceReset(cache.current_user().map_or(Id(0), |u| id(u.id))));
            let friends = r.merged_presences.as_ref().and_then(|m| m.get("friends")).and_then(Value::as_array);
            for f in friends.into_iter().flatten() {
                let Some(u) = f.get("user_id").and_then(snowflake) else { continue };
                let acts = f.get("activities").and_then(Value::as_array).cloned().unwrap_or_default();
                if let Some(a) = convert::activity(&acts) {
                    out.push(AppEvent::Nav(NavEvent::Activity { user: Id(u), activity: Some(a) }));
                }
                if let Some(s) = f.get("status").and_then(Value::as_str) {
                    out.push(AppEvent::PresenceUpdate { user: Id(u), presence: convert::presence(s) });
                }
            }
        }
        _ => {}
    }
    out
}

fn api_err(e: phoenix_api::Error) -> BackendError {
    let s = e.to_string();
    BackendError(if e.captcha().is_some() { phoenix_i18n::t!("login.captcha_failed").to_string() } else { s })
}

async fn submit_join(rest: &RestClient, method: Method, path: String, body: Value) -> Result<(), BackendError> {
    if let Err(e) = rest.request_json(method, &path, Some(body)).await {
        if let phoenix_api::Error::Api { body, .. } = &e {
            tracing::warn!(path, error = %e, fields = ?body.errors, "join request refused");
        }
        return Err(api_err(e));
    }
    Ok(())
}

fn template_refused(e: &phoenix_api::Error) -> bool {
    matches!(e, phoenix_api::Error::Api { status: 403, body, .. } if body.code == 10008)
}

fn invite_preview(v: &Value) -> InvitePreview {
    let s = |v: Option<&Value>| v.and_then(Value::as_str).map(str::to_owned);
    let g = v.get("guild");
    let gid = g.and_then(|g| g.get("id")).and_then(snowflake);
    let icon = match (gid, s(g.and_then(|g| g.get("icon")))) {
        (Some(gid), Some(h)) => Some(ImageRef::Url(format!("{}/icons/{gid}/{h}.png?size=128", api::CDN_BASE).into())),
        _ => None,
    };
    let splash = match (gid, s(g.and_then(|g| g.get("splash")))) {
        (Some(gid), Some(h)) => Some(format!("{}/splashes/{gid}/{h}.jpg?size=512", api::CDN_BASE).into()),
        _ => None,
    };
    let u = v.get("inviter");
    let inviter = u.map(|u| s(u.get("global_name")).or_else(|| s(u.get("username"))).unwrap_or_default());
    let inviter_id = u.and_then(|u| u.get("id")).and_then(snowflake);
    let inviter_avatar = match (inviter_id, s(u.and_then(|u| u.get("avatar")))) {
        (Some(uid), Some(h)) => Some(ImageRef::Url(format!("{}/avatars/{uid}/{h}.png?size=128", api::CDN_BASE).into())),
        _ => None,
    };
    let ch = v.get("channel");
    let channel_id = ch.and_then(|c| c.get("id")).and_then(snowflake);
    let channel_type = ch.and_then(|c| c.get("type")).and_then(Value::as_u64).map(|t| t as u8);
    let channel_icon = match (channel_id, s(ch.and_then(|c| c.get("icon")))) {
        (Some(cid), Some(h)) => Some(ImageRef::Url(format!("{}/channel-icons/{cid}/{h}.png?size=128", api::CDN_BASE).into())),
        _ => None,
    };
    let kind = match v.get("type").and_then(Value::as_u64) {
        Some(1) => InviteKind::GroupDm,
        Some(2) => InviteKind::Friend,
        Some(_) => InviteKind::Guild,
        None if channel_type == Some(3) => InviteKind::GroupDm,
        None if g.is_none() && u.is_some() => InviteKind::Friend,
        None => InviteKind::Guild,
    };
    let recipients = ch
        .and_then(|c| c.get("recipients"))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|r| s(r.get("global_name")).or_else(|| s(r.get("username")))).map(Into::into).collect())
        .unwrap_or_default();
    let recipient_users = ch
        .and_then(|c| c.get("recipients"))
        .and_then(Value::as_array)
        .map(|a| a.iter().map(invite_user).collect())
        .unwrap_or_default();
    let ev = v.get("guild_scheduled_event").filter(|e| e.is_object());
    InvitePreview {
        code: s(v.get("code")).unwrap_or_default().into(),
        guild: gid.map(Id),
        guild_name: s(g.and_then(|g| g.get("name")))
            .or_else(|| s(v.get("channel").and_then(|c| c.get("name"))))
            .unwrap_or_else(|| "Group DM".into())
            .into(),
        guild_icon: icon,
        channel_name: s(v.get("channel").and_then(|c| c.get("name"))).map(Into::into),
        inviter: inviter.filter(|i| !i.is_empty()).map(Into::into),
        online: v.get("approximate_presence_count").and_then(Value::as_u64).unwrap_or(0) as u32,
        members: v.get("approximate_member_count").and_then(Value::as_u64).unwrap_or(0) as u32,
        kind,
        channel_id: channel_id.map(Id),
        channel_type,
        features: g
            .and_then(|g| g.get("features"))
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|f| f.as_str().map(str::to_owned)).collect())
            .unwrap_or_default(),
        profile: v.get("profile").filter(|p| p.is_object()).map(phoenix_backend::types::guide::parse_profile),
        splash,
        inviter_id: inviter_id.map(Id),
        inviter_username: s(u.and_then(|u| u.get("username"))).map(Into::into),
        inviter_avatar,
        channel_icon,
        recipients,
        event_name: s(v.get("guild_scheduled_event").and_then(|e| e.get("name"))).map(Into::into),
        recipient_users,
        event: ev.and_then(phoenix_backend::reducers::parse::parse_event),
        event_creator: ev.and_then(|e| e.get("creator")).filter(|c| c.is_object()).map(invite_user),
        target_type: v.get("target_type").and_then(Value::as_u64).map(|t| t as u8),
        target_user: v.get("target_user").filter(|u| u.is_object()).map(invite_user),
    }
}

fn invite_user(u: &Value) -> phoenix_backend::types::home::InviteUser {
    let s = |k: &str| u.get(k).and_then(Value::as_str).filter(|x| !x.is_empty()).map(str::to_owned);
    let uid = u.get("id").and_then(snowflake);
    phoenix_backend::types::home::InviteUser {
        id: uid.map(Id),
        name: s("global_name").or_else(|| s("username")).unwrap_or_default().into(),
        avatar: match (uid, s("avatar")) {
            (Some(uid), Some(h)) => Some(ImageRef::Url(format!("{}/avatars/{uid}/{h}.png?size=128", api::CDN_BASE).into())),
            _ => None,
        },
    }
}

fn top_emoji_ids(v: &Value) -> Vec<Id> {
    let mut items: Vec<(u64, u64)> = v
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|it| Some((it.get("emoji_rank").and_then(Value::as_u64).unwrap_or(u64::MAX), it.get("emoji_id").and_then(snowflake)?)))
        .collect();
    items.sort_by_key(|(rank, _)| *rank);
    items.into_iter().map(|(_, id)| Id(id)).collect()
}

static INVITES: std::sync::Mutex<Vec<(String, Value)>> = std::sync::Mutex::new(Vec::new());

fn remember_invite(code: &str, v: &Value) {
    if let Ok(mut l) = INVITES.lock() {
        l.retain(|(c, _)| c != code);
        l.push((code.to_owned(), v.clone()));
        let extra = l.len().saturating_sub(32);
        l.drain(..extra);
    }
}

pub fn invite_context(location: &str, invite: Option<&Value>) -> Vec<(&'static str, String)> {
    let at = |path: &[&str]| invite.and_then(|v| path.iter().try_fold(v, |v, k| v.get(*k))).cloned().unwrap_or(Value::Null);
    phoenix_api::rest::context::header(&[
        ("location", Value::from(location)),
        ("location_guild_id", at(&["guild", "id"])),
        ("location_channel_id", at(&["channel", "id"])),
        ("location_channel_type", at(&["channel", "type"])),
        ("invite_guild_scheduled_event_id", at(&["guild_scheduled_event", "id"])),
    ])
}

pub fn accept_invite_request(code: &str, location: &str, session: &str) -> (String, Value, Vec<(&'static str, String)>) {
    let invite = INVITES.lock().ok().and_then(|l| l.iter().find(|(c, _)| c == code).map(|(_, v)| v.clone()));
    let body = if session.is_empty() { json!({}) } else { json!({ "session_id": session }) };
    (format!("/invites/{code}"), body, invite_context(location, invite.as_ref()))
}

fn enc(code: &str) -> String {
    code.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect()
}

pub async fn request(rest: RestClient, req: NavRequest) -> Result<NavReply, BackendError> {
    let call = |m: Method, p: String, b: Option<Value>| {
        let rest = rest.clone();
        async move { rest.request_json(m, &p, b).await.map_err(api_err) }
    };
    Ok(match req {
        NavRequest::FetchInvite(code) => {
            let v = call(Method::GET, format!("/invites/{}?with_counts=true&with_expiration=true", enc(&code)), None).await?;
            remember_invite(&enc(&code), &v);
            let mut p = invite_preview(&v);
            if let Some(prof) = p.profile.as_mut().filter(|p| !p.games.is_empty()) {
                let mut fetched = Vec::new();
                for chunk in prof.games.chunks(20) {
                    let q: Vec<String> = chunk.iter().map(|g| format!("game_ids={}", g.id)).collect();
                    if let Ok(Value::Array(a)) = call(Method::GET, format!("/games?{}", q.join("&")), None).await {
                        fetched.extend(a);
                    }
                }
                phoenix_backend::types::guide::apply_games(&mut prof.games, &Value::Array(fetched));
            }
            NavReply::Invite(Box::new(p))
        }
        NavRequest::FetchInviteEvent(code, event) => {
            let v = call(
                Method::GET,
                format!("/invites/{}?with_counts=true&with_expiration=true&guild_scheduled_event_id={}", enc(&code), sf(event)),
                None,
            )
            .await?;
            remember_invite(&enc(&code), &v);
            NavReply::Invite(Box::new(invite_preview(&v)))
        }
        NavRequest::TopEmojis(g) => {
            let v = call(Method::GET, format!("/guilds/{}/top-emojis", sf(g)), None).await?;
            NavReply::Ids(top_emoji_ids(&v))
        }
        NavRequest::AcceptInvite(code, location) => {
            let code = enc(&code);
            let (path, body, context) = accept_invite_request(&code, location, &phoenix_backend::session::session_id());
            rest.request_json_with(Method::POST, &path, Some(body), &context).await.map_err(api_err)?;
            NavReply::Done
        }
        NavRequest::CreateGuild { name, icon, template, community } => {
            let body = phoenix_backend::rest::add_server::create_guild_body(&name, icon.as_deref(), template.as_deref(), community);
            match rest.request_json(Method::POST, "/guilds", Some(body)).await {
                Ok(guild) => NavReply::Json(guild),
                Err(e) if template_refused(&e) => {
                    let plain = phoenix_backend::rest::add_server::plain_create_guild_body(&name, icon.as_deref());
                    NavReply::Json(call(Method::POST, "/guilds".into(), Some(plain)).await?)
                }
                Err(e) => return Err(api_err(e)),
            }
        }
        NavRequest::ResolveTemplate(code) => NavReply::Json(call(Method::GET, phoenix_backend::rest::guild_template::resolve_path(&code), None).await?),
        NavRequest::CreateFromTemplate { code, name, icon } => {
            let body = phoenix_backend::rest::guild_template::accept_body(&name, icon.as_deref());
            NavReply::Json(call(Method::POST, phoenix_backend::rest::guild_template::resolve_path(&code), Some(body)).await?)
        }
        NavRequest::FetchOnboarding(g) => {
            let v = call(Method::GET, format!("/guilds/{}/onboarding", sf(g)), None).await?;
            NavReply::Json(v)
        }
        NavRequest::FetchRoleMemberCounts(g) => NavReply::Json(call(Method::GET, format!("/guilds/{}/roles/member-counts", sf(g)), None).await?),
        NavRequest::FetchApplications(ids) => {
            let q: Vec<String> = ids.iter().map(|i| format!("application_ids={}", sf(*i))).collect();
            NavReply::Json(call(Method::GET, format!("/applications/public?{}", q.join("&")), None).await?)
        }
        NavRequest::SubmitOnboarding { guild, options, prompts } => {
            let body = phoenix_backend::rest::join_flow::onboarding_response_body(&options, &prompts, std::time::SystemTime::now());
            submit_join(&rest, Method::POST, format!("/guilds/{}/onboarding-responses", sf(guild)), body).await?;
            NavReply::Done
        }
        NavRequest::FetchMemberVerification(g) => {
            let v = call(Method::GET, format!("/guilds/{}/member-verification?with_guild=false", sf(g)), None).await?;
            NavReply::Json(v)
        }
        NavRequest::SubmitMemberVerification { guild, version, form_fields } => {
            let body = phoenix_backend::rest::join_flow::member_verification_submit_body(&version, &form_fields);
            submit_join(&rest, Method::PUT, format!("/guilds/{}/requests/@me", sf(guild)), body).await?;
            NavReply::Done
        }
        NavRequest::SubmitApplication { guild, body } => {
            call(Method::PUT, format!("/guilds/{}/requests/@me", sf(guild)), Some(body)).await?;
            NavReply::Done
        }
        NavRequest::JoinGuild(g) => {
            call(Method::PUT, format!("/guilds/{}/members/@me", sf(g)), Some(json!({}))).await?;
            NavReply::Done
        }
        NavRequest::CreateInvite(ch) => {
            let v = call(
                Method::POST,
                format!("/channels/{}/invites", sf(ch)),
                Some(json!({ "max_age": 604800, "max_uses": 0, "temporary": false })),
            )
            .await?;
            let code = v.get("code").and_then(Value::as_str).unwrap_or_default();
            NavReply::Text(format!("https://discord.gg/{code}").into())
        }
        NavRequest::LeaveGuild { guild, lurking } => {
            call(Method::DELETE, format!("/users/@me/guilds/{}", sf(guild)), Some(json!({ "lurking": lurking }))).await?;
            NavReply::Done
        }
        NavRequest::FetchRelationships => {
            let records = rest.get_relationships().await.map_err(api_err)?;
            NavReply::Relationships {
                users: records.iter().filter_map(|r| r.user.as_ref().map(convert::user)).collect(),
                records: records.iter().filter_map(relationship).collect(),
            }
        }
        NavRequest::Relationship { user, action } => {
            let (m, path, body) = rel_request(user.0, &action);
            if matches!(action, RelAction::AddByTag { .. } | RelAction::Accept) {
                let context = rel_context(&action);
                return match rest.request_json_with(m, &path, body, &context).await {
                    Ok(_) => Ok(NavReply::Done),
                    Err(e) => {
                        tracing::warn!(path, error = %e, "relationship request failed");
                        Err(BackendError(add_friend_failure(&e).encode()))
                    }
                };
            }
            call(m, path, body).await?;
            NavReply::Done
        }
        NavRequest::OpenDm(user) => {
            let c = rest.create_dm(sf(user)).await.map_err(api_err)?;
            NavReply::Channel(phoenix_model::Channel {
                id: id(c.id),
                guild: None,
                parent: None,
                name: c.display_name().into(),
                topic: None,
                kind: phoenix_model::ChannelKind::Text,
                position: 0,
                unread: false,
                muted: false,
                mentions: 0,
                voice_users: c.recipient_user_ids().first().copied().map(id).into_iter().collect(),
            })
        }
        NavRequest::MessageRequest { channel, accept } => {
            let (m, path, body) = message_request_call(channel.0, accept);
            call(m, path, body).await?;
            NavReply::Done
        }
        NavRequest::RejectMessageRequests(ids) => {
            for (m, path, body) in reject_batches(&ids) {
                call(m, path, body).await?;
            }
            NavReply::Done
        }
        NavRequest::MessageRequestPreviews(ids) => {
            let v = call(Method::GET, preview_path(&ids), None).await?;
            NavReply::Previews(previews(&ids, &v))
        }
        NavRequest::CloseDm(ch) => {
            call(Method::DELETE, format!("/channels/{}?silent=false", sf(ch)), None).await?;
            NavReply::Done
        }
        NavRequest::AckChannel(ch) if !super::ack_allowed(ch.0) => NavReply::Done,
        NavRequest::AckChannel(ch) => {
            let v = call(Method::GET, format!("/channels/{}", sf(ch)), None).await?;
            if let Some(last) = v.get("last_message_id").and_then(snowflake) {
                rest.ack_message(sf(ch), sf(Id(last))).await.map_err(api_err)?;
            }
            NavReply::Done
        }
        NavRequest::AckGuilds(_) => NavReply::Done,
        NavRequest::Mute { guild, channel, muted, secs } => {
            let end = secs.map(|s| (chrono::Utc::now() + chrono::Duration::seconds(s as i64)).to_rfc3339());
            let cfg = json!({ "muted": muted, "mute_config": muted.then(|| json!({
                "selected_time_window": secs.map(|s| s as i64).unwrap_or(-1),
                "end_time": end,
            })) });
            let (path, body) = settings_request(guild, settings_body(channel, cfg));
            call(Method::PATCH, path, Some(body)).await?;
            NavReply::Done
        }
        NavRequest::GuildSettingsBulk(body) => {
            call(Method::PATCH, "/users/@me/guilds/settings".into(), Some(body)).await?;
            NavReply::Done
        }
        NavRequest::GuildNotify { guild, fields } => {
            let (path, body) = settings_request(Some(guild), fields);
            call(Method::PATCH, path, Some(body)).await?;
            NavReply::Done
        }
        NavRequest::NotifyLevel { guild, channel, level } => {
            let (path, body) = settings_request(guild, settings_body(channel, json!({ "message_notifications": level })));
            call(Method::PATCH, path, Some(body)).await?;
            NavReply::Done
        }
    })
}

pub const BULK_ACK_BATCH: usize = 100;

pub fn guild_read_states(cache: &Cache, reads: &convert::ReadCtx<'_>, guild: api::Snowflake, now_ms: u64) -> Vec<(u64, u64, u64)> {
    let event = cache.guild(guild).and_then(|g| reads.events.unread(&g)).map(|e| (guild.0, e, convert::READ_STATE_GUILD_EVENT));
    cache
        .guild_channels(guild)
        .iter()
        .filter(|c| !c.kind.is_thread() || c.member.is_some())
        .filter(|c| super::ack_allowed(c.id.0))
        .filter_map(|c| {
            if matches!(c.kind, ChannelType::GuildForum | ChannelType::GuildMedia) {
                return Some((c.id.0, phoenix_backend::types::inbox::snowflake_from_ms(now_ms), 0));
            }
            let (unread, mentions) = reads.unread(c);
            (unread || mentions > 0).then_some((c.id.0, c.last_message_id?.0, 0))
        })
        .chain(event)
        .collect()
}

pub fn bulk_ack_bodies(entries: &[(u64, u64, u64)]) -> Vec<Value> {
    entries
        .chunks(BULK_ACK_BATCH)
        .map(|c| {
            let rs: Vec<Value> = c
                .iter()
                .map(|(ch, m, t)| json!({ "channel_id": ch.to_string(), "message_id": m.to_string(), "read_state_type": t }))
                .collect();
            json!({ "read_states": rs })
        })
        .collect()
}

pub async fn bulk_ack(rest: &RestClient, entries: &[(u64, u64, u64)]) {
    for body in bulk_ack_bodies(entries) {
        if rest.request_json(Method::POST, "/read-states/ack-bulk", Some(body)).await.is_err() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
}

pub fn rel_request(user: u64, action: &RelAction) -> (Method, String, Option<Value>) {
    let one = format!("/users/@me/relationships/{user}");
    let all = "/users/@me/relationships".to_owned();
    match action {
        RelAction::Accept => (Method::PUT, one, Some(json!({}))),
        RelAction::AcceptStranger => (Method::PUT, one, Some(json!({ "confirm_stranger_request": true }))),
        RelAction::Block => (Method::PUT, one, Some(json!({ "type": 2 }))),
        RelAction::Remove => (Method::DELETE, one, None),
        RelAction::Ignore => (Method::PUT, format!("/users/@me/relationships/{user}/ignore"), None),
        RelAction::ClearPending => (Method::DELETE, format!("{all}?relationship_type=3"), None),
        RelAction::ClearSpamAndIgnored => (Method::DELETE, format!("{all}?relationship_type=3"), Some(json!({ "filters": [1, 2] }))),
        RelAction::AddByTag { tag, note } => (Method::POST, all, Some(phoenix_backend::rest::add_friend::request_body(tag, note.as_deref()))),
    }
}

pub fn message_request_call(channel: u64, accept: bool) -> (Method, String, Option<Value>) {
    let path = format!("/channels/{channel}/recipients/@me");
    if accept { (Method::PUT, path, Some(json!({ "consent_status": 2 }))) } else { (Method::DELETE, path, None) }
}

pub fn preview_path(ids: &[Id]) -> String {
    let q: Vec<String> = ids.iter().map(|i| format!("channel_ids={}", i.0)).collect();
    format!("/users/@me/message-requests/supplemental-data?{}", q.join("&"))
}

pub fn previews(ids: &[Id], v: &Value) -> Vec<(Id, Option<phoenix_model::Message>)> {
    let mut out: Vec<(Id, Option<phoenix_model::Message>)> = ids.iter().map(|i| (*i, None)).collect();
    for e in v.as_array().into_iter().flatten() {
        let Some(ch) = e.get("channel_id").and_then(snowflake) else { continue };
        let msg = e.get("message_preview").filter(|m| m.is_object()).and_then(|m| {
            let mut m = m.clone();
            if m.get("channel_id").is_none_or(Value::is_null) {
                m["channel_id"] = json!(ch.to_string());
            }
            serde_json::from_value::<api::Message>(m).ok()
        });
        if let Some(slot) = out.iter_mut().find(|(i, _)| i.0 == ch) {
            slot.1 = msg.map(|m| convert::message(&m));
        }
    }
    out
}

pub fn reject_batches(ids: &[Id]) -> Vec<(Method, String, Option<Value>)> {
    ids.chunks(50)
        .map(|c| {
            let ids: Vec<String> = c.iter().map(|i| i.0.to_string()).collect();
            (Method::PUT, "/channels/recipients/@me/batch-reject".to_owned(), Some(json!({ "channel_ids": ids })))
        })
        .collect()
}

pub fn rel_context(action: &RelAction) -> Vec<(&'static str, String)> {
    let location = match action {
        RelAction::AddByTag { .. } => "Add Friend",
        _ => "Friends",
    };
    let raw = serde_json::to_string(&json!({ "location": location })).unwrap_or_default();
    vec![("x-context-properties", base64::engine::general_purpose::STANDARD.encode(raw))]
}


fn add_friend_failure(e: &phoenix_api::Error) -> phoenix_backend::rest::add_friend::Failure {
    use phoenix_backend::rest::add_friend::Failure;
    match e {
        phoenix_api::Error::Api { status, body, raw } => Failure {
            status: *status,
            code: (body.code != 0).then_some(body.code),
            note_rejected: serde_json::from_str::<Value>(raw).ok().is_some_and(|v| v.get("note").is_some_and(|n| !n.is_null())),
        },
        phoenix_api::Error::RateLimited { .. } => Failure { status: 429, code: None, note_rejected: false },
        phoenix_api::Error::CaptchaRequired { .. } => Failure { status: 400, code: Some(phoenix_backend::rest::add_friend::CAPTCHA_FAILED), note_rejected: false },
        _ => Failure { status: 0, code: None, note_rejected: false },
    }
}

fn settings_request(guild: Option<Id>, body: Value) -> (String, Value) {
    match guild {
        Some(g) => ("/users/@me/guilds/settings".into(), json!({ "guilds": { sf(g).to_string(): body } })),
        None => ("/users/@me/guilds/@me/settings".into(), body),
    }
}

fn settings_body(channel: Option<Id>, fields: Value) -> Value {
    match channel {
        Some(ch) => json!({ "channel_overrides": { sf(ch).to_string(): fields } }),
        None => fields,
    }
}

#[cfg(test)]
mod rel_tests {
    use super::*;

    #[test]
    fn accept_invite_matches_get_invite_context() {
        let v = json!({ "code": "abc", "guild": { "id": "9" }, "channel": { "id": "7", "type": 0 } });
        remember_invite("abc", &v);
        let (path, body, h) = accept_invite_request("abc", "Desktop Invite Modal", "sess");
        assert_eq!((path.as_str(), body), ("/invites/abc", json!({ "session_id": "sess" })));
        let raw = base64::engine::general_purpose::STANDARD.decode(&h[0].1).unwrap();
        assert_eq!(h[0].0, "x-context-properties");
        assert_eq!(
            String::from_utf8(raw).unwrap(),
            r#"{"location":"Desktop Invite Modal","location_guild_id":"9","location_channel_id":"7","location_channel_type":0}"#
        );
        let (_, body, h) = accept_invite_request("zzz", "Desktop Invite Modal", "");
        assert_eq!(body, json!({}));
        assert_eq!(h[0].1, "eyJsb2NhdGlvbiI6IkRlc2t0b3AgSW52aXRlIE1vZGFsIn0=");
    }

    #[test]
    fn guild_settings_go_through_the_bulk_route_like_the_client() {
        let (path, body) = settings_request(Some(Id(9)), settings_body(Some(Id(5)), json!({ "muted": true })));
        assert_eq!(path, "/users/@me/guilds/settings");
        assert_eq!(body, json!({ "guilds": { "9": { "channel_overrides": { "5": { "muted": true } } } } }));
        let (path, body) = settings_request(None, json!({ "muted": false }));
        assert_eq!((path.as_str(), body), ("/users/@me/guilds/@me/settings", json!({ "muted": false })));
    }

    #[test]
    fn huge_length_prefix_stops_parsing() {
        let mut b = vec![0x0a];
        b.extend_from_slice(&[0xff; 9]);
        b.push(0x01);
        assert!(fields(&b).is_empty());
        assert_eq!(fields(&[0x08, 0x01, 0x12, 0x80, 0x80, 0x80, 0x80, 0x10]).len(), 1);
    }

    #[test]
    fn relationship_requests_match_the_client() {
        let (m, p, b) = rel_request(5, &RelAction::Accept);
        assert_eq!((m, p.as_str(), b), (Method::PUT, "/users/@me/relationships/5", Some(json!({}))));
        let (_, _, b) = rel_request(5, &RelAction::AcceptStranger);
        assert_eq!(b, Some(json!({ "confirm_stranger_request": true })));
        let (m, p, b) = rel_request(5, &RelAction::Ignore);
        assert_eq!((m, p.as_str(), b), (Method::PUT, "/users/@me/relationships/5/ignore", None));
        let (m, p, b) = rel_request(5, &RelAction::Remove);
        assert_eq!((m, p.as_str(), b), (Method::DELETE, "/users/@me/relationships/5", None));
        let (m, p, b) = rel_request(0, &RelAction::ClearPending);
        assert_eq!((m, p.as_str(), b), (Method::DELETE, "/users/@me/relationships?relationship_type=3", None));
        let (_, _, b) = rel_request(0, &RelAction::ClearSpamAndIgnored);
        assert_eq!(b, Some(json!({ "filters": [1, 2] })));
        let (m, p, b) = rel_request(0, &RelAction::AddByTag { tag: "wumpus".into(), note: Some("hey".into()) });
        assert_eq!((m, p.as_str()), (Method::POST, "/users/@me/relationships"));
        assert_eq!(b, Some(json!({ "username": "wumpus", "discriminator": null, "note": "hey" })));
    }

    #[test]
    fn message_request_previews_follow_the_supplemental_data() {
        assert_eq!(preview_path(&[Id(5), Id(9)]), "/users/@me/message-requests/supplemental-data?channel_ids=5&channel_ids=9");
        let v = json!([
            { "channel_id": "5", "message_preview": { "id": "77", "content": "hello there", "timestamp": "2026-12-10T10:00:00+00:00", "author": { "id": "3", "username": "someone" } } },
            { "channel_id": "8", "message_preview": null }
        ]);
        let p = previews(&[Id(5), Id(9)], &v);
        assert_eq!(p.len(), 2);
        let m = p[0].1.as_ref().expect("preview");
        assert_eq!((p[0].0, m.id, m.channel, m.author, m.content.as_ref()), (Id(5), Id(77), Id(5), Id(3), "hello there"));
        assert!(p[1].1.is_none());
    }

    #[test]
    fn message_request_calls_match_the_client() {
        let (m, p, b) = message_request_call(7, true);
        assert_eq!((m, p.as_str(), b), (Method::PUT, "/channels/7/recipients/@me", Some(json!({ "consent_status": 2 }))));
        let (m, p, b) = message_request_call(7, false);
        assert_eq!((m, p.as_str(), b), (Method::DELETE, "/channels/7/recipients/@me", None));
        let ids: Vec<Id> = (1..=120).map(Id).collect();
        let batches = reject_batches(&ids);
        assert_eq!(batches.len(), 3);
        assert_eq!(batches[0].1, "/channels/recipients/@me/batch-reject");
        assert_eq!(batches[2].2.as_ref().unwrap()["channel_ids"].as_array().unwrap().len(), 20);
        assert_eq!(batches[0].2.as_ref().unwrap()["channel_ids"][0], json!("1"));
    }

    #[test]
    fn add_friend_errors_keep_status_and_code() {
        let e = phoenix_api::Error::Api {
            status: 400,
            body: Box::new(phoenix_api::error::ApiErrorBody { code: 80007, ..Default::default() }),
            raw: r#"{"code":80007,"message":"x"}"#.into(),
        };
        let f = add_friend_failure(&e);
        assert_eq!((f.status, f.code, f.note_rejected), (400, Some(80007), false));
        let e = phoenix_api::Error::Api { status: 400, body: Box::default(), raw: r#"{"note":["bad"]}"#.into() };
        assert!(add_friend_failure(&e).note_rejected);
        let e = phoenix_api::Error::CaptchaRequired { sitekey: None, body: Box::default() };
        assert_eq!(add_friend_failure(&e).code, Some(phoenix_backend::rest::add_friend::CAPTCHA_FAILED));
    }

    #[test]
    fn add_friend_sends_the_client_context() {
        let h = rel_context(&RelAction::AddByTag { tag: "wumpus".into(), note: None });
        assert_eq!(h[0].0, "x-context-properties");
        let raw = base64::engine::general_purpose::STANDARD.decode(&h[0].1).unwrap();
        assert_eq!(raw, br#"{"location":"Add Friend"}"#);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bulk_ack_sends_hundred_read_states_per_call() {
        let mut entries: Vec<(u64, u64, u64)> = (0..204).map(|i| (1369382919948210248 + i, 1446201930290413588 + i, 0)).collect();
        entries.push((1369382919948210248, 1446201930290413999, 1));
        let bodies = bulk_ack_bodies(&entries);
        assert_eq!(bodies.iter().map(|b| b["read_states"].as_array().unwrap().len()).collect::<Vec<_>>(), [100, 100, 5]);
        assert_eq!(
            bodies[0]["read_states"][0],
            json!({"channel_id": "1369382919948210248", "message_id": "1446201930290413588", "read_state_type": 0})
        );
        assert_eq!(bodies[2]["read_states"][4], json!({"channel_id": "1369382919948210248", "message_id": "1446201930290413999", "read_state_type": 1}));
        assert!(bulk_ack_bodies(&[]).is_empty());
    }

    #[test]
    fn only_the_unknown_message_refusal_falls_back_to_the_plain_body() {
        let api = |status: u16, code: u32| phoenix_api::Error::Api {
            status,
            body: Box::new(phoenix_api::error::ApiErrorBody { code, ..Default::default() }),
            raw: String::new(),
        };
        assert!(template_refused(&api(403, 10008)));
        assert!(!template_refused(&api(403, 50013)));
        assert!(!template_refused(&api(400, 10008)));
        assert!(!template_refused(&phoenix_api::rest::guard::blocked(&Method::POST, "/guilds")));
    }

    #[test]
    fn unnamed_group_names_use_friend_nicknames() {
        let cache = Cache::default();
        let ready = phoenix_api::gateway::parse_dispatch(
            "READY",
            &json!({
                "v": 9,
                "user": {"id": "1", "username": "me"},
                "session_id": "s",
                "guilds": [],
                "private_channels": [
                    {"id": "50", "type": 3, "recipients": [{"id": "2", "username": "alice"}, {"id": "3", "username": "bob"}]},
                    {"id": "51", "type": 3, "name": "Team", "recipients": [{"id": "2", "username": "alice"}, {"id": "3", "username": "bob"}]}
                ],
                "relationships": [{"id": "2", "type": 1, "nickname": "Ali", "user": {"id": "2", "username": "alice"}}]
            })
            .to_string(),
        );
        cache.apply(&ready);
        let unnamed = cache.channel(api::Snowflake(50)).unwrap();
        let named = cache.channel(api::Snowflake(51)).unwrap();
        assert_eq!(group_name(&cache, &unnamed).as_deref(), Some("Ali, bob"));
        assert!(extra(&cache, &unnamed).group_name.is_some() && !extra(&cache, &unnamed).group_named);
        assert_eq!(group_name(&cache, &named), None);
        assert!(extra(&cache, &named).group_named);
    }

    #[test]
    fn thread_list_sync_keeps_unjoined_threads_apart() {
        let t = |i: u64| json!({"id": i.to_string(), "type": 11, "guild_id": "1", "parent_id": "2", "name": format!("t{i}"),
            "thread_metadata": {"archived": false, "locked": false, "auto_archive_duration": 1440, "archive_timestamp": "2026-11-24T00:00:00+00:00"}});
        let data = json!({"guild_id": "1", "threads": [t(10), t(11)], "members": [{"id": "11", "user_id": "5", "flags": 1, "join_timestamp": "2026-11-24T00:00:00+00:00"}]});
        let ev = GatewayEvent::Unknown { name: "THREAD_LIST_SYNC".into(), data };
        let out = on_gateway(&Cache::default(), &ev);
        let ids: Vec<Id> = out.iter().filter_map(|e| match e { AppEvent::Nav(NavEvent::ThreadUpsert(c)) => Some(c.id), _ => None }).collect();
        assert_eq!(ids, vec![Id(11)]);
        let other: Vec<Id> = out.iter().filter_map(|e| match e { AppEvent::Nav(NavEvent::ThreadActive(c)) => Some(c.id), _ => None }).collect();
        assert_eq!(other, vec![Id(10)]);
    }

    #[test]
    fn only_joined_threads_reach_the_channel_list() {
        let t = |i: u64, member: bool| {
            let mut v = json!({"id": i.to_string(), "type": 11, "guild_id": "1", "parent_id": "2", "name": format!("t{i}"),
                "thread_metadata": {"archived": false, "locked": false, "auto_archive_duration": 1440, "archive_timestamp": "2026-11-24T00:00:00+00:00"}});
            if member {
                v["member"] = json!({"id": i.to_string(), "user_id": "5", "flags": 1, "join_timestamp": "2026-11-24T00:00:00+00:00"});
            }
            serde_json::from_value::<api::Channel>(v).unwrap()
        };
        let cache = Cache::default();
        let kind = |e: &[AppEvent]| -> Vec<&'static str> {
            e.iter()
                .filter_map(|e| match e {
                    AppEvent::Nav(NavEvent::ThreadUpsert(_)) => Some("joined"),
                    AppEvent::Nav(NavEvent::ThreadActive(_)) => Some("active"),
                    AppEvent::Nav(NavEvent::ThreadDelete(_)) => Some("delete"),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(kind(&on_gateway(&cache, &GatewayEvent::ThreadCreate(Box::new(t(10, true))))), ["joined"]);
        assert_eq!(kind(&on_gateway(&cache, &GatewayEvent::ThreadCreate(Box::new(t(11, false))))), ["active"]);
        assert_eq!(kind(&on_gateway(&cache, &GatewayEvent::ThreadUpdate(Box::new(t(11, false))))), ["active"]);
    }

    #[test]
    fn folder_proto() {
        let mut folder = vec![0x0a, 16];
        folder.extend(1u64.to_le_bytes());
        folder.extend(2u64.to_le_bytes());
        folder.extend([0x12, 2, 0x08, 9]);
        folder.extend([0x1a, 4, 0x0a, 2, b'a', b'b']);
        folder.extend([0x22, 3, 0x08, 0xff, 0x01]);
        let mut gf = vec![0x0a, folder.len() as u8];
        gf.extend(folder);
        let mut top = vec![0x72, gf.len() as u8];
        top.extend(gf);
        let b64 = base64::engine::general_purpose::STANDARD.encode(top);
        let f = folders_from_proto(&b64);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].guilds, vec![Id(1), Id(2)]);
        assert_eq!(f[0].id, Some(9));
        assert_eq!(f[0].name.as_deref(), Some("ab"));
        assert_eq!(f[0].color, Some(255));
        let upd = |t: u64| GatewayEvent::Unknown {
            name: "USER_SETTINGS_PROTO_UPDATE".into(),
            data: json!({"settings": {"type": t, "proto": b64}, "partial": true}),
        };
        let out = on_gateway(&Cache::default(), &upd(1));
        assert!(matches!(out.as_slice(), [AppEvent::SettingsChanged, AppEvent::Nav(NavEvent::Folders(f))] if f.len() == 1));
        assert!(matches!(on_gateway(&Cache::default(), &upd(2)).as_slice(), [AppEvent::FrecencyChanged]));
    }

    #[test]
    fn invite_json() {
        let v = json!({"code":"x","guild":{"id":"5","name":"G","icon":"h"},"approximate_member_count":10,"approximate_presence_count":3,"inviter":{"username":"u"}});
        let p = invite_preview(&v);
        assert_eq!(p.guild, Some(Id(5)));
        assert_eq!(p.members, 10);
        assert_eq!(p.inviter.as_deref(), Some("u"));
        assert_eq!(p.kind, InviteKind::Guild);
        assert!(p.profile.is_none());
    }

    #[test]
    fn invite_kinds_and_profile() {
        let gdm = invite_preview(&json!({"code":"a","type":1,"channel":{"id":"9","type":3,"name":null,"recipients":[{"username":"x"},{"username":"y"}]},"inviter":{"id":"2","username":"x"}}));
        assert_eq!(gdm.kind, InviteKind::GroupDm);
        assert_eq!(gdm.recipients.len(), 2);
        let friend = invite_preview(&json!({"code":"b","type":2,"inviter":{"id":"3","username":"z","avatar":"h"}}));
        assert_eq!(friend.kind, InviteKind::Friend);
        assert_eq!(friend.inviter_id, Some(Id(3)));
        assert!(friend.inviter_avatar.is_some());
        let g = invite_preview(&json!({"code":"c","type":0,"guild":{"id":"7","name":"G","features":["HUB"]},"channel":{"id":"8","type":2,"name":"v"},
            "profile":{"id":"7","name":"G","member_count":12,"online_count":1,"tag":"GLAD","traits":[]},
            "guild_scheduled_event":{"id":"5","name":"Soirée"}}));
        assert_eq!(g.channel_type, Some(2));
        assert_eq!(g.features, vec!["HUB".to_owned()]);
        assert_eq!(g.profile.as_ref().map(|p| p.member_count), Some(12));
        assert_eq!(g.event_name.as_deref(), Some("Soirée"));
        assert_eq!(g.event.as_ref().map(|e| e.name.as_str()), Some("Soirée"));
        let st = invite_preview(&json!({"code":"d","type":0,"target_type":1,"guild":{"id":"7","name":"G"},"channel":{"id":"8","type":2,"name":"v"},
            "target_user":{"id":"4","username":"live","global_name":"Live","avatar":"a"}}));
        assert_eq!(st.target_type, Some(1));
        let tu = st.target_user.unwrap();
        assert_eq!((tu.id, tu.name.as_ref()), (Some(Id(4)), "Live"));
        assert!(tu.avatar.is_some());
        assert_eq!(gdm.recipient_users.len(), 2);
        assert_eq!(gdm.recipient_users[0].id, None);
    }

    #[test]
    fn top_emojis_sorted_by_rank() {
        let v = json!({"items":[{"emoji_id":"30","emoji_rank":3},{"emoji_id":"10","emoji_rank":1},{"emoji_id":"20","emoji_rank":2}]});
        assert_eq!(top_emoji_ids(&v), vec![Id(10), Id(20), Id(30)]);
    }

    #[test]
    fn sounds_badge_reads_the_guild_dismissed_state() {
        let varint = |mut v: u64, out: &mut Vec<u8>| loop {
            let b = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(b);
                break;
            }
            out.push(b | 0x80);
        };
        let ld = |n: u64, body: Vec<u8>, out: &mut Vec<u8>| {
            varint((n << 3) | 2, out);
            varint(body.len() as u64, out);
            out.extend(body);
        };
        let mut st = Vec::new();
        varint(4 << 3, &mut st);
        varint(1_600_000_000_000_000_000, &mut st);
        let mut entry = Vec::new();
        varint(1 << 3, &mut entry);
        varint(870, &mut entry);
        ld(2, st, &mut entry);
        let mut gs = Vec::new();
        ld(12, entry, &mut gs);
        let mut ge = Vec::new();
        varint((1 << 3) | 1, &mut ge);
        ge.extend(42u64.to_le_bytes());
        ld(2, gs, &mut ge);
        let mut all = Vec::new();
        ld(1, ge, &mut all);
        let mut top = Vec::new();
        ld(3, all, &mut top);
        let d = sounds_dismissed(&top);
        assert_eq!(d.get(&42), Some(&1_600_000_000_000_000_000));
        assert!(sounds_dismissed(&[]).is_empty());
    }

    #[test]
    fn voice_and_text_channel_locks_match_client() {
        let ow = |allow: api::Permissions, deny: api::Permissions| api::PermissionOverwrite {
            id: api::Snowflake(1),
            kind: api::OverwriteType::Role,
            allow,
            deny,
        };
        let connect = api::Permissions::CONNECT;
        let view = api::Permissions::VIEW_CHANNEL;

        assert!(!is_everyone_denied(ChannelType::GuildVoice, connect | view, None));
        assert!(is_everyone_denied(ChannelType::GuildVoice, view, None));
        assert!(!is_everyone_denied(ChannelType::GuildVoice, view, Some(&ow(connect, api::Permissions::empty()))));
        assert!(is_everyone_denied(ChannelType::GuildVoice, connect | view, Some(&ow(api::Permissions::empty(), connect))));
        assert!(is_everyone_denied(ChannelType::GuildVoice, connect | view, Some(&ow(api::Permissions::empty(), view))));
        assert!(is_everyone_denied(ChannelType::GuildStageVoice, view, None));
        assert!(!is_everyone_denied(ChannelType::GuildStageVoice, connect | view, None));
        assert!(!is_everyone_denied(ChannelType::GuildText, view, None));
        assert!(is_everyone_denied(ChannelType::GuildText, view, Some(&ow(api::Permissions::empty(), view))));
    }
}
