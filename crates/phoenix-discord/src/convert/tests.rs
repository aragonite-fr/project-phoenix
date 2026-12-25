use super::*;
use phoenix_api::gateway::events::parse_dispatch;

const FIX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../phoenix-api/tests/fixtures/");

fn ev(name: &str, file: &str) -> GatewayEvent {
    let raw = std::fs::read_to_string(format!("{FIX}{file}")).unwrap();
    parse_dispatch(name, &raw)
}

fn ready_cache() -> (Cache, Box<Ready>) {
    let cache = Cache::default();
    let e = ev("READY", "ready_user.json");
    cache.apply(&e);
    let GatewayEvent::Ready(r) = e else { panic!("not ready") };
    (cache, r)
}

#[test]
fn ready_builds_guilds_and_dms() {
    let (cache, r) = ready_cache();
    let prefs = Prefs::from_ready(&r);
    let d = build_ready(&cache, &r, &prefs);
    assert_eq!(d.me.display_name.as_ref(), "Phoenix");
    assert!(d.guilds.iter().any(|g| g.name.as_ref() == "Rustaceans"));
    assert_eq!(d.dm_channels.len(), 2);
    assert_eq!(d.dm_channels[0].id, Id(900000000000000001));
    assert!(d.dm_channels.iter().all(|c| c.guild.is_none() && !c.voice_users.is_empty()));
    let me = &d.users.iter().find(|u| u.id == d.me.id).unwrap().avatar;
    assert!(matches!(me, phoenix_model::ImageRef::Url(u) if u.contains("size=128")));
}

#[test]
fn message_create_maps() {
    let (cache, r) = ready_cache();
    let mut a = Adapter::new(r.user.id, Prefs::from_ready(&r));
    let e = ev("MESSAGE_CREATE", "message_create.json");
    cache.apply(&e);
    let out = a.map(&cache, &e);
    let m = out.iter().find_map(|x| match x { AppEvent::MessageCreate(m) => Some(m), _ => None }).unwrap();
    assert_eq!(m.id, Id(700000000000000051));
    assert!(m.attachments[0].is_image && !m.attachments[0].url.is_empty());
    assert!(out.iter().any(|x| matches!(x, AppEvent::Users(u) if u.iter().any(|u| u.name.as_ref() == "bob"))));
}

#[test]
fn member_list_update_maps() {
    let (cache, r) = ready_cache();
    let mut a = Adapter::new(r.user.id, Prefs::from_ready(&r));
    let e = ev("GUILD_MEMBER_LIST_UPDATE", "member_list_update.json");
    cache.apply(&e);
    let out = a.map(&cache, &e);
    let ms = out.iter().find_map(|x| match x { AppEvent::GuildMembers { members, .. } => Some(members), _ => None }).unwrap();
    assert_eq!(ms[0].presence, phoenix_model::Presence::Idle);
    assert!(ms.len() == 1 || (ms.len() == 2 && ms[1].user == Id(r.user.id.0)));
}

#[test]
fn read_state_and_proto_order() {
    let rs = serde_json::json!({"entries": [{"id": "5", "last_message_id": "10", "mention_count": 2}]});
    let m = parse_read_state(Some(&rs));
    assert_eq!(m[&5], ReadMark { last_read: 10, mentions: 2 });
    let mut folder = vec![0x0a, 16];
    folder.extend(7u64.to_le_bytes());
    folder.extend(3u64.to_le_bytes());
    let mut gf = vec![0x0a, folder.len() as u8];
    gf.extend(folder);
    let mut top = vec![0x72, gf.len() as u8];
    top.extend(gf);
    let b64 = base64::engine::general_purpose::STANDARD.encode(top);
    assert_eq!(guild_order_from_proto(&b64), Some(vec![7, 3]));
}

#[test]
fn guild_resource_channels_are_listed_but_not_unread() {
    let (cache, r) = ready_cache();
    let g = r.guilds.iter().find(|g| !g.unavailable).unwrap().id;
    let raw = format!(
        r#"{{"id":"700000000000000077","type":0,"guild_id":"{g}","name":"guide-page","position":0,"flags":128,"last_message_id":"700000000000000099"}}"#
    );
    cache.apply(&parse_dispatch("CHANNEL_CREATE", &raw));
    let mut prefs = Prefs::from_ready(&r);
    let chs = guild_channels(&cache, g, &prefs.ctx());
    let c = chs.iter().find(|c| c.id == Id(700000000000000077)).expect("resource channel listed");
    assert!(!c.unread && c.mentions == 0);
    prefs.mutes.opt_in.insert(g.0);
    let chs = guild_channels(&cache, g, &prefs.ctx());
    assert!(!chs.iter().any(|c| c.id == Id(700000000000000077)));
}

#[test]
fn voice_channel_chat_keeps_its_mentions_but_never_reads_as_unread() {
    let (cache, r) = ready_cache();
    let g = r.guilds.iter().find(|g| !g.unavailable).unwrap().id;
    let raw = format!(r#"{{"id":"700000000000000078","type":2,"guild_id":"{g}","name":"campfire","position":0,"last_message_id":"700000000000000099"}}"#);
    cache.apply(&parse_dispatch("CHANNEL_CREATE", &raw));
    let mut prefs = Prefs::from_ready(&r);
    prefs.reads.insert(700000000000000078, ReadMark { last_read: 700000000000000090, mentions: 1 });
    let ch = cache.channel(api::Snowflake(700000000000000078)).expect("voice channel cached");
    assert_eq!(prefs.ctx().unread(&ch), (false, 1));
    prefs.reads.insert(700000000000000078, ReadMark { last_read: 700000000000000090, mentions: 0 });
    assert_eq!(prefs.ctx().unread(&ch), (false, 0));
}

#[test]
fn opt_in_channel_overrides_are_followed() {
    let v = serde_json::json!([{
        "guild_id": "1",
        "flags": 16384,
        "channel_overrides": [
            { "channel_id": "10", "flags": 4096, "muted": false },
            { "channel_id": "11", "flags": 0, "muted": true }
        ]
    }]);
    let m = parse_mutes(Some(&v));
    assert!(m.opt_in.contains(&1));
    assert!(m.opted_in.contains(&10));
    assert!(!m.opted_in.contains(&11));
    assert!(m.channels.contains(&11));
    let mut m = m;
    m.apply_guild_entry(1, &serde_json::json!({ "guild_id": "1", "channel_overrides": [{ "channel_id": "10", "flags": 0 }] }));
    assert!(!m.opted_in.contains(&10));
}

#[test]
fn late_sync_of_the_previous_channel_is_not_shown() {
    let (cache, r) = ready_cache();
    let mut a = Adapter::new(r.user.id, Prefs::from_ready(&r));
    let g = "300000000000000001";
    for (c, ow) in [("700000000000000081", "[]"), ("700000000000000082", r#"[{"id":"300000000000000001","type":0,"allow":"0","deny":"1024"}]"#)] {
        let raw = format!(r#"{{"id":"{c}","type":0,"guild_id":"{g}","name":"c","position":0,"permission_overwrites":{ow}}}"#);
        cache.apply(&parse_dispatch("CHANNEL_CREATE", &raw));
    }
    let sync = |list: &str, user: &str| {
        let raw = format!(
            r#"{{"guild_id":"{g}","id":"{list}","groups":[{{"id":"online","count":1}}],"ops":[{{"op":"SYNC","range":[0,99],"items":[
            {{"group":{{"id":"online"}}}},
            {{"member":{{"user":{{"id":"{user}","username":"u","discriminator":"0"}},"roles":[],"presence":{{"status":"online"}}}}}}]}}]}}"#
        );
        parse_dispatch("GUILD_MEMBER_LIST_UPDATE", &raw)
    };
    let rows_of = |out: &[AppEvent]| {
        out.iter().find_map(|x| match x {
            AppEvent::MemberListRows { rows, .. } => Some(rows.iter().filter_map(|r| match r {
                phoenix_backend::types::presence::ListEntry::Member(m, _) => Some(m.user.0),
                _ => None,
            }).collect::<Vec<_>>()),
            _ => None,
        })
    };
    a.show_list(&cache, api::Snowflake(700000000000000082));
    assert!(a.show_list(&cache, api::Snowflake(700000000000000081)).is_empty());
    let open = a.map(&cache, &sync("everyone", "200000000000000011"));
    assert_eq!(rows_of(&open), Some(vec![200000000000000011]));
    let late = a.map(&cache, &sync("1834083668", "200000000000000012"));
    assert_eq!(rows_of(&late), None);
    let back = a.show_list(&cache, api::Snowflake(700000000000000082));
    assert_eq!(rows_of(&back), Some(vec![200000000000000012]));
}

#[test]
fn member_lists_of_unsubscribed_guilds_are_dropped_until_the_next_sync() {
    let (cache, r) = ready_cache();
    let mut a = Adapter::new(r.user.id, Prefs::from_ready(&r));
    let g = "300000000000000001";
    let raw = format!(r#"{{"id":"700000000000000081","type":0,"guild_id":"{g}","name":"c","position":0,"permission_overwrites":[]}}"#);
    cache.apply(&parse_dispatch("CHANNEL_CREATE", &raw));
    let sync = |user: &str| {
        let raw = format!(
            r#"{{"guild_id":"{g}","id":"everyone","groups":[{{"id":"online","count":1}}],"ops":[{{"op":"SYNC","range":[0,99],"items":[
            {{"group":{{"id":"online"}}}},
            {{"member":{{"user":{{"id":"{user}","username":"u","discriminator":"0"}},"roles":[],"presence":{{"status":"online"}}}}}}]}}]}}"#
        );
        parse_dispatch("GUILD_MEMBER_LIST_UPDATE", &raw)
    };
    let has_rows = |out: &[AppEvent]| out.iter().any(|x| matches!(x, AppEvent::MemberListRows { .. }));
    a.show_list(&cache, api::Snowflake(700000000000000081));
    assert!(has_rows(&a.map(&cache, &sync("200000000000000011"))));
    a.forget_lists(&[api::Snowflake(300000000000000001)]);
    assert!(a.lists.is_empty());
    assert!(!has_rows(&a.show_list(&cache, api::Snowflake(700000000000000081))));
    assert!(has_rows(&a.map(&cache, &sync("200000000000000012"))));
}

#[test]
fn attachment_spoilers_from_flag_or_prefix() {
    let m: phoenix_api::models::Message = serde_json::from_value(serde_json::json!({
        "id": "5", "channel_id": "7", "content": "", "timestamp": "2026-11-24T15:00:00+00:00",
        "author": {"id": "1", "username": "me"},
        "attachments": [
            {"id": "1", "filename": "a.png", "size": 3, "url": "https://cdn.discordapp.com/a.png", "proxy_url": "https://media.discordapp.net/a.png", "content_type": "image/png", "flags": 8},
            {"id": "2", "filename": "SPOILER_b.png", "size": 3, "url": "https://cdn.discordapp.com/b.png", "proxy_url": "https://media.discordapp.net/b.png", "content_type": "image/png"},
            {"id": "3", "filename": "c.png", "size": 3, "url": "https://cdn.discordapp.com/c.png", "proxy_url": "https://media.discordapp.net/c.png", "content_type": "image/png"}
        ]
    }))
    .unwrap();
    let out = message(&m);
    let s: Vec<bool> = out.attachments.iter().map(|a| a.is_spoiler()).collect();
    assert_eq!(s, [true, true, false]);
}

fn members_of(out: &[AppEvent]) -> Option<&Vec<phoenix_model::Member>> {
    out.iter().rev().find_map(|x| match x {
        AppEvent::GuildMembers { members, .. } => Some(members),
        _ => None,
    })
}

#[test]
fn authors_keep_their_member_through_history_live_messages_and_reconnects() {
    let (cache, r) = ready_cache();
    let mut a = Adapter::new(r.user.id, Prefs::from_ready(&r));
    let g = api::Snowflake(300000000000000001);
    let bob = api::Snowflake(200000000000000003);
    let carol = api::Snowflake(200000000000000009);
    let colored = api::Snowflake(500000000000000001);

    let (out, missing) = a.note_authors(&cache, g, [bob, carol]);
    assert!(out.is_empty());
    assert_eq!(missing, vec![bob, carol]);

    let list = ev("GUILD_MEMBER_LIST_UPDATE", "member_list_update.json");
    cache.apply(&list);
    let out = a.map(&cache, &list);
    assert!(members_of(&out).is_none_or(|ms| !ms.iter().any(|m| m.user == id(bob))));

    let create = ev("MESSAGE_CREATE", "message_create.json");
    cache.apply(&create);
    assert!(cache.member(g, bob).is_some_and(|m| m.roles.contains(&colored)));
    a.map(&cache, &create);
    let (out, missing) = a.note_authors(&cache, g, [bob]);
    assert!(missing.is_empty());
    let ms = members_of(&out).expect("bob's member reaches the app");
    assert!(ms.iter().any(|m| m.user == id(bob) && m.roles.contains(&id(colored))));

    let (out, _) = a.note_authors(&cache, g, [bob]);
    assert!(out.is_empty());

    let chunk = parse_dispatch(
        "GUILD_MEMBERS_CHUNK",
        r#"{"guild_id":"300000000000000001","members":[{"user":{"id":"200000000000000009","username":"carol","discriminator":"0"},"roles":["500000000000000001"],"joined_at":"2021-01-01T00:00:00+00:00","deaf":false,"mute":false}],"chunk_index":0,"chunk_count":1}"#,
    );
    cache.apply(&chunk);
    let out = a.map(&cache, &chunk);
    let ms = members_of(&out).unwrap();
    assert!(ms.iter().any(|m| m.user == id(bob)) && ms.iter().any(|m| m.user == id(carol)));

    let out = a.map(&cache, &list);
    let ms = members_of(&out).unwrap();
    assert!(ms.iter().any(|m| m.user == id(bob)) && ms.iter().any(|m| m.user == id(carol)));

    let authors = a.take_authors();
    assert!(authors.get(&g.0).is_some_and(|ids| ids.contains(&bob) && ids.contains(&carol)));
}

#[test]
fn webhook_authors_are_not_requested_and_replies_are() {
    let mut raw: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{FIX}message_create.json")).unwrap()).unwrap();
    let m: api::Message = serde_json::from_value(raw.clone()).unwrap();
    let mut ids = Vec::new();
    message_authors(&m, &mut ids);
    assert_eq!(ids, vec![api::Snowflake(200000000000000003), api::Snowflake(200000000000000002)]);
    raw["webhook_id"] = serde_json::json!("800000000000000001");
    let m: api::Message = serde_json::from_value(raw).unwrap();
    let mut ids = Vec::new();
    message_authors(&m, &mut ids);
    assert_eq!(ids, vec![api::Snowflake(200000000000000002)]);
}

#[test]
fn role_colour_falls_back_from_colors_to_color_and_skips_zero() {
    let rs: Vec<api::Role> = serde_json::from_value(serde_json::json!([
        {"id": "910000000000000002", "name": "a", "color": 0, "colors": {"primary_color": 0, "secondary_color": null, "tertiary_color": null}, "position": 3},
        {"id": "910000000000000003", "name": "b", "color": 1234, "colors": {"primary_color": 0, "secondary_color": null, "tertiary_color": null}, "position": 2},
        {"id": "910000000000000004", "name": "c", "color": 0, "colors": {"primary_color": 5678, "secondary_color": null, "tertiary_color": null}, "position": 1},
        {"id": "910000000000000005", "name": "d", "color": 42, "position": 0}
    ]))
    .unwrap();
    let g = api::Guild { roles: rs, ..Default::default() };
    let rs = roles(&g);
    assert_eq!(rs.iter().map(|r| r.color).collect::<Vec<_>>(), vec![None, Some(1234), Some(5678), Some(42)]);
}

#[test]
fn age_restricted_guilds_and_embed_scan_state_come_from_the_payload() {
    let props = |owner: Option<u8>, nsfw: Option<u8>| api::GuildProperties { owner_configured_content_level: owner, nsfw_level: nsfw, ..Default::default() };
    assert!(guild_age_restricted(&props(Some(3), Some(0))));
    assert!(guild_age_restricted(&props(None, Some(1))));
    assert!(!guild_age_restricted(&props(Some(0), Some(3))));
    assert!(!guild_age_restricted(&props(None, None)));
    let e: api::Embed = serde_json::from_str(r#"{"type":"image","flags":16,"image":{"url":"https://x/a.png","width":10,"height":10}}"#).unwrap();
    assert_eq!(e.flags, 16);
    assert_ne!(embed_unscanned(&e, false), 0);
    assert_eq!(embed_unscanned(&e, true), 0);
    let scanned: api::Embed = serde_json::from_str(r#"{"type":"image","content_scan_version":4}"#).unwrap();
    assert_eq!(embed_unscanned(&scanned, false), 0);
    let empty: api::Embed = serde_json::from_str(r#"{"type":"image","thumbnail":{"url":"https://x/b.png","width":0,"height":0}}"#).unwrap();
    assert_eq!(embed_unscanned(&empty, false), 0);
}

#[test]
fn empty_categories_follow_the_client_rule() {
    let (cache, r) = ready_cache();
    let g = r.guilds.iter().find(|g| !g.unavailable).unwrap().id;
    let raw = format!(r#"{{"id":"700000000000000079","type":4,"guild_id":"{g}","name":"empty","position":9}}"#);
    cache.apply(&parse_dispatch("CHANNEL_CREATE", &raw));
    let chs = guild_channels(&cache, g, &Prefs::from_ready(&r).ctx());
    let last = chs.last().expect("channels listed");
    assert!(last.id == Id(700000000000000079) && last.kind == phoenix_model::ChannelKind::Category);
    assert!(show_category(true, false, false));
    assert!(show_category(false, true, true));
    assert!(!show_category(false, true, false));
    assert!(!show_category(false, false, true));
}

#[test]
fn hide_muted_keeps_the_client_category_headers() {
    use crate::sidebar_rules::keep_hidden_muted_category as keep;
    assert!(keep(true, false, &[false]));
    assert!(keep(false, false, &[]));
    assert!(keep(false, true, &[]));
    assert!(keep(false, true, &[true, false]));
    assert!(!keep(false, true, &[true]));
    assert!(!keep(false, false, &[true, true]));
}

#[test]
fn guild_event_read_state_lights_the_guild_until_acked() {
    let rs = serde_json::json!({"entries": [
        {"id": "1369382919948210248", "read_state_type": 1, "last_acked_id": "1446201930290413500", "badge_count": 0},
        {"id": "1369382919948210249", "read_state_type": 0, "last_message_id": "1446201930290413600"}
    ]});
    let mut ev = EventReads::from_read_state(Some(&rs));
    assert_eq!(ev.acked.get(&1369382919948210248), Some(&1446201930290413500));
    assert_eq!(ev.acked.len(), 1);
    let g = api::Guild {
        id: api::Snowflake(1369382919948210248),
        guild_scheduled_events: vec![
            serde_json::json!({"id": "1446201930290413588", "status": 1}),
            serde_json::json!({"id": "1446201930290413700", "status": 3}),
        ],
        ..Default::default()
    };
    assert_eq!(ev.unread(&g), Some(1446201930290413588));
    assert!(ev.ack(1369382919948210248, 1446201930290413588));
    assert_eq!(ev.unread(&g), None);
    let new = serde_json::json!({"guild_id": "1369382919948210248", "id": "1446201930290413800", "status": 1, "creator_id": "7"});
    assert_eq!(ev.on_event(&new, 8, false), Some(1369382919948210248));
    assert_eq!(ev.unread(&g), Some(1446201930290413800));
    assert_eq!(ev.on_event(&new, 8, true), Some(1369382919948210248));
    assert_eq!(ev.unread(&g), None);
    let mine = serde_json::json!({"guild_id": "1369382919948210248", "id": "1446201930290413900", "status": 1, "creator_id": "8"});
    ev.on_event(&mine, 8, false);
    assert_eq!(ev.unread(&g), None);
}

#[test]
fn guild_feature_ack_from_another_client_clears_the_event_dot() {
    let mut a = Adapter::new(api::Snowflake(8), Prefs::from_ready(&Ready::default()));
    let cache = Cache::default();
    let out = a.map(
        &cache,
        &GatewayEvent::Unknown {
            name: "GUILD_FEATURE_ACK".into(),
            data: serde_json::json!({"ack_type": 1, "entity_id": "1446201930290413588", "resource_id": "1369382919948210248"}),
        },
    );
    assert_eq!(a.prefs.events.acked.get(&1369382919948210248), Some(&1446201930290413588));
    assert!(out.iter().any(|e| matches!(e, AppEvent::GuildChannels { .. })));
}

#[test]
fn guild_unread_matches_the_full_guild_build() {
    let (cache, r) = ready_cache();
    let g0 = cache.guilds()[0].id;
    let add = |v: serde_json::Value| {
        let c: api::Channel = serde_json::from_value(v).unwrap();
        cache.apply(&GatewayEvent::ChannelCreate(Box::new(c)));
    };
    add(serde_json::json!({"id": "400000000000000100", "type": 4, "guild_id": g0.0.to_string(), "position": 9}));
    add(serde_json::json!({"id": "400000000000000101", "type": 0, "guild_id": g0.0.to_string(), "parent_id": "400000000000000100", "last_message_id": "400000000000009000"}));
    add(serde_json::json!({"id": "400000000000000102", "type": 2, "guild_id": g0.0.to_string(), "parent_id": "400000000000000100"}));
    add(serde_json::json!({"id": "400000000000000103", "type": 0, "guild_id": g0.0.to_string(), "last_message_id": "400000000000009001",
        "permission_overwrites": [{"id": g0.0.to_string(), "type": 0, "allow": "0", "deny": "1024"}]}));
    add(serde_json::json!({"id": "400000000000000104", "type": 0, "guild_id": g0.0.to_string(), "parent_id": "400000000000099999", "last_message_id": "400000000000009002"}));
    let mut prefs = Prefs::from_ready(&r);
    let check = |prefs: &Prefs| {
        for g in cache.guilds() {
            let rc = prefs.ctx();
            let chs = guild_channels(&cache, g.id, &rc);
            let full = guild_with_threads(&cache, &g, &chs, &rc);
            assert_eq!(guild_unread(&cache, &g, &rc), (full.unread, full.mentions), "guild {}", g.id.0);
        }
    };
    check(&prefs);
    let ids: Vec<(u64, bool)> = cache
        .guilds()
        .iter()
        .flat_map(|g| cache.guild_channels(g.id))
        .map(|c| (c.id.0, c.kind == api::ChannelType::GuildCategory))
        .collect();
    for (i, (c, _)) in ids.iter().enumerate() {
        prefs.reads.insert(*c, ReadMark { last_read: 0, mentions: (i % 3) as u32 });
    }
    check(&prefs);
    prefs.mutes.channels.insert(400000000000000100);
    check(&prefs);
    for (i, (c, _)) in ids.iter().enumerate() {
        if i % 4 == 1 {
            prefs.mutes.channels.insert(*c);
        }
    }
    check(&prefs);
    prefs.mutes.opt_in.insert(g0.0);
    check(&prefs);
    prefs.mutes.guilds.insert(g0.0);
    check(&prefs);
}

#[test]
fn membership_reads_pending_flags_and_join_date() {
    let m: api::Member = serde_json::from_str(r#"{"roles":[],"pending":true,"flags":8,"joined_at":"2021-01-01T00:00:00+00:00"}"#).unwrap();
    let got = membership(api::Snowflake(7), &m);
    assert_eq!((got.user, got.pending, got.flags, got.joined_at), (Id(7), true, 8, Some(1_609_459_200)));
    assert!(!membership(api::Snowflake(7), &api::Member::default()).pending);
}
