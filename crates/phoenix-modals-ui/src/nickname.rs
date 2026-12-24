use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, Entity, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use gpui_component::input::{InputEvent, InputState};

use phoenix_backend::types::actions::ActionRequest;
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button};

use crate::{
    card::{card, close_action, input_box_named},
    fields::{clamp_insert, field_label},
    host::ModalsHost,
};

pub const MAX_LEN: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Member { guild: Id, user: Id },
    Friend { user: Id },
}

pub struct Nickname {
    pub target: Target,
    pub initial: Option<String>,
    pub placeholder: SharedString,
    pub disabled: bool,
    pub input: Option<Entity<InputState>>,
    pub error: Option<SharedString>,
    pub saving: bool,
    _limit: Option<gpui::Subscription>,
}

impl Nickname {
    pub fn new(target: Target, initial: Option<String>, placeholder: SharedString, disabled: bool) -> Self {
        Self { target, initial, placeholder, disabled, input: None, error: None, saving: false, _limit: None }
    }

    pub fn title(&self) -> SharedString {
        match self.target {
            Target::Member { .. } => phoenix_i18n::t!("menu.change_nickname"),
            Target::Friend { .. } => friend_title(self.initial.is_some()),
        }
    }
}

pub fn friend_title(has_nick: bool) -> SharedString {
    if has_nick { phoenix_i18n::t!("menu.friend_nickname_edit") } else { phoenix_i18n::t!("menu.friend_nickname") }
}

pub fn request(target: Target, initial: Option<&str>, value: &str) -> Option<ActionRequest> {
    match target {
        Target::Member { guild, user } => (value != initial.unwrap_or("")).then(|| ActionRequest::SetNick { guild, user: Some(user), nick: value.to_owned() }),
        Target::Friend { user } => Some(ActionRequest::FriendNick { user, nick: value.to_owned() }),
    }
}

pub fn prepare<H: ModalsHost>(s: &mut Nickname, window: &mut Window, cx: &mut Context<H>) {
    if s.input.is_some() {
        return;
    }
    let initial: String = s.initial.clone().unwrap_or_default().chars().take(MAX_LEN).collect();
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(s.placeholder.clone()));
    let disabled = s.disabled;
    input.update(cx, |st, cx| {
        if !initial.is_empty() {
            st.set_value(initial.clone(), window, cx);
        }
        if !disabled {
            st.focus(window, cx);
        }
    });
    let last = std::rc::Rc::new(std::cell::RefCell::new(initial));
    s._limit = Some(cx.subscribe_in(&input, window, move |a, st, ev: &InputEvent, window, cx| match ev {
        InputEvent::Change => {
            let now = st.read(cx).value().to_string();
            match clamp_insert(&last.borrow(), &now, MAX_LEN) {
                Some((text, cursor)) => {
                    st.update(cx, |s, cx| {
                        s.set_value(text.clone(), window, cx);
                        s.set_selected_range(cursor..cursor, cx);
                    });
                    *last.borrow_mut() = text;
                }
                None => *last.borrow_mut() = now,
            }
        }
        InputEvent::PressEnter { .. } => a.save_nickname(cx),
        _ => {}
    }));
    s.input = Some(input);
}

fn text_button(id: &'static str, text: SharedString, weight: gpui::FontWeight) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        .cursor_pointer()
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(weight)
        .text_color(c(tok(idx::TEXT_BRAND)))
        .hover(|s| s.underline())
        .a11y_button(|| text.clone())
        .child(text)
}

fn reset<H: ModalsHost>(id: &'static str, text: SharedString, weight: gpui::FontWeight, input: Option<Entity<InputState>>, cx: &mut Context<H>) -> AnyElement {
    div()
        .flex()
        .child(text_button(id, text, weight).on_click(cx.listener(move |_, _, window, cx| {
            if let Some(i) = input.clone() {
                i.update(cx, |s, cx| {
                    s.set_value("", window, cx);
                    s.focus(window, cx);
                });
            }
            cx.notify();
        })))
        .into_any_element()
}

fn warning() -> AnyElement {
    div()
        .mb(z(20.))
        .p(z(10.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::BACKGROUND_FEEDBACK_MOD_WARNING)))
        .bg(c(tok(idx::BACKGROUND_FEEDBACK_MOD_WARNING)))
        .text_size(z(16.))
        .line_height(z(20.))
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .child(SharedString::from(phoenix_i18n::t!("nick.warning").replace('\n', " ")))
        .into_any_element()
}

pub fn render<H: ModalsHost>(s: &Nickname, cx: &mut Context<H>) -> AnyElement {
    let input = s.input.as_ref().map(|i| input_box_named(i, Some(s.title())).when(s.disabled, |d| d.opacity(0.5)));
    let body = match s.target {
        Target::Member { .. } => {
            let label = if s.disabled { phoenix_i18n::t!("nick.disabled_label") } else { phoenix_i18n::t!("nick.label") };
            div()
                .flex()
                .flex_col()
                .when(!s.disabled, |d| d.child(warning()))
                .child(field_label(label, false))
                .children(input)
                .when_some(s.error.clone(), |d, e| {
                    d.child(div().mt(z(8.)).text_size(z(12.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL))).child(e))
                })
                .when(s.initial.is_some() && !s.disabled, |d| d.child(div().mt(z(8.)).child(reset("nick-reset", phoenix_i18n::t!("nick.reset"), gpui::FontWeight::NORMAL, s.input.clone(), cx))))
        }
        Target::Friend { .. } => div()
            .flex()
            .flex_col()
            .gap(z(8.))
            .child(div().flex().flex_col().child(field_label(phoenix_i18n::t!("nick.friend_label"), false)).children(input))
            .child(reset("friend-nick-reset", phoenix_i18n::t!("nick.friend_reset"), gpui::FontWeight::MEDIUM, s.input.clone(), cx)),
    };
    let subtitle = matches!(s.target, Target::Friend { .. }).then(|| phoenix_i18n::t!("nick.friend_sub"));
    let close = close_action(cx);
    let saving = s.saving;
    let footer = div()
        .w_full()
        .flex()
        .gap(z(8.))
        .child(button("nick-cancel", phoenix_i18n::t!("common.cancel"), BtnKind::Secondary).flex_1().on_click(move |_, w, cx| close(w, cx)))
        .child(
            button("nick-save", phoenix_i18n::t!("common.save"), BtnKind::Primary)
                .flex_1()
                .when(saving, |d| d.opacity(0.5).cursor_default())
                .on_click(cx.listener(|a, _, _, cx| a.save_nickname(cx))),
        );
    card(480., s.title(), subtitle, body.pb(z(8.)).into_any_element(), Some(footer.into_any_element()), cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn member_save_matches_the_client() {
        let t = Target::Member { guild: Id(1), user: Id(2) };
        assert!(request(t, Some("Bob"), "Bob").is_none());
        assert!(request(t, None, "").is_none());
        assert!(matches!(request(t, Some("Bob"), ""), Some(ActionRequest::SetNick { guild: Id(1), user: Some(Id(2)), ref nick }) if nick.is_empty()));
        assert!(matches!(request(t, None, "Al"), Some(ActionRequest::SetNick { ref nick, .. }) if nick == "Al"));
    }

    #[test]
    fn friend_save_always_patches() {
        let t = Target::Friend { user: Id(3) };
        assert!(matches!(request(t, Some("x"), "x"), Some(ActionRequest::FriendNick { user: Id(3), .. })));
    }
}
