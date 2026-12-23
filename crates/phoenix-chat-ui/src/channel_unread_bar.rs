use std::{
    cell::RefCell,
    collections::HashMap,
    time::{Duration, Instant},
};

use gpui::{Context, FontWeight, IntoElement, ParentElement, PresentTransitionExt, Styled, div, point, prelude::*, px};

use phoenix_backend::state::lists::SidebarRow;
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{c, generated::idx, tok, z};

use crate::host::UnreadBarHost;
use phoenix_backend::backend::Backend as _;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Unread,
    Mentions(u32),
    Voice(u32),
    New { mention: bool, both: bool },
}

type Bar = Option<(usize, Mode)>;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Above,
    Visible,
    Below,
}

#[derive(Clone, Copy, Debug)]
struct Item {
    ix: usize,
    place: Place,
    unread: bool,
    mentions: u32,
}

const STORE_SPRING: gpui::SpringConfig = gpui::SpringConfig::new(300., 30., 1.);
const TRAVEL: f32 = 1.8;
const STORE_SLIDE_H: f32 = 26. + 4. + 8.;
const STORE_GONE_AFTER: Duration = Duration::from_millis(1000);
const LEGACY_H: f32 = 24.;
const LEGACY_IN_DELAY: Duration = Duration::from_millis(100);
const LEGACY_GONE_AFTER: Duration = Duration::from_millis(200);
const LEGACY_DEBOUNCE: Duration = Duration::from_millis(200);
const STORE_THROTTLE: Duration = Duration::from_millis(200);

fn panel_clearance() -> f32 {
    phoenix_theme::m::PANELS_OVERLAP + phoenix_theme::space::xs()
}
const SCROLL_THROTTLE: Duration = Duration::from_millis(100);
const JUMP_PAD: f32 = 32.;
const JUMP_PAD_NEAR: f32 = 8.;

fn legacy_spring() -> gpui::SpringConfig {
    phoenix_ui_kit::popout_motion::origami(300., 10.)
}

#[derive(Default)]
struct Slot {
    shown: Bar,
    toggled: Option<Instant>,
    from: f32,
    animate: bool,
    legacy: bool,
    pending: Option<(Bar, Instant)>,
    applied: Option<Instant>,
}

impl Slot {
    fn target(&self) -> f32 {
        if self.shown.is_some() { 0. } else { 1. }
    }

    fn spring(&self) -> gpui::SpringConfig {
        if self.legacy { legacy_spring() } else { STORE_SPRING }
    }

    fn delay(&self) -> Duration {
        if self.legacy && self.shown.is_some() { LEGACY_IN_DELAY } else { Duration::ZERO }
    }

    fn hidden_at(&self, now: Instant) -> f32 {
        let Some(at) = self.toggled.filter(|_| self.animate) else {
            return self.target();
        };
        let t = now.saturating_duration_since(at).saturating_sub(self.delay()).as_secs_f32();
        self.from + (self.target() - self.from) * gpui::spring_progress(self.spring(), t)
    }

    fn apply(&mut self, want: Bar, now: Instant, animate: bool) {
        if want.is_some() != self.shown.is_some() {
            self.from = self.hidden_at(now);
            self.toggled = Some(now);
            self.animate = animate;
        }
        self.shown = want;
        self.pending = None;
        self.applied = Some(now);
    }

    fn update(&mut self, want: Bar, now: Instant, animate: bool) -> Option<Instant> {
        if !self.legacy {
            if want == self.shown {
                self.pending = None;
                return None;
            }
            let ready = self.applied.map_or(now, |at| at + STORE_THROTTLE);
            if now < ready {
                self.pending = Some((want, now));
                return Some(ready);
            }
            self.apply(want, now, animate);
            return None;
        }
        if want == self.shown {
            self.pending = None;
            return None;
        }
        if self.pending.is_none_or(|(b, _)| b != want) {
            self.pending = Some((want, now));
        }
        let ready = self.pending.map_or(now, |(_, at)| at + LEGACY_DEBOUNCE);
        if now < ready {
            return Some(ready);
        }
        self.apply(want, now, animate);
        None
    }

    fn gone(&self, now: Instant) -> bool {
        let after = if self.legacy { LEGACY_GONE_AFTER } else { STORE_GONE_AFTER };
        self.shown.is_none()
            && self
                .toggled
                .is_none_or(|at| !self.animate || now.saturating_duration_since(at) >= after)
    }
}

type Seen = (Place, bool, bool);

#[derive(Default)]
struct ScrollSample {
    guild: Option<Id>,
    top: gpui::ListOffset,
    at: Option<Instant>,
    places: HashMap<(Id, bool), Seen>,
}

impl ScrollSample {
    fn apply(&mut self, guild: Id, top: gpui::ListOffset, rows: &mut [Row], now: Instant) -> Option<Instant> {
        let fresh = |rows: &[Row]| -> HashMap<(Id, bool), Seen> { rows.iter().map(|r| ((r.id, r.thread), (r.place, r.top_seen, r.bottom_seen))).collect() };
        if self.guild != Some(guild) {
            *self = ScrollSample { guild: Some(guild), top, at: Some(now), places: fresh(rows) };
            return None;
        }
        if top == self.top {
            self.places = fresh(rows);
            return None;
        }
        let ready = self.at.map_or(now, |at| at + SCROLL_THROTTLE);
        if now >= ready {
            self.top = top;
            self.at = Some(now);
            self.places = fresh(rows);
            return None;
        }
        for r in rows.iter_mut() {
            if let Some(&(place, top_seen, bottom_seen)) = self.places.get(&(r.id, r.thread)) {
                (r.place, r.top_seen, r.bottom_seen) = (place, top_seen, bottom_seen);
            }
        }
        Some(ready)
    }
}

thread_local! {
    static SLOTS: RefCell<(Option<Id>, Slot, Slot)> = RefCell::new((None, Slot::default(), Slot::default()));
    static SCROLL: RefCell<ScrollSample> = RefCell::new(ScrollSample::default());
}

fn vocal(kind: ChannelKind) -> bool {
    matches!(kind, ChannelKind::Voice | ChannelKind::Stage)
}

fn counts_as_unread(unread: bool, muted: bool, unreads_all: bool) -> bool {
    unread && !muted && unreads_all
}

fn counted_mentions(mentions: u32, muted: bool, hide_muted: bool) -> u32 {
    if muted && hide_muted { 0 } else { mentions }
}

fn place_of(top: f32, bottom: f32, view_top: f32, view_bottom: f32) -> Place {
    if top <= view_top {
        Place::Above
    } else if bottom >= view_bottom {
        Place::Below
    } else {
        Place::Visible
    }
}

struct Row {
    ix: usize,
    id: Id,
    thread: bool,
    kind: ChannelKind,
    place: Place,
    top_seen: bool,
    bottom_seen: bool,
    unread: bool,
    mentions: u32,
    muted: bool,
    category_hidden: bool,
    voice_users: usize,
}

fn rows<H: UnreadBarHost>(app: &H, hide_muted: bool) -> Vec<Row> {
    let list = &app.sidebar_lists().sidebar_list;
    let vp = list.viewport_bounds();
    let (vt, vb) = (f32::from(vp.top()), f32::from(vp.bottom()));
    let mut out = Vec::new();
    let mut category: Option<Id> = None;
    for (r, row) in app.sidebar_lists().sidebar_rows.iter().enumerate() {
        let (id, thread) = match *row {
            SidebarRow::Category(id) => {
                category = Some(id);
                continue;
            }
            SidebarRow::Channel(id) => (id, false),
            SidebarRow::Thread(id) => (id, true),
            _ => continue,
        };
        let Some(ch) = app.channel(id) else {
            continue;
        };
        let ix = r + 1;
        let (place, top_seen, bottom_seen) = match (list.item_is_above_viewport(ix), list.bounds_for_item(ix)) {
            (Some(true), _) => (Place::Above, false, true),
            (_, Some(b)) => {
                let (t, bt) = (f32::from(b.top()), f32::from(b.bottom()));
                (place_of(t, bt, vt, vb), t > vt, bt < vb)
            }
            _ => (Place::Below, true, false),
        };
        let category_hidden = !thread
            && category.is_some_and(|cat| {
                app.side().collapsed.contains(&cat) && app.channel(cat).is_some_and(|c| c.muted)
            });
        out.push(Row {
            ix,
            id,
            thread,
            kind: ch.kind,
            place,
            top_seen,
            bottom_seen,
            unread: counts_as_unread(ch.unread, ch.muted, app.backend().unreads_all(id)),
            mentions: counted_mentions(ch.mentions, ch.muted, hide_muted),
            muted: ch.muted,
            category_hidden,
            voice_users: ch.voice_users.len(),
        });
    }
    out
}

fn bars<H: UnreadBarHost>(app: &H, now: Instant, wake: &mut Option<Instant>) -> Option<(Bar, Bar)> {
    let g = app
        .selected_guild()
        .and_then(|g| app.guilds().iter().find(|x| x.id == g))?;
    let list = &app.sidebar_lists().sidebar_list;
    list.item_is_above_viewport(0)?;
    let hide_muted = app.hides_muted(g.id);
    let mut rows = rows(app, hide_muted);
    if g.community {
        let top = list.logical_scroll_top();
        *wake = SCROLL.with_borrow_mut(|s| s.apply(g.id, top, &mut rows, now));
    }
    if !rows.iter().any(|r| r.place == Place::Visible) {
        return None;
    }
    if !g.community {
        return Some(legacy(&rows));
    }
    let items: Vec<Item> = rows
        .iter()
        .filter_map(|r| {
            let unread = r.unread && !vocal(r.kind);
            (unread || r.mentions > 0).then_some(Item {
                ix: r.ix,
                place: r.place,
                unread,
                mentions: r.mentions,
            })
        })
        .collect();
    let voice = voice_section(app, g.id, &rows);
    let out = pick(&items, voice);
    tracing::debug!(target: "phoenix::unread_bar", top = ?out.0, bottom = ?out.1);
    Some(out)
}

fn voice_section<H: UnreadBarHost>(app: &H, guild: Id, rows: &[Row]) -> Option<(usize, u32)> {
    let prefs = app.backend().notify_prefs()?;
    if !prefs.is_opt_in_enabled(Some(guild.0)) {
        return None;
    }
    let section: Vec<&phoenix_model::Channel> = app
        .guild_channel_ids(guild)
        .iter()
        .filter_map(|id| app.channel(*id))
        .filter(|ch| vocal(ch.kind) && !prefs.is_channel_or_parent_opted_in(Some(guild.0), ch.id.0, ch.parent.map(|p| p.0)))
        .collect();
    let seen = rows
        .iter()
        .any(|r| r.place == Place::Visible && section.iter().any(|ch| ch.id == r.id));
    let users: u32 = section
        .iter()
        .filter(|ch| !ch.muted)
        .map(|ch| ch.voice_users.len() as u32)
        .sum();
    let active = section.iter().any(|ch| !ch.muted && !ch.voice_users.is_empty());
    if seen || !active {
        return None;
    }
    let target = rows
        .iter()
        .find(|r| r.voice_users > 0 && section.iter().any(|ch| ch.id == r.id))
        .map_or(app.sidebar_lists().sidebar_rows.len(), |r| r.ix);
    Some((target, users))
}

fn side(items: &[&Item], no_mention_seen: bool, no_unread_seen: bool, voice: Option<(usize, u32)>) -> Bar {
    let mentions: u32 = items.iter().map(|i| i.mentions).sum();
    if no_mention_seen && mentions > 0 {
        return items
            .iter()
            .find(|i| i.mentions > 0)
            .map(|i| (i.ix, Mode::Mentions(mentions)));
    }
    if let Some((ix, n)) = voice {
        return Some((ix, Mode::Voice(n)));
    }
    if no_unread_seen {
        return items
            .iter()
            .find(|i| i.unread)
            .map(|i| (i.ix, Mode::Unread));
    }
    None
}

fn pick(items: &[Item], voice: Option<(usize, u32)>) -> (Bar, Bar) {
    let no_unread_seen = !items.iter().any(|i| i.place == Place::Visible && i.unread);
    let no_mention_seen = !items
        .iter()
        .any(|i| i.place == Place::Visible && i.mentions > 0);
    let walk = no_unread_seen || no_mention_seen;
    let above: Vec<&Item> = items
        .iter()
        .rev()
        .filter(|i| i.place == Place::Above)
        .collect();
    let below: Vec<&Item> = items.iter().filter(|i| i.place == Place::Below).collect();
    let top = if walk { side(&above, no_mention_seen, no_unread_seen, None) } else { None };
    let bottom = if walk { side(&below, no_mention_seen, no_unread_seen, voice) } else { voice.map(|(ix, n)| (ix, Mode::Voice(n))) };
    let is_mention = |b: Bar| matches!(b, Some((_, Mode::Mentions(_))));
    let show_top = top.is_some() && (bottom.is_none() || (!is_mention(bottom) && is_mention(top)));
    let show_bottom = bottom.is_some() && (is_mention(bottom) || !show_top);
    (top.filter(|_| show_top), bottom.filter(|_| show_bottom))
}

fn walk<'a>(rows: impl Iterator<Item = &'a Row>, seen: impl Fn(&Row) -> bool) -> (Option<usize>, Option<usize>) {
    let (mut mention, mut unread) = (None, None);
    for r in rows {
        if seen(r) {
            break;
        }
        if vocal(r.kind) {
            continue;
        }
        if mention.is_none() && r.mentions > 0 {
            mention = Some(r.ix);
        }
        if unread.is_none() && r.unread {
            unread = Some(r.ix);
        }
    }
    (mention, unread)
}

fn legacy_bar(found: (Option<usize>, Option<usize>)) -> Bar {
    let (mention, unread) = found;
    let both = mention.is_some() && unread.is_some();
    mention
        .or(unread)
        .map(|ix| (ix, Mode::New { mention: mention.is_some(), both }))
}

fn legacy(rows: &[Row]) -> (Bar, Bar) {
    let unread_visible = rows.iter().any(|r| {
        !r.thread && !vocal(r.kind) && !r.category_hidden && !r.muted && r.place == Place::Visible && r.unread
    });
    let top = walk(rows.iter(), |r| r.top_seen);
    let bottom = walk(rows.iter().rev(), |r| r.bottom_seen);
    let hide_top = top.0.is_none() && (unread_visible || bottom.0.is_some() || bottom.1.is_some());
    let hide_bottom = bottom.0.is_none() && unread_visible;
    (
        legacy_bar(top).filter(|_| !hide_top),
        legacy_bar(bottom).filter(|_| !hide_bottom),
    )
}

pub fn render<H: UnreadBarHost>(app: &H, cx: &mut Context<H>) -> Vec<gpui::AnyElement> {
    let now = Instant::now();
    let animate =
        phoenix_media::emoji::window_focused() && !phoenix_base::prefs::reduced_motion();
    let mut sampled = None;
    let want = bars(app, now, &mut sampled);
    let guild = app.selected_guild();
    let legacy = guild
        .and_then(|g| app.guilds().iter().find(|x| x.id == g))
        .is_some_and(|g| !g.community);
    let (top, bottom, wake) = SLOTS.with_borrow_mut(|(g, top, bottom)| {
        if *g != guild || top.legacy != legacy {
            *g = guild;
            *top = Slot { legacy, ..Slot::default() };
            *bottom = Slot { legacy, ..Slot::default() };
        }
        let mut wake = sampled;
        if let Some((t, b)) = want {
            wake = [top.update(t, now, animate), bottom.update(b, now, animate), sampled]
                .into_iter()
                .flatten()
                .min();
        }
        let el = |s: &Slot, is_top: bool| {
            (!s.gone(now)).then(|| Shown {
                bar: s.shown,
                toggled: s.toggled.filter(|_| s.animate),
                delay: s.delay(),
                from: s.from,
                target: s.target(),
                top: is_top,
                legacy: s.legacy,
            })
        };
        (el(top, true), el(bottom, false), wake)
    });
    if let Some(at) = wake {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(at.saturating_duration_since(Instant::now()) + Duration::from_millis(5))
                .await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
    let view = cx.entity_id();
    [top, bottom]
        .into_iter()
        .flatten()
        .map(|s| if s.legacy { legacy_el(app, s, view) } else { store_el(app, s, view) })
        .collect()
}

pub fn trace() -> String {
    SLOTS.with_borrow(|(_, top, bottom)| format!("top={:?} bottom={:?}", top.shown.map(|b| b.0), bottom.shown.map(|b| b.0)))
}

#[derive(Clone, Copy)]
struct Shown {
    bar: Bar,
    toggled: Option<Instant>,
    delay: Duration,
    from: f32,
    target: f32,
    top: bool,
    legacy: bool,
}

fn jump(list: &gpui::ListState, ix: usize, pad: f32, view: gpui::EntityId, window: &mut gpui::Window) {
    let vp = list.viewport_bounds();
    let reduced = phoenix_base::prefs::reduced_motion();
    let Some(node) = list.bounds_for_item(ix).filter(|_| vp.size.height > px(0.)) else {
        list.scroll_to_reveal_item(ix);
        window.refresh();
        return;
    };
    let pad = f32::from(z(pad));
    let (top, bottom) = (
        f32::from(node.top() - vp.top()),
        f32::from(node.bottom() - vp.top()),
    );
    let h = f32::from(vp.size.height);
    let by = if top < pad {
        top - pad
    } else if bottom > h - pad {
        bottom - h + pad
    } else {
        return;
    };
    crate::page_scroll::animate_by(list, f64::from(by), view, window, reduced);
}

fn jump_pad(mode: Mode) -> f32 {
    match mode {
        Mode::Unread | Mode::Mentions(_) => JUMP_PAD,
        Mode::Voice(_) => JUMP_PAD_NEAR,
        Mode::New { both, .. } => {
            if both { JUMP_PAD } else { JUMP_PAD_NEAR }
        }
    }
}

fn slide(s: Shown, h: f32) -> (Option<gpui::Transition>, Option<gpui::Pixels>) {
    let travel = if s.top { -h * TRAVEL } else { h * TRAVEL };
    let spring = if s.legacy { legacy_spring() } else { STORE_SPRING };
    let transition = s.toggled.map(|at| {
        gpui::Transition::spring(spring)
            .start(at)
            .delay(s.delay)
            .translate(
                point(px(0.), z(travel * s.from)),
                point(px(0.), z(travel * s.target)),
            )
            .keep_masks()
    });
    (transition, s.toggled.is_none().then(|| z(travel * s.target)))
}

fn voice_faces<H: UnreadBarHost>(app: &H) -> Vec<Id> {
    let Some(g) = app.selected_guild() else {
        return Vec::new();
    };
    let Some(prefs) = app.backend().notify_prefs() else {
        return Vec::new();
    };
    app.guild_channel_ids(g)
        .iter()
        .filter_map(|id| app.channel(*id))
        .filter(|ch| {
            vocal(ch.kind)
                && !ch.muted
                && !prefs.is_channel_or_parent_opted_in(Some(g.0), ch.id.0, ch.parent.map(|p| p.0))
        })
        .flat_map(|ch| ch.voice_users.iter().copied())
        .take(4)
        .collect()
}

fn store_el<H: UnreadBarHost>(app: &H, s: Shown, view: gpui::EntityId) -> gpui::AnyElement {
    let list = app.sidebar_lists().sidebar_list.clone();
    let (transition, still) = slide(s, STORE_SLIDE_H);
    let mention = matches!(s.bar, Some((_, Mode::Mentions(_))));
    let voice = matches!(s.bar, Some((_, Mode::Voice(_))));
    let faces = if voice { voice_faces(app) } else { Vec::new() };
    let label = match s.bar {
        Some((_, Mode::Unread)) => Some(phoenix_i18n::t!("channels.unread_bar")),
        Some((_, Mode::Mentions(n))) => Some(phoenix_i18n::t!("channels.mentions_bar", n = n)),
        Some((_, Mode::Voice(n))) => Some(phoenix_i18n::t!("channels.voice_bar", n = n)),
        _ => None,
    };
    let spoken = label.clone().unwrap_or_default();
    let pill = div()
        .id(if s.top { "channels-unread-top" } else { "channels-unread-bottom" })
        .relative()
        .when_some(still, |d, y| d.top(y))
        .mb(z(4.))
        .px(z(8.))
        .py(z(4.))
        .rounded(z(20.))
        .flex()
        .items_center()
        .border_1()
        .border_color(c(tok(idx::BORDER_NORMAL)))
        .shadow(phoenix_ui_kit::shadow::shadow_high())
        .bg(c(tok(if voice {
            idx::NOTICE_BACKGROUND_POSITIVE
        } else if mention {
            idx::BACKGROUND_FEEDBACK_NOTIFICATION
        } else {
            idx::BACKGROUND_SURFACE_HIGHEST
        })))
        .text_size(z(12.))
        .line_height(z(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(tok(if voice {
            idx::NOTICE_TEXT_POSITIVE
        } else if mention {
            idx::BADGE_PRIMARY_TEXT
        } else {
            idx::INTERACTIVE_TEXT_DEFAULT
        })))
        .when(label.is_none(), |d| d.w(z(80.)).h(z(16. + 8. + 2.)))
        .when(voice, |d| {
            d.child(
                gpui::svg()
                    .path(phoenix_theme::icons::path("speaker"))
                    .size(z(14.))
                    .mr(z(4.))
                    .flex_none()
                    .text_color(c(tok(idx::NOTICE_TEXT_POSITIVE))),
            )
        })
        .when(matches!(s.bar, Some((_, Mode::Unread))), |d| {
            d.child(
                gpui::svg()
                    .path(phoenix_theme::icons::path(if s.top { "chevron-up" } else { "chevron" }))
                    .size(z(14.))
                    .mr(z(4.))
                    .flex_none()
                    .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))),
            )
        })
        .children(label.map(|l| l.to_uppercase()))
        .when(!faces.is_empty(), |d| {
            let n = faces.len();
            d.child(div().ml(z(4.)).flex().flex_none().items_center().children(faces.iter().enumerate().map(|(k, u)| {
                div().when(k + 1 < n, |d| d.mr(z(-3.))).child(phoenix_ui_kit::avatar::avatar(app.cached_user(*u), 16.))
            })))
        })
        .when_some(s.bar, |d, (ix, mode)| {
            phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || spoken)
                .cursor_pointer()
                .occlude()
                .on_click(move |_, w, _| jump(&list, ix, jump_pad(mode), view, w))
        });
    div()
        .absolute()
        .left_0()
        .right_0()
        .overflow_hidden()
        .flex()
        .justify_center()
        .when(s.top, |d| d.top(z(8.)).pb(z(36.)))
        .when(!s.top, |d| d.bottom(z(panel_clearance() - 6.)).pt(z(16.)))
        .child(pill.present_transition(
            if s.top { "channels-unread-top-slide" } else { "channels-unread-bottom-slide" },
            transition,
        ))
        .into_any_element()
}

fn legacy_el<H: UnreadBarHost>(app: &H, s: Shown, view: gpui::EntityId) -> gpui::AnyElement {
    let list = app.sidebar_lists().sidebar_list.clone();
    let (transition, still) = slide(s, LEGACY_H);
    let mention = matches!(s.bar, Some((_, Mode::New { mention: true, .. })));
    let pill = div()
        .id(if s.top { "channels-new-top" } else { "channels-new-bottom" })
        .relative()
        .when_some(still, |d, y| d.top(y))
        .w_full()
        .h(z(LEGACY_H))
        .rounded(z(12.))
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .map(|d| {
            if mention {
                d.bg(c(tok(idx::BACKGROUND_FEEDBACK_NOTIFICATION)))
                    .border_color(c(tok(idx::BORDER_SUBTLE)))
                    .shadow(phoenix_ui_kit::shadow::shadow_medium())
            } else {
                d.bg(c(tok(idx::BACKGROUND_SURFACE_HIGHEST)))
                    .border_color(c(tok(idx::BORDER_NORMAL)))
                    .shadow(vec![gpui::BoxShadow {
                        color: c(tok(idx::OPACITY_BLACK_24)),
                        offset: point(px(0.), z(2.)),
                        blur_radius: z(6.),
                        spread_radius: px(0.),
                        inset: false,
                    }])
            }
        })
        .text_size(z(12.))
        .line_height(z(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(tok(if mention { idx::TEXT_OVERLAY_LIGHT } else { idx::TEXT_STRONG })))
        .child(
            if mention { phoenix_i18n::t!("channels.new_mentions") } else { phoenix_i18n::t!("channels.unread_bar") }.to_uppercase(),
        )
        .when_some(s.bar, |d, (ix, mode)| {
            phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || if mention { phoenix_i18n::t!("channels.new_mentions") } else { phoenix_i18n::t!("channels.unread_bar") })
                .cursor_pointer()
                .occlude()
                .when(mention, |d| d.active(|st| st.top(z(1.)).bg(c(tok(idx::RED_430)))))
                .when(!mention, |d| d.active(|st| st.top(z(1.))))
                .on_click(move |_, w, _| jump(&list, ix, jump_pad(mode), view, w))
        });
    div()
        .absolute()
        .left_0()
        .right_0()
        .overflow_hidden()
        .p(z(8.))
        .when(s.top, |d| d.top_0())
        .when(!s.top, |d| d.bottom(z(panel_clearance() - 2.)))
        .child(pill.present_transition(
            if s.top { "channels-new-top-slide" } else { "channels-new-bottom-slide" },
            transition,
        ))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn it(ix: usize, place: Place, unread: bool, mentions: u32) -> Item {
        Item {
            ix,
            place,
            unread,
            mentions,
        }
    }

    #[test]
    fn only_mentions_and_muted_channels_do_not_count() {
        assert!(counts_as_unread(true, false, true));
        assert!(!counts_as_unread(true, false, false));
        assert!(!counts_as_unread(true, true, true));
        assert_eq!(counted_mentions(2, true, true), 0);
        assert_eq!(counted_mentions(2, true, false), 2);
    }

    #[test]
    fn one_pill_at_a_time_like_the_channel_list_store() {
        let above = it(2, Place::Above, true, 0);
        assert_eq!(pick(&[above], None), (Some((2, Mode::Unread)), None));
        assert_eq!(pick(&[above, it(5, Place::Visible, true, 0)], None), (None, None));
        assert_eq!(
            pick(&[above, it(9, Place::Below, true, 0)], None),
            (None, Some((9, Mode::Unread)))
        );
        assert_eq!(
            pick(&[above, it(5, Place::Visible, false, 1)], None),
            (Some((2, Mode::Unread)), None)
        );
    }

    #[test]
    fn pills_jump_to_the_nearest_channel() {
        let r = pick(&[it(1, Place::Above, true, 0), it(3, Place::Above, true, 0)], None);
        assert_eq!(r, (Some((3, Mode::Unread)), None));
        let r = pick(&[it(8, Place::Below, true, 0), it(12, Place::Below, true, 0)], None);
        assert_eq!(r, (None, Some((8, Mode::Unread))));
    }

    #[test]
    fn partly_hidden_rows_count_as_hidden() {
        assert_eq!(place_of(94., 128., 100., 700.), Place::Above);
        assert_eq!(place_of(100., 134., 100., 700.), Place::Above);
        assert_eq!(place_of(101., 135., 100., 700.), Place::Visible);
        assert_eq!(place_of(680., 714., 100., 700.), Place::Below);
        assert_eq!(place_of(666., 700., 100., 700.), Place::Below);
        assert_eq!(place_of(665., 699., 100., 700.), Place::Visible);
    }

    #[test]
    fn mentions_sum_and_win_over_unreads() {
        let r = pick(&[
            it(1, Place::Above, false, 2),
            it(2, Place::Above, true, 3),
            it(9, Place::Below, true, 0),
        ], None);
        assert_eq!(r, (Some((2, Mode::Mentions(5))), None));
        let r = pick(&[it(2, Place::Above, true, 1), it(9, Place::Below, false, 4)], None);
        assert_eq!(r, (None, Some((9, Mode::Mentions(4)))));
        let r = pick(&[
            it(4, Place::Visible, true, 0),
            it(9, Place::Below, false, 1),
        ], None);
        assert_eq!(r, (None, Some((9, Mode::Mentions(1)))));
        let r = pick(&[it(4, Place::Visible, true, 1), it(9, Place::Below, true, 1)], None);
        assert_eq!(r, (None, None));
    }

    #[test]
    fn a_visible_mention_still_lets_unread_pills_show() {
        let r = pick(&[
            it(4, Place::Visible, false, 1),
            it(9, Place::Below, true, 0),
        ], None);
        assert_eq!(r, (None, Some((9, Mode::Unread))));
    }

    #[test]
    fn pill_hides_when_its_channel_comes_back_and_returns_when_it_leaves() {
        let t0 = Instant::now();
        let mut s = Slot::default();
        s.update(Some((3, Mode::Unread)), t0, true);
        assert_eq!(s.toggled, Some(t0));
        assert_eq!(s.from, 1.);
        let t1 = t0 + STORE_THROTTLE;
        s.update(None, t1, true);
        assert!(s.from < 1. && s.from > 0.);
        assert!(!s.gone(t1));
        assert!(s.gone(t1 + STORE_GONE_AFTER));
        let t2 = t1 + STORE_GONE_AFTER;
        s.update(Some((3, Mode::Unread)), t2, true);
        assert_eq!(s.shown, Some((3, Mode::Unread)));
        assert!(!s.gone(t2));
        s.update(Some((3, Mode::Mentions(1))), t2 + STORE_GONE_AFTER, true);
        assert_eq!(s.toggled, Some(t2));
    }

    #[test]
    fn no_slide_without_focus() {
        let t0 = Instant::now();
        let mut s = Slot::default();
        s.update(Some((3, Mode::Unread)), t0, false);
        let t1 = t0 + STORE_THROTTLE;
        s.update(None, t1, false);
        assert!(s.gone(t1));
    }

    #[test]
    fn voice_pill_shows_below_when_the_voice_channels_are_out_of_view() {
        assert_eq!(pick(&[], Some((20, 3))), (None, Some((20, Mode::Voice(3)))));
        let seen = [it(2, Place::Visible, true, 1)];
        assert_eq!(pick(&seen, Some((20, 3))), (None, Some((20, Mode::Voice(3)))));
        let r = pick(&[it(9, Place::Below, false, 2)], Some((20, 3)));
        assert_eq!(r, (None, Some((9, Mode::Mentions(2)))));
        let r = pick(&[it(9, Place::Below, true, 0)], Some((20, 3)));
        assert_eq!(r, (None, Some((20, Mode::Voice(3)))));
        let r = pick(&[it(2, Place::Above, false, 1)], Some((20, 3)));
        assert_eq!(r, (Some((2, Mode::Mentions(1))), None));
    }

    fn row(ix: usize, place: Place, unread: bool, mentions: u32) -> Row {
        Row {
            ix,
            id: Id(ix as u64),
            thread: false,
            kind: ChannelKind::Text,
            place,
            top_seen: place != Place::Above,
            bottom_seen: place != Place::Below,
            unread,
            mentions,
            muted: false,
            category_hidden: false,
            voice_users: 0,
        }
    }

    #[test]
    fn non_community_bars_walk_from_the_edge_and_keep_the_farthest_channel() {
        let rows = [
            row(1, Place::Above, true, 0),
            row(2, Place::Above, true, 0),
            row(3, Place::Visible, false, 0),
            row(9, Place::Below, false, 0),
        ];
        assert_eq!(legacy(&rows), (Some((1, Mode::New { mention: false, both: false })), None));
        let rows = [
            row(1, Place::Above, true, 0),
            row(2, Place::Above, false, 2),
            row(3, Place::Visible, false, 0),
        ];
        assert_eq!(legacy(&rows), (Some((2, Mode::New { mention: true, both: true })), None));
    }

    #[test]
    fn non_community_top_bar_gives_way_to_a_visible_unread_or_a_bottom_bar() {
        let rows = [
            row(1, Place::Above, true, 0),
            row(3, Place::Visible, true, 0),
            row(9, Place::Below, false, 1),
        ];
        assert_eq!(legacy(&rows), (None, Some((9, Mode::New { mention: true, both: false }))));
        let rows = [row(1, Place::Above, true, 0), row(3, Place::Visible, false, 0), row(9, Place::Below, true, 0)];
        assert_eq!(legacy(&rows), (None, Some((9, Mode::New { mention: false, both: false }))));
        let rows = [row(1, Place::Above, false, 1), row(3, Place::Visible, true, 0), row(9, Place::Below, true, 0)];
        assert_eq!(legacy(&rows), (Some((1, Mode::New { mention: true, both: false })), None));
        let rows = [row(1, Place::Above, false, 0), row(3, Place::Visible, true, 0)];
        assert_eq!(legacy(&rows), (None, None));
    }

    #[test]
    fn a_partly_visible_row_stops_the_walk_on_its_side() {
        let mut r = row(2, Place::Above, true, 0);
        r.top_seen = true;
        assert_eq!(legacy(&[row(1, Place::Above, false, 0), r]).0, None);
    }

    #[test]
    fn non_community_bars_wait_for_the_debounce_and_slide_in_late() {
        let t0 = Instant::now();
        let mut s = Slot { legacy: true, ..Slot::default() };
        let want = Some((3, Mode::New { mention: false, both: false }));
        assert_eq!(s.update(want, t0, true), Some(t0 + LEGACY_DEBOUNCE));
        assert_eq!(s.shown, None);
        assert_eq!(s.update(want, t0 + LEGACY_DEBOUNCE, true), None);
        assert_eq!(s.shown, want);
        assert_eq!(s.delay(), LEGACY_IN_DELAY);
        s.update(None, t0 + LEGACY_DEBOUNCE * 2, true);
        s.update(None, t0 + LEGACY_DEBOUNCE * 3, true);
        assert_eq!(s.delay(), Duration::ZERO);
        assert!(s.gone(t0 + LEGACY_DEBOUNCE * 3 + LEGACY_GONE_AFTER));
    }

    #[test]
    fn community_scroll_positions_reach_the_store_every_100_ms() {
        let off = |px_: f32| gpui::ListOffset { item_ix: 0, offset_in_item: px(px_) };
        let t0 = Instant::now();
        let mut s = ScrollSample::default();
        let mut rows = vec![row(1, Place::Visible, true, 0)];
        assert_eq!(s.apply(Id(100), off(0.), &mut rows, t0), None);
        let mut rows = vec![row(1, Place::Above, true, 0)];
        assert_eq!(s.apply(Id(100), off(40.), &mut rows, t0 + Duration::from_millis(16)), Some(t0 + SCROLL_THROTTLE));
        assert_eq!(rows[0].place, Place::Visible);
        let mut rows = vec![row(1, Place::Above, true, 0)];
        assert_eq!(s.apply(Id(100), off(80.), &mut rows, t0 + SCROLL_THROTTLE), None);
        assert_eq!(rows[0].place, Place::Above);
        let mut rows = vec![row(1, Place::Above, true, 0)];
        assert_eq!(s.apply(Id(100), off(80.), &mut rows, t0 + SCROLL_THROTTLE + Duration::from_millis(16)), None);
        let mut rows = vec![row(1, Place::Visible, true, 0)];
        assert_eq!(s.apply(Id(101), off(120.), &mut rows, t0 + SCROLL_THROTTLE + Duration::from_millis(32)), None);
        assert_eq!(rows[0].place, Place::Visible);
    }

    #[test]
    fn community_pills_follow_the_store_throttle() {
        let t0 = Instant::now();
        let mut s = Slot::default();
        let a = Some((3, Mode::Mentions(1)));
        let b = Some((9, Mode::Unread));
        assert_eq!(s.update(a, t0, true), None);
        assert_eq!(s.update(b, t0 + Duration::from_millis(16), true), Some(t0 + STORE_THROTTLE));
        assert_eq!(s.shown, a);
        assert_eq!(s.update(a, t0 + Duration::from_millis(32), true), None);
        assert_eq!(s.shown, a);
        assert_eq!(s.update(b, t0 + STORE_THROTTLE, true), None);
        assert_eq!(s.shown, b);
    }

    #[test]
    fn jumps_use_the_client_padding() {
        assert_eq!(jump_pad(Mode::Unread), 32.);
        assert_eq!(jump_pad(Mode::Mentions(2)), 32.);
        assert_eq!(jump_pad(Mode::Voice(2)), 8.);
        assert_eq!(jump_pad(Mode::New { mention: true, both: true }), 32.);
        assert_eq!(jump_pad(Mode::New { mention: true, both: false }), 8.);
    }
}
