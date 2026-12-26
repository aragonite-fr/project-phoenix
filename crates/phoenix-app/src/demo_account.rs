pub use phoenix_mock::demo_account::{DEV_ENV, ID, active, enabled_with, gated, saved_user, targets_for, user};
use phoenix_ui_kit::a11y::A11yExt as _;
use phoenix_chat_ui::history::HistoryHost as _;
use phoenix_mock::demo_account::fresh_sink;
use std::cell::RefCell;
use std::sync::Arc;

use gpui::Context;

use crate::app::{PhoenixApp, Screen};
use crate::backend::{Backend, Credentials};
use crate::mock::MockBackend;

struct Parked {
    real_id: u64,
    backend: Arc<dyn Backend>,
    http: Arc<dyn gpui::http_client::HttpClient>,
}

thread_local! {
    static PARKED: RefCell<Option<Parked>> = const { RefCell::new(None) };
}

pub const BUILT: bool = cfg!(any(debug_assertions, feature = "dev-tools"));

pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| enabled_with(BUILT, std::env::var_os(DEV_ENV).as_deref()))
}

pub fn shown() -> bool {
    enabled() && active()
}

pub fn start_offline() {
    phoenix_api::offline::set(true);
    crate::actions::guard::set_writes_enabled(false);
}

pub fn parked_id() -> Option<u64> {
    PARKED.with(|p| p.borrow().as_ref().map(|p| p.real_id))
}

pub fn saved(backend: &Arc<dyn Backend>) -> Vec<crate::saved_accounts::SavedAccount> {
    PARKED.with(|p| p.borrow().as_ref().map(|p| p.backend.saved_accounts())).unwrap_or_else(|| backend.saved_accounts())
}

pub fn targets(me: u64, backend: &Arc<dyn Backend>) -> Vec<crate::model::User> {
    targets_for(enabled(), me, parked_id().is_some(), parked_id(), saved(backend))
}

pub fn badge() -> gpui::Div {
    use crate::theme::{c, generated::idx, tok, z};
    use gpui::{ParentElement, Styled};
    gpui::div()
        .flex_none()
        .px(z(4.))
        .h(z(16.))
        .flex()
        .items_center()
        .rounded(z(4.))
        .bg(c(tok(idx::BRAND_500)))
        .text_size(z(12.))
        .line_height(z(16.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(c(tok(idx::WHITE)))
        .child(crate::t!("accounts.demo_badge"))
}

pub fn notice(_app: &PhoenixApp, cx: &mut Context<PhoenixApp>) -> Option<gpui::AnyElement> {
    use crate::theme::{c, generated::idx, m, tok, z};
    use gpui::{InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};
    if !shown() {
        return None;
    }
    parked_id()?;
    let white = c(tok(idx::WHITE));
    let back = {
        div()
            .id("demo-back")
            .ml(z(16.))
            .h(z(24.))
            .px(z(10.))
            .flex()
            .items_center()
            .rounded(z(3.))
            .border_1()
            .border_color(white)
            .line_height(z(22.))
            .cursor_pointer()
            .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
            .a11y_button(|| crate::t!("accounts.demo_back"))
            .on_click(cx.listener(|a, _, _, cx| a.leave_demo(cx)))
            .child(crate::t!("accounts.demo_back"))
    };
    Some(
        div()
            .id("demo-notice")
            .absolute()
            .top_0()
            .right_0()
            .left(z(m::server_bar_w()))
            .h(z(crate::streamer::NOTICE_H))
            .px(z(16.))
            .bg(c(tok(idx::BRAND_500)))
            .border_t_1()
            .border_l_1()
            .border_color(c(tok(idx::APP_FRAME_BORDER)))
            .rounded_tl(z(8.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(z(14.))
            .line_height(z(36.))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(white)
            .child(crate::t!("accounts.demo_banner"))
            .child(back)
            .into_any_element(),
    )
}

impl PhoenixApp {
    fn reset_for_switch(&mut self, cx: &mut Context<Self>) {
        crate::ui::game_overlay::close(cx);
        self.activity_stop(cx);
        crate::actions::close_modal();
        self.persist_chat_position();
        self.settings = None;
        self.clear_session();
        self.nav.relationships.clear();
        self.nav.pending_friend_actions.clear();
        self.nav.relationship_revision = self.nav.relationship_revision.wrapping_add(1);
        self.login.error = None;
    }

    pub fn enter_demo(&mut self, cx: &mut Context<Self>) {
        if active() || !enabled() {
            return;
        }
        let Some(sink) = fresh_sink() else { return };
        let real = self.backend.clone();
        let leave = self.vc.voice_channel.is_some().then(|| real.join_voice(None));
        let suspend = leave.is_none().then(|| real.suspend());
        self.reset_for_switch(cx);
        let http = cx.http_client();
        PARKED.with(|p| *p.borrow_mut() = Some(Parked { real_id: self.me.id.0, backend: real.clone(), http }));
        start_offline();
        cx.set_http_client(crate::demo_media::client());
        let demo: Arc<dyn Backend> = Arc::new(MockBackend::new());
        demo.set_event_sink(sink);
        self.backend = demo.clone();
        self.login.busy = true;
        self.screen = Screen::Login;
        cx.spawn(async move |this, cx| {
            if let Some(f) = leave {
                let _ = f.await;
            }
            let _ = suspend.unwrap_or_else(|| real.suspend()).await;
            let res = demo.login(Credentials::Token("mock-token".into())).await;
            let _ = this.update(cx, |this, cx| {
                this.login.busy = false;
                if let Ok(ready) = res
                    && active()
                {
                    this.apply_ready(ready, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub fn leave_demo(&mut self, cx: &mut Context<Self>) {
        let Some(parked) = PARKED.with(|p| p.borrow_mut().take()) else { return };
        let Some(sink) = fresh_sink() else {
            PARKED.with(|p| *p.borrow_mut() = Some(parked));
            return;
        };
        self.reset_for_switch(cx);
        phoenix_api::offline::set(false);
        cx.set_http_client(parked.http);
        parked.backend.set_event_sink(sink);
        self.backend = parked.backend.clone();
        self.screen = Screen::Login;
        let Some(fut) = parked.backend.resume() else {
            self.login.busy = false;
            cx.notify();
            return;
        };
        self.login.busy = true;
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |this, cx| {
                this.login.busy = false;
                match res {
                    Ok(ready) if !active() => this.apply_ready(ready, cx),
                    Ok(_) => {}
                    Err(e) if !e.0.is_empty() => this.login.error = Some(e.0.into()),
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
