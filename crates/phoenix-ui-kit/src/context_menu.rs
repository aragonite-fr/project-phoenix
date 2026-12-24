use phoenix_theme::z;
use std::rc::Rc;

use crate::tag::Tag as _;
use gpui::{
    AnyElement, App, ClickEvent, FontWeight, IntoElement, MouseButton, ParentElement, Pixels, Point,
    SharedString, Styled, Window, anchored, div, prelude::*, svg,
};

use phoenix_theme::{c, generated::idx, tok};

pub type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub type Dismiss = Rc<dyn Fn(&mut Window, &mut App)>;
type ActiveMenu = (Rc<Vec<Nav>>, Point<Pixels>, Dismiss);

pub enum MenuItem {
    Action { label: SharedString, icon: Option<SharedString>, subtext: Option<SharedString>, danger: bool, trailing: Option<SharedString>, on_click: Handler },
    Separator,
    Label(SharedString),
    Custom(AnyElement),
    Submenu { label: SharedString, items: Vec<MenuItem>, icon: Option<SharedString>, subtext: Option<SharedString>, danger: bool, on_click: Option<Handler> },
    Check {
        label: SharedString,
        checked: bool,
        radio: bool,
        subtext: Option<SharedString>,
        icon: Option<SharedString>,
        danger: bool,
        disabled: bool,
        dot: Option<u32>,
        on_click: Handler,
    },
    Disabled { label: SharedString, icon: Option<SharedString> },
    Leading { label: SharedString, leading: AnyElement, subtext: Option<SharedString>, on_click: Option<Handler> },
}

thread_local! {
    static OPEN_SUB: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    static HL_ROOT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    static HL_SUB: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    static ACTIVE: std::cell::RefCell<Option<ActiveMenu>> = const { std::cell::RefCell::new(None) };
    static HOVER_TICKET: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static ACTIVE_VIEW: std::cell::Cell<Option<gpui::EntityId>> = const { std::cell::Cell::new(None) };
}

pub fn begin_frame() {
    if !ACTIVE_VIEW.get().is_some_and(crate::hover::view_kept) {
        ACTIVE.with(|a| a.borrow_mut().take());
    }
}

pub fn begin_view(view: gpui::EntityId) {
    if ACTIVE_VIEW.get() == Some(view) {
        ACTIVE.with(|a| a.borrow_mut().take());
    }
}

pub fn is_open() -> bool {
    ACTIVE.with(|a| a.borrow().is_some())
}

pub fn on_key(ks: &gpui::Keystroke, w: &mut Window, cx: &mut App) -> bool {
    if ks.modifiers.modified() {
        return false;
    }
    let Some((nav, pos, dismiss)) = ACTIVE.with(|a| a.borrow().clone()) else { return false };
    handle_key(&ks.key, &nav, pos, &dismiss, w, cx)
}

fn set_hl(depth: u8, v: Option<usize>, w: &mut Window) {
    let cell = if depth == 0 { &HL_ROOT } else { &HL_SUB };
    if cell.with(|c| c.replace(v)) != v {
        w.refresh();
    }
}

#[doc(hidden)]
pub fn debug_open_submenu(ix: usize) {
    OPEN_SUB.with(|c| c.set(Some(ix)));
    HL_ROOT.with(|c| c.set(Some(ix)));
}

fn cancel_hover_switch() -> u64 {
    HOVER_TICKET.with(|ticket| {
        let next = ticket.get().wrapping_add(1);
        ticket.set(next);
        next
    })
}

fn hover_item(depth: u8, index: usize, submenu: bool, w: &mut Window, cx: &App) {
    let ticket = cancel_hover_switch();
    if depth != 0 {
        set_hl(depth, Some(index), w);
        return;
    }
    let select = move |w: &mut Window| {
        set_hl(0, Some(index), w);
        set_hl(1, None, w);
        set_open_sub(submenu.then_some(index), w);
    };
    if OPEN_SUB.with(|open| open.get().is_some_and(|current| current != index)) {
        w.spawn(cx, async move |cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(180)).await;
            let _ = cx.update(|w, _| {
                if HOVER_TICKET.with(|latest| latest.get() == ticket) {
                    select(w);
                }
            });
        }).detach();
    } else {
        select(w);
    }
}

pub fn reset_state() {
    cancel_hover_switch();
    OPEN_SUB.with(|c| c.set(None));
    HL_ROOT.with(|c| c.set(None));
    HL_SUB.with(|c| c.set(None));
    FLIP_REFRESHES.with(|r| r.borrow_mut().clear());
    PLACED.with(|m| {
        for p in m.borrow_mut().values_mut() {
            p.sub = [0.; 4];
        }
    });
}

enum Nav {
    Skip,
    Act(Handler),
    Sub(Vec<Option<Handler>>, Option<Handler>),
}

fn nav_of(items: &[MenuItem]) -> Vec<Nav> {
    items
        .iter()
        .map(|i| match i {
            MenuItem::Check { disabled: true, .. } => Nav::Skip,
            MenuItem::Action { on_click, .. } | MenuItem::Check { on_click, .. } => Nav::Act(on_click.clone()),
            MenuItem::Leading { on_click: Some(h), .. } => Nav::Act(h.clone()),
            MenuItem::Submenu { items, on_click, .. } => Nav::Sub(
                items
                    .iter()
                    .map(|i| match i {
                        MenuItem::Check { disabled: true, .. } => None,
                        MenuItem::Action { on_click, .. } | MenuItem::Check { on_click, .. } => {
                            Some(on_click.clone())
                        }
                        MenuItem::Leading { on_click, .. } => on_click.clone(),
                        _ => None,
                    })
                    .collect(),
                on_click.clone(),
            ),
            _ => Nav::Skip,
        })
        .collect()
}

fn step(ok: &[bool], cur: Option<usize>, dir: isize) -> Option<usize> {
    let n = ok.len() as isize;
    if n == 0 || !ok.iter().any(|b| *b) {
        return None;
    }
    let mut i = match cur {
        Some(c) => c as isize,
        None if dir > 0 => -1,
        None => n,
    };
    for _ in 0..n {
        i = (i + dir).rem_euclid(n);
        if ok[i as usize] {
            return Some(i as usize);
        }
    }
    None
}

fn keyboard_click(pos: Point<Pixels>) -> ClickEvent {
    ClickEvent::Keyboard(gpui::KeyboardClickEvent {
        button: gpui::KeyboardButton::Enter,
        bounds: gpui::Bounds::new(pos, gpui::size(z(0.), z(0.))),
    })
}

fn handle_key(key: &str, nav: &[Nav], pos: Point<Pixels>, dismiss: &Dismiss, w: &mut Window, cx: &mut App) -> bool {
    let root = HL_ROOT.with(|c| c.get());
    let sub = HL_SUB.with(|c| c.get());
    let open = OPEN_SUB.with(|c| c.get());
    let sub_list = open.and_then(|o| match nav.get(o) {
        Some(Nav::Sub(v, _)) => Some(v),
        _ => None,
    });
    let in_sub = sub.is_some() && sub_list.is_some();
    let root_ok: Vec<bool> = nav.iter().map(|n| !matches!(n, Nav::Skip)).collect();
    if matches!(key, "down" | "up" | "tab" | "home" | "end" | "right" | "left" | "escape" | "enter" | "space") {
        cancel_hover_switch();
    }
    match key {
        "down" | "up" | "tab" => {
            let dir = if key == "up" { -1 } else { 1 };
            if in_sub {
                let ok: Vec<bool> = sub_list.unwrap().iter().map(Option::is_some).collect();
                set_hl(1, step(&ok, sub, dir), w);
            } else {
                let next = step(&root_ok, root, dir);
                set_hl(0, next, w);
                set_open_sub(None, w);
            }
        }
        "home" | "end" => {
            let dir = if key == "home" { 1 } else { -1 };
            if in_sub {
                let ok: Vec<bool> = sub_list.unwrap().iter().map(Option::is_some).collect();
                set_hl(1, step(&ok, None, dir), w);
            } else {
                set_hl(0, step(&root_ok, None, dir), w);
                set_open_sub(None, w);
            }
        }
        "right" if !in_sub => {
            if let Some(r) = root
                && let Some(Nav::Sub(v, _)) = nav.get(r)
            {
                set_open_sub(Some(r), w);
                let ok: Vec<bool> = v.iter().map(Option::is_some).collect();
                set_hl(1, step(&ok, None, 1), w);
            }
        }
        "left" if sub_list.is_some() => {
            set_hl(1, None, w);
            set_open_sub(None, w);
        }
        "escape" => {
            if sub_list.is_some() {
                set_hl(1, None, w);
                set_open_sub(None, w);
            } else {
                dismiss(w, cx);
            }
        }
        "enter" | "space" => {
            if in_sub {
                if let Some(Some(h)) = sub.and_then(|s| sub_list.unwrap().get(s)) {
                    h(&keyboard_click(pos), w, cx);
                    dismiss(w, cx);
                }
            } else if let Some(item) = root.and_then(|r| nav.get(r)) {
                match item {
                    Nav::Act(h) => {
                        h(&keyboard_click(pos), w, cx);
                        dismiss(w, cx);
                    }
                    Nav::Sub(_, Some(h)) => {
                        h(&keyboard_click(pos), w, cx);
                        dismiss(w, cx);
                    }
                    Nav::Sub(_, None) => return handle_key("right", nav, pos, dismiss, w, cx),
                    Nav::Skip => {}
                }
            }
        }
        _ => return false,
    }
    true
}

fn set_open_sub(v: Option<usize>, w: &mut Window) {
    if OPEN_SUB.with(|c| c.replace(v)) != v {
        w.refresh();
    }
}

impl MenuItem {
    pub fn action(
        label: impl Into<SharedString>,
        icon: Option<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::Action { label: label.into(), icon, subtext: None, danger: false, trailing: None, on_click: Rc::new(on_click) }
    }

    pub fn disabled(label: impl Into<SharedString>, icon: Option<SharedString>) -> Self {
        Self::Disabled { label: label.into(), icon }
    }

    pub fn danger(
        label: impl Into<SharedString>,
        icon: Option<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::Action { label: label.into(), icon, subtext: None, danger: true, trailing: None, on_click: Rc::new(on_click) }
    }

    pub fn check(
        label: impl Into<SharedString>,
        checked: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::Check { label: label.into(), checked, radio: false, subtext: None, icon: None, danger: false, disabled: false, dot: None, on_click: Rc::new(on_click) }
    }

    pub fn radio(
        label: impl Into<SharedString>,
        checked: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::Check { label: label.into(), checked, radio: true, subtext: None, icon: None, danger: false, disabled: false, dot: None, on_click: Rc::new(on_click) }
    }

    pub fn as_danger(mut self) -> Self {
        if let Self::Action { danger, .. } | Self::Submenu { danger, .. } | Self::Check { danger, .. } = &mut self {
            *danger = true;
        }
        self
    }

    pub fn as_disabled(mut self) -> Self {
        if let Self::Check { disabled, .. } = &mut self {
            *disabled = true;
        }
        self
    }

    pub fn with_dot(mut self, color: u32) -> Self {
        if let Self::Check { dot, .. } = &mut self {
            *dot = Some(color);
        }
        self
    }

    pub fn with_subtext(mut self, text: impl Into<SharedString>) -> Self {
        if let Self::Action { subtext, .. } | Self::Submenu { subtext, .. } | Self::Check { subtext, .. } = &mut self {
            *subtext = Some(text.into());
        }
        self
    }

    pub fn with_icon(mut self, name: &str) -> Self {
        if let Self::Action { icon, .. } | Self::Submenu { icon, .. } | Self::Check { icon, .. } = &mut self {
            *icon = Some(phoenix_theme::icons::path(name));
        }
        self
    }

    pub fn with_trailing(mut self, name: &str) -> Self {
        if let Self::Action { trailing, .. } = &mut self {
            *trailing = Some(phoenix_theme::icons::path(name));
        }
        self
    }

    pub fn with_shortcut(mut self, keys: &str) -> Self {
        if let Self::Action { icon, .. } = &mut self {
            *icon = Some(format!("{KBD}{keys}").into());
        }
        self
    }

    pub fn leading(
        label: impl Into<SharedString>,
        leading: AnyElement,
        subtext: Option<SharedString>,
        on_click: Option<Handler>,
    ) -> Self {
        Self::Leading { label: label.into(), leading, subtext, on_click }
    }

    pub fn submenu(label: impl Into<SharedString>, items: Vec<MenuItem>) -> Self {
        Self::Submenu { label: label.into(), items, icon: None, subtext: None, danger: false, on_click: None }
    }

    pub fn submenu_with_icon(label: impl Into<SharedString>, icon: &str, items: Vec<MenuItem>) -> Self {
        Self::Submenu { label: label.into(), items, icon: Some(phoenix_theme::icons::path(icon)), subtext: None, danger: false, on_click: None }
    }
}

pub const MENU_W: f32 = 220.;
const MENU_MIN_W: f32 = 188.;
const MANA_MIN_W: f32 = 144.;
const MANA_VIEWPORT_PAD: f32 = 48.;
const VIEWPORT_MAX_PAD: f32 = 16.;
const MANA_SUB_SHIFT: f32 = 8.;
pub const MANA_EXPERIMENT: &str = "2025-11-mana-context-menu";
static MANA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_mana(on: bool) {
    MANA.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn mana() -> bool {
    MANA.load(std::sync::atomic::Ordering::Relaxed)
}

fn min_w(depth: u8) -> f32 {
    if depth == 0 && mana() { MANA_MIN_W } else { MENU_MIN_W }
}

fn max_h_pad() -> f32 {
    if mana() { MANA_VIEWPORT_PAD } else { VIEWPORT_MAX_PAD }
}

fn sub_overlap() -> f32 {
    if mana() { SUB_OVERLAP } else { SUB_OVERLAP - MANA_SUB_SHIFT }
}
const MENU_MAX_W: f32 = 320.;
const VIEWPORT_PAD: f32 = 8.;
pub const EMOJI_ICON: &str = "emoji:";
pub const KBD: &str = "kbd:";
const SUB_OVERLAP: f32 = 5.;
const CHEVRON: &str = "chevron-right";
const CHECK: &str = "check";

const FLIP_PAD: f32 = 48.;
const SUB_MAX_H: f32 = 360.;

thread_local! {
    static VIEW_H: std::cell::Cell<f32> = const { std::cell::Cell::new(700.) };
    static VIEWPORT: std::cell::Cell<Option<gpui::Size<Pixels>>> = const { std::cell::Cell::new(None) };
    static HAIRLINE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.) };
    static PLACED: std::cell::RefCell<std::collections::HashMap<&'static str, Placed>> = std::cell::RefCell::new(std::collections::HashMap::new());
    static FLIP_REFRESHES: std::cell::RefCell<Vec<(Option<usize>, u8)>> = const { std::cell::RefCell::new(Vec::new()) };
    static CURSOR_X: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
}

#[derive(Clone, Copy, Default)]
struct Placed {
    root: [f32; 4],
    sub: [f32; 4],
    view_w: f32,
}

const FLIP_REFRESHES_PER_SUB: u8 = 2;
const FLIP_REFRESHES_PER_MENU: usize = 16;

fn take_flip_refresh(sub: Option<usize>) -> bool {
    FLIP_REFRESHES.with(|r| {
        let mut r = r.borrow_mut();
        if r.iter().map(|&(_, n)| usize::from(n)).sum::<usize>() >= FLIP_REFRESHES_PER_MENU {
            return false;
        }
        match r.iter_mut().find(|(k, _)| *k == sub) {
            Some((_, n)) if *n >= FLIP_REFRESHES_PER_SUB => false,
            Some((_, n)) => {
                *n += 1;
                true
            }
            None => {
                r.push((sub, 1));
                true
            }
        }
    })
}

fn sub_flips(p: Placed) -> bool {
    let w = if p.sub[2] > p.sub[0] { p.sub[2] - p.sub[0] } else { min_w(1) };
    let right = p.view_w - FLIP_PAD - (p.root[2] - sub_overlap());
    let left = p.root[0] + sub_overlap() - FLIP_PAD;
    p.view_w > 0. && w > right && left > right
}

fn root_flips(p: Placed, x: f32) -> bool {
    let w = p.root[2] - p.root[0];
    p.view_w > 0. && w > 0. && x + w > p.view_w - VIEWPORT_PAD && x - w >= VIEWPORT_PAD
}

fn measure(id: &'static str, depth: u8) -> impl IntoElement {
    gpui::canvas(
        move |b, w, _| {
            let k = f32::from(z(1.)).max(0.01);
            let edges = [b.left(), b.top(), b.right(), b.bottom()].map(|v| f32::from(v) / k);
            let (before, p) = PLACED.with(|m| {
                let mut map = m.borrow_mut();
                let entry = map.entry(id).or_default();
                let before = *entry;
                if depth == 0 {
                    entry.root = edges;
                    entry.view_w = f32::from(w.viewport_size().width) / k;
                } else {
                    entry.sub = edges;
                }
                (before, *entry)
            });
            let root_changed = depth == 0 && CURSOR_X.get().is_some_and(|x| root_flips(p, x) != root_flips(before, x));
            let sub_changed = OPEN_SUB.with(std::cell::Cell::get).is_some() && sub_flips(p) != sub_flips(before);
            if (root_changed || sub_changed) && take_flip_refresh(OPEN_SUB.with(std::cell::Cell::get)) {
                w.on_next_frame(|w, _| w.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

pub fn root_bounds() -> Option<[f32; 4]> {
    is_open().then(|| PLACED.with(|m| m.borrow().get("context-menu").map(|p| p.root))).flatten()
}

#[doc(hidden)]
pub fn debug_panels() -> ([f32; 4], [f32; 4], f32) {
    let p = PLACED.with(|m| {
        let map = m.borrow();
        map.get("context-menu").or_else(|| map.values().next()).copied().unwrap_or_default()
    });
    (p.root, p.sub, p.view_w)
}

fn row_h(item: &MenuItem) -> f32 {
    match item {
        MenuItem::Separator => 16. + crate::viewport::hairline_css(),
        MenuItem::Label(_) => 36.,
        MenuItem::Disabled { icon, .. } => if icon.is_some() { 36. } else { 34. },
        MenuItem::Leading { subtext, .. } => if subtext.is_some() { 52. } else { 36. },
        MenuItem::Custom(_) => 60.,
        MenuItem::Action { icon, subtext, .. } => {
            let text: f32 = 18. + if subtext.is_some() { 18. } else { 0. };
            16. + text.max(if icon.as_ref().is_some_and(|n| !n.starts_with(KBD)) { 20. } else { 0. })
        }
        MenuItem::Submenu { subtext: Some(_), .. } | MenuItem::Check { subtext: Some(_), .. } => 52.,
        MenuItem::Submenu { .. } | MenuItem::Check { .. } => 36.,
    }
}

pub fn panel(id: &'static str, items: Vec<MenuItem>, dismiss: Dismiss) -> gpui::Stateful<gpui::Div> {
    panel_at(id, id, 0, items, dismiss)
}

fn row(depth: u8, id: (&'static str, usize), label: Option<SharedString>, lit: bool, danger: bool) -> gpui::Stateful<gpui::Div> {
    row_with(depth, id, label, lit, danger, true)
}

fn row_with(depth: u8, id: (&'static str, usize), label: Option<SharedString>, lit: bool, danger: bool, live: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        .min_h(z(32.))
        .p(z(8.))
        .rounded(z(if lit { 4. } else { 2. }))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(if danger { idx::TEXT_FEEDBACK_CRITICAL } else { idx::TEXT_STRONG })))
        .when_some(label.clone().filter(|_| crate::a11y::on()), |d, l| d.role(gpui::Role::MenuItem).aria_label(l))
        .when(lit, |d| {
            d.bg(c(tok(if danger { idx::BACKGROUND_FEEDBACK_MOD_CRITICAL } else { idx::INTERACTIVE_BACKGROUND_HOVER })))
        })
        .node("menuitem", move || {
            let tag = if depth == 0 { format!("menu-item-{}-{}", id.0, id.1) } else { format!("menu-item-{}-{}-d{}", id.0, id.1, depth) };
            if let Some(l) = label {
                crate::tag::note_text(&tag, &l);
            }
            tag
        })
        .when(live && !lit, |d| d.hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))))
        .when(live, |d| d.active(move |s| s.bg(c(tok(if danger { idx::BACKGROUND_FEEDBACK_MOD_CRITICAL } else { idx::BACKGROUND_MOD_SUBTLE })))))
}

fn label_box(label: SharedString) -> gpui::Div {
    div().flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(label)
}

fn panel_at(id: &'static str, root_id: &'static str, depth: u8, items: Vec<MenuItem>, dismiss: Dismiss) -> gpui::Stateful<gpui::Div> {
    let hl = if depth == 0 { HL_ROOT.with(|c| c.get()) } else { HL_SUB.with(|c| c.get()) };
    let open_sub = if depth == 0 { OPEN_SUB.with(|c| c.get()) } else { None };
    let view_max = (VIEW_H.with(|v| v.get()) - 2. * max_h_pad()).max(160.);
    let max_h = if depth == 0 { view_max } else { view_max.min(SUB_MAX_H) };
    let scroll = crate::scrollbar::handle(id);
    let mut list = div()
        .id(SharedString::from(format!("{id}-scroller")))
        .flex()
        .flex_col()
        .py(z(8.))
        .px(z(8.))
        .max_h(z(max_h - 1.))
        .overflow_y_scroll()
        .track_scroll(&scroll);
    let mut sub_panel = None;
    let mut y = 0.;
    for (ix, item) in items.into_iter().enumerate() {
        let lit = hl == Some(ix);
        let top = y;
        y += row_h(&item);
        list = list.child(match item {
            MenuItem::Separator => {
                div()
                    .flex_none()
                    .my(z(8.))
                    .when(!mana(), |d| d.mx(z(8.)))
                    .h(z(crate::viewport::hairline_css()))
                    .bg(c(tok(idx::BORDER_SUBTLE)))
                    .node("separator", || format!("menu-separator-{id}-{ix}"))
                    .into_any_element()
            }
            MenuItem::Label(label) => div()
                .flex_none()
                .min_h(z(32.))
                .p(z(8.))
                .flex()
                .items_center()
                .text_size(z(14.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_MUTED)))
                .child(label_box(label))
                .node("menu-label", move || format!("menu-label-{id}-{ix}"))
                .into_any_element(),
            MenuItem::Custom(el) => el,
            MenuItem::Submenu { label, items, icon, subtext, danger, on_click } => {
                let open = open_sub == Some(ix);
                if open {
                    let flip = sub_flips(PLACED.with(|m| m.borrow().get(root_id).copied().unwrap_or_default()));
                    sub_panel = Some(
                        div()
                            .absolute()
                            .top(z(top) + scroll.offset().y)
                            .map(|d| if flip { d.right(gpui::relative(1.)).mr(z(-sub_overlap())) } else { d.left_full().ml(z(-sub_overlap())) })
                            .child(
                                gpui::anchored()
                                    .anchor(if flip { gpui::Anchor::TopRight } else { gpui::Anchor::TopLeft })
                                    .snap_to_window_with_margin(z(VIEWPORT_PAD))
                                    .child(panel_at("context-submenu", root_id, 1, items, dismiss.clone()).tag(|| "menu-sub".into())),
                            ),
                    );
                }
                let dismiss_row = dismiss.clone();
                row(depth, ("menu-sub", ix), Some(label.clone()), open || lit, danger)
                    .when(crate::a11y::on(), |d| d.aria_expanded(open))
                    .on_click(move |ev, w, cx| {
                        if let Some(action) = &on_click {
                            action(ev, w, cx);
                            dismiss_row(w, cx);
                        } else {
                            set_open_sub(Some(ix), w);
                        }
                    })
                    .on_hover(move |h, w, cx| {
                        if *h {
                            hover_item(depth, ix, true, w, cx);
                        }
                    })
                    .when_some(icon, |d, path| {
                        let fg = if danger {
                            idx::TEXT_FEEDBACK_CRITICAL
                        } else if open || lit {
                            idx::INTERACTIVE_TEXT_ACTIVE
                        } else {
                            idx::INTERACTIVE_TEXT_DEFAULT
                        };
                        d.child(svg().path(path).mr(z(8.)).size(z(20.)).flex_none().text_color(c(tok(fg))))
                    })
                    .child(div().flex_1().min_w_0().flex().flex_col().child(label_box(label)).when_some(subtext, |d, s| {
                        d.child(
                            div()
                                .mt(z(2.))
                                .text_size(z(12.))
                                .line_height(z(16.))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(c(tok(if open || lit { idx::TEXT_SUBTLE } else { idx::TEXT_MUTED })))
                                .child(s),
                        )
                    }))
                    .child(
                        svg()
                            .path(phoenix_theme::icons::path(CHEVRON))
                            .ml(z(8.))
                            .size(z(20.))
                            .flex_none()
                            .text_color(if open || lit {
                                gpui::white()
                            } else if danger {
                                c(tok(idx::TEXT_FEEDBACK_CRITICAL))
                            } else {
                                c(tok(idx::TEXT_MUTED))
                            }),
                    )
                    .into_any_element()
            }
            MenuItem::Check { label, checked, radio, subtext, icon, danger, disabled, dot, on_click } => {
                let dismiss = dismiss.clone();
                let mark = if radio {
                    crate::controls::radio_indicator(checked)
                } else {
                    let (bg, border) = if checked {
                        (idx::CHECKBOX_BACKGROUND_SELECTED_DEFAULT, idx::CHECKBOX_BORDER_SELECTED_DEFAULT)
                    } else {
                        (idx::CHECKBOX_BACKGROUND_DEFAULT, idx::CHECKBOX_BORDER_DEFAULT)
                    };
                    div()
                        .size(z(20.))
                        .flex_none()
                        .rounded(z(4.))
                        .border_1()
                        .border_color(c(tok(border)))
                        .bg(c(tok(bg)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(checked, |d| {
                            d.child(svg().path(phoenix_theme::icons::path(CHECK)).size(z(18.)).text_color(gpui::white()))
                        })
                };
                let lit = lit && !disabled;
                let role = if radio { gpui::Role::MenuItemRadio } else { gpui::Role::MenuItemCheckBox };
                crate::a11y::check(row_with(depth, ("menu-check", ix), Some(label.clone()), lit, danger, !disabled), role, label.clone(), checked)
                    .when(disabled, |d| d.opacity(0.5).cursor_default())
                    .on_hover(move |h, w, cx| {
                        if *h && !disabled {
                            hover_item(depth, ix, false, w, cx);
                        }
                    })
                    .when_some(dot, |d, color| {
                        d.child(
                            div()
                                .size(z(20.))
                                .mr(z(8.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(div().size(z(12.)).rounded_full().bg(c(color))),
                        )
                    })
                    .when_some(icon, |d, path| {
                        let fg = if danger {
                            idx::TEXT_FEEDBACK_CRITICAL
                        } else if lit {
                            idx::INTERACTIVE_TEXT_ACTIVE
                        } else {
                            idx::INTERACTIVE_TEXT_DEFAULT
                        };
                        d.child(svg().path(path).mr(z(8.)).size(z(20.)).flex_none().text_color(c(tok(fg))))
                    })
                    .child(div().flex_1().min_w_0().flex().flex_col().child(label_box(label)).when_some(subtext, |d, s| {
                        d.child(
                            div()
                                .mt(z(2.))
                                .text_size(z(12.))
                                .line_height(z(16.))
                                .text_color(c(tok(if lit { idx::TEXT_SUBTLE } else { idx::TEXT_MUTED })))
                                .child(s),
                        )
                    }))
                    .child(div().ml(z(8.)).child(mark))
                    .on_click(move |ev, w, cx| {
                        if disabled {
                            return;
                        }
                        on_click(ev, w, cx);
                        if radio {
                            dismiss(w, cx);
                        } else {
                            w.refresh();
                        }
                    })
                    .into_any_element()
            }
            MenuItem::Disabled { label, icon } => div()
                .id(("menu-item", ix))
                .when(crate::a11y::on(), |d| d.role(gpui::Role::MenuItem).aria_label(label.clone()))
                .flex_none()
                .min_h(z(32.))
                .p(z(8.))
                .rounded(z(2.))
                .flex()
                .items_center()
                .opacity(0.5)
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .when_some(icon, |d, name| {
                    let path: SharedString = if name.ends_with(".svg") { name } else { phoenix_theme::icons::path(&name) };
                    d.child(svg().path(path).mr(z(8.)).size(z(20.)).flex_none().text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))))
                })
                .child(label_box(label))
                .into_any_element(),
            MenuItem::Leading { label, leading, subtext, on_click } => {
                let dismiss = dismiss.clone();
                let enabled = on_click.is_some();
                let tag_label = label.clone();
                let body = div().flex_1().min_w_0().flex().flex_col().child(label_box(label)).when_some(subtext, |d, s| {
                    d.child(
                        div()
                            .mt(z(2.))
                            .text_size(z(12.))
                            .line_height(z(16.))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(c(tok(if lit && enabled { idx::TEXT_SUBTLE } else { idx::TEXT_MUTED })))
                            .child(s),
                    )
                });
                let el = if enabled { row(depth, ("menu-lead", ix), Some(tag_label), lit, false) } else { row_with(depth, ("menu-lead", ix), Some(tag_label), false, false, false).cursor_default().opacity(0.5) };
                el.when(enabled, |d| {
                    d.on_hover(move |h, w, cx| {
                        if *h {
                            hover_item(depth, ix, false, w, cx);
                        } else if hl == Some(ix) {
                            set_hl(depth, None, w);
                        }
                    })
                })
                .child(div().mr(z(8.)).min_w(z(20.)).h(z(20.)).flex_none().flex().items_center().justify_center().child(leading))
                .child(body)
                .when_some(on_click, |d, f| {
                    d.on_click(move |ev, w, cx| {
                        f(ev, w, cx);
                        dismiss(w, cx);
                    })
                })
                .into_any_element()
            }
            MenuItem::Action { label, icon, subtext, danger, trailing, on_click } => {
                let dismiss = dismiss.clone();
                let icon_fg = if danger {
                    c(tok(idx::TEXT_FEEDBACK_CRITICAL))
                } else if lit {
                    c(tok(idx::INTERACTIVE_TEXT_ACTIVE))
                } else {
                    c(tok(idx::INTERACTIVE_TEXT_DEFAULT))
                };
                let shortcut = icon.as_ref().and_then(|n| n.strip_prefix(KBD)).map(|k| SharedString::from(k.to_owned()));
                let icon = icon.filter(|n| !n.starts_with(KBD));
                row(depth, ("menu-item", ix), Some(label.clone()), lit, danger)
                    .on_hover(move |h, w, cx| {
                        if *h {
                            hover_item(depth, ix, false, w, cx);
                        } else if hl == Some(ix) {
                            set_hl(depth, None, w);
                        }
                    })
                    .when_some(icon, |d, name| {
                        if let Some(token) = name.strip_prefix(EMOJI_ICON) {
                            return d.child(div().mr(z(8.)).size(z(20.)).flex_none().child(phoenix_media::emoji::emoji_element(token, 20.)));
                        }
                        let path: SharedString =
                            if name.ends_with(".svg") { name } else { phoenix_theme::icons::path(&name) };
                        d.child(svg().path(path).mr(z(8.)).size(z(20.)).flex_none().text_color(icon_fg))
                    })
                    .child(
                        div().flex_1().min_w_0().flex().flex_col().child(label_box(label)).when_some(subtext, |d, s| {
                            d.child(
                                div()
                                    .mt(z(2.))
                                    .text_size(z(12.))
                                    .line_height(z(16.))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(c(tok(if lit { idx::TEXT_SUBTLE } else { idx::TEXT_MUTED })))
                                    .child(s),
                            )
                        }),
                    )
                    .when_some(shortcut, |d, k| d.child(div().flex_none().ml(z(8.)).max_h(z(18.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))).child(k)))
                    .when_some(trailing, |d, path| d.child(svg().path(path).ml(z(8.)).size(z(20.)).flex_none().text_color(icon_fg)))
                    .on_click(move |ev, w, cx| {
                        on_click(ev, w, cx);
                        dismiss(w, cx);
                    })
                    .into_any_element()
            }
        });
    }
    crate::a11y::role(div().id(id), gpui::Role::Menu)
        .relative()
        .min_w(z(min_w(depth)))
        .max_w(z(MENU_MAX_W))
        .rounded(z(8.))
        .p(gpui::px(HAIRLINE.with(|h| h.get())))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)))
        .shadow(vec![gpui::BoxShadow {
            color: gpui::hsla(0., 0., 0., 0.24),
            offset: gpui::point(z(0.), z(12.)),
            blur_radius: z(24.),
            spread_radius: z(0.),
            inset: false,
        }])
        .flex()
        .flex_col()
        .occlude()
        .on_hover(move |hovered, _, _| {
            if *hovered && depth != 0 {
                cancel_hover_switch();
            }
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .child(
            crate::scrollbar::host(crate::scrollbar::Bar::Thin)
                .child(list)
                .children(crate::scrollbar::bar_for(id, crate::scrollbar::Bar::Thin)),
        )
        .child(measure(root_id, depth))
        .child(div().absolute().top_0().left_0().size_full().rounded(z(8.)).border_1().border_color(c(tok(idx::BORDER_SUBTLE))))
        .children(sub_panel)
}

pub fn render(pos: Point<Pixels>, items: Vec<MenuItem>, dismiss: Dismiss) -> AnyElement {
    render_at_cursor(pos, items, dismiss, 10)
}

pub fn render_over_modal(pos: Point<Pixels>, items: Vec<MenuItem>, dismiss: Dismiss) -> AnyElement {
    render_at_cursor(pos, items, dismiss, 40)
}

fn render_at_cursor(pos: Point<Pixels>, items: Vec<MenuItem>, dismiss: Dismiss, priority: usize) -> AnyElement {
    let x = f32::from(pos.x) / f32::from(z(1.)).max(0.01);
    let flip = PLACED.with(|m| m.borrow().get("context-menu").copied()).is_some_and(|p| root_flips(p, x));
    let corner = if flip { gpui::Anchor::TopRight } else { gpui::Anchor::TopLeft };
    let menu = place_at(pos, corner, items, dismiss, priority);
    CURSOR_X.set(Some(x));
    menu
}

pub fn render_anchored(pos: Point<Pixels>, corner: gpui::Anchor, items: Vec<MenuItem>, dismiss: Dismiss) -> AnyElement {
    render_anchored_at(pos, corner, items, dismiss, 10)
}

pub fn render_anchored_at(pos: Point<Pixels>, corner: gpui::Anchor, items: Vec<MenuItem>, dismiss: Dismiss, priority: usize) -> AnyElement {
    let menu = place_at(pos, corner, items, dismiss, priority);
    CURSOR_X.set(None);
    menu
}

fn place_at(pos: Point<Pixels>, corner: gpui::Anchor, items: Vec<MenuItem>, dismiss: Dismiss, priority: usize) -> AnyElement {
    let inner = dismiss;
    let dismiss: Dismiss = Rc::new(move |w, cx| {
        reset_state();
        ACTIVE.with(|a| a.borrow_mut().take());
        inner(w, cx)
    });
    let nav = Rc::new(nav_of(&items));
    let kd = dismiss.clone();
    let keys = gpui::canvas(
        |_, _, _| (),
        move |_, _, w, _| {
            VIEW_H.with(|v| v.set(f32::from(w.viewport_size().height) / f32::from(z(1.))));
            VIEWPORT.with(|v| v.set(Some(w.viewport_size())));
            HAIRLINE.with(|h| h.set(1. / w.scale_factor().max(1.)));
            ACTIVE.with(|a| *a.borrow_mut() = Some((nav, pos, kd)));
            ACTIVE_VIEW.set(Some(w.current_view()));
        },
    )
    .absolute()
    .size_0();
    let d1 = dismiss.clone();
    let d2 = dismiss.clone();
    let viewport = VIEWPORT.with(|v| v.get());
    let backdrop = div().id("context-menu-backdrop");
    let backdrop = match viewport {
        Some(vp) => backdrop.w(vp.width).h(vp.height),
        None => backdrop.absolute().top_0().left_0().size_full(),
    };
    let backdrop = backdrop
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_, w, cx| d1(w, cx))
        .on_mouse_down(MouseButton::Right, move |_, w, cx| d2(w, cx))
        .child(keys)
        .child(
            anchored()
                .anchor(corner)
                .position(pos)
                .snap_to_window_with_margin(z(VIEWPORT_PAD))
                .child(panel("context-menu", items, dismiss).tag(|| "menu".into())),
        );
    let layer = match viewport {
        Some(_) => anchored().position(gpui::point(Pixels::ZERO, Pixels::ZERO)).child(backdrop).into_any_element(),
        None => backdrop.into_any_element(),
    };
    phoenix_media::lru::deferred_full(layer).with_priority(priority).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mana_menu_experiment_switches_the_menu_metrics() {
        set_mana(true);
        assert!(mana());
        assert_eq!((min_w(0), min_w(1), max_h_pad(), sub_overlap()), (144., 188., 48., 5.));
        set_mana(false);
        assert!(!mana());
        assert_eq!((min_w(0), min_w(1), max_h_pad(), sub_overlap()), (188., 188., 16., -3.));
    }

    struct TestMenu;

    impl gpui::Render for TestMenu {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div()
        }
    }

    #[gpui::test]
    fn escape_closes_a_hovered_submenu_before_its_menu(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| TestMenu);
        window.update(cx, |_, window, cx| {
            reset_state();
            let dismissed = Rc::new(std::cell::Cell::new(false));
            let result = dismissed.clone();
            let dismiss: Dismiss = Rc::new(move |_, _| result.set(true));
            let nav = vec![Nav::Sub(vec![None], None)];
            debug_open_submenu(0);

            assert!(handle_key("escape", &nav, Point::default(), &dismiss, window, cx));
            assert!(OPEN_SUB.with(|open| open.get().is_none()));
            assert!(!dismissed.get());

            assert!(handle_key("escape", &nav, Point::default(), &dismiss, window, cx));
            assert!(dismissed.get());
            reset_state();
        }).unwrap();
    }

    #[test]
    fn flip_refreshes_are_capped_per_submenu_and_per_menu() {
        reset_state();
        assert!(take_flip_refresh(Some(0)));
        assert!(take_flip_refresh(Some(0)));
        assert!(!take_flip_refresh(Some(0)));
        assert!(take_flip_refresh(Some(1)));
        assert!(take_flip_refresh(Some(1)));
        assert!(!take_flip_refresh(Some(1)));
        assert!(!take_flip_refresh(Some(0)));
        let granted = (2..200).map(|ix| (0..4).filter(|_| take_flip_refresh(Some(ix))).count()).sum::<usize>();
        assert_eq!(granted + 4, FLIP_REFRESHES_PER_MENU);
        reset_state();
        assert!(take_flip_refresh(Some(0)));
        reset_state();
    }

    struct HoverMenu;

    impl gpui::Render for HoverMenu {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let leaf = || MenuItem::action("Leaf", None, |_, _, _| {});
            let items = vec![
                MenuItem::submenu("First", vec![leaf(), leaf()]),
                MenuItem::action("Plain", None, |_, _, _| {}),
                MenuItem::submenu("Second", vec![leaf(), leaf()]),
            ];
            div().size_full().child(render(gpui::point(gpui::px(40.), gpui::px(40.)), items, Rc::new(|_, _| {})))
        }
    }

    #[gpui::test]
    fn hovering_another_root_item_switches_the_open_submenu(cx: &mut gpui::TestAppContext) {
        crate::tag::set_enabled(|| true);
        reset_state();
        let (_, cx) = cx.add_window_view(|_, _| HoverMenu);
        let center = |cx: &mut gpui::VisualTestContext, id: &str| {
            crate::tag::clear();
            cx.update(|w, _| w.refresh());
            cx.run_until_parked();
            crate::tag::nodes().into_iter().rev().find(|n| n.id == id).map(|n| n.bounds.center()).unwrap_or_else(|| panic!("no {id}"))
        };
        let first = center(cx, "menu-item-menu-sub-0");
        cx.simulate_mouse_move(first, None, gpui::Modifiers::default());
        assert_eq!(OPEN_SUB.with(std::cell::Cell::get), Some(0));
        let second = center(cx, "menu-item-menu-sub-2");
        cx.simulate_mouse_move(second, None, gpui::Modifiers::default());
        cx.executor().advance_clock(std::time::Duration::from_millis(400));
        cx.run_until_parked();
        assert_eq!(OPEN_SUB.with(std::cell::Cell::get), Some(2));
        let plain = center(cx, "menu-item-menu-item-1");
        cx.simulate_mouse_move(plain, None, gpui::Modifiers::default());
        cx.executor().advance_clock(std::time::Duration::from_millis(400));
        cx.run_until_parked();
        assert_eq!(OPEN_SUB.with(std::cell::Cell::get), None);
        reset_state();
    }

    thread_local! {
        static NESTED_DISMISSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    struct NestedMenu;

    impl gpui::Render for NestedMenu {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let items = vec![MenuItem::action("Plain", None, |_, _, _| {})];
            let dismiss: Dismiss = Rc::new(|_, _| NESTED_DISMISSED.with(|d| d.set(true)));
            div().size_full().child(div().relative().w(gpui::px(60.)).h(gpui::px(40.)).child(render(gpui::point(gpui::px(40.), gpui::px(40.)), items, dismiss)))
        }
    }

    #[gpui::test]
    fn a_menu_rendered_in_a_small_container_closes_on_a_click_anywhere_in_the_window(cx: &mut gpui::TestAppContext) {
        reset_state();
        NESTED_DISMISSED.with(|d| d.set(false));
        let (_, cx) = cx.add_window_view(|_, _| NestedMenu);
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        cx.simulate_click(gpui::point(gpui::px(300.), gpui::px(300.)), gpui::Modifiers::default());
        assert!(NESTED_DISMISSED.with(std::cell::Cell::get));
        reset_state();
    }

    #[gpui::test]
    fn switching_submenus_back_and_forth_does_not_reset_the_flip_cap(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| TestMenu);
        window.update(cx, |_, window, _| {
            reset_state();
            set_open_sub(Some(0), window);
            assert!(take_flip_refresh(Some(0)));
            assert!(take_flip_refresh(Some(0)));
            for _ in 0..50 {
                set_open_sub(Some(1), window);
                set_open_sub(Some(0), window);
                assert!(!take_flip_refresh(Some(0)));
            }
            let sub_one = (0..50).filter(|_| {
                set_open_sub(Some(1), window);
                take_flip_refresh(Some(1))
            }).count();
            assert_eq!(sub_one, usize::from(FLIP_REFRESHES_PER_SUB));
            reset_state();
        }).unwrap();
    }
}
