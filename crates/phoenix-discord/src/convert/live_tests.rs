use super::*;
use phoenix_api::gateway::events::parse_dispatch;

const FIX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../phoenix-api/tests/fixtures/");
const ME: u64 = 100000000000000001;
const CH: u64 = 400000000000000001;
const DM: u64 = 900000000000000001;

fn fixture(file: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(format!("{FIX}{file}")).unwrap()).unwrap()
}

fn setup() -> (Cache, Adapter) {
    let cache = Cache::default();
    let e = parse_dispatch("READY", &fixture("ready_user.json").to_string());
    cache.apply(&e);
    let GatewayEvent::Ready(r) = e else { panic!("not ready") };
    let mut prefs = Prefs::from_ready(&r);
    prefs.reads.insert(CH, ReadMark { last_read: 700000000000000050, mentions: 0 });
    prefs.reads.insert(DM, ReadMark { last_read: 900000000000000500, mentions: 0 });
    (cache, Adapter::new(r.user.id, prefs))
}

fn msg(id: u64, channel: u64, guild: bool, author: u64, everyone: bool) -> GatewayEvent {
    let mut m = fixture("message_create.json");
    m["id"] = Value::String(id.to_string());
    m["channel_id"] = Value::String(channel.to_string());
    if !guild {
        m.as_object_mut().unwrap().remove("guild_id");
        m.as_object_mut().unwrap().remove("member");
    }
    m["author"]["id"] = Value::String(author.to_string());
    m["mentions"] = Value::Array(vec![]);
    m["mention_roles"] = Value::Array(vec![]);
    m["mention_everyone"] = Value::Bool(everyone);
    parse_dispatch("MESSAGE_CREATE", &m.to_string())
}

fn feed(cache: &Cache, a: &mut Adapter, e: &GatewayEvent) -> Vec<AppEvent> {
    cache.apply(e);
    a.map(cache, e)
}

fn channel_unread(out: &[AppEvent], ch: u64) -> Option<(bool, u32)> {
    out.iter().rev().find_map(|x| match x {
        AppEvent::ChannelUnread { channel, unread, mentions } if channel.0 == ch => Some((*unread, *mentions)),
        _ => None,
    })
}

#[test]
fn own_message_from_another_client_stays_read() {
    let (cache, mut a) = setup();
    let out = feed(&cache, &mut a, &msg(700000000000000060, CH, true, ME, false));
    assert_eq!(channel_unread(&out, CH), Some((false, 0)));
}

#[test]
fn foreign_message_marks_unread_and_everyone_counts_as_mention() {
    let (cache, mut a) = setup();
    let out = feed(&cache, &mut a, &msg(700000000000000060, CH, true, 200000000000000003, false));
    assert_eq!(channel_unread(&out, CH), Some((true, 0)));
    let out = feed(&cache, &mut a, &msg(700000000000000061, CH, true, 200000000000000003, true));
    assert_eq!(channel_unread(&out, CH), Some((true, 1)));
    let g = out.iter().find_map(|x| match x { AppEvent::GuildUnread { mentions, unread, .. } => Some((*unread, *mentions)), _ => None });
    assert_eq!(g, Some((true, 1)));
}

#[test]
fn guild_message_without_guild_id_does_not_create_a_dm() {
    let (cache, mut adapter) = setup();
    let event = msg(700000000000000060, CH, false, 200000000000000003, false);
    let out = feed(&cache, &mut adapter, &event);

    assert_eq!(channel_unread(&out, CH), Some((true, 0)));
    assert!(out.iter().any(|event| matches!(event, AppEvent::GuildUnread { unread: true, .. })));
    assert!(!out.iter().any(|event| matches!(event, AppEvent::DmUpsert(_) | AppEvent::DmDelete(_))));
}

#[test]
fn channel_update_without_guild_id_keeps_its_scope() {
    let (cache, mut adapter) = setup();
    let event = parse_dispatch("CHANNEL_UPDATE", &format!(r#"{{"id":"{CH}","type":0,"name":"rules"}}"#));
    let out = feed(&cache, &mut adapter, &event);

    let stored = cache.channel(api::Snowflake(CH)).unwrap();
    assert_eq!(stored.guild_id, Some(api::Snowflake(300000000000000001)));
    assert!(!cache.private_channels().iter().any(|channel| channel.id == stored.id));
    assert!(!out.iter().any(|event| matches!(event, AppEvent::DmUpsert(_) | AppEvent::DmDelete(_))));
}

#[test]
fn guild_channels_exclude_masked_entries_until_discord_reveals_them() {
    let (cache, mut adapter) = setup();
    let update = |name: &str, flags: u64| {
        parse_dispatch("CHANNEL_UPDATE", &format!(r#"{{"id":"{CH}","type":0,"name":"{name}","flags":{flags}}}"#))
    };
    let names = |events: Vec<AppEvent>| {
        events.into_iter().find_map(|event| match event {
            AppEvent::GuildChannels { channels, .. } => Some(channels.into_iter().filter(|channel| channel.id == Id(CH)).map(|channel| channel.name).collect::<Vec<_>>()),
            _ => None,
        }).unwrap()
    };
    assert!(names(feed(&cache, &mut adapter, &update("__hidden__", 1 << 17))).is_empty());
    assert_eq!(names(feed(&cache, &mut adapter, &update("welcome", 0))), vec![SharedString::from("welcome")]);
}

#[test]
fn every_dm_message_counts_as_a_mention() {
    let (cache, mut a) = setup();
    for (i, n) in [(900000000000000600, 1), (900000000000000601, 2)] {
        let out = feed(&cache, &mut a, &msg(i, DM, false, 200000000000000002, false));
        let dm = out.iter().find_map(|x| match x { AppEvent::DmUpsert(c) => Some(c), _ => None }).expect("dm upsert");
        assert!(dm.unread);
        assert_eq!(dm.mentions, n);
    }
}

#[test]
fn muted_dm_counts_only_real_mentions_like_the_read_state_store() {
    let (cache, mut a) = setup();
    a.prefs.mutes.channels.insert(DM);
    let dm_of = |out: &[AppEvent]| out.iter().find_map(|x| match x { AppEvent::DmUpsert(c) => Some((c.unread, c.mentions, c.muted)), _ => None });
    let out = feed(&cache, &mut a, &msg(900000000000000600, DM, false, 200000000000000002, false));
    assert_eq!(dm_of(&out), Some((true, 0, true)));
    let mut m = fixture("message_create.json");
    m["id"] = Value::String("900000000000000601".into());
    m["channel_id"] = Value::String(DM.to_string());
    m.as_object_mut().unwrap().remove("guild_id");
    m.as_object_mut().unwrap().remove("member");
    m["author"]["id"] = Value::String("200000000000000002".into());
    m["mentions"] = serde_json::json!([{"id": ME.to_string(), "username": "me", "discriminator": "0"}]);
    m["mention_roles"] = Value::Array(vec![]);
    m["mention_everyone"] = Value::Bool(false);
    let out = feed(&cache, &mut a, &parse_dispatch("MESSAGE_CREATE", &m.to_string()));
    assert_eq!(dm_of(&out), Some((true, 1, true)));
}

#[test]
fn ack_from_the_official_client_clears_unread() {
    let (cache, mut a) = setup();
    feed(&cache, &mut a, &msg(700000000000000061, CH, true, 200000000000000003, true));
    let ack = parse_dispatch("MESSAGE_ACK", &format!(r#"{{"channel_id":"{CH}","message_id":"700000000000000061","version":3}}"#));
    let out = feed(&cache, &mut a, &ack);
    assert_eq!(channel_unread(&out, CH), Some((false, 0)));
    let g = out.iter().find_map(|x| match x { AppEvent::GuildUnread { mentions, unread, .. } => Some((*unread, *mentions)), _ => None });
    assert_eq!(g, Some((false, 0)));
}

#[test]
fn manual_unread_from_the_official_client_restores_unread_and_mentions() {
    let (cache, mut a) = setup();
    feed(&cache, &mut a, &msg(700000000000000061, CH, true, 200000000000000003, true));
    let read = parse_dispatch("MESSAGE_ACK", &format!(r#"{{"channel_id":"{CH}","message_id":"700000000000000061","version":4}}"#));
    feed(&cache, &mut a, &read);
    let manual = parse_dispatch(
        "MESSAGE_ACK",
        &format!(r#"{{"channel_id":"{CH}","message_id":"700000000000000055","version":5,"manual":true,"mention_count":1}}"#),
    );
    let out = feed(&cache, &mut a, &manual);
    assert_eq!(channel_unread(&out, CH), Some((true, 1)));
    assert_eq!(a.prefs.reads[&CH], ReadMark { last_read: 700000000000000055, mentions: 1 });
    let g = out.iter().find_map(|x| match x { AppEvent::GuildUnread { mentions, unread, .. } => Some((*unread, *mentions)), _ => None });
    assert_eq!(g, Some((true, 1)));
}

#[test]
fn guild_update_renames_the_guild() {
    let (cache, mut a) = setup();
    let mut g = fixture("guild_create.json");
    g["id"] = Value::String("300000000000000001".into());
    g["name"] = Value::String("Renamed".into());
    let out = feed(&cache, &mut a, &parse_dispatch("GUILD_UPDATE", &g.to_string()));
    let (name, chans) = out
        .iter()
        .find_map(|x| match x { AppEvent::GuildCreate { guild, channels, .. } => Some((guild.name.clone(), channels.len())), _ => None })
        .expect("guild upsert");
    assert_eq!(name.as_ref(), "Renamed");
    assert!(chans > 0, "channels kept across GUILD_UPDATE");
}

#[test]
fn guild_settings_update_from_another_client_mutes_live() {
    let (cache, mut a) = setup();
    let upd = |muted: bool| {
        let d = serde_json::json!({"guild_id": "300000000000000001", "muted": muted,
            "channel_overrides": [{"channel_id": CH.to_string(), "muted": muted}]});
        GatewayEvent::Unknown { name: "USER_GUILD_SETTINGS_UPDATE".into(), data: d }
    };
    let out = feed(&cache, &mut a, &upd(true));
    let ch = out.iter().find_map(|x| match x { AppEvent::GuildChannels { channels, .. } => channels.iter().find(|c| c.id.0 == CH).cloned(), _ => None });
    assert!(ch.expect("channel listed").muted);
    feed(&cache, &mut a, &upd(false));
    assert!(!a.prefs.mutes.guilds.contains(&300000000000000001) && !a.prefs.mutes.channels.contains(&CH));
}

#[test]
fn presence_with_profile_updates_the_user() {
    let (cache, mut a) = setup();
    let raw = r#"{"user":{"id":"200000000000000002","username":"alice2","global_name":"Alice Two","avatar":"abc"},"status":"online","activities":[]}"#;
    let out = feed(&cache, &mut a, &parse_dispatch("PRESENCE_UPDATE", raw));
    let u = out.iter().find_map(|x| match x { AppEvent::Users(u) => u.first().cloned(), _ => None }).expect("user refreshed");
    assert_eq!(u.display_name.as_ref(), "Alice Two");
    assert!(matches!(u.avatar, phoenix_model::ImageRef::Url(_)));
    let out = feed(&cache, &mut a, &parse_dispatch("PRESENCE_UPDATE", r#"{"user":{"id":"200000000000000002"},"status":"idle"}"#));
    assert!(!out.iter().any(|x| matches!(x, AppEvent::Users(_))));
}

#[test]
fn joined_thread_messages_make_the_guild_unread() {
    let (cache, mut a) = setup();
    let th = 400000000000000090u64;
    let raw = format!(
        r#"{{"id":"{th}","type":11,"guild_id":"300000000000000001","parent_id":"{CH}","name":"t","last_message_id":"700000000000000050","member":{{"muted":false,"flags":1}},"thread_metadata":{{"archived":false,"locked":false,"auto_archive_duration":1440,"archive_timestamp":"2026-11-24T00:00:00+00:00"}}}}"#
    );
    feed(&cache, &mut a, &parse_dispatch("THREAD_CREATE", &raw));
    a.prefs.reads.insert(th, ReadMark { last_read: 700000000000000050, mentions: 0 });
    let out = feed(&cache, &mut a, &msg(700000000000000070, th, true, 200000000000000003, true));
    let g = out.iter().find_map(|x| match x { AppEvent::GuildUnread { mentions, unread, .. } => Some((*unread, *mentions)), _ => None });
    assert_eq!(g, Some((true, 1)));
}

#[test]
fn guild_presences_never_override_my_own_status() {
    let (cache, mut a) = setup();
    let d = serde_json::json!([{"session_id": "all", "status": "dnd", "activities": []}]);
    feed(&cache, &mut a, &GatewayEvent::Unknown { name: "SESSIONS_REPLACE".into(), data: d });
    let raw = format!(r#"{{"user":{{"id":"{ME}"}},"guild_id":"300000000000000001","status":"online","activities":[]}}"#);
    let out = feed(&cache, &mut a, &parse_dispatch("PRESENCE_UPDATE", &raw));
    assert!(!out.iter().any(|x| matches!(x, AppEvent::PresenceUpdate { user, .. } | AppEvent::Activities { user, .. } if user.0 == ME)));
    let raw = r#"{"user":{"id":"200000000000000003"},"guild_id":"300000000000000001","status":"idle","activities":[]}"#;
    let out = feed(&cache, &mut a, &parse_dispatch("PRESENCE_UPDATE", raw));
    assert!(out.iter().any(|x| matches!(x, AppEvent::PresenceUpdate { user, presence: phoenix_model::Presence::Idle } if user.0 == 200000000000000003)));
}

#[test]
fn sessions_replace_sets_my_status() {
    let (cache, mut a) = setup();
    let d = serde_json::json!([{"session_id": "abc", "status": "online"}, {"session_id": "all", "status": "dnd", "activities": [{"type": 4, "name": "Custom Status", "state": "busy"}]}]);
    let out = feed(&cache, &mut a, &GatewayEvent::Unknown { name: "SESSIONS_REPLACE".into(), data: d });
    assert!(out.iter().any(|x| matches!(x, AppEvent::PresenceUpdate { user, presence: phoenix_model::Presence::Dnd } if user.0 == ME)));
    let acts = out.iter().find_map(|x| match x { AppEvent::Activities { user, activities } if user.0 == ME => Some(activities), _ => None }).expect("own activities");
    assert_eq!(acts[0].state.as_deref(), Some("busy"));
}

#[test]
fn a_single_session_gives_my_status_and_activities() {
    let (cache, mut a) = setup();
    let d = serde_json::json!([{"session_id": "abc", "status": "idle", "activities": [{"type": 4, "name": "Custom Status", "state": "busy"}]}]);
    let out = feed(&cache, &mut a, &GatewayEvent::Unknown { name: "SESSIONS_REPLACE".into(), data: d });
    assert!(out.iter().any(|x| matches!(x, AppEvent::PresenceUpdate { user, presence: phoenix_model::Presence::Idle } if user.0 == ME)));
    let acts = out.iter().find_map(|x| match x { AppEvent::Activities { user, activities } if user.0 == ME => Some(activities), _ => None }).expect("own activities");
    assert_eq!(acts[0].state.as_deref(), Some("busy"));
}

fn my_activities(out: &[AppEvent]) -> Option<Vec<Option<String>>> {
    out.iter().find_map(|x| match x { AppEvent::Activities { user, activities } if user.0 == ME => Some(activities.iter().map(|a| a.state.as_ref().map(|s| s.to_string())).collect()), _ => None })
}

#[test]
fn hidden_sessions_never_clear_my_custom_status() {
    let (cache, mut a) = setup();
    let mut send = |status: &str, acts: Value| {
        let d = serde_json::json!([{"session_id": "abc", "status": status, "activities": acts}]);
        feed(&cache, &mut a, &GatewayEvent::Unknown { name: "SESSIONS_REPLACE".into(), data: d })
    };
    let busy = serde_json::json!([{"type": 4, "name": "Custom Status", "state": "busy"}]);
    let want = Some(vec![Some("busy".to_string())]);
    assert_eq!(my_activities(&send("online", busy.clone())), want);
    let out = send("invisible", serde_json::json!([]));
    assert!(out.iter().any(|x| matches!(x, AppEvent::PresenceUpdate { user, presence: phoenix_model::Presence::Offline } if user.0 == ME)));
    assert_eq!(my_activities(&out), None);
    assert_eq!(my_activities(&send("offline", serde_json::json!([]))), None);
    assert_eq!(my_activities(&send("unknown", serde_json::json!([]))), None);
    assert_eq!(my_activities(&send("online", busy)), want);
    assert_eq!(my_activities(&send("online", serde_json::json!([]))), Some(vec![]));
}

#[test]
fn a_hidden_ready_session_never_clears_my_custom_status() {
    let (cache, _) = setup();
    let user = (*cache.current_user().expect("me")).clone();
    for status in ["invisible", "offline", "unknown"] {
        let ready = phoenix_api::gateway::events::Ready {
            sessions: Some(serde_json::json!([{"session_id": "a", "status": status, "activities": []}])),
            user: user.clone(),
            ..Default::default()
        };
        assert!(self_activities(&ready).is_none(), "{status}");
    }
}

#[test]
fn ambiguous_or_unknown_sessions_leave_my_status_alone() {
    let (cache, mut a) = setup();
    for d in [
        serde_json::json!([{"session_id": "a", "status": "online"}, {"session_id": "b", "status": "idle"}]),
        serde_json::json!([{"session_id": "a", "status": "unknown"}]),
    ] {
        let out = feed(&cache, &mut a, &GatewayEvent::Unknown { name: "SESSIONS_REPLACE".into(), data: d });
        assert!(!out.iter().any(|x| matches!(x, AppEvent::PresenceUpdate { .. })));
    }
}

fn my_member_presence(cache: &Cache, a: &mut Adapter) -> Option<phoenix_model::Presence> {
    let user = format!(r#"{{"id":"{ME}","username":"me"}}"#);
    let raw = format!(
        r#"{{"guild_id":"300000000000000001","members":[{{"user":{user},"roles":[],"joined_at":"2024-01-01T00:00:00+00:00"}}],"chunk_index":0,"chunk_count":1}}"#
    );
    let out = feed(cache, a, &parse_dispatch("GUILD_MEMBERS_CHUNK", &raw));
    out.iter().find_map(|x| match x { AppEvent::GuildMembers { members, .. } => members.iter().find(|m| m.user.0 == ME).map(|m| m.presence), _ => None })
}

#[test]
fn my_member_row_shows_my_real_status() {
    let (cache, mut a) = setup();
    assert_eq!(my_member_presence(&cache, &mut a), Some(phoenix_model::Presence::Online));
    let d = serde_json::json!([{"session_id": "a", "status": "invisible"}]);
    feed(&cache, &mut a, &GatewayEvent::Unknown { name: "SESSIONS_REPLACE".into(), data: d });
    assert_eq!(my_member_presence(&cache, &mut a), Some(phoenix_model::Presence::Offline));
}

#[test]
fn my_member_row_starts_from_the_ready_status() {
    let (cache, mut a) = setup();
    let ready = phoenix_api::gateway::events::Ready {
        sessions: Some(serde_json::json!([{"session_id": "a", "status": "dnd"}])),
        user: (*cache.current_user().expect("me")).clone(),
        ..Default::default()
    };
    a.note_ready_status(&ready);
    assert_eq!(my_member_presence(&cache, &mut a), Some(phoenix_model::Presence::Dnd));
}
