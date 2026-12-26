use phoenix_chat_ui::history::HistoryHost as _;
use crate::ui::chat::state::ChatActionsHost;
pub use phoenix_desktop::escape::{quitting, reset_quitting};
use phoenix_desktop::escape::{EscapeHost, QuitHost, Step};

use gpui::{App, Context, Window};

use crate::{
    app::PhoenixApp,
    model::Id,
    ui::{self, nav_menus::Target},
};

pub fn quit_app(cx: &mut App) {
    match super::main_app() {
        Some(app) => app.update(cx, |a, cx| a.quit(cx)),
        None => cx.quit(),
    }
}

impl EscapeHost for PhoenixApp {
    fn escape(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let app = self;
        match step {
            Step::Captcha => {
                (phoenix_captcha::is_open() && {
                    phoenix_captcha::cancel();
                    window.refresh();
                    true
                }) || ui::safety_detail::escape(app, cx)
            }
            Step::JoinScreen => ui::join_flow::escape_screen(cx),
            Step::Fullscreen => ui::chat::video_player::exit_fullscreen(window, cx),
            Step::Viewer => crate::media::close_viewer(cx),
            Step::VoiceMessage => ui::chat::voice_message::close_modal(cx),
            Step::ConfirmPrompt => app.chat.confirm_delete.take().is_some() || app.chat.confirm_pin.take().is_some() || app.chat.confirm_suppress.take().is_some(),
            Step::ServerDelete => ui::server_pages::with(|s| matches!(s.modal, Some((_, "delete")))) && ui::server_pages::escape(),
            Step::ServerModal => ui::server_pages::with(|s| s.modal.is_some()) && ui::server_pages::escape(),
            Step::UnsavedGuard => crate::actions::with_modal(|m| m.is_some()) && ui::unsaved::block(),
            Step::ActionModal => crate::actions::with_modal(|m| m.take().is_some()) && {
                ui::unsaved::clear();
                true
            },
            Step::ServerPages => ui::server_pages::escape(),
            Step::ParityModal => app.parity.comp.modal.take().is_some() || app.parity.moderation.take().is_some() || app.parity.group_dm.take().is_some(),
            Step::Events => ui::events::is_open(cx) && {
                ui::events::close(cx);
                true
            },
            Step::ForumGuidelines => app.sel.channel.and_then(|c| app.parity.forums.get_mut(&c)).is_some_and(|f| std::mem::take(&mut f.guidelines_modal)),
            Step::Overlay => app.nav.overlay.take().is_some(),
            Step::ShortcutHelp => crate::shortcuts::on_escape(),
            Step::Boost => ui::boost_layer::is_open() && {
                ui::boost_layer::close();
                true
            },
            Step::EmojiPopout => ui::chat::emoji_popout::close(),
            Step::TagPopout => app.people.tag_popout.take().is_some(),
            Step::PeopleOverlays => app.people.any_overlay() && {
                app.people.close_overlays();
                true
            },
            Step::ChatMenus => app.chat.menu.take().is_some() || app.chat.emoji_target.take().is_some() || std::mem::take(&mut app.chat.attach_menu),
            Step::UserMenu => ui::user_menu::close() || ui::voice_panel::close_popout(),
            Step::GuildMenu => phoenix_nav_ui::header_menu::closes_on_escape(app.nav.guild_menu) && {
                app.nav.guild_menu = false;
                cx.notify();
                true
            },
            Step::HeaderPopouts => app.escape_header_popouts(cx),
            Step::Launcher => ui::chat::app_launcher::close(app, window, cx),
            Step::Switcher => app.switcher.is_some() && {
                app.close_switcher(window, cx);
                true
            },
            Step::ModView => ui::mod_view::escape(),
            Step::ThreadForm => app.active_thread_form().is_some() && !ui::search::is_focused(window, cx) && {
                app.close_create_thread(window, cx);
                true
            },
            Step::Search => ui::search::is_open(cx) && {
                ui::search::close(app, window, cx);
                true
            },
            Step::Edit => app.chat.edit.is_some() && {
                app.cancel_edit(window, cx);
                true
            },
            Step::Editing => app.composing.editing.take().is_some() && {
                app.composer.update(cx, |s, cx| s.set_value("", window, cx));
                true
            },
            Step::Reply => app.composing.replying_to.take().is_some(),
        }
    }

    fn settings_open(&self) -> bool {
        self.settings.is_some()
    }

    fn settings_escape(&mut self, cx: &mut Context<Self>) {
        ui::settings::on_escape(self, cx);
    }

    fn side_thread(&self) -> Option<Id> {
        self.chat.thread.as_ref().map(|t| t.thread.id)
    }

    fn clear_new_messages(&mut self) {
        self.chat.new_messages = None;
        self.chat.unread_marker = None;
    }

    fn clear_unread(&mut self, channel: Id) {
        if let Some(c) = self.channels.get_mut(&channel) {
            c.unread = false;
            c.mentions = 0;
        }
    }

    fn mark_channel_read(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::mark_channel_read(self, cx);
    }

    fn mark_thread_read(&mut self, thread: Id, cx: &mut Context<Self>) {
        self.mark_nav_read(Target::Thread(thread), cx);
    }

    fn mark_guild_read(&mut self, guild: Id, cx: &mut Context<Self>) {
        self.mark_nav_read(Target::Guild(guild), cx);
    }

    fn is_detached(&self) -> bool {
        phoenix_chat_ui::detached::is_detached(self)
    }

    fn close_side_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_thread_and_focus(window, cx);
    }

    fn return_to_present(&mut self, cx: &mut Context<Self>) {
        if !self.leave_detached(cx) {
            self.lists.message_list.scroll_to_end();
        }
    }
}

impl QuitHost for PhoenixApp {
    fn persist_chat_position(&mut self) {
        phoenix_chat_ui::history::HistoryHost::persist_chat_position(self);
    }

    fn leave_voice(&mut self) -> Option<phoenix_backend::backend::BoxFuture<()>> {
        let activity = self.activity_take();
        let voice = self.vc.voice_channel.take().map(|_| {
            crate::voice::soundboard::stop_all();
            self.backend.join_voice(None)
        });
        match (activity, voice) {
            (Some(activity), Some(voice)) => Some(Box::pin(async move { futures::future::join(activity, voice).await.1 })),
            (activity, voice) => activity.or(voice),
        }
    }

    fn shutdown_backend(&self) {
        self.backend.shutdown();
    }
}

impl PhoenixApp {
    pub fn escape_stack(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        phoenix_desktop::escape::escape_stack(self, window, cx);
    }

    pub fn mark_server_read_shortcut(&mut self, cx: &mut Context<Self>) {
        phoenix_desktop::escape::mark_server_read(self, cx);
    }

    pub fn restart_for_update(&mut self, exe: std::path::PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        phoenix_desktop::escape::restart_for_update(self, exe, window, cx);
    }

    pub fn quit(&mut self, cx: &mut Context<Self>) {
        phoenix_desktop::escape::quit(self, cx);
    }
}
