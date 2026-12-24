use phoenix_ui_kit::a11y::A11yExt as _;
use chrono::{Duration, Local};
use gpui::{AnyElement, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use gpui_component::input::{Input, InputState};

pub use phoenix_backend::types::status::{CHOICES, ClearAfter, EXPIRES_KEY, MAX_LEN, STEPS, StatusDraft, StatusEmoji, default_clear_after, draft};
use phoenix_host::AppHost;
use phoenix_i18n::{clock, t};
use phoenix_media::emoji::emoji_element;
use phoenix_theme::{c, generated::idx, icons, tok, z, zoom};
use phoenix_ui_kit::{
    controls::{BtnKind, button},
    emoji_text::status_label,
    tag::Tag as _,
};

use crate::card::card;

pub trait CustomStatusHost: AppHost {
    fn with_custom_status(&mut self, f: &mut dyn FnMut(&mut CustomStatus));
    fn custom_status_preview(&self, text: &str, emoji: Option<&StatusEmoji>) -> AnyElement;
    fn open_status_emoji_picker(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn status_anchor_probe() -> AnyElement;
    fn save_custom_status(&mut self, cx: &mut Context<Self>);
}

pub struct CustomStatus {
    pub input: Option<Entity<InputState>>,
    pub initial: String,
    pub clear_after: ClearAfter,
    pub select_open: bool,
    pub emoji: Option<StatusEmoji>,
}

fn tk(i: usize) -> gpui::Hsla {
    c(tok(i))
}

fn when_label(d: Duration, tomorrow_key: &str, today_key: &str) -> SharedString {
    let now = Local::now();
    let at = now + d;
    let time = clock(at);
    if at.date_naive() == now.date_naive() { t!(today_key, time = time) } else { t!(tomorrow_key, time = time) }
}

pub fn selected_label(c: ClearAfter) -> SharedString {
    match c.duration() {
        Some(d) => when_label(d, "cstatus.clear_tomorrow_at", "cstatus.clear_at"),
        None => t!("cstatus.dont_clear"),
    }
}

pub fn option_label(c: ClearAfter) -> SharedString {
    let span = match c {
        ClearAfter::Today => t!("cstatus.hours", n = 24),
        ClearAfter::Hours4 => t!("cstatus.hours", n = 4),
        ClearAfter::Hours1 => t!("cstatus.hour", n = 1),
        ClearAfter::Minutes30 => t!("cstatus.minutes", n = 30),
        ClearAfter::Never => return t!("cstatus.dont_clear"),
    };
    let when = c.duration().map(|d| when_label(d, "cstatus.tomorrow_at", "cstatus.at")).unwrap_or_default();
    format!("{span} ({when})").into()
}

pub fn prepare(s: &mut CustomStatus, mk: &mut dyn FnMut(SharedString, &str, bool) -> Entity<InputState>) {
    if s.input.is_none() {
        let initial = s.initial.clone();
        s.input = Some(mk(t!("cstatus.placeholder"), &initial, true));
    }
}

pub fn bubble(text: &str, emoji: Option<&StatusEmoji>) -> gpui::Div {
    div()
        .absolute()
        .left(z(105.))
        .top(z(98.))
        .right(z(14.))
        .px(z(12.))
        .py(z(4.))
        .rounded(z(16.))
        .border_1()
        .border_color(tk(idx::BORDER_MUTED))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGHEST))
        .shadow_sm()
        .overflow_hidden()
        .text_ellipsis()
        .whitespace_nowrap()
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(tk(if text.is_empty() && emoji.is_none() { idx::TEXT_MUTED } else { idx::TEXT_STRONG }))
        .child(match (emoji, text.is_empty()) {
            (None, true) => t!("cstatus.placeholder").into_any_element(),
            (None, false) => SharedString::from(text.to_owned()).into_any_element(),
            (Some(e), _) => {
                let line = if text.is_empty() { e.token() } else { format!("{} {text}", e.token()) };
                status_label(line.into(), 14.)
            }
        })
}

pub fn render<H: CustomStatusHost>(app: &H, s: &CustomStatus, cx: &mut Context<H>) -> AnyElement {
    let text = s.input.as_ref().map(|i| i.read(cx).value().to_string()).unwrap_or_default();
    let has = !text.is_empty() || s.emoji.is_some();
    let field = div()
        .mt(z(4.))
        .relative()
        .h(z(46.))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::INPUT_BORDER_DEFAULT))
        .bg(tk(idx::INPUT_BACKGROUND_DEFAULT))
        .flex()
        .items_center()
        .pl(z(48.))
        .pr(z(36.))
        .text_size(z(16.))
        .text_color(tk(idx::TEXT_DEFAULT))
        .children(s.input.as_ref().map(|i| div().flex_1().min_w_0().child(Input::new(i).appearance(false).bordered(false).aria_label(phoenix_i18n::t!("a11y.custom_status")))))
        .child(
            div()
                .id("cstatus-emoji")
                .absolute()
                .left_0()
                .top_0()
                .h(z(46.))
                .w(z(42.))
                .pl(z(4.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .node("button", || "cstatus-emoji".into())
                .a11y_button(|| phoenix_i18n::t!("a11y.choose_emoji"))
                .on_click(cx.listener(|a, _, w, cx| a.open_status_emoji_picker(w, cx)))
                .child(H::status_anchor_probe())
                .child(match &s.emoji {
                    Some(e) => emoji_element(&e.token(), 24. * zoom()),
                    None => gpui::svg().path(icons::path("emoji")).size(z(24.)).text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT)).into_any_element(),
                }),
        )
        .when(has, |d| {
            d.child(
                div()
                    .id("cstatus-clear")
                    .absolute()
                    .right_0()
                    .top_0()
                    .h(z(46.))
                    .w(z(40.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .opacity(0.6)
                    .hover(|st| st.opacity(1.))
                    .node("button", || "cstatus-clear".into())
                    .a11y_button(|| phoenix_i18n::t!("common.delete"))
                    .on_click(cx.listener(|a, _, w, cx| {
                        a.with_custom_status(&mut |s| {
                            s.emoji = None;
                            if let Some(i) = s.input.clone() {
                                i.update(cx, |st, cx| st.set_value("", w, cx));
                            }
                        });
                        cx.notify();
                    }))
                    .child(gpui::svg().path(icons::path("settings/circle-x")).size(z(16.)).text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))),
            )
        });
    let body = div()
        .flex()
        .flex_col()
        .child(div().mt(z(8.)).mb(z(36.)).w_full().flex().items_center().justify_center().child(app.custom_status_preview(&text, s.emoji.as_ref())))
        .child(
            div()
                .mb(z(20.))
                .relative()
                .child(div().w_full().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).child(t!("cstatus.label")))
                .child(field),
        );
    let spoken = selected_label(s.clear_after);
    let select = div()
        .id("cstatus-clear-after")
        .relative()
        .ml(z(-12.))
        .h(z(40.))
        .px(z(12.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .gap(z(4.))
        .cursor_pointer()
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::MEDIUM)
        .node("field", || "cstatus-clear-after".into())
        .text_color(tk(idx::TEXT_DEFAULT))
        .hover(|st| st.bg(tk(idx::BACKGROUND_MOD_SUBTLE)))
        .a11y_combo(|| phoenix_ui_kit::a11y::titled(&t!("cstatus.clear_after"), &spoken), || spoken.clone())
        .on_click(cx.listener(|a, _, _, cx| {
            a.with_custom_status(&mut |s| s.select_open = !s.select_open);
            cx.notify();
        }))
        .child(selected_label(s.clear_after))
        .child(gpui::svg().path(icons::path("chevron")).size(z(16.)).text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT)))
        .when(s.select_open, |d| d.child(clear_after_menu(s.clear_after, cx)));
    let save = button("cstatus-save", t!("cstatus.save"), BtnKind::Primary).node("button", || "modal-primary-btn".into()).on_click(cx.listener(|a, _, _, cx| a.save_custom_status(cx)));
    let footer = div().w_full().flex().items_center().justify_between().child(select).child(save);
    card(480., t!("cstatus.title"), None, body.into_any_element(), Some(footer.into_any_element()), cx)
}

fn clear_after_menu<H: CustomStatusHost>(current: ClearAfter, cx: &mut Context<H>) -> AnyElement {
    let mut menu = div()
        .id("cstatus-clear-menu")
        .occlude()
        .absolute()
        .bottom(z(44.))
        .left_0()
        .p(z(8.))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGHER))
        .shadow_lg()
        .flex()
        .flex_col()
        .child(div().min_w(z(200.)).px(z(8.)).py(z(8.)).text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_MUTED)).child(t!("cstatus.clear_after")));
    for (n, ch) in CHOICES.into_iter().enumerate() {
        let sel = ch == current;
        let spoken = selected_label(ch);
        menu = menu.child(
            div()
                .id(("cstatus-opt", n))
                .min_w(z(200.))
                .px(z(8.))
                .py(z(8.))
                .rounded(z(4.))
                .flex()
                .justify_between()
                .gap(z(8.))
                .cursor_pointer()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tk(idx::TEXT_STRONG))
                .hover(|st| st.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
                .a11y_selected(gpui::Role::ListBoxOption, sel, || spoken.clone())
                .on_click(cx.listener(move |a, _, _, cx| {
                    a.with_custom_status(&mut |s| {
                        s.clear_after = ch;
                        s.select_open = false;
                    });
                    cx.notify();
                }))
                .child(option_label(ch))
                .when(sel, |d| d.child(gpui::svg().path(icons::path("check")).size(z(18.)).text_color(tk(idx::BRAND_500)))),
        );
    }
    gpui::deferred(menu).with_priority(30).into_any_element()
}
