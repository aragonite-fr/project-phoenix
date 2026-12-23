use crate::ui::chat::state::ChatActionsHost;
use super::*;

impl PhoenixApp {
    pub fn delete_message(&mut self, id: Id, cx: &mut Context<Self>) {
        let Some(ch) = self.sel.channel else { return };
        if self.messages.get(&ch).and_then(|e| e.index_of(id).map(|i| &e.msgs[i])).is_some_and(ui::chat::pending::is_local) {
            self.discard_local(ch, id, cx);
            return;
        }
        self.backend.delete_message(ch, id).detach_ok_chat();
        cx.notify();
    }

    pub(super) fn expire_typing(&mut self, cx: &mut Context<Self>) {
        let before = self.composing.typing.values().map(Vec::len).sum::<usize>();
        for v in self.composing.typing.values_mut() {
            v.retain(|(_, t)| t.elapsed() < Duration::from_secs(10));
        }
        if before != self.composing.typing.values().map(Vec::len).sum::<usize>() {
            self.update_typing_label();
            cx.notify();
        }
    }

    pub fn typing_name(&self, channel: Id, user: Id) -> Option<SharedString> {
        if self.nav.is_blocked(user) || self.nav.is_ignored(user) {
            return None;
        }
        self.composing.typing_nicks
            .get(&(channel, user))
            .cloned()
            .or_else(|| self.member_nick(user))
            .or_else(|| self.users.get(&user).map(|u| u.display_name.clone()))
    }

    pub(super) fn update_typing_label(&mut self) {
        let names: Vec<SharedString> = self
            .sel.channel
            .and_then(|c| self.composing.typing.get(&c).map(|v| (c, v)))
            .map(|(c, v)| v.iter().filter_map(|(u, _)| self.typing_name(c, *u)).collect())
            .unwrap_or_default();
        self.composing.typing_label = match names.as_slice() {
            [] => None,
            [a] => Some(crate::t!("chat.typing_one", a = a)),
            [a, b] => Some(crate::t!("chat.typing_two", a = a, b = b)),
            [a, b, c] => Some(crate::t!("chat.typing_three", a = a, b = b, c = c)),
            _ => Some(crate::t!("chat.typing_many")),
        };
    }

    pub(super) fn on_composer_change(&mut self, cx: &mut Context<Self>) {
        ui::chat::rich_input::sync(self, cx);
        if let Some(ch) = self.sel.channel
            && !self.composer.read(cx).value().is_empty()
        {
            self.backend.trigger_typing(ch).detach_ok_chat();
        }
    }

    pub fn submit_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.composing.editing.is_none() && ui::chat::composer::channel_read_only(self) {
            return;
        }
        if self.composing.editing.is_none() {
            let announce = ui::chat::announce::is_active(self);
            if announce && !ui::chat::announce::prepare_submit(self, window, cx) {
                return;
            }
            let handled = self.chat_submit(window, cx);
            if announce {
                let sent = self.composer.read(cx).value().is_empty();
                ui::chat::announce::finish_submit(self, sent, window, cx);
            }
            if handled {
                return;
            }
        }
        let Some(ch) = self.sel.channel else { return };
        let text = ui::chat::rich_input::take_plain(self.composer.read(cx).value().trim());
        if text.is_empty() {
            return;
        }
        if self.composing.editing.is_none() && ui::chat::composer::send_held(self, ch) {
            ui::chat::composer::emphasize_cooldown();
            cx.notify();
            return;
        }
        self.composer.update(cx, |s, cx| s.set_value("", window, cx));
        let text = if self.prefs.synced.flag("emoticons") { ui::settings::emoticons::convert(&text) } else { text };
        if let Some(id) = self.composing.editing.take() {
            let fut = self.backend.edit_message(ch, id, text);
            cx.spawn(async move |this, cx| {
                if let Ok(m) = fut.await {
                    let _ = this.update(cx, |this, cx| this.replace_message(m, cx));
                }
            })
            .detach();
        } else {
            let reply = self.composing.replying_to.take();
            ui::chat::composer::note_sent(ch);
            let fut = self.backend.send_message(ch, text, reply);
            cx.spawn(async move |this, cx| {
                if let Ok(m) = fut.await {
                    let _ = this.update(cx, |this, cx| this.append_message(m, cx));
                }
            })
            .detach();
        }
        cx.notify();
    }

    pub fn edit_last(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.composer.read(cx).value().is_empty() {
            return false;
        }
        let Some(ch) = self.sel.channel else { return false };
        let Some(m) = self
            .messages
            .get(&ch)
            .and_then(|e| e.msgs.iter().rev().find(|m| self.can_edit(m)))
        else {
            return false;
        };
        let id = m.id;
        self.start_edit(id, window, cx);
        true
    }

    pub fn start_reply(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.composing.replying_to = Some(id);
        self.composing.editing = None;
        self.composer.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }
}
