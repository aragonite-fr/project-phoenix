use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, Hsla, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, svg};
use phoenix_theme::{generated::idx, tok, z};
use phoenix_ui_kit::tag::Tag as _;
use phoenix_ui_kit::tooltip::Tipped as _;

pub fn t(i: usize) -> Hsla {
    phoenix_theme::c_for(tok(i), phoenix_theme::AppTheme::Onyx)
}

pub const POPOUT: &str = "icons/call/popout.svg";

pub const FULLSCREEN: &str = "icons/call/fullscreen.svg";

pub const CAMERA_OFF: &str = "icons/call/camera-off.svg";

pub fn svg_asset(path: &str) -> Option<&'static str> {
    Some(match path {
        POPOUT => concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
            r#"<path d="M14 4h6v6M20 4l-8 8M18 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4"/>"#,
            "</svg>"
        ),
        FULLSCREEN => concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
            r#"<path d="M4 9V5a1 1 0 0 1 1-1h4M15 4h4a1 1 0 0 1 1 1v4M20 15v4a1 1 0 0 1-1 1h-4M9 20H5a1 1 0 0 1-1-1v-4"/>"#,
            "</svg>"
        ),
        CAMERA_OFF => concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="black">"#,
            r#"<path d="M4 5h11a2 2 0 0 1 2 2v2.4l3.6-2.6A1 1 0 0 1 22 7.6v8.8a1 1 0 0 1-1.4.8L17 14.6V17a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z"/>"#,
            r#"<path d="M3 3l18 18" stroke="black" stroke-width="2.4" stroke-linecap="round"/>"#,
            "</svg>"
        ),
        "icons/call/fullscreen-exit.svg" => concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
            r#"<path d="M9 4v4a1 1 0 0 1-1 1H4M20 9h-4a1 1 0 0 1-1-1V4M15 20v-4a1 1 0 0 1 1-1h4M4 15h4a1 1 0 0 1 1 1v4"/>"#,
            "</svg>"
        ),
        "icons/golive/screen.svg" => concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="black">"#,
            r#"<rect x="2" y="3" width="20" height="13" rx="3"/><rect x="11" y="16" width="2" height="4"/><rect x="8" y="19" width="8" height="2" rx="1"/>"#,
            "</svg>"
        ),
        "icons/golive/window.svg" => concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="black">"#,
            r#"<rect x="1" y="3" width="22" height="18" rx="3"/>"#,
            "</svg>"
        ),
        _ => return None,
    })
}

pub fn glyph(path: impl Into<SharedString>, size: f32, color: Hsla) -> gpui::Svg {
    svg().path(path.into()).size(z(size)).flex_none().text_color(color)
}

fn call_node(id: &str) -> String {
    if id.starts_with("call-") { id.to_owned() } else { format!("call-{id}") }
}

pub fn call_key(id: &'static str) -> u64 {
    phoenix_ui_kit::hover::key(("call-btn", id))
}

pub fn anim(id: &'static str, kind: phoenix_theme::icons::lottie_icons::Lottie, on: bool, color: Hsla, fallback: gpui::Svg) -> AnyElement {
    phoenix_ui_kit::hover_icon::icon(call_key(id), kind, on, 20. * phoenix_theme::zoom(), (color, color), || fallback.into_any_element())
}

pub fn named(name: &str, size: f32, color: Hsla) -> gpui::Svg {
    glyph(phoenix_theme::icons::path(name), size, color)
}

pub fn participants_pill(open: bool) -> gpui::Stateful<gpui::Div> {
    let spoken = phoenix_i18n::t!("a11y.participants");
    let white = t(idx::WHITE);
    div()
        .id("call-participants")
        .a11y_button(|| spoken)
        .occlude()
        .h(z(32.))
        .p(z(4.))
        .rounded(z(48.))
        .flex()
        .items_center()
        .bg(t(idx::PRIMARY_630))
        .hover(|s| s.bg(t(idx::PRIMARY_700)))
        .shadow(phoenix_ui_kit::shadow::popout_shadow())
        .node(if open { "button-on" } else { "button" }, || "call-participants".into())
        .cursor_pointer()
        .tip(if open {
            phoenix_i18n::t!("call.hide_members")
        } else {
            phoenix_i18n::t!("call.show_members")
        })
        .child(named(if open { "chevron" } else { "chevron-up" }, 24., white))
        .child(named("members", 24., white).mr(z(4.)))
}

pub fn tile_overlay_button(id: SharedString, icon: &str, tip: SharedString, fade: f32) -> gpui::Stateful<gpui::Div> {
    let spoken = tip.clone();
    div()
        .id(id)
        .a11y_button(|| spoken)
        .flex_none()
        .size(z(32.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .justify_center()
        .opacity(fade)
        .bg(t(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_DEFAULT))
        .hover(|s| s.bg(t(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_HOVER)))
        .tip(tip)
        .child(named(icon, 16., t(idx::CONTROL_OVERLAY_SECONDARY_TEXT_DEFAULT)))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Dark,
    Red,
    Green,
}

pub type CaretClick<H> = std::rc::Rc<dyn Fn(&mut H, gpui::Point<gpui::Pixels>, &mut Context<H>)>;

pub fn center_button<H: 'static>(
    id: &'static str,
    icon: impl IntoElement,
    look: Look,
    caret: bool,
    tip: SharedString,
    on_click: impl Fn(&mut H, &mut Context<H>) + 'static,
    cx: &mut Context<H>,
) -> AnyElement {
    center_button_ex(id, icon, look, caret, None, false, tip, on_click, cx)
}

#[allow(clippy::too_many_arguments)]
pub fn center_button_ex<H: 'static>(
    id: &'static str,
    icon: impl IntoElement,
    look: Look,
    caret: bool,
    on_caret: Option<CaretClick<H>>,
    active: bool,
    tip: SharedString,
    on_click: impl Fn(&mut H, &mut Context<H>) + 'static,
    cx: &mut Context<H>,
) -> AnyElement {
    center_button_full(id, icon, look, caret, on_caret, None, active, tip, on_click, cx)
}

#[allow(clippy::too_many_arguments)]
pub fn center_button_full<H: 'static>(
    id: &'static str,
    icon: impl IntoElement,
    look: Look,
    caret: bool,
    on_caret: Option<CaretClick<H>>,
    caret_tip: Option<SharedString>,
    active: bool,
    tip: SharedString,
    on_click: impl Fn(&mut H, &mut Context<H>) + 'static,
    cx: &mut Context<H>,
) -> AnyElement {
    let (bg, hover) = match look {
        Look::Dark => (gpui::transparent_black(), t(idx::BACKGROUND_MOD_MUTED)),
        Look::Red => (t(idx::OPACITY_RED_12), t(idx::OPACITY_RED_16)),
        Look::Green => (t(idx::OPACITY_GREEN_12), t(idx::OPACITY_GREEN_24)),
    };
    let caret_color = match look {
        Look::Red => t(idx::RED_400),
        Look::Green => t(idx::GREEN_300),
        Look::Dark => t(idx::WHITE),
    };
    let bg = if active { hover } else { bg };
    let group: SharedString = format!("{id}-grp").into();
    let right_caret = caret.then(|| on_caret.clone()).flatten();
    let spoken = tip.clone();
    let caret_name: SharedString = format!("{tip}, {}", phoenix_i18n::t!("a11y.expand")).into();
    let btn = phoenix_ui_kit::hover::track(div().id(id), call_key(id))
        .a11y_button(|| spoken)
        .size(z(40.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .bg(bg)
        .group_hover(group.clone(), |s| s.bg(hover))
        .when(caret, |d| d.rounded_l(z(8.)))
        .when(!caret, |d| d.rounded(z(8.)))
        .node(if active { "button-on" } else { "button" }, || call_node(id))
        .cursor_pointer()
        .occlude()
        .tip(tip)
        .child(icon)
        .when_some(right_caret, |d, f| {
            d.on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(move |a, ev: &gpui::MouseDownEvent, _, cx| f(a, ev.position, cx)),
            )
        })
        .on_click(cx.listener(move |a, _, _, cx| on_click(a, cx)));
    let mut wrap = div().group(group.clone()).flex().items_center().child(btn);
    if caret {
        wrap = wrap.child(
            div()
                .w(z(20.))
                .h(z(40.))
                .ml(z(1.))
                .rounded_r(z(8.))
                .flex()
                .items_center()
                .justify_center()
                .bg(bg)
                .group_hover(group, |s| s.bg(hover))
                .cursor_pointer()
                .child(named(if active { "chevron-up" } else { "chevron" }, 16., caret_color))
                .id(SharedString::from(format!("{id}-caret")))
                .a11y_button(|| caret_name)
                .node("button", || format!("{}-caret", call_node(id)))
                .occlude()
                .when_some(caret_tip, |d, tip| d.tip(tip))
                .when_some(on_caret, |d, f| d.on_click(cx.listener(move |a, ev: &gpui::ClickEvent, _, cx| f(a, ev.position(), cx)))),
        );
    }
    wrap.into_any_element()
}

pub fn section() -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(z(8.))
        .p(z(4.))
        .rounded(z(12.))
        .border_1()
        .border_color(t(idx::BORDER_MUTED))
        .bg(t(idx::BACKGROUND_SURFACE_HIGH))
        .node_opt("card", phoenix_ui_kit::tag::seq("call-section"))
}

pub fn tray_icon(id: &'static str, icon: gpui::Svg, tip: SharedString) -> gpui::Stateful<gpui::Div> {
    let spoken = tip.clone();
    div()
        .id(id)
        .a11y_button(|| spoken)
        .size(z(24.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .justify_center()
        .node("button", || format!("call-tray-{}", id.strip_prefix("call-").unwrap_or(id)))
        .cursor_pointer()
        .occlude()
        .tip(tip)
        .child(icon)
}

#[cfg(test)]
mod overlay_click_tests {
    use super::{named, participants_pill, tray_icon};
    use gpui::{Modifiers, div, point, prelude::*, px};
    use std::cell::Cell;
    use std::rc::Rc;

    #[derive(Default)]
    struct Hits {
        tile: Cell<u32>,
        tile_hover: Cell<bool>,
        pill: Cell<u32>,
        tray: Cell<u32>,
    }

    struct Scene(Rc<Hits>);

    impl gpui::Render for Scene {
        fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let (tile, hover, pill, tray) = (self.0.clone(), self.0.clone(), self.0.clone(), self.0.clone());
            div()
                .relative()
                .size(px(400.))
                .child(
                    div()
                        .id("tile")
                        .absolute()
                        .top_0()
                        .left_0()
                        .size(px(400.))
                        .on_hover(move |h, _, _| hover.tile_hover.set(*h))
                        .on_click(move |_, _, _| tile.tile.set(tile.tile.get() + 1)),
                )
                .child(
                    div().absolute().left_0().right_0().top(px(100.)).flex().justify_center().child(
                        div()
                            .debug_selector(|| "pill".into())
                            .child(participants_pill(false).on_click(move |_, _, _| pill.pill.set(pill.pill.get() + 1))),
                    ),
                )
                .child(
                    div().absolute().left(px(20.)).top(px(300.)).debug_selector(|| "tray".into()).child(
                        tray_icon("tray", named("members", 24., gpui::white()), "tray".into()).on_click(move |_, _, _| tray.tray.set(tray.tray.get() + 1)),
                    ),
                )
        }
    }

    #[gpui::test]
    fn clicks_on_floating_call_buttons_never_reach_the_tile_behind(cx: &mut gpui::TestAppContext) {
        let hits = Rc::new(Hits::default());
        let h = hits.clone();
        let (_, cx) = cx.add_window_view(move |_, _| Scene(h));
        cx.run_until_parked();
        let pill = cx.debug_bounds("pill").unwrap().center();
        cx.simulate_mouse_move(point(px(380.), px(20.)), None, Modifiers::none());
        assert!(hits.tile_hover.get());
        cx.simulate_mouse_move(pill, None, Modifiers::none());
        assert!(!hits.tile_hover.get());
        cx.simulate_click(pill, Modifiers::none());
        cx.simulate_click(pill, Modifiers::none());
        assert_eq!((hits.pill.get(), hits.tile.get()), (2, 0));
        let tray = cx.debug_bounds("tray").unwrap().center();
        cx.simulate_click(tray, Modifiers::none());
        assert_eq!((hits.tray.get(), hits.tile.get()), (1, 0));
        cx.simulate_click(point(px(380.), px(20.)), Modifiers::none());
        assert_eq!(hits.tile.get(), 1);
    }
}
