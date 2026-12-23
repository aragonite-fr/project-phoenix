use gpui::{AnyElement, FontWeight, Hsla, SharedString, div, prelude::*};
use phoenix_theme::{Palette, c, generated::idx, tok, z};
use phoenix_ui_kit::tooltip::Tipped as _;

pub fn text_button(id: &'static str, label: SharedString, size: f32, line: f32, color: usize) -> gpui::Stateful<gpui::Div> {
    phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Button, || label.clone())
        .flex_none()
        .self_start()
        .cursor_pointer()
        .text_size(z(size))
        .line_height(z(line))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(color)))
        .hover(|s| s.underline())
        .child(label)
}

pub fn gpui_input_bg() -> u32 {
    phoenix_theme::tok(phoenix_theme::generated::idx::INPUT_BACKGROUND_DEFAULT)
}

pub fn action_button(id: (&'static str, u64), name: &str, accept: bool, tip: SharedString) -> gpui::Stateful<gpui::Div> {
    round_button(id, name, c(tok(if accept { idx::ICON_FEEDBACK_POSITIVE } else { idx::ICON_FEEDBACK_CRITICAL })), tip)
}

pub fn round_button(id: (&'static str, u64), name: &str, hover: Hsla, tip: SharedString) -> gpui::Stateful<gpui::Div> {
    let g = SharedString::from(format!("{}-{}", id.0, id.1));
    phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Button, || tip.clone())
        .group(g.clone())
        .size(z(36.))
        .flex_none()
        .rounded_full()
        .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .tip(tip)
        .child(
            gpui::svg()
                .path(phoenix_theme::icons::path(name))
                .size(z(20.))
                .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                .group_hover(g, move |s| s.text_color(hover)),
        )
}

pub fn game_thumb(img: Option<SharedString>, size: f32) -> gpui::Div {
    div().size(z(size)).flex_none().rounded(z(4.)).overflow_hidden().when_some(img, |d, url| d.child(gpui::img(url).size_full()))
}

pub fn multiple_icon() -> AnyElement {
    div()
        .size(z(24.))
        .flex_none()
        .rounded_full()
        .bg(c(tok(idx::BACKGROUND_MOD_NORMAL)))
        .flex()
        .items_center()
        .justify_center()
        .child(gpui::svg().path(phoenix_theme::icons::path("game-controller")).size(z(18.)).text_color(c(tok(idx::PRIMARY_300))))
        .into_any_element()
}

pub fn section_text(t: SharedString, strong: bool) -> gpui::Div {
    let d = div().text_ellipsis();
    if strong {
        d.text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::SEMIBOLD).text_color(c(Palette::TEXT_NORMAL)).child(t)
    } else {
        d.text_size(z(12.)).line_height(z(16.)).text_color(c(Palette::TEXT_MUTED)).child(t)
    }
}
