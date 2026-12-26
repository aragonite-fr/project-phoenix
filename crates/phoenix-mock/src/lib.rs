mod accounts;
pub mod actions_mock;
pub mod admin_mock;
pub mod captcha_mock;
pub mod profile_mock;
pub mod register_mock;
pub mod demo_account;
pub mod demo_commands;
pub mod demo_media;
pub mod forum_mock;
pub mod automod_mock;
pub mod moderation_mock;
pub mod parity;
pub mod server_mock;
pub mod showcase;
pub mod stage;
pub mod writes_mock;
mod stickers;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use phoenix_backend::backend::*;
use phoenix_backend::types::home::{Relationship, RelationshipKind};
use phoenix_backend::types::pickers::{StickerData, StickerPackData};
use crate::demo_media::PEOPLE as NAMES;
use phoenix_model::*;

pub const ME: Id = Id(1);
pub const PARITY_GUILD: Id = Id(100);
pub const WAVE_DM_PEER: usize = 8;

pub fn wave_dm() -> Id {
    static ID: std::sync::OnceLock<Id> = std::sync::OnceLock::new();
    *ID.get_or_init(|| {
        let ms = fixed_now().map(|t| t as u64 * 1000).unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0));
        Id(ms.saturating_sub(1_420_070_400_000 + 3_600_000) << 22)
    })
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[(self.next() as usize) % v.len()]
    }
}

const LINES: &[&str] = &[
    "hey everyone 👋",
    "has anyone tried the new **GPUI** release?",
    "it's *really* fast, like 120fps fast",
    "`cargo build --release` takes forever on my laptop though",
    "lol",
    "same",
    "check this out https://github.com/zed-industries/zed",
    "> quoting for posterity\nthat's a hot take",
    "```rust\nfn main() {\n    println!(\"hello from phoenix\");\n}\n```",
    "||spoiler: it was the borrow checker all along||",
    "anyone up for voice later? <@1> <#1012> or <#1014>",
    "I pushed a fix to <#1003>, take a look",
    "__underlined__ and ~~struck~~ text works too",
    "brb",
    "that's wild",
    "the member list virtualization is smooth",
    "@everyone meeting in 10",
    "did you see the [docs](https://docs.rs/gpui)?",
    "ok I'm convinced, rewriting everything in rust 🦀",
    "gm",
    "can't reproduce on wayland, works fine here",
    "nvidia moment",
];

impl Inner {
    fn upsert_relationship(&mut self, user: Id, change: impl FnOnce(&mut Relationship)) -> Relationship {
        let rel = match self.relationships.iter().position(|rel| rel.user == user) {
            Some(index) => &mut self.relationships[index],
            None => self.relationships.push_mut(Relationship { user, kind: RelationshipKind::None, nickname: None, since: None, ignored: false, spam: false, note: None }),
        };
        change(rel);
        rel.clone()
    }
}

struct Inner {
    accounts: accounts::MockAccounts,
    sink: Option<EventSink>,
    next_id: u64,
    last_live: u64,
    reminders: Vec<(Id, Id)>,
    history: HashMap<Id, Vec<Message>>,
    relationships: Vec<Relationship>,
    users: Vec<User>,
    guilds: Vec<Guild>,
    channels: Vec<Channel>,
    members: HashMap<Id, Vec<Member>>,
    arrivals: HashMap<Id, phoenix_backend::types::home::Membership>,
    roles: Vec<(Id, Vec<Role>)>,
    sent_uploads: Vec<Vec<Upload>>,
    group_dms: HashMap<Id, (Channel, phoenix_backend::types::home::ChannelExtra)>,
    posts: HashMap<Id, Vec<phoenix_backend::types::commands::ForumPost>>,
    archived: HashMap<Id, Vec<phoenix_backend::types::commands::ForumPost>>,
    saved: Vec<(Id, Id)>,
    acked_channels: Vec<Id>,
    captcha_replays: Vec<Vec<(&'static str, String)>>,
    mfa: Option<phoenix_backend::types::auth::MfaOptions>,
    ip_authorized: bool,
    suspended: Option<String>,
    settings: phoenix_backend::types::synced::SyncedSettings,
    moderation: moderation_mock::State,
    automod: automod_mock::State,
    writes: writes_mock::State,
    activity_calls: Vec<String>,
    activity_bodies: Vec<serde_json::Value>,
}

impl Inner {
    fn live_id(&mut self) -> Id {
        self.last_live = (self.last_live + 1).max(forum_mock::snowflake(now()));
        Id(self.last_live)
    }
}

fn demo_arrivals() -> HashMap<Id, phoenix_backend::types::home::Membership> {
    let guild = |key: &str| std::env::var(key).ok().and_then(|v| v.parse::<u64>().ok()).map(Id);
    let member = phoenix_backend::types::home::Membership { user: ME, ..Default::default() };
    let rules = guild("PHOENIX_MOCK_RULES").map(|g| (g, phoenix_backend::types::home::Membership { pending: true, ..member }));
    let onboarding = guild("PHOENIX_MOCK_ONBOARDING").map(|g| (g, phoenix_backend::types::home::Membership { flags: 1 << 3, joined_at: Some(now()), ..member }));
    rules.into_iter().chain(onboarding).collect()
}

#[derive(Clone)]
pub struct MockBackend {
    inner: Arc<Mutex<Inner>>,
    latency: Duration,
}

impl MockBackend {
    pub fn authorizations(&self) -> Vec<(u64, serde_json::Value)> {
        self.inner.lock().map(|i| i.writes.authorizations.clone()).unwrap_or_default()
    }

    pub fn activity_calls(&self) -> Vec<String> {
        self.inner.lock().map(|i| i.activity_calls.clone()).unwrap_or_default()
    }

    pub fn activity_bodies(&self) -> Vec<serde_json::Value> {
        self.inner.lock().map(|i| i.activity_bodies.clone()).unwrap_or_default()
    }

    fn record_activity(&self, call: String) {
        if let Ok(mut i) = self.inner.lock() {
            i.activity_calls.push(call);
        }
    }
}

impl Default for MockBackend {
    fn default() -> Self {
        Self::new()
    }
}

pub const REQUEST_DM: Id = Id(960);
pub const SPAM_DM: Id = Id(961);

fn mock_requests() -> bool {
    std::env::var_os("PHX_MOCK_REQUESTS").is_some()
}

fn mock_unreads() -> bool {
    std::env::var_os("PHX_MOCK_UNREADS").is_some() || std::env::var_os("PHX_AUTOMATION").is_some()
}

pub use phoenix_i18n::stamps::fixed_now;

fn with_reply_preview(history: &[Message], id: Id) -> Option<Message> {
    let mut m = history.iter().find(|x| x.id == id)?.clone();
    if m.reply_preview.is_none()
        && let Some(r) = m.reply_to.and_then(|r| history.iter().find(|x| x.id == r))
    {
        m.reply_preview = Some((r.author, r.author_nick.clone(), r.content.clone()));
    }
    Some(m)
}

pub fn now() -> i64 {
    fixed_now().unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0))
}

fn dm_peer_state() -> Option<String> {
    std::env::var("PHX_MOCK_DM_PEER").ok()
}

fn initial_relationships() -> Vec<Relationship> {
    let peer = dm_peer_state();
    (1..NAMES.len().min(15) as u64)
        .filter(|n| *n != 1 || peer.is_none() || peer.as_deref() == Some("incoming"))
        .map(|n| Relationship {
            user: Id(n + 1),
            kind: match n {
                1 if peer.as_deref() == Some("incoming") => RelationshipKind::Incoming,
                12 if parity::load().is_none() => RelationshipKind::Incoming,
                12 | 13 => RelationshipKind::Outgoing,
                _ => RelationshipKind::Friend,
            },
            nickname: None,
            since: Some(1_700_000_000),
            ignored: false,
            spam: false,
            note: None,
        })
        .collect()
}

pub const GROUP_DM: Id = Id(950);

fn group_dm_extra() -> Option<(Id, phoenix_backend::types::home::ChannelExtra)> {
    let mode = std::env::var("PHX_MOCK_GROUP_DM").ok().or_else(|| parity::group_call().then(String::new))?;
    let own = mode == "own";
    let call = mode.is_empty();
    let members = if call { parity::call_members() } else { vec![Id(2), Id(5), Id(4), Id(16), Id(18), Id(19)] };
    Some((
        GROUP_DM,
        phoenix_backend::types::home::ChannelExtra {
            recipients: members.len(),
            group_name: (!call).then(|| "Weekend crew".into()),
            group_named: !call,
            owner: Some(if own { ME } else { Id(2) }),
            members,
            ..Default::default()
        },
    ))
}

fn spoiler_extra() -> Option<(Id, phoenix_backend::types::home::ChannelExtra)> {
    std::env::var_os("PHX_MOCK_SPOILER").map(|_| (Id(1010), phoenix_backend::types::home::ChannelExtra { spoiler: true, ..Default::default() }))
}

pub(crate) fn user(i: usize) -> User {
    let p = &NAMES[i % NAMES.len()];
    let (n, d) = (p.name, p.display);
    User {
        id: Id(i as u64 + 1),
        name: n.into(),
        display_name: d.into(),
        avatar: ImageRef::Url(p.avatar_url().into()),
        bot: n.ends_with("bot") || n == "clyde",
        verified_bot: n == "clyde",
        tag: p.tag.map(|t| (t.1.into(), p.badge_url().map(Into::into))),
        tag_guild: p.tag.map(|t| Id(t.0)),
        nameplate: None,
        name_style: match i {
            2 => Some((11, 3, vec![0x691ced])),
            3 => Some((11, 4, vec![0xf42098])),
            4 => Some((11, 5, vec![0x0fcf86])),
            5 => Some((11, 8, vec![0xe9a9d5, 0xa9ddf0, 0xb9a7ee, 0xb9eacb])),
            _ => (i % 5 == 1).then(|| (17, 1, Vec::new())),
        },
        decoration: std::env::var("PHX_MOCK_DECO").ok().map(Into::into),
        flags: if i == 1 && dm_peer_state().as_deref() == Some("provisional") { User::PROVISIONAL_ACCOUNT } else { 0 },
    }
}

impl MockBackend {
    pub fn new() -> Self {
        let locale = phoenix_backend::types::synced::SyncedSettings::default().locale;
        let mut rng = Lcg(0x5eed);
        let users: Vec<User> = (0..NAMES.len()).map(user).collect();

        let guild_names = [
            ("Rust Programming", Some(0xCE422B)),
            ("GPUI Devs", None),
            ("Discord Phoenix", Some(0xCE422B)),
            ("Linux Gaming", None),
            ("KDE Community", Some(0x1D99F3)),
            ("Wayland Club", None),
            ("Pixel Art", None),
            ("Lo-fi Beats", None),
            ("Open Source Café", None),
            ("Mechanical Keyboards", None),
        ];
        let mut guilds = Vec::new();
        let mut channels = Vec::new();
        let mut roles = Vec::new();
        let mut members = HashMap::new();
        let mut cid = 1000u64;
        for (gi, (name, banner)) in guild_names.iter().enumerate() {
            let gid = Id(100 + gi as u64);
            guilds.push(Guild {
                id: gid,
                name: (*name).into(),
                acronym: acronym(name),
                icon: ImageRef::Default((gi % 5) as u8),
                unread: gi % 3 == 1,
                mentions: if gi == 3 { 4 } else if gi == 5 { 1 } else { 0 },
                banner_color: *banner,
                owner: Some(if gi == 1 && !parity::not_owned(gid) { ME } else { Id(2) }),
                discoverable: gi == 0,
                community: true,
                boosts: [18, 3, 0, 7, 1, 14][gi % 6],
                boost_tier: [2, 1, 0, 2, 0, 3][gi % 6],
                afk_channel: None,
                system_channel: None,
                system_channel_flags: 0,
                rules_channel: None,
                member_count: None,
                splash: None,
                age_restricted: false,
            });
            let layout: &[(&str, &[(&str, ChannelKind)])] = &[
                (
                    "Information",
                    &[
                        ("welcome", ChannelKind::Text),
                        ("announcements", ChannelKind::Announcement),
                        ("rules", ChannelKind::Text),
                    ],
                ),
                (
                    "Text Channels",
                    &[
                        ("general", ChannelKind::Text),
                        ("help", ChannelKind::Forum),
                        ("showcase", ChannelKind::Text),
                        ("off-topic", ChannelKind::Text),
                        ("memes", ChannelKind::Text),
                    ],
                ),
                (
                    "Voice Channels",
                    &[
                        ("Lounge", ChannelKind::Voice),
                        ("Pair Programming", ChannelKind::Voice),
                        ("Stage", ChannelKind::Stage),
                        ("AFK", ChannelKind::Voice),
                    ],
                ),
            ];
            let mut pos = 0;
            for (cat, chans) in layout {
                cid += 1;
                let cat_id = Id(cid);
                channels.push(Channel {
                    id: cat_id,
                    guild: Some(gid),
                    parent: None,
                    name: (*cat).into(),
                    topic: None,
                    kind: ChannelKind::Category,
                    position: pos,
                    unread: false,
                    muted: false,
                    mentions: 0,
                    voice_users: vec![],
                });
                pos += 1;
                for (cn, kind) in chans.iter() {
                    cid += 1;
                    let voice_users = if *cn == "Lounge" && gi == 0 {
                        LOUNGE.to_vec()
                    } else if *cn == "Pair Programming" && gi == 0 {
                        vec![Id(6)]
                    } else if *cn == "Stage" && gi == 0 && crate::stage::enabled() {
                        crate::stage::USERS.to_vec()
                    } else {
                        vec![]
                    };
                    channels.push(Channel {
                        id: Id(cid),
                        guild: Some(gid),
                        parent: Some(cat_id),
                        name: (*cn).into(),
                        topic: match *cn {
                            "general" => Some(format!("General chat for {name}. Be nice! https://example.com/rules").into()),
                            "help" => Some("Ask questions, get answers".into()),
                            _ => None,
                        },
                        kind: *kind,
                        position: pos,
                        unread: matches!(*cn, "showcase" | "memes" | "announcements"),
                        muted: *cn == "memes",
                        mentions: if *cn == "showcase" && gi == 0 { 2 } else { 0 },
                        voice_users,
                    });
                    pos += 1;
                }
            }
            if gi == 0
                && let Some(parent) = channels.iter().find(|c| c.guild == Some(gid) && c.name.as_ref() == "Text Channels").map(|c| c.id)
            {
                let at = channels.iter().find(|c| c.guild == Some(gid) && c.name.as_ref() == "memes").map(|c| c.position).unwrap_or(pos);
                for c in channels.iter_mut().filter(|c| c.guild == Some(gid) && c.position > at) {
                    c.position += 1;
                }
                channels.push(Channel {
                    id: MEDIA_CHANNEL,
                    guild: Some(gid),
                    parent: Some(parent),
                    name: "gallery".into(),
                    topic: Some("Share your screenshots and art".into()),
                    kind: ChannelKind::Forum,
                    position: at + 1,
                    unread: false,
                    muted: false,
                    mentions: 0,
                    voice_users: vec![],
                });
            }
            let role_list = vec![
                Role { id: Id(gid.0 * 10 + 1), name: "Admin".into(), color: Some(0xE74C3C), position: 3, hoist: true, icon: None, managed: false, connection: false },
                Role { id: Id(gid.0 * 10 + 2), name: "Moderator".into(), color: Some(0x3498DB), position: 2, hoist: true, icon: None, managed: false, connection: false },
                Role { id: Id(gid.0 * 10 + 3), name: "Contributor".into(), color: Some(0x2ECC71), position: 1, hoist: true, icon: None, managed: false, connection: false },
            ];
            let mut ms = Vec::new();
            for u in &users {
                let r = rng.next() % 10;
                let mut role_ids = Vec::new();
                if u.id.0 == 2 {
                    role_ids.push(role_list[0].id);
                } else if r < 2 {
                    role_ids.push(role_list[1].id);
                } else if r < 5 {
                    role_ids.push(role_list[2].id);
                }
                let presence = match rng.next() % 6 {
                    0 => Presence::Idle,
                    1 => Presence::Dnd,
                    2 => Presence::Offline,
                    _ => Presence::Online,
                };
                let activity = match rng.next() % 5 {
                    0 => Some(phoenix_i18n::t_in(&locale, "activity.playing_n", &[("n", "Rust")])),
                    1 => Some(phoenix_i18n::t_in(&locale, "activity.listening_n", &[("n", "Spotify")])),
                    _ => None,
                };
                ms.push(Member {
                    user: u.id,
                    roles: role_ids,
                    presence: if u.id == ME { Presence::Online } else { presence },
                    activity,
                    nick: None,
                    avatar: None,
                    decoration: None,
                    nameplate: None,
                    joined_at: None,
                    rejoined: false,
                    premium_since: None,
                });
            }
            members.insert(gid, ms);
            roles.push((gid, role_list));
        }
        let mut users = users;
        let mut settings = phoenix_backend::types::synced::SyncedSettings::default();
        if let Some(d) = std::env::var("PHX_MOCK_DENSITY").ok().and_then(|d| phoenix_theme::Density::from_key(&d)) {
            settings.density = d;
        }
        if let Some(p) = parity::load() {
            parity::apply(p, &mut users, &mut guilds, &mut channels, &mut roles, &mut members, &mut settings);
            if parity::streaming() {
                parity::add_streamer(&mut users, &mut roles, &mut members);
            }
            if let Some(u) = parity::above() {
                parity::raise(u, &mut roles, &mut members);
            }
            if parity::layout_wanted() {
                parity::add_layout(&mut channels);
            }
        }

        Self {
            inner: Arc::new(Mutex::new(Inner {
                sink: None,
                arrivals: demo_arrivals(),
                next_id: 10_000_000,
                last_live: 0,
                reminders: Vec::new(),
                history: HashMap::new(),
                relationships: initial_relationships(),
                users,
                guilds,
                channels,
                members,
                roles,
                sent_uploads: Vec::new(),
                group_dms: HashMap::new(),
                posts: HashMap::new(),
                archived: HashMap::new(),
                saved: Vec::new(),
                accounts: Default::default(),
                acked_channels: Vec::new(),
                captcha_replays: Vec::new(),
                mfa: None,
                ip_authorized: false,
                suspended: None,
                settings,
                moderation: Default::default(),
                automod: Default::default(),
                writes: Default::default(),
                activity_calls: Vec::new(),
                activity_bodies: Vec::new(),
            })),
            latency: Duration::from_millis(120),
        }
    }

    fn stage_channel(&self) -> Option<Id> {
        let inner = self.inner.lock().ok()?;
        crate::stage::channel(&inner.channels)
    }

    pub fn captcha_replays(&self) -> Vec<Vec<(&'static str, String)>> {
        self.inner.lock().map(|i| i.captcha_replays.clone()).unwrap_or_default()
    }

    pub fn sent_uploads(&self) -> Vec<Vec<Upload>> {
        self.inner.lock().map(|i| i.sent_uploads.clone()).unwrap_or_default()
    }

    pub fn acked_channels(&self) -> Vec<Id> {
        self.inner.lock().map(|i| i.acked_channels.clone()).unwrap_or_default()
    }

    fn send_message_now(&self, channel: Id, content: String, reply_to: Option<Id>) -> BoxFuture<Message> {
        let inner = self.inner.clone();
        let msg = {
            let Ok(mut i) = inner.lock() else {
                return Box::pin(async { Err(BackendError("poisoned".into())) });
            };
            if let Some(alerts) = automod_mock::evaluate(&mut i, channel, &content) {
                drop(i);
                for alert in alerts {
                    self.emit_later(Duration::from_millis(30), move || AppEvent::MessageCreate(alert));
                }
                return Box::pin(async { Err(BackendError::rejected(automod_mock::BLOCKED)) });
            }
            let m = Message {
                id: i.live_id(),
                channel,
                author: ME,
                timestamp: now(),
                edited: false,
                content: content.clone().into(),
                reply_to,
                embeds: vec![],
                attachments: vec![],
                reactions: vec![],
                ..Default::default()
            };
            i.history.entry(channel).or_default().push(m.clone());
            m
        };
        if content.to_lowercase().contains("wumpus") || content.ends_with('?') {
            self.emit_later(Duration::from_millis(400), move || AppEvent::TypingStart { channel, user: Id(2), nick: None });
            let inner2 = self.inner.clone();
            let reply_to = msg.id;
            self.emit_later(Duration::from_millis(2600), move || {
                let id = inner2.lock().map(|mut i| i.live_id());
                AppEvent::MessageCreate(Message {
                    id: id.unwrap_or(Id(1)),
                    channel,
                    author: Id(2),
                    timestamp: now(),
                    edited: false,
                    content: "*wumpus noises* — this is a **mock** reply from the fake backend".into(),
                    reply_to: Some(reply_to),
                    embeds: vec![],
                    attachments: vec![],
                    reactions: vec![Reaction { emoji: "💜".into(), count: 1, me: false, emoji_id: None, ..Default::default() }],
                    ..Default::default()
                })
            });
        }
        let out = msg.clone();
        self.delayed(move || out)
    }

    pub fn synchronous() -> Self {
        Self { latency: Duration::ZERO, ..Self::new() }
    }

    fn history(inner: &mut Inner, channel: Id) -> &[Message] {
        if channel == wave_dm() {
            inner.history.entry(channel).or_default();
        }
        if !inner.history.contains_key(&channel) {
            let users: Vec<Id> = inner.users.iter().map(|u| u.id).collect();
            let media = media_posts(&users).into_iter().find(|p| p.thread == channel).and_then(|p| p.first_message);
            let mut h = match media {
                Some(first) => vec![first],
                None => match forum_mock::thread_history(&users, channel) {
                    Some(h) => h,
                    None => Self::generate_history(inner, channel),
                },
            };
            if inner.channels.iter().any(|c| c.id == channel && c.guild == Some(Id(101)) && c.name.as_ref() == "off-topic")
                && let Some(m) = h.last_mut()
            {
                m.content = format!("come hang out https://discord.gg/{DEMO_INVITE}").into();
            }
            if let Some(guild) = inner.channels.iter().find(|c| c.id == channel && c.name.as_ref() == "general").and_then(|c| c.guild)
                && h.len() > 10
            {
                let target = h[h.len() - 10].id;
                let at = h.len() - 2;
                h[at].content = format!("see the message above https://discord.com/channels/{}/{}/{}", guild.0, channel.0, target.0).into();
                h[at].embeds.clear();
            }
            inner.history.insert(channel, h);
        }
        &inner.history[&channel]
    }

    fn generate_history(inner: &mut Inner, channel: Id) -> Vec<Message> {
        let mut rng = Lcg(channel.0.wrapping_mul(2654435761));
        let n = std::env::var("PHOENIX_MOCK_HISTORY")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(120 + (rng.next() % 200) as usize);
        let mut ts = now() - n as i64 * 150 - 86_400;
        let mut out: Vec<Message> = Vec::with_capacity(n);
        let peer = (900..907).contains(&channel.0).then(|| Id(channel.0 - 898));
        let mut author = peer.unwrap_or(Id(2));
        for i in 0..n {
            ts += (rng.next() % 300) as i64 + 5;
            if rng.next().is_multiple_of(3) {
                author = match peer {
                    Some(p) => if rng.next().is_multiple_of(2) { ME } else { p },
                    None => rng.pick(&inner.users).id,
                };
            }
            inner.next_id += 1;
            let mut m = Message {
                id: Id(inner.next_id),
                channel,
                author,
                timestamp: ts,
                edited: rng.next().is_multiple_of(17),
                content: (*rng.pick(LINES)).into(),
                reply_to: None,
                embeds: vec![],
                attachments: vec![],
                reactions: vec![],
                ..Default::default()
            };
            if i > 3 && rng.next().is_multiple_of(11) {
                m.reply_to = Some(out[i - 2 - (rng.next() as usize % 2)].id);
                m.reply_mentions_author = rng.next().is_multiple_of(2);
            }
            if rng.next().is_multiple_of(9) {
                m.reactions.push(Reaction { emoji: "👍".into(), count: 1 + (rng.next() % 5) as u32, me: rng.next().is_multiple_of(2), emoji_id: None, ..Default::default() });
                if rng.next().is_multiple_of(2) {
                    m.reactions.push(Reaction { emoji: "🔥".into(), count: 1 + (rng.next() % 3) as u32, me: false, emoji_id: None, ..Default::default() });
                }
            }
            if m.content.contains("github.com") {
                m.embeds.push(Embed {
                    color: Some(0x24292F),
                    provider: Some("GitHub".into()),
                    title: Some("zed-industries/zed".into()),
                    description: Some("Code at the speed of thought – Zed is a high-performance, multiplayer code editor.".into()),
                    url: Some("https://github.com/zed-industries/zed".into()),
                    ..Default::default()
                });
            }
            if rng.next().is_multiple_of(23) {
                m.content = "".into();
                m.attachments.push(Attachment {
                    filename: "screenshot.png".into(),
                    url: "https://example.invalid/screenshot.png".into(),
                    width: 1280,
                    height: 720,
                    is_image: true,
                    size: 345_678,
                    ..Default::default()
                });
            } else if rng.next().is_multiple_of(41) {
                m.attachments.push(Attachment {
                    filename: "phoenix-0.1.0.tar.gz".into(),
                    url: "https://example.invalid/phoenix.tar.gz".into(),
                    width: 0,
                    height: 0,
                    is_image: false,
                    size: 4_213_337,
                    ..Default::default()
                });
            }
            out.push(m);
        }
        if std::env::var_os("PHX_MOCK_COMPONENTS").is_some()
            && let Some(last) = out.last_mut()
        {
            last.content = "".into();
            let v = serde_json::json!({
                "id": last.id.0.to_string(), "channel_id": channel.0.to_string(), "flags": 32768,
                "author": {"id": last.author.0.to_string(), "username": "bot", "discriminator": "0"},
                "content": "", "timestamp": "2026-01-01T00:00:00+00:00", "type": 0,
                "components": [{"type": 17, "accent_color": 0xF1C40F, "components": [
                    {"type": 10, "content": "## Rust Programming"},
                    {"type": 14, "divider": true, "spacing": 1},
                    {"type": 10, "content": "**Members**\n1358"},
                    {"type": 10, "content": "**Created**\n6 May 2025"},
                    {"type": 10, "content": "**Boost**\nLevel 2"},
                    {"type": 14, "divider": true, "spacing": 1},
                    {"type": 10, "content": "-# Requested by wumpus"}
                ]}]
            });
            if let Ok(m) = serde_json::from_value::<phoenix_api::models::Message>(v) {
                phoenix_discord::message_store::record(&m);
            }
        }
        if channel == SAFETY_DM {
            out.extend(safety_samples(channel, &mut inner.next_id, ts));
        }
        if channel == Id(900) {
            for a in crate::demo_media::viewer_samples() {
                ts += 60;
                inner.next_id += 1;
                out.push(Message { id: Id(inner.next_id), channel, author: Id(2), timestamp: ts, attachments: vec![a], ..Default::default() });
            }
        }
        if let Some(ch) = inner.channels.iter().find(|c| c.id == channel && c.name == "showcase" && c.guild == inner.guilds.first().map(|g| g.id)) {
            let (guild, general) = (ch.guild.unwrap_or_default(), inner.channels.iter().find(|c| c.guild == ch.guild && c.name == "general").map_or(channel, |c| c.id));
            out.extend(crate::showcase::messages(channel, guild, general, &mut inner.next_id, ts));
            if std::env::var_os("PHX_MOCK_A11Y").is_some() {
                let after = out.last().map_or(ts, |m| m.timestamp) + 60;
                let fixtures = crate::showcase::a11y_messages(channel, &mut inner.next_id, after);
                inner.saved.extend(fixtures.iter().map(|m| (channel, m.id)));
                out.extend(fixtures);
            }
        }
        let last = out.last().map_or(ts, |m| m.timestamp);
        out.extend(parity::messages(channel, last));
        out
    }

    fn delayed<T: Send + 'static>(&self, f: impl FnOnce() -> T + Send + 'static) -> BoxFuture<T> {
        let latency = self.latency;
        if latency.is_zero() {
            return Box::pin(futures::future::ready(Ok(f())));
        }
        Box::pin(async move {
            let (tx, rx) = futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                std::thread::sleep(latency);
                let _ = tx.send(f());
            });
            rx.await.map_err(|_| BackendError("mock canceled".into()))
        })
    }

    fn create_guild(&self, name: String, body: serde_json::Value) -> BoxFuture<phoenix_backend::types::home::NavReply> {
        let inner = self.inner.clone();
        self.delayed(move || {
            let mut state = inner.lock().unwrap();
            let gid = state.live_id();
            let mut specs = body["channels"].as_array().cloned().unwrap_or_default();
            if specs.is_empty() {
                let fr = phoenix_i18n::locale() == "fr";
                let ch = phoenix_backend::rest::add_server::tpl_ch;
                specs = vec![
                    ch("00", None, if fr { "Salons textuels" } else { "Text Channels" }, 4),
                    ch("01", Some("00"), if fr { "général" } else { "general" }, 0),
                    ch("10", None, if fr { "Salons vocaux" } else { "Voice Channels" }, 4),
                    ch("11", Some("10"), if fr { "Général" } else { "General" }, 2),
                ];
            }
            let mut parents = HashMap::new();
            let mut channels = Vec::new();
            for (position, spec) in specs.iter().enumerate() {
                let id = state.live_id();
                let kind = match spec["type"].as_u64() {
                    Some(4) => ChannelKind::Category,
                    Some(2) => ChannelKind::Voice,
                    _ => ChannelKind::Text,
                };
                if kind == ChannelKind::Category {
                    parents.insert(spec["id"].as_str().unwrap_or_default(), id);
                } else {
                    state.history.insert(id, Vec::new());
                }
                channels.push(Channel {
                    id,
                    guild: Some(gid),
                    parent: spec["parent_id"].as_str().and_then(|p| parents.get(p).copied()),
                    name: spec["name"].as_str().unwrap_or_default().to_owned().into(),
                    topic: None,
                    kind,
                    position: position as _,
                    unread: false,
                    muted: false,
                    mentions: 0,
                    voice_users: vec![],
                });
            }
            let guild = Guild {
                id: gid,
                name: name.clone().into(),
                acronym: acronym(&name),
                icon: ImageRef::Default((gid.0 % 5) as u8),
                unread: false,
                mentions: 0,
                banner_color: None,
                owner: Some(ME),
                discoverable: false,
                community: false,
                boosts: 0,
                boost_tier: 0,
                afk_channel: None,
                system_channel: channels.iter().find(|c| c.kind == ChannelKind::Text).map(|c| c.id),
                system_channel_flags: 0,
                rules_channel: None,
                member_count: Some(1),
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
            state.guilds.insert(0, guild.clone());
            state.channels.extend(channels.iter().cloned());
            state.members.insert(gid, vec![me]);
            state.roles.push((gid, Vec::new()));
            let sink = state.sink.clone();
            drop(state);
            if let Some(sink) = sink {
                sink(AppEvent::GuildCreate { guild, channels, roles: Vec::new() });
            }
            phoenix_backend::types::home::NavReply::Json(serde_json::json!({ "id": gid.0.to_string(), "name": name }))
        })
    }

    fn push_sticker(&self, channel: Id, sticker: Id) -> BoxFuture<()> {
        let Ok(mut i) = self.inner.lock() else {
            return Box::pin(async { Err(BackendError("poisoned".into())) });
        };
        let data = stickers::by_id(sticker);
        let format = data.as_ref().map_or(StickerFormat::Lottie, |s| s.format);
        Self::history(&mut i, channel);
        i.next_id += 1;
        let m = Message {
            id: Id(wave_dm().0.max(channel.0) + i.next_id),
            channel,
            author: ME,
            timestamp: now(),
            attachments: vec![Attachment {
                filename: data.map(|s| s.name).unwrap_or_default(),
                url: phoenix_media::sticker_url(sticker.0, format).unwrap_or_else(|| phoenix_media::lottie::url(sticker.0)),
                width: 160,
                height: 160,
                kind: AttachmentKind::Sticker(format),
                ..Default::default()
            }],
            ..Default::default()
        };
        i.history.entry(channel).or_default().push(m.clone());
        drop(i);
        self.emit_later(Duration::from_millis(120), move || AppEvent::MessageCreate(m));
        self.delayed(|| ())
    }

    fn apply_group_call(&self, call: &phoenix_api::rest::guild_manage::AdminCall) {
        use phoenix_api::rest::guild_manage::AdminCall as C;
        match call {
            C::EditGroupDm { channel, name: Some(name), .. } => {
                let Ok(mut guard) = self.inner.lock() else { return };
                let i = &mut *guard;
                let Some((ch, extra)) = i.group_dms.get_mut(&Id(channel.0)) else { return };
                extra.group_named = !name.is_empty();
                extra.group_name = extra.group_named.then(|| name.clone().into());
                ch.name = extra.group_name.clone().unwrap_or_else(|| {
                    let others = extra.members.iter().filter(|m| **m != ME);
                    let names: Vec<&str> = others.filter_map(|m| i.users.iter().find(|u| u.id == *m)).map(|u| u.display_name.as_ref()).collect();
                    names.join(", ").into()
                });
                let (ch, extra) = (ch.clone(), extra.clone());
                let id = ch.id;
                drop(guard);
                self.emit_later(Duration::from_millis(20), move || AppEvent::Nav(phoenix_backend::types::home::NavEvent::Extras(vec![(id, extra)])));
                self.emit_later(Duration::from_millis(40), move || AppEvent::DmUpsert(ch));
            }
            C::BulkLeaveGroupDms { channels } => {
                for id in channels.iter().map(|c| Id(c.0)) {
                    let known = self.inner.lock().is_ok_and(|mut i| i.group_dms.remove(&id).is_some());
                    if known {
                        self.emit_later(Duration::from_millis(20), move || AppEvent::DmDelete(id));
                    }
                }
            }
            _ => {}
        }
    }

    fn emit_all(&self, events: Vec<AppEvent>) {
        for event in events {
            self.emit_later(Duration::from_millis(30), move || event);
        }
    }

    fn emit_later(&self, delay: Duration, ev: impl FnOnce() -> AppEvent + Send + 'static) {
        let inner = self.inner.clone();
        if self.latency.is_zero() {
            let sink = inner.lock().ok().and_then(|i| i.sink.clone());
            if let Some(sink) = sink {
                sink(ev());
            }
            return;
        }
        std::thread::spawn(move || {
            std::thread::sleep(delay);
            let sink = inner.lock().ok().and_then(|i| i.sink.clone());
            if let Some(sink) = sink {
                sink(ev());
            }
        });
    }
}

pub const SAFETY_DM: Id = Id(906);
pub fn safety_classification() -> u64 {
    static ID: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *ID.get_or_init(|| (((now() - 3 * 86_400) * 1000 - 1_420_070_400_000).max(0) as u64) << 22)
}

fn safety_samples(channel: Id, next_id: &mut u64, ts: i64) -> Vec<Message> {
    let embed = |kind: &str, fields: &[(&str, String)]| Embed {
        kind: Some(kind.to_owned().into()),
        fields: fields.iter().map(|(n, v)| phoenix_model::EmbedField { name: (*n).into(), value: v.clone().into(), inline: false }).collect(),
        ..Default::default()
    };
    let secs = (ts - 3 * 86_400) as f64;
    let cards = [
        embed(
            "safety_system_notification",
            &[
                ("icon_type", "danger".into()),
                ("header", "We took action on your account".into()),
                ("body", "One of your messages broke the Community Guidelines.".into()),
                ("timestamp", format!("{secs}")),
                ("theme", "danger".into()),
                ("ctas", "policy_violation_detail,learn_more_link".into()),
                ("learn_more_link", "https://support.discord.com/hc/articles/18210965981847".into()),
                ("classification_id", safety_classification().to_string()),
            ],
        ),
        embed("safety_policy_notice", &[("classification_id", safety_classification().to_string()), ("incident_time", format!("{secs}"))]),
    ];
    cards
        .into_iter()
        .enumerate()
        .map(|(i, e)| {
            *next_id += 1;
            Message { id: Id(*next_id), channel, author: Id(8), timestamp: ts + 60 * (i as i64 + 1), embeds: vec![e], ..Default::default() }
        })
        .collect()
}

pub fn mock_safety_hub(now: chrono::DateTime<chrono::Utc>) -> phoenix_backend::backend::SuspendedHub {
    phoenix_backend::backend::SuspendedHub {
        state: 200,
        violations: vec![phoenix_backend::backend::Violation {
            id: safety_classification(),
            description: "Spam".into(),
            expires: Some(now + chrono::Duration::days(87)),
            explainer_link: Some("https://discord.com/safety/platform-manipulation-policy-explainer".to_owned()),
            flagged: Some(phoenix_backend::backend::FlaggedMessage { content: "Free Nitro for everyone, claim it here before it runs out!".into(), attachments: Vec::new() }),
            ..Default::default()
        }],
        appeal_eligible: true,
        username: "phoenix".into(),
        ..Default::default()
    }
}

pub const LOUNGE: [Id; 3] = [Id(3), Id(4), Id(7)];

pub fn mock_suspended_hub(who: &str, now: chrono::DateTime<chrono::Utc>) -> Option<phoenix_backend::backend::SuspendedHub> {
    let snowflake = |at: chrono::DateTime<chrono::Utc>| ((at.timestamp_millis() - 1_420_070_400_000).max(0) as u64) << 22;
    let day = chrono::Duration::days(1);
    let v = |at, description: &str, expires, guild: Option<(&str, bool)>| phoenix_backend::backend::Violation {
        id: snowflake(at),
        description: description.into(),
        expires: Some(expires),
        guild: guild.map(|(n, o)| (n.to_owned(), o)),
        explainer_link: Some("https://discord.com/safety/platform-manipulation-policy-explainer".to_owned()),
        ..Default::default()
    };
    let hub = |violations| phoenix_backend::backend::SuspendedHub { appeal_eligible: true, state: 500, violations, username: "phoenix".into(), ..Default::default() };
    match who {
        "suspended@phoenix.demo" => {
            let mut spam = v(now - chrono::Duration::hours(3), "Spam", now + day * 90, None);
            spam.flagged = Some(phoenix_backend::backend::FlaggedMessage {
                content: "Free Nitro for everyone, claim it here before it runs out!".into(),
                attachments: vec!["nitro.png".into()],
            });
            Some(phoenix_backend::backend::SuspendedHub {
                dsa_eligible: true,
                ..hub(vec![
                    spam,
                    v(now - day * 12, "Harassment", now + day * 60, None),
                    v(now - day * 40, "Raids", now + day * 30, Some(("Phoenix Lounge", true))),
                    v(now - day * 200, "Self-bots", now + day * 10, None),
                    v(now - day * 300, "Spam", now - day * 120, None),
                ])
            })
        }
        "coppa@phoenix.demo" | "underage@phoenix.demo" => {
            let mut age = v(now - day * 2, "Underage user", now + day * 365, None);
            age.coppa = true;
            Some(phoenix_backend::backend::SuspendedHub { underage_decided: who == "underage@phoenix.demo", ..hub(vec![age]) })
        }
        _ => None,
    }
}

pub fn mock_mfa(login: &str) -> Option<phoenix_backend::types::auth::MfaOptions> {
    use phoenix_backend::types::auth::MfaOptions;
    let (name, domain) = login.split_once('@')?;
    if domain != "phoenix.demo" {
        return None;
    }
    match name {
        "mfa" => Some(MfaOptions { totp: true, sms: true, backup: true, webauthn: true }),
        "totp" => Some(MfaOptions { totp: true, backup: true, ..Default::default() }),
        "sms" => Some(MfaOptions { sms: true, ..Default::default() }),
        "key" => Some(MfaOptions { webauthn: true, ..Default::default() }),
        _ => None,
    }
}

pub fn mock_mfa_check(method: phoenix_backend::types::auth::MfaMethod, code: &str) -> Result<(), String> {
    use phoenix_backend::types::auth::MfaMethod;
    match (method, code) {
        (MfaMethod::Totp | MfaMethod::Sms, "123456") | (MfaMethod::Backup, "abcd1234") => Ok(()),
        (_, "999999") => Err("Invalid two-factor auth ticket".into()),
        _ => Err("Invalid two-factor code".into()),
    }
}

const DEMO_TAG_GUILD: Id = Id(100);
pub const MEDIA_CHANNEL: Id = Id(9_160_000);
const MEDIA_TAGS: [(u64, &str); 3] = [(9_160_101, "Screenshots"), (9_160_102, "Art"), (9_160_103, "Setups")];

fn media_posts(users: &[Id]) -> Vec<phoenix_backend::types::commands::ForumPost> {
    let people = crate::demo_media::PEOPLE;
    let image = |k: usize| {
        let p = &people[k % people.len()];
        let (id, hash) = p.avatar;
        let ext = if hash.starts_with("a_") { "gif" } else { "png" };
        Attachment {
            id: Id(9_160_500 + k as u64),
            filename: format!("{}.{ext}", p.name).into(),
            url: format!("{}/avatars/{id}/{hash}.{ext}?size=1024", phoenix_api::models::CDN_BASE).into(),
            width: 1024,
            height: 1024,
            is_image: true,
            kind: AttachmentKind::Image,
            ..Default::default()
        }
    };
    let posts: [(&str, &[usize], &[u64], u32); 6] = [
        ("My new desk setup", &[0], &[9_160_103], 14),
        ("Fan art of the Phoenix logo", &[1, 2], &[9_160_102], 6),
        ("Screenshot dump from last weekend", &[3, 4, 5, 6, 7, 8], &[9_160_101], 22),
        ("Animated avatar test", &[people.len() - 1], &[9_160_102], 3),
        ("Three angles", &[9, 10, 11], &[9_160_101, 9_160_103], 9),
        ("Sunset", &[12], &[], 1),
    ];
    posts
        .iter()
        .enumerate()
        .map(|(k, (title, imgs, tags, count))| {
            let at = forum_mock::epoch() - 3_600 * (k as i64 * 7 + 2);
            let thread = Id(forum_mock::snowflake(at) + 2 + k as u64);
            let author = users.get(k % users.len().max(1) + 1).copied().unwrap_or(ME);
            phoenix_backend::types::commands::ForumPost {
                thread,
                title: (*title).to_string(),
                tags: tags.iter().map(|t| Id(*t)).collect(),
                message_count: *count,
                first_message: Some(Message {
                    id: thread,
                    channel: thread,
                    author,
                    timestamp: at,
                    attachments: imgs.iter().map(|i| image(*i)).collect(),
                    ..Default::default()
                }),
                owner: Some(author),
                last_message: None,
                member_ids_preview: users.iter().skip(k).take(3).copied().collect(),
                member_count: 3,
                pinned: k == 0,
                archived: false,
                locked: k == 0 && parity::load().is_some(),
            }
        })
        .collect()
}

pub const DEMO_THREAD: Id = Id(9_170_000);

fn demo_thread(channels: &[Channel]) -> Option<Channel> {
    std::env::var_os("PHX_MOCK_THREAD")?;
    let parent = channels.iter().find(|c| c.id == Id(1006) && c.kind == ChannelKind::Text)?;
    Some(Channel { id: DEMO_THREAD, parent: Some(parent.id), name: "Build notes".into(), topic: None, position: 0, unread: false, muted: false, mentions: 0, voice_users: vec![], ..parent.clone() })
}

fn other_active_threads(parent: &Channel) -> Vec<Channel> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    ["release notes draft", "bug triage for the voice panel", "weekend game night", "screenshots"]
        .iter()
        .enumerate()
        .map(|(i, name)| Channel {
            id: Id((now.saturating_sub(1_420_070_400_000 + (i as u64 + 1) * 2_700_000)) << 22),
            parent: Some(parent.id),
            name: (*name).into(),
            topic: None,
            position: 0,
            unread: false,
            muted: false,
            mentions: 0,
            voice_users: vec![],
            ..parent.clone()
        })
        .collect()
}

const DEMO_INVITE: &str = "phoenix-demo";

const DEMO_WISHLIST: [(&str, &str, &str); 3] = [("3", "Fall Leaves", "2026-10-02T12:00:00+00:00"), ("5", "Ramen", "2026-11-25T12:00:00+00:00"), ("6", "Koi Pond", "2026-11-27T12:00:00+00:00")];

const DEMO_EMOJIS: [(u64, &str); 3] = [(1572196395941892188, "a_Kanna1"), (1572196427612815391, "a_Kanna2"), (1572196459565158461, "a_Kanna3")];

const DEMO_GIF_CATEGORIES: [&str; 6] = ["Happy", "Thumbs Up", "Excited", "Dance", "Thank You", "Hello"];

fn demo_gifs() -> Vec<phoenix_backend::types::pickers::GifItem> {
    let item = |url: String| {
        let url: gpui::SharedString = url.into();
        phoenix_backend::types::pickers::GifItem { url: url.clone(), preview: url, width: 160, height: 160 }
    };
    DEMO_EMOJIS
        .iter()
        .map(|(id, _)| item(format!("{}/emojis/{id}.webp?size=160&animated=true", phoenix_api::models::CDN_BASE)))
        .chain(NAMES.iter().filter(|p| p.avatar.1.starts_with("a_")).map(|p| item(p.avatar_url())))
        .collect()
}

fn demo_gif_search(query: &str) -> Vec<phoenix_backend::types::pickers::GifItem> {
    let mut gifs = demo_gifs();
    if !gifs.is_empty() {
        let shift = query.trim().chars().map(|c| c as usize).sum::<usize>() % gifs.len();
        gifs.rotate_left(shift);
    }
    gifs
}

impl Backend for MockBackend {
    fn guarded_write(&self, w: phoenix_api::rest::guard::GuardedWrite) -> BoxFuture<()> {
        let refused = BackendError(w.refusal().to_string());
        let id = w.path.strip_prefix("/channels/").and_then(|p| p.strip_suffix("/voice-status")).and_then(|p| p.parse::<u64>().ok());
        let target = id.and_then(|id| {
            let probe = phoenix_api::rest::guard::GuardedWrite::voice_channel_status(id, "");
            if w.method != probe.method || w.path != probe.path {
                return None;
            }
            let status = w.body.as_ref()?.get("status")?.as_str()?.to_owned();
            let i = self.inner.lock().ok()?;
            let c = i.channels.iter().find(|c| c.id == Id(id) && c.kind == ChannelKind::Voice)?;
            Some((c.id, c.unread, c.mentions, status))
        });
        let Some((channel, unread, mentions, status)) = target else {
            let events = self.inner.lock().ok().and_then(|mut i| writes_mock::guarded(&mut i, &w));
            let Some(events) = events else { return Box::pin(async move { Err(refused) }) };
            self.emit_all(events);
            return Box::pin(async { Ok(()) });
        };
        phoenix_backend::voice_start_time::set_channel_status(channel.0, Some(&status));
        self.emit_later(self.latency, move || AppEvent::ChannelUnread { channel, unread, mentions });
        Box::pin(async { Ok(()) })
    }
    fn shop_storefront(&self) -> BoxFuture<serde_json::Value> {
        let v = parity::shop("storefront");
        Box::pin(async move { Ok(v) })
    }
    fn shop_home(&self) -> BoxFuture<serde_json::Value> {
        let v = parity::shop_home();
        Box::pin(async move { Ok(v) })
    }
    fn storefront_promotions(&self) -> BoxFuture<serde_json::Value> {
        let v = parity::shop_promo("promotions");
        Box::pin(async move { Ok(v) })
    }
    fn sequenced_offers(&self) -> BoxFuture<serde_json::Value> {
        let v = parity::shop_promo("sequenced_offers");
        Box::pin(async move { Ok(v) })
    }
    fn game_shops(&self) -> BoxFuture<serde_json::Value> {
        let v = parity::shop("game_shops");
        Box::pin(async move { Ok(v) })
    }
    fn game_storefront(&self, _app: u64) -> BoxFuture<serde_json::Value> {
        let v = parity::shop("game_storefront");
        Box::pin(async move { Ok(v) })
    }
    fn guild_permissions(&self, guild: Id) -> u64 {
        let owner = self.inner.lock().ok().is_some_and(|i| i.guilds.iter().any(|g| g.id == guild && g.owner == Some(ME)));
        parity::guild_permissions(guild, owner)
    }
    fn guild_emojis(&self, guild: Id) -> Vec<phoenix_backend::types::pickers::GuildEmoji> {
        if guild != Id(100) {
            return Vec::new();
        }
        DEMO_EMOJIS
            .iter()
            .map(|&(id, name)| phoenix_backend::types::pickers::GuildEmoji { id: Id(id), name: name.into(), animated: true, guild, available: true })
            .chain(parity::reaction_emojis(guild))
            .collect()
    }
    fn expression_frecency(&self) -> BoxFuture<phoenix_backend::types::pickers::Frecency> {
        let emojis = DEMO_EMOJIS.iter().rev().map(|(id, _)| id.to_string().into()).collect();
        let reactions = parity::reaction_keys().into_iter().map(Into::into).collect();
        Box::pin(async move { Ok(phoenix_backend::types::pickers::Frecency { emojis, reactions, ..Default::default() }) })
    }
    fn gif_trending(&self) -> BoxFuture<phoenix_backend::types::pickers::GifHome> {
        let gifs = demo_gifs();
        let home = phoenix_backend::types::pickers::GifHome {
            trending_preview: gifs.first().map(|g| g.preview.clone()),
            categories: DEMO_GIF_CATEGORIES
                .iter()
                .zip(gifs.iter().cycle())
                .map(|(name, g)| phoenix_backend::types::pickers::GifCategoryTile { name: (*name).into(), preview: g.preview.clone() })
                .collect(),
        };
        Box::pin(async move { Ok(home) })
    }
    fn gif_trending_gifs(&self) -> BoxFuture<Vec<phoenix_backend::types::pickers::GifItem>> {
        let gifs = demo_gifs();
        Box::pin(async move { Ok(gifs) })
    }
    fn gif_search(&self, query: String) -> BoxFuture<Vec<phoenix_backend::types::pickers::GifItem>> {
        let gifs = demo_gif_search(&query);
        Box::pin(async move { Ok(gifs) })
    }

    fn nav(&self, req: phoenix_backend::types::home::NavRequest) -> BoxFuture<phoenix_backend::types::home::NavReply> {
        use phoenix_backend::types::home::{InvitePreview, NavEvent, RelAction};
        use phoenix_backend::types::home::NavReply;
        use phoenix_backend::types::home::NavRequest;
        match req {
            NavRequest::FetchMemberVerification(_) => self.delayed(|| {
                NavReply::Json(serde_json::json!({ "version": "2026-01-01T00:00:00+00:00", "form_fields": [
                    { "field_type": "TERMS", "values": ["Restez courtois.", "Pas de publicité.", "Respectez le thème des salons."] }
                ] }))
            }),
            NavRequest::FetchOnboarding(guild) => self.delayed(move || {
                let mut v = crate::server_mock::reply(&phoenix_api::rest::guild_server::ServerCall::Onboarding { guild: phoenix_api::models::Snowflake(guild.0) });
                v["enabled"] = true.into();
                NavReply::Json(v)
            }),
            NavRequest::SubmitMemberVerification { guild, .. } => {
                if let Some(m) = self.inner.lock().unwrap().arrivals.get_mut(&guild) {
                    m.pending = false;
                }
                self.delayed(|| NavReply::Done)
            }
            NavRequest::SubmitOnboarding { guild, .. } => {
                if let Some(m) = self.inner.lock().unwrap().arrivals.get_mut(&guild) {
                    m.flags |= 1 << 1;
                }
                self.delayed(|| NavReply::Done)
            }
            NavRequest::FetchInvite(code) if code == DEMO_INVITE => {
                let inner = self.inner.clone();
                self.delayed(move || {
                    let guild = inner.lock().ok().and_then(|i| i.guilds.iter().find(|g| g.id == Id(102)).map(|g| (g.id, g.name.clone(), g.icon.clone())));
                    let (id, name, icon) = guild.unwrap_or((Id(102), "Discord Phoenix".into(), ImageRef::Default(2)));
                    NavReply::Invite(Box::new(InvitePreview {
                        code: code.into(),
                        guild: Some(id),
                        guild_name: name,
                        guild_icon: Some(icon),
                        online: 42,
                        members: 128,
                        ..Default::default()
                    }))
                })
            }
            NavRequest::Relationship { user, action: action @ (RelAction::Block | RelAction::Ignore | RelAction::Remove | RelAction::Accept) } => {
                let inner = self.inner.clone();
                self.delayed(move || {
                    let mut state = inner.lock().unwrap();
                    let event = if matches!(action, RelAction::Remove) {
                        state.relationships.retain(|rel| rel.user != user);
                        NavEvent::RelationshipRemove(user)
                    } else {
                        let rel = state.upsert_relationship(user, |rel| {
                            if matches!(action, RelAction::Block) {
                                rel.kind = RelationshipKind::Blocked;
                            } else if matches!(action, RelAction::Accept) {
                                rel.kind = RelationshipKind::Friend;
                                rel.since = Some(now());
                            } else {
                                rel.ignored = true;
                            }
                        });
                        NavEvent::RelationshipUpsert(rel)
                    };
                    let sink = state.sink.clone();
                    drop(state);
                    if let Some(sink) = sink {
                        sink(AppEvent::Nav(event));
                    }
                    NavReply::Done
                })
            }
            NavRequest::Relationship { action: RelAction::AddByTag { tag, .. }, .. } => {
                let inner = self.inner.clone();
                self.delayed(move || {
                    let mut state = inner.lock().unwrap();
                    let wanted = tag.trim().trim_start_matches('@').to_lowercase();
                    let Some(user) = state.users.iter().skip(1).find(|u| u.name.to_lowercase() == wanted).map(|u| u.id) else {
                        return NavReply::Done;
                    };
                    let rel = state.upsert_relationship(user, |rel| {
                        if rel.kind == RelationshipKind::None {
                            rel.kind = RelationshipKind::Outgoing;
                            rel.since = Some(now());
                        }
                    });
                    let sink = state.sink.clone();
                    drop(state);
                    if let Some(sink) = sink {
                        sink(AppEvent::Nav(NavEvent::RelationshipUpsert(rel)));
                    }
                    NavReply::Done
                })
            }
            NavRequest::CreateGuild { name, icon, template, community } => {
                let body = phoenix_backend::rest::add_server::create_guild_body(&name, icon.as_deref(), template.as_deref(), community);
                self.create_guild(name.trim().to_owned(), body)
            }
            NavRequest::FetchInvite(code) => {
                let found = self.inner.lock().ok().and_then(|i| writes_mock::invite(&i, &code));
                match found {
                    Some(p) => self.delayed(move || NavReply::Invite(Box::new(p))),
                    None => Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.offline").to_string())) }),
                }
            }
            NavRequest::AcceptInvite(code, _) => {
                let joined = self.inner.lock().ok().and_then(|mut i| writes_mock::join(&mut i, &code));
                match joined {
                    Some((reply, events)) => {
                        self.emit_all(events);
                        self.delayed(move || NavReply::Json(reply))
                    }
                    None => Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.offline").to_string())) }),
                }
            }
            NavRequest::CreateInvite(channel) => self.delayed(move || NavReply::Text(format!("https://discord.gg/phoenix{}", channel.0).into())),
            NavRequest::MessageRequestPreviews(ids) => {
                let inner = self.inner.clone();
                self.delayed(move || {
                    let Ok(mut i) = inner.lock() else { return NavReply::Previews(Vec::new()) };
                    NavReply::Previews(ids.iter().map(|c| (*c, Self::history(&mut i, *c).last().cloned())).collect())
                })
            }
            _ => Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.offline").to_string())) }),
        }
    }
    fn is_media_channel(&self, channel: Id) -> bool {
        channel == MEDIA_CHANNEL && parity::load().is_none()
    }

    fn forum_tags(&self, forum: Id) -> Vec<phoenix_backend::types::commands::ForumTag> {
        if forum != MEDIA_CHANNEL {
            let forum_kind = self.inner.lock().is_ok_and(|i| i.channels.iter().any(|c| c.id == forum && c.kind == ChannelKind::Forum));
            return if forum_kind { forum_mock::help_tags() } else { Vec::new() };
        }
        MEDIA_TAGS.iter().map(|(id, name)| phoenix_backend::types::commands::ForumTag { id: Id(*id), name: (*name).into(), emoji: None, moderated: false }).collect()
    }

    fn load_settings(&self) -> BoxFuture<phoenix_backend::types::synced::SyncedSettings> {
        let settings = self.inner.lock().unwrap().settings.clone();
        Box::pin(async move { Ok(settings) })
    }

    fn save_settings(&self, patch: phoenix_backend::types::synced::SettingsPatch) -> BoxFuture<phoenix_backend::types::synced::SyncedSettings> {
        let mut inner = self.inner.lock().unwrap();
        inner.settings.apply(&patch);
        let settings = inner.settings.clone();
        Box::pin(async move { Ok(settings) })
    }

    fn user_experiments(&self) -> BoxFuture<Vec<(u32, i64)>> {
        let list = parity::experiments();
        Box::pin(async move { Ok(list) })
    }
    fn voice_regions(&self) -> BoxFuture<Vec<(gpui::SharedString, gpui::SharedString)>> {
        let regions = ["Atlanta", "Brazil", "Hong Kong", "India", "Japan", "Rotterdam", "Russia", "Singapore", "South Africa", "Sydney", "US Central", "US East", "US South", "US West"];
        Box::pin(async move { Ok(regions.iter().map(|n| (gpui::SharedString::from(n.to_lowercase().replace(' ', "-")), gpui::SharedString::from(*n))).collect()) })
    }
    fn activity_launch(&self, guild: Option<Id>, channel: Id, application: Id) -> BoxFuture<phoenix_backend::backend::ActivityInstance> {
        let location = match guild {
            Some(g) => format!("gc-{}-{}", g.0, channel.0),
            None => format!("pc-{}", channel.0),
        };
        let activity = phoenix_model::guild_live::Activity {
            channel: Some(channel.0),
            users: Vec::new(),
            launch_id: Some("1".into()),
            composite_instance_id: Some(format!("i-1-{location}")),
        };
        self.record_activity(format!("launch {} {}", channel.0, application.0));
        Box::pin(async move { Ok(phoenix_backend::backend::ActivityInstance { location, application, activity }) })
    }
    fn activity_leave(&self, application: Id, location: String, instance: String) -> BoxFuture<()> {
        self.record_activity(format!("leave {} {location} {instance}", application.0));
        Box::pin(async { Ok(()) })
    }
    fn activity_authorize(&self, path: String, body: serde_json::Value) -> BoxFuture<String> {
        self.record_activity(format!("authorize {path}"));
        if let Ok(mut i) = self.inner.lock() {
            i.activity_bodies.push(body);
        }
        Box::pin(async { Ok("mock-code".to_owned()) })
    }
    fn activity_authenticate(&self, _access_token: String) -> BoxFuture<serde_json::Value> {
        self.record_activity("authenticate".into());
        let v = serde_json::json!({
            "application": {"id": "9001", "name": "Pixel Garden", "description": "Grow a shared garden with friends.", "icon": null},
            "scopes": ["identify"],
            "expires": "2030-01-01T00:00:00+00:00",
        });
        Box::pin(async move { Ok(v) })
    }
    fn activity_shelf(&self, _guild: Option<Id>) -> BoxFuture<serde_json::Value> {
        let act = |id: u64, rank: i64| serde_json::json!({"application_id": id.to_string(), "shelf_rank": rank});
        let app = |id: u64, name: &str, desc: &str, max: u64| serde_json::json!({"id": id.to_string(), "name": name, "description": desc, "max_participants": max});
        let v = serde_json::json!({
            "activities": [act(9004, 1), act(9001, 2), act(9003, 3), act(9006, 4)],
            "applications": [
                app(9001, "Pixel Garden", "Grow a shared garden with friends.", 8),
                app(9003, "Tiny Racers", "Quick races for up to eight players.", 8),
                app(9004, "Watch Party", "Watch videos together in sync.", 0),
                app(9006, "Sudoku Club", "Solve the daily grid together.", 4),
            ],
            "assets": {}
        });
        Box::pin(async move { Ok(v) })
    }
    fn directory_get(&self, path: String) -> BoxFuture<serde_json::Value> {
        let v = if path.contains("/sessions/demo-session/") {
            serde_json::json!({"button_urls": ["https://github.com/RoxasYTB/project-phoenix", "https://github.com/RoxasYTB/project-phoenix/releases"]})
        } else {
            demo_directory_app(&path).or_else(|| self.inner.lock().ok().and_then(|i| writes_mock::install_directory(&i, &path))).unwrap_or(serde_json::Value::Null)
        };
        Box::pin(async move { Ok(v) })
    }
    fn app_directory_collections(&self, _locale: String) -> BoxFuture<serde_json::Value> {
        let app = |id: u64, name: &str, desc: &str, pos: i64| {
            serde_json::json!({"type": 1, "position": pos, "application": {"id": id.to_string(), "name": name, "description": desc}})
        };
        let v = serde_json::json!([
            {"title": "Promoted", "type": 5, "position": 1, "application_directory_collection_items": [
                app(9001, "Pixel Garden", "Grow a shared garden with friends.", 1),
                app(9002, "Word Ladder", "One daily word puzzle for the whole server.", 2),
                app(9003, "Tiny Racers", "Quick races for up to eight players.", 3),
                app(9004, "Watch Party", "Watch videos together in sync.", 4),
            ]},
            {"title": "Puzzle Games", "type": 4, "position": 2, "application_directory_collection_items": [
                app(9002, "Word Ladder", "One daily word puzzle for the whole server.", 1),
                app(9005, "Hex Tiles", "Slide hexagons into place.", 2),
                app(9006, "Sudoku Club", "Solve the daily grid together.", 3),
                app(9007, "Block Drop", "Clear lines before the stack fills.", 4),
                app(9008, "Maze Run", "Find the exit first.", 5),
            ]},
            {"title": "Chill Together", "type": 4, "position": 3, "application_directory_collection_items": [
                app(9004, "Watch Party", "Watch videos together in sync.", 1),
                app(9009, "Sketchboard", "Draw on one canvas.", 2),
            ]},
        ]);
        Box::pin(async move { Ok(v) })
    }
    fn notify_prefs(&self) -> Option<Arc<phoenix_backend::types::notify_prefs::NotifyPrefs>> {
        static PREFS: std::sync::OnceLock<Arc<phoenix_backend::types::notify_prefs::NotifyPrefs>> = std::sync::OnceLock::new();
        Some(PREFS.get_or_init(|| {
            let mut p = phoenix_backend::types::notify_prefs::NotifyPrefs::default();
            p.update(&serde_json::json!({
                "guild_id": "100",
                "message_notifications": 1,
                "channel_overrides": [
                    {"channel_id": "1003", "message_notifications": 0, "muted": false},
                    {"channel_id": "1006", "message_notifications": 1, "muted": false},
                    {"channel_id": "1010", "message_notifications": 2, "muted": true},
                ],
            }));
            if let Ok(g) = std::env::var("PHX_MOCK_OPT_IN") {
                p.update(&serde_json::json!({"guild_id": g, "flags": phoenix_backend::types::notify_prefs::OPT_IN_CHANNELS_ON, "channel_overrides": []}));
            }
            Arc::new(p)
        }).clone())
    }
    fn games(&self, ids: Vec<u64>) -> BoxFuture<Vec<phoenix_backend::types::profile_games::Game>> {
        let games = ids.into_iter().filter(|i| *i == 50).map(|id| phoenix_backend::types::profile_games::Game { id, name: "Ferris Quest".into(), cover: None, icon: Some(NAMES[5].avatar_url().into()) }).collect();
        Box::pin(async move { Ok(games) })
    }
    fn profile_widgets(&self, user: Id) -> BoxFuture<Vec<phoenix_backend::types::profile_widgets::AppWidget>> {
        let widgets: Vec<_> = (user == ME).then(parity::account_widget).flatten().into_iter().collect();
        Box::pin(async move { Ok(widgets) })
    }
    fn game_widgets(&self, user: Id) -> BoxFuture<Vec<phoenix_backend::types::profile_games::GameWidget>> {
        use phoenix_backend::types::profile_games::Game;
        use phoenix_backend::types::profile_games::GameWidget;
        use phoenix_backend::types::profile_games::Kind;
        let g = |id: u64, n: &str| Game { id, name: n.to_owned().into(), cover: None, icon: None };
        let icon = |id: u64, n: &str, who: usize| Game { icon: Some(NAMES[who].avatar_url().into()), ..g(id, n) };
        let widgets = if user == Id(2) {
            vec![
                GameWidget { kind: Kind::Favorite, games: vec![icon(1, "Ferris Quest", 3)], order: 0 },
                GameWidget { kind: Kind::Current, games: vec![icon(2, "Crab Kart", 5), icon(3, "Borrow Checker", 6)], order: 1 },
                GameWidget { kind: Kind::WantToPlay, games: vec![icon(5, "Lifetime Legends", 7), g(6, "Cargo Cult")], order: 2 },
                GameWidget {
                    kind: Kind::Played,
                    games: vec![icon(4, "Rustlings", 4), icon(7, "Unsafe Island", 2), g(8, "Trait Bound"), g(9, "Macro Maze"), g(10, "Async Odyssey"), g(11, "Pin Project")],
                    order: 3,
                },
            ]
        } else {
            vec![
                GameWidget { kind: Kind::Favorite, games: vec![g(1, "Ferris Quest")], order: 1 },
                GameWidget { kind: Kind::Played, games: vec![g(2, "Crab Kart"), g(3, "Borrow Checker"), g(4, "Rustlings")], order: 2 },
            ]
        };
        Box::pin(async move { Ok(widgets) })
    }
    fn wishlist(&self, user: Id) -> BoxFuture<Vec<phoenix_backend::types::wishlist::WishItem>> {
        use phoenix_backend::types::wishlist::WishItem;
        use phoenix_backend::types::wishlist::parse_ms;
        let it = |sku: &str, name: &str, at: &str| WishItem {
            name: name.to_owned().into(),
            image: sku.parse::<usize>().ok().map(|i| NAMES[i % NAMES.len()].avatar_url().into()),
            sku: sku.to_owned().into(),
            wishlist: "7".into(),
            added_at: parse_ms(at),
        };
        let items = if user == Id(2) { DEMO_WISHLIST.iter().map(|(sku, name, at)| it(sku, name, at)).collect() } else { Vec::new() };
        Box::pin(async move { Ok(items) })
    }
    fn storefront_skus(&self, skus: Vec<u64>) -> BoxFuture<Vec<phoenix_api::rest::collectibles::LookSku>> {
        let found = DEMO_WISHLIST
            .iter()
            .filter_map(|(sku, name, _)| {
                let id = sku.parse::<u64>().ok().filter(|id| skus.contains(id))?;
                Some(phoenix_api::rest::collectibles::LookSku {
                    sku: id,
                    kind: 1,
                    name: (*name).to_owned(),
                    shoppable: true,
                    item: serde_json::json!({ "staticFrameSrc": NAMES[id as usize % NAMES.len()].avatar_url() }),
                    summary: "A demo profile effect from the wishlist.".to_owned(),
                    background: None,
                    prices: serde_json::Value::Null,
                })
            })
            .collect();
        Box::pin(async move { Ok(found) })
    }
    fn wishlist_acked(&self, user: Id) -> BoxFuture<Option<i64>> {
        let seen = if parity::load().is_some() { "2026-12-01T00:00:00+00:00" } else { "2026-11-01T00:00:00+00:00" };
        let at = (user == Id(2)).then(|| phoenix_backend::types::wishlist::parse_ms(seen)).flatten();
        Box::pin(async move { Ok(at) })
    }
    fn nitro_tier(&self) -> Option<u8> {
        if std::env::var_os("PHX_NO_PREMIUM").is_some() {
            Some(0)
        } else {
            Some(2)
        }
    }
    fn soundboard_default_sounds(&self) -> BoxFuture<Vec<SoundboardSound>> {
        Box::pin(async {
            Ok([(1, "quack", "🦆"), (2, "airhorn", "🔊"), (3, "cricket", "🦗"), (4, "golf clap", "👏"), (5, "sad horn", "🎺"), (7, "ba dum tss", "🥁")]
                .into_iter()
                .map(|(id, name, emoji)| SoundboardSound {
                    id: Id(id),
                    name: Some(name.into()),
                    emoji_name: Some(emoji.into()),
                    available: true,
                    volume: 1.,
                    ..Default::default()
                })
                .collect())
        })
    }

    fn request_soundboard_sounds(&self, guilds: Vec<Id>) {
        for guild in guilds {
            let sounds = [(901, "Synth chime", "🎵"), (902, "Door bell", "🔔"), (903, "Applause", "👏"), (904, "Drum roll", "🥁")]
                .into_iter()
                .map(|(id, name, emoji)| SoundboardSound {
                    id: Id(guild.0.wrapping_mul(1_000).wrapping_add(id)),
                    guild: Some(guild),
                    name: Some(name.into()),
                    emoji_name: Some(emoji.into()),
                    available: true,
                    volume: 1.,
                    user: Some(Id(2)),
                    ..Default::default()
                })
                .collect();
            self.emit_later(Duration::from_millis(60), move || AppEvent::SoundboardSounds { guild, sounds });
        }
    }

    fn send_soundboard_sound(&self, _channel: Id, _sound: SoundboardSound) -> BoxFuture<()> {
        self.delayed(|| ())
    }

    fn user_profile(&self, user: Id, _guild: Option<Id>) -> BoxFuture<phoenix_backend::types::presence::Profile> {
        let private = user == Id(2) && dm_peer_state().as_deref() == Some("private");
        let users: Vec<User> = self.inner.lock().map(|i| i.users.clone()).unwrap_or_default();
        let (bio, pronouns, banner, banner_removed, applied) = self.inner.lock().ok().filter(|_| user == ME).map(|i| (i.writes.bio.clone(), i.writes.pronouns.clone(), i.writes.banner.clone(), i.writes.banner_removed, i.writes.applied.clone())).unwrap_or_default();
        Box::pin(async move {
            if private {
                Ok(phoenix_backend::types::presence::Profile { user, private: true, created: 1_600_000_000, ..Default::default() })
            } else if users.iter().any(|u| u.id == user) {
                let mut p = profile_mock::profile(user, &users);
                if let Some(bio) = bio {
                    p.bio = bio.into();
                }
                if let Some(pronouns) = pronouns {
                    p.pronouns = pronouns.into();
                }
                if let Some(banner) = banner {
                    p.banner = Some(banner.into());
                }
                if banner_removed {
                    p.banner = None;
                }
                p.effect_sku = applied.get(phoenix_backend::types::collectibles::Kind::Effect);
                p.frame_sku = applied.get(phoenix_backend::types::collectibles::Kind::Frame);
                p.applied = applied;
                Ok(p)
            } else {
                Err(BackendError(phoenix_i18n::t!("backend.profiles_unavailable").to_string()))
            }
        })
    }
    fn user_affinities(&self) -> BoxFuture<Vec<phoenix_backend::types::friends::Affinity>> {
        Box::pin(async { Ok(profile_mock::affinities()) })
    }
    fn open_dm(&self, user: Id) -> BoxFuture<Id> {
        let found = self.inner.lock().unwrap().users.iter().take(WAVE_DM_PEER + 1).skip(1).position(|u| u.id == user);
        Box::pin(async move {
            match found {
                Some(n) if n + 1 == WAVE_DM_PEER => Ok(wave_dm()),
                Some(n) => Ok(Id(900 + n as u64)),
                None => Err(BackendError(phoenix_i18n::t!("backend.dm_unavailable").to_string())),
            }
        })
    }
    fn quests(&self) -> BoxFuture<serde_json::Value> {
        let v = std::env::var("PHX_MOCK_QUEST").ok().and_then(|p| p.parse::<f64>().ok()).map_or(serde_json::Value::Null, |p| {
            serde_json::json!({"quests": [{"id": "1", "config": {"expires_at": "2999-01-01T00:00:00+00:00",
                "messages": {"quest_name": "Phoenix", "game_title": "Ferris Quest", "game_publisher": "Phoenix"},
                "rewards_config": {"rewards": [{"type": 4, "orb_quantity": 700, "messages": {"name": "700 Orbs"}}]},
                "task_config_v2": {"tasks": {"PLAY_ON_DESKTOP": {"target": 900}}}},
                "user_status": {"enrolled_at": "2026-11-20T00:00:00+00:00", "completed_at": null, "claimed_at": null, "dismissed_quest_content": 0,
                "progress": {"PLAY_ON_DESKTOP": {"value": 900. * p}}}}]})
        });
        Box::pin(async move { Ok(v) })
    }
    fn quest_decision(&self) -> BoxFuture<serde_json::Value> {
        let v = (std::env::var("PHX_MOCK_QUEST").as_deref() == Ok("new")).then(|| {
            serde_json::json!({"creative": {"creative_type": 1, "creative_content": {"id": "2", "expires_at": "2999-01-01T00:00:00+00:00", "assets": {"hero": phoenix_backend::rest::quests::HERO_ART},
                "messages": {"quest_name": "Ferris Quest", "game_title": "Ferris Quest", "game_publisher": "Phoenix"},
                "rewards_config": {"rewards": [{"type": 4, "orb_quantity": 700, "messages": {"name": "700 Orbs"}}]},
                "task_config_v2": {"tasks": {"PLAY_ON_DESKTOP": {"target": 900}}}}}, "user_status": null})
        });
        let enrolled = std::env::var("PHX_MOCK_QUEST").ok().and_then(|p| p.parse::<f64>().ok()).map(|p| {
            serde_json::json!({"creative": {"creative_type": 1, "creative_content": {"id": "1", "expires_at": "2999-01-01T00:00:00+00:00",
                "messages": {"quest_name": "Phoenix", "game_title": "Ferris Quest", "game_publisher": "Phoenix"},
                "rewards_config": {"rewards": [{"type": 4, "orb_quantity": 700, "messages": {"name": "700 Orbs"}}]},
                "task_config_v2": {"tasks": {"PLAY_ON_DESKTOP": {"target": 900}}}}},
                "user_status": {"quest_id": "1", "enrolled_at": "2026-11-20T00:00:00+00:00", "completed_at": null, "claimed_at": null, "dismissed_quest_content": 0,
                "progress": {"PLAY_ON_DESKTOP": {"value": 900. * p}}}})
        });
        Box::pin(async move { Ok(v.or(enrolled).unwrap_or(serde_json::Value::Null)) })
    }
    fn emoji_source(&self, emoji: Id) -> BoxFuture<serde_json::Value> {
        let v = crate::showcase::emoji_source(emoji.0);
        Box::pin(async move { Ok(v) })
    }
    fn guild_stickers(&self, guild: Id) -> Vec<StickerData> {
        stickers::for_guild(guild).into_iter().collect()
    }
    fn sticker_packs(&self) -> BoxFuture<Vec<StickerPackData>> {
        Box::pin(async { Ok(vec![stickers::pack()]) })
    }
    fn send_sticker(&self, channel: Id, sticker: Id) -> BoxFuture<()> {
        self.push_sticker(channel, sticker)
    }
    fn greet_wave(&self, channel: Id, sticker: Id) -> BoxFuture<()> {
        self.push_sticker(channel, sticker)
    }
    fn sticker_json(&self, sticker: Id, guild: bool) -> BoxFuture<serde_json::Value> {
        let v = crate::showcase::sticker_json(sticker.0, guild);
        Box::pin(async move { Ok(v) })
    }
    fn premium_tier2(&self) -> bool {
        std::env::var_os("PHX_NO_PREMIUM").is_none()
    }
    fn premium_group_member(&self) -> bool {
        parity::boost_wanted()
    }
    fn owned_collectibles(&self) -> BoxFuture<Vec<phoenix_backend::types::collectibles::Collectible>> {
        let on = std::env::var_os("PHX_MOCK_OWNED").is_some();
        Box::pin(async move { Ok(if on { writes_mock::owned_collectibles() } else { Vec::new() }) })
    }
    fn collectible_product(&self, sku: u64) -> BoxFuture<Option<phoenix_backend::types::collectibles::Collectible>> {
        Box::pin(async move { Ok(writes_mock::owned_collectibles().into_iter().find(|c| c.sku == sku)) })
    }
    fn has_premium(&self) -> bool {
        std::env::var_os("PHX_NO_PREMIUM").is_none()
    }
    fn family_links(&self) -> BoxFuture<Option<Vec<phoenix_backend::types::family::FamilyLink>>> {
        self.delayed(|| {
            phoenix_backend::types::family::parse(&serde_json::json!({
                "linked_users": [{ "user_id": "901", "link_status": 2, "link_type": 2 }],
                "users": [{ "id": "901", "username": "sam.demo", "global_name": "Sam Demo" }]
            }))
        })
    }
    fn activity_test_mode(&self, app: Id) -> BoxFuture<Option<String>> {
        Box::pin(async move { Ok((app.0 > 1).then(|| format!("Phoenix Demo App {}", app.0))) })
    }
    fn billing(&self) -> BoxFuture<Option<phoenix_backend::types::billing::Billing>> {
        let n: usize = std::env::var("PHX_MOCK_BILLING").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        if n == 0 && let Some(b) = crate::parity::billing() {
            return Box::pin(async move { Ok(Some(b)) });
        }
        Box::pin(async move {
            Ok((n > 0).then(|| phoenix_backend::types::billing::Billing {
                country: Some("US".into()),
                sources: (0..n).map(|i| phoenix_backend::types::billing::Source { brand: "PayPal".into(), sub: "demo@example.com".into(), default: i == 0 }).collect(),
                ..Default::default()
            }))
        })
    }
    fn subscriptions(&self) -> BoxFuture<Option<phoenix_backend::types::subscriptions::Subs>> {
        
        let has_nitro = self.nitro_tier() == Some(2);
        let users: Vec<User> = self.inner.lock().map(|i| i.users.iter().take(6).cloned().collect()).unwrap_or_default();
        Box::pin(async move {
            let mut members: Vec<phoenix_backend::types::subscriptions::Member> = users.into_iter().enumerate().map(|(k, user)| phoenix_backend::types::subscriptions::Member { owner: k == 1, me: user.id == ME, user }).collect();
            members.sort_by_key(|m| !m.owner);
            let credits = vec![phoenix_backend::types::subscriptions::Credit { plan: "sp.su.plan_basic_month", tier: 0, months: 1 }];
            let personal = has_nitro.then(|| phoenix_backend::types::subscriptions::Subscription {
                plan: "sp.su.plan_nitro_month",
                tier: 2,
                period_end: chrono::DateTime::from_timestamp(now() + 30 * 86_400, 0).map(|d| d.fixed_offset()),
                canceled: false,
            }).into_iter().collect();
            Ok(Some(phoenix_backend::types::subscriptions::Subs { squad: has_nitro.then_some(phoenix_backend::types::subscriptions::Squad { members }), credits, personal: Some(personal) }))
        })
    }
    fn update_profile(&self, guild: Option<Id>, patch: phoenix_backend::types::profile_editor::ProfilePatch) -> BoxFuture<()> {
        if guild.is_none()
            && let Ok(events) = self.inner.lock().map(|mut i| writes_mock::profile(&mut i, &patch))
        {
            self.emit_all(events);
        }
        Box::pin(async { Ok(()) })
    }
    fn set_event_sink(&self, sink: EventSink) {
        if let Ok(mut i) = self.inner.lock() {
            i.sink = Some(sink);
        }
    }

    fn needs_mfa(&self) -> bool {
        self.inner.lock().is_ok_and(|i| i.mfa.is_some())
    }

    fn mfa_options(&self) -> phoenix_backend::types::auth::MfaOptions {
        self.inner.lock().ok().and_then(|i| i.mfa).unwrap_or_default()
    }

    fn reset_mfa(&self) {
        if let Ok(mut i) = self.inner.lock() {
            i.mfa = None;
        }
    }

    fn authorize_ip(&self, login: String, code: String) -> BoxFuture<()> {
        let inner = self.inner.clone();
        let ok = login == "location@phoenix.demo" && code == "123456";
        let wait = self.delayed(|| ());
        Box::pin(async move {
            wait.await?;
            if !ok {
                return Err(BackendError("Invalid verification code".into()));
            }
            if let Ok(mut i) = inner.lock() {
                i.ip_authorized = true;
            }
            Ok(())
        })
    }

    fn resend_phone_code(&self, _login: String) -> BoxFuture<()> {
        self.delayed(|| ())
    }

    fn suspended_hub(&self) -> BoxFuture<phoenix_backend::backend::SuspendedHub> {
        let who = self.inner.lock().ok().and_then(|i| i.suspended.clone());
        let wait = self.delayed(|| ());
        Box::pin(async move {
            wait.await?;
            match who.as_deref() {
                Some(w) => mock_suspended_hub(w, chrono::Utc::now()).ok_or_else(|| BackendError(phoenix_backend::backend::SUSPENDED_EXPIRED.into())),
                None => Err(BackendError(phoenix_backend::backend::SUSPENDED_EXPIRED.into())),
            }
        })
    }

    fn close_suspended(&self) {
        if let Ok(mut i) = self.inner.lock() {
            i.suspended = None;
        }
    }

    fn safety_hub(&self) -> BoxFuture<phoenix_backend::backend::SuspendedHub> {
        self.delayed(|| mock_safety_hub(chrono::Utc::now()))
    }

    fn request_review(&self, violation: u64, _signal: Option<u8>, _note: String) -> BoxFuture<()> {
        let wait = self.delayed(|| ());
        Box::pin(async move {
            wait.await?;
            if violation == safety_classification() { Ok(()) } else { Err(BackendError(phoenix_i18n::t!("login.appeal.error").to_string())) }
        })
    }

    fn request_stream(&self, _channel: Id, _target: Id, _application_id: Option<String>, _party: Option<String>, _session: Option<String>) -> BoxFuture<()> {
        self.delayed(|| ())
    }

    fn request_suspended_review(&self, _violation: u64, _signal: Option<u8>, _note: String) -> BoxFuture<()> {
        let who = self.inner.lock().ok().and_then(|i| i.suspended.clone());
        let wait = self.delayed(|| ());
        Box::pin(async move {
            wait.await?;
            match who.as_deref() {
                Some("suspended@phoenix.demo" | "coppa@phoenix.demo") => Ok(()),
                _ => Err(BackendError(phoenix_i18n::t!("login.appeal.error").to_string())),
            }
        })
    }

    fn location_metadata(&self) -> BoxFuture<phoenix_backend::types::auth::LocationMetadata> {
        self.delayed(register_mock::location_metadata)
    }

    fn register(&self, req: phoenix_backend::types::auth::RegisterRequest) -> BoxFuture<Result<ReadyData, phoenix_backend::types::auth::RegisterFailure>> {
        if let Some(fail) = register_mock::check(&req, chrono::Local::now().date_naive()) {
            return self.delayed(move || Err(fail));
        }
        let fut = self.login(Credentials::Token("mock-token".into()));
        Box::pin(async move { fut.await.map(Ok) })
    }

    fn send_mfa_sms(&self) -> BoxFuture<String> {
        self.delayed(|| "+*******1234".to_owned())
    }

    fn login_mfa(&self, method: phoenix_backend::types::auth::MfaMethod, code: String) -> BoxFuture<ReadyData> {
        if let Err(e) = mock_mfa_check(method, &code) {
            let wait = self.delayed(|| ());
            return Box::pin(async move {
                wait.await?;
                Err(BackendError(e))
            });
        }
        self.reset_mfa();
        self.login(Credentials::Token("mock-token".into()))
    }

    fn restore_session(&self) -> Option<BoxFuture<ReadyData>> {
        std::env::var("PHOENIX_MOCK_AUTOLOGIN")
            .is_ok_and(|v| !v.is_empty() && v != "0")
            .then(|| self.login(Credentials::Token("mock-token".into())))
    }

    fn logout(&self) -> BoxFuture<()> {
        if let Ok(mut i) = self.inner.lock() {
            i.accounts.live = false;
        }
        Box::pin(async { Ok(()) })
    }

    fn saved_accounts(&self) -> Vec<phoenix_model::saved_accounts::SavedAccount> {
        self.inner.lock().map(|i| i.accounts.list()).unwrap_or_default()
    }

    fn switch_account(&self, id: u64) -> BoxFuture<ReadyData> {
        let refused = self.inner.lock().ok().and_then(|mut i| i.accounts.start_switch(id));
        if let Some(e) = refused {
            let wait = self.delayed(|| ());
            return Box::pin(async move {
                wait.await?;
                Err(e)
            });
        }
        self.login(Credentials::Token("mock-token".into()))
    }

    fn forget_account(&self, id: u64) -> BoxFuture<()> {
        if let Ok(mut i) = self.inner.lock() {
            i.accounts.forget(id);
        }
        Box::pin(async { Ok(()) })
    }

    fn login(&self, creds: Credentials) -> BoxFuture<ReadyData> {
        let inner = self.inner.clone();
        let ip_ok = inner.lock().is_ok_and(|i| i.ip_authorized);
        if let Credentials::Password { login, undelete, .. } = &creds
            && let Some(status) = match login.as_str() {
                "disabled@phoenix.demo" if !undelete => Some(phoenix_backend::backend::AccountStatus::Disabled),
                "deleted@phoenix.demo" if !undelete => Some(phoenix_backend::backend::AccountStatus::ScheduledForDeletion),
                "location@phoenix.demo" if !ip_ok => Some(phoenix_backend::backend::AccountStatus::PhoneAuthorization),
                "suspended@phoenix.demo" | "suspended-expired@phoenix.demo" | "coppa@phoenix.demo" | "underage@phoenix.demo" => Some(phoenix_backend::backend::AccountStatus::Suspended),
                _ => None,
            }
        {
            if status == phoenix_backend::backend::AccountStatus::Suspended
                && let Ok(mut i) = inner.lock()
            {
                i.suspended = Some(login.clone());
            }
            let wait = self.delayed(|| ());
            return Box::pin(async move {
                wait.await?;
                Err(BackendError::account(status))
            });
        }
        if let Credentials::Password { login, .. } = &creds
            && login == "invalid@phoenix.demo"
        {
            let wait = self.delayed(|| ());
            return Box::pin(async move {
                wait.await?;
                let msg = phoenix_i18n::t!("login.invalid").to_string();
                Err(BackendError::fields(Some(msg.clone()), Some(msg)))
            });
        }
        if let Credentials::Password { login, password, .. } = &creds
            && !password.is_empty()
            && let Some(opts) = mock_mfa(login)
        {
            if let Ok(mut i) = inner.lock() {
                i.mfa = Some(opts);
            }
            let wait = self.delayed(|| ());
            return Box::pin(async move {
                wait.await?;
                Err(BackendError(String::new()))
            });
        }
        let ok = match &creds {
            Credentials::Token(t) => !t.trim().is_empty(),
            Credentials::Password { login, password, .. } => !login.is_empty() && !password.is_empty(),
        };
        if ok {
            let peer = dm_peer_state();
            if matches!(peer.as_deref(), Some("game" | "provisional")) {
                self.emit_later(Duration::from_millis(35), || AppEvent::Nav(phoenix_backend::types::home::NavEvent::GameRequests(vec![(Id(2), Id(50))])));
            }
            let thread = inner.lock().ok().and_then(|i| demo_thread(&i.channels));
            let folders = if std::env::var("PHX_MOCK_FOLDERS").is_ok_and(|v| v == "first") {
                let rest: Vec<Id> = inner.lock().map(|i| i.guilds.iter().map(|g| g.id).filter(|g| !(100..104).contains(&g.0)).collect()).unwrap_or_default();
                std::iter::once(phoenix_backend::types::home::GuildFolder { id: Some(1), name: None, color: None, guilds: (100..104).map(Id).collect() })
                    .chain(rest.into_iter().map(|g| phoenix_backend::types::home::GuildFolder { id: None, name: None, color: None, guilds: vec![g] }))
                    .collect()
            } else if std::env::var_os("PHX_MOCK_FOLDERS").is_some() {
                vec![
                    phoenix_backend::types::home::GuildFolder {
                        id: Some(1),
                        name: Some("Desktop".into()),
                        color: Some(0x5865F2),
                        guilds: (104..108).map(Id).collect(),
                    },
                    phoenix_backend::types::home::GuildFolder { id: Some(2), name: None, color: None, guilds: vec![Id(108), Id(109)] },
                ]
            } else {
                vec![]
            };
            let snapshot_inner = inner.clone();
            self.emit_later(Duration::from_millis(30), move || {
                AppEvent::Nav(phoenix_backend::types::home::NavEvent::Snapshot {
                    relationships: snapshot_inner.lock().unwrap().relationships.clone(),
                    folders,
                    threads: thread.into_iter().collect(),
                    extras: group_dm_extra().into_iter().chain(spoiler_extra()).collect(),
                    message_requests: if mock_requests() { vec![REQUEST_DM] } else { vec![] },
                    spam_requests: if mock_requests() { vec![SPAM_DM] } else { vec![] },
                })
            });
            let general = inner.lock().ok().and_then(|i| i.channels.iter().find(|c| c.name.as_ref() == "general" && c.guild.is_some()).cloned());
            if let Some(general) = general.filter(|_| parity::load().is_none()) {
                for t in other_active_threads(&general) {
                    self.emit_later(Duration::from_millis(40), move || AppEvent::Nav(phoenix_backend::types::home::NavEvent::ThreadActive(t)));
                }
            }
        }
        if ok && parity::group_call() {
            self.emit_later(Duration::from_millis(45), || AppEvent::VoiceStateUpdate { guild: None, channel: Some(GROUP_DM), user: ME, own: true });
            self.emit_later(Duration::from_millis(50), || AppEvent::Voice(phoenix_backend::types::voice::VoiceUiEvent::Status(phoenix_backend::types::voice::VoiceStatus::Connected)));
        }
        if ok && parity::streaming() {
            let flags = phoenix_model::VoiceFlags { stream: true, ..Default::default() };
            self.emit_later(Duration::from_millis(40), move || AppEvent::VoiceFlags { user: parity::STREAMER, flags });
        }
        let stage = if ok && crate::stage::enabled() { self.stage_channel() } else { None };
        if let Some(stage) = stage {
            for (user, flags) in crate::stage::seed(stage) {
                self.emit_later(Duration::from_millis(40), move || AppEvent::VoiceFlags { user, flags });
            }
        }
        let key = match &creds {
            Credentials::Password { login, .. } => login.clone(),
            Credentials::Token(t) => t.clone(),
        };
        Box::pin(async move {
            if !ok {
                return Err(BackendError("Login or password is invalid.".into()));
            }
            let mut i = inner.lock().map_err(|_| BackendError("poisoned".into()))?;
            let mut dm_channels: Vec<Channel> = i.users[1..8]
                .iter()
                .chain(i.users.get(WAVE_DM_PEER))
                .enumerate()
                .map(|(n, u)| Channel {
                    id: if n + 1 == WAVE_DM_PEER { wave_dm() } else { Id(900 + n as u64) },
                    guild: None,
                    parent: None,
                    name: u.display_name.clone(),
                    topic: None,
                    kind: ChannelKind::Text,
                    position: n as i32,
                    unread: n == 1,
                    muted: false,
                    mentions: 0,
                    voice_users: vec![u.id],
                })
                .chain(group_dm_extra().map(|(id, ex)| Channel {
                    id,
                    guild: None,
                    parent: None,
                    name: ex.group_name.clone().unwrap_or_else(|| {
                        let names: Vec<&str> = ex.members.iter().filter_map(|m| i.users.iter().find(|u| u.id == *m)).map(|u| u.display_name.as_ref()).collect();
                        names.join(", ").into()
                    }),
                    topic: None,
                    kind: ChannelKind::Text,
                    position: -1,
                    unread: false,
                    muted: false,
                    mentions: 0,
                    voice_users: ex.members.clone(),
                }))
                .collect();
            if let Some((id, extra)) = group_dm_extra()
                && let Some(ch) = dm_channels.iter().find(|c| c.id == id)
            {
                i.group_dms.insert(id, (ch.clone(), extra));
            }
            if parity::group_call() {
                dm_channels.sort_by_key(|c| c.id != GROUP_DM);
            }
            if mock_requests() {
                for (id, u) in [(REQUEST_DM, i.users.get(12)), (SPAM_DM, i.users.get(13))] {
                    let Some(u) = u else { continue };
                    dm_channels.push(Channel {
                        id,
                        guild: None,
                        parent: None,
                        name: u.display_name.clone(),
                        topic: None,
                        kind: ChannelKind::Text,
                        position: dm_channels.len() as i32,
                        unread: false,
                        muted: false,
                        mentions: 0,
                        voice_users: vec![u.id],
                    });
                }
            }
            let mut ready = ReadyData {
                me: i.users[0].clone(),
                users: i.users.clone(),
                guilds: i.guilds.clone(),
                channels: i.channels.clone(),
                roles: i.roles.clone(),
                dm_channels,
                presences: i
                    .users
                    .iter()
                    .map(|u| {
                        let p = match u.id.0 % 5 {
                            _ if u.id == ME => Presence::Online,
                            0 => Presence::Idle,
                            3 => Presence::Dnd,
                            4 => Presence::Offline,
                            _ => Presence::Online,
                        };
                        (u.id, p)
                    })
                    .collect(),
            };
            i.accounts.enter(&key, &mut ready);
            Ok(ready)
        })
    }

    fn select_guild(&self, guild: Option<Id>) -> BoxFuture<()> {
        if let Some(g) = guild {
            let members = self.inner.lock().ok().and_then(|i| i.members.get(&g).cloned());
            if let Some(members) = members {
                let playing: Vec<Id> = members.iter().filter(|m| m.presence != Presence::Offline && !(m.user == ME && crate::parity::load().is_some())).map(|m| m.user).take(3).collect();
                self.emit_later(Duration::from_millis(60), move || AppEvent::GuildMembers { guild: g, members });
                if let Some(text) = parity::custom_status() {
                    let activities = vec![phoenix_backend::types::presence::Activity {
                        kind: phoenix_backend::types::presence::ActivityKind::Custom,
                        name: "Custom Status".into(),
                        details: None,
                        state: Some(text.into()),
                        emoji: None,
                        url: None,
                        display_type: None,
                        image: None,
                        start: None,
                        application_id: None,
                        party: None,
                        platform: None,
                        flags: 0,
                        ..Default::default()
                    }];
                    let user = parity::TARGET;
                    self.emit_later(Duration::from_millis(80), move || AppEvent::Activities { user, activities });
                    return Box::pin(async { Ok(()) });
                }
                let games = ["Hearts of Iron IV", "Fortnite", "VALORANT"];
                for (k, user) in playing.into_iter().enumerate() {
                    if k == 1 {
                        let start = (now() - 74) * 1000;
                        let activities = vec![phoenix_backend::types::presence::Activity {
                            kind: phoenix_backend::types::presence::ActivityKind::Listening,
                            name: "Spotify".into(),
                            details: Some("Clair de Lune".into()),
                            state: Some("Claude Debussy; Philharmonia Orchestra".into()),
                            start: Some(start),
                            end: Some(start + 302_000),
                            party: Some("spotify:1".into()),
                            sync_id: Some("4u7EnebtmKWzUH433cf5Qv".into()),
                            flags: 48,
                            ..Default::default()
                        }];
                        self.emit_later(Duration::from_millis(80), move || AppEvent::Activities { user, activities });
                        continue;
                    }
                    let activities = vec![phoenix_backend::types::presence::Activity {
                        kind: phoenix_backend::types::presence::ActivityKind::Playing,
                        name: games[k].into(),
                        details: None,
                        emoji: None,
                        url: None,
                        display_type: None,
                        image: None,
                        start: Some((now() - 86_400 * (2 - k as i64).max(1)) * 1000),
                        application_id: LOUNGE.contains(&user).then(|| format!("{}", 1_400_000_000_000_000_000u64 + k as u64).into()),
                        party: Some("demo-party".into()),
                        platform: None,
                        flags: 0,
                        state: match k {
                            0 => Some("In a campaign".into()),
                            _ => Some("Competitive".into()),
                        },
                        party_size: Some(if k == 0 { (2, 4) } else { (3, 5) }),
                        buttons: if k == 0 { vec!["Join the campaign".into(), "Mod list".into()] } else { vec!["Watch the match".into()] },
                        session_id: Some("demo-session".into()),
                        ..Default::default()
                    }];
                    self.emit_later(Duration::from_millis(80), move || AppEvent::Activities { user, activities });
                }
            }
        }
        Box::pin(async { Ok(()) })
    }

    fn select_channel(&self, _channel: Id) -> BoxFuture<()> {
        Box::pin(async { Ok(()) })
    }

    fn mark_channel_read(&self, channel: Id) -> BoxFuture<()> {
        if let Ok(mut i) = self.inner.lock() {
            i.acked_channels.push(channel);
        }
        Box::pin(async { Ok(()) })
    }

    fn load_messages(&self, channel: Id, before: Option<Id>, limit: u32) -> BoxFuture<Vec<Message>> {
        let inner = self.inner.clone();
        self.delayed(move || {
            let Ok(mut i) = inner.lock() else { return vec![] };
            let h = Self::history(&mut i, channel);
            let end = before
                .and_then(|b| h.iter().position(|m| m.id == b))
                .unwrap_or(h.len());
            let start = end.saturating_sub(limit as usize);
            h[start..end].to_vec()
        })
    }

    fn load_messages_at(&self, channel: Id, at: HistoryAt, limit: u32) -> BoxFuture<Vec<Message>> {
        if !mock_unreads() {
            return Box::pin(async { Ok(Vec::new()) });
        }
        let inner = self.inner.clone();
        self.delayed(move || {
            let Ok(mut i) = inner.lock() else { return vec![] };
            let h = Self::history(&mut i, channel);
            let (HistoryAt::Around(id) | HistoryAt::After(id)) = at;
            let pos = h.iter().position(|m| m.id.0 >= id.0).unwrap_or(h.len());
            let start = if matches!(at, HistoryAt::Around(_)) { pos.saturating_sub(limit as usize / 2) } else { pos };
            h[start..(start + limit as usize).min(h.len())].to_vec()
        })
    }

    fn inbox_unreads(&self, guild_order: &[Id]) -> Vec<phoenix_backend::types::inbox::Entry> {
        if !mock_unreads() {
            return Vec::new();
        }
        let Ok(mut i) = self.inner.lock() else { return Vec::new() };
        let showcase = guild_order.first().and_then(|g| i.channels.iter().find(|c| c.guild == Some(*g) && c.name == "showcase")).map(|c| (c.id, c.guild));
        let picks: Vec<(Id, Option<Id>)> = showcase
            .into_iter()
            .chain(guild_order.iter().flat_map(|g| i.channels.iter().filter(move |c| c.guild == Some(*g) && c.kind == ChannelKind::Text).take(2).map(|c| (c.id, c.guild))))
            .take(6)
            .collect();
        let tagged = i.users.iter().find(|u| u.tag.is_some() && u.id != Id(2)).map_or(Id(1), |u| u.id);
        if let Some(&(first, _)) = picks.first() {
            Self::history(&mut i, first);
            if let Some(h) = i.history.get_mut(&first)
                && h.len() > 1
                && let Some(last) = h.last_mut()
                && last.reply_to.is_none()
            {
                let sticker = Message {
                    id: Id(last.id.0 - 1),
                    channel: first,
                    author: tagged,
                    attachments: vec![phoenix_model::Attachment { kind: phoenix_model::AttachmentKind::Sticker(Default::default()), ..Default::default() }],
                    ..Default::default()
                };
                if last.author == tagged {
                    last.author = Id(2);
                }
                last.reply_to = Some(sticker.id);
                last.reply_mentions_author = true;
                last.reply_preview = Some((tagged, None, gpui::SharedString::default()));
                last.reply_ref = Some(Box::new(sticker));
            }
        }
        let picks_first = picks.first().map_or(Id(0), |p| p.0);
        picks
            .into_iter()
            .zip([46usize, 4, 9, 3, 12, 6])
            .filter_map(|((channel, guild), n)| {
                let h = Self::history(&mut i, channel);
                Some(phoenix_backend::types::inbox::Entry {
                    channel,
                    guild,
                    kind: phoenix_backend::types::inbox::Kind::Messages,
                    oldest_read: h.get(h.len().checked_sub(n + 1)?)?.id,
                    newest: h.last()?.id,
                    mentions: u32::from(channel == picks_first),
                    sort: 5,
                })
            })
            .collect()
    }

    fn send_message_ex(
        &self,
        channel: Id,
        content: String,
        reply: Option<(Id, bool)>,
        files: Vec<Upload>,
        nonce: u64,
        progress: Option<UploadProgress>,
    ) -> BoxFuture<Message> {
        let total: u64 = files.iter().map(|f| f.bytes.len() as u64).sum();
        if let Some(p) = &progress
            && !(p(0, total) && p(total, total))
        {
            return Box::pin(async { Err(BackendError("upload cancelled".into())) });
        }
        let atts: Vec<Attachment> = files
            .iter()
            .map(|f| {
                let image = phoenix_backend::file_types::is_image_name(&f.filename).is_some();
                Attachment {
                    filename: f.filename.clone().into(),
                    size: f.bytes.len() as u64,
                    is_image: image,
                    kind: if image { AttachmentKind::Image } else { AttachmentKind::File },
                    ..Default::default()
                }
            })
            .collect();
        if let Ok(mut i) = self.inner.lock() {
            i.sent_uploads.push(files);
        }
        let fut = self.send_message(channel, content, reply.map(|r| r.0));
        let inner = self.inner.clone();
        Box::pin(async move {
            let mut m = fut.await?;
            m.attachments = atts;
            m.nonce = Some(nonce);
            if phoenix_backend::silent::is_marked(nonce) {
                m.flags |= phoenix_model::SUPPRESS_NOTIFICATIONS;
            }
            if let Ok(mut i) = inner.lock()
                && let Some(h) = i.history.get_mut(&channel).and_then(|h| h.iter_mut().find(|x| x.id == m.id))
            {
                h.attachments = m.attachments.clone();
                h.flags = m.flags;
            }
            Ok(m)
        })
    }

    fn orbs_balance(&self) -> BoxFuture<Option<u64>> {
        Box::pin(async { Ok(Some(114_444)) })
    }

    fn send_voice_message(&self, channel: Id, voice: phoenix_backend::backend::VoiceUpload, reply: Option<(Id, bool)>, nonce: u64) -> BoxFuture<Message> {
        let _ = nonce;
        let inner = self.inner.clone();
        Box::pin(async move {
            let mut i = inner.lock().map_err(|_| BackendError("poisoned".into()))?;
            i.next_id += 1;
            let id = Id(i.next_id);
            let attachment = Attachment {
                id,
                filename: "voice-message.ogg".into(),
                url: format!("data:audio/ogg;mock,{}", id.0).into(),
                size: voice.ogg.len() as u64,
                kind: AttachmentKind::Audio,
                voice: Some(phoenix_model::VoiceMeta { duration_secs: voice.duration_secs, waveform: voice.waveform.into() }),
                ..Default::default()
            };
            let m = Message {
                id,
                channel,
                author: ME,
                timestamp: now(),
                reply_to: reply.map(|(r, _)| r),
                attachments: vec![attachment],
                flags: 1 << 13,
                ..Default::default()
            };
            i.history.entry(channel).or_default().push(m.clone());
            Ok(m)
        })
    }

    fn send_message(&self, channel: Id, content: String, reply_to: Option<Id>) -> BoxFuture<Message> {
        if captcha_mock::wants(&content) {
            let this = self.clone();
            return Box::pin(async move {
                let Some(solution) = captcha_mock::solve().await else {
                    return Err(BackendError(phoenix_i18n::t!("login.captcha_failed").to_string()));
                };
                if let Ok(mut i) = this.inner.lock() {
                    i.captcha_replays.push(solution.headers());
                }
                this.send_message_now(channel, content, reply_to).await
            });
        }
        self.send_message_now(channel, content, reply_to)
    }

    fn edit_message(&self, channel: Id, id: Id, content: String) -> BoxFuture<Message> {
        let inner = self.inner.clone();
        Box::pin(async move {
            let mut i = inner.lock().map_err(|_| BackendError("poisoned".into()))?;
            let m = i
                .history
                .get_mut(&channel)
                .and_then(|h| h.iter_mut().find(|m| m.id == id))
                .ok_or_else(|| BackendError("Unknown Message".into()))?;
            m.content = content.into();
            m.edited = true;
            Ok(m.clone())
        })
    }

    fn set_message_flags(&self, channel: Id, id: Id, flags: u64) -> BoxFuture<Message> {
        let inner = self.inner.clone();
        Box::pin(async move {
            let mut i = inner.lock().map_err(|_| BackendError("poisoned".into()))?;
            let m = i
                .history
                .get_mut(&channel)
                .and_then(|h| h.iter_mut().find(|m| m.id == id))
                .ok_or_else(|| BackendError("Unknown Message".into()))?;
            m.flags = flags;
            if flags & SUPPRESS_EMBEDS != 0 {
                m.embeds.clear();
            }
            Ok(m.clone())
        })
    }

    fn trigger_typing(&self, _channel: Id) -> BoxFuture<()> {
        Box::pin(async { Ok(()) })
    }

    fn join_voice(&self, channel: Option<Id>) -> BoxFuture<()> {
        self.emit_later(Duration::from_millis(50), move || AppEvent::VoiceStateUpdate {
            guild: None,
            channel,
            user: ME,
            own: true,
        });
        if channel.is_some() && crate::stage::enabled() && channel == self.stage_channel() {
            let flags = crate::stage::join(ME);
            self.emit_later(Duration::from_millis(55), move || AppEvent::VoiceFlags { user: ME, flags });
        }
        if channel.is_some() {
            self.emit_later(Duration::from_millis(60), || {
                AppEvent::Voice(phoenix_backend::types::voice::VoiceUiEvent::Status(phoenix_backend::types::voice::VoiceStatus::Connected))
            });
            self.emit_later(Duration::from_millis(70), || AppEvent::Voice(phoenix_backend::types::voice::VoiceUiEvent::Ping(38)));
        }
        Box::pin(async { Ok(()) })
    }
    fn delete_message(&self, channel: Id, id: Id) -> BoxFuture<()> {
        if let Some(h) = self.inner.lock().unwrap().history.get_mut(&channel) {
            h.retain(|m| m.id != id);
        }
        self.emit_later(Duration::from_millis(20), move || AppEvent::MessageDelete { channel, id });
        Box::pin(async { Ok(()) })
    }
    fn action(&self, req: phoenix_backend::types::actions::ActionRequest) -> BoxFuture<phoenix_backend::types::actions::ActionReply> {
        if let phoenix_backend::types::actions::ActionRequest::Stage(call) = &req
            && crate::stage::enabled()
        {
            for (user, flags) in crate::stage::on_call(ME, call) {
                self.emit_later(Duration::from_millis(30), move || AppEvent::VoiceFlags { user, flags });
            }
        }
        if let phoenix_backend::types::actions::ActionRequest::CreateThread { channel, msg, .. } = &req {
            let mut i = self.inner.lock().unwrap();
            let starter = i.history.get(channel).and_then(|h| h.iter().find(|m| m.id == *msg)).cloned();
            if let Some(mut s) = starter {
                s.channel = *msg;
                s.thread = None;
                let h = i.history.entry(*msg).or_default();
                if !h.iter().any(|m| m.id == s.id) {
                    h.insert(0, s);
                }
            }
        }
        match &req {
            phoenix_backend::types::actions::ActionRequest::Remind { channel, msg, .. } => {
                let mut i = self.inner.lock().unwrap();
                i.reminders.retain(|&(_, m)| m != *msg);
                i.reminders.push((*channel, *msg));
            }
            phoenix_backend::types::actions::ActionRequest::Ignore { user, ignored } => {
                let mut i = self.inner.lock().unwrap();
                let rel = i.upsert_relationship(*user, |rel| rel.ignored = *ignored);
                let event = phoenix_backend::types::home::NavEvent::RelationshipUpsert(rel);
                let sink = i.sink.clone();
                drop(i);
                if let Some(sink) = sink {
                    sink(AppEvent::Nav(event));
                }
            }
            phoenix_backend::types::actions::ActionRequest::Reminders => {
                let i = self.inner.lock().unwrap();
                let msgs = i.reminders.iter().filter_map(|(c, m)| i.history.get(c).and_then(|h| with_reply_preview(h, *m))).collect();
                return Box::pin(async move { Ok(phoenix_backend::types::actions::ActionReply::Messages(msgs)) });
            }
            _ => {}
        }
        if let phoenix_backend::types::actions::ActionRequest::Forward { from, msg, guild, to, comment } = &req {
            let mut created = Vec::new();
            let mut i = self.inner.lock().unwrap();
            let source = i.history.get(from).and_then(|h| h.iter().find(|m| m.id == *msg)).cloned();
            if let Some(src) = source {
                for &channel in to {
                    Self::history(&mut i, channel);
                    let mut sent = vec![Message {
                        id: i.live_id(),
                        channel,
                        author: ME,
                        timestamp: now(),
                        content: src.content.clone(),
                        embeds: src.embeds.clone(),
                        attachments: src.attachments.clone(),
                        forward: Some(Forward { guild: *guild, channel: *from, timestamp: src.timestamp }),
                        ..Default::default()
                    }];
                    if !comment.trim().is_empty() {
                        sent.push(Message { id: i.live_id(), channel, author: ME, timestamp: now(), content: comment.trim().to_string().into(), ..Default::default() });
                    }
                    i.history.entry(channel).or_default().extend(sent.iter().cloned());
                    created.extend(sent);
                }
            }
            drop(i);
            for m in created {
                self.emit_later(Duration::from_millis(30), move || AppEvent::MessageCreate(m));
            }
        }
        if let phoenix_backend::types::actions::ActionRequest::Admin(call) = &req {
            self.apply_group_call(call);
        }
        let written = self.inner.lock().ok().map(|mut i| writes_mock::action(&mut i, &req));
        if let Some((reply, events)) = written {
            let handled = !events.is_empty();
            self.emit_all(events);
            if let Some(v) = reply {
                return Box::pin(async move { Ok(phoenix_backend::types::actions::ActionReply::Json(v)) });
            }
            if handled {
                return Box::pin(async { Ok(phoenix_backend::types::actions::ActionReply::Done) });
            }
        }
        if let phoenix_backend::types::actions::ActionRequest::Admin(c) | phoenix_backend::types::actions::ActionRequest::AdminMfa(c, _, _) = &req
            && let Some(v) = automod_mock::handle(&mut self.inner.lock().unwrap(), c)
        {
            return Box::pin(async move { Ok(phoenix_backend::types::actions::ActionReply::Json(v)) });
        }
        if let phoenix_backend::types::actions::ActionRequest::Admin(c) | phoenix_backend::types::actions::ActionRequest::AdminMfa(c, _, _) = &req
            && let Some(v) = moderation_mock::reply(&self.inner.lock().unwrap(), c)
        {
            return Box::pin(async move { Ok(phoenix_backend::types::actions::ActionReply::Json(v)) });
        }
        let (users, guild_name) = {
            use phoenix_api::rest::guild_manage::AdminCall as C;
            use phoenix_backend::types::actions::ActionRequest as R;
            let i = self.inner.lock().unwrap();
            let guild = match &req {
                R::Admin(C::Guild { guild } | C::GuildProfile { guild }) | R::AdminMfa(C::Guild { guild } | C::GuildProfile { guild }, _, _) => Some(guild.0),
                _ => None,
            };
            (i.users.clone(), guild.and_then(|g| i.guilds.iter().find(|x| x.id.0 == g)).map(|g| g.name.to_string()))
        };
        Box::pin(async move {
            let mut reply = crate::actions_mock::reply(req, users);
            if let (Ok(phoenix_backend::types::actions::ActionReply::Json(v)), Some(name)) = (&mut reply, guild_name) {
                v["name"] = serde_json::Value::String(name);
            }
            reply
        })
    }

    fn channel_permissions(&self, channel: Id) -> Option<u64> {
        (crate::stage::enabled() && self.stage_channel() == Some(channel)).then_some(phoenix_backend::stage::STAGE_MODERATOR | phoenix_backend::stage::REQUEST_TO_SPEAK | phoenix_backend::stage::MENTION_EVERYONE)
    }

    fn everyone_overwrite(&self, channel: Id) -> Option<(u64, u64, u64)> {
        (crate::stage::enabled() && self.stage_channel() == Some(channel)).then_some((phoenix_backend::stage::REQUEST_TO_SPEAK, phoenix_backend::stage::REQUEST_TO_SPEAK, 0))
    }

    fn my_membership(&self, guild: Id) -> Option<phoenix_backend::types::home::Membership> {
        self.inner.lock().ok()?.arrivals.get(&guild).copied()
    }

    fn guild_features(&self, guild: Id) -> Vec<String> {
        let mut f = vec!["COMMUNITY".to_owned()];
        if let Some(m) = self.my_membership(guild) {
            f.push(if m.joined_at.is_some() { "GUILD_ONBOARDING" } else { "MEMBER_VERIFICATION_GATE_ENABLED" }.into());
        }
        if self.inner.lock().is_ok_and(|i| i.channels.iter().any(|c| c.guild == Some(guild) && c.kind == ChannelKind::Announcement)) {
            f.push("NEWS".into());
        }
        if guild == DEMO_TAG_GUILD {
            f.push("GUILD_TAGS".into());
            f.push("SUMMARIES_ENABLED_GA".into());
            f.push("SUMMARIES_ENABLED_BY_USER".into());
        }
        f
    }

    fn channel_summaries(&self, channel: Id) -> BoxFuture<serde_json::Value> {
        let inner = self.inner.clone();
        self.delayed(move || {
            let Ok(mut i) = inner.lock() else { return serde_json::Value::Null };
            let text = i.channels.iter().any(|c| c.id == channel && c.guild == Some(DEMO_TAG_GUILD) && c.kind == ChannelKind::Text);
            if !text {
                return serde_json::json!({ "summaries": [] });
            }
            let h = Self::history(&mut i, channel);
            let topics = [
                ("Weekend plans", "The group compares ideas for Saturday and settles on a picnic if the weather holds."),
                ("New build feedback", "People try the latest build, report a crash when resizing and share screenshots of the fix."),
                ("Music recommendations", "Everyone swaps albums they had on repeat this week."),
            ];
            let chunk = (h.len() / topics.len()).max(1);
            let list: Vec<serde_json::Value> = h
                .chunks(chunk)
                .take(topics.len())
                .zip(topics)
                .enumerate()
                .filter_map(|(n, (part, (topic, short)))| {
                    let (first, last) = (part.first()?, part.last()?);
                    let mut people: Vec<String> = part.iter().map(|m| m.author.0.to_string()).collect();
                    people.dedup();
                    Some(serde_json::json!({
                        "id": (first.id.0 + n as u64).to_string(),
                        "topic": topic,
                        "summ_short": short,
                        "people": people,
                        "start_id": first.id.0.to_string(),
                        "end_id": last.id.0.to_string(),
                        "count": part.len(),
                        "type": 1,
                        "source": 0,
                    }))
                })
                .collect();
            serde_json::json!({ "summaries": list })
        })
    }

    fn guild_tag(&self, guild: Id) -> Option<(String, Option<String>)> {
        (guild == DEMO_TAG_GUILD).then(|| (crate::demo_media::SERVER_TAG.to_owned(), Some(crate::demo_media::SERVER_TAG_BADGE.to_owned())))
    }

    fn load_pins(&self, channel: Id) -> BoxFuture<Vec<Message>> {
        let inner = self.inner.clone();
        self.delayed(move || {
            let Ok(mut i) = inner.lock() else { return vec![] };
            if !i.history.contains_key(&channel) {
                let h = Self::generate_history(&mut i, channel);
                i.history.insert(channel, h);
            }
            let h = &i.history[&channel];
            h.iter()
                .rev()
                .filter(|m| !m.content.is_empty())
                .step_by(4)
                .take(3)
                .map(|m| Message { pinned: true, ..m.clone() })
                .collect()
        })
    }

    fn search_messages(&self, req: phoenix_backend::types::search::SearchRequest) -> BoxFuture<phoenix_backend::types::search::SearchPage> {
        let inner = self.inner.clone();
        self.delayed(move || {
            let Ok(i) = inner.lock() else { return Default::default() };
            forum_mock::search(&i.history, |c| i.channels.iter().find(|x| x.id == c).and_then(|x| x.guild), &req)
        })
    }

    fn parity(&self, req: phoenix_backend::types::commands::ParityRequest) -> BoxFuture<phoenix_backend::types::commands::ParityReply> {
        use phoenix_backend::types::commands::ForumPost;
        use phoenix_backend::types::commands::ParityReply;
        use phoenix_backend::types::commands::ParityRequest;
        match req {
            ParityRequest::ForumPosts { forum, .. } if forum == MEDIA_CHANNEL => {
                let inner = self.inner.clone();
                self.delayed(move || {
                    let users: Vec<Id> = inner.lock().map(|i| i.users.iter().map(|u| u.id).collect()).unwrap_or_default();
                    ParityReply::ForumPosts { posts: media_posts(&users), has_more: false }
                })
            }
            ParityRequest::Commands { guild: None, channel } => {
                let bot = self.inner.lock().ok().and_then(|i| channel.0.checked_sub(900).and_then(|n| i.users.get(n as usize + 1)).filter(|u| u.bot).map(|u| u.id));
                let list = bot.map(demo_commands::list).unwrap_or_default();
                Box::pin(async move { Ok(ParityReply::Commands(list)) })
            }
            ParityRequest::ContentInventory if parity::load().is_some() => {
                let entries = parity::feed(now());
                Box::pin(async move { Ok(ParityReply::Inventory(entries)) })
            }
            ParityRequest::ArchivedThreads { channel } if channel == MEDIA_CHANNEL => Box::pin(async { Ok(ParityReply::ForumPosts { posts: vec![], has_more: false }) }),
            ParityRequest::ArchivedThreads { channel } => {
                let inner = self.inner.clone();
                self.delayed(move || {
                    let Ok(mut i) = inner.lock() else { return ParityReply::ForumPosts { posts: vec![], has_more: false } };
                    if let Some(posts) = i.archived.get(&channel) {
                        return ParityReply::ForumPosts { posts: posts.clone(), has_more: false };
                    }
                    let users: Vec<Id> = i.users.iter().map(|u| u.id).collect();
                    let titles = ["wayland fractional scaling", "release checklist", "gpui text rendering"];
                    let mut posts = Vec::new();
                    for (k, title) in titles.iter().enumerate() {
                        i.next_id += 1;
                        posts.push(ForumPost {
                            thread: Id(i.next_id),
                            title: (*title).to_string(),
                            tags: vec![],
                            message_count: 12 - 4 * k as u32,
                            first_message: None,
                            owner: users.get(k + 1).copied(),
                            last_message: None,
                            member_ids_preview: users.iter().skip(k).take(3 - k).copied().collect(),
                            member_count: 3 - k as u32,
                            pinned: false,
                            archived: true,
                            locked: false,
                        });
                    }
                    i.archived.insert(channel, posts.clone());
                    ParityReply::ForumPosts { posts, has_more: false }
                })
            }
            ParityRequest::FetchThread { id } => {
                let found = self.inner.lock().ok().and_then(|i| {
                    let (parent, post) = i.archived.iter().find_map(|(c, posts)| posts.iter().find(|p| p.thread == id).map(|p| (*c, p.clone())))?;
                    let guild = i.channels.iter().find(|c| c.id == parent).and_then(|c| c.guild);
                    Some(Channel {
                        id,
                        guild,
                        parent: Some(parent),
                        name: post.title.into(),
                        topic: None,
                        kind: ChannelKind::Text,
                        position: 0,
                        unread: false,
                        muted: false,
                        mentions: 0,
                        voice_users: vec![],
                    })
                });
                match found {
                    Some(ch) => self.delayed(move || ParityReply::Thread(ch)),
                    None => Box::pin(async { Err(phoenix_backend::backend::BackendError("Not available offline.".into())) }),
                }
            }
            ParityRequest::ForumPosts { forum, tags, offset, by_creation, archived: false, match_all } => {
                let inner = self.inner.clone();
                self.delayed(move || {
                    let Ok(i) = inner.lock() else { return ParityReply::ForumPosts { posts: vec![], has_more: false } };
                    let users: Vec<Id> = i.users.iter().map(|u| u.id).collect();
                    let mut all = forum_mock::help_posts(&users);
                    all.extend(i.posts.get(&forum).cloned().unwrap_or_default());
                    ParityReply::ForumPosts { posts: forum_mock::list_posts(all, &tags, match_all, by_creation, offset), has_more: false }
                })
            }
            ParityRequest::ForumPosts { .. } => Box::pin(async { Ok(ParityReply::ForumPosts { posts: vec![], has_more: false }) }),
            ParityRequest::CreatePost { forum, title, content, tags, .. } => {
                let inner = self.inner.clone();
                self.delayed(move || {
                    let (post, first) = forum_mock::new_post(&title, &content, tags);
                    let thread = post.thread;
                    if let Ok(mut i) = inner.lock() {
                        i.history.insert(thread, vec![first]);
                        i.posts.entry(forum).or_default().push(post);
                    }
                    ParityReply::Channel(thread)
                })
            }
            ParityRequest::Mentions { before, guild, everyone, .. } => {
                let inner = self.inner.clone();
                self.delayed(move || {
                    let Ok(i) = inner.lock() else { return ParityReply::Messages(vec![]) };
                    ParityReply::Messages(forum_mock::mentions(&i.history, |c| i.channels.iter().find(|x| x.id == c).and_then(|x| x.guild), before, guild, everyone))
                })
            }
            ParityRequest::SetSaved { channel, message, saved } => {
                let Ok(mut i) = self.inner.lock() else { return Box::pin(async { Err(BackendError("poisoned".into())) }) };
                i.saved.retain(|&(_, m)| m != message);
                if !saved {
                    i.reminders.retain(|&(_, m)| m != message);
                }
                if saved {
                    i.saved.insert(0, (channel, message));
                }
                Box::pin(async { Ok(ParityReply::Done) })
            }
            ParityRequest::SavedMessages => {
                let inner = self.inner.clone();
                self.delayed(move || {
                    let Ok(i) = inner.lock() else { return ParityReply::Messages(vec![]) };
                    let msgs = i.saved.iter().filter_map(|(c, m)| i.history.get(c).and_then(|h| with_reply_preview(h, *m))).collect();
                    ParityReply::Messages(msgs)
                })
            }
            ParityRequest::ScheduledMessages => Box::pin(async { Ok(ParityReply::Messages(vec![])) }),
            ParityRequest::CreateGroupDm(picked) => {
                let Ok(mut i) = self.inner.lock() else { return Box::pin(async { Err(BackendError("poisoned".into())) }) };
                let (ch, extra) = forum_mock::group_dm(&i.users, &picked);
                let id = ch.id;
                i.history.insert(id, Vec::new());
                i.group_dms.insert(id, (ch.clone(), extra.clone()));
                drop(i);
                self.emit_later(Duration::from_millis(20), move || AppEvent::Nav(phoenix_backend::types::home::NavEvent::Extras(vec![(id, extra)])));
                self.emit_later(Duration::from_millis(40), move || AppEvent::DmUpsert(ch));
                Box::pin(async move { Ok(ParityReply::Channel(id)) })
            }
            ParityRequest::ScheduledEvents { guild } => {
                let list = self.inner.lock().map(|mut i| writes_mock::events(&mut i, guild)).unwrap_or_default();
                Box::pin(async move { Ok(ParityReply::Events(list)) })
            }
            ParityRequest::ServerGuide { guild } => {
                let chans: Vec<Id> = self.inner.lock().map(|i| i.channels.iter().filter(|c| c.guild == Some(guild) && c.kind == phoenix_model::ChannelKind::Text).map(|c| c.id).take(2).collect()).unwrap_or_default();
                Box::pin(async move {
                    use phoenix_backend::types::guide::GuideEmoji;
                    use phoenix_backend::types::guide::GuideEntry;
                    use phoenix_backend::types::guide::GuideTrait;
                    use phoenix_backend::types::guide::GuildGuide;
                    use phoenix_backend::types::guide::GuildProfile;
                    let entry = |channel: Id, title: &str, description: &str| GuideEntry { channel, title: title.into(), description: description.into(), ..Default::default() };
                    let mut resources = Vec::new();
                    if let Some(&c) = chans.first() {
                        resources.push(entry(c, "Start here", "Welcome to **Phoenix Lounge**. Read the rules and pick your roles to unlock the rest of the server."));
                    }
                    if let Some(&c) = chans.get(1) {
                        resources.push(entry(c, "Frequently asked questions", "Answers to the questions newcomers ask the most."));
                    }
                    let tr = |label: &str, emoji: &str| GuideTrait { label: label.into(), emoji: GuideEmoji { name: Some(emoji.into()), ..Default::default() } };
                    Ok(ParityReply::Guide(Box::new(GuildGuide {
                        enabled: true,
                        resources,
                        profile: Some(GuildProfile {
                            member_count: 12_480,
                            online_count: 1_932,
                            description: "A friendly place to talk about native apps, Rust and GPU user interfaces.".into(),
                            traits: vec![tr("Rust", "🦀"), tr("Design", "🎨"), tr("Open source", "📦")],
                            features: vec!["COMMUNITY".into(), "DISCOVERABLE".into()],
                            ..Default::default()
                        }),
                        ..Default::default()
                    })))
                })
            }
            ParityRequest::CreatePoll { channel, question, answers, hours, multi } => {
                use phoenix_discord::message_store::{self as store, Parts, PollAnswer, PollView};
                let Ok(mut i) = self.inner.lock() else { return Box::pin(async { Err(BackendError("poisoned".into())) }) };
                let m = Message { id: i.live_id(), channel, author: ME, timestamp: now(), ..Default::default() };
                i.history.entry(channel).or_default().push(m.clone());
                drop(i);
                let answers = answers.into_iter().enumerate().map(|(n, (text, emoji))| PollAnswer { id: n as u32 + 1, text, emoji: emoji.map(|(id, name)| store::Emoji { name, id: id.map(|i| i.0), animated: false }), count: 0, me: false }).collect();
                let poll = PollView { question, answers, multi, expiry: Some(now() + i64::from(hours) * 3600), finalized: false };
                store::insert(m.id, Parts { app: Id(0), flags: 0, components: vec![], poll: Some(poll) });
                let out = m.clone();
                self.emit_later(Duration::from_millis(20), move || AppEvent::MessageCreate(out));
                Box::pin(async move { Ok(ParityReply::Messages(vec![m])) })
            }
            ParityRequest::Moderate { guild, user, action, reason } => {
                let left = moderation_mock::apply(&mut self.inner.lock().unwrap(), guild, user, &action, reason);
                if let Some(members) = left {
                    self.emit_later(Duration::from_millis(30), move || AppEvent::GuildMembers { guild, members });
                }
                Box::pin(async { Ok(ParityReply::Done) })
            }
            ParityRequest::VotePoll { .. } => Box::pin(async { Ok(ParityReply::Done) }),
            ParityRequest::EndPoll { message, .. } => {
                phoenix_discord::message_store::update_poll(message, |p| p.finalized = true);
                Box::pin(async { Ok(ParityReply::Done) })
            }
            _ => Box::pin(async { Err(phoenix_backend::backend::BackendError("Not available offline.".into())) }),
        }
    }

    fn guild_profile(&self, guild: Id) -> BoxFuture<phoenix_backend::types::guide::GuildProfile> {
        let g = self.inner.lock().ok().and_then(|i| i.guilds.iter().find(|g| g.id == guild).cloned());
        Box::pin(async move {
            use phoenix_backend::types::guide::GuideEmoji;
            use phoenix_backend::types::guide::GuideTrait;
            use phoenix_backend::types::guide::GuildProfile;
            let tr = |label: &str, emoji: &str| GuideTrait {
                label: label.into(),
                emoji: GuideEmoji { name: Some(emoji.into()), ..Default::default() },
            };
            let (name, tag, desc, members, online, color) = if let Some(g) = g {
                (
                    g.name.to_string(),
                    Some(crate::demo_media::SERVER_TAG.to_owned()),
                    "A native Rust + GPUI Discord client community.".to_owned(),
                    g.member_count.unwrap_or(1_240) as u64,
                    312,
                    g.banner_color.map(|c| format!("#{c:06x}")),
                )
            } else {
                let p = NAMES.iter().find(|p| p.tag.is_some_and(|t| t.0 == guild.0));
                let tag_str = p.and_then(|p| p.tag).map(|t| t.1.to_owned()).unwrap_or_else(|| "TAG".to_owned());
                let badge_str = Some(p.and_then(|p| p.tag).map_or(crate::demo_media::SERVER_TAG_BADGE, |t| t.2).to_owned());
                return Ok(GuildProfile {
                    id: guild,
                    name: format!("{tag_str} Community"),
                    visibility: 1,
                    member_count: 14_820,
                    online_count: 2_340,
                    description: "Official community server for fans, builders, and friends.".into(),
                    tag: Some(tag_str),
                    badge_hash: badge_str,
                    traits: vec![tr("Gaming", "🎮"), tr("Creative", "🎨"), tr("Chill", "✨")],
                    brand_color_primary: Some("#5865F2".into()),
                    features: vec!["COMMUNITY".into(), "DISCOVERABLE".into()],
                    ..Default::default()
                });
            };
            Ok(GuildProfile {
                id: guild,
                name,
                visibility: 1,
                member_count: members,
                online_count: online,
                description: desc,
                badge_hash: tag.as_ref().map(|_| crate::demo_media::SERVER_TAG_BADGE.to_owned()),
                tag,
                traits: vec![tr("Rust", "🦀"), tr("GPUI", "⚡"), tr("Open source", "📦")],
                brand_color_primary: color,
                features: vec!["COMMUNITY".into(), "DISCOVERABLE".into()],
                ..Default::default()
            })
        })
    }
}

#[cfg(all(test, target_os = "linux"))]
#[used]
#[unsafe(link_section = ".init_array")]
static ARM_BEFORE_MAIN: extern "C" fn() = {
    extern "C" fn arm_before_main() {
        phoenix_api::paths::sandbox();
        phoenix_i18n::use_test_defaults();
    }
    arm_before_main
};

fn demo_directory_app(path: &str) -> Option<serde_json::Value> {
    let rest = path.strip_prefix("/application-directory-static/applications/")?;
    let id = rest.split_once('?').map_or(rest, |(id, _)| id);
    if let Some(id) = id.strip_suffix("/similar") {
        id.parse::<u64>().ok()?;
        return Some(serde_json::json!([]));
    }
    let (name, desc) = match id.parse::<u64>().ok()? {
        9001 => ("Pixel Garden", "Grow a shared garden with friends."),
        9002 => ("Word Ladder", "One daily word puzzle for the whole server."),
        9003 => ("Tiny Racers", "Quick races for up to eight players."),
        9004 => ("Watch Party", "Watch videos together in sync."),
        9005 => ("Hex Tiles", "Slide hexagons into place."),
        9006 => ("Sudoku Club", "Solve the daily grid together."),
        9007 => ("Block Drop", "Clear lines before the stack fills."),
        _ => return None,
    };
    Some(serde_json::json!({
        "id": id,
        "name": name,
        "description": desc,
        "categories": [{"id": 2, "name": "Games"}],
        "directory_entry": {"short_description": desc, "guild_count": 12400, "supported_locales": ["en-US", "fr"]},
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_backend::types::synced::SettingsPatch;

    #[test]
    fn accepting_rules_and_finishing_onboarding_update_the_membership() {
        use phoenix_backend::types::home::{Membership, NavRequest};
        let backend = MockBackend::synchronous();
        let guild = Id(101);
        let pending = Membership { user: ME, pending: true, ..Default::default() };
        backend.inner.lock().unwrap().arrivals.insert(guild, pending);
        assert_eq!(backend.my_membership(guild), Some(pending));
        assert!(backend.guild_features(guild).iter().any(|f| f == "MEMBER_VERIFICATION_GATE_ENABLED"));
        let send = |req| futures::executor::block_on(backend.nav(req)).unwrap();
        send(NavRequest::SubmitMemberVerification { guild, version: "v".into(), form_fields: Vec::new() });
        assert!(!backend.my_membership(guild).unwrap().pending);
        send(NavRequest::SubmitOnboarding { guild, options: Vec::new(), prompts: Vec::new() });
        assert_eq!(backend.my_membership(guild).unwrap().flags, 1 << 1);
    }

    #[test]
    fn yuzu_relationship_changes_emit_events_and_update_snapshots() {
        use phoenix_backend::types::home::{NavEvent, NavReply, NavRequest, RelAction};
        let backend = MockBackend::synchronous();
        let user = backend.inner.lock().unwrap().users.iter().find(|u| u.name.as_ref() == "yuzu").unwrap().id;
        let (tx, rx) = std::sync::mpsc::channel();
        backend.set_event_sink(Arc::new(move |event| {
            if let AppEvent::Nav(nav @ (NavEvent::Snapshot { .. } | NavEvent::RelationshipUpsert(_) | NavEvent::RelationshipRemove(_))) = event {
                tx.send(nav).unwrap();
            }
        }));
        let change = |action| {
            assert!(matches!(futures::executor::block_on(backend.nav(NavRequest::Relationship { user, action })).unwrap(), NavReply::Done));
            rx.try_recv().unwrap()
        };
        let snapshot = || {
            futures::executor::block_on(backend.login(Credentials::Token("demo".into()))).unwrap();
            let NavEvent::Snapshot { relationships, .. } = rx.try_recv().unwrap() else { panic!("expected relationship snapshot") };
            relationships.into_iter().find(|rel| rel.user == user)
        };
        assert!(matches!(change(RelAction::Block), NavEvent::RelationshipUpsert(rel) if rel.user == user && rel.kind == RelationshipKind::Blocked));
        assert_eq!(snapshot().unwrap().kind, RelationshipKind::Blocked);
        assert!(matches!(change(RelAction::Remove), NavEvent::RelationshipRemove(id) if id == user));
        assert!(snapshot().is_none());
        assert!(matches!(change(RelAction::Ignore), NavEvent::RelationshipUpsert(rel) if rel.user == user && rel.ignored && rel.kind == RelationshipKind::None));
        assert!(snapshot().unwrap().ignored);
    }

    #[test]
    fn opening_a_dm_returns_the_existing_conversation() {
        let backend = MockBackend::synchronous();
        let (first, last, stranger) = {
            let state = backend.inner.lock().unwrap();
            (state.users[1].id, state.users[WAVE_DM_PEER].id, state.users.last().unwrap().id)
        };
        assert_eq!(futures::executor::block_on(backend.open_dm(first)).unwrap(), Id(900));
        assert_eq!(futures::executor::block_on(backend.open_dm(last)).unwrap(), wave_dm());
        assert!(futures::executor::block_on(backend.open_dm(stranger)).is_err());
    }

    #[test]
    fn creating_an_invite_returns_a_discord_link() {
        use phoenix_backend::types::home::{NavReply, NavRequest};
        let backend = MockBackend::synchronous();
        let reply = futures::executor::block_on(backend.nav(NavRequest::CreateInvite(Id(1001)))).unwrap();
        assert!(matches!(reply, NavReply::Text(link) if link.as_ref() == "https://discord.gg/phoenix1001"));
    }

    #[test]
    fn group_dm_rename_and_bulk_leave_emit_channel_updates() {
        use phoenix_api::{models::Snowflake, rest::guild_manage::AdminCall};
        use phoenix_backend::types::actions::ActionRequest;
        use phoenix_backend::types::commands::{ParityReply, ParityRequest};
        use phoenix_backend::types::home::NavEvent;
        let backend = MockBackend::synchronous();
        let (tx, rx) = std::sync::mpsc::channel();
        backend.set_event_sink(Arc::new(move |event| {
            tx.send(event).unwrap();
        }));
        let ParityReply::Channel(id) = futures::executor::block_on(backend.parity(ParityRequest::CreateGroupDm(vec![Id(2), Id(3)]))).unwrap() else { panic!("expected the new group") };
        let original = rx
            .try_iter()
            .find_map(|event| match event {
                AppEvent::DmUpsert(ch) => Some(ch.name),
                _ => None,
            })
            .unwrap();
        let rename = |name: &str| {
            let call = AdminCall::EditGroupDm { channel: Snowflake(id.0), name: Some(name.into()), icon: None };
            futures::executor::block_on(backend.action(ActionRequest::Admin(call))).unwrap();
            let events: Vec<AppEvent> = rx.try_iter().collect();
            let extra = events.iter().find_map(|event| match event {
                AppEvent::Nav(NavEvent::Extras(e)) => e.first().map(|(_, ex)| (ex.group_name.clone(), ex.group_named)),
                _ => None,
            });
            let channel = events.iter().find_map(|event| match event {
                AppEvent::DmUpsert(ch) if ch.id == id => Some(ch.name.clone()),
                _ => None,
            });
            (extra.unwrap(), channel.unwrap())
        };
        assert_eq!(rename("Crabs"), ((Some("Crabs".into()), true), "Crabs".into()));
        assert_eq!(rename(""), ((None, false), original));
        let leave = AdminCall::BulkLeaveGroupDms { channels: vec![Snowflake(id.0)] };
        futures::executor::block_on(backend.action(ActionRequest::Admin(leave))).unwrap();
        assert!(rx.try_iter().any(|event| matches!(event, AppEvent::DmDelete(left) if left == id)));
    }

    #[test]
    fn friend_requests_can_be_sent_and_accepted() {
        use phoenix_backend::types::home::{NavEvent, NavRequest, RelAction};
        let backend = MockBackend::synchronous();
        let (tx, rx) = std::sync::mpsc::channel();
        backend.set_event_sink(Arc::new(move |event| {
            if let AppEvent::Nav(event) = event {
                tx.send(event).unwrap();
            }
        }));
        let upsert = |request| {
            futures::executor::block_on(backend.nav(request)).unwrap();
            rx.try_iter().find_map(|event| match event {
                NavEvent::RelationshipUpsert(rel) => Some(rel),
                _ => None,
            })
        };
        let incoming = backend.inner.lock().unwrap().relationships.iter().find(|rel| rel.kind == RelationshipKind::Incoming).map(|rel| rel.user);
        let user = incoming.expect("the demo has an incoming request");
        let rel = upsert(NavRequest::Relationship { user, action: RelAction::Accept }).unwrap();
        assert!(rel.user == user && rel.kind == RelationshipKind::Friend && rel.since.is_some());
        assert!(backend.inner.lock().unwrap().relationships.iter().any(|r| r.user == user && r.kind == RelationshipKind::Friend));
        let (target, name) = {
            let state = backend.inner.lock().unwrap();
            let target = state.users.iter().skip(1).find(|u| !state.relationships.iter().any(|r| r.user == u.id)).unwrap();
            (target.id, target.name.to_string())
        };
        let tag = format!("@{}", name.to_uppercase());
        let rel = upsert(NavRequest::Relationship { user: Id(0), action: RelAction::AddByTag { tag, note: None } }).unwrap();
        assert!(rel.user == target && rel.kind == RelationshipKind::Outgoing);
        assert!(upsert(NavRequest::Relationship { user: Id(0), action: RelAction::AddByTag { tag: "nobody-here".into(), note: None } }).is_none());
    }

    #[test]
    fn ignoring_through_an_action_updates_the_relationship_of_a_friend() {
        use phoenix_backend::types::actions::ActionRequest;
        use phoenix_backend::types::home::NavEvent;
        let backend = MockBackend::synchronous();
        let user = backend.inner.lock().unwrap().users.iter().find(|u| u.name.as_ref() == "nelly").unwrap().id;
        let (tx, rx) = std::sync::mpsc::channel();
        backend.set_event_sink(Arc::new(move |event| {
            if let AppEvent::Nav(event) = event {
                tx.send(event).unwrap();
            }
        }));
        let ignore = |ignored| {
            let _ = futures::executor::block_on(backend.action(ActionRequest::Ignore { user, ignored }));
            rx.try_iter().find_map(|event| match event {
                NavEvent::RelationshipUpsert(rel) => Some(rel),
                _ => None,
            }).expect("expected relationship upsert")
        };
        let snapshot = || {
            futures::executor::block_on(backend.login(Credentials::Token("demo".into()))).unwrap();
            let relationships = rx.try_iter().find_map(|event| match event {
                NavEvent::Snapshot { relationships, .. } => Some(relationships),
                _ => None,
            }).expect("expected relationship snapshot");
            relationships.into_iter().find(|rel| rel.user == user).unwrap()
        };
        let before = snapshot().kind;
        let rel = ignore(true);
        assert!(rel.user == user && rel.ignored && rel.kind == before);
        assert!(snapshot().ignored && snapshot().kind == before);
        let rel = ignore(false);
        assert!(!rel.ignored && rel.kind == before);
        assert!(!snapshot().ignored && snapshot().kind == before);
    }

    #[test]
    fn captcha_message_is_sent_once_the_challenge_is_solved() {
        let b = MockBackend::synchronous();
        let ch = Id(4242);
        phoenix_api::captcha::set_global(None);
        assert!(futures::executor::block_on(b.send_message(ch, "!captcha hello".into(), None)).is_err());
        assert!(b.captcha_replays().is_empty());
        phoenix_api::captcha::set_global(Some(phoenix_api::captcha::solver(|body| async move {
            assert_eq!(body.captcha_sitekey.as_deref(), Some(captcha_mock::TEST_SITEKEY));
            Some(phoenix_api::rest::CaptchaSolution::from_challenge("P1_mock".into(), &body))
        })));
        let m = futures::executor::block_on(b.send_message(ch, "!captcha hello".into(), None)).unwrap();
        phoenix_api::captcha::set_global(None);
        assert_eq!(m.content.as_ref(), "!captcha hello");
        let replays = b.captcha_replays();
        assert_eq!(replays.len(), 1);
        assert!(replays[0].contains(&("x-captcha-key", "P1_mock".to_owned())));
        assert!(replays[0].contains(&("x-captcha-rqtoken", "mock-rqtoken".to_owned())));
    }

    #[test]
    fn creating_a_server_adds_an_owned_guild_with_text_and_voice_channels() {
        use phoenix_backend::types::home::{NavReply, NavRequest};
        let backend = MockBackend::synchronous();
        let (tx, rx) = std::sync::mpsc::channel();
        backend.set_event_sink(Arc::new(move |event| {
            if let AppEvent::GuildCreate { guild, channels, .. } = event {
                tx.send((guild, channels)).unwrap();
            }
        }));
        for template in [None, Some("hvtBQMfw6uSJ".to_owned())] {
            let request = NavRequest::CreateGuild { name: "Mon atelier".into(), icon: None, template, community: None };
            let NavReply::Json(reply) = futures::executor::block_on(backend.nav(request)).unwrap() else { panic!("expected a guild") };
            let (guild, channels) = rx.try_recv().unwrap();
            assert_eq!(reply["id"].as_str().unwrap(), guild.id.0.to_string());
            assert_eq!(guild.name.as_ref(), "Mon atelier");
            assert_eq!(guild.owner, Some(ME));
            for kind in [ChannelKind::Text, ChannelKind::Voice] {
                assert!(channels.iter().any(|c| c.kind == kind && c.guild == Some(guild.id) && c.parent.is_some()));
            }
            let ready = futures::executor::block_on(backend.login(Credentials::Token("demo".into()))).unwrap();
            assert!(ready.guilds.iter().any(|g| g.id == guild.id));
            let text = channels.iter().find(|c| c.kind == ChannelKind::Text).unwrap().id;
            assert!(MockBackend::history(&mut backend.inner.lock().unwrap(), text).is_empty());
        }
    }

    #[test]
    fn every_demo_tag_has_a_badge() {
        for i in 0..NAMES.len() * 2 {
            let u = user(i);
            if let Some((tag, badge)) = &u.tag {
                assert!(badge.as_ref().is_some_and(|b| !b.is_empty()), "demo user {} shows tag {tag} without a badge", u.name);
                assert!(u.tag_guild.is_some(), "demo user {} has a tag without a guild", u.name);
            }
        }
        let b = MockBackend::new();
        let guilds: Vec<Id> = b.inner.lock().unwrap().guilds.iter().map(|g| g.id).chain([DEMO_TAG_GUILD, Id(424242)]).collect();
        for g in guilds {
            if let Some((tag, badge)) = b.guild_tag(g) {
                assert!(badge.is_some_and(|b| !b.is_empty()), "demo guild {} has tag {tag} without a badge", g.0);
            }
            let prof = futures::executor::block_on(b.guild_profile(g)).unwrap();
            if let Some(tag) = &prof.tag {
                assert!(prof.badge_hash.as_ref().is_some_and(|h| !h.is_empty()), "demo guild profile {} has tag {tag} without a badge", g.0);
            }
        }
        assert!(b.guild_tag(DEMO_TAG_GUILD).is_some());
    }

    #[test]
    fn demo_server_badge_resolves_to_a_real_cdn_badge() {
        let fake = phoenix_backend::rest::guild_tag::badge_url(DEMO_TAG_GUILD, crate::demo_media::SERVER_TAG_BADGE, 32);
        assert_eq!(crate::demo_media::alias(&fake), Some(crate::demo_media::server_badge_url(32)));
        assert_eq!(crate::demo_media::alias(&crate::demo_media::server_badge_url(16)), None);
    }

    #[test]
    fn settings_writes_apply_offline() {
        let b = MockBackend::new();
        let m = Default::default();
        let s = futures::executor::block_on(b.save_settings(SettingsPatch::Proto("data-sponsored", phoenix_backend::types::synced_map::bool_wire(&m, "data-sponsored", false)))).unwrap();
        assert!(!s.flag("data-sponsored"));
        assert!(phoenix_backend::types::synced_map::disabled(&s.proto, s.compact, "data-third"));
        let s = futures::executor::block_on(b.save_settings(SettingsPatch::Proto("share-profile", phoenix_backend::types::synced_map::pick_wire("share-profile", 2)))).unwrap();
        assert_eq!(s.pick("share-profile"), 2);
        assert_eq!(s.proto.get("share-profile"), Some(&1), "FRIENDS_ONLY on the wire");
        let s = futures::executor::block_on(b.save_settings(SettingsPatch::Proto("push-delay", phoenix_backend::types::synced_map::pick_wire("push-delay", 9)))).unwrap();
        assert_eq!(s.proto.get("push-delay"), Some(&600));
        let s = futures::executor::block_on(b.save_settings(SettingsPatch::Rest("e-tips", true))).unwrap();
        assert!(s.flag("e-tips"));
        let s = futures::executor::block_on(b.save_settings(SettingsPatch::Rest("e-family", true))).unwrap();
        let s2 = futures::executor::block_on(b.save_settings(SettingsPatch::UnsubscribeMarketing)).unwrap();
        assert!(phoenix_backend::types::synced_map::MARKETING_EMAILS.iter().all(|id| !s2.flag(id)));
        assert!(s.flag("e-family") && s2.flag("e-family"));
        assert_eq!(phoenix_backend::types::synced_map::marketing_categories(), ["communication", "social", "updates_and_announcements", "tips", "recommendations_and_events"]);
    }

    #[test]
    fn mock_mfa_walks_the_login_flow() {
        use phoenix_backend::types::auth::MfaMethod;
        use phoenix_backend::types::auth::MfaOptions;
        let b = MockBackend::synchronous();
        let pw = |login: &str| Credentials::Password { login: login.into(), password: "pw".into(), undelete: false };
        let first = futures::executor::block_on(b.login(pw("totp@phoenix.demo")));
        assert_eq!(first.err().map(|e| e.0), Some(String::new()));
        assert!(b.needs_mfa());
        assert_eq!(b.mfa_options(), MfaOptions { totp: true, backup: true, ..Default::default() });
        let wrong = futures::executor::block_on(b.login_mfa(MfaMethod::Totp, "000000".into()));
        assert_eq!(wrong.err().map(|e| e.0).as_deref(), Some("Invalid two-factor code"));
        assert!(b.needs_mfa());
        assert_eq!(futures::executor::block_on(b.send_mfa_sms()).unwrap(), "+*******1234");
        assert!(futures::executor::block_on(b.login_mfa(MfaMethod::Backup, "abcd1234".into())).is_ok());
        assert!(!b.needs_mfa());
        assert!(mock_mfa("someone@example.com").is_none());
        assert_eq!(mock_mfa("key@phoenix.demo").map(|o| o.methods()), Some(vec![MfaMethod::Webauthn]));
    }

    #[test]
    fn mock_phone_and_suspended_logins() {
        use phoenix_backend::backend::AccountStatus;
        let b = MockBackend::synchronous();
        let pw = |login: &str| Credentials::Password { login: login.into(), password: "pw".into(), undelete: false };
        let phone = futures::executor::block_on(b.login(pw("location@phoenix.demo"))).err().unwrap();
        assert_eq!(phone.account_status(), Some(AccountStatus::PhoneAuthorization));
        assert_eq!(futures::executor::block_on(b.authorize_ip("location@phoenix.demo".into(), "000000".into())).err().unwrap().0, "Invalid verification code");
        assert!(futures::executor::block_on(b.resend_phone_code("location@phoenix.demo".into())).is_ok());
        futures::executor::block_on(b.authorize_ip("location@phoenix.demo".into(), "123456".into())).unwrap();
        assert!(futures::executor::block_on(b.login(pw("location@phoenix.demo"))).is_ok());
        let suspended = futures::executor::block_on(b.login(pw("suspended@phoenix.demo"))).err().unwrap();
        assert_eq!(suspended.account_status(), Some(AccountStatus::Suspended));
        let hub = futures::executor::block_on(b.suspended_hub()).unwrap();
        assert_eq!(hub.state, 500);
        let (active, expired) = hub.split(chrono::Utc::now());
        assert_eq!((active.len(), expired.len()), (4, 1));
        assert!(active.windows(2).all(|w| w[0].id > w[1].id));
        assert!(hub.appeal_eligible && hub.dsa_eligible);
        assert!(active[0].flagged.is_some() && !active[0].appeal_window_expired(chrono::Utc::now()));
        assert!(active[3].appeal_window_expired(chrono::Utc::now()));
        futures::executor::block_on(b.request_suspended_review(active[0].id, Some(3), "note".into())).unwrap();
        b.close_suspended();
        assert!(futures::executor::block_on(b.request_suspended_review(active[0].id, Some(0), String::new())).is_err());
        assert_eq!(futures::executor::block_on(b.suspended_hub()).err().unwrap().0, phoenix_backend::backend::SUSPENDED_EXPIRED);
        futures::executor::block_on(b.login(pw("underage@phoenix.demo"))).err().unwrap();
        let hub = futures::executor::block_on(b.suspended_hub()).unwrap();
        assert!(hub.underage_decided && hub.violations[0].coppa);
        futures::executor::block_on(b.login(pw("suspended-expired@phoenix.demo"))).err().unwrap();
        assert_eq!(futures::executor::block_on(b.suspended_hub()).err().unwrap().0, phoenix_backend::backend::SUSPENDED_EXPIRED);
        assert_eq!(AccountStatus::from_code(70007), Some(AccountStatus::PhoneAuthorization));
        for s in [AccountStatus::Disabled, AccountStatus::ScheduledForDeletion, AccountStatus::PhoneAuthorization, AccountStatus::Suspended] {
            assert_eq!(BackendError::account(s).account_status(), Some(s));
        }
    }

    #[test]
    fn mock_account_status_screens() {
        use phoenix_backend::backend::AccountStatus;
        let b = MockBackend::synchronous();
        let pw = |login: &str, undelete| Credentials::Password { login: login.into(), password: "pw".into(), undelete };
        let disabled = futures::executor::block_on(b.login(pw("disabled@phoenix.demo", false))).err().unwrap();
        assert_eq!(disabled.account_status(), Some(AccountStatus::Disabled));
        assert!(futures::executor::block_on(b.login(pw("disabled@phoenix.demo", true))).is_ok());
        let deleted = futures::executor::block_on(b.login(pw("deleted@phoenix.demo", false))).err().unwrap();
        assert_eq!(deleted.account_status(), Some(AccountStatus::ScheduledForDeletion));
        assert!(futures::executor::block_on(b.login(pw("deleted@phoenix.demo", true))).is_ok());
        assert_eq!(AccountStatus::from_code(20011), Some(AccountStatus::ScheduledForDeletion));
        assert_eq!(AccountStatus::from_code(20013), Some(AccountStatus::Disabled));
        assert_eq!(AccountStatus::from_code(50035), None);
        assert_eq!(BackendError("disabled".into()).account_status(), None);
    }

    #[test]
    fn demo_media_channel_has_a_gallery() {
        let b = MockBackend::new();
        assert!(b.is_media_channel(MEDIA_CHANNEL));
        assert!(!b.is_media_channel(Id(1)));
        assert_eq!(b.forum_tags(MEDIA_CHANNEL).len(), 3);
        let posts = media_posts(&[Id(1), Id(2), Id(3)]);
        assert!(posts.iter().all(|p| p.first_message.as_ref().is_some_and(|m| !m.attachments.is_empty())));
        assert!(posts.iter().any(|p| p.first_message.as_ref().is_some_and(|m| m.attachments.len() > 4)));
        assert!(posts.iter().flat_map(|p| p.first_message.iter().flat_map(|m| m.attachments.iter())).any(phoenix_backend::file_types::is_gif));
        let mut i = b.inner.lock().unwrap();
        let opened = MockBackend::history(&mut i, posts[1].thread);
        assert_eq!(opened.len(), 1);
        assert_eq!(opened[0].attachments.len(), 2);
    }

    #[test]
    fn the_demo_backend_refuses_guarded_writes() {
        let b = MockBackend::new();
        let w = phoenix_api::rest::guard::GuardedWrite::change_password("a", "b");
        assert!(futures::executor::block_on(phoenix_backend::backend::Backend::guarded_write(&b, w)).is_err());
    }

    #[test]
    fn the_demo_backend_keeps_voice_channel_statuses() {
        use phoenix_api::rest::guard::GuardedWrite;
        use phoenix_backend::backend::Backend;
        let b = MockBackend::new();
        let (voice, text) = {
            let i = b.inner.lock().unwrap();
            let of = |kind| i.channels.iter().find(|c| c.kind == kind).unwrap().id;
            (of(ChannelKind::Voice), of(ChannelKind::Text))
        };
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        b.inner.lock().unwrap().sink = Some(Arc::new(move |e| {
            if let AppEvent::ChannelUnread { channel, .. } = e {
                sink.lock().unwrap().push(channel);
            }
        }));
        let send = |channel: Id, status: &str| futures::executor::block_on(b.guarded_write(GuardedWrite::voice_channel_status(channel.0, status)));
        let status = || phoenix_backend::voice_start_time::status(voice.0);
        let redrawn = |n: usize| {
            for _ in 0..200 {
                if seen.lock().unwrap().len() >= n {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(*seen.lock().unwrap(), vec![voice; n]);
        };
        assert!(send(voice, "pause").is_ok());
        assert_eq!(status().as_deref(), Some("pause"));
        redrawn(1);
        assert!(send(voice, "").is_ok());
        assert_eq!(status(), None);
        redrawn(2);
        assert!(send(text, "pause").is_err());
        assert_eq!(phoenix_backend::voice_start_time::status(text.0), None);
    }
}
