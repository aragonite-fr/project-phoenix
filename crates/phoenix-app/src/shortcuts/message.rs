use crate::ui::chat::state::ChatActionsHost;
use phoenix_chat_ui::uploads::ChatStateHost;
use gpui::{App, Context, Keystroke, Window, point};

pub use phoenix_desktop::message_keys::*;

use crate::{
    app::{PhoenixApp, Screen},
    model::Id,
    ui::chat::state::EmojiTarget,
};

fn composer_focused(app: &PhoenixApp, window: &Window, cx: &App) -> bool {
    gpui::Focusable::focus_handle(app.composer.read(cx), cx).is_focused(window)
}

fn focus_composer(app: &PhoenixApp, window: &mut Window, cx: &mut Context<PhoenixApp>) {
    app.composer.update(cx, |s, cx| s.focus(window, cx));
}

impl PhoenixApp {
    fn message_ids(&self, ch: Id) -> Vec<Id> {
        self.messages.get(&ch).map(|m| m.msgs.iter().map(|m| m.id).collect()).unwrap_or_default()
    }

    pub fn focus_last_message(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(ch) = self.sel.channel else { return false };
        let Some(id) = step_in(&self.message_ids(ch), None, 0) else { return false };
        set_focused(Some((ch, id)));
        window.focus(&self.focus, cx);
        self.lists.message_list.scroll_to_reveal_item(self.messages[&ch].index_of(id).unwrap_or(0) + 1);
        cx.notify();
        true
    }

    fn focused_message_key(&mut self, ch: Id, id: Id, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = &ks.modifiers;
        let plain = m.number_of_modifiers() == 0;
        let target = self.messages.get(&ch).and_then(|l| l.msgs.iter().find(|x| x.id == id));
        let own = target.is_some_and(|x| x.author == self.me.id);
        let editable = target.is_some_and(|x| self.can_edit(x));
        match ks.key.as_str() {
            "up" | "down" if plain => {
                let to = step_in(&self.message_ids(ch), Some(id), if ks.key == "up" { -1 } else { 1 });
                if let Some(to) = to {
                    set_focused(Some((ch, to)));
                    if let Some(ix) = self.messages.get(&ch).and_then(|l| l.index_of(to)) {
                        self.lists.message_list.scroll_to_reveal_item(ix + 1);
                    }
                }
            }
            "escape" if plain => {
                set_focused(None);
                focus_composer(self, window, cx);
            }
            "e" if plain && editable => {
                set_focused(None);
                self.start_edit(id, window, cx);
            }
            "r" if plain => {
                set_focused(None);
                self.start_reply(id, window, cx);
            }
            "p" if !m.control && !m.alt && !m.platform => self.request_pin(ch, id, m.shift, cx),
            "+" | "=" if !m.control && !m.alt && !phoenix_chat_ui::message_ext::gate_for(self, ch).creates_off => self.open_emoji_picker(EmojiTarget::Reaction { channel: ch, msg: id }, cx),
            "f" if plain => self.open_forward(ch, id, cx),
            "s" if plain => {
                let text = self.messages.get(&ch).and_then(|l| l.msgs.iter().find(|x| x.id == id)).map(|x| x.content.to_string());
                if !text.as_deref().is_some_and(speak) {
                    self.parity_toast(crate::t!("shortcuts.tts_unavailable"), cx);
                }
            }
            "backspace" if own && !m.control && !m.alt => self.request_delete(ch, id, m.shift, cx),
            "c" if m.control && !m.shift && !m.alt => self.copy_message_text(ch, id, cx),
            "enter" if m.alt && !m.control => self.mark_unread_from(ch, id, cx),
            "f10" if m.shift && !m.control => {
                let b = window.bounds();
                self.open_message_menu(ch, id, point(b.size.width / 2., b.size.height / 2.), cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    pub fn shortcut_keystroke(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !super::is_main_window(window) {
            return false;
        }
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
            if dispatch_global(ks, window, cx) {
                return true;
            }
        }
        if self.screen != Screen::Main || self.settings.is_some() || self.switcher.is_some() {
            return false;
        }
        if crate::ui::incoming_call::on_key(self, ks, cx) {
            return true;
        }
        if crate::ui::easter::on_key(self, ks, cx) {
            return true;
        }
        let enter = ks.key == "enter" && !ks.modifiers.modified() && !crate::ui::focus_ring::button_focused(window, cx);
        if self.chat.confirm_delete.is_some() && enter {
            self.confirm_delete(cx);
            return true;
        }
        if self.chat.confirm_pin.is_some() && enter {
            self.confirm_pin(cx);
            return true;
        }
        if self.chat.confirm_suppress.is_some() && enter {
            ChatActionsHost::confirm_suppress(self, cx);
            return true;
        }
        if crate::ui::focus_ring::layer_shown() {
            return false;
        }
        let m = ks.modifiers;
        let in_composer = composer_focused(self, window, cx);
        let in_text = in_composer || text_field_focused(window);
        let on_ring = crate::ui::focus_ring::owns_focus(window);
        let at_root = self.focus.is_focused(window) || on_ring;
        if let Some((ch, id)) = focused() {
            if !at_root || self.sel.channel != Some(ch) {
                set_focused(None);
            } else if self.focused_message_key(ch, id, ks, window, cx) {
                return true;
            }
        }
        if m.control && !m.shift && !m.alt
            && let Some(g) = digit_target(&phoenix_desktop::shortcut_nav::rail(self), &ks.key)
        {
            self.select_guild(g, cx);
            return true;
        }
        if in_text {
            if in_composer && ks.key == "tab" && m.shift && !m.control && self.composer.read(cx).value().is_empty() {
                return self.focus_last_message(window, cx);
            }
            if in_composer && ks.key == "up" && m.number_of_modifiers() == 0 && self.edit_last(window, cx) {
                return true;
            }
            if passes_through_composer(ks) {
                return dispatch_global(ks, window, cx);
            }
            return false;
        }
        if at_root && (m.control || m.platform) && !m.shift && !m.alt && ks.key == "v" && self.sel.channel.is_some() && crate::actions::with_modal(|m| m.is_none()) {
            set_focused(None);
            let item = cx.read_from_clipboard();
            self.composer.update(cx, |s, cx| s.focus(window, cx));
            if let Some(item) = item
                && !self.paste_clipboard(&item, cx)
                && let Some(text) = item.text().filter(|t| !t.is_empty())
            {
                self.composer.update(cx, |s, cx| gpui::EntityInputHandler::replace_text_in_range(s, None, &text, window, cx));
            }
            return true;
        }
        if at_root && !m.control && !m.alt && !m.platform && self.sel.channel.is_some() && !(on_ring && ks.key == "space")
            && let Some(ch) = ks.key_char.as_ref().filter(|c| !c.chars().any(char::is_control))
        {
            set_focused(None);
            let ch = ch.clone();
            self.composer.update(cx, |s, cx| {
                s.focus(window, cx);
                gpui::EntityInputHandler::replace_text_in_range(s, None, &ch, window, cx);
            });
            return true;
        }
        false
    }

    pub fn mark_inbox_read(&mut self, cx: &mut Context<Self>) {
        let i = &self.parity.inbox;
        if !i.open || i.tab != crate::commands::state::InboxTab::Unreads {
            return;
        }
        if let Some(id) = i.unreads.iter().find(|c| c.loaded).map(|c| c.entry.channel) {
            self.mark_unread_card_read(id, cx);
        }
    }

    pub fn create_thread_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match focused() {
            Some((ch, id)) if self.channels.get(&ch).is_some_and(|c| c.guild.is_some()) => {
                set_focused(None);
                self.open_create_thread_from(ch, id, window, cx);
            }
            _ => {
                if let Some(ch) = self.sel.channel {
                    self.open_create_thread(ch, window, cx);
                }
            }
        }
    }

    pub fn call_current_dm(&mut self, cx: &mut Context<Self>) {
        let Some(ch) = self.sel.channel.and_then(|c| self.channels.get(&c)) else { return };
        if ch.guild.is_some() {
            return;
        }
        if let Some(u) = ch.voice_users.first().copied() {
            self.open_call_ui(u, cx);
        }
    }

    pub fn jump_to_call(&mut self, cx: &mut Context<Self>) {
        if let Some(v) = self.vc.voice_channel {
            self.open_channel_chat(v, cx);
            crate::ui::call_view::show(v);
            cx.notify();
        }
    }
}
