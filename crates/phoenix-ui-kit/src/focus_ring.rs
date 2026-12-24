use phoenix_theme::z;
use gpui::prelude::FluentBuilder as _;
use gpui::{App, Div, FocusHandle, InteractiveElement, ParentElement, Stateful, Styled, Window, div, rgb};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

pub const RING: u32 = 0x00b0f4;
const WIDTH: f32 = 4.;

pub const BACK_KEY: u64 = 0x7068_785f_6261_636b;
pub const ACCOUNT_KEY: u64 = 0x7068_785f_6163_6374;

#[derive(Default)]
struct Modals {
    entered: Vec<(u64, Option<FocusHandle>)>,
    settled: Vec<u64>,
    before: Option<FocusHandle>,
    inside: Option<FocusHandle>,
}

thread_local! {
    static HANDLES: RefCell<HashMap<u64, FocusHandle>> = Default::default();
    static WANTED: RefCell<Vec<(u64, bool)>> = Default::default();
    static VISIBLE: Cell<Option<u64>> = const { Cell::new(None) };
    static TABBED: RefCell<Option<FocusHandle>> = const { RefCell::new(None) };
    static LAYERS: RefCell<Vec<u64>> = Default::default();
    static BELOW: RefCell<Vec<u64>> = Default::default();
    static MODALS: RefCell<Modals> = Default::default();
}

pub fn sync(window: &Window, cx: &mut App) -> bool {
    let layers = LAYERS.with(|l| std::mem::take(&mut *l.borrow_mut()));
    BELOW.with(|b| *b.borrow_mut() = layers);
    let wanted: Vec<(u64, bool)> = WANTED.with(|w| std::mem::take(&mut *w.borrow_mut()));
    let created = !wanted.is_empty();
    HANDLES.with(|h| {
        let mut h = h.borrow_mut();
        for (k, stop) in wanted {
            h.entry(k).or_insert_with(|| cx.focus_handle().tab_stop(stop));
        }
        let tabbed = TABBED.with(|t| t.borrow().clone()).filter(|t| t.is_focused(window));
        let focused = tabbed.and_then(|t| h.iter().find(|(_, f)| *f == &t).map(|(k, _)| *k));
        VISIBLE.with(|v| v.set(focused));
    });
    created
}

pub fn trap_modal(el: Stateful<Div>, key: u64) -> Stateful<Div> {
    let key = LAYERS.with(|l| {
        let mut l = l.borrow_mut();
        let mut key = key;
        while l.contains(&key) {
            key = key.wrapping_add(1);
        }
        l.push(key);
        key
    });
    let Some(h) = handle(key, false) else { return el };
    el.track_focus(&h)
}

pub fn depth() -> usize {
    LAYERS.with(|l| l.borrow().len())
}

pub fn layer_shown() -> bool {
    depth() > 0
}

pub fn layer_open() -> bool {
    depth() > 0 || BELOW.with(|b| !b.borrow().is_empty())
}

fn existing(key: u64) -> Option<FocusHandle> {
    HANDLES.with(|h| h.borrow().get(&key).cloned())
}

fn top_layer() -> Option<FocusHandle> {
    LAYERS.with(|l| l.borrow().last().copied()).and_then(existing)
}

pub fn button_focused(window: &Window, cx: &App) -> bool {
    top_layer().is_some_and(|h| h.contains_focused(window, cx) && !h.is_focused(window))
}

pub fn settle(window: &mut Window, cx: &mut App) {
    let layers = LAYERS.with(|l| l.borrow().clone());
    MODALS.with(|m| {
        let m = &mut *m.borrow_mut();
        let focused = window.focused(cx);
        let mut closed = None;
        while m.entered.last().is_some_and(|(k, _)| !layers.contains(k)) {
            closed = m.entered.pop();
        }
        m.entered.retain(|(k, _)| layers.contains(k));
        if let Some((key, Some(back))) = closed
            && (focused.is_none() || focused == m.inside || focused == existing(key))
        {
            window.focus(&back, cx);
        }
        if let Some(&top) = layers.last()
            && let Some(h) = existing(top)
        {
            if !m.entered.iter().any(|(k, _)| *k == top) {
                m.entered.push((top, m.before.clone()));
                if !h.contains_focused(window, cx) {
                    window.focus(&h, cx);
                }
            }
            if focused.is_some() && focused == m.inside && !h.contains_focused(window, cx) {
                window.focus(&h, cx);
            }
            if h.contains_focused(window, cx) {
                m.inside = window.focused(cx);
            }
        }
        if layers.last().is_none_or(|top| m.entered.iter().any(|(k, _)| k == top)) {
            m.before = window.focused(cx);
        }
        if m.settled != layers {
            m.settled = layers;
            window.refresh();
        }
    });
}

pub fn tab_focused(handle: &FocusHandle, window: &Window) -> bool {
    handle.is_focused(window) && TABBED.with(|t| t.borrow().as_ref() == Some(handle))
}

pub fn shown(key: u64) -> bool {
    VISIBLE.with(|v| v.get()) == Some(key)
}

pub fn focus_key(key: u64, window: &mut Window, cx: &mut App) -> bool {
    let Some(h) = HANDLES.with(|h| h.borrow().get(&key).cloned()) else { return false };
    window.focus(&h, cx);
    TABBED.with(|t| *t.borrow_mut() = Some(h));
    window.refresh();
    true
}

pub fn known(key: u64) -> bool {
    HANDLES.with(|h| h.borrow().contains_key(&key))
}

pub fn focused_key(window: &Window) -> Option<u64> {
    HANDLES.with(|h| h.borrow().iter().find(|(_, f)| f.is_focused(window)).map(|(k, _)| *k))
}

pub fn owns_focus(window: &Window) -> bool {
    HANDLES.with(|h| h.borrow().values().any(|f| f.is_focused(window)))
}

fn handle(key: u64, stop: bool) -> Option<FocusHandle> {
    let h = existing(key);
    if h.is_none() {
        WANTED.with(|w| w.borrow_mut().push((key, stop)));
    }
    h
}

pub fn ring(el: Stateful<Div>, key: u64, radius: f32) -> Stateful<Div> {
    ring_inset(el, key, radius, 0., 0.)
}

pub fn ring_inset(el: Stateful<Div>, key: u64, radius: f32, dx: f32, dy: f32) -> Stateful<Div> {
    ring_inset_edges(el, key, radius, dx, dy, dx, dy)
}

pub fn ring_inset_edges(
    el: Stateful<Div>,
    key: u64,
    radius: f32,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
) -> Stateful<Div> {
    let Some(h) = handle(key, true) else { return el };
    let shown = VISIBLE.with(|v| v.get()) == Some(key);
    el.track_focus(&h).when(shown, |el| el.child(ring_box_edges(radius, left, top, right, bottom)))
}

pub fn ring_box(radius: f32, dx: f32, dy: f32) -> Div {
    ring_box_edges(radius, dx, dy, dx, dy)
}

pub fn ring_box_edges(radius: f32, left: f32, top: f32, right: f32, bottom: f32) -> Div {
    div()
        .absolute()
        .left(z(left - WIDTH))
        .right(z(right - WIDTH))
        .top(z(top - WIDTH))
        .bottom(z(bottom - WIDTH))
        .border(z(WIDTH))
        .border_color(rgb(RING))
        .rounded(z(radius + WIDTH))
}

pub fn tab(back: bool, window: &mut Window, cx: &mut App) {
    let step = |w: &mut Window, cx: &mut App| {
        if back {
            w.focus_prev(cx);
        } else {
            w.focus_next(cx);
        }
    };
    step(window, cx);
    if let Some(scope) = top_layer() {
        let mut seen = Vec::new();
        while !scope.contains_focused(window, cx) {
            let now = window.focused(cx);
            if seen.contains(&now) {
                window.focus(&scope, cx);
                break;
            }
            seen.push(now);
            step(window, cx);
        }
    }
    let now = window.focused(cx);
    TABBED.with(|t| *t.borrow_mut() = now);
    window.refresh();
}
