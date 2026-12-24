use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use gpui_component::input::{Input, InputState, Textarea, TextareaState};
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, icons, tok, z};
use phoenix_ui_kit::{
    controls::{BtnKind, button, button_icon, checkbox_option, select_field},
    tooltip::tip,
};

use crate::{card::card, host::ModalsHost, slot};

pub trait PollHost: ModalsHost {
    fn open_poll_emoji_picker(&mut self, answer: usize, window: &mut Window, cx: &mut Context<Self>);
    fn open_poll_schedule(&mut self, cx: &mut Context<Self>);
    fn submit_poll(&mut self, cx: &mut Context<Self>);
    fn poll_schedule_label(at: Option<i64>) -> SharedString;
}

pub const MAX_QUESTION: usize = 300;
pub const MAX_ANSWER: usize = 55;
pub const MAX_ANSWERS: usize = 10;
pub const DURATIONS: [u32; 7] = [1, 4, 8, 24, 72, 168, 336];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnswerEmoji {
    pub id: Option<Id>,
    pub name: SharedString,
    pub animated: bool,
}

impl AnswerEmoji {
    pub fn token(&self) -> String {
        match self.id {
            Some(id) => format!("<{}:{}:{}>", if self.animated { "a" } else { "" }, self.name, id.0),
            None => self.name.to_string(),
        }
    }
}

#[derive(Default)]
pub struct AnswerSlot {
    pub input: Option<Entity<InputState>>,
    pub emoji: Option<AnswerEmoji>,
    pub subscription: Option<gpui::Subscription>,
}

pub struct State {
    pub channel: Id,
    pub question: Option<Entity<TextareaState>>,
    pub answers: Vec<AnswerSlot>,
    pub duration: usize,
    pub multi: bool,
    pub list_open: bool,
    pub sending: bool,
    pub scheduled: Option<i64>,
    pub question_subscription: Option<gpui::Subscription>,
    pub emoji_menu: Option<(usize, gpui::Point<gpui::Pixels>)>,
}

impl State {
    pub fn new(channel: Id) -> Self {
        Self {
            channel,
            question: None,
            answers: vec![AnswerSlot::default(), AnswerSlot::default()],
            duration: 3,
            multi: false,
            list_open: false,
            sending: false,
            scheduled: None,
            question_subscription: None,
            emoji_menu: None,
        }
    }
}

pub fn prepare<H: 'static>(s: &mut State, window: &mut Window, cx: &mut Context<H>) {
    if s.question.is_none() {
        let ph = phoenix_i18n::t!("poll.question_ph");
        let q = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 5).placeholder(ph));
        q.update(cx, |st, cx| st.focus(window, cx));
        s.question_subscription = Some(cx.observe(&q, |_, _, cx| cx.notify()));
        s.question = Some(q);
    }
    for a in s.answers.iter_mut().filter(|a| a.input.is_none()) {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(phoenix_i18n::t!("poll.answer_ph")));
        a.subscription = Some(cx.observe(&input, |_, _, cx| cx.notify()));
        a.input = Some(input);
    }
}

pub fn clear_emoji(index: usize) {
    update(|s| {
        s.emoji_menu = None;
        if let Some(slot) = s.answers.get_mut(index) {
            slot.emoji = None;
        }
    });
}

fn emoji_menu<H: PollHost>(at: (usize, gpui::Point<gpui::Pixels>), cx: &mut Context<H>) -> AnyElement {
    use phoenix_ui_kit::context_menu::{self, MenuItem};
    let (i, pos) = at;
    let replace = cx.entity();
    let remove = cx.entity();
    let close = cx.entity();
    context_menu::render_anchored_at(
        pos,
        gpui::Anchor::TopLeft,
        vec![
            MenuItem::action(phoenix_i18n::t!("poll.emoji_replace"), None, move |_, w, cx| {
                update(|s| s.emoji_menu = None);
                replace.update(cx, |a, cx| a.open_poll_emoji_picker(i, w, cx));
            }),
            MenuItem::danger(phoenix_i18n::t!("poll.emoji_remove"), None, move |_, _, cx| {
                clear_emoji(i);
                remove.update(cx, |_, cx| cx.notify());
            }),
        ],
        std::rc::Rc::new(move |_, cx| {
            update(|s| s.emoji_menu = None);
            close.update(cx, |_, cx| cx.notify());
        }),
        40,
    )
}

pub fn pick_emoji(index: usize, emoji: AnswerEmoji) {
    update(|s| {
        if let Some(slot) = s.answers.get_mut(index) {
            slot.emoji = Some(emoji);
        }
    });
}

pub fn duration_label(hours: u32) -> SharedString {
    let n = |k: &str, v: u32| phoenix_i18n::t!(k, n = v);
    match hours {
        1 => n("poll.dur_hour_one", 1),
        h if h < 72 => n("poll.dur_hours", h),
        72 => n("poll.dur_days", 3),
        168 => n("poll.dur_week_one", 1),
        h => n("poll.dur_weeks", h / 168),
    }
}

pub fn update(f: impl FnOnce(&mut State)) {
    slot::with(f);
}

fn label(t: SharedString) -> gpui::Div {
    div().mb(z(8.)).text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(t)
}

fn field_box() -> gpui::Div {
    div()
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::INPUT_BORDER_DEFAULT)))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .flex()
        .items_center()
        .text_size(z(16.))
}

pub fn question_is_valid(question: &str) -> bool {
    !question.trim().is_empty() && question.chars().count() <= MAX_QUESTION
}

pub fn render<H: PollHost>(s: &State, cx: &mut Context<H>) -> AnyElement {
    let question = s.question.as_ref().map(|q| q.read(cx).value()).unwrap_or_default();
    let qlen = question.chars().count();
    let can_post = !s.sending
        && question_is_valid(&question)
        && s.answers.iter().any(|slot| slot.input.as_ref().is_some_and(|input| !input.read(cx).value().trim().is_empty()));
    let mut body = div().pt(z(8.)).flex().flex_col();
    if let Some(q) = &s.question {
        body = body
            .child(label(phoenix_i18n::t!("poll.question")))
            .child(field_box().min_h(z(48.)).py(z(6.)).px(z(10.)).child(div().flex_1().min_w_0().child(Textarea::new(q).appearance(false).bordered(false))))
            .child(
                div()
                    .mt(z(4.))
                    .flex()
                    .justify_end()
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .text_color(c(tok(if qlen > MAX_QUESTION { idx::TEXT_FEEDBACK_CRITICAL } else { idx::TEXT_DEFAULT })))
                    .child(format!("{qlen} / {MAX_QUESTION}")),
            );
    }
    let n = s.answers.len();
    let mut answers = div().mt(z(26.)).flex().flex_col().gap(z(4.)).child(label(phoenix_i18n::t!("poll.answers")).mb(z(4.)));
    for (i, slot) in s.answers.iter().enumerate() {
        let Some(a) = &slot.input else { continue };
        let has_emoji = slot.emoji.is_some();
        let emoji_el = match &slot.emoji {
            Some(e) => phoenix_media::emoji::emoji_element(&e.token(), 18. * phoenix_theme::zoom()),
            None => gpui::svg().path(icons::path("emoji")).size(z(18.)).text_color(c(tok(idx::INTERACTIVE_ICON_DEFAULT))).into_any_element(),
        };
        answers = answers.child(
            field_box()
                .id(("poll-answer-field", i))
                .h(z(40.))
                .px(z(4.))
                .gap(z(4.))
                .child(
                    div()
                        .id(("poll-answer-emoji", i))
                        .w(z(38.))
                        .h(z(18.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .child(emoji_el)
                        .a11y_button(|| phoenix_i18n::t!("a11y.choose_emoji"))
                        .on_click(cx.listener(move |a, ev: &gpui::ClickEvent, w, cx| {
                            if has_emoji {
                                update(|s| s.emoji_menu = Some((i, ev.position())));
                                cx.notify();
                            } else {
                                a.open_poll_emoji_picker(i, w, cx);
                            }
                        })),
                )
                .child(div().flex_1().min_w_0().child(Input::new(a).appearance(false).bordered(false)))
                .child(
                    div()
                        .id(("poll-answer-del", i))
                        .size(z(32.))
                        .rounded(z(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(c(tok(idx::CONTROL_ICON_ONLY_BACKGROUND_HOVER))))
                        .child(gpui::svg().path(icons::path("chat/trash")).size(z(16.)).text_color(c(tok(idx::TEXT_STRONG))))
                        .tooltip(tip(phoenix_i18n::t!("poll.remove_answer", n = i + 1)))
                        .a11y_button(|| phoenix_i18n::t!("poll.remove_answer", n = i + 1))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            update(|s| {
                                if s.answers.len() > 1 && i < s.answers.len() {
                                    s.answers.remove(i);
                                }
                            });
                            cx.notify();
                        })),
                ),
        );
    }
    if n < MAX_ANSWERS {
        answers = answers.child(
            div().flex().justify_end().child(button_icon("poll-add-answer", "plus", phoenix_i18n::t!("poll.add_answer"), BtnKind::Secondary).on_click(cx.listener(
                |_, _, _, cx| {
                    update(|s| s.answers.push(AnswerSlot::default()));
                    cx.notify();
                },
            ))),
        );
    }
    body = body.child(answers);
    let dur = s.duration;
    let mut duration = div()
        .mt(z(18.))
        .relative()
        .flex()
        .flex_col()
        .child(label(phoenix_i18n::t!("poll.duration")))
        .child(select_field("poll-duration", phoenix_i18n::t!("poll.duration"), duration_label(DURATIONS[dur])).on_click(cx.listener(|_, _, _, cx| {
            update(|s| s.list_open = !s.list_open);
            cx.notify();
        })));
    if s.list_open {
        let mut list = div()
            .mt(z(4.))
            .p(z(4.))
            .rounded(z(8.))
            .border_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)))
            .flex()
            .flex_col();
        for (k, h) in DURATIONS.iter().enumerate() {
            list = list.child(
                div()
                    .id(("poll-dur", k))
                    .h(z(36.))
                    .px(z(8.))
                    .rounded(z(4.))
                    .flex()
                    .items_center()
                    .text_size(z(16.))
                    .text_color(c(tok(idx::TEXT_STRONG)))
                    .when(k == dur, |d| d.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
                    .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
                    .cursor_pointer()
                    .child(duration_label(*h))
                    .a11y_selected(gpui::Role::ListBoxOption, k == dur, || duration_label(*h).to_string().into())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        update(|s| {
                            s.duration = k;
                            s.list_open = false;
                        });
                        cx.notify();
                    })),
            );
        }
        duration = duration.child(list);
    }
    body = body.child(duration);
    let multi = s.multi;
    let scheduled = s.scheduled;
    let footer = div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .child(checkbox_option("poll-multi", phoenix_i18n::t!("poll.allow_multi"), multi).on_click(cx.listener(|_, _, _, cx| {
            update(|s| s.multi = !s.multi);
            cx.notify();
        })))
        .child(
            div()
                .flex()
                .gap(z(8.))
                .child(
                    button("poll-schedule", SharedString::default(), if scheduled.is_some() { BtnKind::Active } else { BtnKind::Secondary })
                        .a11y_button(|| H::poll_schedule_label(scheduled))
                        .w(z(40.))
                        .min_w(z(40.))
                        .px(z(0.))
                        .child(gpui::svg().path(icons::path("inbox/schedule")).size(z(20.)).text_color(c(tok(if scheduled.is_some() {
                            idx::CONTROL_CONNECTED_TEXT_DEFAULT
                        } else {
                            idx::CONTROL_SECONDARY_TEXT_DEFAULT
                        }))))
                        .tooltip(tip(H::poll_schedule_label(scheduled)))
                        .on_click(cx.listener(|a, _, _, cx| a.open_poll_schedule(cx))),
                )
                .child(
                    button("poll-post", phoenix_i18n::t!("poll.post"), BtnKind::Primary)
                        .min_w(z(100.))
                        .when(!can_post, |b| b.opacity(0.5).cursor_not_allowed())
                        .when(can_post, |b| b.on_click(cx.listener(|a, _, _, cx| a.submit_poll(cx)))),
                ),
        );
    let body = body.children(s.emoji_menu.map(|m| emoji_menu(m, cx)));
    card(480., phoenix_i18n::t!("poll.create_title"), None, body.into_any_element(), Some(footer.into_any_element()), cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poll_question_validates_what_the_counter_displays() {
        assert!(!question_is_valid(" \n\t "));
        assert!(question_is_valid(&"é".repeat(MAX_QUESTION)));
        assert!(!question_is_valid(&format!(" {}", "é".repeat(MAX_QUESTION))));
    }

    #[test]
    fn durations_match_the_client_list() {
        assert_eq!(DURATIONS[State::new(Id(1)).duration], 24);
        let labels: Vec<String> = DURATIONS.iter().map(|h| duration_label(*h).to_string()).collect();
        assert_eq!(labels.len(), 7);
        assert!(labels[3].starts_with("24"));
        assert!(labels[6].starts_with('2'));
    }

    #[test]
    fn answer_emoji_token_formats_unicode_and_custom() {
        let u = AnswerEmoji { id: None, name: "🔥".into(), animated: false };
        assert_eq!(u.token(), "🔥");
        let c = AnswerEmoji { id: Some(Id(42)), name: "party".into(), animated: true };
        assert_eq!(c.token(), "<a:party:42>");
    }
}
