use super::*;
use phoenix_shell_ui::frame::FrameHost;

impl FrameHost for PhoenixApp {
    fn frame_begin(&mut self, cx: &mut Context<Self>) -> bool {
        let full = ui::region::begin_frame();
        crate::media::lru::next_frame(self.sel.channel.map_or(0, |c| c.0), full);
        if full {
            ui::profile_fx::sweep(cx);
        }
        crate::perf::frame_painted();
        crate::automation::frame();
        crate::perf::on_render(self.sel.channel.map(|c| c.0), self.sel.channel.and_then(|c| self.messages.get(&c)).is_some_and(|e| e.loaded_once));
        self.arm_second_tick(cx);
        let app = cx.entity().downgrade();
        crate::media::lru::arm_sweep(move |cx| app.upgrade()?.read(cx).regions.as_ref().map(ui::region::Regions::placed), cx);
        full
    }

    fn frame_caches(&mut self, full: bool) {
        ui::context_menu::begin_frame();
        if full {
            ui::states::begin_frame();
            crate::voice::start_time::begin_frame();
        }
        ui::chat::selection::begin_frame(self.sel.channel.map(|c| c.0), ui::region::kept);
    }

    fn frame_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        ui::a11y::sync(window);
        crate::ui::modals::add_account::sync(self, window, cx);
    }

    fn frame_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::auth::ensure_qr(self, cx);
        crate::auth::sync(self, window, cx);
        crate::auth::gate::sync(self, window, cx);
        crate::theme::sync(&self.prefs, window, cx);
    }

    fn frame_services(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = window.is_window_active();
        self.set_window_focused(active, cx);
        crate::sounds::set_focused(active);
        phoenix_api::props::set_app_skeleton(self.screen == Screen::Main);
        self.backend.set_activity(active, self.voice.status == crate::voice::VoiceStatus::Connected);
        let at_bottom = self.chat.at_bottom && !self.sel.channel.and_then(|c| self.messages.get(&c)).is_some_and(|e| e.detached);
        self.backend.set_chat_at_bottom(at_bottom);
        crate::notifications::sync_focus(active, self.sel.channel.map(|c| c.0));
        crate::media::emoji::sync_motion(self.prefs.synced.flag("anim-emoji"), active);
        crate::ui::settings::effects::sync(self, cx);
        crate::tts::sync(self);
    }

    fn frame_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if ui::chat::rich_input::needs_sync(self, cx) {
            let e = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = e.update(cx, ui::chat::rich_input::sync);
            });
        }
        self.chat_sync_style();
        if ui::focus_ring::sync(window, cx) {
            phoenix_shell_ui::frame::defer_notify(cx);
        }
        if ui::a11y::on() {
            window.defer(cx, ui::focus_ring::settle);
        }
    }
}
