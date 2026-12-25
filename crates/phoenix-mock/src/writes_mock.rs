use std::collections::{HashMap, HashSet};

use phoenix_api::rest::guard::GuardedWrite;
use phoenix_api::rest::guild_manage::AdminCall;
use phoenix_backend::backend::AppEvent;
use phoenix_backend::types::actions::{ActionRequest, EventPlace};
use phoenix_backend::types::events::GuildEvent;
use phoenix_backend::types::home::InvitePreview;
use phoenix_backend::types::collectibles::{Applied, Collectible, EffectLayer, Kind};
use phoenix_backend::types::profile_editor::ProfilePatch;
use phoenix_model::{Channel, ChannelKind, Guild, Id, ImageRef, Member, Message, Presence, Role};
use serde_json::{Value, json};

use crate::{Inner, ME, moderation_mock, now};

pub const JOIN_INVITE: &str = "phoenix-join";
pub const JOIN_GUILD: Id = Id(190);
const CROSSPOSTED: u64 = 1;
const IS_CROSSPOST: u64 = 2;
const FOLLOWER_BASE: u64 = 7_000_000_000;
const ADMINISTRATOR: u64 = 1 << 3;
const MANAGE_GUILD: u64 = 1 << 5;

#[derive(Default)]
pub struct State {
    roles: HashMap<Id, Vec<Value>>,
    events: HashMap<Id, Vec<GuildEvent>>,
    rsvps: HashSet<Id>,
    follows: Vec<(Id, Id)>,
    pub banner_removed: bool,
    pub banner: Option<String>,
    pub applied: Applied,
    pub bio: Option<String>,
    pub pronouns: Option<String>,
    pub authorizations: Vec<(u64, Value)>,
}

fn id_of(v: &Value) -> u64 {
    v["id"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0)
}

fn ids_of(v: &Value) -> Vec<Id> {
    v.as_array().into_iter().flatten().filter_map(|x| x.as_str()?.parse().ok().map(Id)).collect()
}

fn role_list(i: &mut Inner, guild: Id) -> &mut Vec<Value> {
    if !i.writes.roles.contains_key(&guild) {
        let call = AdminCall::Roles { guild: phoenix_api::models::Snowflake(guild.0) };
        let seed = moderation_mock::reply(i, &call).unwrap_or_else(|| json!([{ "id": guild.0.to_string(), "name": "@everyone", "permissions": "104324673", "position": 0, "color": 0, "hoist": false, "mentionable": false }]));
        i.writes.roles.insert(guild, seed.as_array().cloned().unwrap_or_default());
    }
    i.writes.roles.entry(guild).or_default()
}

fn publish_roles(i: &mut Inner, guild: Id) -> AppEvent {
    let mut roles: Vec<Role> = role_list(i, guild)
        .iter()
        .filter(|r| id_of(r) != guild.0)
        .map(|r| Role {
            id: Id(id_of(r)),
            name: r["name"].as_str().unwrap_or_default().to_owned().into(),
            color: r["color"].as_u64().filter(|c| *c != 0).map(|c| c as u32),
            position: r["position"].as_i64().unwrap_or(0) as i32,
            hoist: r["hoist"].as_bool().unwrap_or(false),
            icon: None,
            managed: false,
            connection: false,
        })
        .collect();
    roles.sort_by_key(|r| std::cmp::Reverse(r.position));
    match i.roles.iter_mut().find(|(g, _)| *g == guild) {
        Some((_, list)) => *list = roles.clone(),
        None => i.roles.push((guild, roles.clone())),
    }
    AppEvent::GuildRoles { guild, roles }
}

fn members_event(i: &Inner, guild: Id) -> AppEvent {
    AppEvent::GuildMembers { guild, members: i.members.get(&guild).cloned().unwrap_or_default() }
}

fn set_member(i: &mut Inner, guild: Id, user: Id, f: impl FnOnce(&mut Vec<Id>)) -> Option<()> {
    let m = i.members.get_mut(&guild)?.iter_mut().find(|m| m.user == user)?;
    f(&mut m.roles);
    Some(())
}

fn create_role(i: &mut Inner, guild: Id, body: &Value) -> Value {
    let id = i.live_id();
    let list = role_list(i, guild);
    for r in list.iter_mut().filter(|r| id_of(r) != guild.0) {
        r["position"] = json!(r["position"].as_i64().unwrap_or(0) + 1);
    }
    let mut role = json!({ "name": "new role", "color": 0, "permissions": "0", "hoist": false, "mentionable": false });
    merge(&mut role, body);
    role["id"] = json!(id.0.to_string());
    role["position"] = json!(1);
    list.push(role.clone());
    role
}

fn merge(into: &mut Value, patch: &Value) {
    let (Some(a), Some(b)) = (into.as_object_mut(), patch.as_object()) else { return };
    for (k, v) in b {
        a.insert(k.clone(), v.clone());
    }
}

fn move_channels(i: &mut Inner, guild: Id, body: &Value) -> Option<AppEvent> {
    let items = body.as_array()?;
    let mine = |i: &Inner, id: Id| i.channels.iter().any(|c| c.id == id && c.guild == Some(guild));
    let known = items.iter().all(|item| mine(i, Id(id_of(item))) && item["parent_id"].as_str().is_none_or(|p| p.parse().is_ok_and(|p| mine(i, Id(p)))));
    if items.is_empty() || !known {
        return None;
    }
    for item in items {
        let id = Id(id_of(item));
        let channel = i.channels.iter_mut().find(|c| c.id == id)?;
        if let Some(position) = item["position"].as_i64() {
            channel.position = position as i32;
        }
        if let Some(parent) = item.get("parent_id") {
            channel.parent = parent.as_str().and_then(|p| p.parse().ok()).map(Id);
        }
    }
    Some(AppEvent::GuildChannels { guild, channels: display_order(i, guild) })
}

fn display_order(i: &mut Inner, guild: Id) -> Vec<Channel> {
    let mine: Vec<Channel> = i.channels.iter().filter(|c| c.guild == Some(guild)).cloned().collect();
    let children = |parent: Option<Id>| {
        let mut v: Vec<&Channel> = mine.iter().filter(|c| c.parent == parent && c.kind != ChannelKind::Category).collect();
        v.sort_by_key(|c| (matches!(c.kind, ChannelKind::Voice | ChannelKind::Stage), c.position, c.id.0));
        v
    };
    let mut categories: Vec<&Channel> = mine.iter().filter(|c| c.kind == ChannelKind::Category).collect();
    categories.sort_by_key(|c| (c.position, c.id.0));
    let mut ordered = children(None);
    for category in categories {
        ordered.push(category);
        ordered.extend(children(Some(category.id)));
    }
    let ordered: Vec<Channel> = ordered.into_iter().enumerate().map(|(position, c)| Channel { position: position as i32, ..c.clone() }).collect();
    for moved in &ordered {
        if let Some(channel) = i.channels.iter_mut().find(|c| c.id == moved.id) {
            channel.position = moved.position;
        }
    }
    ordered
}

pub(crate) fn guarded(i: &mut Inner, w: &GuardedWrite) -> Option<Vec<AppEvent>> {
    let path = w.path.split('?').next().unwrap_or_default();
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let num = |s: &str| s.parse::<u64>().ok().map(Id);
    let body = w.body.clone().unwrap_or(Value::Null);
    match (w.method.as_str(), parts.as_slice()) {
        ("POST", ["oauth2", "authorize"]) => authorize(i, query_id(&w.path, "client_id")?, body),
        ("PATCH", ["guilds", g, "channels"]) => {
            let g = num(g)?;
            owned(i, g)?;
            Some(vec![move_channels(i, g, &body)?])
        }
        ("POST", ["guilds", g, "roles"]) => {
            let g = num(g)?;
            owned(i, g)?;
            create_role(i, g, &body);
            Some(vec![publish_roles(i, g)])
        }
        ("DELETE", ["guilds", g, "roles", r]) => {
            let (g, r) = (num(g)?, num(r)?);
            owned(i, g)?;
            let list = role_list(i, g);
            let at = list.iter().position(|x| id_of(x) == r.0 && r != g)?;
            list.remove(at);
            for m in i.members.get_mut(&g).into_iter().flatten() {
                m.roles.retain(|x| *x != r);
            }
            Some(vec![publish_roles(i, g), members_event(i, g)])
        }
        ("PATCH", ["guilds", g, "roles", r, "members"]) => {
            let (g, r) = (num(g)?, num(r)?);
            owned(i, g)?;
            role_list(i, g).iter().find(|x| id_of(x) == r.0)?;
            for u in ids_of(&body["member_ids"]) {
                set_member(i, g, u, |roles| {
                    if !roles.contains(&r) {
                        roles.push(r);
                    }
                });
            }
            Some(vec![members_event(i, g)])
        }
        ("PATCH", ["guilds", g, "members", u]) => {
            let (g, u) = (num(g)?, num(u)?);
            owned(i, g)?;
            body.get("roles")?;
            set_member(i, g, u, |roles| *roles = ids_of(&body["roles"]))?;
            Some(vec![members_event(i, g)])
        }
        ("POST", ["channels", c, "messages", m, "crosspost"]) => {
            let (c, m) = (num(c)?, num(m)?);
            i.channels.iter().find(|x| x.id == c && x.kind == ChannelKind::Announcement)?;
            let msg = i.history.get_mut(&c)?.iter_mut().find(|x| x.id == m && x.flags & CROSSPOSTED == 0)?;
            msg.flags |= CROSSPOSTED;
            let published = msg.clone();
            let mut events = vec![AppEvent::MessageUpdate(published.clone())];
            events.extend(relay(i, &published));
            Some(events)
        }
        _ => None,
    }
}

fn query_id(path: &str, key: &str) -> Option<u64> {
    path.split_once('?')?.1.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == key)?.1.parse().ok()
}

fn install_permissions(i: &Inner, guild: Id) -> u64 {
    if owned(i, guild).is_some() {
        ADMINISTRATOR
    } else if guild == Id(100) {
        MANAGE_GUILD | (1 << 10) | (1 << 11)
    } else {
        0
    }
}

fn install_app(id: u64) -> Option<(&'static str, Value)> {
    let params = |scopes: &[&str], permissions: u64| json!({ "oauth2_install_params": { "scopes": scopes, "permissions": permissions.to_string() } });
    let bot: &[&str] = &["bot", "applications.commands"];
    let (name, types) = match id {
        9001 => ("Pixel Garden", json!({ "0": params(bot, (1 << 2) | (1 << 10) | (1 << 11) | (1 << 41)) })),
        9002 => ("Word Ladder", json!({ "0": params(bot, 1 << 11), "1": params(&["applications.commands"], 0) })),
        9003 => ("Tiny Racers", json!({ "0": params(bot, (1 << 11) | (1 << 54) | (1 << 60)) })),
        _ => return None,
    };
    Some((name, types))
}

pub(crate) fn install_directory(i: &Inner, path: &str) -> Option<Value> {
    if let Some(id) = path.strip_prefix("/applications/").and_then(|p| p.strip_suffix("/public")) {
        let id = id.parse().ok()?;
        let (name, types) = install_app(id)?;
        return Some(json!({ "id": id.to_string(), "name": name, "integration_types_config": types }));
    }
    if !path.starts_with("/oauth2/authorize?") {
        return None;
    }
    let id = query_id(path, "client_id")?;
    let (name, _) = install_app(id)?;
    let guilds: Vec<Value> = i.guilds.iter().map(|g| json!({ "id": g.id.0.to_string(), "name": g.name.to_string(), "permissions": install_permissions(i, g.id).to_string() })).collect();
    Some(json!({ "application": { "id": id.to_string(), "name": name, "icon": null }, "bot": { "public_flags": 0 }, "guilds": guilds }))
}

fn authorize(i: &mut Inner, app: u64, body: Value) -> Option<Vec<AppEvent>> {
    i.writes.authorizations.push((app, body.clone()));
    let (name, _) = install_app(app)?;
    if body["authorize"] != json!(true) || body["integration_type"] == json!(1) {
        return Some(Vec::new());
    }
    let guild = Id(body["guild_id"].as_str()?.parse().ok()?);
    let have = install_permissions(i, guild);
    let wanted: u64 = body["permissions"].as_str()?.parse().ok()?;
    if have & (ADMINISTRATOR | MANAGE_GUILD) == 0 || (have & ADMINISTRATOR == 0 && wanted & !have != 0) {
        return None;
    }
    let mut events = Vec::new();
    if !i.users.iter().any(|u| u.id == Id(app)) {
        let mut user = crate::user(0);
        user.id = Id(app);
        user.name = name.into();
        user.display_name = name.into();
        user.avatar = ImageRef::Default(1);
        user.bot = true;
        user.tag = None;
        user.tag_guild = None;
        user.name_style = None;
        user.decoration = None;
        i.users.push(user.clone());
        events.push(AppEvent::Users(vec![user]));
    }
    let members = i.members.entry(guild).or_default();
    if !members.iter().any(|m| m.user == Id(app)) {
        members.push(Member {
            user: Id(app),
            roles: Vec::new(),
            presence: Presence::Online,
            activity: None,
            nick: None,
            avatar: None,
            decoration: None,
            nameplate: None,
            joined_at: Some(now()),
            rejoined: false,
            premium_since: None,
        });
    }
    events.push(members_event(i, guild));
    Some(events)
}

fn follower_name(i: &Inner, source: Id) -> Option<String> {
    let channel = i.channels.iter().find(|c| c.id == source)?;
    let guild = i.guilds.iter().find(|g| Some(g.id) == channel.guild)?;
    Some(format!("{} #{}", guild.name, channel.name))
}

fn relay(i: &mut Inner, published: &Message) -> Vec<AppEvent> {
    let targets: Vec<Id> = i.writes.follows.iter().filter(|(source, _)| *source == published.channel).map(|(_, target)| *target).collect();
    let Some(name) = follower_name(i, published.channel) else { return Vec::new() };
    let author = Id(FOLLOWER_BASE + published.channel.0);
    let mut events = Vec::new();
    for channel in targets {
        if !i.users.iter().any(|u| u.id == author) {
            let mut user = crate::user(0);
            user.id = author;
            user.name = name.clone().into();
            user.display_name = name.clone().into();
            user.avatar = ImageRef::Default(1);
            user.bot = true;
            user.tag = None;
            user.tag_guild = None;
            user.name_style = None;
            user.decoration = None;
            i.users.push(user.clone());
            events.push(AppEvent::Users(vec![user]));
        }
        let copy = Message {
            id: i.live_id(),
            channel,
            author,
            timestamp: now(),
            content: published.content.clone(),
            embeds: published.embeds.clone(),
            attachments: published.attachments.clone(),
            flags: IS_CROSSPOST,
            ..Default::default()
        };
        crate::MockBackend::history(i, channel);
        i.history.entry(channel).or_default().push(copy.clone());
        events.push(AppEvent::MessageCreate(copy));
    }
    events
}

fn follow(i: &mut Inner, source: Id, target: Id) -> Option<Value> {
    i.channels.iter().find(|c| c.id == source && c.kind == ChannelKind::Announcement)?;
    let guild = i.channels.iter().find(|c| c.id == target && c.kind == ChannelKind::Text)?.guild?;
    owned(i, guild)?;
    if !i.writes.follows.contains(&(source, target)) {
        i.writes.follows.push((source, target));
    }
    Some(json!({ "channel_id": source.0.to_string(), "webhook_id": (FOLLOWER_BASE + target.0).to_string() }))
}

fn webhooks(i: &Inner, call: &phoenix_api::rest::guild_server::ServerCall, guild: Id) -> Value {
    let mut list = crate::server_mock::reply(call).as_array().cloned().unwrap_or_default();
    for (source, target) in &i.writes.follows {
        if !i.channels.iter().any(|c| c.id == *target && c.guild == Some(guild)) {
            continue;
        }
        let Some(name) = follower_name(i, *source) else { continue };
        list.push(json!({ "id": (FOLLOWER_BASE + target.0).to_string(), "type": 2, "name": name, "channel_id": target.0.to_string(), "avatar": null,
            "source_channel": { "id": source.0.to_string() }, "user": { "id": ME.0.to_string() } }));
    }
    Value::Array(list)
}

fn owned(i: &Inner, guild: Id) -> Option<()> {
    i.guilds.iter().any(|g| g.id == guild && g.owner == Some(ME)).then_some(())
}

fn seed_events() -> Vec<GuildEvent> {
    let now = now();
    vec![
        GuildEvent {
            id: Id(9_000_001),
            name: "Community game night".into(),
            description: "Bring a friend, we play until midnight.".into(),
            start: now + 2 * 86_400,
            status: 1,
            location: Some("Voice lounge".into()),
            user_count: 12,
            ..Default::default()
        },
        GuildEvent { id: Id(9_000_002), name: "Release party".into(), start: now - 600, status: 2, user_count: 31, ..Default::default() },
    ]
}

pub(crate) fn events(i: &mut Inner, guild: Id) -> Vec<GuildEvent> {
    i.writes.events.entry(guild).or_insert_with(seed_events).clone()
}

fn edit_event(ev: &mut GuildEvent, body: &Value) {
    let text = |k: &str| body.get(k).map(|v| v.as_str().unwrap_or_default().to_owned());
    let time = |k: &str| body.get(k).map(|v| v.as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|d| d.timestamp()));
    if let Some(v) = text("name") {
        ev.name = v;
    }
    if let Some(v) = text("description") {
        ev.description = v;
    }
    if let Some(Some(v)) = time("scheduled_start_time") {
        ev.start = v;
    }
    if let Some(v) = time("scheduled_end_time") {
        ev.end = v;
    }
    if let Some(v) = body.get("channel_id") {
        ev.channel = v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_u64()).map(Id);
    }
    if let Some(v) = body.get("entity_metadata") {
        ev.location = v.get("location").and_then(Value::as_str).map(str::to_owned);
    }
    if let Some(v) = body.get("recurrence_rule") {
        ev.recurrence = (!v.is_null()).then(|| v.clone());
    }
}

pub(crate) fn action(i: &mut Inner, req: &ActionRequest) -> (Option<Value>, Vec<AppEvent>) {
    use AdminCall as C;
    let none = (None, Vec::new());
    match req {
        ActionRequest::CreateEvent { guild, name, description, start_unix, end_unix, place, recurrence, .. } => {
            let id = i.live_id();
            let (channel, location) = match place {
                EventPlace::Voice(c) | EventPlace::Stage(c) => (Some(*c), None),
                EventPlace::External(l) => (None, Some(l.clone())),
            };
            events(i, *guild);
            i.writes.events.entry(*guild).or_default().push(GuildEvent {
                id,
                name: name.clone(),
                description: description.clone(),
                start: *start_unix as i64,
                end: end_unix.map(|e| e as i64),
                status: 1,
                channel,
                location,
                creator: Some(ME),
                recurrence: recurrence.clone(),
                ..Default::default()
            });
            (Some(json!({ "id": id.0.to_string() })), Vec::new())
        }
        ActionRequest::SetRole { guild, user, role, add } => {
            let role = *role;
            set_member(i, *guild, *user, |roles| {
                roles.retain(|r| *r != role);
                if *add {
                    roles.push(role);
                }
            });
            (None, vec![members_event(i, *guild)])
        }
        ActionRequest::SetMemberRoles { guild, user, roles } => {
            set_member(i, *guild, *user, |r| *r = roles.clone());
            (None, vec![members_event(i, *guild)])
        }
        ActionRequest::Admin(call) | ActionRequest::AdminMfa(call, _, _) => match call {
            C::FollowChannel { channel, webhook_channel } => (follow(i, Id(channel.0), Id(webhook_channel.0)), Vec::new()),
            C::Server(server @ phoenix_api::rest::guild_server::ServerCall::Webhooks { guild }) => (Some(webhooks(i, server, Id(guild.0))), Vec::new()),
            C::Roles { guild } => (Some(Value::Array(role_list(i, Id(guild.0)).clone())), Vec::new()),
            C::RoleMemberCounts { guild } => {
                let mut counts: HashMap<String, u64> = HashMap::new();
                for r in i.members.get(&Id(guild.0)).into_iter().flatten().flat_map(|m: &Member| &m.roles) {
                    *counts.entry(r.0.to_string()).or_default() += 1;
                }
                (Some(json!(counts)), Vec::new())
            }
            C::RoleMemberIds { guild, role } => {
                let ids: Vec<String> = i.members.get(&Id(guild.0)).into_iter().flatten().filter(|m| m.roles.iter().any(|r| r.0 == role.0)).map(|m| m.user.0.to_string()).collect();
                (Some(json!(ids)), Vec::new())
            }
            C::EditRole { guild, role, .. } => {
                let g = Id(guild.0);
                let Some(body) = phoenix_api::rest::guild_manage::build(call).body else { return none };
                let Some(r) = role_list(i, g).iter_mut().find(|r| id_of(r) == role.0) else { return none };
                merge(r, &body);
                if let Some(primary) = body["colors"]["primary_color"].as_u64() {
                    r["color"] = json!(primary);
                }
                let out = r.clone();
                (Some(out), vec![publish_roles(i, g)])
            }
            C::EventRsvp { guild, event, interested } => {
                let (g, e) = (Id(guild.0), Id(event.0));
                events(i, g);
                let changed = if *interested { i.writes.rsvps.insert(e) } else { i.writes.rsvps.remove(&e) };
                if changed && let Some(ev) = i.writes.events.get_mut(&g).and_then(|l| l.iter_mut().find(|x| x.id == e)) {
                    ev.user_count = if *interested { ev.user_count + 1 } else { ev.user_count.saturating_sub(1) };
                }
                (Some(Value::Null), Vec::new())
            }
            C::EditEvent { guild, event, body } => {
                let g = Id(guild.0);
                events(i, g);
                if let Some(ev) = i.writes.events.get_mut(&g).and_then(|l| l.iter_mut().find(|x| x.id.0 == event.0)) {
                    edit_event(ev, body);
                }
                (Some(Value::Null), Vec::new())
            }
            C::DeleteEvent { guild, event } => {
                let g = Id(guild.0);
                events(i, g);
                if let Some(l) = i.writes.events.get_mut(&g) {
                    l.retain(|x| x.id.0 != event.0);
                }
                i.writes.rsvps.remove(&Id(event.0));
                (Some(Value::Null), Vec::new())
            }
            C::MyEventRsvps { guild } => {
                let mine: Vec<Value> = events(i, Id(guild.0))
                    .iter()
                    .filter(|e| i.writes.rsvps.contains(&e.id))
                    .map(|e| json!({ "guild_scheduled_event_id": e.id.0.to_string(), "response": 1 }))
                    .collect();
                (Some(Value::Array(mine)), Vec::new())
            }
            _ => none,
        },
        _ => none,
    }
}

pub(crate) fn invite(i: &Inner, code: &str) -> Option<InvitePreview> {
    let found = match code.strip_prefix("phoenix") {
        Some(n) => n.parse::<u64>().ok().and_then(|n| i.channels.iter().find(|c| c.id == Id(n))),
        None => None,
    };
    let (guild, name, icon, channel) = match found {
        Some(c) => {
            let g = i.guilds.iter().find(|g| Some(g.id) == c.guild)?;
            (g.id, g.name.clone(), g.icon.clone(), Some((c.id, c.name.clone())))
        }
        None if code == JOIN_INVITE => (JOIN_GUILD, "Ferris Lounge".into(), ImageRef::Default(3), None),
        None => return None,
    };
    Some(InvitePreview {
        code: code.to_owned().into(),
        guild: Some(guild),
        guild_name: name,
        guild_icon: Some(icon),
        channel_id: channel.as_ref().map(|c| c.0),
        channel_name: channel.map(|c| c.1),
        online: 42,
        members: 128,
        ..Default::default()
    })
}

pub(crate) fn join(i: &mut Inner, code: &str) -> Option<(Value, Vec<AppEvent>)> {
    let p = invite(i, code)?;
    let gid = p.guild?;
    let reply = json!({ "code": code, "guild": { "id": gid.0.to_string(), "name": p.guild_name.to_string() } });
    if i.guilds.iter().any(|g| g.id == gid) {
        return Some((reply, Vec::new()));
    }
    let channel = Channel {
        id: Id(gid.0 * 10 + 1),
        guild: Some(gid),
        parent: None,
        name: "general".into(),
        topic: None,
        kind: ChannelKind::Text,
        position: 0,
        unread: false,
        muted: false,
        mentions: 0,
        voice_users: vec![],
    };
    let guild = Guild {
        id: gid,
        name: p.guild_name.clone(),
        acronym: crate::acronym(&p.guild_name),
        icon: ImageRef::Default(3),
        unread: false,
        mentions: 0,
        banner_color: None,
        owner: None,
        discoverable: false,
        community: false,
        boosts: 0,
        boost_tier: 0,
        afk_channel: None,
        system_channel: Some(channel.id),
        system_channel_flags: 0,
        rules_channel: None,
        member_count: Some(p.members),
        splash: None,
        age_restricted: false,
    };
    let me = Member {
        user: ME,
        roles: Vec::new(),
        presence: Presence::Online,
        activity: None,
        nick: None,
        avatar: None,
        decoration: None,
        nameplate: None,
        joined_at: None,
        rejoined: false,
        premium_since: None,
    };
    i.history.insert(channel.id, Vec::new());
    i.guilds.insert(0, guild.clone());
    i.channels.push(channel.clone());
    i.members.insert(gid, vec![me]);
    i.roles.push((gid, Vec::new()));
    Some((reply, vec![AppEvent::GuildCreate { guild, channels: vec![channel], roles: Vec::new() }]))
}

pub(crate) fn owned_collectibles() -> Vec<Collectible> {
    let item = |sku: u64, kind: Kind, name: &str, icon: &str| {
        let art = phoenix_theme::icons::path(icon);
        Collectible {
            sku,
            kind,
            name: name.to_owned().into(),
            preview: Some(art.clone()),
            full: None,
            effects: match kind {
                Kind::Effect => vec![EffectLayer { src: art, looping: true, start: 0, duration: 4000, loop_delay: 0, z: 0, x: 0., y: 0. }],
                _ => Vec::new(),
            },
            frame: None,
            persistent: false,
            static_frame: None,
        }
    };
    vec![
        item(9001, Kind::Decoration, "Demo decoration", "star"),
        item(9002, Kind::Effect, "Demo effect", "star"),
        item(9003, Kind::Frame, "Demo frame", "star"),
        item(9004, Kind::Nameplate, "Demo nameplate", "star"),
    ]
}

pub(crate) fn profile(i: &mut Inner, patch: &ProfilePatch) -> Vec<AppEvent> {
    if let Some(bio) = &patch.bio {
        i.writes.bio = Some(bio.clone());
    }
    if let Some(pronouns) = &patch.pronouns {
        i.writes.pronouns = Some(pronouns.clone());
    }
    if let Some(banner) = &patch.banner {
        i.writes.banner_removed = banner.is_none();
        i.writes.banner = banner.clone();
    }
    let owned = owned_collectibles();
    if let Some(sku) = patch.decoration {
        i.writes.applied.decoration = sku;
    }
    if let Some(sku) = patch.nameplate {
        i.writes.applied.nameplate = sku;
    }
    if let Some(skus) = &patch.collectibles {
        i.writes.applied.profile = skus.iter().filter_map(|s| owned.iter().find(|c| c.sku == *s).map(|c| (c.kind.type_id(), *s))).collect();
    }
    if patch.display_name.is_none() && patch.avatar != Some(None) && patch.decoration.is_none() && patch.nameplate.is_none() {
        return Vec::new();
    }
    let preview = |sku: Option<u64>| owned.iter().find(|c| Some(c.sku) == sku).and_then(|c| c.preview.clone());
    let Some(me) = i.users.iter_mut().find(|u| u.id == ME) else { return Vec::new() };
    if let Some(name) = &patch.display_name {
        me.display_name = if name.is_empty() { me.name.clone() } else { name.clone().into() };
    }
    if patch.avatar == Some(None) {
        me.avatar = ImageRef::Default(0);
    }
    if let Some(sku) = patch.decoration {
        me.decoration = preview(sku);
    }
    if let Some(sku) = patch.nameplate {
        me.nameplate = preview(sku).map(|u| (u, None));
    }
    vec![AppEvent::Users(vec![me.clone()]), AppEvent::MeUpdate(me.clone())]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MockBackend;
    use phoenix_api::models::Snowflake;
    use phoenix_api::rest::guild_manage::RoleEdit;
    use phoenix_backend::backend::Backend;
    use phoenix_backend::types::actions::ActionReply;
    use phoenix_backend::types::commands::{ParityReply, ParityRequest};
    use phoenix_backend::types::home::{NavReply, NavRequest};

    const G: Id = Id(101);
    const SG: Snowflake = Snowflake(101);

    fn admin(b: &MockBackend, c: AdminCall) -> Value {
        match futures::executor::block_on(b.action(ActionRequest::Admin(c))).unwrap() {
            ActionReply::Json(v) => v,
            _ => Value::Null,
        }
    }

    fn write(b: &MockBackend, w: GuardedWrite) -> bool {
        futures::executor::block_on(b.guarded_write(w)).is_ok()
    }

    fn role(b: &MockBackend, name: &str) -> Option<Value> {
        admin(b, AdminCall::Roles { guild: SG }).as_array().unwrap().iter().find(|r| r["name"] == name).cloned()
    }

    #[test]
    fn a_saved_collectible_shows_on_the_profile() {
        let b = MockBackend::new();
        let patch = ProfilePatch { decoration: Some(Some(9001)), nameplate: Some(Some(9004)), collectibles: Some(vec![9002, 9003]), ..Default::default() };
        futures::executor::block_on(b.update_profile(None, patch)).unwrap();
        let p = futures::executor::block_on(b.user_profile(crate::ME, None)).unwrap();
        assert_eq!((p.applied.decoration, p.applied.nameplate), (Some(9001), Some(9004)));
        assert_eq!((p.effect_sku, p.frame_sku), (Some(9002), Some(9003)));
        assert!(p.decoration.is_some());
        let off = ProfilePatch { decoration: Some(None), collectibles: Some(Vec::new()), ..Default::default() };
        futures::executor::block_on(b.update_profile(None, off)).unwrap();
        let p = futures::executor::block_on(b.user_profile(crate::ME, None)).unwrap();
        assert_eq!((p.decoration, p.effect_sku, p.applied.decoration), (None, None, None));
    }

    #[test]
    fn roles_can_be_created_edited_assigned_and_deleted() {
        let b = MockBackend::synchronous();
        assert!(write(&b, GuardedWrite::create_role(G.0, "new role")));
        let id = id_of(&role(&b, "new role").unwrap());
        let edit = RoleEdit { name: Some("Testers".into()), color: Some(0x123456), permissions: Some(8), ..Default::default() };
        admin(&b, AdminCall::EditRole { guild: SG, role: Snowflake(id), edit });
        let r = role(&b, "Testers").unwrap();
        assert_eq!((r["color"].as_u64(), r["permissions"].as_str()), (Some(0x123456), Some("8")));
        assert!(write(&b, GuardedWrite::add_role_members(G.0, id, &[ME.0])));
        assert_eq!(admin(&b, AdminCall::RoleMemberCounts { guild: SG })[id.to_string()], 1);
        assert_eq!(admin(&b, AdminCall::RoleMemberIds { guild: SG, role: Snowflake(id) }), json!([ME.0.to_string()]));
        assert!(write(&b, GuardedWrite::delete_role(G.0, id)));
        assert!(role(&b, "Testers").is_none());
        assert_eq!(admin(&b, AdminCall::RoleMemberCounts { guild: SG }).get(id.to_string()), None);
    }

    #[test]
    fn role_writes_need_ownership_and_account_writes_stay_refused() {
        let b = MockBackend::synchronous();
        assert!(!write(&b, GuardedWrite::create_role(100, "nope")));
        assert!(!write(&b, GuardedWrite::change_password("a", "b")));
    }

    #[test]
    fn channels_move_only_in_an_owned_server() {
        let b = MockBackend::synchronous();
        let channels = |b: &MockBackend| b.inner.lock().unwrap().channels.iter().filter(|c| c.guild == Some(Id(101))).cloned().collect::<Vec<_>>();
        let list = channels(&b);
        let text = list.iter().find(|c| c.kind == ChannelKind::Text && c.parent.is_some()).unwrap().clone();
        let body = json!([{ "id": text.id.0.to_string(), "position": 40, "parent_id": null }]);
        assert!(write(&b, GuardedWrite::batch_channel_update(101, body.clone())));
        let moved = channels(&b).into_iter().find(|c| c.id == text.id).unwrap();
        assert_eq!((moved.position, moved.parent), (0, None));
        assert!(!write(&b, GuardedWrite::batch_channel_update(100, body)));
        assert!(!write(&b, GuardedWrite::batch_channel_update(101, json!([{ "id": "1", "position": 0 }]))));
    }

    #[test]
    fn created_events_are_listed_and_keep_the_interest() {
        let b = MockBackend::synchronous();
        let req = ActionRequest::CreateEvent { guild: G, name: "Demo night".into(), description: String::new(), start_unix: 2_000_000_000, end_unix: None, place: EventPlace::External("Here".into()), recurrence: None, image: None };
        let ActionReply::Json(v) = futures::executor::block_on(b.action(req)).unwrap() else { panic!("no id") };
        let id = id_of(&v);
        admin(&b, AdminCall::EventRsvp { guild: SG, event: Snowflake(id), interested: true });
        let ParityReply::Events(list) = futures::executor::block_on(b.parity(ParityRequest::ScheduledEvents { guild: G })).unwrap() else { panic!("no events") };
        assert!(list.iter().any(|e| e.id.0 == id && e.name == "Demo night" && e.user_count == 1));
        assert_eq!(admin(&b, AdminCall::MyEventRsvps { guild: SG })[0]["guild_scheduled_event_id"], id.to_string());
    }

    #[test]
    fn events_are_edited_and_cancelled() {
        let b = MockBackend::synchronous();
        let list = || {
            let ParityReply::Events(list) = futures::executor::block_on(b.parity(ParityRequest::ScheduledEvents { guild: G })).unwrap() else { panic!("no events") };
            list
        };
        let first = list()[0].clone();
        let body = json!({ "name": "Renamed", "description": "New", "scheduled_start_time": "2033-05-18T03:33:20.000Z", "entity_type": 3, "channel_id": null, "entity_metadata": { "location": "Paris" }, "recurrence_rule": { "frequency": 3 } });
        admin(&b, AdminCall::EditEvent { guild: SG, event: Snowflake(first.id.0), body });
        let got = list().into_iter().find(|e| e.id == first.id).unwrap();
        assert_eq!((got.name.as_str(), got.description.as_str(), got.start, got.location.as_deref(), got.channel), ("Renamed", "New", 2_000_000_000, Some("Paris"), None));
        assert_eq!((got.end, got.user_count), (first.end, first.user_count));
        assert!(got.recurrence.is_some());
        let before = list().len();
        admin(&b, AdminCall::DeleteEvent { guild: SG, event: Snowflake(first.id.0) });
        assert!(list().len() == before - 1 && list().iter().all(|e| e.id != first.id));
    }

    #[test]
    fn invite_links_resolve_and_join_a_new_server() {
        let b = MockBackend::synchronous();
        let nav = |r| futures::executor::block_on(b.nav(r));
        let NavReply::Invite(p) = nav(NavRequest::FetchInvite("phoenix1018".into())).unwrap() else { panic!("no preview") };
        assert_eq!(p.guild, Some(G));
        assert!(nav(NavRequest::FetchInvite("phoenix1".into())).is_err());
        assert!(nav(NavRequest::AcceptInvite(JOIN_INVITE.into(), "Join Guild")).is_ok());
        assert!(b.inner.lock().unwrap().guilds.iter().any(|g| g.id == JOIN_GUILD));
    }

    #[test]
    fn published_announcements_are_marked_once() {
        let b = MockBackend::synchronous();
        let (c, m) = {
            let mut i = b.inner.lock().unwrap();
            let c = i.channels.iter().find(|c| c.kind == ChannelKind::Announcement).unwrap().id;
            let m = MockBackend::history(&mut i, c).last().unwrap().id;
            (c, m)
        };
        assert!(write(&b, GuardedWrite::crosspost(c.0, m.0)));
        assert!(!write(&b, GuardedWrite::crosspost(c.0, m.0)));
        assert!(b.inner.lock().unwrap().history[&c].iter().any(|x| x.id == m && x.flags & CROSSPOSTED != 0));
    }

    #[test]
    fn followed_announcements_are_listed_and_relayed() {
        use phoenix_api::rest::guild_server::ServerCall;
        let b = MockBackend::synchronous();
        let (source, target, message) = {
            let mut i = b.inner.lock().unwrap();
            let source = i.channels.iter().find(|c| c.guild == Some(G) && c.kind == ChannelKind::Announcement).unwrap().id;
            let target = i.channels.iter().find(|c| c.guild == Some(G) && c.kind == ChannelKind::Text).unwrap().id;
            let message = MockBackend::history(&mut i, source).last().unwrap().id;
            (source, target, message)
        };
        admin(&b, AdminCall::FollowChannel { channel: Snowflake(source.0), webhook_channel: Snowflake(target.0) });
        let hooks = admin(&b, AdminCall::Server(ServerCall::Webhooks { guild: SG }));
        let id = target.0.to_string();
        assert_eq!(hooks.as_array().unwrap().iter().filter(|w| w["type"] == 2 && w["channel_id"] == id).count(), 1);
        assert!(write(&b, GuardedWrite::crosspost(source.0, message.0)));
        let i = b.inner.lock().unwrap();
        let (published, copy) = (i.history[&source].iter().find(|m| m.id == message).unwrap(), i.history[&target].last().unwrap());
        assert_eq!((&copy.content, copy.flags), (&published.content, IS_CROSSPOST));
        assert!(i.users.iter().any(|u| u.id == copy.author && u.name.ends_with("#announcements")));
    }

    #[test]
    fn removing_the_avatar_and_banner_is_kept() {
        let b = MockBackend::synchronous();
        let patch = ProfilePatch { avatar: Some(None), banner: Some(None), ..Default::default() };
        futures::executor::block_on(b.update_profile(None, patch)).unwrap();
        assert!(futures::executor::block_on(b.user_profile(ME, None)).unwrap().banner.is_none());
        assert!(b.inner.lock().unwrap().users.iter().any(|u| u.id == ME && u.avatar == ImageRef::Default(0)));
    }

    #[test]
    fn profile_changes_are_kept() {
        let b = MockBackend::synchronous();
        let patch = ProfilePatch { display_name: Some("Renamed".into()), bio: Some("New bio".into()), ..Default::default() };
        futures::executor::block_on(b.update_profile(None, patch)).unwrap();
        let p = futures::executor::block_on(b.user_profile(ME, None)).unwrap();
        assert_eq!(p.bio, "New bio");
        assert!(b.inner.lock().unwrap().users.iter().any(|u| u.id == ME && u.display_name == "Renamed"));
    }
}
