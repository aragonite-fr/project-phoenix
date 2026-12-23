use std::time::{Duration, Instant};

use gpui::{Animation, AnimationExt, App, ElementId, SharedString, Transformation, div, prelude::*, svg};
use phoenix_api::rest::frecency::{GIF_FORMAT_IMAGE, GIF_FORMAT_VIDEO, NewFavoriteGif, favorite_gif_key};

use crate::{
    actions::ActionRequest,
    theme::{c, generated::idx, tok, z},
};

const SIZE: f32 = 32.;
const PAD: f32 = 6.;
const ICON: f32 = 20.;
const RADIUS: f32 = 5.;
const MEDIA_INSET: f32 = 6.;
const PICKER_INSET: f32 = 4.;
const PULSE_MS: u64 = 500;
const RIPPLE_MS: u64 = 450;
const BOUNCE_MS: u64 = 400;

thread_local! {
    static PULSE: std::cell::RefCell<Option<(String, Instant, usize)>> = const { std::cell::RefCell::new(None) };
}

pub fn in_media(id: impl Into<SharedString>, gif: NewFavoriteGif, group: SharedString, cx: &App) -> gpui::Stateful<gpui::Div> {
    button(id, gif, group, cx).top(z(MEDIA_INSET)).left(z(MEDIA_INSET))
}

pub fn in_picker(id: impl Into<SharedString>, gif: NewFavoriteGif, group: SharedString, cx: &App) -> gpui::Stateful<gpui::Div> {
    button(id, gif, group, cx).top(z(PICKER_INSET)).right(z(PICKER_INSET))
}

pub fn is_favorite(url: &str, cx: &App) -> bool {
    let key = favorite_gif_key(url);
    cx.try_global::<crate::ui::pickers::Pickers>()
        .and_then(|p| p.frecency.as_ref())
        .is_some_and(|f| f.favorite_gifs.iter().any(|g| &*g.url == url || *g.url == *key))
}

pub fn format_of(src: &str) -> i32 {
    let p = src.split(['?', '#']).next().unwrap_or(src).to_ascii_lowercase();
    if p.ends_with(".mp4") || p.ends_with(".webm") { GIF_FORMAT_VIDEO } else { GIF_FORMAT_IMAGE }
}

pub use phoenix_chat_ui::row::animated_attachment;

fn pulse(key: &str) -> Option<usize> {
    PULSE.with(|p| {
        let p = p.borrow();
        let (k, at, n) = p.as_ref()?;
        (k == key && at.elapsed() < Duration::from_millis(PULSE_MS)).then_some(*n)
    })
}

fn toggle(gif: NewFavoriteGif, on: bool, window: &mut gpui::Window, cx: &mut App) {
    let key = gif.url.clone();
    PULSE.with(|p| {
        let mut p = p.borrow_mut();
        let n = p.as_ref().map(|x| x.2 + 1).unwrap_or(0);
        *p = Some((key.clone(), Instant::now(), n));
    });
    let req = ActionRequest::FavoriteGif { url: key, add: (!on).then_some(gif) };
    crate::ui::pickers::with_app(cx, window, move |a, _, cx| a.set_favorite_expression(req, cx));
    window.refresh();
}

fn bounce(t: f32) -> f32 {
    if t < 0.25 {
        1. - 0.4 * (t / 0.25)
    } else if t < 0.5 {
        0.6 + 0.6 * ((t - 0.25) / 0.25)
    } else {
        1.2 - 0.2 * ((t - 0.5) / 0.5)
    }
}

fn ripple(t: f32) -> (f32, f32) {
    if t < 0.9 {
        let k = t / 0.9;
        (0.4 + 1.0 * k, 1. - k)
    } else {
        (1.4 + 0.2 * ((t - 0.9) / 0.1), 0.)
    }
}

pub fn button(id: impl Into<SharedString>, gif: NewFavoriteGif, group: SharedString, cx: &App) -> gpui::Stateful<gpui::Div> {
    let id: SharedString = id.into();
    let on = is_favorite(&gif.url, cx);
    let label = if on { crate::t!("gif.unfavorite") } else { crate::t!("gif.favorite") };
    let yellow = c(tok(idx::YELLOW_300));
    let strong = c(tok(idx::ICON_STRONG));
    let icon = crate::icons::path(if on { "star" } else { "star-outline" });
    let pulsing = if on { pulse(&gif.url) } else { None };
    let btn_group: SharedString = format!("gif-fav-btn-{id}").into();
    let glyph = svg().path(icon).size(z(ICON)).text_color(if on { yellow } else { strong }).group_hover(btn_group.clone(), move |s| s.text_color(yellow));
    let glyph: gpui::AnyElement = match pulsing {
        Some(n) => glyph
            .with_animation(ElementId::Name(format!("gif-fav-bounce-{id}-{n}").into()), Animation::new(Duration::from_millis(BOUNCE_MS)), |s, t| {
                s.with_transformation(Transformation::scale(gpui::size(bounce(t), bounce(t))))
            })
            .into_any_element(),
        None => glyph.into_any_element(),
    };
    let ring = pulsing.map(|n| {
        div()
            .absolute()
            .inset_0()
            .rounded_full()
            .border_2()
            .border_color(yellow)
            .with_animation(ElementId::Name(format!("gif-fav-ripple-{id}-{n}").into()), Animation::new(Duration::from_millis(RIPPLE_MS)), |d, t| {
                let (s, o) = ripple(t);
                let inset = SIZE * (1. - s) / 2.;
                d.top(z(inset)).left(z(inset)).right(z(inset)).bottom(z(inset)).opacity(o)
            })
    });
    div()
        .id(ElementId::Name(format!("gif-fav-{id}").into()))
        .absolute()
        .size(z(SIZE))
        .p(z(PAD))
        .rounded(z(RADIUS))
        .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
        .opacity(0.)
        .group_hover(group, |s| s.opacity(1.))
        .group(btn_group)
        .cursor_pointer()
        .child(div().size(z(ICON)).flex().items_center().justify_center().child(glyph))
        .children(ring)
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || label.clone()))
        .tooltip(crate::ui::tooltip::tip(label))
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            toggle(gif.clone(), on, window, cx);
        })
}
