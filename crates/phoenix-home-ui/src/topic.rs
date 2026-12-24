use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, FontWeight, IntoElement, MouseButton, ParentElement, Styled, div, prelude::*};
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};

use crate::{host::FriendsHost, state::Overlay};

pub fn render<H: FriendsHost>(app: &H, ch: Id, cx: &mut Context<H>) -> AnyElement {
    let Some(channel) = app.channel(ch) else { return div().into_any_element() };
    let topic = channel.topic.clone().unwrap_or_default();
    let e = cx.entity();
    let close: phoenix_ui_kit::modal::Action = std::rc::Rc::new(move |_, cx| e.update(cx, |a, cx| a.close_overlay(cx)));
    let close2 = close.clone();
    let card = div()
        .id("topic-popout")
        .relative()
        .w(z(480.))
        .max_h(z(720.))
        .rounded(z(12.))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .pt(z(8.))
        .pb(z(16.))
        .flex()
        .flex_col()
        .child(
            div()
                .pt(z(16.))
                .px(z(24.))
                .pb(z(8.))
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(
                    div()
                        .pr(z(40.))
                        .text_size(z(20.))
                        .line_height(z(24.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(tok(idx::TEXT_STRONG)))
                        .child(phoenix_i18n::t!("topic.title")),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(z(4.))
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .text_color(c(tok(idx::TEXT_SUBTLE)))
                        .child(phoenix_ui_kit::icon::icon(H::channel_icon(channel.kind), 18. * phoenix_theme::zoom(), c(tok(idx::TEXT_SUBTLE))))
                        .child(div().min_w_0().text_ellipsis().child(phoenix_ui_kit::emoji_text::label(channel.name.clone(), 16.))),
                ),
        )
        .child(
            phoenix_ui_kit::scrollbar::host(phoenix_ui_kit::scrollbar::Bar::Auto)
                .mt(z(16.))
                .mb(z(8.))
                .min_h_0()
                .child(
                    div()
                        .id("topic-text")
                        .min_h_0()
                        .pl(z(24.))
                        .pr(z(16.))
                        .overflow_y_scroll()
                        .track_scroll(&phoenix_ui_kit::scrollbar::handle("topic-text"))
                        .text_size(z(16.))
                        .line_height(z(22.))
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .child(app.markdown(&topic)),
                )
                .children(phoenix_ui_kit::scrollbar::bar_for("topic-text", phoenix_ui_kit::scrollbar::Bar::Auto)),
        )
        .child(
            div()
                .id("topic-close")
                .absolute()
                .top(z(8.))
                .right(z(8.))
                .size(z(40.))
                .rounded(z(8.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(c(tok(idx::CONTROL_ICON_ONLY_BACKGROUND_HOVER))))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .a11y_button(|| phoenix_i18n::t!("common.close"))
                .on_click(move |_, w, cx| close(w, cx))
                .child(gpui::svg().path(phoenix_theme::icons::path("close")).size(z(20.)).text_color(c(tok(idx::CONTROL_ICON_ONLY_ICON_DEFAULT)))),
        );
    phoenix_ui_kit::modal::frame("topic-backdrop", close2, card)
}

pub fn on_click<H: FriendsHost>(app: &H, cx: &mut Context<H>) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static {
    let ch = app.selected_channel();
    cx.listener(move |a, _, _, cx| {
        if let Some(ch) = ch {
            a.show_overlay(Overlay::Topic(ch), cx);
        }
    })
}
