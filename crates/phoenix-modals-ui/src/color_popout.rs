use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::RefCell;
use std::rc::Rc;

use gpui::{AnyElement, App, AppContext, Bounds, DispatchPhase, Entity, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Styled, Subscription, Window, canvas, div, prelude::*};
use gpui_component::input::{Input, InputEvent, InputState};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::color::{Hsv, hsv_to_rgb, parse_hex_input, rgb_to_hsv};

pub const WIDTH: f32 = 220.;
const SATURATION_H: f32 = 150.;
const HUE_H: f32 = 8.;

type OnPick = Rc<dyn Fn(u32, &mut App)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Saturation,
    Hue,
}

struct Pop {
    key: &'static str,
    hsv: Hsv,
    drag: Option<Part>,
    bounds: [Option<Bounds<Pixels>>; 2],
    hex: Entity<InputState>,
    on_pick: OnPick,
    eager: bool,
    _sub: Subscription,
}

thread_local! {
    static POP: RefCell<Option<Pop>> = const { RefCell::new(None) };
    static CLOSED: RefCell<Option<(&'static str, std::time::Instant)>> = const { RefCell::new(None) };
}

pub fn to_rgb(v: u32) -> [u8; 3] {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

pub fn from_rgb(c: [u8; 3]) -> u32 {
    ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32
}

fn hex_text(v: u32) -> String {
    format!("{v:06X}")
}

pub fn is_open(key: &'static str) -> bool {
    POP.with_borrow(|p| p.as_ref().is_some_and(|p| p.key == key))
}

pub fn close() {
    let key = POP.with_borrow_mut(|p| p.take().map(|p| p.key));
    if let Some(k) = key {
        CLOSED.with_borrow_mut(|c| *c = Some((k, std::time::Instant::now())));
    }
}

pub fn toggle(key: &'static str, color: u32, eager: bool, on_pick: impl Fn(u32, &mut App) + 'static, window: &mut Window, cx: &mut App) {
    if is_open(key) {
        close();
        return;
    }
    let just_closed = CLOSED.with_borrow_mut(|c| c.take().is_some_and(|(k, t)| k == key && t.elapsed() < std::time::Duration::from_millis(250)));
    if just_closed {
        return;
    }
    let on_pick: OnPick = Rc::new(on_pick);
    let hex = cx.new(|cx| InputState::new(window, cx).default_value(hex_text(color)));
    let sub = cx.subscribe(&hex, move |e, ev: &InputEvent, cx| {
        if !matches!(ev, InputEvent::Change) {
            return;
        }
        let typed = e.read(cx).value().to_string();
        let Some(rgb) = parse_hex_input(&typed) else { return };
        let pick = POP.with_borrow_mut(|p| {
            let p = p.as_mut().filter(|p| p.key == key)?;
            if from_rgb(hsv_to_rgb(p.hsv)) == from_rgb(rgb) {
                return None;
            }
            p.hsv = rgb_to_hsv(rgb);
            Some(p.on_pick.clone())
        });
        if let Some(f) = pick {
            f(from_rgb(rgb), cx);
        }
    });
    POP.with_borrow_mut(|p| *p = Some(Pop { key, hsv: rgb_to_hsv(to_rgb(color)), drag: None, bounds: [None; 2], hex, on_pick, eager, _sub: sub }));
}

fn pick(frac: (f32, f32), part: Part, cur: Hsv) -> Hsv {
    let (fx, fy) = (frac.0.clamp(0., 1.), frac.1.clamp(0., 1.));
    match part {
        Part::Saturation => Hsv { s: fx, v: 1. - fy, ..cur },
        Part::Hue => Hsv { h: fx * 360., ..cur },
    }
}

fn apply(part: Part, pos: gpui::Point<Pixels>) -> Option<(u32, OnPick, bool)> {
    POP.with_borrow_mut(|p| {
        let p = p.as_mut()?;
        let b = p.bounds[part as usize]?;
        let w = f32::from(b.size.width).max(1.);
        let h = f32::from(b.size.height).max(1.);
        let frac = ((f32::from(pos.x) - f32::from(b.origin.x)) / w, (f32::from(pos.y) - f32::from(b.origin.y)) / h);
        p.hsv = pick(frac, part, p.hsv);
        Some((from_rgb(hsv_to_rgb(p.hsv)), p.on_pick.clone(), p.eager))
    })
}

fn finish(window: &mut Window, cx: &mut App) {
    let done = POP.with_borrow_mut(|p| {
        let p = p.as_mut()?;
        p.drag.take()?;
        Some((from_rgb(hsv_to_rgb(p.hsv)), p.on_pick.clone(), p.hex.clone()))
    });
    if let Some((v, f, hex)) = done {
        hex.update(cx, |st, cx| st.set_value(hex_text(v), window, cx));
        f(v, cx);
        window.refresh();
    }
}

fn set_picked(rgb: [u8; 3], window: &mut Window, cx: &mut App) {
    let got = POP.with_borrow_mut(|p| {
        let p = p.as_mut()?;
        p.hsv = rgb_to_hsv(rgb);
        Some((p.on_pick.clone(), p.hex.clone()))
    });
    if let Some((f, hex)) = got {
        let v = from_rgb(rgb);
        hex.update(cx, |st, cx| st.set_value(hex_text(v), window, cx));
        f(v, cx);
        window.refresh();
    }
}

fn dropper() -> AnyElement {
    div()
        .id("color-pop-dropper")
        .flex_none()
        .size(z(16.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(gpui::svg().path(phoenix_theme::icons::path("server/dropper")).size(z(16.)).text_color(c(tok(idx::INTERACTIVE_ICON_DEFAULT))))
        .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("color.pick_screen")))
        .a11y_button(|| phoenix_i18n::t!("color.pick_screen"))
        .on_click(|_, window, cx| {
            cx.stop_propagation();
            let handle = window.window_handle();
            let job = cx.background_executor().spawn(async move { phoenix_ui_kit::color::pick_screen_color() });
            cx.spawn(async move |cx| {
                if let Some(rgb) = job.await {
                    let _ = cx.update_window(handle, |_, window, cx| set_picked(rgb, window, cx));
                }
            })
            .detach();
        })
        .into_any_element()
}

fn probe(part: Part) -> impl IntoElement {
    canvas(
        move |b: Bounds<Pixels>, _, _| {
            POP.with_borrow_mut(|p| {
                if let Some(p) = p.as_mut() {
                    p.bounds[part as usize] = Some(b);
                }
            })
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn area(id: &'static str, part: Part) -> gpui::Stateful<gpui::Div> {
    div().id(id).relative().cursor_crosshair().child(probe(part)).on_mouse_down(MouseButton::Left, move |ev, window, cx| {
        POP.with_borrow_mut(|p| {
            if let Some(p) = p.as_mut() {
                p.drag = Some(part);
            }
        });
        if let Some((v, f, true)) = apply(part, ev.position) {
            f(v, cx);
        }
        window.refresh();
        cx.stop_propagation();
    })
}

fn hsla(c: [u8; 3]) -> gpui::Hsla {
    gpui::rgb(from_rgb(c)).into()
}

fn saturation(c: Hsv) -> AnyElement {
    let base = hsla(hsv_to_rgb(Hsv { h: c.h, s: 1., v: 1. }));
    let white = gpui::linear_gradient(90., gpui::linear_color_stop(gpui::white(), 0.), gpui::linear_color_stop(gpui::white().opacity(0.), 1.));
    let black = gpui::linear_gradient(180., gpui::linear_color_stop(gpui::black().opacity(0.), 0.), gpui::linear_color_stop(gpui::black(), 1.));
    area("color-pop-sat", Part::Saturation)
        .w_full()
        .h(z(SATURATION_H))
        .rounded(z(3.))
        .overflow_hidden()
        .bg(base)
        .child(div().absolute().inset_0().bg(white))
        .child(div().absolute().inset_0().bg(black))
        .child(
            div()
                .absolute()
                .left(gpui::relative(c.s))
                .top(gpui::relative(1. - c.v))
                .ml(z(-2.))
                .mt(z(-2.))
                .size(z(4.))
                .rounded_full()
                .border(z(1.5))
                .border_color(gpui::white())
                .shadow(vec![gpui::BoxShadow { color: gpui::black().opacity(0.3), offset: gpui::point(z(0.), z(0.)), blur_radius: z(1.), spread_radius: z(1.5), inset: false }]),
        )
        .into_any_element()
}

fn hue(c: Hsv) -> AnyElement {
    let stops = [0., 60., 120., 180., 240., 300., 360.];
    let mut bar = div().absolute().inset_0().flex().rounded(z(3.)).overflow_hidden();
    for w in stops.windows(2) {
        let a = hsla(hsv_to_rgb(Hsv { h: w[0], s: 1., v: 1. }));
        let b = hsla(hsv_to_rgb(Hsv { h: w[1] % 360., s: 1., v: 1. }));
        bar = bar.child(div().flex_1().h_full().bg(gpui::linear_gradient(90., gpui::linear_color_stop(a, 0.), gpui::linear_color_stop(b, 1.))));
    }
    area("color-pop-hue", Part::Hue)
        .w_full()
        .h(z(HUE_H))
        .my(z(8.))
        .child(bar)
        .child(
            div()
                .absolute()
                .left(gpui::relative(c.h / 360.))
                .ml(z(-4.))
                .top(z(-3.))
                .w(z(8.))
                .h(z(16.))
                .rounded(z(3.))
                .bg(gpui::white())
                .cursor_ew_resize()
                .shadow(vec![gpui::BoxShadow { color: gpui::black().opacity(0.6), offset: gpui::point(z(0.), z(0.)), blur_radius: z(2.), spread_radius: z(0.), inset: false }]),
        )
        .into_any_element()
}

fn tracker() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, _, window, _| {
            if POP.with_borrow(|p| p.as_ref().is_none_or(|p| p.drag.is_none())) {
                return;
            }
            window.on_mouse_event(|ev: &MouseMoveEvent, phase, window, cx| {
                let Some(part) = POP.with_borrow(|p| p.as_ref().and_then(|p| p.drag)) else { return };
                if phase != DispatchPhase::Bubble {
                    return;
                }
                if let Some((v, f, eager)) = apply(part, ev.position) {
                    if eager {
                        f(v, cx);
                    }
                    window.refresh();
                }
            });
            window.on_mouse_event(|_: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    finish(window, cx);
                }
            });
        },
    )
    .absolute()
    .size_full()
}

pub fn render(key: &'static str, trigger: (f32, f32)) -> Option<AnyElement> {
    let (hsv, hex) = POP.with_borrow(|p| p.as_ref().filter(|p| p.key == key).map(|p| (p.hsv, p.hex.clone())))?;
    let field = div()
        .flex_1()
        .h(z(32.))
        .px(z(8.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::INPUT_BORDER_DEFAULT)))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .flex()
        .items_center()
        .gap(z(4.))
        .text_size(z(14.))
        .child(div().text_color(c(tok(idx::TEXT_MUTED))).child("#"))
        .child(div().flex_1().min_w_0().child(Input::new(&hex).appearance(false).bordered(false).aria_label(phoenix_i18n::t!("a11y.color_hex")).px(z(0.)).text_size(z(14.)).line_height(z(18.))))
        .child(dropper());
    let pop = div()
        .id("color-popout")
        .occlude()
        .relative()
        .w(z(WIDTH))
        .p(z(16.))
        .rounded(z(4.))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
        .shadow([phoenix_ui_kit::shadow::shadow_border(), phoenix_ui_kit::shadow::shadow_high()].concat())
        .flex()
        .flex_col()
        .gap(z(16.))
        .child(tracker())
        .child(div().flex().flex_col().child(saturation(hsv)).child(hue(hsv)))
        .child(div().flex().items_center().gap(z(12.)).child(field))
        .on_mouse_down_out(|_, window, _| {
            if POP.with_borrow(|p| p.as_ref().is_some_and(|p| p.drag.is_none())) {
                close();
                window.refresh();
            }
        });
    let layer = gpui::deferred(
        gpui::anchored()
            .position_mode(gpui::AnchoredPositionMode::Local)
            .anchor(gpui::Anchor::TopLeft)
            .position(gpui::point(z(trigger.0 / 2. - WIDTH / 2.), z(trigger.1 + 8.)))
            .snap_to_window_with_margin(z(8.))
            .child(pop),
    )
    .with_priority(30);
    Some(div().absolute().top_0().left_0().child(layer).into_any_element())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_moves_saturation_value_and_hue() {
        let c = Hsv { h: 200., s: 0.5, v: 0.5 };
        assert_eq!(pick((1., 0.), Part::Saturation, c), Hsv { h: 200., s: 1., v: 1. });
        assert_eq!(pick((-1., 2.), Part::Saturation, c), Hsv { h: 200., s: 0., v: 0. });
        assert_eq!(pick((0.5, 0.3), Part::Hue, c), Hsv { h: 180., s: 0.5, v: 0.5 });
    }

    #[test]
    fn packed_colors_round_trip() {
        for v in [0x5865F2, 0x000000, 0xFFFFFF, 0x1ABC9C] {
            assert_eq!(from_rgb(to_rgb(v)), v);
            assert_eq!(from_rgb(hsv_to_rgb(rgb_to_hsv(to_rgb(v)))), v);
        }
        assert_eq!(hex_text(0x5865F2), "5865F2");
    }
}
