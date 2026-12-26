pub mod accept_invite;
pub mod add_account;
pub mod account_edit;
pub mod activity_consent;
pub mod accounts;
pub mod app_install;
#[cfg(test)]
mod app_install_tests;
pub mod burst_upsell;
pub mod active_threads;
pub use phoenix_modals_ui::channel_overview;
pub use phoenix_modals_ui::channel_perms;
pub use phoenix_modals_ui::channel_perms_data;
pub mod channel_settings;
pub use phoenix_modals_ui::create_channel;
pub mod create_event;
pub use phoenix_modals_ui::countries;
pub mod custom_status;
pub mod follow;
pub mod forward;
pub mod friend_requests;
pub mod gdm;
pub mod gdm_cleanup;
pub mod gift_nitro;
pub mod go_live;
pub mod ignore;
pub mod guild_notify;
pub mod guild_tag;
pub mod leave_link;
pub mod member;
pub mod nickname;
pub mod poll_create;
pub use phoenix_modals_ui::fields::{clamp_insert, field_label};
pub use phoenix_modals_ui::privacy;
pub mod reactions;
pub mod report;
pub mod report_raid;
pub use phoenix_modals_ui::server_settings;
#[cfg(test)]
mod server_settings_tests;
#[cfg(test)]
mod channel_settings_tests;
pub use phoenix_modals_ui::settings_form;
pub mod settings_layout {
    pub use phoenix_modals_ui::settings_layout::*;

    pub type Act = phoenix_modals_ui::settings_layout::Act<crate::app::PhoenixApp>;
    pub type Pick = phoenix_modals_ui::settings_layout::Pick<crate::app::PhoenixApp>;
}
pub mod stream_feedback {
    pub use phoenix_modals_ui::stream_feedback::*;

    pub fn open() {
        open_state(State::default());
    }

    pub fn open_state(s: State) {
        super::simple(s, |_, s, cx| render(s, cx)).exposed().open(None);
    }
}
pub mod update;
pub mod voice_pick;
pub mod voice_status;
pub use phoenix_modals_ui::webhooks;

use gpui::{AnyElement, Context, IntoElement, SharedString, Window, prelude::*};
use gpui_component::input::InputState;

pub use phoenix_modals_ui::card::{area_box, card, card_bare, card_max, card_rich, card_with, close_action, input_box, strong_ranges};

use crate::{
    actions::{close_modal, with_modal},
    app::PhoenixApp,
    model::Id,
};

pub use phoenix_modals_ui::form::{Field, label, values};

pub type Submit = phoenix_modals_ui::form::Submit<PhoenixApp>;
pub type Form = phoenix_modals_ui::form::Form<PhoenixApp>;

pub fn simple<S: 'static, R: Fn(&PhoenixApp, &S, &mut Context<PhoenixApp>) -> AnyElement + 'static>(state: S, render: R) -> phoenix_modals_ui::view::Simple<PhoenixApp, S, R> {
    phoenix_modals_ui::view::Simple::new(state, render)
}

impl phoenix_modals_ui::form::FormHost for PhoenixApp {
    fn with_form(f: &mut dyn FnMut(&mut Form)) {
        with_modal(|m| {
            if let Some(Modal::Form(s)) = m {
                f(s);
            }
        });
    }

    fn take_form() -> Option<Form> {
        with_modal(|m| match m.take() {
            Some(Modal::Form(f)) => Some(f),
            other => {
                *m = other;
                None
            }
        })
    }

    fn open_form(form: Form, window: Option<&mut Window>) {
        crate::actions::open_modal(Modal::Form(form), window);
    }
}

impl phoenix_modals_ui::view::ViewHost for PhoenixApp {
    fn open_view(view: Box<dyn phoenix_modals_ui::view::ModalView<Self>>, window: Option<&mut Window>) {
        crate::actions::open_modal(Modal::View(view), window);
    }
}

pub enum Modal {
    Form(Form),
    View(Box<dyn phoenix_modals_ui::view::ModalView<PhoenixApp>>),
    Forward(forward::Forward),
    Reactions(reactions::Reactions),
    Report(report::Report),
    CameraPreview,
    DeviceSuggest(crate::ui::device_suggest::Suggest),
    ServerSettings(Box<server_settings::State>),
    CreateChannel(create_channel::State),
    ChannelSettings(Box<channel_settings::State>),
    Privacy(privacy::Privacy),
    GuildNotify(guild_notify::State),
    CreatePoll(poll_create::State),
    GoLive(go_live::State),
    LeaveLink(leave_link::State),
    AcceptInvite(Box<accept_invite::State>),
    Follow(follow::State),
    EditGroup(gdm::EditGroup),
    GroupInvites(gdm::Invites),
    FolderSettings(gdm::Folder),
    Schedule(crate::ui::chat::scheduled::Picker),
    Nickname(nickname::Nickname),
    CreateEvent(Box<create_event::State>),
    FavThreads(crate::ui::favorites::ThreadSettings),
    AddAccount,
    Ignore(crate::model::Id),
    GdmCleanup(gdm_cleanup::Cleanup),
    CustomStatus(custom_status::CustomStatus),
    SpamRequests,
    Update,
    ShopPurchase(Box<phoenix_shop_ui::buy::State>),
    BurstUpsell,
    VoiceStatus(voice_status::State),
    VoicePick(voice_pick::VoicePick),
    VoiceSwitch(voice_pick::VoiceSwitch),
}

fn visit_state(f: &mut dyn FnMut(&mut dyn std::any::Any) -> bool) {
    with_modal(|m| match m {
        Some(Modal::View(v)) => {
            if let Some(s) = v.state() {
                f(s);
            }
        }
        Some(Modal::Privacy(p)) => {
            f(p);
        }
        Some(Modal::CreateChannel(s)) => {
            f(s);
        }
        Some(Modal::CreateEvent(s)) => {
            f(s.as_mut());
        }
        Some(Modal::GuildNotify(s)) => {
            f(s);
        }
        Some(Modal::CreatePoll(s)) => {
            f(s);
        }
        Some(Modal::VoiceSwitch(s)) => {
            f(s);
        }
        Some(Modal::EditGroup(s)) => {
            f(s);
        }
        Some(Modal::FolderSettings(s)) => {
            f(s);
        }
        Some(Modal::ChannelSettings(cs)) => {
            if let Some(s) = cs.security.as_mut()
                && f(s)
            {
                return;
            }
            f(cs.as_mut());
        }
        Some(Modal::ServerSettings(ss)) => {
            if let Some(s) = ss.security.as_mut()
                && f(s)
            {
                return;
            }
            f(ss.as_mut());
        }
        _ => {}
    });
}

pub fn prepare(window: &mut Window, cx: &mut Context<PhoenixApp>) {
    phoenix_modals_ui::slot::install(visit_state);
    phoenix_modals_ui::server_settings::hooks::install(&SERVER_SETTINGS_HOOKS);
    crate::ui::server_pages::prepare(window, cx);
    with_modal(|m| {
        if let Some(Modal::ChannelSettings(s)) = m {
            channel_settings::prepare_area(s, window, cx);
        } else if let Some(Modal::CreatePoll(s)) = m {
            poll_create::prepare(s, window, cx);
        } else if let Some(Modal::Nickname(s)) = m {
            nickname::prepare(s, window, cx);
        } else if let Some(Modal::CreateEvent(s)) = m {
            create_event::prepare(s, window, cx);
        } else if let Some(Modal::VoiceStatus(s)) = m {
            voice_status::prepare(s, window, cx);
        }
    });
    with_modal(|m| match m {
        Some(Modal::Form(f)) => phoenix_modals_ui::form::prepare(f, window, cx),
        Some(Modal::View(v)) => v.prepare(window, cx),
        _ => {}
    });
    with_modal(|m| {
        if let Some(Modal::ServerSettings(s)) = m {
            server_settings::prepare(s.as_mut(), window, cx);
        }
    });
    let vp = window.viewport_size();
    let mut mk = |placeholder: SharedString, initial: &str, focus: bool| {
        let i = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        if !initial.is_empty() {
            let v = initial.to_owned();
            i.update(cx, |s, cx| s.set_value(v, window, cx));
        }
        if focus {
            i.update(cx, |s, cx| s.focus(window, cx));
        }
        i
    };
    with_modal(|m| match m {
        Some(Modal::Forward(f)) => {
            if f.search.is_none() {
                let ph = if f.favorites { crate::t!("fav.add_search") } else { crate::t!("fwd.search") };
                f.search = Some(mk(ph, "", true));
            }
            if f.comment.is_none() && !f.favorites {
                f.comment = Some(mk(crate::t!("fwd.comment"), "", false));
            }
        }
        Some(Modal::CreateChannel(s)) => create_channel::prepare(s, &mut mk),
        Some(Modal::ChannelSettings(s)) => channel_settings::prepare(s, &mut mk),
        Some(Modal::Report(r)) => r.viewport = Some(vp),
        Some(m @ (Modal::EditGroup(_) | Modal::FolderSettings(_))) => gdm::prepare(m, &mut mk),
        Some(Modal::GoLive(g)) => g.viewport = Some(vp),
        Some(Modal::CustomStatus(s)) => custom_status::prepare(s, &mut mk),
        Some(Modal::GuildNotify(s)) => guild_notify::prepare(s, &mut mk),
        Some(Modal::VoicePick(p)) if p.search.is_none() => {
            p.search = Some(mk(crate::t!("kb.search_channel"), "", true));
        }
        _ => {}
    });
}

pub fn render(app: &PhoenixApp, cx: &mut Context<PhoenixApp>) -> Option<AnyElement> {
    poll_create::restore_if_dismissed();
    if with_modal(|m| matches!(m, Some(Modal::CameraPreview)))
        && let Some(f) = crate::voice::call::take_video_test_failure()
    {
        crate::ui::voice_panel::media_failure_modal(&f, false);
    }
    if with_modal(|m| matches!(m, Some(Modal::SpamRequests))) && friend_requests::other_requests(&app.nav.relationships).is_empty() {
        close_modal();
    }
    with_modal(|m| {
        Some(match m.as_ref()? {
            Modal::Form(f) => phoenix_modals_ui::form::render(f, cx),
            Modal::View(v) => v.render(app, cx),
            Modal::Forward(f) => forward::render(app, f, cx),
            Modal::Reactions(r) => reactions::render(app, r, cx),
            Modal::Report(r) => report::render(app, r, cx),
            Modal::CameraPreview => crate::ui::camera_preview::render(app, cx),
            Modal::DeviceSuggest(s) => crate::ui::device_suggest::render(s, cx),
            Modal::ServerSettings(s) => server_settings::render(app, s.as_ref(), cx),
            Modal::CreateChannel(s) => create_channel::render(app, s, cx),
            Modal::ChannelSettings(s) => channel_settings::render(app, s, cx),
            Modal::Privacy(p) => privacy::render_privacy(app, p, cx),
            Modal::GuildNotify(s) => guild_notify::render(app, s, cx),
            Modal::CreatePoll(s) => poll_create::render(s, cx),
            Modal::GoLive(s) => go_live::render(app, s, cx),
            Modal::LeaveLink(s) => leave_link::render(s, cx),
            Modal::AcceptInvite(s) => accept_invite::render(app, s, cx),
            Modal::Follow(s) => follow::render(app, s, cx),
            Modal::EditGroup(g) => gdm::render_edit_group(g, cx),
            Modal::GroupInvites(s) => gdm::render_invites(s, cx),
            Modal::FolderSettings(f) => gdm::render_folder(f, cx),
            Modal::Schedule(p) => crate::ui::chat::scheduled::render(p, cx),
            Modal::Nickname(s) => nickname::render(s, cx),
            Modal::CreateEvent(s) => create_event::render(app, s, cx),
            Modal::FavThreads(s) => crate::ui::favorites::render_thread_settings(s, cx),
            Modal::AddAccount => return None,
            Modal::Ignore(u) => ignore::render(app, *u, cx),
            Modal::GdmCleanup(s) => gdm_cleanup::render(app, s, cx),
            Modal::CustomStatus(s) => custom_status::render(app, s, cx),
            Modal::SpamRequests => friend_requests::render_spam(app, cx),
            Modal::Update => update::render(cx),
            Modal::ShopPurchase(s) => phoenix_shop_ui::buy::render(app, s, cx),
            Modal::BurstUpsell => burst_upsell::render(cx),
            Modal::VoiceStatus(s) => voice_status::render(s, cx),
            Modal::VoicePick(p) => voice_pick::render_pick(app, p, cx),
            Modal::VoiceSwitch(s) => voice_pick::render_switch(app, s, cx),
        })
    })
}

static SERVER_SETTINGS_HOOKS: phoenix_modals_ui::server_settings::hooks::Hooks = phoenix_modals_ui::server_settings::hooks::Hooks {
    user_menu: crate::ui::user_menu::open,
    close_modal: crate::actions::close_modal,
    open_app_directory: || crate::ui::discovery::open(crate::ui::discovery::Tab::Apps),
    open_dm_spam: |g| crate::ui::server_pages::set_sub(g, crate::ui::server_pages::safety::SECTION, crate::ui::server_pages::Sub::DmSpam),
    role_menu: |guild, role, pos, w| crate::ui::extra_menus::open(crate::ui::extra_menus::Target::Role { guild, role }, pos, w),
    boost_layer: crate::ui::boost_layer::open,
    open_sticker: crate::ui::server_pages::expr_upload::open_sticker,
    open_sound: crate::ui::server_pages::expr_upload::open_sound,
    cached: crate::ui::server_pages::cached,
    mention_content: crate::ui::chat::rich_input::content,
    render_token: crate::ui::chat::rich_input::render_token,
    discovery_card: |c, w, h| {
        let card = crate::ui::discovery::StaticCard {
            guild: crate::ui::discovery::DiscoverableGuild {
                id: c.id,
                name: c.name.clone(),
                description: c.description.clone(),
                icon: c.icon.clone(),
                banner: c.banner.clone(),
                online: c.online.unwrap_or(0),
                members: c.members.unwrap_or(0),
                verified: c.verified,
                partnered: c.partnered,
            },
            online: c.online,
            members: c.members,
            local_splash: c.local_splash.clone(),
        };
        crate::ui::discovery::static_card(&card, w, h).into_any_element()
    },
    group_digits: crate::ui::discovery::group_digits,
    name_text: |t, size, stops| crate::fonts::name_text_with(t, None, size, stops),
    icon_palette: crate::ui::avatar_color::icon_palette,
    ensure_palette: crate::ui::avatar_color::ensure_palette,
    embed_anchor_probe: || crate::ui::pickers::embed_anchor_probe().into_any_element(),
    picker_w: crate::ui::pickers::PICKER_W,
    picker_h_no_tabs: crate::ui::pickers::PICKER_H_NO_TABS,
    static_card_h: crate::ui::discovery::STATIC_CARD_H,
};

impl phoenix_modals_ui::host::ModalsHost for PhoenixApp {
    fn roles(&self, guild: Id) -> Option<&[crate::model::Role]> {
        self.roles.get(&guild).map(Vec::as_slice)
    }

    fn members(&self, guild: Id) -> Option<&[crate::model::Member]> {
        self.members.get(&guild).map(Vec::as_slice)
    }

    fn guild_channels(&self, guild: Id) -> Option<&[Id]> {
        self.guild_channels.get(&guild).map(Vec::as_slice)
    }

    fn parity_toast(&mut self, msg: impl Into<SharedString>, cx: &mut Context<Self>) {
        PhoenixApp::parity_toast(self, msg, cx);
    }

    fn apply_channel_overview(&mut self, channel: Id, name: &str, topic: &str) {
        PhoenixApp::apply_channel_overview(self, channel, name, topic);
    }

    fn delete_channel(&mut self, channel: Id, cx: &mut Context<Self>) {
        PhoenixApp::delete_channel(self, channel, cx);
    }

    fn security_state(&self, guild: Id) -> privacy::Security {
        PhoenixApp::security_state(self, guild)
    }

    fn server_fetch(&self, guild: Id, call: phoenix_api::rest::guild_server::ServerCall, cx: &mut Context<Self>) -> Option<serde_json::Value> {
        crate::ui::server_pages::fetch(self, guild, call, cx)
    }

    fn server_page(&self, guild: Id, key: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        crate::ui::server_pages::content(self, guild, key, cx)
    }

    fn server_page_notice(&self, guild: Id, key: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        crate::ui::server_pages::notice(self, guild, key, cx)
    }

    fn server_page_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        crate::ui::server_pages::modal(self, cx)
    }

    fn markdown_md(&self, text: &str) -> AnyElement {
        crate::ui::components::markdown_md(self, text)
    }

    fn mention_resolver(&self) -> Box<dyn crate::markdown::MentionResolver + '_> {
        Box::new(self.resolver())
    }

    fn all_roles(&self) -> Vec<&crate::model::Role> {
        self.roles.values().flatten().collect()
    }

    fn view_as(&mut self, guild: Id, role: Id, cx: &mut Context<Self>) {
        crate::ui::view_as::start(self, guild, role, cx);
    }

    fn open_role_icon_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::ui::pickers::open(self, crate::ui::pickers::Tab::Emoji, crate::ui::pickers::EmojiTarget::RoleIcon, window, cx);
    }

    fn blocked_write(&mut self, write: crate::actions::guard::GuardedWrite, cx: &mut Context<Self>) {
        PhoenixApp::blocked_write(self, write, cx);
    }

    fn take_create_channel(&mut self) -> Option<create_channel::State> {
        with_modal(|m| match m.take() {
            Some(Modal::CreateChannel(s)) => Some(s),
            other => {
                *m = other;
                None
            }
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn create_channel(&mut self, guild: Id, parent: Option<Id>, kind: crate::model::ChannelKind, name: String, private: bool, members: Vec<(Id, u8)>, cx: &mut Context<Self>) {
        PhoenixApp::create_channel(self, guild, parent, kind, name, private, members, cx);
    }

    fn save_nickname(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::save_nickname(self, cx);
    }

    fn open_profile_settings(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::open_profile_settings(self, cx);
    }

    fn set_keybind_channel(&mut self, keybind: u64, channel: Id, cx: &mut Context<Self>) {
        crate::keybinds::edit(self, keybind, |b| b.channel = Some(channel.0), cx);
    }

    fn enter_voice_channel(&mut self, channel: Id, cx: &mut Context<Self>) {
        PhoenixApp::enter_voice_channel(self, channel, cx);
    }

    fn channel_kind_icon(kind: crate::model::ChannelKind) -> phoenix_ui_kit::icon::Icon {
        crate::ui::sidebar::channel_icon(kind)
    }

    fn group_avatar(&self, channel: Id, size: f32, ring: gpui::Hsla) -> AnyElement {
        crate::ui::group_dm::group_avatar(self, channel, size, ring)
    }

    fn open_emoji_field(&mut self, field: phoenix_modals_ui::host::Field, window: &mut Window, cx: &mut Context<Self>) {
        crate::ui::pickers::open(self, crate::ui::pickers::Tab::Emoji, crate::ui::pickers::EmojiTarget::Field(field), window, cx);
    }
}
