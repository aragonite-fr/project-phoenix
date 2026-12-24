use phoenix_theme::z;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, InteractiveElement, MouseButton, ParentElement, SharedString,
    Styled, Window, div, prelude::*, relative,
};

use phoenix_theme::{c, generated::idx, tok};

use crate::tag::Tag as _;


pub type OnSet = Rc<dyn Fn(usize, &mut Window, &mut App)>;

pub fn marker_slider(
    id: impl Into<SharedString>,
    labels: Vec<SharedString>,
    current: usize,
    default: Option<usize>,
    on_set: OnSet,
) -> Div {
    let id: SharedString = id.into();
    let n = labels.len().max(2);
    let span = (n - 1) as f32;
    let nums: Vec<f32> = labels
        .iter()
        .filter_map(|l| l.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect::<String>().parse().ok())
        .collect();
    let pos_v: Vec<f32> = match (nums.len() == labels.len() && n == labels.len(), nums.first(), nums.last()) {
        (true, Some(&a), Some(&b)) if b > a => nums.iter().map(|v| (v - a) / (b - a)).collect(),
        _ => (0..n).map(|i| i as f32 / span).collect(),
    };
    let pos = |i: usize| pos_v.get(i).copied().unwrap_or(1.);
    let frac = pos(current.min(n - 1));

    let mut marks = div().absolute().top_0().left_0().size_full();
    for (i, l) in labels.iter().enumerate() {
        let is_def = default == Some(i);
        marks = marks.child(
            div()
                .absolute()
                .top_0()
                .left(relative(pos(i)))
                .w(z(0.))
                .flex()
                .flex_col()
                .items_center()
                .child({
                    let label = div()
                        .whitespace_nowrap()
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(tok(if is_def { idx::TEXT_DEFAULT } else { idx::TEXT_SUBTLE })))
                        .child(l.clone());
                    if i == 0 {
                        div().w(z(0.)).flex().justify_start().child(label.ml(z(-1.)))
                    } else if i + 1 == labels.len() {
                        div().w(z(0.)).flex().justify_end().child(label)
                    } else {
                        div().child(label)
                    }
                })
                .child(div().mt(z(8.)).w(z(2.)).h(z(24.)).rounded(z(12.)).bg(c(tok(idx::SLIDER_TRACK_BACKGROUND)))),
        );
    }

    let mut hits = div().absolute().top_0().left_0().size_full().flex();
    for i in 0..n {
        let lo = if i == 0 { 0. } else { (pos(i - 1) + pos(i)) / 2. };
        let hi = if i == n - 1 { 1. } else { (pos(i) + pos(i + 1)) / 2. };
        let w = hi - lo;
        let (s1, s2) = (on_set.clone(), on_set.clone());
        hits = hits.child(
            div()
                .id(ElementId::NamedInteger(format!("{id}-hit").into(), i as u64))
                .h_full()
                .w(relative(w))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, move |_, w, cx| s1(i, w, cx))
                .on_mouse_move(move |ev, w, cx| {
                    if ev.dragging() {
                        s2(i, w, cx)
                    }
                }),
        );
    }

    div()
        .relative()
        .w_full()
        .h(z(48.))
        .mx(z(8.))
        .mb(z(20.))
        .child(marks)
        .child(
            div()
                .absolute()
                .top(z(32.))
                .left_0()
                .w_full()
                .h(z(4.))
                .rounded(z(2.))
                .bg(c(tok(idx::SLIDER_TRACK_BACKGROUND)))
                .child(div().h_full().w(relative(frac)).rounded(z(2.)).bg(c(tok(idx::SLIDER_INDICATOR_BACKGROUND)))),
        )
        .child(hits)
        .child(
            div().absolute().top(z(26.)).left(relative(frac)).w(z(0.)).flex().justify_center().child(
                div()
                    .id(ElementId::Name(format!("{id}-grab").into()))
                    .when(crate::a11y::on(), |d| {
                        d.role(gpui::Role::Slider)
                            .aria_value(labels.get(current).cloned().unwrap_or_default())
                            .aria_numeric_value(current as f64)
                            .aria_min_numeric_value(0.)
                            .aria_max_numeric_value((n - 1) as f64)
                            .aria_numeric_value_step(1.)
                    })
                    .flex_none()
                    .size(z(16.))
                    .rounded_full()
                    .bg(gpui::white())
                    .border_1()
                    .border_color(c(tok(if phoenix_theme::high_contrast() { idx::BORDER_STRONG } else { idx::BORDER_NORMAL })))
                    .shadow_sm()
                    .cursor_pointer()
                    .hover(|d| d.size(z(20.)).m(z(-2.))),
            ),
        )
}

pub fn nearest(values: &[f32], value: f32) -> usize {
    values
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - value).abs().total_cmp(&(b.1 - value).abs()))
        .map(|(i, _)| i)
        .unwrap_or(0)
}

pub const SWITCH_ROW: &str = "phx-switch-row";

thread_local! {
    static SWITCH_STATE: std::cell::RefCell<std::collections::HashMap<u64, (bool, u64)>> = Default::default();
}

const SWITCH_GROUP: &str = "phx-switch";

const SWITCH_STOPS: [f32; 4] = [0., 0.1, 0.9, 1.];

fn switch_stop<T: Copy>(stops: &[f32], out: &[T], p: f32, lerp: impl Fn(T, T, f32) -> T) -> T {
    let p = p.clamp(0., 1.);
    for w in 0..stops.len() - 1 {
        if p <= stops[w + 1] {
            let span = stops[w + 1] - stops[w];
            let t = if span > 0. { (p - stops[w]) / span } else { 1. };
            return lerp(out[w], out[w + 1], t);
        }
    }
    out[out.len() - 1]
}

pub fn switch_thumb_rect(on: bool, p: f32, reduced: bool) -> [f32; 5] {
    if reduced {
        return [4., 4., 16., 16., 8.];
    }
    let frames: [[f32; 6]; 5] = [
        [4., 4., 2.5, 1., 2.5, 4.],
        [4., 7., 2.5, 7., 2.5, 4.],
        [16., 16., 19., 22., 19., 16.],
        [16., 10., 19., 10., 19., 16.],
        [8., 5., 9.5, 5., 9.5, 8.],
    ];
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let mut out = [0.; 5];
    for (k, f) in frames.iter().enumerate() {
        out[k] = if on {
            let mut r = *f;
            r.reverse();
            switch_stop(&[0., 0.3, 0.5, 0.8, 0.9, 1.], &r, p, lerp)
        } else {
            switch_stop(&[0., 0.1, 0.2, 0.5, 0.7, 1.], f, p, lerp)
        };
    }
    out
}

pub fn switch_thumb_left(p: f32, reduced: bool) -> f32 {
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    if reduced {
        switch_stop(&SWITCH_STOPS, &[1., 1., 24., 24.], p, lerp)
    } else {
        switch_stop(&[0., 0.1, 0.4, 0.6, 0.9, 1.], &[1., 1., 1., 24., 24., 24.], p, lerp)
    }
}

fn switch_body(on: bool, p: f32, reduced: bool) -> gpui::Stateful<Div> {
    use crate::hover::mix;
    let col = |i| c(tok(i));
    let at_rest = p <= 0. || p >= 1.;
    let bg = switch_stop(
        &SWITCH_STOPS,
        &[
            col(idx::SWITCH_BACKGROUND_DEFAULT),
            col(idx::SWITCH_BACKGROUND_DEFAULT),
            col(idx::SWITCH_BACKGROUND_ACTIVE),
            col(idx::SWITCH_BACKGROUND_SELECTED_DEFAULT),
        ],
        p,
        mix,
    );
    let border = switch_stop(
        &SWITCH_STOPS,
        &[
            col(idx::SWITCH_BORDER_DEFAULT),
            col(idx::SWITCH_BORDER_DEFAULT),
            col(idx::SWITCH_BORDER_SELECTED_DEFAULT),
            col(idx::SWITCH_BORDER_SELECTED_DEFAULT),
        ],
        p,
        mix,
    );
    let thumb = switch_stop(
        &SWITCH_STOPS,
        &[
            col(idx::SWITCH_THUMB_BACKGROUND_DEFAULT),
            col(idx::SWITCH_THUMB_BACKGROUND_DEFAULT),
            col(idx::SWITCH_THUMB_BACKGROUND_SELECTED_DEFAULT),
            col(idx::SWITCH_THUMB_BACKGROUND_SELECTED_DEFAULT),
        ],
        p,
        mix,
    );
    let selected = p >= 0.5;
    let [x, y, w, h, r] = switch_thumb_rect(on, p, reduced);
    let [px, py, pw, ph, pr] = switch_thumb_rect(on, if on { 0.9 } else { 0.1 }, reduced);
    let (hbg, hborder) = if selected {
        (idx::SWITCH_BACKGROUND_SELECTED_HOVER, idx::SWITCH_BORDER_SELECTED_HOVER)
    } else {
        (idx::SWITCH_BACKGROUND_HOVER, idx::SWITCH_BORDER_HOVER)
    };
    div()
        .id("phx-switch-track")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .rounded(z(16.))
        .border_1()
        .border_color(border)
        .bg(bg)
        .when(at_rest, |d| {
            d.group_hover(SWITCH_GROUP, move |d| d.bg(c(tok(hbg))).border_color(c(tok(hborder))))
                .when(selected, |d| {
                    d.group_active(SWITCH_GROUP, |d| d.bg(c(tok(idx::SWITCH_BACKGROUND_ACTIVE))))
                        .group_active(SWITCH_ROW, |d| d.bg(c(tok(idx::SWITCH_BACKGROUND_ACTIVE))))
                })
                .when(!selected, |d| d.group_active(SWITCH_GROUP, |d| d.bg(c(tok(idx::SWITCH_BACKGROUND_DEFAULT)))))
        })
        .child(
            div()
                .absolute()
                .top(z(-1.))
                .left(z(switch_thumb_left(p, reduced) - 1.))
                .size(z(24.))
                .child(
                    div()
                        .id("phx-switch-thumb")
                        .absolute()
                        .left(z(x))
                        .top(z(y))
                        .w(z(w))
                        .h(z(h))
                        .rounded(z(r))
                        .bg(thumb)
                        .when(at_rest && !reduced, |d| {
                            d.group_active(SWITCH_GROUP, move |d| d.left(z(px)).top(z(py)).w(z(pw)).h(z(ph)).rounded(z(pr)))
                                .group_active(SWITCH_ROW, move |d| d.left(z(px)).top(z(py)).w(z(pw)).h(z(ph)).rounded(z(pr)))
                        }),
                )
                .when(phoenix_base::prefs::switch_icons(), |d| d.child(switch_icon(p))),
        )
}

const SWITCH_ICON_PATHS: [[[[f32; 2]; 4]; 4]; 2] = [
    [
        [[4.10585, 5.3837], [5.37864, 4.11091], [11.884, 10.61632], [10.6112, 11.88912]],
        [[5.25333, 8.80104], [5.25333, 7.17346], [10.85336, 7.17346], [10.85336, 8.80104]],
        [[5.25333, 8.80104], [5.25333, 7.17346], [10.85336, 7.17346], [10.85336, 8.80104]],
        [[6.31649, 11.88304], [5.0437, 10.61032], [11.44792, 4.20604], [12.72072, 5.47883]],
    ],
    [
        [[10.61632, 4.11091], [11.88912, 5.3837], [5.3837, 11.88912], [4.11091, 10.61632]],
        [[10.84656, 7.17346], [10.84656, 8.80104], [5.24954, 8.80104], [5.24954, 7.17346]],
        [[10.84656, 7.17346], [10.84656, 8.80104], [5.24954, 8.80104], [5.24954, 7.17346]],
        [[3.26914, 8.87224], [4.54194, 7.59943], [7.5588, 10.61632], [6.28601, 11.88912]],
    ],
];

pub fn switch_icon_points(p: f32) -> [[[f32; 2]; 4]; 2] {
    let lerp = |a: [[f32; 2]; 4], b: [[f32; 2]; 4], t: f32| {
        let mut o = a;
        for (k, pt) in o.iter_mut().enumerate() {
            pt[0] = a[k][0] + (b[k][0] - a[k][0]) * t;
            pt[1] = a[k][1] + (b[k][1] - a[k][1]) * t;
        }
        o
    };
    [switch_stop(&SWITCH_STOPS, &SWITCH_ICON_PATHS[0], p, lerp), switch_stop(&SWITCH_STOPS, &SWITCH_ICON_PATHS[1], p, lerp)]
}

fn switch_icon(p: f32) -> gpui::Canvas<()> {
    let color = switch_stop(&SWITCH_STOPS, &[c(tok(idx::SWITCH_THUMB_ICON_DEFAULT)), c(tok(idx::SWITCH_THUMB_ICON_DEFAULT)), c(tok(idx::SWITCH_THUMB_ICON_ACTIVE)), c(tok(idx::SWITCH_THUMB_ICON_ACTIVE))], p, crate::hover::mix);
    let shapes = switch_icon_points(p);
    gpui::canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let k = f32::from(b.size.width) / 24.;
            let at = |q: [f32; 2]| gpui::point(b.origin.x + gpui::px((q[0] + 4.) * k), b.origin.y + gpui::px((q[1] + 4.) * k));
            for shape in shapes {
                let mut pb = gpui::PathBuilder::fill();
                pb.move_to(at(shape[0]));
                for q in &shape[1..] {
                    pb.line_to(at(*q));
                }
                pb.close();
                if let Ok(path) = pb.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size(z(24.))
}

pub fn switch(id: impl Into<ElementId>, on: bool) -> gpui::Stateful<Div> {
    use gpui::AnimationExt;
    let id: ElementId = id.into();
    let nid = crate::tag::id_for(|| format!("switch-{id}"));
    let k = crate::hover::key(("phx-switch", &id));
    let generation = SWITCH_STATE.with(|m| {
        let mut m = m.borrow_mut();
        match m.get(&k).copied() {
            Some((was, g)) if was != on => {
                m.insert(k, (on, g + 1));
                Some(g + 1)
            }
            Some((_, g)) => Some(g),
            None => {
                m.insert(k, (on, 0));
                None
            }
        }
    });
    let reduced = phoenix_base::prefs::reduced_motion();
    let body = match generation {
        Some(g) if g > 0 => {
            let ms = if reduced { 200 } else { 300 };
            let (from, to) = if on { (0., 1.) } else { (1., 0.) };
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .with_animation(("phx-switch-anim", g as usize), gpui::Animation::new(std::time::Duration::from_millis(ms)), move |d, t| {
                    d.child(switch_body(on, from + (to - from) * t, reduced))
                })
                .into_any_element()
        }
        _ => switch_body(on, if on { 1. } else { 0. }, reduced).into_any_element(),
    };
    div().id(id).group(SWITCH_GROUP).relative().flex_none().w(z(48.)).h(z(24.)).cursor_pointer().child(body).node_opt(if on { "switch-on" } else { "switch" }, nid)
}

pub fn radio_indicator(selected: bool) -> Div {
    let (bg, border) = if selected {
        (idx::RADIO_BACKGROUND_SELECTED_DEFAULT, idx::RADIO_BORDER_SELECTED_DEFAULT)
    } else {
        (idx::RADIO_BACKGROUND_DEFAULT, idx::RADIO_BORDER_DEFAULT)
    };
    div()
        .size(z(20.))
        .flex_none()
        .rounded_full()
        .border_1()
        .border_color(c(tok(border)))
        .bg(c(tok(bg)))
        .flex()
        .items_center()
        .justify_center()
        .when(selected, |d| d.child(div().size(z(8.)).rounded_full().bg(c(tok(idx::RADIO_THUMB_BACKGROUND_ACTIVE)))))
}

pub fn checkbox_option(id: impl Into<ElementId>, label: impl Into<SharedString>, selected: bool) -> gpui::Stateful<Div> {
    let label: SharedString = label.into();
    let id: ElementId = id.into();
    let nid = crate::tag::id_for(|| format!("checkbox-{id}"));
    crate::a11y::check(checkbox_option_el(id, label.clone().into_any_element(), selected), gpui::Role::CheckBox, label, selected).node_opt(if selected { "checkbox-on" } else { "checkbox" }, nid)
}

pub fn checkbox_option_el(id: impl Into<ElementId>, label: gpui::AnyElement, selected: bool) -> gpui::Stateful<Div> {
    let (bg, border, hbg, hborder) = if selected {
        (
            idx::CHECKBOX_BACKGROUND_SELECTED_DEFAULT,
            idx::CHECKBOX_BORDER_SELECTED_DEFAULT,
            idx::CHECKBOX_BACKGROUND_SELECTED_HOVER,
            idx::CHECKBOX_BORDER_SELECTED_HOVER,
        )
    } else {
        (idx::CHECKBOX_BACKGROUND_DEFAULT, idx::CHECKBOX_BORDER_DEFAULT, idx::CHECKBOX_BACKGROUND_HOVER, idx::CHECKBOX_BORDER_HOVER)
    };
    div()
        .id(id.into())
        .group("checkbox-option")
        .flex()
        .items_start()
        .gap(z(12.))
        .rounded(z(8.))
        .cursor_pointer()
        .child(
            div()
                .size(z(20.))
                .flex_none()
                .rounded(z(4.))
                .border_1()
                .border_color(c(tok(border)))
                .bg(c(tok(bg)))
                .group_hover("checkbox-option", |s| s.bg(c(tok(hbg))).border_color(c(tok(hborder))))
                .flex()
                .items_center()
                .justify_center()
                .when(selected, |d| {
                    d.child(gpui::svg().path(phoenix_theme::icons::path("check")).size(z(16.)).text_color(c(tok(idx::CHECKBOX_ICON_ACTIVE))))
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .child(label),
        )
}

pub fn radio_option(id: impl Into<ElementId>, label: impl Into<SharedString>, selected: bool) -> gpui::Stateful<Div> {
    let label: SharedString = label.into();
    let id: ElementId = id.into();
    let nid = crate::tag::id_for(|| format!("radio-{id}"));
    crate::a11y::check(div().id(id), gpui::Role::RadioButton, label.clone(), selected)
        .node_opt(if selected { "radio-on" } else { "radio" }, nid)
        .flex()
        .items_center()
        .gap(z(12.))
        .rounded(z(8.))
        .cursor_pointer()
        .child(radio_indicator(selected))
        .child(
            div()
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .child(label),
        )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Secondary,
    Primary,
    Critical,
    CriticalSecondary,
    Active,
    Warning,
    Expressive,
    OverlayPrimary,
    OverlaySecondary,
}

const MANA_HOVER_MS: u64 = 150;

const MANA_GROUP: &str = "mana-btn";

pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, kind: BtnKind) -> gpui::Stateful<Div> {
    button_with_bg(id, label, kind, None)
}

fn button_with_bg(id: impl Into<ElementId>, label: impl Into<SharedString>, kind: BtnKind, bg_override: Option<gpui::Hsla>) -> gpui::Stateful<Div> {
    use idx::*;
    let [bg, fg, border, hbg, hfg, hborder, abg, afg, aborder] = match kind {
        BtnKind::Secondary => [
            CONTROL_SECONDARY_BACKGROUND_DEFAULT,
            CONTROL_SECONDARY_TEXT_DEFAULT,
            CONTROL_SECONDARY_BORDER_DEFAULT,
            CONTROL_SECONDARY_BACKGROUND_HOVER,
            CONTROL_SECONDARY_TEXT_HOVER,
            CONTROL_SECONDARY_BORDER_HOVER,
            CONTROL_SECONDARY_BACKGROUND_ACTIVE,
            CONTROL_SECONDARY_TEXT_ACTIVE,
            CONTROL_SECONDARY_BORDER_ACTIVE,
        ],
        BtnKind::Primary => [
            CONTROL_PRIMARY_BACKGROUND_DEFAULT,
            CONTROL_PRIMARY_TEXT_DEFAULT,
            CONTROL_PRIMARY_BORDER_DEFAULT,
            CONTROL_PRIMARY_BACKGROUND_HOVER,
            CONTROL_PRIMARY_TEXT_HOVER,
            CONTROL_PRIMARY_BORDER_HOVER,
            CONTROL_PRIMARY_BACKGROUND_ACTIVE,
            CONTROL_PRIMARY_TEXT_ACTIVE,
            CONTROL_PRIMARY_BORDER_ACTIVE,
        ],
        BtnKind::Active => [
            CONTROL_CONNECTED_BACKGROUND_DEFAULT,
            CONTROL_CONNECTED_TEXT_DEFAULT,
            CONTROL_CONNECTED_BORDER_DEFAULT,
            CONTROL_CONNECTED_BACKGROUND_HOVER,
            CONTROL_CONNECTED_TEXT_HOVER,
            CONTROL_CONNECTED_BORDER_HOVER,
            CONTROL_CONNECTED_BACKGROUND_ACTIVE,
            CONTROL_CONNECTED_TEXT_ACTIVE,
            CONTROL_CONNECTED_BORDER_ACTIVE,
        ],
        BtnKind::Warning => [
            YELLOW_400,
            CONTROL_PRIMARY_TEXT_DEFAULT,
            YELLOW_400,
            YELLOW_430,
            CONTROL_PRIMARY_TEXT_HOVER,
            YELLOW_430,
            YELLOW_460,
            CONTROL_PRIMARY_TEXT_ACTIVE,
            YELLOW_460,
        ],
        BtnKind::Expressive => [
            CONTROL_EXPRESSIVE_BACKGROUND_DEFAULT,
            CONTROL_EXPRESSIVE_TEXT_DEFAULT,
            CONTROL_EXPRESSIVE_BORDER_DEFAULT,
            CONTROL_EXPRESSIVE_BACKGROUND_HOVER,
            CONTROL_EXPRESSIVE_TEXT_HOVER,
            CONTROL_EXPRESSIVE_BORDER_HOVER,
            CONTROL_EXPRESSIVE_BACKGROUND_ACTIVE,
            CONTROL_EXPRESSIVE_TEXT_ACTIVE,
            CONTROL_EXPRESSIVE_BORDER_ACTIVE,
        ],
        BtnKind::OverlayPrimary => [
            CONTROL_OVERLAY_PRIMARY_BACKGROUND_DEFAULT,
            CONTROL_OVERLAY_PRIMARY_TEXT_DEFAULT,
            CONTROL_OVERLAY_PRIMARY_BORDER_DEFAULT,
            CONTROL_OVERLAY_PRIMARY_BACKGROUND_HOVER,
            CONTROL_OVERLAY_PRIMARY_TEXT_HOVER,
            CONTROL_OVERLAY_PRIMARY_BORDER_HOVER,
            CONTROL_OVERLAY_PRIMARY_BACKGROUND_ACTIVE,
            CONTROL_OVERLAY_PRIMARY_TEXT_ACTIVE,
            CONTROL_OVERLAY_PRIMARY_BORDER_ACTIVE,
        ],
        BtnKind::OverlaySecondary => [
            CONTROL_OVERLAY_SECONDARY_BACKGROUND_DEFAULT,
            CONTROL_OVERLAY_SECONDARY_TEXT_DEFAULT,
            CONTROL_OVERLAY_SECONDARY_BORDER_DEFAULT,
            CONTROL_OVERLAY_SECONDARY_BACKGROUND_HOVER,
            CONTROL_OVERLAY_SECONDARY_TEXT_HOVER,
            CONTROL_OVERLAY_SECONDARY_BORDER_HOVER,
            CONTROL_OVERLAY_SECONDARY_BACKGROUND_ACTIVE,
            CONTROL_OVERLAY_SECONDARY_TEXT_ACTIVE,
            CONTROL_OVERLAY_SECONDARY_BORDER_ACTIVE,
        ],
        BtnKind::CriticalSecondary => [
            CONTROL_CRITICAL_SECONDARY_BACKGROUND_DEFAULT,
            CONTROL_CRITICAL_SECONDARY_TEXT_DEFAULT,
            CONTROL_CRITICAL_SECONDARY_BORDER_DEFAULT,
            CONTROL_CRITICAL_SECONDARY_BACKGROUND_HOVER,
            CONTROL_CRITICAL_SECONDARY_TEXT_HOVER,
            CONTROL_CRITICAL_SECONDARY_BORDER_HOVER,
            CONTROL_CRITICAL_SECONDARY_BACKGROUND_ACTIVE,
            CONTROL_CRITICAL_SECONDARY_TEXT_ACTIVE,
            CONTROL_CRITICAL_SECONDARY_BORDER_ACTIVE,
        ],
        BtnKind::Critical => [
            CONTROL_CRITICAL_PRIMARY_BACKGROUND_DEFAULT,
            CONTROL_CRITICAL_PRIMARY_TEXT_DEFAULT,
            CONTROL_CRITICAL_PRIMARY_BORDER_DEFAULT,
            CONTROL_CRITICAL_PRIMARY_BACKGROUND_HOVER,
            CONTROL_CRITICAL_PRIMARY_TEXT_HOVER,
            CONTROL_CRITICAL_PRIMARY_BORDER_HOVER,
            CONTROL_CRITICAL_PRIMARY_BACKGROUND_ACTIVE,
            CONTROL_CRITICAL_PRIMARY_TEXT_ACTIVE,
            CONTROL_CRITICAL_PRIMARY_BORDER_ACTIVE,
        ],
    };
    let label: SharedString = label.into();
    let id: ElementId = id.into();
    let nid = crate::tag::id_for(|| {
        let n = format!("button-{id}");
        if !label.is_empty() {
            crate::tag::note_text(&n, &label);
        }
        n
    });
    let k = crate::hover::key(("mana-btn", &id));
    let fading = crate::hover::state(k).is_some_and(|(on, at)| on && at.elapsed() < std::time::Duration::from_millis(MANA_HOVER_MS));
    let root = crate::hover::track(crate::a11y::named(div().id(id), gpui::Role::Button, || label.clone()), k).relative();
    let base_bg = bg_override.unwrap_or_else(|| c(tok(bg)));
    let hair = crate::viewport::hairline_css();
    let root = if fading {
        root.bg(gpui::transparent_black())
            .text_color(c(tok(hfg)))
            .border_color(gpui::transparent_black())
            .group(MANA_GROUP)
            .child(crate::hover::fade_layer_pressed(
                k,
                base_bg,
                c(tok(hbg)),
                Some((MANA_GROUP, c(tok(abg)))),
                MANA_HOVER_MS,
                crate::hover::EASE_OUT,
                8.,
            ))
            .child(crate::hover::eased_fade(
                k,
                MANA_HOVER_MS,
                crate::hover::EASE_OUT,
                div().absolute().top(z(-hair)).left(z(-hair)).right(z(-hair)).bottom(z(-hair)).rounded(z(8.)).border(z(hair)),
                move |d, t| d.border_color(crate::hover::mix(c(tok(border)), c(tok(hborder)), t)),
            ))
    } else {
        root.bg(base_bg).border_color(c(tok(border))).text_color(c(tok(fg))).hover(move |s| s.bg(c(tok(hbg))).text_color(c(tok(hfg))).border_color(c(tok(hborder))))
    };
    root.flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(z(38. + hair * 2.))
        .min_w(z(100.))
        .px(z(14.67))
        .rounded(z(8.))
        .border(z(hair))
        .active(move |s| s.bg(c(tok(abg))).text_color(c(tok(afg))).border_color(c(tok(aborder))))
        .cursor_pointer()
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .max_w_full()
        .node_opt("button", nid)
        .map(|d| {
            if label.is_empty() {
                return d;
            }
            let text = div().relative().min_w_0().truncate().child(label);
            if fading {
                d.child(crate::hover::eased_fade(k, MANA_HOVER_MS, crate::hover::EASE_OUT, text, move |d, t| {
                    d.text_color(crate::hover::mix(c(tok(fg)), c(tok(hfg)), t))
                }))
            } else {
                d.child(text)
            }
        })
}

pub fn button_icon(id: impl Into<ElementId>, icon: &'static str, label: impl Into<SharedString>, kind: BtnKind) -> gpui::Stateful<Div> {
    button_icon_sized(id, icon, 20., label, kind, None)
}

pub fn button_icon_sm(id: impl Into<ElementId>, icon: &'static str, label: impl Into<SharedString>, kind: BtnKind) -> gpui::Stateful<Div> {
    button_icon_sized(id, icon, 16., label, kind, None)
        .h(z(30. + crate::viewport::hairline_css() * 2.))
        .min_w(z(0.))
        .px(z(11.))
        .text_size(z(14.))
        .line_height(z(18.))
}

pub fn button_icon_sm_bg(id: impl Into<ElementId>, icon: &'static str, label: impl Into<SharedString>, kind: BtnKind, bg: gpui::Hsla) -> gpui::Stateful<Div> {
    button_icon_sized(id, icon, 16., label, kind, Some(bg))
        .h(z(30. + crate::viewport::hairline_css() * 2.))
        .min_w(z(0.))
        .px(z(11.))
        .text_size(z(14.))
        .line_height(z(18.))
}

fn button_icon_sized(id: impl Into<ElementId>, icon: &'static str, icon_px: f32, label: impl Into<SharedString>, kind: BtnKind, bg_override: Option<gpui::Hsla>) -> gpui::Stateful<Div> {
    let fg = match kind {
        BtnKind::Secondary => idx::CONTROL_SECONDARY_TEXT_DEFAULT,
        BtnKind::Primary => idx::CONTROL_PRIMARY_TEXT_DEFAULT,
        BtnKind::Critical => idx::CONTROL_CRITICAL_PRIMARY_TEXT_DEFAULT,
        BtnKind::CriticalSecondary => idx::CONTROL_CRITICAL_SECONDARY_TEXT_DEFAULT,
        BtnKind::Active => idx::CONTROL_CONNECTED_TEXT_DEFAULT,
        BtnKind::Warning => idx::CONTROL_PRIMARY_TEXT_DEFAULT,
        BtnKind::Expressive => idx::CONTROL_EXPRESSIVE_TEXT_DEFAULT,
        BtnKind::OverlayPrimary => idx::CONTROL_OVERLAY_PRIMARY_TEXT_DEFAULT,
        BtnKind::OverlaySecondary => idx::CONTROL_OVERLAY_SECONDARY_TEXT_DEFAULT,
    };
    let label: SharedString = label.into();
    let id: ElementId = id.into();
    if let Some(n) = crate::tag::id_for(|| format!("button-{id}")) {
        crate::tag::note_text(&n, &label);
    }
    let b = button_with_bg(id, SharedString::default(), kind, bg_override);
    let b = crate::a11y::named(b, gpui::Role::Button, || label.clone());
    b.gap(z(4.)).child(gpui::svg().path(phoenix_theme::icons::path(icon)).flex_none().size(z(icon_px)).text_color(c(tok(fg)))).child(label)
}

pub fn button_sm(id: impl Into<ElementId>, label: impl Into<SharedString>, kind: BtnKind) -> gpui::Stateful<Div> {
    button(id, label, kind).h(z(30. + crate::viewport::hairline_css() * 2.)).min_w(z(60.)).px(z(10.67)).text_size(z(14.)).line_height(z(18.))
}

pub fn select_field(id: impl Into<ElementId>, title: SharedString, value: impl Into<SharedString>) -> gpui::Stateful<Div> {
    let value: SharedString = value.into();
    let spoken = value.clone();
    let id: ElementId = id.into();
    let nid = crate::tag::id_for(|| format!("field-{id}"));
    crate::a11y::role(div().id(id), gpui::Role::ComboBox)
        .when(crate::a11y::on(), move |d| d.aria_label(crate::a11y::titled(&title, &spoken)).aria_value(spoken))
        .h(z(40.))
        .pl(z(12.))
        .flex()
        .items_center()
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::INPUT_BORDER_DEFAULT)))
        .hover(|s| s.border_color(c(tok(idx::INPUT_BORDER_HOVER))))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .cursor_pointer()
        .node_opt("field", nid)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(value),
        )
        .child(
            div().w(z(36.)).h_full().flex().items_center().justify_center().pr(z(4.)).child(
                gpui::svg().path("icons/chevron.svg").size(z(20.)).text_color(c(tok(idx::TEXT_STRONG))),
            ),
        )
}

pub fn control_item(title: impl Into<SharedString>, desc: Option<SharedString>, trailing: Option<gpui::AnyElement>) -> Div {
    let title: SharedString = title.into();
    let nid = crate::tag::id_for(|| format!("setting-row-{}", crate::tag::slug(&title)));
    let tid = nid.as_ref().map(|n| format!("{n}-title"));
    let did = nid.as_ref().map(|n| format!("{n}-desc"));
    if let (Some(n), Some(t)) = (&nid, &tid) {
        crate::tag::note_text(n, &title);
        crate::tag::note_text(t, &title);
        if let (Some(d), Some(text)) = (&did, desc.as_ref()) {
            crate::tag::note_text(d, text);
        }
    }
    div()
        .flex()
        .gap(z(12.))
        .mx(z(-12.))
        .p(z(12.))
        .min_h(z(48.))
        .rounded(z(16.))
        .node_opt("setting-row", nid)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .justify_center()
                .gap(z(4.))
                .child(
                    div()
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(tok(idx::TEXT_STRONG)))
                        .node_opt("title", tid)
                        .child(title),
                )
                .children(desc.filter(|d| !d.is_empty()).map(|d| {
                    div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_SUBTLE))).node_opt("description", did).child(d)
                })),
        )
        .children(trailing.map(|t| div().flex_none().flex().items_center().justify_center().child(t)))
}

pub fn section_heading(t: impl Into<SharedString>, desc: Option<AnyElement>) -> Div {
    let t: SharedString = t.into();
    let nid = crate::tag::id_for(|| format!("heading-{}", crate::tag::slug(&t)));
    div()
        .node_opt("heading", nid)
        .flex()
        .flex_col()
        .gap(z(4.))
        .pb(z(24.))
        .child(div().text_size(z(24.)).line_height(z(32.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(t))
        .children(desc)
}

pub fn section_title(t: impl Into<SharedString>) -> Div {
    let t: SharedString = t.into();
    let nid = crate::tag::id_for(|| format!("heading-{}", crate::tag::slug(&t)));
    div()
        .pb(z(24.))
        .text_size(z(24.))
        .line_height(z(32.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::TEXT_STRONG)))
        .node_opt("heading", nid)
        .child(t)
}

#[cfg(test)]
mod tests {
    #[test]
    fn nearest_marker() {
        let v = [12., 14., 15., 16., 18., 20., 24.];
        assert_eq!(super::nearest(&v, 16.), 3);
        assert_eq!(super::nearest(&v, 23.), 6);
        assert_eq!(super::nearest(&v, 1.), 0);
    }
}
