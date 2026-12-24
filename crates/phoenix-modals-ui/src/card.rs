use std::rc::Rc;

use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use gpui::Entity;
use gpui_component::input::{Input, InputState, Textarea, TextareaState};
use phoenix_host::AppHost;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::tag::Tag as _;
use phoenix_ui_kit::modal::Action;

pub fn close_action<H: AppHost>(cx: &mut Context<H>) -> Action {
    let e = cx.entity();
    Rc::new(move |_, cx| {
        e.update(cx, |h, cx| h.close_modal(cx));
    })
}

pub fn strong_ranges(s: &str) -> (String, Vec<std::ops::Range<usize>>) {
    if s.matches("**").count() % 2 == 1 {
        return (s.to_owned(), Vec::new());
    }
    let mut out = String::new();
    let mut ranges = Vec::new();
    for (i, part) in s.split("**").enumerate() {
        let start = out.len();
        out.push_str(part);
        if i % 2 == 1 {
            ranges.push(start..out.len());
        }
    }
    (out, ranges)
}

pub fn strong_marked(s: &str) -> gpui::StyledText {
    let (text, ranges) = strong_ranges(s);
    gpui::StyledText::new(text).with_highlights(
        ranges.into_iter().map(|r| (r, gpui::HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() })),
    )
}

pub fn card<H: AppHost>(width: f32, title: SharedString, subtitle: Option<SharedString>, body: AnyElement, footer: Option<AnyElement>, cx: &mut Context<H>) -> AnyElement {
    card_with(width, title, subtitle, body, footer, close_action(cx))
}

pub fn card_with(width: f32, title: SharedString, subtitle: Option<SharedString>, body: AnyElement, footer: Option<AnyElement>, close: Action) -> AnyElement {
    card_rich(width, title, subtitle.map(|s| strong_marked(&s).into_any_element()), body, footer, close)
}

pub fn card_max<H: AppHost>(width: f32, max_h: f32, title: SharedString, body: AnyElement, cx: &mut Context<H>) -> AnyElement {
    card_sized(width, max_h, title, None, body, None, close_action(cx))
}

pub fn card_rich(width: f32, title: SharedString, subtitle: Option<AnyElement>, body: AnyElement, footer: Option<AnyElement>, close: Action) -> AnyElement {
    card_sized(width, 720., title, subtitle, body, footer, close)
}

pub fn card_bare(width: f32, backdrop: AnyElement, body: AnyElement, footer: Option<AnyElement>, close: Action) -> AnyElement {
    card_inner(width, 720., Err(backdrop), body, footer, close, false)
}

pub fn card_sized(
    width: f32,
    max_h: f32,
    title: SharedString,
    subtitle: Option<AnyElement>,
    body: AnyElement,
    footer: Option<AnyElement>,
    close: Action,
) -> AnyElement {
    card_inner(width, max_h, Ok((title, subtitle)), body, footer, close, false)
}

pub fn card_scrolling(width: f32, max_h: f32, title: SharedString, body: AnyElement, footer: Option<AnyElement>, close: Action, scrolls: bool) -> AnyElement {
    card_inner(width, max_h, Ok((title, None)), body, footer, close, scrolls)
}

fn card_inner(
    width: f32,
    max_h: f32,
    head: Result<(SharedString, Option<AnyElement>), AnyElement>,
    body: AnyElement,
    footer: Option<AnyElement>,
    close: Action,
    scrolls: bool,
) -> AnyElement {
    let hair = phoenix_ui_kit::viewport::hairline_css();
    let close2 = close.clone();
    let (head, backdrop) = match head {
        Ok(h) => (Some(h), None),
        Err(b) => (None, Some(b)),
    };
    let bare = backdrop.is_some();
    let el = div()
        .relative()
        .when(bare, |d| d.overflow_hidden())
        .children(backdrop)
        .w(z(width))
        .max_h(z(max_h))
        .min_h_0()
        .rounded(z(12.))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow(vec![gpui::BoxShadow {
            color: gpui::hsla(0., 0., 0., 0.24),
            offset: gpui::point(z(0.), z(12.)),
            blur_radius: z(24.),
            spread_radius: z(0.),
            inset: false,
        }])
        .pt(z(8.))
        .pb(z(16.))
        .flex()
        .flex_col()
        .node_opt("card", phoenix_ui_kit::tag::id_for(|| match &head {
            Some((t, _)) => format!("modal-{}", phoenix_ui_kit::tag::slug(t)),
            None => "modal-bare".into(),
        }))
        .children(head.map(|(title, subtitle)| {
            let tid = phoenix_ui_kit::tag::id_for(|| format!("modal-title-{}", phoenix_ui_kit::tag::slug(&title)));
            div()
                .flex_none()
                .pt(z(16.))
                .px(z(24.))
                .pb(z(8.))
                .flex()
                .flex_col()
                .gap(z(8.))
                .node("header", || "modal-header".into())
                .child(div().pr(z(36.)).child(div().text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).node_opt("heading", tid).node("heading", || "modal-title".into()).child(title)))
                .children(subtitle.map(|s| div().text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_SUBTLE))).node("text", || "modal-subtitle".into()).child(s)))
        }))
        .child(div().flex_none().h(z(16.)).when(scrolls, |d| d.h(z(16. + hair)).border_b(z(hair)).border_color(c(tok(idx::BORDER_SUBTLE)))))
        .child(div().id("amodal-body").px(z(24.)).flex().flex_col().flex_shrink_1().min_h_0().overflow_y_scroll().text_size(z(16.)).text_color(c(tok(idx::TEXT_DEFAULT))).node("region", || "modal-body".into()).child(body))
        .child(div().flex_none().h(z(8.)).when(scrolls, |d| d.h(z(8. + hair)).border_t(z(hair)).border_color(c(tok(idx::BORDER_SUBTLE)))))
        .children(footer.map(|f| div().flex_none().pt(z(16.)).px(z(24.)).pb(z(8.)).flex().gap(z(8.)).justify_end().node("footer", || "modal-footer".into()).child(f)))
        .child(
            phoenix_ui_kit::a11y::named(div().id("amodal-close"), gpui::Role::Button, || phoenix_i18n::t!("common.close"))
                .absolute()
                .top(z(8.))
                .right(z(8.))
                .size(z(40.))
                .rounded(z(8.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .node("button", || "modal-close".into())
                .hover(|s| s.bg(c(tok(idx::CONTROL_ICON_ONLY_BACKGROUND_HOVER))))
                .on_click(move |_, w, cx| close(w, cx))
                .child(gpui::svg().path(phoenix_theme::icons::path("close")).size(z(20.)).text_color(c(tok(idx::CONTROL_ICON_ONLY_ICON_DEFAULT)))),
        );
    phoenix_ui_kit::modal::frame("amodal-backdrop", close2, el)
}

pub fn sub_frame(id: &'static str, width: f32, title: SharedString, body: AnyElement, footer: AnyElement, close: Action) -> AnyElement {
    let c2 = close.clone();
    let card = div()
        .relative()
        .w(z(width))
        .max_h(z(720.))
        .rounded(z(12.))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .pt(z(8.))
        .pb(z(16.))
        .flex()
        .flex_col()
        .child(div().pt(z(16.)).px(z(24.)).pb(z(8.)).pr(z(60.)).node("header", || "modal-header".into()).child(crate::settings_form::text(title, 20., 24., idx::TEXT_STRONG).font_weight(FontWeight::SEMIBOLD).node("heading", || "modal-title".into())))
        .child(body)
        .child(div().pt(z(16.)).px(z(24.)).pb(z(8.)).flex().gap(z(8.)).node("footer", || "modal-footer".into()).child(footer))
        .child(
            phoenix_ui_kit::a11y::named(div().id(SharedString::from(format!("{id}-x"))), gpui::Role::Button, || phoenix_i18n::t!("common.close"))
                .absolute()
                .top(z(8.))
                .right(z(8.))
                .size(z(40.))
                .rounded(z(8.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .node("button", || "modal-close".into())
                .hover(|s| s.bg(c(tok(idx::CONTROL_ICON_ONLY_BACKGROUND_HOVER))))
                .on_click(move |_, w, cx| close(w, cx))
                .child(gpui::svg().path(phoenix_theme::icons::path("close")).flex_none().size(z(20.)).text_color(c(tok(idx::CONTROL_ICON_ONLY_ICON_DEFAULT)))),
        );
    div()
        .id(SharedString::from(format!("{id}-scrim")))
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .bg(c(tok(idx::BACKGROUND_SCRIM)))
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(gpui::MouseButton::Left, move |_, w, cx| c2(w, cx))
        .child(div().id(SharedString::from(format!("{id}-card"))).occlude().on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(card))
        .into_any_element()
}

pub fn input_box(i: &Entity<InputState>) -> gpui::Div {
    input_box_named(i, None)
}

pub fn input_box_named(i: &Entity<InputState>, name: Option<SharedString>) -> gpui::Div {
    let mut input = Input::new(i).appearance(false).bordered(false).px(z(0.)).text_size(z(16.)).line_height(z(20.));
    if let Some(name) = name {
        input = input.aria_label(name);
    }
    div()
        .h(z(40.))
        .px(z(12.))
        .rounded(z(8.))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .border_1()
        .border_color(c(tok(idx::INPUT_BORDER_DEFAULT)))
        .flex()
        .items_center()
        .text_size(z(16.))
        .child(input)
}

pub fn area_box(a: &Entity<TextareaState>, rows: usize) -> gpui::Div {
    area_box_named(a, rows, None)
}

pub fn area_box_named(a: &Entity<TextareaState>, rows: usize, name: Option<SharedString>) -> gpui::Div {
    let mut area = Textarea::new(a).appearance(false).bordered(false);
    if let Some(name) = name {
        area = area.aria_label(name);
    }
    div()
        .h(z(rows as f32 * 20.8 + 24.))
        .px(z(10.))
        .py(z(12.))
        .rounded(z(8.))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .border_1()
        .border_color(c(tok(idx::INPUT_BORDER_DEFAULT)))
        .text_size(z(16.))
        .child(area)
}

#[cfg(test)]
mod tests {
    #[test]
    fn strong_markers_in_subtitles() {
        let (t, r) = super::strong_ranges("Ce lien essaie d'ouvrir **une application sur ton appareil**");
        assert_eq!(t, "Ce lien essaie d'ouvrir une application sur ton appareil");
        assert_eq!(r, vec![24..t.len()]);
        assert_eq!(super::strong_ranges("a ** b"), ("a ** b".to_owned(), vec![]));
        assert_eq!(super::strong_ranges("plain"), ("plain".to_owned(), vec![]));
    }
}
