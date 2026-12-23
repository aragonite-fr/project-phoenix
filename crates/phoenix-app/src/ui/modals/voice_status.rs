use gpui::{AnyElement, Context, SharedString, Window, prelude::*};
use gpui_component::input::{InlineToken, InlineTokenContext, InputContent, InputEvent, TextareaState};

pub use phoenix_modals_ui::voice_status::*;

use crate::{
    actions::{close_modal, open_modal, with_modal},
    app::PhoenixApp,
    model::Id,
    ui::modals::Modal,
};

pub fn open(channel: Id, channel_name: SharedString, initial: String) {
    open_modal(Modal::VoiceStatus(State { channel, channel_name, initial, input: None, saving: false, error: None, enter: None }), None);
}

pub fn prepare(s: &mut State, window: &mut Window, cx: &mut Context<PhoenixApp>) {
    if s.input.is_some() {
        return;
    }
    let ph = crate::t!("vstatus.placeholder", channel = s.channel_name);
    let rows = ((f32::from(window.viewport_size().height) * 0.5 / 22.).floor() as usize).max(1);
    let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, rows).submit_on_enter(true).placeholder(ph));
    let initial = s.initial.clone();
    input.update(cx, |st, cx| {
        if !initial.is_empty() {
            st.set_value(initial, window, cx);
            let end = st.value().len();
            st.set_selected_range(end..end, cx);
        }
        sync_tokens(st, cx);
        st.focus(window, cx);
    });
    s.enter = Some(cx.subscribe_in(&input, window, |a, input, ev: &InputEvent, window, cx| {
        match ev {
            InputEvent::PressEnter { shift: false, .. } => a.submit_voice_status(cx),
            InputEvent::Change => input.update(cx, |st, cx| {
                let text = st.value().to_string();
                if text.contains(['\n', '\r']) {
                    let cursor = st.selected_range().end.min(text.len());
                    let before = text[..cursor].chars().filter(|c| !matches!(c, '\n' | '\r')).map(char::len_utf8).sum::<usize>();
                    st.set_value(single_line(&text), window, cx);
                    st.set_selected_range(before..before, cx);
                }
                sync_tokens(st, cx);
            }),
            _ => {}
        }
        cx.notify();
    }));
    s.input = Some(input);
}

pub fn emoji_content(text: &str) -> InputContent {
    let mut content = InputContent::new(text.to_owned());
    for (range, k) in crate::ui::chat::rich_input::spans(text) {
        let crate::ui::chat::rich_input::Kind::Emoji { name, .. } = k else { continue };
        let raw = text[range.clone()].to_owned();
        if let Ok(next) = content.clone().with_token(range, InlineToken::new(raw.clone(), raw).with_label(format!(":{name}:"))) {
            content = next;
        }
    }
    content
}

fn sync_tokens(st: &mut TextareaState, cx: &mut Context<TextareaState>) {
    let content = emoji_content(&st.value());
    let _ = st.set_tokens(content, cx);
}

pub fn insert(text: &str, window: &mut Window, cx: &mut gpui::App) {
    let input = with_modal(|m| match m {
        Some(Modal::VoiceStatus(s)) => s.input.clone(),
        _ => None,
    });
    if let Some(i) = input {
        let text = text.to_owned();
        i.update(cx, |st, cx| {
            let (t, r) = crate::ui::modals::channel_settings::insert_at(&st.value(), st.selected_range(), &text);
            st.set_value(t, window, cx);
            st.set_selected_range(r, cx);
            sync_tokens(st, cx);
            st.focus(window, cx);
        });
    }
}

fn set(f: impl FnOnce(&mut State)) {
    with_modal(|m| {
        if let Some(Modal::VoiceStatus(s)) = m {
            f(s);
        }
    });
}

impl PhoenixApp {
    pub fn open_voice_status(&mut self, channel: Id, cx: &mut Context<Self>) {
        let name = self.channels.get(&channel).map(|c| c.name.clone()).unwrap_or_default();
        let current = crate::voice::start_time::status(channel.0).unwrap_or_default();
        open(channel, name, current);
        cx.notify();
    }

    pub fn clear_voice_channel_status(&mut self, channel: Id, cx: &mut Context<Self>) {
        let fut = self.backend.guarded_write(crate::actions::guard::GuardedWrite::voice_channel_status(channel.0, ""));
        cx.spawn(async move |this, cx| {
            if fut.await.is_err() {
                let _ = this.update(cx, |a, cx| phoenix_host::AppHost::toast(a, crate::t!("acct.blocked"), cx));
            }
        })
        .detach();
    }

    pub fn submit_voice_status(&mut self, cx: &mut Context<Self>) {
        let got = with_modal(|m| match m {
            Some(Modal::VoiceStatus(s)) if !s.saving => s.input.as_ref().map(|i| (s.channel, s.initial.clone(), single_line(&i.read(cx).value()).trim().to_string())),
            _ => None,
        });
        let Some((channel, initial, text)) = got else { return };
        if too_long(utf16_len(&text)) {
            return;
        }
        if text == initial {
            close_modal();
            cx.notify();
            return;
        }
        set(|s| {
            s.saving = true;
            s.error = None;
        });
        let fut = self.backend.guarded_write(crate::actions::guard::GuardedWrite::voice_channel_status(channel.0, &text));
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |_, cx| {
                match res {
                    Ok(_) => close_modal(),
                    Err(_) => set(|s| {
                        s.saving = false;
                        s.error = Some(crate::t!("acct.blocked"));
                    }),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl VoiceStatusHost for PhoenixApp {
    fn open_voice_status_emoji(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::ui::pickers::open(self, crate::ui::pickers::Tab::Emoji, crate::ui::pickers::EmojiTarget::Field(crate::ui::pickers::Field::VoiceStatus), window, cx)
    }

    fn render_token(ctx: &InlineTokenContext, window: &mut Window, cx: &mut gpui::App) -> AnyElement {
        crate::ui::chat::rich_input::render_token(ctx, window, cx)
    }

    fn submit_voice_status(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::submit_voice_status(self, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_emoji_become_inline_tokens_on_one_line() {
        let text = "on <:pepe:123> joue <a:dance:456>";
        let c = emoji_content(text);
        let t = c.tokens();
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].range(), 3..14);
        assert_eq!(t[0].token().label().to_string(), ":pepe:");
        assert_eq!(t[1].token().label().to_string(), ":dance:");
        assert!(emoji_content("<@123> <#4>").tokens().is_empty());
    }
}
