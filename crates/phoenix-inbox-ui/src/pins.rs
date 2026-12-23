use gpui::{AnyElement, Context, FontWeight, ParentElement, Styled, div, prelude::*};
use phoenix_host::AppHost;
use phoenix_model::{Id, Message};
use phoenix_theme::{generated::idx, m, z};
use phoenix_ui_kit::{
    scrollbar,
    shadow::popout_shadow,
    tag::Tag as _,
    tokens::{named, tk},
};

use crate::{
    cards::cozy_message,
    parts::{hdr_right, loading_spinner, sm_icon_button, sm_text_button},
};

pub trait PinsHost: AppHost {
    fn pins_view(&self) -> Option<(Id, bool, &[Message])>;
    fn request_pin_message(&mut self, channel: Id, m: Message, skip_confirm: bool, cx: &mut Context<Self>);
    fn close_header_popouts_outside(&mut self, cx: &mut Context<Self>) -> bool;
    fn inbox_bell_open() -> bool;
}

thread_local! {
    static PIN_BUTTON: std::cell::Cell<Option<(gpui::Bounds<gpui::Pixels>, gpui::Size<gpui::Pixels>)>> = const { std::cell::Cell::new(None) };
}

pub fn note_pin_button(b: gpui::Bounds<gpui::Pixels>, viewport: gpui::Size<gpui::Pixels>) {
    PIN_BUTTON.with(|c| c.set(Some((b, viewport))));
}

fn pin_button_right() -> Option<gpui::Pixels> {
    PIN_BUTTON.with(|c| c.get()).map(|(b, vp)| (vp.width - b.right()).max(gpui::px(0.)))
}

fn pins_max_h() -> gpui::DefiniteLength {
    PIN_BUTTON.with(|c| c.get()).map_or(gpui::relative(0.8), |(_, vp)| (vp.height * 0.8).into())
}

pub fn pins_popout<H: PinsHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let (ch, loading, msgs) = app.pins_view()?;
    let is_dm = app.channel(ch).is_some_and(|c| c.guild.is_none());
    let mut list = div()
        .id("pins-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&scrollbar::handle("pins-list"))
        .pt(z(8.))
        .pl(z(8.))
        .flex()
        .flex_col();
    let mut footer = None;
    if loading {
        list = list.child(loading_spinner(msgs.is_empty()));
    } else if msgs.is_empty() {
        list = list.child(
            div()
                .mt(z(8.))
                .mb(z(32.))
                .flex()
                .flex_col()
                .items_center()
                .child(div().size(z(120.)).rounded_full().bg(tk(idx::BACKGROUND_MOD_STRONG)).flex().items_center().justify_center().child(named("pin", 56., tk(idx::INTERACTIVE_TEXT_DEFAULT))))
                .child(div().mt(z(20.)).text_center().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_DEFAULT)).child(phoenix_i18n::t!("pins.empty_line1")))
                .child(div().text_center().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_DEFAULT)).child(phoenix_i18n::t!("pins.empty_line2"))),
        );
        footer = Some(
            div()
                .flex_none()
                .p(z(16.))
                .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
                .child(
                    div()
                        .py(z(10.))
                        .text_center()
                        .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_FEEDBACK_POSITIVE)).child(phoenix_i18n::t!("inbox.protip")))
                        .child(div().text_size(z(14.)).line_height(z(16.)).text_color(tk(idx::TEXT_DEFAULT)).child(phoenix_i18n::t!("pins.tip"))),
                ),
        );
    }
    for m in msgs {
        let id = m.id;
        list = list.child(
            div()
                .id(("pin", id.0))
                .group("pin")
                .relative()
                .flex_none()
                .mr(z(4.))
                .mb(z(8.))
                .rounded(z(8.))
                .border_1()
                .border_color(tk(idx::BORDER_SUBTLE))
                .bg(tk(idx::BACKGROUND_SURFACE_HIGHER))
                .overflow_hidden()
                .child(div().ml(z(-4.)).child(cozy_message(app, m, 16., cx)))
                .child(
                    div()
                        .absolute()
                        .top(z(8.))
                        .right(z(8.))
                        .flex()
                        .gap(z(8.))
                        .invisible()
                        .group_hover("pin", |s| s.visible())
                        .child(sm_text_button(("pin-jump", id.0), phoenix_i18n::t!("pins.jump"), false).on_click(cx.listener(move |a, _, _, cx| a.jump_to_message(ch, id, cx))))
                        .child(phoenix_ui_kit::a11y::named(sm_icon_button(("pin-unpin", id.0), "close"), gpui::Role::Button, || phoenix_i18n::t!("msg.unpin")).on_click({
                            let mut m = m.clone();
                            m.pinned = true;
                            cx.listener(move |a, ev: &gpui::ClickEvent, _, cx| {
                                cx.stop_propagation();
                                a.request_pin_message(ch, m.clone(), ev.modifiers().shift, cx)
                            })
                        })),
                ),
        );
    }
    let right = pin_button_right().unwrap_or_else(|| z(if is_dm { hdr_right(2.) } else { hdr_right(1.) }));
    Some(gpui::deferred(
        div()
            .id("pins-popout")
            .debug_selector(|| "pins-popout".into()).tag(|| "pins-popout".into())
                .map(|d| close_on_press_outside(d, cx))
            .absolute()
            .top(z(m::HEADER_H))
            .right(right)
            .w(z(420.))
            .min_h(z(200.))
            .max_h(pins_max_h())
            .rounded(z(8.))
            .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
            .shadow(popout_shadow())
            .occlude()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .flex_none()
                    .p(z(16.))
                    .border_b_1()
                    .border_color(tk(idx::BORDER_SUBTLE))
                    .flex()
                    .items_center()
                    .gap(z(8.))
                    .child(named("pin", 24., tk(idx::INTERACTIVE_TEXT_DEFAULT)))
                    .child(div().text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).child(phoenix_i18n::t!("pins.title"))),
            )
            .child(
                scrollbar::host(scrollbar::Bar::Thin)
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .children(scrollbar::bar_for("pins-list", scrollbar::Bar::Thin)),
            )
            .children(footer),
    )
    .with_priority(10)
    .into_any_element())
}

pub fn close_on_press_outside<H: PinsHost>(el: gpui::Stateful<gpui::Div>, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let app = cx.entity().downgrade();
    el.child(
        gpui::canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                window.on_mouse_event(move |ev: &gpui::MouseDownEvent, phase, _, cx| {
                    if phase != gpui::DispatchPhase::Capture || bounds.contains(&ev.position) || H::inbox_bell_open() {
                        return;
                    }
                    let Some(app) = app.upgrade() else { return };
                    let closed = app.update(cx, |a, cx| a.close_header_popouts_outside(cx));
                    if closed {
                        cx.stop_propagation();
                    }
                });
            },
        )
        .absolute()
        .inset_0(),
    )
}
