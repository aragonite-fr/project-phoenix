use gpui::SharedString;
use phoenix_model::{Id, Channel, ImageRef};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationshipKind {
    None,
    Friend,
    Blocked,
    Incoming,
    Outgoing,
}

#[derive(Clone, Debug)]
pub struct Relationship {
    pub user: Id,
    pub kind: RelationshipKind,
    pub nickname: Option<SharedString>,
    pub since: Option<i64>,
    pub ignored: bool,
    pub spam: bool,
    pub note: Option<SharedString>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuildFolder {
    pub id: Option<u64>,
    pub name: Option<SharedString>,
    pub color: Option<u32>,
    pub guilds: Vec<Id>,
}

#[derive(Clone, Debug, Default)]
pub struct ChannelExtra {
    pub nsfw: bool,
    pub locked: bool,
    pub group_icon: Option<ImageRef>,
    pub recipients: usize,
    pub group_name: Option<SharedString>,
    pub group_named: bool,
    pub members: Vec<Id>,
    pub owner: Option<Id>,
    pub slowmode: u32,
    pub bypass_slowmode: bool,
    pub send_blocked: bool,
    pub attach_blocked: bool,
    pub react_blocked: bool,
    pub thread_archived: bool,
    pub thread_locked: bool,
    pub can_manage_threads: bool,
    pub connect_denied: bool,
    pub media: bool,
    pub only_system: bool,
    pub spoiler: bool,
}

impl ChannelExtra {
    pub fn is_group_dm(&self) -> bool {
        self.owner.is_some() || self.recipients > 1 || self.group_icon.is_some()
    }
}

#[derive(Clone, Debug, Default)]
pub struct InvitePreview {
    pub code: SharedString,
    pub guild: Option<Id>,
    pub guild_name: SharedString,
    pub guild_icon: Option<ImageRef>,
    pub channel_name: Option<SharedString>,
    pub inviter: Option<SharedString>,
    pub online: u32,
    pub members: u32,
    pub kind: InviteKind,
    pub channel_id: Option<Id>,
    pub channel_type: Option<u8>,
    pub features: Vec<String>,
    pub profile: Option<super::guide::GuildProfile>,
    pub splash: Option<SharedString>,
    pub inviter_id: Option<Id>,
    pub inviter_username: Option<SharedString>,
    pub inviter_avatar: Option<ImageRef>,
    pub channel_icon: Option<ImageRef>,
    pub recipients: Vec<SharedString>,
    pub recipient_users: Vec<InviteUser>,
    pub event_name: Option<SharedString>,
    pub event: Option<super::events::GuildEvent>,
    pub event_creator: Option<InviteUser>,
    pub target_type: Option<u8>,
    pub target_user: Option<InviteUser>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct InviteUser {
    pub id: Option<Id>,
    pub name: SharedString,
    pub avatar: Option<ImageRef>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InviteKind {
    #[default]
    Guild,
    GroupDm,
    Friend,
}

#[derive(Debug)]
pub enum NavEvent {
    Snapshot {
        relationships: Vec<Relationship>,
        folders: Vec<GuildFolder>,
        threads: Vec<Channel>,
        extras: Vec<(Id, ChannelExtra)>,
        message_requests: Vec<Id>,
        spam_requests: Vec<Id>,
    },
    RelationshipUpsert(Relationship),
    RelationshipRemove(Id),
    GameRequests(Vec<(Id, Id)>),
    GameRequest { user: Id, app: Id, incoming: bool },
    Activity { user: Id, activity: Option<SharedString> },
    ThreadUpsert(Channel),
    ThreadActive(Channel),
    ThreadDelete(Id),
    Extras(Vec<(Id, ChannelExtra)>),
    Banners(Vec<(Id, Option<String>)>),
    Folders(Vec<GuildFolder>),
    SoundsSeen(Vec<(Id, u64)>),
    QuestOnboardingDismissed(bool),
}

#[derive(Clone, Debug)]
pub enum RelAction {
    Accept,
    AcceptStranger,
    Remove,
    Block,
    AddByTag { tag: String, note: Option<String> },
    Ignore,
    ClearPending,
    ClearSpamAndIgnored,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Membership {
    pub user: Id,
    pub pending: bool,
    pub flags: u64,
    pub joined_at: Option<i64>,
}

#[derive(Clone, Debug)]
pub enum NavRequest {
    FetchInvite(String),
    FetchInviteEvent(String, Id),
    TopEmojis(Id),
    AcceptInvite(String, &'static str),
    CreateGuild { name: String, icon: Option<String>, template: Option<String>, community: Option<bool> },
    ResolveTemplate(String),
    CreateFromTemplate { code: String, name: String, icon: Option<String> },
    FetchOnboarding(Id),
    FetchRoleMemberCounts(Id),
    FetchApplications(Vec<Id>),
    SubmitApplication { guild: Id, body: serde_json::Value },
    SubmitOnboarding { guild: Id, options: Vec<String>, prompts: Vec<String> },
    FetchMemberVerification(Id),
    SubmitMemberVerification { guild: Id, version: String, form_fields: Vec<serde_json::Value> },
    JoinGuild(Id),
    CreateInvite(Id),
    LeaveGuild { guild: Id, lurking: bool },
    Relationship { user: Id, action: RelAction },
    FetchRelationships,
    OpenDm(Id),
    CloseDm(Id),
    MessageRequest { channel: Id, accept: bool },
    RejectMessageRequests(Vec<Id>),
    MessageRequestPreviews(Vec<Id>),
    AckChannel(Id),
    AckGuilds(Vec<Id>),
    Mute { guild: Option<Id>, channel: Option<Id>, muted: bool, secs: Option<u32> },
    NotifyLevel { guild: Option<Id>, channel: Option<Id>, level: u8 },
    GuildNotify { guild: Id, fields: serde_json::Value },
    GuildSettingsBulk(serde_json::Value),
}

#[derive(Clone, Debug)]
pub enum NavReply {
    Done,
    Invite(Box<InvitePreview>),
    Ids(Vec<Id>),
    Text(SharedString),
    Channel(Channel),
    Json(serde_json::Value),
    Relationships { records: Vec<Relationship>, users: Vec<phoenix_model::User> },
    Previews(Vec<(Id, Option<phoenix_model::Message>)>),
}
