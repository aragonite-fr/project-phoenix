use gpui::prelude::FluentBuilder as _;
use gpui::{Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, svg};
use phoenix_theme::icons::lottie_icons::Lottie;
use phoenix_theme::{c, generated::idx, tok, z};

use crate::hover::*;
use crate::icon::Icon;

pub fn composer_button(id: &'static str, i: Icon) -> gpui::Stateful<Div> {
    composer_button_ext(id, i, 20., true)
}

pub fn composer_lottie(id: &str) -> Option<Lottie> {
    match id {
        "gift" => Some(Lottie::Gift),
        "gif" => Some(Lottie::Gif),
        "sticker" => Some(Lottie::Sticker),
        _ => None,
    }
}

pub fn composer_button_ext(id: &'static str, i: Icon, glyph: f32, hover_bg: bool) -> gpui::Stateful<Div> {
    composer_button_full(id, i, glyph, hover_bg, false)
}

fn composer_label(id: &str) -> Option<&'static str> {
    match id {
        "attach" => Some("attach.upload"),
        "gift" => Some("nitro.gift"),
        "gif" => Some("picker.gifs"),
        "sticker" => Some("picker.stickers"),
        "emoji" | "edit-emoji" | "forum-compose-emoji" => Some("picker.emoji"),
        _ => None,
    }
}

pub fn composer_button_full(id: &'static str, i: Icon, glyph: f32, hover_bg: bool, active: bool) -> gpui::Stateful<Div> {
    use gpui::IntoElement as _;
    let k = key(("composer-btn", id));
    let fallback = move || {
        svg()
            .path(i.path())
            .size(z(glyph))
            .flex_none()
            .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
            .group_hover(id, |s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER))))
            .id("glyph")
            .group_active(id, |s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE))))
            .into_any_element()
    };
    let size = glyph * phoenix_theme::zoom();
    let colors = (c(tok(idx::INTERACTIVE_TEXT_DEFAULT)), c(tok(idx::INTERACTIVE_TEXT_HOVER)));
    let glyph_el = match composer_lottie(id) {
        Some(kind) => crate::hover_icon::icon(k, kind, false, size, colors, fallback),
        None if id == "emoji" => crate::hover_icon::emoji_button(k, active, size, colors.0, fallback),
        None => fallback(),
    };
    let el = track(div().id(id), k)
        .relative()
        .when(hover_bg, |d| d.child(fade_layer(k, gpui::transparent_black(), c(tok(idx::INTERACTIVE_BACKGROUND_SELECTED)), 200, EASE, 8.)))
        .group(id)
        .size(z(32.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(z(8.))
        .cursor_pointer()
        .child(glyph_el)
        .when(composer_lottie(id).is_some(), |d| d.on_click(move |_, _, _| crate::hover_icon::clicked(k)));
    let el = match composer_label(id) {
        Some(name) => crate::a11y::named(el, gpui::Role::Button, || phoenix_i18n::t!(name)),
        None => el,
    };
    let dx = if id == "emoji" { -4. } else { 0. };
    crate::focus_ring::ring_inset(el, k, if hover_bg { 8. } else { 4. }, dx, 4.)
}

pub fn roll_place(line: f32, pos: f32) -> ((f32, f32), (f32, f32)) {
    let d = 1.07 * line;
    ((-d * pos, 1. - pos), (d * (1. - pos), pos))
}

pub fn hover_roll(key: u64, line: f32, default: gpui::AnyElement, hovered: gpui::AnyElement) -> Div {
    use gpui::{IntoElement, PresentTransitionExt};
    const MS: u64 = 220;
    let (over, at, animating) = match state(key) {
        Some((o, a)) => (o, a, a.elapsed() < std::time::Duration::from_millis(MS)),
        None => (false, std::time::Instant::now(), false),
    };
    let wrap = |el: gpui::AnyElement, front: bool| {
        let base = div().w_full().relative().child(el);
        if front { base } else { base.absolute().left_0().top_0().size_full() }
    };
    let layer = |el: gpui::AnyElement, front: bool| -> gpui::AnyElement {
        let pick = move |pos: f32| if front { roll_place(line, pos).0 } else { roll_place(line, pos).1 };
        let (to_pos, from_pos) = if over { (1., 0.) } else { (0., 1.) };
        let ((y1, o1), (y0, o0)) = (pick(to_pos), pick(from_pos));
        let el = wrap(el, front).top(gpui::px(y1)).opacity(if animating { 1. } else { o1 });
        let t = animating.then(|| {
            gpui::Transition::ease(std::time::Duration::from_millis(MS), gpui::CubicBezier(0.25, 0.1, 0.25, 1.))
                .start(at)
                .translate(gpui::point(gpui::px(0.), gpui::px(y0 - y1)), gpui::point(gpui::px(0.), gpui::px(0.)))
                .opacity(o0, o1)
                .keep_masks()
        });
        el.present_transition(gpui::ElementId::NamedInteger(if front { "roll-front".into() } else { "roll-back".into() }, key), t).into_any_element()
    };
    div().relative().w_full().h(gpui::px(line)).overflow_hidden().child(layer(default, true)).child(layer(hovered, false))
}

pub fn below_tip(text: gpui::SharedString, button_w: f32, button_h: f32) -> gpui::AnyElement {
    use gpui::{AnchoredPositionMode, FontWeight, IntoElement, anchored, deferred, point};
    let bg = c(tok(idx::BACKGROUND_SURFACE_HIGH));
    let mut caret = div().flex().flex_col().items_center();
    for i in 0..5 {
        caret = caret.child(div().w(z(1. + 2. * i as f32)).h(z(1.)).bg(bg));
    }
    const SPAN: f32 = 240.;
    let card = div()
        .max_w(z(200.))
        .px(z(12.))
        .py(z(8.))
        .rounded(z(8.))
        .bg(bg)
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow(vec![gpui::BoxShadow {
            color: gpui::hsla(0., 0., 0., 0.24),
            offset: point(z(0.), z(12.)),
            blur_radius: z(24.),
            spread_radius: z(0.),
            inset: false,
        }])
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .whitespace_nowrap()
        .child(text);
    let tip = deferred(
        anchored().position_mode(AnchoredPositionMode::Local).position(point(z(button_w / 2. - SPAN / 2.), z(button_h + 6.))).child(tip_zoom(
            "below-tip",
            (0.5, 0.),
            div().w(z(SPAN)).flex().flex_col().items_center().child(caret).child(card),
        )),
    )
    .with_priority(2);
    div().absolute().top_0().left_0().child(tip).into_any_element()
}

pub fn header_button(id: &'static str, path: gpui::SharedString, selected: bool, label: gpui::SharedString) -> gpui::Stateful<Div> {
    let k = key(("hdr-btn", id));
    let rest = c(tok(if selected { idx::ICON_STRONG } else { idx::ICON_MUTED }));
    let hover = c(tok(if selected { idx::ICON_STRONG } else { idx::ICON_SUBTLE }));
    crate::a11y::named(track(div().id(id), k), gpui::Role::Button, || label.clone())
        .group(id)
        .relative()
        .size(z(32.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(
            svg()
                .path(path)
                .size(z(20.))
                .flex_none()
                .text_color(rest)
                .group_hover(id, move |s| s.text_color(hover)),
        )
        .children(tip_shown(k).then(|| below_tip(label, 32., 32.)))
        .map(|d| hide_tip_on_click(d, k))
        .map(|d| crate::focus_ring::ring(d, k, 4.))
}

pub fn header_button_disabled(id: &'static str, path: gpui::SharedString, label: gpui::SharedString) -> gpui::Stateful<Div> {
    let k = key(("hdr-btn", id));
    crate::a11y::named(track(div().id(id), k), gpui::Role::Button, || label.clone())
        .relative()
        .size(z(32.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(svg().path(path).size(z(20.)).flex_none().text_color(c(tok(idx::CHANNEL_ICON))))
        .children(tip_shown(k).then(|| below_tip(label, 32., 32.)))
        .map(|d| hide_tip_on_click(d, k))
}
