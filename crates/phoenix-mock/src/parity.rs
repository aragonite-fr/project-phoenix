use phoenix_model::{Channel, Guild, Id, Member, Message, Reaction, Role, User, acronym};
use phoenix_backend::types::synced::SyncedSettings;
use serde_json::Value;

pub const ENV: &str = "PHX_MOCK_PARITY";
pub const STREAM_ENV: &str = "PHX_MOCK_PARITY_STREAM";
pub const DENY_ENV: &str = "PHX_MOCK_PARITY_DENY";
pub const ABOVE_ENV: &str = "PHX_MOCK_PARITY_ABOVE";
pub const CALL_ENV: &str = "PHX_MOCK_PARITY_CALL";
pub const TARGET_SIZE_ENV: &str = "PHX_MOCK_PARITY_TARGET_SIZE";
pub const SHOP_PROMO_ENV: &str = "PHX_MOCK_PARITY_SHOP_PROMO";
pub const MANA_ENV: &str = "PHX_MOCK_PARITY_MANA";
pub const REACTIONS_ENV: &str = "PHX_MOCK_PARITY_REACTIONS";
const MANA_MENU: &str = "2025-11-mana-context-menu";
const REACTION_EMOJI_BASE: u64 = 19_200_000;
pub const BOOST_ENV: &str = "PHX_MOCK_PARITY_BOOST";
pub const LAYOUT_ENV: &str = "PHX_MOCK_PARITY_LAYOUT";
pub const COLLECTIBLES_ENV: &str = "PHX_MOCK_PARITY_COLLECTIBLES";
pub const STREAMER: Id = Id(19_000_100);
pub const TARGET: Id = Id(2);
pub const COLLECTIBLE_USERS: [Id; 2] = [TARGET, Id(5)];
const DISCORD_EPOCH_MS: i64 = 1_420_070_400_000;

pub fn load() -> Option<&'static Value> {
    static DATA: std::sync::OnceLock<Option<Value>> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        let path = std::env::var_os(ENV)?;
        serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
    })
    .as_ref()
}

fn profile_value(key: &str) -> Option<&'static Value> {
    load()?.get("profile")?.get(key)
}

pub fn custom_status() -> Option<&'static str> {
    profile_value("status")?.as_str()
}

pub fn badges(user: Id) -> Vec<phoenix_backend::types::presence::Badge> {
    let n = profile_value("badges").and_then(Value::as_u64).filter(|_| user == TARGET).unwrap_or(0);
    (1..=n)
        .map(|k| phoenix_backend::types::presence::Badge {
            id: format!("parity-{k}").into(),
            description: format!("Badge {k}").into(),
            icon: crate::demo_media::server_badge_url(20).into(),
            link: None,
            tip: None,
        })
        .collect()
}

pub fn feed(now_s: i64) -> Vec<phoenix_backend::types::commands::InventoryEntry> {
    load().map(|d| feed_from(d, now_s)).unwrap_or_default()
}

fn feed_from(data: &Value, now_s: i64) -> Vec<phoenix_backend::types::commands::InventoryEntry> {
    let Some(cards) = data.get("feed").and_then(Value::as_array) else { return Vec::new() };
    cards
        .iter()
        .enumerate()
        .filter_map(|(k, c)| {
            let at_ms = (now_s - c.get("days")?.as_i64()? * 86_400) * 1000 - k as i64;
            let flag = |key: &str| c.get(key).and_then(Value::as_bool).unwrap_or(false);
            Some(phoenix_backend::types::commands::InventoryEntry {
                id: Id(((at_ms - DISCORD_EPOCH_MS).max(0) as u64) << 22),
                author: Id(c.get("user")?.as_u64()?),
                game: Some(c.get("game")?.as_str()?.to_owned()),
                content_type: 1,
                first_time: flag("first_time"),
                resurrected: flag("resurrected"),
                ..Default::default()
            })
        })
        .collect()
}

pub fn account(key: &str) -> Option<&'static str> {
    load()?.get("account")?.get(key)?.as_str()
}

pub fn account_widget() -> Option<phoenix_backend::types::profile_widgets::AppWidget> {
    let w = load()?.get("account")?.get("widget")?;
    Some(phoenix_backend::types::profile_widgets::AppWidget {
        name: w.get("name")?.as_str()?.to_owned().into(),
        title: w.get("title")?.as_str()?.to_owned().into(),
        ..Default::default()
    })
}

pub fn shop(key: &str) -> Value {
    load()
        .and_then(|d| d.get("shop")?.get(key)?.as_str().map(str::to_owned))
        .and_then(|path| serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok())
        .unwrap_or(Value::Null)
}

pub fn shop_promo(key: &str) -> Value {
    if std::env::var_os(SHOP_PROMO_ENV).is_none() {
        return Value::Null;
    }
    let mut v = shop(key);
    relative_times(&mut v, chrono::Utc::now().timestamp());
    v
}

pub fn shop_home() -> Value {
    Some(shop_promo("home_promo")).filter(|v| !v.is_null()).unwrap_or_else(|| shop("home"))
}

fn relative_times(v: &mut Value, now: i64) {
    match v {
        Value::Object(map) => {
            let shifted: Vec<(String, Value)> = map
                .iter()
                .filter_map(|(k, x)| {
                    let at = k.strip_suffix("_in_secs")?;
                    let t = chrono::DateTime::from_timestamp(now + x.as_i64()?, 0)?;
                    Some((format!("{at}_at"), Value::String(t.to_rfc3339())))
                })
                .collect();
            map.retain(|k, _| !k.ends_with("_in_secs"));
            map.extend(shifted);
            map.values_mut().for_each(|x| relative_times(x, now));
        }
        Value::Array(a) => a.iter_mut().for_each(|x| relative_times(x, now)),
        _ => {}
    }
}

pub fn guild_permissions(guild: Id, owner: bool) -> u64 {
    let listed = |d: &&Value| guild == crate::PARITY_GUILD || d.get("admin_guilds").and_then(Value::as_array).is_some_and(|a| a.iter().any(|v| v.as_u64() == Some(guild.0)));
    let base = load().filter(listed).and_then(|d| d.get("permissions")).and_then(Value::as_u64).unwrap_or(if owner && !not_owned(guild) { u64::MAX } else { 0 });
    let deny = std::env::var(DENY_ENV).ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0);
    without(base, deny)
}

pub fn not_owned(guild: Id) -> bool {
    load().and_then(|d| d.get("not_owned_guilds")).and_then(Value::as_array).is_some_and(|a| a.iter().any(|v| v.as_u64() == Some(guild.0)))
}

fn without(base: u64, deny: u64) -> u64 {
    const ADMINISTRATOR: u64 = 1 << 3;
    if deny == 0 {
        return base;
    }
    let all = if base & ADMINISTRATOR != 0 { !ADMINISTRATOR } else { base };
    all & !deny
}

pub const CHANNEL: Id = Id(1006);
pub const DM: Id = Id(900);
pub const EMOJI_MESSAGE: Id = Id(19_000_001);
pub const LINK_MESSAGE: Id = Id(19_000_002);
pub const APP_MESSAGE: Id = Id(19_000_003);
pub const DM_EMOJI_MESSAGE: Id = Id(19_000_004);
pub const DM_IMAGE_MESSAGE: Id = Id(19_000_005);
const APP_AUTHOR: Id = Id(3);
const APP_REACTIONS: [(&str, u32); 20] = [
    ("🔥", 264), ("😂", 53), ("👍", 95), ("❤️", 90), ("🎉", 79), ("👀", 71), ("💯", 74), ("😮", 74), ("😢", 70), ("😡", 66),
    ("🙏", 61), ("👏", 58), ("🤔", 52), ("😎", 47), ("✅", 41), ("❌", 38), ("⭐", 33), ("🌸", 29), ("🚀", 24), ("🫡", 19),
];

fn record_interaction(channel: Id) {
    let v = serde_json::json!({
        "id": APP_MESSAGE.0.to_string(), "channel_id": channel.0.to_string(), "type": 20, "content": "", "timestamp": "2026-01-01T00:00:00+00:00",
        "author": {"id": APP_AUTHOR.0.to_string(), "username": "clyde", "discriminator": "0", "bot": true},
        "application_id": APP_AUTHOR.0.to_string(),
        "interaction_metadata": {"id": "19000013", "type": 2, "user": {"id": "2", "username": "wumpus", "discriminator": "0"}, "authorizing_integration_owners": {"0": crate::PARITY_GUILD.0.to_string()}}
    });
    if let Ok(m) = serde_json::from_value::<phoenix_api::models::Message>(v) {
        phoenix_discord::message_store::record(&m);
    }
}

pub fn messages(channel: Id, ts: i64) -> Vec<Message> {
    if load().is_none() || (channel != CHANNEL && channel != DM) {
        return Vec::new();
    }
    let at = |id: Id, k: i64, content: &str| Message { id, channel, author: Id(2), timestamp: ts + k * 60, content: content.to_owned().into(), ..Default::default() };
    if channel == DM {
        let mut image = at(DM_IMAGE_MESSAGE, 2, "best thing ever");
        image.attachments = crate::demo_media::viewer_samples().into_iter().take(1).collect();
        for a in &mut image.attachments {
            a.original = format!("https://cdn.discordapp.com/attachments/{}/{}/{}", DM.0, DM_IMAGE_MESSAGE.0, a.filename).into();
        }
        return vec![at(DM_EMOJI_MESSAGE, 1, "<:Keo_Wow:1144000000000000001>"), image];
    }
    let mut link = at(LINK_MESSAGE, 2, "https://discord.com");
    link.reactions.push(Reaction { emoji: "👍".into(), count: 2, ..Default::default() });
    let mut app = at(APP_MESSAGE, 3, "Thanks for the report, the moderators will take a look.");
    app.author = APP_AUTHOR;
    app.application_id = Some(APP_AUTHOR);
    app.reactions = APP_REACTIONS.iter().map(|(e, n)| Reaction { emoji: (*e).into(), count: *n, ..Default::default() }).collect();
    record_interaction(channel);
    vec![at(EMOJI_MESSAGE, 1, "wow <:Keo_Wow:1144000000000000001>"), link, app]
}

pub fn streaming() -> bool {
    load().is_some() && std::env::var_os(STREAM_ENV).is_some()
}

pub fn experiments() -> Vec<(u32, i64)> {
    let bucket = std::env::var(TARGET_SIZE_ENV).ok().and_then(|v| v.trim().parse::<i64>().ok());
    let mut list = target_size_assignment(bucket);
    list.extend(account_assignments(load()));
    let mana = std::env::var(MANA_ENV).ok().and_then(|v| v.trim().parse::<i64>().ok());
    dump_assignment(&mut list, MANA_MENU, mana);
    let announce = std::env::var("PHX_MOCK_ANNOUNCE").ok().and_then(|v| v.trim().parse::<i64>().ok());
    dump_assignment(&mut list, phoenix_api::rest::experiments::ANNOUNCEMENT_COMPOSER, announce);
    list
}

fn dump_assignment(list: &mut Vec<(u32, i64)>, name: &str, bucket: Option<i64>) {
    let Some(bucket) = bucket else { return };
    let hash = phoenix_api::rest::experiments::murmur3(name);
    list.retain(|(h, _)| *h != hash);
    if bucket > 0 {
        list.push((hash, bucket));
    }
}

fn reactions_from(data: &Value) -> Vec<(String, bool)> {
    let Some(list) = data.get("reactions").and_then(Value::as_array) else { return Vec::new() };
    list.iter().filter_map(|r| Some((r.get("name")?.as_str()?.to_owned(), r.get("custom").and_then(Value::as_bool).unwrap_or(false)))).collect()
}

fn reactions() -> Vec<(String, bool)> {
    if std::env::var_os(REACTIONS_ENV).is_none() {
        return Vec::new();
    }
    load().map(reactions_from).unwrap_or_default()
}

fn reaction_keys_from(list: &[(String, bool)]) -> Vec<String> {
    list.iter().enumerate().map(|(k, (name, custom))| if *custom { (REACTION_EMOJI_BASE + k as u64).to_string() } else { name.clone() }).collect()
}

fn reaction_emojis_from(list: &[(String, bool)], guild: Id) -> Vec<phoenix_backend::types::pickers::GuildEmoji> {
    list.iter()
        .enumerate()
        .filter(|(_, (_, custom))| *custom)
        .map(|(k, (name, _))| phoenix_backend::types::pickers::GuildEmoji { id: Id(REACTION_EMOJI_BASE + k as u64), name: name.clone().into(), animated: false, guild, available: true })
        .collect()
}

pub fn reaction_keys() -> Vec<String> {
    reaction_keys_from(&reactions())
}

pub fn reaction_emojis(guild: Id) -> Vec<phoenix_backend::types::pickers::GuildEmoji> {
    reaction_emojis_from(&reactions(), guild)
}

fn account_assignments(data: Option<&Value>) -> Vec<(u32, i64)> {
    data.and_then(|d| d.get("experiments")?.as_object())
        .into_iter()
        .flatten()
        .filter_map(|(name, b)| Some((phoenix_api::rest::experiments::murmur3(name), b.as_i64().filter(|b| *b > 0)?)))
        .collect()
}

fn target_size_assignment(bucket: Option<i64>) -> Vec<(u32, i64)> {
    use phoenix_api::rest::experiments::{A11Y_TARGET_SIZE, murmur3};
    bucket.filter(|b| *b > 0).map(|b| (murmur3(A11Y_TARGET_SIZE), b)).into_iter().collect()
}

pub fn group_call() -> bool {
    load().is_some() && std::env::var_os(CALL_ENV).is_some()
}

pub const CALL_RECIPIENTS: [Id; 3] = [Id(16), Id(18), Id(19)];

fn call_names(data: &Value) -> Vec<String> {
    data.get("call").map(|c| strs(c, "recipients")).unwrap_or_default()
}

pub fn call_members() -> Vec<Id> {
    let n = load().map(call_names).map_or(0, |v| v.len()).min(CALL_RECIPIENTS.len());
    if n == 0 { vec![Id(2), Id(5), Id(4)] } else { CALL_RECIPIENTS[..n].to_vec() }
}

fn name_call_recipients(data: &Value, users: &mut [User]) {
    for (id, name) in CALL_RECIPIENTS.iter().zip(call_names(data)) {
        if let Some(u) = users.iter_mut().find(|u| u.id == *id) {
            u.display_name = name.into();
        }
    }
}

fn collectibles(data: &Value, users: &mut [User]) {
    let Some(list) = data.get("collectibles").and_then(Value::as_array) else { return };
    for (id, c) in COLLECTIBLE_USERS.iter().zip(list) {
        let Some(u) = users.iter_mut().find(|u| u.id == *id) else { continue };
        u.decoration = c.get("decoration").and_then(Value::as_str).map(|s| s.to_owned().into());
        u.nameplate = c.get("nameplate").and_then(Value::as_str).map(|s| (s.to_owned().into(), c.get("palette").and_then(Value::as_u64).and_then(|p| u32::try_from(p).ok())));
    }
}

fn strs(v: &Value, key: &str) -> Vec<String> {
    v.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

pub fn apply(data: &Value, users: &mut [User], guilds: &mut [Guild], channels: &mut [Channel], roles: &mut [(Id, Vec<Role>)], members: &mut std::collections::HashMap<Id, Vec<Member>>, settings: &mut SyncedSettings) {
    settings.developer_mode = data.get("developer_mode").and_then(Value::as_bool).unwrap_or(true);
    let unread: Vec<u64> = data.get("unread").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default();
    for c in channels.iter_mut().filter(|c| unread.contains(&c.id.0)) {
        c.unread = true;
    }
    if let Some(g) = guilds.iter_mut().find(|g| g.id == crate::PARITY_GUILD) {
        g.owner = None;
        if boost_wanted() {
            g.boosts = 0;
            g.boost_tier = 0;
        }
    }
    if streaming()
        && let Some(c) = channels.iter_mut().find(|c| c.guild == Some(crate::PARITY_GUILD) && c.kind == phoenix_model::ChannelKind::Voice)
    {
        c.voice_users.push(STREAMER);
    }
    for (g, name) in guilds.iter_mut().zip(strs(data, "guilds")) {
        g.acronym = acronym(&name);
        g.name = name.into();
    }
    if let Some(map) = data.get("channels").and_then(Value::as_object) {
        for c in channels.iter_mut() {
            if let Some(n) = map.get(c.name.as_ref()).and_then(Value::as_str) {
                c.name = n.to_owned().into();
            }
        }
    }
    if let Some(list) = data.get("users").and_then(Value::as_array) {
        for (u, p) in users.iter_mut().skip(1).zip(list) {
            if let Some(d) = p.get("display").and_then(Value::as_str) {
                u.display_name = d.to_owned().into();
            }
            if let Some(n) = p.get("name").and_then(Value::as_str) {
                u.name = n.to_owned().into();
            }
        }
    }
    if group_call() {
        name_call_recipients(data, users);
    }
    if std::env::var_os(COLLECTIBLES_ENV).is_some() {
        collectibles(data, users);
    }
    if let Some(name) = data.get("profile").and_then(|p| p.get("username")).and_then(Value::as_str)
        && let Some(u) = users.iter_mut().find(|u| u.id == TARGET)
    {
        u.name = name.to_owned().into();
    }
    let names = strs(data, "roles");
    if let Some((gid, list)) = roles.first_mut().filter(|_| !names.is_empty()) {
        let top = names.len() as i32;
        let mut out = Vec::with_capacity(names.len());
        for (k, name) in names.into_iter().enumerate() {
            let mut r = list.get(k).cloned().unwrap_or_else(|| Role { id: Id(gid.0 * 1000 + k as u64), name: Default::default(), color: None, position: 0, hoist: false, icon: None, managed: false, connection: false });
            r.name = name.into();
            r.position = top - k as i32;
            out.push(r);
        }
        let mine = Role { id: Id(gid.0 * 1000 + 999), name: strs(data, "my_role").into_iter().next().unwrap_or_default().into(), color: None, position: top + 1, hoist: false, icon: None, managed: false, connection: false };
        if let Some(me) = members.get_mut(gid).and_then(|ms| ms.iter_mut().find(|m| m.user == crate::ME)) {
            me.roles.push(mine.id);
        }
        let mine_id = mine.id;
        out.insert(0, mine);
        *list = out;
        let want = data.get("profile").and_then(|p| p.get("roles")).and_then(Value::as_u64).unwrap_or(0) as usize;
        if let Some(m) = members.get_mut(gid).and_then(|ms| ms.iter_mut().find(|m| m.user == TARGET)) {
            for r in list.iter().rev() {
                if m.roles.len() >= want {
                    break;
                }
                if r.id != mine_id && !m.roles.contains(&r.id) {
                    m.roles.push(r.id);
                }
            }
        }
    }
    if let Some(tag) = data.get("profile").and_then(|p| p.get("tag")).and_then(Value::as_str)
        && let Some((gid, list)) = roles.first()
        && let Some(top) = list.get(1)
        && let Some(m) = members.get(gid).and_then(|ms| ms.iter().find(|m| m.roles.contains(&top.id)))
        && let Some(u) = users.iter_mut().find(|u| u.id == m.user)
    {
        u.tag = Some((tag.to_owned().into(), Some(crate::demo_media::server_badge_url(16).into())));
        u.tag_guild = Some(crate::DEMO_TAG_GUILD);
    }
}

pub fn boost_wanted() -> bool {
    load().is_some() && std::env::var_os(BOOST_ENV).is_some()
}

pub fn layout_wanted() -> bool {
    load().is_some() && std::env::var_os(LAYOUT_ENV).is_some()
}

pub fn add_layout(channels: &mut Vec<Channel>) {
    let gid = crate::PARITY_GUILD;
    let info = channels.iter().find(|c| c.guild == Some(gid) && c.kind == phoenix_model::ChannelKind::Category).map(|c| (c.id, c.position));
    let Some((info, cat_pos)) = info else { return };
    let last = channels.iter().filter(|c| c.parent == Some(info)).map(|c| c.position).max().unwrap_or(cat_pos);
    let row = |id: u64, parent: Option<Id>, name: &str, position: i32| Channel {
        id: Id(id),
        guild: Some(gid),
        parent,
        name: name.into(),
        topic: None,
        kind: phoenix_model::ChannelKind::Text,
        position,
        unread: false,
        muted: false,
        mentions: 0,
        voice_users: vec![],
    };
    channels.push(row(1901, None, "🔑┆moderation", cat_pos - 1));
    channels.push(row(1902, Some(info), "🖍️┆auto-rôles", last - 1));
}

pub fn above() -> Option<Id> {
    load()?;
    std::env::var(ABOVE_ENV).ok()?.trim().parse::<u64>().ok().map(Id)
}

pub fn raise(user: Id, roles: &mut [(Id, Vec<Role>)], members: &mut std::collections::HashMap<Id, Vec<Member>>) {
    let gid = crate::PARITY_GUILD;
    let Some((_, list)) = roles.iter_mut().find(|(g, _)| *g == gid) else { return };
    let Some(m) = members.get_mut(&gid).and_then(|ms| ms.iter_mut().find(|m| m.user == user)) else { return };
    let top = list.iter().map(|r| r.position).max().unwrap_or(0) + 1;
    let role = Role { id: Id(gid.0 * 1000 + 997), name: "Above".into(), color: None, position: top, hoist: false, icon: None, managed: false, connection: false };
    list.insert(0, role.clone());
    m.roles.push(role.id);
}

pub fn add_streamer(users: &mut Vec<User>, roles: &mut [(Id, Vec<Role>)], members: &mut std::collections::HashMap<Id, Vec<Member>>) {
    let gid = crate::PARITY_GUILD;
    let Some((_, list)) = roles.iter_mut().find(|(g, _)| *g == gid) else { return };
    let top = list.iter().map(|r| r.position).max().unwrap_or(0) + 1;
    let role = Role { id: Id(gid.0 * 1000 + 998), name: "Stream".into(), color: None, position: top, hoist: true, icon: None, managed: true, connection: false };
    list.insert(0, role.clone());
    let mut bot = crate::user(0);
    bot.id = STREAMER;
    bot.name = "streambot".into();
    bot.display_name = "Stream Bot".into();
    bot.bot = true;
    bot.verified_bot = true;
    bot.tag = None;
    bot.tag_guild = None;
    users.push(bot);
    if let Some(ms) = members.get_mut(&gid)
        && let Some(mut m) = ms.first().cloned()
    {
        m.user = STREAMER;
        m.roles = vec![role.id];
        m.presence = phoenix_model::Presence::Online;
        m.activity = None;
        m.nick = None;
        ms.push(m);
    }
}

pub fn billing() -> Option<phoenix_backend::types::billing::Billing> {
    load()?;
    let receipt = |id: usize, day: &str, description: &str, total: u64| {
        serde_json::json!({"id": id.to_string(), "created_at": format!("{day}T12:00:00+00:00"), "currency": "discord_orb", "is_gift": false, "icon": 3,
            "description": description, "tax": 0, "total": total, "amount_refunded": 0, "net": total, "payments": []})
    };
    let rows = [("2026-10-18", "Cycle de lumière (RGB)", 4100), ("2026-10-11", "Cycle de lumière (RGB)", 4100)]
        .into_iter()
        .chain(std::iter::repeat_n(("2026-09-28", "Crédits Nitro : 3 jours", 1400), 4))
        .chain(std::iter::repeat_n(("2026-09-20", "Crédits Nitro : 3 jours", 1400), 4));
    let receipts: Vec<Value> = rows.enumerate().map(|(k, (day, d, t))| receipt(19_100_000 + k, day, d, t)).collect();
    let history = phoenix_backend::types::billing::parse_history(&serde_json::json!({"receipts": receipts}));
    Some(phoenix_backend::types::billing::Billing {
        country: Some("US".into()),
        sources: vec![phoenix_backend::types::billing::Source { brand: "PayPal".into(), sub: "demo@example.com".into(), default: true }],
        payments: history.receipts,
        cursor: Some("19100009".into()),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn dump_collectibles_go_to_the_target_and_the_next_member() {
        let data = serde_json::json!({"collectibles": [
            {"decoration": "https://cdn.discordapp.com/media/v1/collectibles-shop/1/static", "nameplate": "https://cdn.discordapp.com/assets/collectibles/nameplates/a/static.png", "palette": 0x0131c2},
            {"decoration": "https://cdn.discordapp.com/media/v1/collectibles-shop/2/static"}
        ]});
        let mut users: Vec<phoenix_model::User> = (0..20).map(crate::user).collect();
        super::collectibles(&data, &mut users);
        let get = |id: phoenix_model::Id| users.iter().find(|u| u.id == id).unwrap();
        let target = get(super::TARGET);
        assert_eq!(target.decoration.as_deref(), Some("https://cdn.discordapp.com/media/v1/collectibles-shop/1/static"));
        assert_eq!(target.nameplate.as_ref().map(|(u, p)| (u.as_ref(), *p)), Some(("https://cdn.discordapp.com/assets/collectibles/nameplates/a/static.png", Some(0x0131c2))));
        let next = get(super::COLLECTIBLE_USERS[1]);
        assert!(next.decoration.is_some() && next.nameplate.is_none());
        assert!(get(phoenix_model::Id(3)).decoration.is_none());
    }

    #[test]
    fn call_recipients_take_the_dump_names() {
        let data = serde_json::json!({"call": {"recipients": ["Joris", "ninette", "Sixty-Nine"]}});
        let mut users: Vec<phoenix_model::User> = (0..20).map(crate::user).collect();
        super::name_call_recipients(&data, &mut users);
        let names: Vec<&str> = super::CALL_RECIPIENTS.iter().filter_map(|id| users.iter().find(|u| u.id == *id)).map(|u| u.display_name.as_ref()).collect();
        assert_eq!(names, ["Joris", "ninette", "Sixty-Nine"]);
        assert_eq!(super::call_names(&serde_json::json!({})), Vec::<String>::new());
    }

    #[test]
    fn dump_experiments_and_promotion_times_follow_the_parity_file() {
        use phoenix_api::rest::experiments::bucket;
        let data = serde_json::json!({"experiments": {"2025-11-mana-context-menu": 1, "2026-10-shop-twelve-days-promo": 1, "off": 0}});
        let list = super::account_assignments(Some(&data));
        assert_eq!(bucket(&list, "2025-11-mana-context-menu"), 1);
        assert_eq!(bucket(&list, "2026-10-shop-twelve-days-promo"), 1);
        assert_eq!(list.len(), 2);
        assert!(super::account_assignments(None).is_empty());
        let mut v = serde_json::json!({"promotions": [{"ends_in_secs": 60, "starts_in_secs": -30, "id": "1"}]});
        super::relative_times(&mut v, 1_800_000_000);
        assert_eq!(v["promotions"][0]["ends_at"], "2027-01-15T08:01:00+00:00");
        assert_eq!(v["promotions"][0]["starts_at"], "2027-01-15T07:59:30+00:00");
        assert!(v["promotions"][0].get("ends_in_secs").is_none());
    }

    #[test]
    fn a_dump_experiment_state_replaces_the_account_one() {
        use phoenix_api::rest::experiments::bucket;
        let data = serde_json::json!({"experiments": {"2025-11-mana-context-menu": 1}});
        let mut list = super::account_assignments(Some(&data));
        super::dump_assignment(&mut list, super::MANA_MENU, None);
        assert_eq!(bucket(&list, super::MANA_MENU), 1);
        super::dump_assignment(&mut list, super::MANA_MENU, Some(0));
        assert_eq!(bucket(&list, super::MANA_MENU), 0);
        super::dump_assignment(&mut list, super::MANA_MENU, Some(1));
        assert_eq!(bucket(&list, super::MANA_MENU), 1);
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn dump_reactions_become_frecency_keys_and_guild_emojis() {
        let data = serde_json::json!({"reactions": [{"name": "heart"}, {"name": "Keo_Wow", "custom": true}, {"name": "thumbsup"}]});
        let list = super::reactions_from(&data);
        assert_eq!(super::reaction_keys_from(&list), ["heart", "19200001", "thumbsup"]);
        let emojis = super::reaction_emojis_from(&list, Id(100));
        assert_eq!(emojis.len(), 1);
        assert_eq!((emojis[0].id, emojis[0].guild), (Id(19_200_001), Id(100)));
        assert_eq!(emojis[0].name.to_string(), "Keo_Wow");
        assert!(super::reactions_from(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn target_size_env_turns_on_the_account_bucket() {
        use phoenix_api::rest::experiments::{A11Y_TARGET_SIZE, bucket};
        assert_eq!(bucket(&super::target_size_assignment(Some(1)), A11Y_TARGET_SIZE), 1);
        assert!(super::target_size_assignment(Some(0)).is_empty());
        assert!(super::target_size_assignment(None).is_empty());
    }

    use super::*;

    #[test]
    fn the_owner_has_every_permission_unless_denied() {
        let nick = 1 << 27;
        assert_eq!(guild_permissions(Id(7), false) & 8, 0);
        let all = guild_permissions(Id(7), true);
        assert_ne!(all & 8, 0);
        assert_eq!(without(u64::MAX, nick) & nick, 0);
        assert_ne!(without(u64::MAX, nick) & (1 << 1), 0);
    }

    #[test]
    fn deny_expands_administrator_then_removes_bits() {
        let nick = 1 << 27;
        assert_eq!(without(8, 0), 8);
        let p = without(8, nick);
        assert_eq!(p & 8, 0);
        assert_eq!(p & nick, 0);
        assert_ne!(p & (1 << 1), 0);
        assert_eq!(without((1 << 1) | nick, nick), 1 << 1);
    }

    #[test]
    fn parity_names_replace_the_demo_ones() {
        let mut b = crate::MockBackend::new();
        let data = serde_json::json!({"guilds": ["Aperture"], "channels": {"general": "discussion"}, "users": [{"display": "Fox"}], "roles": ["A", "B", "C", "D"], "unread": [1006]});
        let inner = std::sync::Arc::get_mut(&mut b.inner).unwrap().get_mut().unwrap();
        apply(&data, &mut inner.users, &mut inner.guilds, &mut inner.channels, &mut inner.roles, &mut inner.members, &mut inner.settings);
        assert!(inner.settings.developer_mode);
        assert!(inner.channels.iter().any(|c| c.id == Id(1006) && c.unread));
        assert_eq!(inner.guilds[0].name.as_ref(), "Aperture");
        assert!(inner.guilds.iter().any(|g| g.id == crate::PARITY_GUILD && g.owner.is_none()));
        assert!(inner.channels.iter().any(|c| c.name.as_ref() == "discussion"));
        assert_eq!(inner.users[1].display_name.as_ref(), "Fox");
        let r = &inner.roles[0].1;
        assert_eq!(r.iter().skip(1).map(|r| r.name.as_ref()).collect::<Vec<_>>(), ["A", "B", "C", "D"]);
        assert_eq!(r[1].position, 4);
        assert_eq!(r[1].id, Id(1001));
        assert_eq!(r[0].position, 5);
        let gid = inner.roles[0].0;
        assert!(inner.members[&gid].iter().any(|m| m.user == crate::ME && m.roles.contains(&r[0].id)));
    }

    #[test]
    fn the_streamer_is_a_bot_above_every_role() {
        let mut b = crate::MockBackend::new();
        let inner = std::sync::Arc::get_mut(&mut b.inner).unwrap().get_mut().unwrap();
        add_streamer(&mut inner.users, &mut inner.roles, &mut inner.members);
        assert!(inner.users.iter().any(|u| u.id == STREAMER && u.bot));
        let (gid, list) = inner.roles.iter().find(|(g, _)| *g == crate::PARITY_GUILD).unwrap();
        let top = list.iter().max_by_key(|r| r.position).unwrap();
        assert!(top.hoist);
        assert!(inner.members[gid].iter().any(|m| m.user == STREAMER && m.roles == [top.id]));
    }

    #[test]
    fn the_dump_layout_adds_a_top_channel_and_a_fourth_information_channel() {
        let mut b = crate::MockBackend::new();
        let inner = std::sync::Arc::get_mut(&mut b.inner).unwrap().get_mut().unwrap();
        let gid = crate::PARITY_GUILD;
        let info = inner.channels.iter().find(|c| c.guild == Some(gid) && c.kind == phoenix_model::ChannelKind::Category).unwrap().id;
        let before = inner.channels.iter().filter(|c| c.parent == Some(info)).count();
        add_layout(&mut inner.channels);
        assert_eq!(inner.channels.iter().filter(|c| c.parent == Some(info)).count(), before + 1);
        assert!(inner.channels.iter().any(|c| c.guild == Some(gid) && c.parent.is_none() && c.kind == phoenix_model::ChannelKind::Text));
    }

    #[test]
    fn the_target_member_gets_the_dump_role_count() {
        let mut b = crate::MockBackend::new();
        let data = serde_json::json!({"roles": ["A", "B", "C", "D", "E", "F"], "profile": {"roles": 5, "username": "theclockmaker_y"}});
        let inner = std::sync::Arc::get_mut(&mut b.inner).unwrap().get_mut().unwrap();
        apply(&data, &mut inner.users, &mut inner.guilds, &mut inner.channels, &mut inner.roles, &mut inner.members, &mut inner.settings);
        let gid = inner.roles[0].0;
        let m = inner.members[&gid].iter().find(|m| m.user == TARGET).unwrap();
        assert_eq!(m.roles.len(), 5);
        assert!(inner.users.iter().any(|u| u.id == TARGET && u.name.as_ref() == "theclockmaker_y"));
    }

    #[test]
    fn feed_entries_are_dated_by_their_snowflake() {
        let now = 1_800_000_000;
        let data = serde_json::json!({"feed": [{"user": 3, "game": "Hearts of Iron IV", "days": 3, "first_time": true}, {"user": 5, "game": "VALORANT", "days": 1, "resurrected": true}]});
        let f = feed_from(&data, now);
        assert_eq!(f.len(), 2);
        assert_eq!((now - phoenix_backend::snowflake_time(f[0].id.0)) / 86_400, 3);
        assert_eq!((now - phoenix_backend::snowflake_time(f[1].id.0)) / 86_400, 1);
        assert!(f[0].first_time && !f[0].resurrected && f[1].resurrected);
        assert_eq!((f[0].author, f[0].game.as_deref(), f[0].content_type), (Id(3), Some("Hearts of Iron IV"), 1));
    }

    #[test]
    fn parity_messages_stay_out_of_other_channels() {
        assert!(messages(Id(1003), 0).is_empty());
        assert!(messages(DM, 0).is_empty());
    }
}

