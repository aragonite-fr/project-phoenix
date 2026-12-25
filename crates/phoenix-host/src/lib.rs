use std::{borrow::Cow, sync::Arc};

use gpui::{AnyElement, App, ClickEvent, Context, Div, ElementId, Pixels, Point, SharedString, Window};
use phoenix_backend::{
    reducers::channel_order::Dest,
    role_gradient::RoleGradient,
    types::{
        actions::ActionRequest,
        presence::{Activity, Profile},
        synced::SettingsPatch,
    },
};
use phoenix_model::{Channel, ChannelKind, Id, Message, Presence, User};

mod shared;
pub use shared::SharedHost;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Nav {
    Home,
    Guild(Id),
    Channel(Id),
    DirectMessage(Id),
    Profile(Id),
    ProfileSettings,
}

pub type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub trait AppHost: phoenix_backend::state::Slices + Sized + 'static {
    type Backend: ?Sized + phoenix_backend::backend::Backend + Send + Sync + 'static;
    type Prefs: 'static;
    type Settings: 'static;
    type Modal: 'static;
    type Chat: 'static;
    type Inbox: 'static;

    fn backend(&self) -> &Arc<Self::Backend>;

    fn presence_of(&self, user: Id) -> Presence;
    fn selected_guild(&self) -> Option<Id> {
        self.sel().guild
    }
    fn selected_channel(&self) -> Option<Id> {
        self.sel().channel
    }

    fn chat(&self) -> &Self::Chat;
    fn member_user(&self, guild: Option<Id>, user: Id) -> Option<Cow<'_, User>>;
    fn member_nick_in(&self, guild: Option<Id>, user: Id) -> Option<SharedString>;
    fn member_nick(&self, user: Id) -> Option<SharedString> {
        self.member_nick_in(self.selected_guild(), user)
    }
    fn author_role_style(&self, user: Id) -> (Option<u32>, Option<RoleGradient>);
    fn author_role_dot(&self, user: Id) -> Option<(u32, Option<RoleGradient>)>;

    fn prefs(&self) -> &Self::Prefs;
    fn prefs_mut(&mut self) -> &mut Self::Prefs;
    fn settings(&self) -> Option<&Self::Settings>;
    fn settings_mut(&mut self) -> Option<&mut Self::Settings>;

    fn navigate(&mut self, to: Nav, cx: &mut Context<Self>);
    fn toast(&mut self, msg: SharedString, cx: &mut Context<Self>);

    fn has_permission(&self, guild: Option<Id>, bit: u64) -> bool {
        use phoenix_backend::{backend::Backend, perms::has_perm};
        guild.is_some_and(|g| has_perm(<Self::Backend as Backend>::guild_permissions(&**self.backend(), g), bit))
    }

    fn action_toast(&mut self, req: ActionRequest, ok: Option<SharedString>, cx: &mut Context<Self>);
    fn close_modal(&mut self, cx: &mut Context<Self>);
    fn open_modal(&mut self, modal: Self::Modal, window: Option<&mut Window>, cx: &mut Context<Self>);

    fn start_edit(&mut self, msg: Id, window: &mut Window, cx: &mut Context<Self>);
    fn delete_message(&mut self, msg: Id, cx: &mut Context<Self>);
    fn copy_message_text(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn copy_message_link(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn open_forward(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn open_thread_form(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn remind_message(&mut self, channel: Id, msg: Id, due_unix: u64, cx: &mut Context<Self>);
    fn report_message(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn report_spam_request(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);

    fn toggle_channel_pin(&mut self, channel: Id, cx: &mut Context<Self>);
    fn move_channel(&mut self, guild: Id, channel: Id, dest: Dest, cx: &mut Context<Self>);
    fn move_category(&mut self, guild: Id, category: Id, last: bool, cx: &mut Context<Self>);
    fn open_server_settings(&mut self, guild: Id, section: usize, cx: &mut Context<Self>);
    fn open_server_profile(&mut self, guild: Id, cx: &mut Context<Self>);
    fn open_voice_chat(&mut self, channel: Id, cx: &mut Context<Self>);
    fn open_call_ui(&mut self, user: Id, cx: &mut Context<Self>);
    fn toggle_ignore(&mut self, user: Id, cx: &mut Context<Self>);
    fn report_user(&mut self, user: Id, guild: Option<Id>, cx: &mut Context<Self>);
    fn open_nitro_home(&mut self, cx: &mut Context<Self>);
    fn open_nitro_settings(&mut self, cx: &mut Context<Self>);
    fn open_subscriptions_settings(&mut self, cx: &mut Context<Self>);
    fn open_gift_nitro(&mut self, recipient: Option<Id>, cx: &mut Context<Self>);
    fn connect_account(&mut self, kind: &str, cx: &mut Context<Self>);
    fn preview_sound(&self, name: &str);
    fn local_prefs_changed(&mut self, cx: &mut Context<Self>);
    fn voice_channel(&self) -> Option<Id> {
        self.vc().voice_channel
    }
    fn voice(&self) -> &phoenix_backend::types::voice::VoiceUi;
    fn own_stream_pending(&self) -> bool;
    fn join_voice(&mut self, channel: Option<Id>, cx: &mut Context<Self>);
    fn open_create_event(&mut self, guild: Id, cx: &mut Context<Self>);
    fn open_edit_event(&mut self, guild: Id, event: &phoenix_backend::types::events::GuildEvent, cx: &mut Context<Self>);
    fn inline_markdown(&self, src: &str, base: gpui::Hsla, weight: gpui::FontWeight, font_px: f32, custom: bool) -> gpui::AnyElement;

    fn save_settings(&mut self, patch: SettingsPatch, cx: &mut Context<Self>);

    fn profile(&self, user: Id) -> Option<&Profile>;
    fn profile_mut(&mut self, user: Id) -> Option<&mut Profile>;
    fn open_profile_modal_at(&mut self, user: Id, tab: u8, cx: &mut Context<Self>);

    fn self_presence(&self) -> Presence;
    fn custom_status(&self) -> Option<&SharedString>;
    fn activities(&self, user: Id) -> Option<&[Activity]>;
    fn self_avatar(&self, size: f32, deco_key: u64) -> AnyElement;
    fn styled_user_name(&self, user: Id, font_px: f32) -> AnyElement;
    fn self_sub_text(&self) -> Option<AnyElement>;
    fn status_text(&self, text: SharedString, font_px: f32) -> AnyElement;
    fn account_nameplate(&self, h: f32) -> Option<AnyElement>;
    fn self_audio_controls(&self, cx: &mut Context<Self>) -> AnyElement;
    fn toggle_status_picker(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn avatar_hover_guard(&self, key: u64) -> AnyElement;
    fn set_avatar_hover(key: u64, on: bool, cx: &mut App) -> bool;
    fn avatar_hover_key(kind: u8, id: u64) -> u64;
    fn hover_roll(&self, key: u64, line: f32, rest: AnyElement, hovered: AnyElement) -> Div;
    fn stream_key(&self, owner: Id) -> Option<String>;
    fn call_view_active(&self) -> bool;
    fn call_popout_open(&self) -> bool;
    fn user_video_disabled(&self, user: Id) -> bool;
    fn call_mic_muted(&self) -> bool {
        self.vc().mic_muted || self.vc().deafened
    }
    fn call_self_video(&self) -> bool;
    fn toggle_call_mic(&mut self, cx: &mut Context<Self>);
    fn set_call_camera(&mut self, on: bool, cx: &mut Context<Self>);
    fn toggle_call_audio_menu(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>);
    fn call_audio_menu_open(&self) -> bool;
    fn toggle_call_camera_menu(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>);
    fn call_camera_menu_open(&self) -> bool;
    fn call_stream_live(&self) -> bool;
    fn toggle_go_live(&mut self, cx: &mut Context<Self>);
    fn call_tray_open(&self, more: bool) -> bool;
    fn toggle_call_tray(&mut self, more: bool, cx: &mut Context<Self>);
    fn call_tray_probe(&self, more: bool) -> AnyElement;
    fn open_call_activities(&mut self, cx: &mut Context<Self>);
    fn call_soundboard_button(&self, cx: &mut Context<Self>) -> AnyElement;
    fn call_volume_control(&self, user: Id, stream: bool, cx: &mut Context<Self>) -> AnyElement;
    fn open_call_popout(&mut self, cx: &mut Context<Self>);
    fn invite_to_voice(&mut self, cx: &mut Context<Self>);
    fn call_hangup_disconnects(&self) -> bool;
    fn call_hangup_icon(&self) -> SharedString;
    fn call_hangup_label(&self) -> SharedString;
    fn run_call_hangup(&mut self, cx: &mut Context<Self>);
    fn watch_call_stream(&mut self, key: String, _cx: &mut Context<Self>) {
        drop(phoenix_backend::backend::Backend::voice_control(&**self.backend(), phoenix_backend::types::voice::VoiceControl::WatchStream(key)));
    }
    fn toggle_call_stream_mute(&mut self, owner: Id);
    fn open_call_tile_menu(user: Id, guild: Option<Id>, pos: Point<Pixels>, window: &mut Window);
    fn call_tile_menu_open() -> bool;
    fn channel_guild(&self, channel: Id) -> Option<Id>;
    fn find_channel(&self, channel: Id) -> Option<&Channel>;
    fn guild_nick(&self, guild: Option<Id>, user: Id) -> Option<SharedString>;
    fn author_role_style_in(&self, guild: Option<Id>, user: Id) -> (Option<u32>, Option<RoleGradient>);
    fn dm_label(&self, channel: Id) -> SharedString;
    fn channel_kind_svg(&self, kind: ChannelKind) -> SharedString;
    fn format_timestamp_full(&self, ts: i64) -> SharedString;
    fn jump_to_message(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn focus_chat_composer(&self, window: &mut Window, cx: &mut Context<Self>);
    fn message_extras(&self, msg: &Message, cx: &mut Context<Self>) -> Vec<AnyElement>;
    fn markdown_highlighted(&self, text: &str, msg: Id, query: &str, cx: &mut Context<Self>) -> AnyElement;
    fn role_name_label(&self, shown: SharedString, user: Option<&User>, size: f32, in_guild: bool, gradient: Option<RoleGradient>) -> AnyElement;
    fn author_badges(&self, guild: Option<Id>, user: Id, author: Option<&User>) -> Vec<AnyElement>;
    fn avatar_deco(&self, user: Option<&User>, size: f32) -> Option<AnyElement>;
    fn reply_placeholder(&self, msg: &Message, preview_empty: bool) -> (Option<&'static str>, Option<AnyElement>);
    fn open_user_click(&self, user: Id, channel: Id, cx: &mut Context<Self>) -> ClickHandler;
    fn open_search_result_menu(&mut self, msg: &Message, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>);
    fn adopt_search_threads(&mut self, page: &phoenix_backend::types::search::SearchPage, cx: &mut Context<Self>);
    fn open_search_filters(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn search_filters_modal(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement>;

    fn inbox(&self) -> &Self::Inbox;
    fn inbox_mut(&mut self) -> &mut Self::Inbox;
    fn jump_from_inbox(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn channel_glyph(&self, channel: Id) -> &'static str;
    fn unread_badge(&self, count: u32) -> AnyElement;
    fn system_message(&self, msg: &Message, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn message_body(&self, msg: &Message, cx: &mut Context<Self>) -> Vec<AnyElement>;
    fn author_role_dot_in(&self, guild: Option<Id>, user: Id) -> Option<(u32, Option<RoleGradient>)>;
    fn role_dot(&self, id: ElementId, color: u32, gradient: Option<RoleGradient>) -> AnyElement;
    fn member_server_tag(&self, user: Id, author: Option<&User>) -> Option<AnyElement>;
    fn role_icon(&self, guild: Option<Id>, user: Id) -> Option<AnyElement>;
    fn bot_tag_chip(&self, user: Option<&User>, flush: bool) -> AnyElement;
    fn reply_server_tag(&self, tag: &(SharedString, Option<SharedString>)) -> AnyElement;
    fn reply_preview_text(&self, text: &str) -> SharedString;
    fn emoji_text_label(&self, text: SharedString, size: f32) -> AnyElement;
}
