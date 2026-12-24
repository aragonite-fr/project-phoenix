use gpui::{Animation, AnimationExt as _, AnyElement, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString, Styled, div};
use phoenix_theme::{c, generated::idx, tok, z};

pub fn toast(t: SharedString) -> AnyElement {
    let card = div()
        .max_w(z(440.))
        .p(z(12.))
        .rounded(z(12.))
        .border_1()
        .border_color(c(tok(idx::BORDER_NORMAL)))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHEST)))
        .shadow(crate::shadow::shadow_high())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(8.))
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(div().line_clamp(4).child(t.clone())),
        );
    gpui::deferred(
        div()
            .absolute()
            .top(z(8.))
            .left_0()
            .w_full()
            .px(z(8.))
            .flex()
            .justify_center()
            .child(card)
            .with_animation(gpui::ElementId::Name(format!("toast-{t}").into()), Animation::new(std::time::Duration::from_millis(300)), |d, p| {
                d.opacity(p).mt(z(-40. * (1. - p)))
            }),
    )
    .with_priority(30)
    .into_any_element()
}
