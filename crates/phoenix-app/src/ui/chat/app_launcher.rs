use gpui::{App, Context, SharedString};

pub use phoenix_chat_ui::app_launcher::*;

use crate::{app::PhoenixApp, commands::SlashCommand, model::Id};

impl LauncherHost for PhoenixApp {
    fn launcher_guild(&self) -> Option<Id> {
        self.vc.voice_channel.and_then(|ch| self.channel_guild(ch))
    }

    fn launcher_prepare(&mut self, cx: &mut Context<Self>) {
        crate::ui::pickers::load_frecency(self, cx);
        crate::ui::chat::slash::ensure_loaded(self, cx);
    }

    fn launcher_commands(&self, cx: &App) -> Vec<SlashCommand> {
        crate::ui::chat::slash::cached_commands(self, cx)
    }

    fn launcher_stub(&mut self, what: &str, cx: &mut Context<Self>) {
        self.stub(what, cx);
    }

    fn launcher_activity(&mut self, application: Id, name: SharedString, cx: &mut Context<Self>) {
        self.activity_launch(application, name, cx);
    }
}
