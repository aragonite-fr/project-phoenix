use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::{Duration, Instant},
};

use gpui::{
    AnchoredPositionMode, AnyElement, App, Context, ElementId, Entity, FontWeight, IntoElement, ParentElement, PresentTransitionExt,
    Render, SharedString, Styled, Window, anchored, deferred, div, img, point, prelude::*, px,
};
use phoenix_model::{Guild, Id, ImageRef};
use phoenix_theme::{Palette, c, generated::idx, m, tok, z};
use phoenix_ui_kit::tag::Tag as _;

use crate::rail_dnd::{self, RailDrop, RailNode};

pub const FOLDER_DEFAULT: u32 = 0x5865F2;

pub fn rail_window(h: &gpui::ScrollHandle) -> Option<(f32, f32)> {
    let view = f32::from(h.bounds().size.height);
    if view <= 0. {
        return None;
    }
    let top = -f32::from(h.offset().y) - view;
    Some((top, top + 3. * view))
}

pub fn offscreen(h: &gpui::ScrollHandle, ix: usize, window_y: Option<(f32, f32)>) -> bool {
    let (Some((lo, hi)), Some(first), Some(b)) = (window_y, h.bounds_for_item(0), h.bounds_for_item(ix)) else {
        return false;
    };
    let y = f32::from(b.origin.y - first.origin.y);
    y + f32::from(b.size.height) < lo || y > hi
}

thread_local! {
    pub static RAIL_SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
}

#[doc(hidden)]
pub fn scroll_rail_to(y: f32) {
    RAIL_SCROLL.with(|h| h.set_offset(gpui::point(gpui::px(0.), gpui::px(-y.max(0.)))));
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jump {
    pub ix: usize,
    pub y: f32,
    pub h: f32,
}

pub const TRAILING_SLOTS: usize = 3;
pub const RAIL_UNDER_PANELS: f32 = 26.;
pub const RAIL_TOP_INSET: f32 = 12.;
pub const BADGE_SIZE: f32 = 16.;
pub const BOTTOM_INSET: f32 = 16.;
pub const JUMP_PADDING: f32 = 24.;
pub const BAR_H: f32 = 24.;
pub const BAR_TRAVEL: f32 = 1.8;
pub const BAR_TENSION: f32 = 300.;
pub const BAR_FRICTION: f32 = 10.;
pub const BAR_IN_DELAY: Duration = Duration::from_millis(100);
pub const BAR_HIDE_AFTER: Duration = Duration::from_millis(200);
pub const CALC_DEBOUNCE: Duration = Duration::from_millis(200);
pub const SCROLL_DEBOUNCE: Duration = Duration::from_millis(400);

pub fn slot_visible(o: usize, bottom: bool, scroll_top: f32, view_h: f32, gap: f32) -> bool {
    let stride = ICON + gap;
    let pos = stride * o as f32 + RAIL_TOP_INSET + 2. + gap;
    if bottom {
        pos + stride + (stride - BADGE_SIZE) <= scroll_top + view_h + RAIL_UNDER_PANELS - BOTTOM_INSET
    } else {
        pos >= scroll_top
    }
}

pub fn hidden_mention<T: Copy>(slots: &[Option<T>], bottom: bool, visible: impl Fn(usize) -> bool) -> Option<T> {
    let order: Box<dyn Iterator<Item = usize>> = if bottom { Box::new((0..slots.len()).rev()) } else { Box::new(0..slots.len()) };
    for o in order {
        if visible(o) {
            return None;
        }
        if let Some(j) = slots[o] {
            return Some(j);
        }
    }
    None
}

pub fn into_view(start: f32, end: f32, scroll_top: f32, size: f32) -> Option<f32> {
    let (start, end) = (start - JUMP_PADDING, end + JUMP_PADDING);
    if start >= scroll_top && end <= scroll_top + size {
        None
    } else if start < scroll_top {
        Some(start)
    } else {
        Some(end - size)
    }
}

#[derive(Clone, Copy, Default)]
pub struct Bar {
    shown: Option<Jump>,
    toggled: Option<Instant>,
    from: f32,
    animate: bool,
    want: Option<Option<Jump>>,
    want_at: Option<Instant>,
}

impl Bar {
    fn target(&self) -> f32 {
        if self.shown.is_some() { 0. } else { 1. }
    }

    fn delay(&self) -> Duration {
        if self.shown.is_some() { BAR_IN_DELAY } else { Duration::ZERO }
    }

    fn hidden_at(&self, now: Instant) -> f32 {
        let Some(at) = self.toggled.filter(|_| self.animate) else { return self.target() };
        let t = now.saturating_duration_since(at).saturating_sub(self.delay()).as_secs_f32();
        self.from + (self.target() - self.from) * gpui::spring_progress(bar_spring(), t)
    }
}

pub fn bar_spring() -> gpui::SpringConfig {
    phoenix_ui_kit::popout_motion::origami(BAR_TENSION, BAR_FRICTION)
}

pub struct RailBars {
    top: Bar,
    bottom: Bar,
    offset: f32,
    moved: Option<Instant>,
    wake: Option<Instant>,
}

thread_local! {
    pub static BARS: RefCell<RailBars> =
        RefCell::new(RailBars { top: Bar::default(), bottom: Bar::default(), offset: 0., moved: None, wake: None });
    pub static RAIL_JUMP: RefCell<Option<(phoenix_chat_ui::page_scroll::Spring, f32)>> = const { RefCell::new(None) };
}

pub fn settle(bar: &mut Bar, want: Option<Jump>, moved: Option<Instant>, now: Instant) -> Option<Instant> {
    if want == bar.shown {
        bar.want = None;
        bar.want_at = None;
        return None;
    }
    if bar.want != Some(want) {
        bar.want = Some(want);
        bar.want_at = Some(now);
    }
    let ready = [bar.want_at.map(|t| t + CALC_DEBOUNCE), moved.map(|t| t + SCROLL_DEBOUNCE)].into_iter().flatten().max().unwrap_or(now);
    if now < ready {
        return Some(ready);
    }
    if want.is_some() != bar.shown.is_some() {
        bar.from = bar.hidden_at(now);
        bar.toggled = Some(now);
        bar.animate = phoenix_media::emoji::window_focused() && !phoenix_base::prefs::reduced_motion();
    }
    bar.shown = want;
    bar.want = None;
    bar.want_at = None;
    None
}

pub fn unread_bars<T: 'static>(h: &gpui::ScrollHandle, slots: &[Option<Jump>], cx: &mut Context<T>) -> (Option<AnyElement>, Option<AnyElement>) {
    let view = h.bounds();
    let zf = f32::from(z(1.));
    let now = Instant::now();
    let scroll_top = -f32::from(h.offset().y) / zf;
    let view_h = f32::from(view.size.height) / zf;
    let measured = view.size.height > px(0.);
    let g = gap();
    let want = |bottom: bool| {
        measured.then(|| hidden_mention(slots, bottom, |o| slot_visible(o, bottom, scroll_top, view_h, g))).flatten()
    };
    let (want_top, want_bottom) = (want(false), want(true));
    let (top, bottom, wake) = BARS.with_borrow_mut(|b| {
        if (b.offset - scroll_top).abs() > 0.01 {
            b.offset = scroll_top;
            b.moved = Some(now);
        }
        let moved = b.moved;
        let wake = [settle(&mut b.top, want_top, moved, now), settle(&mut b.bottom, want_bottom, moved, now)].into_iter().flatten().min();
        let wake = wake.filter(|w| b.wake.is_none_or(|old| old <= now || *w < old));
        if wake.is_some() {
            b.wake = wake;
        }
        (b.top, b.bottom, wake)
    });
    if let Some(at) = wake {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(at.saturating_duration_since(Instant::now()) + Duration::from_millis(5)).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
    (unread_bar(h, &top, true, now), unread_bar(h, &bottom, false, now))
}

pub fn unread_bar(h: &gpui::ScrollHandle, bar: &Bar, top: bool, now: Instant) -> Option<AnyElement> {
    let gone = bar.toggled.is_none_or(|at| now.saturating_duration_since(at) >= BAR_HIDE_AFTER);
    if bar.shown.is_none() && gone {
        return None;
    }
    let travel = if top { -BAR_H * BAR_TRAVEL } else { BAR_H * BAR_TRAVEL };
    let transition = bar.toggled.filter(|_| bar.animate).map(|at| {
        gpui::Transition::spring(bar_spring())
            .start(at)
            .delay(bar.delay())
            .translate(point(px(0.), z(travel * bar.from)), point(px(0.), z(travel * bar.target())))
            .keep_masks()
    });
    let still = (!bar.animate).then(|| z(travel * bar.target()));
    let mention = bar.shown.is_some();
    let id = if top { "rail-unread-top" } else { "rail-unread-bottom" };
    let pill = div()
        .id(id)
        .relative()
        .when_some(still, |d, y| d.top(y))
        .h(z(BAR_H))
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
        .child(phoenix_i18n::t!("rail.unread_new").to_uppercase())
        .when_some(bar.shown, |d, j| {
            let h = h.clone();
            d.cursor_pointer()
                .occlude()
                .active(|s| s.top(z(1.)).bg(c(tok(idx::RED_430))))
                .on_click(move |_, w, _| jump_to(&h, j, w))
        });
    Some(
        div()
            .absolute()
            .left_0()
            .right_0()
            .overflow_hidden()
            .when(top, |d| d.top_0().p(z(8.)))
            .when(!top, |d| d.bottom_0().pt(z(8.)).px(z(8.)))
            .child(pill.present_transition(if top { "rail-unread-top-slide" } else { "rail-unread-bottom-slide" }, transition))
            .into_any_element(),
    )
}

pub fn jump_to(h: &gpui::ScrollHandle, j: Jump, window: &mut Window) {
    let Some(b) = h.bounds_for_item(j.ix) else { return };
    let zf = f32::from(z(1.));
    let view = h.bounds();
    let scroll_top = -f32::from(h.offset().y) / zf;
    let size = f32::from(view.size.height) / zf + RAIL_UNDER_PANELS;
    let start = f32::from(b.top() - view.top()) / zf + scroll_top + j.y;
    let Some(to) = into_view(start, start + j.h, scroll_top, size) else { return };
    let to = to.clamp(0., f32::from(h.max_offset().y) / zf);
    let idle = RAIL_JUMP.with_borrow_mut(|r| {
        let idle = r.is_none();
        match r.as_mut() {
            Some((spring, shown)) => spring.retarget(f64::from(*shown), f64::from(to)),
            None => *r = Some((phoenix_chat_ui::page_scroll::Spring::new(f64::from(scroll_top), f64::from(to)), scroll_top)),
        }
        idle
    });
    if idle {
        window.on_next_frame(jump_frame);
    }
}

pub fn jump_frame(window: &mut Window, _: &mut App) {
    let handle = RAIL_SCROLL.with(|h| h.clone());
    let zf = f32::from(z(1.));
    let now_top = -f32::from(handle.offset().y) / zf;
    let next = RAIL_JUMP.with_borrow_mut(|r| {
        let (spring, shown) = r.as_mut()?;
        if (now_top - *shown).abs() > 1. {
            *r = None;
            return None;
        }
        let (pos, done) = spring.advance(Instant::now());
        *shown = pos as f32;
        if done {
            *r = None;
        }
        Some((pos as f32, done))
    });
    let Some((pos, done)) = next else { return };
    handle.set_offset(point(px(0.), -z(pos)));
    window.refresh();
    if !done {
        window.on_next_frame(jump_frame);
    }
}

pub const ICON: f32 = 40.;
pub const FOLDER: f32 = 48.;
pub const ICON_RADIUS: f32 = 11.;
pub const FOLDER_RADIUS: f32 = 16.;
pub fn gap() -> f32 {
    phoenix_theme::space::xs()
}
pub const PAD_TOP: f32 = 0.;
pub fn pad_bottom() -> f32 {
    gap() + 16.
}
pub const FOLDER_PAD: f32 = (FOLDER - ICON) / 2.;
pub const PREVIEW_PAD: f32 = 4.;
pub const PREVIEW_GAP: f32 = 2.;
pub const PREVIEW_OUTER_RADIUS: f32 = 13.;
pub const PREVIEW_INNER_RADIUS: f32 = 4.;
pub const PILL_MS: u64 = 200;
pub const EASE_OUT_QUINT: gpui::CubicBezier = gpui::CubicBezier(0.22, 1., 0.36, 1.);

thread_local! {
    pub static HOVERED: Cell<Option<u64>> = const { Cell::new(None) };
    pub static PILLS: RefCell<HashMap<u64, (f32, f32, Instant)>> = RefCell::new(HashMap::new());
}

pub fn hovered(key: u64) -> bool {
    HOVERED.with(|h| h.get() == Some(key))
}


pub fn right_tooltip(text: SharedString, item_h: f32) -> AnyElement {
    right_tooltip_with(text, None, item_h)
}

pub const TOOLTIP_MAX_USERS: usize = 6;

pub const TOOLTIP_MAX_SPEAKERS: usize = 3;

pub fn tooltip_avatar_slice(len: usize) -> (usize, usize) {
    tooltip_avatar_slice_max(len, TOOLTIP_MAX_USERS)
}

pub fn tooltip_avatar_slice_max(len: usize, max: usize) -> (usize, usize) {
    if len <= max {
        (len, 0)
    } else {
        let shown = max - 1;
        (shown, (len - shown).min(99))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuildTooltipState {
    pub stage: Vec<Id>,
    pub listeners: usize,
    pub voice: Vec<Id>,
    pub stream: Vec<Id>,
    pub activity: Vec<Id>,
    pub muted: bool,
    pub muted_until: Option<i64>,
}

impl GuildTooltipState {
    pub fn is_empty(&self) -> bool {
        !self.muted && self.stage.is_empty() && self.voice.is_empty() && self.stream.is_empty() && self.activity.is_empty()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StageParticipant {
    pub user: Id,
    pub speaker: bool,
    pub hidden_user: bool,
}

pub fn stage_row(participants: &[StageParticipant]) -> (Vec<Id>, usize) {
    let mut speakers = Vec::new();
    let mut listeners = 0;
    for p in participants {
        if !p.speaker {
            listeners += 1;
        } else if !p.hidden_user && !speakers.contains(&p.user) {
            speakers.push(p.user);
        }
    }
    (speakers, listeners)
}

#[derive(Clone, Copy, Debug)]
pub struct TooltipParticipant {
    pub user: Id,
    pub eligible: bool,
    pub channel_muted: bool,
    pub hidden_user: bool,
    pub streaming: bool,
}

pub fn guild_tooltip_state(guild_muted: bool, participants: &[TooltipParticipant], activity_users: &[Id]) -> GuildTooltipState {
    let mut out = GuildTooltipState { muted: guild_muted, ..Default::default() };
    for &u in activity_users {
        if !out.activity.contains(&u) {
            out.activity.push(u);
        }
    }
    for p in participants {
        if p.hidden_user || p.channel_muted || out.activity.contains(&p.user) {
            continue;
        }
        if p.streaming {
            if !out.stream.contains(&p.user) {
                out.stream.push(p.user);
            }
        } else if p.eligible && !out.voice.contains(&p.user) {
            out.voice.push(p.user);
        }
    }
    out.voice.retain(|u| !out.stream.contains(u));
    out
}

pub fn right_tooltip_with(text: SharedString, extra: Option<gpui::Div>, item_h: f32) -> AnyElement {
    right_tooltip_el(text.into_any_element(), extra, item_h)
}

pub fn right_tooltip_el(head: AnyElement, extra: Option<gpui::Div>, item_h: f32) -> AnyElement {
    let card = div()
        .max_w(z(200.))
        .px(z(11.))
        .py(z(7.))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow_lg()
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(Palette::TEXT_NORMAL))
        .tag(|| "rail-tooltip".into())
        .child(head)
        .children(extra);
    let mut pointer = div().flex().flex_col().justify_center().items_end().w(z(5.));
    for i in 0..9 {
        let w = 5. - (4. - i as f32).abs();
        pointer = pointer.child(div().w(z(w)).h(z(1.)).bg(c(tok(idx::BACKGROUND_SURFACE_HIGH))));
    }
    let tip = deferred(
        anchored()
            .position_mode(AnchoredPositionMode::Local)
            .position(point(z((m::server_bar_w() + item_h) / 2. + 12. - 5.), z(0.))).child(
            div()
                .h(z(item_h))
                .flex()
                .items_center()
                .child(pointer)
                .child(card.present_transition("rail-tip-zoom", Some(phoenix_ui_kit::hover::tip_transition((0., 0.5)))))
                .present_transition(
                    "rail-tip",
                    Some(gpui::Transition::ease(phoenix_base::prefs::motion(100), EASE_OUT_QUINT).translate(point(z(4.), z(0.)), point(px(0.), px(0.)))),
                ),
        ),
    )
    .with_priority(2);
    div().absolute().top_0().left_0().child(tip).into_any_element()
}

pub fn pill(key: u64, selected: bool, hover: bool, unread: bool) -> AnyElement {
    let target = if selected {
        40.
    } else if hover {
        20.
    } else if unread {
        8.
    } else {
        0.
    };
    let (from, to, at) = PILLS.with(|p| {
        let mut p = p.borrow_mut();
        let e = p.entry(key).or_insert((target, target, Instant::now()));
        if e.1 != target {
            *e = (e.1, target, Instant::now());
        }
        *e
    });
    let ms = phoenix_base::prefs::motion(PILL_MS);
    let t = (from != to && at.elapsed() < ms).then(|| gpui::Transition::ease(ms, EASE_OUT_QUINT).start(at).height(z(from), z(to)));
    let bar = div().w(z(4.)).rounded_r(z(4.)).bg(c(Palette::TEXT_HEADER)).h(z(if t.is_some() { to.max(from) } else { to })).present_transition(ElementId::NamedInteger("pill".into(), key), t);
    div().absolute().left_0().top_0().h_full().w(z(4.)).flex().items_center().child(bar).into_any_element()
}

pub fn count(n: u32) -> Option<u32> {
    (n > 0).then_some(n)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MediaState {
    pub audio: bool,
    pub video: bool,
    pub screenshare: bool,
    pub connected: bool,
    pub live_stage: bool,
    pub active_event: bool,
    pub activity: bool,
}

impl MediaState {
    pub fn with_live(mut self, live: &phoenix_model::guild_live::Live, muted: bool, here: Option<(u64, bool)>, visible: impl Fn(u64) -> bool) -> Self {
        match here {
            Some((voice, stage)) => {
                self.live_stage = stage;
                self.active_event = live.events.values().any(|c| *c == Some(voice));
            }
            None if muted => {}
            None => {
                self.live_stage = live.stages.values().any(|c| visible(*c));
                self.active_event = live.events.values().any(|c| c.is_none_or(&visible));
            }
        }
        self
    }

    pub fn with_activities(mut self, live: &phoenix_model::guild_live::Live, muted: bool, hidden_user: impl Fn(u64) -> bool, channel_ok: impl Fn(u64) -> bool) -> Self {
        let mut shown = live.activities.values().filter(|a| !a.users.iter().any(|u| hidden_user(*u)));
        self.activity = if self.connected {
            shown.next().is_some()
        } else {
            !muted && shown.any(|a| a.channel.is_some_and(&channel_ok))
        };
        self
    }

    pub fn icon(&self) -> Option<&'static str> {
        if self.active_event {
            Some("calendar")
        } else if self.live_stage {
            Some("stage")
        } else if self.screenshare {
            Some("golive/screen")
        } else if self.video {
            Some("video-call")
        } else if self.audio {
            Some("speaker")
        } else if self.activity {
            Some("apps")
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Presence {
    pub eligible: bool,
    pub channel_muted: bool,
    pub hidden_user: bool,
    pub flags: phoenix_model::VoiceFlags,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Here {
    pub channel_has_video: bool,
    pub self_stream: bool,
}

pub fn media_state(here: Option<Here>, guild_muted: bool, presences: &[Presence]) -> MediaState {
    if let Some(h) = here {
        return MediaState { audio: true, video: h.channel_has_video, screenshare: h.self_stream, connected: true, ..Default::default() };
    }
    if guild_muted {
        return MediaState::default();
    }
    let seen = |p: &&Presence| !p.hidden_user && p.eligible && !p.channel_muted;
    MediaState {
        audio: presences.iter().any(|p| seen(&p)),
        video: presences.iter().filter(seen).any(|p| p.flags.video),
        screenshare: false,
        connected: false,
        ..Default::default()
    }
}

pub fn voice_badge(state: MediaState) -> Option<AnyElement> {
    let icon = state.icon()?;
    let bg = tok(if state.connected { idx::STATUS_POSITIVE } else { idx::ICON_OVERLAY_DARK });
    Some(phoenix_ui_kit::blob_mask::icon_badge(icon, c(bg)).into_any_element())
}

pub const HOME_KEY: u64 = 1;

pub const RAIL_DM_LIMIT: usize = 20;

pub fn rail_dm_ids(
    dms: &[Id],
    mentions: impl Fn(Id) -> Option<u32>,
    hidden: impl Fn(Id) -> bool,
    favorite: impl Fn(Id) -> bool,
    call_dm: Option<Id>,
) -> Vec<Id> {
    let (mut sorted, rest): (Vec<Id>, Vec<Id>) = dms.iter().copied().partition(|d| favorite(*d));
    sorted.extend(rest);
    let mut out: Vec<Id> = sorted
        .into_iter()
        .filter(|d| !hidden(*d) && mentions(*d).is_some_and(|n| n > 0))
        .take(RAIL_DM_LIMIT)
        .filter(|d| Some(*d) != call_dm)
        .collect();
    if let Some(v) = call_dm.filter(|v| mentions(*v).is_some()) {
        out.insert(0, v);
    }
    out
}

pub fn dm_media_state(here: bool, tracked: bool, self_stream: bool, users: &[phoenix_model::VoiceFlags]) -> MediaState {
    let in_call = here || !users.is_empty();
    let video_mode = tracked && (self_stream || users.iter().any(|f| f.video));
    MediaState {
        audio: in_call && !video_mode,
        video: in_call && video_mode,
        screenshare: self_stream,
        connected: here,
        ..Default::default()
    }
}


pub const ADD_KEY: u64 = 2;
pub const DISCOVER_KEY: u64 = 3;

pub const DISCODO_KEY: &str = "discodo-easter-egg";
pub const DISCODO_CLICKS: u32 = 16;
pub const DISCODO_RESET: Duration = Duration::from_millis(500);
pub const DISCODO_LABEL: Duration = Duration::from_secs(1);

thread_local! {
    pub static DISCODO: Cell<(u32, Option<Instant>)> = const { Cell::new((0, None)) };
    pub static DISCODO_SHOWN: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub fn discodo_click(state: (u32, Option<Instant>), now: Instant) -> ((u32, Option<Instant>), bool) {
    let clicks = if state.1.is_some_and(|t| now.duration_since(t) < DISCODO_RESET) { state.0 } else { 0 };
    if clicks + 1 == DISCODO_CLICKS { ((0, None), true) } else { ((clicks + 1, Some(now)), false) }
}

pub const FAVORITES_KEY: u64 = 4;

pub fn preview_radii(i: usize) -> [f32; 4] {
    let mut r = [PREVIEW_INNER_RADIUS; 4];
    r[[0, 1, 3, 2][i.min(3)]] = PREVIEW_OUTER_RADIUS;
    r
}

pub fn corners<E: Styled>(el: E, r: [f32; 4]) -> E {
    el.rounded_tl(z(r[0])).rounded_tr(z(r[1])).rounded_br(z(r[2])).rounded_bl(z(r[3]))
}

pub fn guild_inner(g: &Guild, size: f32, r: [f32; 4], play: bool) -> AnyElement {
    match &g.icon {
        ImageRef::Url(u) if phoenix_media::is_animated(u) => {
            let still = corners(phoenix_media::lru::cached(img(phoenix_media::static_variant(u))).size(z(size)), r);
            if !(play && phoenix_media::emoji::window_focused()) {
                return still.into_any_element();
            }
            div()
                .relative()
                .size(z(size))
                .when(!phoenix_media::lru::ready(u), |d| d.child(still))
                .child(corners(
                    phoenix_media::lru::cached(img(u.clone()))
                        .id(phoenix_media::anim_id(u))
                        .absolute()
                        .top_0()
                        .left_0()
                        .size(z(size)),
                    r,
                ))
                .into_any_element()
        }
        ImageRef::Url(u) => corners(img(u.clone()).size(z(size)), r).into_any_element(),
        _ if size < 30. => div()
            .w_full()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_center()
            .text_size(z(10.))
            .line_height(z(size))
            .font_weight(FontWeight::NORMAL)
            .child(g.acronym.clone())
            .into_any_element(),
        _ => div()
            .text_size(z(match g.acronym.chars().count() {
                0..=2 => 18.,
                3 | 4 => 16.,
                5 => 14.,
                6 => 12.,
                _ => 10.,
            }))
            .font_weight(FontWeight::MEDIUM)
            .child(g.acronym.clone())
            .into_any_element(),
    }
}

#[derive(Clone)]
pub struct DraggedGuild {
    pub node: RailNode,
    pub icon: ImageRef,
    pub acronym: SharedString,
    pub folder: Option<u32>,
}

impl Render for DraggedGuild {
    fn render(&mut self, _w: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(color) = self.folder {
            return div().size(px(m::GUILD_ICON)).rounded(z(FOLDER_RADIUS)).bg(c(color).opacity(0.4)).opacity(0.8);
        }
        let inner: AnyElement = match &self.icon {
            ImageRef::Url(u) => img(u.clone()).size_full().into_any_element(),
            _ => div().text_size(z(16.)).child(self.acronym.clone()).into_any_element(),
        };
        div()
            .size(px(m::GUILD_ICON))
            .rounded(z(16.))
            .overflow_hidden()
            .bg(c(Palette::BLURPLE))
            .text_color(gpui::white())
            .flex()
            .items_center()
            .justify_center()
            .opacity(0.8)
            .child(inner)
    }
}

pub fn drag_placeholder(folder: bool) -> gpui::Div {
    div()
        .size(z(ICON))
        .when(folder, |d| d.m(z(FOLDER_PAD)))
        .flex_none()
        .rounded(z(ICON_RADIUS))
        .border_1()
        .border_dashed()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .bg(c(tok(idx::BACKGROUND_MOD_NORMAL)))
}

pub fn start_drag(d: &DraggedGuild, cx: &mut App) -> Entity<DraggedGuild> {
    rail_dnd::set_dragging(Some(d.node));
    cx.new(|_| d.clone())
}

pub fn drop_line(top: f32) -> gpui::Div {
    div()
        .absolute()
        .top(z(top))
        .left(z(4.))
        .right(z(4.))
        .h(z(4.))
        .rounded(z(2.))
        .bg(c(tok(idx::STATUS_POSITIVE)))
        .shadow(vec![drop_shadow()])
}

pub fn drop_shadow() -> gpui::BoxShadow {
    gpui::BoxShadow { color: c(tok(idx::OPACITY_BLACK_28)), offset: point(px(0.), px(0.)), blur_radius: z(3.), spread_radius: px(0.), inset: false }
}

pub fn drop_marks(node: RailNode, folder: Option<u64>, last: bool, h: f32) -> Option<gpui::Div> {
    match rail_dnd::over()? {
        RailDrop::Before(n) if n == node => Some(drop_line(-6.)),
        RailDrop::Combine(n) if n == node => {
            Some(div().absolute().top(z(12.)).left(z(4.)).size(z(16.)).rounded_full().bg(c(tok(idx::STATUS_POSITIVE))).shadow(vec![drop_shadow()]))
        }
        RailDrop::FolderEnd(f) if last && folder == Some(f) => Some(drop_line(h + 2.)),
        _ => None,
    }
}

pub fn separator() -> AnyElement {
    separator_tagged("rail-separator")
}

pub fn separator_tagged(id: &'static str) -> AnyElement {
    div()
        .w_full()
        .h(z(1.))
        .flex_none()
        .flex()
        .justify_center()
        .child(div().w(z(32.)).h(z(1.)).rounded(z(1.)).bg(c(Palette::GUILD_SEPARATOR)).node("separator", move || id.into()))
        .into_any_element()
}

#[cfg(test)]
mod rail_dm_tests {
    use super::*;

    #[test]
    fn folder_preview_rounds_only_the_outer_corner() {
        assert_eq!(preview_radii(0), [13., 4., 4., 4.]);
        assert_eq!(preview_radii(1), [4., 13., 4., 4.]);
        assert_eq!(preview_radii(2), [4., 4., 4., 13.]);
        assert_eq!(preview_radii(3), [4., 4., 13., 4.]);
    }

    #[test]
    fn sixteen_quick_home_clicks_toggle_discodo() {
        let t0 = Instant::now();
        let mut st = (0, None);
        for i in 0..15 {
            let (next, fire) = discodo_click(st, t0 + Duration::from_millis(100 * i));
            assert!(!fire);
            st = next;
        }
        let (next, fire) = discodo_click(st, t0 + Duration::from_millis(1500));
        assert!(fire && next == (0, None), "the 16th click fires and resets");
        let (slow, _) = discodo_click((15, Some(t0)), t0 + DISCODO_RESET);
        assert_eq!(slow.0, 1, "a 500 ms pause starts over");
    }

    fn ids(v: &[u64]) -> Vec<Id> {
        v.iter().map(|&x| Id(x)).collect()
    }

    fn run(dms: &[u64], reads: &[(u64, u32)], hidden: &[u64], call: Option<u64>) -> Vec<u64> {
        let m = |d: Id| reads.iter().find(|(c, _)| *c == d.0).map(|(_, n)| *n);
        rail_dm_ids(&ids(dms), m, |d| hidden.contains(&d.0), |_| false, call.map(Id)).into_iter().map(|d| d.0).collect()
    }

    #[test]
    fn favourite_dms_come_first_in_the_private_channel_order() {
        let reads = [(1, 1), (2, 1), (3, 1), (4, 1)];
        let m = |d: Id| reads.iter().find(|(c, _)| *c == d.0).map(|(_, n)| *n);
        let out = rail_dm_ids(&ids(&[1, 2, 3, 4]), m, |_| false, |d| d.0 == 3 || d.0 == 4, None);
        assert_eq!(out, ids(&[3, 4, 1, 2]));
    }

    #[test]
    fn only_dms_with_mentions_in_the_private_channel_order() {
        let reads = [(1, 0), (2, 3), (3, 1), (4, 0), (5, 2)];
        assert_eq!(run(&[5, 1, 3, 2, 4], &reads, &[], None), vec![5, 3, 2]);
    }

    #[test]
    fn muted_dms_with_a_mention_count_still_show() {
        assert_eq!(run(&[7, 8], &[(7, 1), (8, 0)], &[], None), vec![7]);
    }

    #[test]
    fn message_requests_and_spam_never_show() {
        assert_eq!(run(&[1, 2, 3], &[(1, 1), (2, 1), (3, 1)], &[2, 3], None), vec![1]);
    }

    #[test]
    fn the_stack_stops_at_twenty() {
        let dms: Vec<u64> = (1..=30).collect();
        let reads: Vec<(u64, u32)> = dms.iter().map(|&d| (d, 1)).collect();
        let out = run(&dms, &reads, &[], None);
        assert_eq!(out.len(), RAIL_DM_LIMIT);
        assert_eq!(out.last(), Some(&20));
    }

    #[test]
    fn the_dm_call_goes_first_even_without_mentions() {
        let reads = [(1, 2), (2, 0), (3, 1)];
        assert_eq!(run(&[1, 2, 3], &reads, &[], Some(2)), vec![2, 1, 3]);
        assert_eq!(run(&[1, 2, 3], &reads, &[], Some(3)), vec![3, 1]);
        assert_eq!(run(&[1, 3], &reads, &[], Some(9)), vec![1, 3]);
    }

    #[test]
    fn dms_missing_from_the_channel_map_are_skipped() {
        assert_eq!(run(&[1, 2], &[(2, 1)], &[], None), vec![2]);
    }
}

#[cfg(test)]
mod media_tests {
    use super::*;
    use phoenix_model::VoiceFlags;

    fn p(stream: bool, video: bool) -> Presence {
        Presence { eligible: true, channel_muted: false, hidden_user: false, flags: VoiceFlags { stream, video, ..Default::default() } }
    }

    #[test]
    fn dm_call_badge_follows_the_client_rtc_mode() {
        let voice = VoiceFlags::default();
        let cam = VoiceFlags { video: true, ..Default::default() };
        let live = VoiceFlags { stream: true, ..Default::default() };
        assert_eq!(dm_media_state(false, false, false, &[]).icon(), None);
        assert_eq!(dm_media_state(false, false, false, &[voice]).icon(), Some("speaker"));
        assert_eq!(dm_media_state(false, false, false, &[cam]).icon(), Some("speaker"));
        assert_eq!(dm_media_state(false, true, false, &[cam]).icon(), Some("video-call"));
        assert_eq!(dm_media_state(false, false, false, &[live]).icon(), Some("speaker"));
        let here = dm_media_state(true, true, false, &[]);
        assert_eq!(here, MediaState { audio: true, connected: true, ..Default::default() });
        assert_eq!(dm_media_state(true, true, true, &[voice]).icon(), Some("golive/screen"));
        assert!(!dm_media_state(true, true, true, &[voice]).audio);
    }

    #[test]
    fn remote_streamer_does_not_show_the_screen_badge() {
        let s = media_state(None, false, &[p(false, false), p(true, false), p(false, false)]);
        assert_eq!(s, MediaState { audio: true, video: false, screenshare: false, connected: false, ..Default::default() });
        assert_eq!(s.icon(), Some("speaker"));
    }

    #[test]
    fn icon_priority_is_screen_then_video_then_voice() {
        assert_eq!(media_state(None, false, &[p(false, true)]).icon(), Some("video-call"));
        assert_eq!(media_state(None, false, &[p(false, false)]).icon(), Some("speaker"));
        assert_eq!(media_state(None, false, &[p(true, true)]).icon(), Some("video-call"));
        assert_eq!(media_state(Some(Here { channel_has_video: true, self_stream: true }), false, &[]).icon(), Some("golive/screen"));
        assert_eq!(media_state(None, false, &[]).icon(), None);
    }

    #[test]
    fn events_and_stages_come_first_like_the_badge_factory() {
        let mut live = phoenix_model::guild_live::Live::default();
        live.stages.insert(1, 10);
        live.events.insert(2, None);
        let base = media_state(None, false, &[p(true, true)]);
        assert_eq!(base.with_live(&live, false, None, |_| true).icon(), Some("calendar"));
        live.events.clear();
        assert_eq!(base.with_live(&live, false, None, |_| true).icon(), Some("stage"));
        assert_eq!(base.with_live(&live, false, None, |c| c != 10).icon(), Some("video-call"));
        assert_eq!(MediaState::default().with_live(&live, true, None, |_| true).icon(), None);
        live.events.insert(3, Some(50));
        let here = media_state(Some(Here { channel_has_video: false, self_stream: false }), false, &[]);
        let s = here.with_live(&live, true, Some((50, false)), |_| true);
        assert_eq!((s.icon(), s.connected), (Some("calendar"), true));
        assert_eq!(here.with_live(&live, false, Some((60, true)), |_| true).icon(), Some("stage"));
    }

    #[test]
    fn activities_come_last_and_skip_blocked_players() {
        let mut live = phoenix_model::guild_live::Live::default();
        live.activities.insert(("gc".into(), 9), phoenix_model::guild_live::Activity { channel: Some(50), users: vec![1, 2], ..Default::default() });
        let idle = MediaState::default();
        assert_eq!(idle.with_activities(&live, false, |_| false, |_| true).icon(), Some("apps"));
        assert_eq!(idle.with_activities(&live, false, |u| u == 2, |_| true).icon(), None);
        assert_eq!(idle.with_activities(&live, true, |_| false, |_| true).icon(), None);
        assert_eq!(idle.with_activities(&live, false, |_| false, |c| c != 50).icon(), None);
        let voice = media_state(None, false, &[p(false, false)]).with_activities(&live, false, |_| false, |_| true);
        assert_eq!((voice.icon(), voice.activity), (Some("speaker"), true));
        let here = media_state(Some(Here { channel_has_video: false, self_stream: false }), false, &[]);
        assert!(here.with_activities(&live, true, |_| false, |_| false).activity);
    }

    #[test]
    fn connected_guild_is_green_and_shows_own_stream_only() {
        let s = media_state(Some(Here { channel_has_video: false, self_stream: false }), true, &[p(true, false)]);
        assert_eq!(s, MediaState { audio: true, video: false, screenshare: false, connected: true, ..Default::default() });
        assert_eq!(s.icon(), Some("speaker"));
        let live = media_state(Some(Here { channel_has_video: true, self_stream: true }), false, &[]);
        assert!(live.connected);
        assert_eq!(live.icon(), Some("golive/screen"));
    }

    #[test]
    fn muted_guilds_channels_and_hidden_users_are_skipped() {
        assert_eq!(media_state(None, true, &[p(true, true)]), MediaState::default());
        let muted = Presence { channel_muted: true, ..p(true, true) };
        assert_eq!(media_state(None, false, &[muted]).icon(), None);
        let blocked = Presence { hidden_user: true, ..p(true, false) };
        assert_eq!(media_state(None, false, &[blocked]).icon(), None);
        let afk = Presence { eligible: false, ..p(false, true) };
        assert_eq!(media_state(None, false, &[afk]).icon(), None);
        let afk_stream = Presence { eligible: false, ..p(true, false) };
        assert_eq!(media_state(None, false, &[afk_stream]).icon(), None);
    }

    fn tp(user: u64, streaming: bool) -> TooltipParticipant {
        TooltipParticipant { user: Id(user), eligible: true, channel_muted: false, hidden_user: false, streaming }
    }

    #[test]
    fn tooltip_avatar_slice_caps_at_six_and_ninety_nine() {
        assert_eq!(tooltip_avatar_slice(0), (0, 0));
        assert_eq!(tooltip_avatar_slice(3), (3, 0));
        assert_eq!(tooltip_avatar_slice(6), (6, 0));
        assert_eq!(tooltip_avatar_slice(7), (5, 2));
        assert_eq!(tooltip_avatar_slice(200), (5, 99));
    }

    #[test]
    fn stage_row_lists_visible_speakers_and_counts_every_listener() {
        let sp = |u, speaker, hidden_user| StageParticipant { user: Id(u), speaker, hidden_user };
        let (speakers, listeners) = stage_row(&[sp(1, true, false), sp(2, false, false), sp(3, true, true), sp(4, false, true), sp(1, true, false)]);
        assert_eq!(speakers, vec![Id(1)]);
        assert_eq!(listeners, 2);
        assert_eq!(tooltip_avatar_slice_max(3, TOOLTIP_MAX_SPEAKERS), (3, 0));
        assert_eq!(tooltip_avatar_slice_max(5, TOOLTIP_MAX_SPEAKERS), (2, 3));
        let s = GuildTooltipState { stage: speakers, listeners, ..Default::default() };
        assert!(!s.is_empty());
    }

    #[test]
    fn tooltip_partitions_voice_stream_and_activity_without_duplicates() {
        let s = guild_tooltip_state(
            false,
            &[tp(1, false), tp(2, true), tp(3, false), tp(1, false), tp(4, false), tp(5, true)],
            &[Id(4), Id(5)],
        );
        assert_eq!(s.voice, vec![Id(1), Id(3)]);
        assert_eq!(s.stream, vec![Id(2)]);
        assert_eq!(s.activity, vec![Id(4), Id(5)]);
        assert!(!s.muted);
    }

    #[test]
    fn tooltip_muted_guild_keeps_its_voice_and_stream_rows() {
        let empty = guild_tooltip_state(true, &[], &[]);
        assert_eq!(empty, GuildTooltipState { muted: true, ..Default::default() });
        assert!(!empty.is_empty());

        let busy = guild_tooltip_state(true, &[tp(1, false), tp(2, true)], &[Id(3)]);
        assert!(busy.muted);
        assert_eq!(busy.voice, vec![Id(1)]);
        assert_eq!(busy.stream, vec![Id(2)]);
        assert_eq!(busy.activity, vec![Id(3)]);
    }

    #[test]
    fn tooltip_skips_muted_channels_afk_and_hidden_users() {
        let s = guild_tooltip_state(
            false,
            &[
                TooltipParticipant { channel_muted: true, ..tp(1, false) },
                TooltipParticipant { eligible: false, ..tp(2, false) },
                TooltipParticipant { hidden_user: true, ..tp(3, false) },
                tp(4, false),
                TooltipParticipant { eligible: false, ..tp(5, true) },
            ],
            &[],
        );
        assert_eq!(s.voice, vec![Id(4)]);
        assert_eq!(s.stream, vec![Id(5)]);
    }
}

#[cfg(test)]
mod unread_bar_tests {
    use super::*;

    fn j(ix: usize) -> Option<Jump> {
        Some(Jump { ix, y: 0., h: ICON })
    }

    #[test]
    fn bottom_bar_hides_once_the_mentioned_slot_is_in_the_client_band() {
        let view_h = 512. - RAIL_UNDER_PANELS;
        assert!(!slot_visible(8, true, 0., view_h, 10.));
        assert!(!slot_visible(8, true, 11.33, view_h, 10.));
        assert!(slot_visible(8, true, 12., view_h, 10.));
        assert!(slot_visible(8, true, 40., view_h, 10.));
    }

    #[test]
    fn top_bar_counts_a_slot_as_hidden_as_soon_as_its_top_leaves() {
        assert!(slot_visible(2, false, 124., 400., 10.));
        assert!(!slot_visible(2, false, 124.5, 400., 10.));
        assert!(slot_visible(0, false, 0., 400., 8.));
    }

    #[test]
    fn the_walk_stops_at_the_first_visible_slot_from_the_edge() {
        let slots = [None, j(3), None, None, j(6), None, None, None];
        assert_eq!(hidden_mention(&slots, false, |o| o >= 2), j(3));
        assert_eq!(hidden_mention(&slots, false, |o| o >= 1), None);
        assert_eq!(hidden_mention(&slots, true, |o| o <= 3), j(6));
        assert_eq!(hidden_mention(&slots, true, |o| o <= 4), None);
        assert_eq!(hidden_mention(&slots, true, |_| false), j(6));
        assert_eq!(hidden_mention(&slots, false, |_| false), j(3));
    }

    #[test]
    fn jump_scrolls_the_node_into_view_with_the_client_padding() {
        assert_eq!(into_view(100., 140., 0., 400.), None);
        assert_eq!(into_view(500., 540., 0., 400.), Some(164.));
        assert_eq!(into_view(10., 50., 100., 400.), Some(-14.));
        assert_eq!(into_view(20., 60., 0., 400.), Some(-4.));
    }

    #[test]
    fn a_new_target_waits_for_the_scroll_and_calc_debounces() {
        let t0 = Instant::now();
        let mut bar = Bar::default();
        let wake = settle(&mut bar, j(4), Some(t0), t0);
        assert_eq!(wake, Some(t0 + SCROLL_DEBOUNCE));
        assert_eq!(bar.shown, None);
        assert_eq!(settle(&mut bar, j(4), Some(t0), t0 + Duration::from_millis(399)), Some(t0 + SCROLL_DEBOUNCE));
        assert_eq!(settle(&mut bar, j(4), Some(t0), t0 + SCROLL_DEBOUNCE), None);
        assert_eq!(bar.shown, j(4));
        assert_eq!(bar.toggled, Some(t0 + SCROLL_DEBOUNCE));
        let t1 = t0 + Duration::from_secs(2);
        assert_eq!(settle(&mut bar, None, Some(t0), t1), Some(t1 + CALC_DEBOUNCE));
        assert_eq!(settle(&mut bar, j(4), Some(t0), t1 + Duration::from_millis(50)), None);
        assert_eq!(bar.shown, j(4));
        assert_eq!(bar.want, None);
    }

    #[test]
    fn the_bar_spring_is_the_origami_tension_300_friction_10() {
        let s = bar_spring();
        assert!((s.stiffness - 1171.4).abs() < 0.1);
        assert!((s.damping - 31.).abs() < 1e-3);
        let mut bar = Bar { animate: true, toggled: Some(Instant::now()), ..Bar::default() };
        assert!(bar.hidden_at(Instant::now() + Duration::from_secs(3)) > 0.999);
        bar.shown = j(1);
        bar.from = 1.;
        let at = bar.toggled.unwrap_or_else(Instant::now);
        assert!((bar.hidden_at(at + Duration::from_millis(90)) - 1.).abs() < 1e-6);
    }
}
