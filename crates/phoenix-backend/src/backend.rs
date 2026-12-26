use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use phoenix_model::Channel;
use phoenix_model::Guild;
use phoenix_model::Id;
use phoenix_model::Member;
use phoenix_model::Message;
use phoenix_model::Presence;
use phoenix_model::Reaction;
use phoenix_model::Role;
use phoenix_model::User;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryAt {
    Around(Id),
    After(Id),
}

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = Result<T, BackendError>> + Send + 'static>>;

#[derive(Clone, Debug)]
pub struct BackendError(pub String);

const REJECTED: &str = "\u{1}rejected\u{1}";
const FIELDS: &str = "\u{2}fields\u{2}";
const ACCOUNT: &str = "\u{3}account\u{3}";
const OFFLINE: &str = "\u{4}offline\u{4}";
const RATE_LIMITED: &str = "\u{5}rate-limited\u{5}";
const SUPERSEDED: &str = "\u{6}superseded\u{6}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountStatus {
    Disabled,
    ScheduledForDeletion,
    PhoneAuthorization,
    Suspended,
}

impl AccountStatus {
    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            20011 => Some(Self::ScheduledForDeletion),
            20013 => Some(Self::Disabled),
            70007 => Some(Self::PhoneAuthorization),
            _ => None,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::ScheduledForDeletion => "deletion",
            Self::PhoneAuthorization => "phone",
            Self::Suspended => "suspended",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlaggedMessage {
    pub content: String,
    pub attachments: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Violation {
    pub id: u64,
    pub description: String,
    pub expires: Option<chrono::DateTime<chrono::Utc>>,
    pub guild: Option<(String, bool)>,
    pub explainer_link: Option<String>,
    pub appealed: bool,
    pub coppa: bool,
    pub flagged: Option<FlaggedMessage>,
}

pub const APPEAL_WINDOW_DAYS: i64 = 182;

impl Violation {
    pub fn appeal_window_expired(&self, now: chrono::DateTime<chrono::Utc>) -> bool {
        let created = 1_420_070_400_000 + (self.id >> 22) as i64;
        now.timestamp_millis() - created > APPEAL_WINDOW_DAYS * 86_400_000
    }
}

pub fn flagged_media(filename: &str) -> bool {
    let ext = filename.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "gif" | "webp" | "avif" | "mp4" | "webm" | "mov")
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SuspendedHub {
    pub state: u64,
    pub violations: Vec<Violation>,
    pub appeal_eligible: bool,
    pub dsa_eligible: bool,
    pub age_verify: bool,
    pub underage_decided: bool,
    pub username: String,
}

impl SuspendedHub {
    pub fn split(&self, now: chrono::DateTime<chrono::Utc>) -> (Vec<Violation>, Vec<Violation>) {
        let mut sorted = self.violations.clone();
        sorted.sort_by_key(|v| std::cmp::Reverse(v.id >> 22));
        sorted.into_iter().partition(|v| v.expires.is_some_and(|e| e > now))
    }
}

pub const DSA_APPEAL_REQUEST_DEFLECTION: u32 = 522001;

pub const SUSPENDED_EXPIRED: &str = "\u{3}suspended-expired\u{3}";

impl BackendError {
    pub fn fields(login: Option<String>, password: Option<String>) -> Self {
        Self(format!("{FIELDS}{}\u{1f}{}", login.unwrap_or_default(), password.unwrap_or_default()))
    }
    pub fn field_errors(msg: &str) -> Option<(Option<&str>, Option<&str>)> {
        let rest = msg.strip_prefix(FIELDS)?;
        let (l, p) = rest.split_once('\u{1f}')?;
        Some(((!l.is_empty()).then_some(l), (!p.is_empty()).then_some(p)))
    }
    pub fn account(status: AccountStatus) -> Self {
        Self(format!("{ACCOUNT}{}", status.key()))
    }
    pub fn account_status(&self) -> Option<AccountStatus> {
        let key = self.0.strip_prefix(ACCOUNT)?;
        [AccountStatus::Disabled, AccountStatus::ScheduledForDeletion, AccountStatus::PhoneAuthorization, AccountStatus::Suspended]
            .into_iter()
            .find(|s| s.key() == key)
    }
    pub fn rejected(msg: impl std::fmt::Display) -> Self {
        Self(format!("{REJECTED}{msg}"))
    }
    pub fn is_rejected(&self) -> bool {
        self.0.starts_with(REJECTED)
    }
    pub fn rate_limited(msg: impl std::fmt::Display) -> Self {
        Self(format!("{RATE_LIMITED}{msg}"))
    }
    pub fn is_rate_limited(&self) -> bool {
        self.0.starts_with(RATE_LIMITED)
    }
    pub fn superseded() -> Self {
        Self(SUPERSEDED.to_owned())
    }
    pub fn is_superseded(&self) -> bool {
        self.0 == SUPERSEDED
    }
    pub fn offline(msg: impl std::fmt::Display) -> Self {
        Self(format!("{OFFLINE}{msg}"))
    }
    pub fn is_offline(&self) -> bool {
        self.0.starts_with(OFFLINE)
    }
    pub fn user_message(&self) -> &str {
        [OFFLINE, REJECTED, RATE_LIMITED].iter().find_map(|m| self.0.strip_prefix(m)).unwrap_or(&self.0)
    }
}

impl std::fmt::Display for BackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub enum Credentials {
    Token(String),
    Password { login: String, password: String, undelete: bool },
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Token(_) => f.write_str("Token(<redacted>)"),
            Self::Password { login, .. } => {
                f.debug_struct("Password").field("login", login).field("password", &"<redacted>").finish()
            }
        }
    }
}

pub struct ReadyData {
    pub me: User,
    pub users: Vec<User>,
    pub guilds: Vec<Guild>,
    pub channels: Vec<Channel>,
    pub roles: Vec<(Id, Vec<Role>)>,
    pub dm_channels: Vec<Channel>,
    pub presences: Vec<(Id, Presence)>,
}

#[derive(Debug)]
pub enum AppEvent {
    Ready,
    MessageCreate(Message),
    MessageUpdate(Message),
    BurstReaction { channel: Id, msg: Id, emoji: gpui::SharedString, emoji_id: Option<Id>, colors: Vec<gpui::SharedString> },
    MessageDelete { channel: Id, id: Id },
    TypingStart { channel: Id, user: Id, nick: Option<gpui::SharedString> },
    PresenceUpdate { user: Id, presence: Presence },
    GuildMembers { guild: Id, members: Vec<Member> },
    ChannelUnread { channel: Id, unread: bool, mentions: u32 },
    VoiceStateUpdate { guild: Option<Id>, channel: Option<Id>, user: Id, own: bool },
    GuildVoiceReset(Id),
    VoiceFlags { user: Id, flags: phoenix_model::VoiceFlags },
    Voice(crate::types::voice::VoiceUiEvent),
    Users(Vec<User>),
    MeUpdate(User),
    HistoryRefresh { channel: Id, messages: Vec<Message> },
    GuildChannels { guild: Id, channels: Vec<Channel> },
    GuildRoles { guild: Id, roles: Vec<Role> },
    GuildUnread { guild: Id, unread: bool, mentions: u32 },
    GuildMutes(Id),
    GuildCreate { guild: Guild, channels: Vec<Channel>, roles: Vec<Role> },
    GuildDelete(Id),
    DmUpsert(Channel),
    DmDelete(Id),
    Disconnected(String),
    Connection(bool),
    Nav(crate::types::home::NavEvent),
    SettingsChanged,
    FrecencyChanged,
    SoundboardSounds { guild: Id, sounds: Vec<phoenix_model::SoundboardSound> },
    SoundboardSoundUpsert { guild: Id, sound: phoenix_model::SoundboardSound },
    SoundboardSoundDelete { guild: Id, sound: Id },
    VoiceEffect(crate::types::soundboard::Effect),
    MemberListRows { guild: Id, rows: Vec<crate::types::presence::ListEntry> },
    Activities { user: Id, activities: Vec<crate::types::presence::Activity> },
    PresenceReset(Id),
    RemoteAuth(crate::types::auth::RemoteAuthUpdate),
    Resync(crate::types::commands::Resync),
    Parity(crate::types::commands_state::ParityEvent),
}

#[derive(Clone)]
pub struct Upload {
    pub filename: String,
    pub bytes: Vec<u8>,
    pub spoiler: bool,
    pub description: Option<String>,
    pub pre: Option<u64>,
    pub hero: bool,
}

#[derive(Clone)]
pub struct VoiceUpload {
    pub ogg: Vec<u8>,
    pub duration_secs: f64,
    pub waveform: String,
}

impl std::fmt::Debug for VoiceUpload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VoiceUpload").field("len", &self.ogg.len()).field("duration_secs", &self.duration_secs).finish()
    }
}

impl std::fmt::Debug for Upload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Upload").field("filename", &self.filename).field("len", &self.bytes.len()).finish()
    }
}

pub type UploadProgress = Arc<dyn Fn(u64, u64) -> bool + Send + Sync>;

pub type EventSink = Arc<dyn Fn(AppEvent) + Send + Sync>;

pub trait Backend: Send + Sync + 'static {
    fn set_event_sink(&self, sink: EventSink);
    fn login(&self, creds: Credentials) -> BoxFuture<ReadyData>;
    fn select_guild(&self, guild: Option<Id>) -> BoxFuture<()>;
    fn select_channel(&self, channel: Id) -> BoxFuture<()>;
    fn mark_channel_read(&self, channel: Id) -> BoxFuture<()> {
        self.select_channel(channel)
    }
    fn load_messages(&self, channel: Id, before: Option<Id>, limit: u32) -> BoxFuture<Vec<Message>>;
    fn load_messages_at(&self, _channel: Id, _at: HistoryAt, _limit: u32) -> BoxFuture<Vec<Message>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn send_message(&self, channel: Id, content: String, reply_to: Option<Id>) -> BoxFuture<Message>;
    fn edit_message(&self, channel: Id, id: Id, content: String) -> BoxFuture<Message>;
    fn patch_attachments(&self, _channel: Id, _id: Id, _attachments: Vec<AttachmentPatch>) -> BoxFuture<Message> {
        Box::pin(async { Err(BackendError("attachment edits are not supported by this backend".into())) })
    }
    fn set_message_flags(&self, _channel: Id, _id: Id, _flags: u64) -> BoxFuture<Message> {
        Box::pin(async { Err(BackendError("message flag edits are not supported by this backend".into())) })
    }
    fn send_tts_message(&self, channel: Id, content: String) -> BoxFuture<Message> {
        let fut = self.send_message(channel, content, None);
        Box::pin(async move {
            let mut m = fut.await?;
            m.tts = true;
            Ok(m)
        })
    }
    fn trigger_typing(&self, channel: Id) -> BoxFuture<()>;
    fn join_voice(&self, channel: Option<Id>) -> BoxFuture<()>;
    fn voice_control(&self, control: crate::types::voice::VoiceControl) -> BoxFuture<()> {
        let _ = control;
        Box::pin(async { Ok(()) })
    }
    fn delete_message(&self, channel: Id, id: Id) -> BoxFuture<()>;
    fn send_message_ex(
        &self,
        channel: Id,
        content: String,
        reply: Option<(Id, bool)>,
        files: Vec<Upload>,
        nonce: u64,
        progress: Option<UploadProgress>,
    ) -> BoxFuture<Message> {
        let _ = (files, nonce, progress);
        self.send_message(channel, content, reply.map(|r| r.0))
    }
    fn preupload(&self, channel: Id, key: u64, filename: String, bytes: Arc<Vec<u8>>) {
        let _ = (channel, key, filename, bytes);
    }
    fn drop_preupload(&self, key: u64) {
        let _ = key;
    }
    fn set_route(&self, route: &str) {
        let _ = route;
    }
    fn send_voice_message(&self, channel: Id, voice: VoiceUpload, reply: Option<(Id, bool)>, nonce: u64) -> BoxFuture<Message> {
        let _ = (channel, voice, reply, nonce);
        Box::pin(async { Err(BackendError("voice messages are not supported by this backend".into())) })
    }
    fn max_upload_size(&self, channel: Id) -> u64 {
        let _ = channel;
        phoenix_api::rest::uploads::message_upload_limit(10 << 20)
    }
    fn set_reaction(&self, channel: Id, msg: Id, emoji: Reaction, add: bool) -> BoxFuture<()> {
        let _ = (channel, msg, emoji, add);
        Box::pin(async { Ok(()) })
    }
    fn set_pinned(&self, channel: Id, msg: Id, pinned: bool) -> BoxFuture<()> {
        let _ = (channel, msg, pinned);
        Box::pin(async { Ok(()) })
    }
    fn has_unread_pins(&self, _channel: Id) -> bool {
        false
    }
    fn ack_pins(&self, _channel: Id) -> BoxFuture<()> {
        Box::pin(async { Ok(()) })
    }
    fn load_pins(&self, channel: Id) -> BoxFuture<Vec<Message>> {
        let _ = channel;
        Box::pin(async { Ok(Vec::new()) })
    }
    fn mark_unread(&self, channel: Id, last_read: Id) -> BoxFuture<()> {
        let _ = (channel, last_read);
        Box::pin(async { Ok(()) })
    }
    fn restore_cached(&self) -> Option<BoxFuture<ReadyData>> {
        None
    }
    fn prefetch_messages(&self, _channel: Id) {}
    fn fresh_page(&self, _channel: Id) -> Option<Vec<Message>> {
        None
    }
    fn page_is_fresh(&self, _channel: Id) -> bool {
        false
    }
    fn restore_session(&self) -> Option<BoxFuture<ReadyData>> {
        None
    }
    fn needs_mfa(&self) -> bool {
        false
    }
    fn guild_emojis(&self, _guild: Id) -> Vec<crate::types::pickers::GuildEmoji> {
        Vec::new()
    }
    fn guild_stickers(&self, _guild: Id) -> Vec<crate::types::pickers::StickerData> {
        Vec::new()
    }
    fn nitro_tier(&self) -> Option<u8> {
        None
    }
    fn has_premium(&self) -> bool {
        true
    }
    fn sticker_packs(&self) -> BoxFuture<Vec<crate::types::pickers::StickerPackData>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn stop_ringing(&self, _channel: Id) -> BoxFuture<()> {
        Box::pin(async { Ok(()) })
    }
    fn send_sticker(&self, _channel: Id, _sticker: Id) -> BoxFuture<()> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.stickers_unavailable").to_string())) })
    }
    fn greet(&self, _channel: Id, _guild: Option<Id>, _msg: Id, _sticker: Id) -> BoxFuture<()> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.stickers_unavailable").to_string())) })
    }
    fn greet_wave(&self, _channel: Id, _sticker: Id) -> BoxFuture<()> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.stickers_unavailable").to_string())) })
    }
    fn gif_trending(&self) -> BoxFuture<crate::types::pickers::GifHome> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.gifs_unavailable").to_string())) })
    }
    fn gif_trending_gifs(&self) -> BoxFuture<Vec<crate::types::pickers::GifItem>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn expression_frecency(&self) -> BoxFuture<crate::types::pickers::Frecency> {
        Box::pin(async { Ok(Default::default()) })
    }
    fn gif_search(&self, _query: String) -> BoxFuture<Vec<crate::types::pickers::GifItem>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn search_messages(&self, _req: crate::types::search::SearchRequest) -> BoxFuture<crate::types::search::SearchPage> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.search_unavailable").to_string())) })
    }
    fn mfa_options(&self) -> crate::types::auth::MfaOptions {
        crate::types::auth::MfaOptions { totp: true, ..Default::default() }
    }
    fn login_mfa(&self, _method: crate::types::auth::MfaMethod, _code: String) -> BoxFuture<ReadyData> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("login_mfa.error_generic").to_string())) })
    }
    fn reset_mfa(&self) {}
    fn send_mfa_sms(&self) -> BoxFuture<String> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.sms_unavailable").to_string())) })
    }
    fn remote_auth(&self) -> Option<BoxFuture<ReadyData>> {
        None
    }
    fn location_metadata(&self) -> BoxFuture<crate::types::auth::LocationMetadata> {
        Box::pin(async { Ok(crate::types::auth::LocationMetadata::default()) })
    }
    fn register(&self, _req: crate::types::auth::RegisterRequest) -> BoxFuture<Result<ReadyData, crate::types::auth::RegisterFailure>> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.register_unavailable").to_string())) })
    }
    fn cancel_remote_auth(&self) {}
    fn authorize_ip(&self, _login: String, _code: String) -> BoxFuture<()> {
        Box::pin(async { Err(BackendError(String::new())) })
    }
    fn resend_phone_code(&self, _login: String) -> BoxFuture<()> {
        Box::pin(async { Ok(()) })
    }
    fn suspended_hub(&self) -> BoxFuture<SuspendedHub> {
        Box::pin(async { Err(BackendError(SUSPENDED_EXPIRED.into())) })
    }
    fn close_suspended(&self) {}
    fn safety_hub(&self) -> BoxFuture<SuspendedHub> {
        Box::pin(async { Err(BackendError(String::new())) })
    }
    fn request_review(&self, _violation: u64, _signal: Option<u8>, _note: String) -> BoxFuture<()> {
        Box::pin(async { Err(BackendError(String::new())) })
    }
    fn request_stream(&self, _channel: Id, _target: Id, _application_id: Option<String>, _party: Option<String>, _session: Option<String>) -> BoxFuture<()> {
        Box::pin(async { Err(BackendError(String::new())) })
    }
    fn request_suspended_review(&self, _violation: u64, _signal: Option<u8>, _note: String) -> BoxFuture<()> {
        Box::pin(async { Err(BackendError(String::new())) })
    }
    fn shutdown(&self) {}
    fn notify_prefs(&self) -> Option<std::sync::Arc<crate::types::notify_prefs::NotifyPrefs>> {
        None
    }
    fn is_media_channel(&self, _channel: Id) -> bool {
        false
    }
    fn activity_feed_enabled(&self, _guild: Id) -> bool {
        true
    }
    fn request_feed_members(&self, _guild: Id, _users: Vec<Id>) {}
    fn roles_can_view(&self, _channel: Id, _roles: &[Id]) -> bool {
        true
    }
    fn member_can_view(&self, _channel: Id, _user: Id) -> bool {
        true
    }
    fn member_permissions(&self, _channel: Id, _user: Id) -> Option<u64> {
        None
    }
    fn member_timed_out(&self, _guild: Id, _user: Id) -> bool {
        false
    }
    fn member_timeout_until(&self, _guild: Id, _user: Id) -> Option<String> {
        None
    }
    fn premium_group_member(&self) -> bool {
        false
    }
    fn premium_with_group(&self) -> bool {
        false
    }
    fn premium_tier2(&self) -> bool {
        false
    }
    fn load_settings(&self) -> BoxFuture<crate::types::synced::SyncedSettings> {
        Box::pin(async { Ok(Default::default()) })
    }
    fn save_settings(&self, patch: crate::types::synced::SettingsPatch) -> BoxFuture<crate::types::synced::SyncedSettings> {
        Box::pin(async move {
            let mut s = crate::types::synced::SyncedSettings::default();
            s.apply(&patch);
            Ok(s)
        })
    }
    fn logout(&self) -> BoxFuture<()> {
        Box::pin(async { Ok(()) })
    }
    fn suspend(&self) -> BoxFuture<()> {
        Box::pin(async { Ok(()) })
    }
    fn resume(&self) -> Option<BoxFuture<ReadyData>> {
        self.restore_session()
    }
    fn saved_accounts(&self) -> Vec<phoenix_model::saved_accounts::SavedAccount> {
        phoenix_model::saved_accounts::load()
    }
    fn switch_account(&self, _id: u64) -> BoxFuture<ReadyData> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.offline").to_string())) })
    }
    fn forget_account(&self, _id: u64) -> BoxFuture<()> {
        Box::pin(async { Ok(()) })
    }
    fn nav(&self, _req: crate::types::home::NavRequest) -> BoxFuture<crate::types::home::NavReply> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.offline").to_string())) })
    }
    fn subscribe_member_ranges(&self, _guild: Id, _channel: Id, _ranges: Vec<[u32; 2]>) -> BoxFuture<()> {
        Box::pin(async { Ok(()) })
    }
    fn thread_members(&self, _thread: Id) -> BoxFuture<Vec<phoenix_model::Member>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn set_activity(&self, _foregrounded: bool, _rtc_connected: bool) {}
    fn set_chat_at_bottom(&self, _at_bottom: bool) {}
    fn set_members_shown(&self, _shown: bool) {}
    fn user_profile(&self, _user: Id, _guild: Option<Id>) -> BoxFuture<crate::types::presence::Profile> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.profiles_unavailable").to_string())) })
    }
    fn user_profile_without_note(&self, user: Id, guild: Option<Id>) -> BoxFuture<crate::types::presence::Profile> {
        self.user_profile(user, guild)
    }
    fn guild_profile(&self, _guild: Id) -> BoxFuture<crate::types::guide::GuildProfile> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.profiles_unavailable").to_string())) })
    }
    fn join_guild(&self, guild: Id) -> BoxFuture<()> {
        let err = phoenix_api::rest::guard::GuardedWrite::join_guild(guild.0).refusal().to_string();
        Box::pin(async move { Err(BackendError(err)) })
    }
    fn set_note(&self, _user: Id, _note: String) -> BoxFuture<()> {
        Box::pin(async { Ok(()) })
    }
    fn update_profile(&self, _guild: Option<Id>, _patch: crate::types::profile_editor::ProfilePatch) -> BoxFuture<()> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.profile_edit_unavailable").to_string())) })
    }
    fn profile_widgets(&self, _user: Id) -> BoxFuture<Vec<crate::types::profile_widgets::AppWidget>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn wishlist(&self, _user: Id) -> BoxFuture<Vec<crate::types::wishlist::WishItem>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn game_widgets(&self, _user: Id) -> BoxFuture<Vec<crate::types::profile_games::GameWidget>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn wishlist_acked(&self, _user: Id) -> BoxFuture<Option<i64>> {
        Box::pin(async { Ok(None) })
    }
    fn games(&self, _ids: Vec<u64>) -> BoxFuture<Vec<crate::types::profile_games::Game>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn games_autocomplete(&self, _query: String) -> BoxFuture<Vec<crate::types::game_mention::GameHit>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn recent_activity(&self, _user: Id) -> BoxFuture<Vec<crate::types::profile_activity::RecentGame>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn authorized_apps(&self) -> BoxFuture<Option<Vec<crate::types::authorized_apps::AuthorizedApp>>> {
        Box::pin(async { Ok(None) })
    }
    fn user_connections(&self) -> BoxFuture<Option<Vec<crate::types::connections::LinkedAccount>>> {
        Box::pin(async { Ok(None) })
    }
    fn connection_authorize(&self, _path: String) -> BoxFuture<Option<String>> {
        Box::pin(async { Ok(None) })
    }
    fn billing(&self) -> BoxFuture<Option<crate::types::billing::Billing>> {
        Box::pin(async { Ok(None) })
    }
    fn activity_test_mode(&self, _app: Id) -> BoxFuture<Option<String>> {
        Box::pin(async { Ok(None) })
    }
    fn billing_history(&self, _before: Option<String>, _limit: u32) -> BoxFuture<Option<crate::types::billing::History>> {
        Box::pin(async { Ok(None) })
    }
    fn subscriptions(&self) -> BoxFuture<Option<crate::types::subscriptions::Subs>> {
        Box::pin(async { Ok(None) })
    }
    fn deauthorize_app(&self, _token_id: u64) -> BoxFuture<()> {
        Box::pin(async { Err(BackendError("read-only backend".into())) })
    }
    fn account_standing(&self) -> BoxFuture<Option<u64>> {
        Box::pin(async { Ok(None) })
    }
    fn guild_affinities(&self) -> BoxFuture<Vec<Id>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn user_affinities(&self) -> BoxFuture<Vec<crate::types::friends::Affinity>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn guarded_write(&self, w: phoenix_api::rest::guard::GuardedWrite) -> BoxFuture<()> {
        Box::pin(async move { Err(BackendError(w.refusal().to_string())) })
    }
    fn auth_sessions(&self) -> BoxFuture<Option<Vec<crate::types::sessions::Session>>> {
        Box::pin(async { Ok(None) })
    }
    fn logout_sessions(&self, _hashes: Vec<String>) -> BoxFuture<()> {
        Box::pin(async { Err(BackendError("read-only backend".into())) })
    }
    fn owned_collectibles(&self) -> BoxFuture<Vec<crate::types::collectibles::Collectible>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn collectibles_shop(&self) -> BoxFuture<crate::types::collectibles::ShopCatalog> {
        Box::pin(async { Ok(Default::default()) })
    }
    fn shop_storefront(&self) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn shop_home(&self) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn shop_tab(&self, _tab: &'static str) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn quests(&self) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn quest_decision(&self) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn quest_home_hero(&self) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn discoverable_guilds(&self, _category: Option<u32>, _offset: u32) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn discovery_categories(&self, _locale: String) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn app_directory_collections(&self, _locale: String) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn activity_shelf(&self, _guild: Option<Id>) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn activity_launch(&self, _guild: Option<Id>, _channel: Id, _application: Id) -> BoxFuture<ActivityInstance> {
        Box::pin(async { Err(BackendError("activities unavailable".into())) })
    }
    fn activity_join(&self, _application: Id, _instance: String) -> BoxFuture<()> {
        Box::pin(async { Err(BackendError("activities unavailable".into())) })
    }
    fn activity_leave(&self, _application: Id, _location: String, _instance: String) -> BoxFuture<()> {
        Box::pin(async { Err(BackendError("activities unavailable".into())) })
    }
    fn activity_proxy_ticket(&self, _application: Id) -> BoxFuture<Option<String>> {
        Box::pin(async { Ok(None) })
    }
    fn activity_authorize(&self, _path: String, _body: serde_json::Value) -> BoxFuture<String> {
        Box::pin(async { Err(BackendError("activities unavailable".into())) })
    }
    fn activity_authenticate(&self, _access_token: String) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Err(BackendError("activities unavailable".into())) })
    }
    fn channel_summaries(&self, _channel: Id) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn orbs_balance(&self) -> BoxFuture<Option<u64>> {
        Box::pin(async { Ok(None) })
    }
    fn directory_get(&self, _path: String) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn emoji_source(&self, _emoji: Id) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn sticker_json(&self, _sticker: Id, _guild: bool) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn webauthn_credentials(&self) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::json!([])) })
    }
    fn teams(&self) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::json!([])) })
    }
    fn lurk_guild(&self, _guild: Id) -> BoxFuture<()> {
        Box::pin(async { Err(BackendError("lurking is not available".into())) })
    }
    fn collectible_product(&self, _sku: u64) -> BoxFuture<Option<crate::types::collectibles::Collectible>> {
        Box::pin(async { Ok(None) })
    }
    fn storefront_skus(&self, _skus: Vec<u64>) -> BoxFuture<Vec<phoenix_api::rest::collectibles::LookSku>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn storefront_pricing(&self, _skus: Vec<u64>) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn storefront_promotions(&self) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn sequenced_offers(&self) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn game_shops(&self) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn game_storefront(&self, _app: u64) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn shop_search(&self, _query: String) -> BoxFuture<serde_json::Value> {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }
    fn set_game(&self, _name: Option<String>) {}
    fn set_status(&self, _status: Presence, _custom: Option<String>) -> BoxFuture<()> {
        Box::pin(async { Ok(()) })
    }
    fn save_custom_status(&self, _status: Presence, _draft: Option<crate::types::status::StatusDraft>) -> BoxFuture<()> {
        Box::pin(async { Ok(()) })
    }
    fn parity(&self, _req: crate::types::commands::ParityRequest) -> BoxFuture<crate::types::commands::ParityReply> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.offline").to_string())) })
    }
    fn guild_permissions(&self, _guild: Id) -> u64 {
        0
    }
    fn channel_permissions(&self, _channel: Id) -> Option<u64> {
        None
    }
    fn overwrites_match(&self, _a: Id, _b: Id) -> Option<bool> {
        None
    }
    fn everyone_overwrite(&self, _channel: Id) -> Option<(u64, u64, u64)> {
        None
    }
    fn last_read(&self, _channel: Id) -> Option<Id> {
        None
    }
    fn unreads_all(&self, _channel: Id) -> bool {
        true
    }
    fn forum_tags(&self, _forum: Id) -> Vec<crate::types::commands::ForumTag> {
        Vec::new()
    }
    fn action(&self, _req: crate::types::actions::ActionRequest) -> BoxFuture<crate::types::actions::ActionReply> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.offline").to_string())) })
    }
    fn guild_features(&self, _guild: Id) -> Vec<String> {
        Vec::new()
    }
    fn my_membership(&self, _guild: Id) -> Option<crate::types::home::Membership> {
        None
    }
    fn channel_opted_in(&self, _channel: Id) -> Option<bool> {
        None
    }
    fn inbox_unreads(&self, _guild_order: &[Id]) -> Vec<crate::types::inbox::Entry> {
        Vec::new()
    }

    fn channel_last_message(&self, _channel: Id) -> Option<Id> {
        None
    }
    fn guild_has_application(&self, _guild: Id) -> bool {
        false
    }
    fn guild_boosts(&self, _guild: Id) -> Option<(u32, bool)> {
        None
    }
    fn guild_home_header(&self, _guild: Id) -> Option<String> {
        None
    }
    fn guild_tag(&self, _guild: Id) -> Option<(String, Option<String>)> {
        None
    }
    fn guild_incidents(&self, _guild: Id) -> Option<phoenix_api::models::IncidentsData> {
        None
    }
    fn channel_user_limit(&self, _channel: Id) -> Option<u32> {
        None
    }
    fn is_thread_joined(&self, _channel: Id) -> bool {
        false
    }
    fn thread_info(&self, _thread: Id) -> Option<phoenix_model::ThreadInfo> {
        None
    }
    fn forum_settings(&self, _forum: Id) -> Option<crate::types::commands::ForumSettings> {
        None
    }
    fn open_dm(&self, _user: Id) -> BoxFuture<Id> {
        Box::pin(async { Err(BackendError(phoenix_i18n::t!("backend.dm_unavailable").to_string())) })
    }
    fn soundboard_default_sounds(&self) -> BoxFuture<Vec<phoenix_model::SoundboardSound>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn request_soundboard_sounds(&self, _guilds: Vec<Id>) {}
    fn top_soundboard_sounds(&self, _guild: Id) -> BoxFuture<Vec<Id>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn voice_regions(&self) -> BoxFuture<Vec<(gpui::SharedString, gpui::SharedString)>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn user_experiments(&self) -> BoxFuture<Vec<(u32, i64)>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn send_soundboard_sound(&self, _channel: Id, _sound: phoenix_model::SoundboardSound) -> BoxFuture<()> {
        Box::pin(async { Err(BackendError("soundboard unavailable".into())) })
    }
    fn play_entrance_sound(&self, _channel: Id) -> BoxFuture<()> {
        Box::pin(async { Ok(()) })
    }

    fn upload_stream_preview(&self, _stream_key: String, _thumbnail: String) -> BoxFuture<()> {
        Box::pin(async { Err(BackendError("stream previews unavailable".into())) })
    }
    fn stream_preview(&self, _stream_key: String) -> BoxFuture<Option<String>> {
        Box::pin(async { Ok(None) })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActivityInstance {
    pub location: String,
    pub application: Id,
    pub activity: phoenix_model::guild_live::Activity,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AttachmentPatch {
    pub id: Id,
    pub description: Option<String>,
    pub spoiler: Option<bool>,
}

pub fn attachment_patch_body(list: &[AttachmentPatch]) -> serde_json::Value {
    serde_json::Value::Array(
        list.iter()
            .map(|p| {
                let mut o = serde_json::Map::new();
                o.insert("id".into(), serde_json::Value::String(p.id.0.to_string()));
                if let Some(d) = &p.description {
                    o.insert("description".into(), serde_json::Value::String(d.clone()));
                }
                if let Some(s) = p.spoiler {
                    o.insert("is_spoiler".into(), serde_json::Value::Bool(s));
                }
                serde_json::Value::Object(o)
            })
            .collect(),
    )
}

#[cfg(test)]
mod error_tests {
    use super::BackendError;

    #[test]
    fn offline_errors_are_told_apart() {
        let e = BackendError::offline("transport: dns error");
        assert!(e.is_offline());
        assert_eq!(e.user_message(), "transport: dns error");
        assert!(!e.is_rejected() && e.account_status().is_none());
        assert!(!BackendError("Invalid token.".into()).is_offline());
        assert!(!BackendError::rejected("nope").is_offline());
        assert_eq!(BackendError::rejected("nope").user_message(), "nope");
        assert_eq!(BackendError::rate_limited("slow down").user_message(), "slow down");
    }
}
