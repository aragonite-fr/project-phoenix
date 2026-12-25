use gpui::{Context, Div};

use phoenix_backend::types::home::Membership;

use crate::{
    app::PhoenixApp,
    backend::BackendError,
    model::Id,
    ui::home::data::{NavReply, NavRequest},
    ui::settings::connections::{self, LinkedAccount},
};
pub use phoenix_backend::rest::join_flow::{onboarding_response_body, member_verification_submit_body};
pub use phoenix_moderation_ui::flow::*;
pub use phoenix_moderation_ui::join::*;

impl JoinHost for PhoenixApp {
    const NOTICE_H: f32 = crate::streamer::NOTICE_H;

    fn join_splash_tint(url: &str, cx: &mut gpui::App) -> Option<[u8; 3]> {
        phoenix_chat_ui::avatar_color::tint(url, cx)
    }

    fn join_nav(&mut self, req: NavRequest, cx: &mut Context<Self>, done: impl FnOnce(&mut Self, Result<NavReply, BackendError>, &mut Context<Self>) + 'static) {
        self.nav_request(req, cx, done);
    }

    fn join_fetch_connections(&self, cx: &mut Context<Self>) {
        connections::fetch(self, cx);
    }

    fn join_linked_accounts() -> Option<Vec<LinkedAccount>> {
        connections::get()
    }

    fn join_connect(&mut self, kind: &str, cx: &mut Context<Self>) {
        connections::connect(self, kind, cx);
    }

    fn join_discovery_open() -> bool {
        crate::ui::discovery::current().is_some()
    }

    fn join_guild_left(&mut self, guild: Id, cx: &mut Context<Self>) {
        self.handle_event(crate::backend::AppEvent::GuildDelete(guild), cx);
    }

    fn join_membership(&self, guild: Id) -> Option<Membership> {
        self.backend.my_membership(guild)
    }

    fn join_features(&self, guild: Id) -> Vec<String> {
        self.backend.guild_features(guild)
    }

    fn join_channel_nsfw(&self, channel: Id) -> bool {
        self.nav.extras.get(&channel).is_some_and(|e| e.nsfw)
    }

    fn join_channel_spoiler(&self, channel: Id) -> Option<(gpui::SharedString, Option<gpui::SharedString>)> {
        self.nav.extras.get(&channel).filter(|e| e.spoiler)?;
        let ch = self.channels.get(&channel);
        let name = ch.map(|c| c.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| crate::t!("spoiler_gate.title"));
        let topic = ch.and_then(|c| c.topic.clone()).filter(|t| !t.trim().is_empty());
        Some((name, topic))
    }

    fn join_leave_nsfw(&mut self, cx: &mut Context<Self>) {
        self.chat.create_thread = None;
        self.sel.channel = None;
        cx.notify();
    }

    fn join_checkbox(on: bool) -> Div {
        crate::ui::community::checkbox(on)
    }
}
