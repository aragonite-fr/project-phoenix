use gpui::SharedString;
use phoenix_model::Id;
use phoenix_model::Member;

pub const XBOX_APPLICATION_ID: &str = "438122941302046720";
pub const EMBEDDED_FLAG: u64 = 1 << 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ActivityKind {
    #[default]
    Playing,
    Streaming,
    Listening,
    Watching,
    Custom,
    Competing,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Activity {
    pub kind: ActivityKind,
    pub name: SharedString,
    pub details: Option<SharedString>,
    pub state: Option<SharedString>,
    pub emoji: Option<SharedString>,
    pub url: Option<SharedString>,
    pub display_type: Option<u8>,
    pub image: Option<SharedString>,
    pub start: Option<i64>,
    pub application_id: Option<SharedString>,
    pub party: Option<SharedString>,
    pub platform: Option<SharedString>,
    pub flags: u64,
    pub end: Option<i64>,
    pub party_size: Option<(u64, u64)>,
    pub buttons: Vec<SharedString>,
    pub sync_id: Option<SharedString>,
    pub session_id: Option<SharedString>,
}

impl Activity {
    pub fn is_xbox(&self) -> bool {
        self.application_id.as_deref() == Some(XBOX_APPLICATION_ID) || self.platform.as_deref() == Some("xbox")
    }

    pub fn is_embedded(&self) -> bool {
        self.flags & EMBEDDED_FLAG != 0
    }

    pub fn is_spotify(&self) -> bool {
        self.kind == ActivityKind::Listening && self.name.as_ref() == "Spotify"
    }

    pub fn headline(&self) -> SharedString {
        let n = &self.name;
        match self.kind {
            ActivityKind::Custom => {
                let mut s = String::new();
                if let Some(e) = &self.emoji {
                    s.push_str(e);
                    if self.state.is_some() {
                        s.push(' ');
                    }
                }
                if let Some(t) = &self.state {
                    s.push_str(t);
                }
                s.into()
            }
            ActivityKind::Playing => phoenix_i18n::t!("activity.playing_n", n = n),
            ActivityKind::Streaming => phoenix_i18n::t!("activity.streaming_n", n = self.details.as_ref().unwrap_or(n)),
            ActivityKind::Listening => phoenix_i18n::t!("activity.listening_n", n = n),
            ActivityKind::Watching => phoenix_i18n::t!("activity.watching_n", n = n),
            ActivityKind::Competing => phoenix_i18n::t!("activity.competing_n", n = n),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ListEntry {
    Group { id: SharedString, count: u32 },
    Member(Member, Option<SharedString>),
    Loading,
}

#[derive(Clone, Debug, Default)]
pub struct Profile {
    pub user: Id,
    pub banner: Option<SharedString>,
    pub accent: Option<u32>,
    pub decoration: Option<SharedString>,
    pub pronouns: SharedString,
    pub bio: SharedString,
    pub roles: Vec<Id>,
    pub nick: Option<SharedString>,
    pub created: i64,
    pub joined: Option<i64>,
    pub note: SharedString,
    pub mutual_guilds: usize,
    pub mutual_friends_count: usize,
    pub mutual_friends: Vec<phoenix_model::User>,
    pub mutual_guild_ids: Vec<Id>,
    pub badges: Vec<Badge>,
    pub premium_since: Option<i64>,
    pub theme: Option<(u32, u32)>,
    pub effect_sku: Option<u64>,
    pub frame_sku: Option<u64>,
    pub applied: crate::types::collectibles::Applied,
    pub look_skus: Vec<u64>,
    pub discriminator: Option<SharedString>,
    pub connections: Vec<Connection>,
    pub private: bool,
    pub popular_commands: Vec<Id>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Badge {
    pub id: SharedString,
    pub description: SharedString,
    pub icon: SharedString,
    pub link: Option<SharedString>,
    pub tip: Option<BadgeCatalog>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BadgeCatalog {
    pub eyebrow: Option<SharedString>,
    pub title: SharedString,
    pub body: Option<SharedString>,
    pub static_icon: Option<SharedString>,
    pub animated_icon: Option<SharedString>,
    pub nitro: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Connection {
    pub kind: SharedString,
    pub name: SharedString,
    pub url: Option<SharedString>,
    pub since: Option<i64>,
}
