use super::*;

fn push<I>(v: &mut Vec<gpui::AnyElement>, items: I)
where
    I: IntoIterator,
    I::Item: IntoElement,
{
    v.extend(items.into_iter().map(IntoElement::into_any_element));
}

impl PhoenixApp {
    pub(super) fn root_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        match self.screen {
            Screen::Login => ui::login::render(self, window, cx).into_any_element(),
            Screen::Main if self.login.account == Some(crate::backend::AccountStatus::Suspended) => ui::login_gate::suspended_page(self, cx),
            Screen::Main => phoenix_shell_ui::main_window::render(self, window, cx),
        }
    }

    pub(super) fn wire_root(&self, d: gpui::Stateful<gpui::Div>, window: &Window, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        d.key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &QuickSwitcher, w, cx| this.toggle_switcher(w, cx)))
            .on_action(cx.listener(Self::on_escape))
            .on_action(cx.listener(ui::settings::open_action))
            .on_action(cx.listener(|_, _: &crate::shortcuts::FocusNext, w, cx| ui::focus_ring::tab(false, w, cx)))
            .on_action(cx.listener(|_, _: &crate::shortcuts::FocusPrev, w, cx| ui::focus_ring::tab(true, w, cx)))
            .on_modifiers_changed(cx.listener(|this, ev: &gpui::ModifiersChangedEvent, _, cx| {
                if this.chat.shift_held != ev.modifiers.shift {
                    this.chat.shift_held = ev.modifiers.shift;
                    cx.notify();
                }
            }))
            .capture_key_down(cx.listener(|this, ev, _, cx| {
                if !crate::keybinds::on_key_down(this, ev, cx) {
                    crate::voice::ptt::on_key_down(this, ev, cx)
                }
            }))
            .capture_key_up(cx.listener(|this, ev, _, cx| {
                crate::keybinds::on_key_up(this, ev, cx);
                crate::voice::ptt::on_key_up(this, ev, cx)
            }))
            .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _, cx| {
                let k = &ev.keystroke;
                if k.key == "enter" && k.modifiers.number_of_modifiers() == 0 && !ev.is_held && ui::chat::voice_message::on_enter(this, cx) {
                    cx.stop_propagation();
                }
            }))
            .map(|d| crate::shortcuts::handlers(self, d, window, cx))
            .on_action(cx.listener(|this, _: &ToggleMembers, _, cx| {
                this.view.show_members = !this.view.show_members;
                cx.notify();
            }))
    }

    pub(super) fn root_layers(&mut self, boot: Option<gpui::AnyElement>, window: &mut Window, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let mut v = Vec::new();
        if phoenix_ui_kit::tag::enabled() {
            use phoenix_ui_kit::tag::Tag as _;
            v.push(div().absolute().size_0().tag(|| phoenix_ui_kit::tag::LAYERS.into()).into_any_element());
        }
        push(&mut v, ui::settings::render(self, window, cx));
        push(&mut v, ui::boost_layer::render(self, window, cx).map(|e| if crate::actions::with_modal(|m| m.is_some()) { gpui::deferred(e).with_priority(27).into_any_element() } else { e }));
        push(&mut v, ui::chat::panels::overlays(self, cx));
        push(&mut v, ui::home::overlay(self, window, cx));
        if let Some(sw) = self.switcher.as_ref() {
            v.push(ui::switcher::render(self, sw, cx).into_any_element());
        }
        let viewer_on_profile = self.people.modal.is_some();
        if !viewer_on_profile {
            push(&mut v, ui::image_viewer::render(window, cx));
        }
        push(&mut v, ui::autocomplete::render_for_edit(self, window, cx));
        push(&mut v, ui::pickers::render_overlays(self, window, cx));
        push(&mut v, ui::chat::app_launcher::render(self, window, cx));
        push(&mut v, ui::profile::overlays(self, window, cx));
        if viewer_on_profile {
            push(&mut v, ui::image_viewer::render(window, cx));
        }
        push(&mut v, ui::tag_popout::render(self, window, cx));
        push(&mut v, ui::components::overlays(self, window, cx));
        push(&mut v, ui::voice_panel::overlays(self, window, cx));
        push(&mut v, ui::pip::render(self, window, cx));
        push(&mut v, crate::actions::overlays(self, window, cx));
        push(&mut v, ui::safety_detail::layers(self, cx));
        push(&mut v, ui::pickers::render_status_picker(self, window, cx));
        push(&mut v, crate::shortcuts::render_help(self, window, cx));
        v.extend(boot);
        if self.screen == Screen::Login && !self.boot.showing() {
            v.push(ui::title_bar::login_bar(window, cx).into_any_element());
        }
        push(&mut v, ui::window_chrome::resize_handles(window));
        push(&mut v, ui::incoming_call::render(self, cx));
        push(&mut v, phoenix_captcha::render(window, cx));
        if ui::a11y::on() {
            v.push(ui::a11y::announcer().into_any_element());
        }
        v
    }
}
