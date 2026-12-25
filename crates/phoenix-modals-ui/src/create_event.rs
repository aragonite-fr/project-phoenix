use phoenix_ui_kit::a11y::A11yExt as _;
use std::rc::Rc;

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Timelike, Utc};
use gpui::{AnyElement, Context, Entity, FontWeight, IntoElement, ParentElement, ScrollHandle, SharedString, Styled, Window, div, prelude::*};
use gpui_component::input::{InputState, Textarea, TextareaState};
use serde_json::{Value, json};

use phoenix_api::rest::{guild_admin, guild_manage::AdminCall};
use phoenix_backend::{
    backend::Backend,
    perms::has_perm,
    types::{
        actions::{ActionRequest, EventPlace},
        events::GuildEvent,
    },
};
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button, radio_indicator, select_field};

use crate::{
    card::close_action,
    fields::field_label,
    host::{ModalsHost, sf},
    settings_form::text,
    slot,
};

const SLOT: i64 = 15 * 60;

pub enum CalPick {
    Day(NaiveDate),
    Month(NaiveDate),
}

pub trait EventHost: ModalsHost {
    fn event_card(&self, guild: Id, event: &GuildEvent) -> gpui::Div;
    fn set_event_kind(&mut self, kind: Kind, cx: &mut Context<Self>);
    fn event_next(&mut self, cx: &mut Context<Self>);
    fn event_date_field(id: &'static str, value: SharedString) -> gpui::Stateful<gpui::Div>;
    fn event_time_list(options: Vec<(SharedString, i64, bool)>, scroll: &ScrollHandle, pick: Rc<dyn Fn(i64)>, cx: &mut Context<Self>) -> AnyElement;
    #[allow(clippy::too_many_arguments)]
    fn event_calendar(selected: NaiveDate, month: Option<NaiveDate>, first: NaiveDate, last: Option<NaiveDate>, now: i64, pick: Rc<dyn Fn(CalPick)>, cx: &mut Context<Self>) -> AnyElement;
}

pub fn local(at: i64) -> DateTime<Local> {
    Local.timestamp_opt(at, 0).single().unwrap_or_else(Local::now)
}

pub fn slots(day: NaiveDate) -> Vec<i64> {
    let Some(start) = Local.from_local_datetime(&day.and_hms_opt(0, 0, 0).unwrap_or_default()).earliest() else { return Vec::new() };
    (0..96).map(|i| start.timestamp() + i * SLOT).collect()
}

pub const TOPIC_MAX: usize = 100;
pub const LOCATION_MAX: usize = 100;
pub const DESCRIPTION_MAX: usize = 1000;
const CREATE_EVENTS: u64 = 1 << 44;
const MANAGE_EVENTS: u64 = 1 << 33;
const MANAGE_CHANNELS: u64 = 1 << 4;
pub const CREATE_INVITE: u64 = 1;
pub const COVER_EDIT_ICON: &str = "https://discord.com/assets/8f18dfd4baacebf4.svg";
pub const COVER_ASPECT_W: f32 = 5.0;
pub const COVER_ASPECT_H: f32 = 2.0;
pub const COVER_OUT_W: u32 = 800;
pub const COVER_OUT_H: u32 = 320;

#[derive(Clone, Debug, PartialEq)]
pub struct CoverCrop {
    pub path: std::path::PathBuf,
    pub zoom: f32,
    pub offset_x: f32,
    pub offset_y: f32,
}

impl CoverCrop {
    pub fn new(path: std::path::PathBuf) -> Self {
        Self { path, zoom: 1.0, offset_x: 0.0, offset_y: 0.0 }
    }
}

pub fn crop_cover_rect(img_w: u32, img_h: u32, zoom: f32, offset_x: f32, offset_y: f32) -> (u32, u32, u32, u32) {
    if img_w == 0 || img_h == 0 {
        return (0, 0, 0, 0);
    }
    let aspect = COVER_ASPECT_W / COVER_ASPECT_H;
    let wf = img_w as f32;
    let hf = img_h as f32;
    let (base_w, base_h) = if wf / hf > aspect { (hf * aspect, hf) } else { (wf, wf / aspect) };
    let z = zoom.clamp(1.0, 2.0);
    let cw = (base_w / z).round().clamp(1.0, wf);
    let ch = (base_h / z).round().clamp(1.0, hf);
    let max_x = (wf - cw).max(0.0);
    let max_y = (hf - ch).max(0.0);
    let x = ((max_x * 0.5) + offset_x.clamp(-1.0, 1.0) * (max_x * 0.5)).round().clamp(0.0, max_x) as u32;
    let y = ((max_y * 0.5) + offset_y.clamp(-1.0, 1.0) * (max_y * 0.5)).round().clamp(0.0, max_y) as u32;
    (x, y, cw as u32, ch as u32)
}

pub fn crop_cover_png(path: &std::path::Path, zoom: f32, offset_x: f32, offset_y: f32) -> Option<Vec<u8>> {
    let img = image::open(path).ok()?;
    let (x, y, w, h) = crop_cover_rect(img.width(), img.height(), zoom, offset_x, offset_y);
    if w == 0 || h == 0 {
        return None;
    }
    let cropped = img.crop_imm(x, y, w, h);
    let resized = if w > COVER_OUT_W || h > COVER_OUT_H {
        cropped.resize_exact(COVER_OUT_W, COVER_OUT_H, image::imageops::FilterType::Triangle)
    } else {
        cropped
    };
    let mut out = std::io::Cursor::new(Vec::new());
    resized.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Stage,
    Voice,
    External,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recur {
    None,
    Weekly,
    Biweekly,
    Monthly,
    Yearly,
    Daily,
    Weekdays,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    Channel,
    StartDate,
    StartTime,
    EndDate,
    EndTime,
    Recur,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventDraft {
    pub name: String,
    pub description: String,
    pub start: i64,
    pub end: Option<i64>,
    pub kind: Kind,
    pub channel: Option<Id>,
    pub location: String,
    pub recur: Recur,
}

impl EventDraft {
    pub fn of(e: &GuildEvent, kind: Kind) -> Self {
        Self {
            name: e.name.clone(),
            description: e.description.clone(),
            start: e.start,
            end: e.end,
            kind,
            channel: e.channel,
            location: e.location.clone().unwrap_or_default(),
            recur: recur_of(e.recurrence.as_ref()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Editing {
    pub event: GuildEvent,
    pub original: EventDraft,
}

pub fn event_rights(perms: u64, me: Id, event: &GuildEvent) -> (bool, bool) {
    let allowed = has_perm(perms, MANAGE_EVENTS) || (event.creator == Some(me) && has_perm(perms, CREATE_EVENTS));
    (allowed, allowed && event.status == 1)
}

pub fn keeps_choice(editing: bool, current: Option<Kind>, picked: Kind) -> bool {
    editing && current == Some(picked)
}

pub fn recur_of(rule: Option<&Value>) -> Recur {
    let Some(rule) = rule else { return Recur::None };
    let n = |k: &str| rule.get(k).and_then(Value::as_u64);
    let days = rule.get("by_weekday").and_then(Value::as_array).map_or(0, Vec::len);
    match (n("frequency"), n("interval").unwrap_or(1)) {
        (Some(0), 1) => Recur::Yearly,
        (Some(1), 1) => Recur::Monthly,
        (Some(2), 1) => Recur::Weekly,
        (Some(2), 2) => Recur::Biweekly,
        (Some(3), 1) if days == 5 => Recur::Weekdays,
        (Some(3), 1) if days == 0 => Recur::Daily,
        _ => Recur::None,
    }
}

fn draft_body(d: &EventDraft) -> Value {
    let location = EventPlace::External(d.location.clone());
    let place = match (d.kind, d.channel) {
        (Kind::Voice, Some(c)) => EventPlace::Voice(c),
        (Kind::Stage, Some(c)) => EventPlace::Stage(c),
        _ => location,
    };
    let place = match place {
        EventPlace::Voice(c) => guild_admin::EventPlace::Voice(sf(c)),
        EventPlace::Stage(c) => guild_admin::EventPlace::Stage(sf(c)),
        EventPlace::External(l) => guild_admin::EventPlace::External(l),
    };
    guild_admin::event_body(&d.name, &d.description, d.start.max(0) as u64, d.end.map(|e| e.max(0) as u64), &place)
}

pub fn event_changes(old: &EventDraft, new: &EventDraft) -> Option<Value> {
    let (a, b) = (draft_body(old), draft_body(new));
    let moved = (old.kind, old.channel) != (new.kind, new.channel) || (new.kind == Kind::External && old.location.trim() != new.location.trim());
    let mut out = serde_json::Map::new();
    for k in ["name", "description", "scheduled_start_time", "scheduled_end_time"] {
        if a.get(k) != b.get(k) {
            out.insert(k.to_owned(), b[k].clone());
        }
    }
    if moved {
        for k in ["entity_type", "channel_id", "entity_metadata"] {
            out.insert(k.to_owned(), b[k].clone());
        }
        if new.kind == Kind::External {
            out.insert("scheduled_end_time".to_owned(), b["scheduled_end_time"].clone());
        }
    }
    if old.recur != new.recur || (new.recur != Recur::None && old.start != new.start) {
        out.insert("recurrence_rule".to_owned(), recurrence_rule(new.recur, new.start).unwrap_or(Value::Null));
    }
    (!out.is_empty()).then_some(Value::Object(out))
}

pub struct State {
    pub guild: Id,
    pub step: usize,
    pub kind: Option<Kind>,
    pub channel: Option<Id>,
    pub start: i64,
    pub end: Option<i64>,
    pub recur: Recur,
    pub open: Option<Open>,
    pub month: Option<NaiveDate>,
    pub location: Option<Entity<InputState>>,
    pub topic: Option<Entity<InputState>>,
    pub description: Option<Entity<TextareaState>>,
    pub saving: bool,
    pub error: Option<SharedString>,
    pub cover: Option<std::path::PathBuf>,
    pub cover_bytes: Option<Vec<u8>>,
    pub crop: Option<CoverCrop>,
    pub stage_upsell_dismissed: bool,
    pub done: bool,
    pub link: Option<SharedString>,
    pub edit: Option<Box<Editing>>,
}

pub fn default_start(now: DateTime<Local>) -> i64 {
    let later = now + Duration::hours(1);
    let hour = later.with_minute(0).and_then(|d| d.with_second(0)).and_then(|d| d.with_nanosecond(0)).unwrap_or(later);
    let hour = if later.minute() >= 30 { hour + Duration::hours(1) } else { hour };
    hour.timestamp()
}

pub fn entity_error(kind: Option<Kind>, channel: Option<Id>, location: &str) -> Option<&'static str> {
    match kind {
        None => Some("event.err_type"),
        Some(_) if location.trim().is_empty() && channel.is_none() => Some("event.err_place"),
        _ => None,
    }
}

pub fn schedule_error(kind: Option<Kind>, start: i64, end: Option<i64>, now: i64) -> Option<&'static str> {
    if kind == Some(Kind::External) && end.is_none() {
        return Some("event.err_end_required");
    }
    if start < now {
        return Some("event.err_start_past");
    }
    match end {
        Some(e) if e < start => Some("event.err_end_before"),
        Some(e) if e < now => Some("event.err_end_past"),
        _ => None,
    }
}

pub fn start_floor(original: Option<i64>, start: i64, now: i64) -> i64 {
    if original == Some(start) { now.min(start) } else { now }
}

pub fn topic_error(name: &str) -> Option<&'static str> {
    name.trim().is_empty().then_some("event.err_topic")
}

fn utc(at: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(at, 0).single().unwrap_or_default()
}

fn rrule_weekday(js_day: u32) -> u32 {
    (js_day + 6) % 7
}

fn shifted(at: i64, base: [u32; 5], ahead: [u32; 5], behind: [u32; 5]) -> [u32; 5] {
    let l = rrule_weekday(local(at).weekday().num_days_from_sunday()) as i32;
    let u = rrule_weekday(utc(at).weekday().num_days_from_sunday()) as i32;
    if u - l > 0 {
        ahead
    } else if u - l < 0 {
        behind
    } else {
        base
    }
}

pub fn recurrence_rule(recur: Recur, start: i64) -> Option<Value> {
    let d = utc(start);
    let wd = rrule_weekday(d.weekday().num_days_from_sunday());
    let (frequency, interval) = match recur {
        Recur::None => return None,
        Recur::Weekly => (2, 1),
        Recur::Biweekly => (2, 2),
        Recur::Monthly => (1, 1),
        Recur::Yearly => (0, 1),
        Recur::Daily | Recur::Weekdays => (3, 1),
    };
    let mut v = json!({
        "start": d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        "frequency": frequency,
        "interval": interval,
        "by_weekday": null,
        "by_month": null,
        "by_month_day": null,
        "by_year_day": null,
        "count": null,
    });
    match recur {
        Recur::Weekly | Recur::Biweekly => v["by_weekday"] = json!([wd]),
        Recur::Monthly => v["by_n_weekday"] = json!([{ "n": d.day().div_ceil(7), "day": wd }]),
        Recur::Yearly => {
            v["by_month"] = json!([d.month()]);
            v["by_month_day"] = json!([d.day()]);
        }
        Recur::Weekdays => v["by_weekday"] = json!(shifted(start, [0, 1, 2, 3, 4], [1, 2, 3, 4, 5], [6, 0, 1, 2, 3])),
        Recur::None | Recur::Daily => {}
    }
    Some(v)
}

pub fn recur_options(start: i64) -> Vec<(Recur, SharedString)> {
    let d = local(start);
    let weekday = phoenix_i18n::t!(&format!("weekday.{}", d.weekday().num_days_from_monday())).to_string();
    let nth = d.day().div_ceil(7);
    let month = phoenix_i18n::t!(&format!("month_short.{}", d.month()));
    let date = if phoenix_i18n::locale() == "en" { format!("{month} {:02}", d.day()) } else { format!("{:02} {month}", d.day()) };
    let mut v = vec![
        (Recur::None, phoenix_i18n::t!("event.recur.none")),
        (Recur::Weekly, phoenix_i18n::t!("event.recur.weekly", weekday = weekday)),
        (Recur::Biweekly, phoenix_i18n::t!("event.recur.biweekly", weekday = weekday)),
        (Recur::Monthly, phoenix_i18n::t!(&format!("event.recur.monthly_{}", nth.min(5)), weekday = weekday)),
        (Recur::Yearly, phoenix_i18n::t!("event.recur.yearly", date = date)),
        (Recur::Daily, phoenix_i18n::t!("event.recur.daily")),
    ];
    if !matches!(d.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun) {
        v.push((Recur::Weekdays, phoenix_i18n::t!("event.recur.weekdays")));
    }
    v
}

pub fn is_locked<H: EventHost>(app: &H, id: Id) -> bool {
    app.channel_locked(id)
}

fn channel_icon(kind: Kind, locked: bool) -> &'static str {
    match (kind, locked) {
        (Kind::Stage, false) => "stage",
        (Kind::Stage, true) => "stage-lock",
        (_, false) => "speaker",
        (_, true) => "voice-lock",
    }
}

pub fn event_link(code: &str, event: Option<Id>) -> String {
    match event {
        Some(e) => format!("https://discord.gg/{code}?event={}", e.0),
        None => format!("https://discord.gg/{code}"),
    }
}

pub fn default_text_channel<H: EventHost>(app: &H, guild: Id) -> Option<Id> {
    app.guild_channels(guild).into_iter().flatten().filter_map(|id| app.channel(*id)).find(|c| c.kind == ChannelKind::Text).map(|c| c.id)
}

pub fn voice_channels<H: EventHost>(app: &H, guild: Id, kind: ChannelKind) -> Vec<(Id, SharedString)> {
    app.guild_channels(guild)
        .into_iter()
        .flatten()
        .filter_map(|id| app.channel(*id))
        .filter(|c| c.kind == kind)
        .map(|c| (c.id, c.name.clone()))
        .collect()
}

pub fn kind_channel(kind: Kind) -> Option<ChannelKind> {
    match kind {
        Kind::Voice => Some(ChannelKind::Voice),
        Kind::Stage => Some(ChannelKind::Stage),
        Kind::External => None,
    }
}

pub fn set_state(f: impl FnOnce(&mut State)) {
    slot::with(f);
}


fn heading(title: SharedString, sub: SharedString) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(z(4.))
        .child(text(title, 24., 32., idx::TEXT_STRONG).font_weight(FontWeight::SEMIBOLD))
        .child(text(sub, 14., 18., idx::TEXT_SUBTLE))
}

pub fn value(i: &Option<Entity<InputState>>, max: usize, cx: &gpui::App) -> String {
    i.as_ref().map(|i| i.read(cx).value().chars().take(max).collect()).unwrap_or_default()
}

pub fn prepare<H: EventHost>(s: &mut State, window: &mut Window, cx: &mut Context<H>) {
    let original = s.edit.as_ref().map(|e| &e.original);
    if s.location.is_none() {
        let v = original.map(|o| o.location.clone()).unwrap_or_default();
        s.location = Some(cx.new(|cx| InputState::new(window, cx).placeholder(phoenix_i18n::t!("event.location_ph")).default_value(v)));
    }
    if s.topic.is_none() {
        let v = original.map(|o| o.name.clone()).unwrap_or_default();
        s.topic = Some(cx.new(|cx| InputState::new(window, cx).placeholder(phoenix_i18n::t!("event.topic_ph")).default_value(v)));
    }
    if s.description.is_none() {
        let v = original.map(|o| o.description.clone()).unwrap_or_default();
        s.description = Some(cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 10).default_value(v)));
    }
}

fn steps<H: EventHost>(s: &State, valid: [bool; 3], cx: &mut Context<H>) -> AnyElement {
    let labels = [phoenix_i18n::t!("event.step_location"), phoenix_i18n::t!("event.step_info"), phoenix_i18n::t!("event.step_review")];
    let step = s.step;
    let reachable = valid.iter().take(step + 1).all(|v| *v);
    let mut row = div().w_full().flex().flex_row().gap(z(8.));
    for (n, label) in labels.into_iter().enumerate() {
        let on = n == step;
        let spoken = label.clone();
        row = row.child(
            div()
                .id(("event-step", n))
                .flex_1()
                .flex()
                .flex_col()
                .items_start()
                .when(n < step || (n > step && reachable), |d| d.cursor_pointer())
                .a11y_selected(gpui::Role::Tab, on, || spoken.clone())
                .on_click(cx.listener(move |a, _, _, cx| {
                    if n < step {
                        set_state(|s| {
                            s.step -= 1;
                            s.open = None;
                        });
                    } else if n > step {
                        a.event_next(cx);
                    }
                    cx.notify();
                }))
                .child(div().w_full().h(z(4.)).mb(z(8.)).rounded(z(4.)).bg(c(tok(if on { idx::TEXT_BRAND } else { idx::TEXT_MUTED }))))
                .child(text(label, 12., 16., if on { idx::TEXT_BRAND } else { idx::TEXT_MUTED })),
        );
    }
    row.into_any_element()
}

type KindOption = (Kind, &'static str, SharedString, SharedString, bool);

fn radio_option<H: EventHost>(id: usize, on: bool, opt: KindOption, cx: &mut Context<H>) -> AnyElement {
    let (kind, icon, name, desc, disabled) = opt;
    let spoken = name.clone();
    div()
        .id(("event-kind", id))
        .relative()
        .pl(z(56.))
        .rounded(z(8.))
        .when(disabled, |d| d.opacity(0.5))
        .when(!disabled, |d| {
            d.cursor_pointer().a11y_toggle(gpui::Role::RadioButton, on, || spoken.clone()).on_click(cx.listener(move |a, _, _, cx| {
                a.set_event_kind(kind, cx);
            }))
        })
        .child(div().absolute().top_0().left_0().child(radio_indicator(on)))
        .child(div().absolute().top_0().left(z(32.)).child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(20.)).text_color(c(tok(idx::TEXT_DEFAULT)))))
        .child(text(name, 16., 20., idx::TEXT_DEFAULT))
        .child(text(desc, 14., 18., idx::TEXT_SUBTLE).mt(z(4.)).ml(z(-24.)))
        .into_any_element()
}

fn dropdown<H: EventHost>(options: Vec<(SharedString, i64, bool)>, pick: Rc<dyn Fn(i64)>, cx: &mut Context<H>) -> AnyElement {
    thread_local! {
        static SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
    }
    let scroll = SCROLL.with(|h| h.clone());
    div().relative().child(H::event_time_list(options, &scroll, pick, cx)).into_any_element()
}

fn toggle<H: EventHost>(which: Open) -> impl Fn(&mut H, &gpui::ClickEvent, &mut Window, &mut Context<H>) + 'static {
    move |_, _, _, cx| {
        set_state(|s| {
            s.open = if s.open == Some(which) { None } else { Some(which) };
            s.month = None;
        });
        cx.notify();
    }
}

fn location_step<H: EventHost>(app: &H, s: &State, cx: &mut Context<H>) -> AnyElement {
    let perms = app.backend().guild_permissions(s.guild);
    let can = has_perm(perms, CREATE_EVENTS) || has_perm(perms, MANAGE_EVENTS);
    let can_manage_channels = has_perm(perms, MANAGE_CHANNELS);
    let community = app.guilds().iter().find(|g| g.id == s.guild).is_some_and(|g| g.community);
    let voices = voice_channels(app, s.guild, ChannelKind::Voice);
    let stages = voice_channels(app, s.guild, ChannelKind::Stage);
    let show_stage_upsell = community && s.kind == Some(Kind::Voice) && stages.is_empty() && can_manage_channels && !s.stage_upsell_dismissed;
    let show_age_notice = s.kind == Some(Kind::Stage);
    let missing = |list: &Vec<(Id, SharedString)>| if can && list.is_empty() { phoenix_i18n::t!("event.no_channels") } else { phoenix_i18n::t!("event.no_permission") };
    let mut options: Vec<KindOption> = Vec::new();
    if community {
        let off = !can || stages.is_empty();
        options.push((Kind::Stage, "stage", phoenix_i18n::t!("event.kind_stage"), if off { missing(&stages) } else { phoenix_i18n::t!("event.kind_stage_desc") }, off));
    }
    let off = !can || voices.is_empty();
    options.push((Kind::Voice, "speaker", phoenix_i18n::t!("event.kind_voice"), if off { missing(&voices) } else { phoenix_i18n::t!("event.kind_voice_desc") }, off));
    options.push((Kind::External, "event/location", phoenix_i18n::t!("event.kind_external"), if can { phoenix_i18n::t!("event.kind_external_desc") } else { phoenix_i18n::t!("event.no_permission") }, !can));
    let mut group = div().pt(z(8.)).pb(z(4.)).flex().flex_col().gap(z(16.));
    for (n, opt) in options.into_iter().enumerate() {
        group = group.child(radio_option(n, s.kind == Some(opt.0), opt, cx));
    }
    let mut col = div().mt(z(24.)).flex().flex_col().gap(z(16.)).child(heading(phoenix_i18n::t!("event.where_title"), phoenix_i18n::t!("event.where_sub"))).child(group);
    match s.kind {
        Some(Kind::External) => {
            col = col.child(div().flex().flex_col().child(field_label(phoenix_i18n::t!("event.location_label"), true)).children(s.location.as_ref().map(|i| crate::card::input_box_named(i, Some(phoenix_i18n::t!("event.location_label"))))));
        }
        Some(k) => {
            let list = if k == Kind::Stage { stages } else { voices };
            let label = if k == Kind::Stage { phoenix_i18n::t!("event.stage_channel") } else { phoenix_i18n::t!("event.select_channel") };
            let current = s.channel.and_then(|id| list.iter().find(|(c, _)| *c == id)).map(|(id, n)| (*id, n.clone()));
            let locked = current.as_ref().is_some_and(|(id, _)| is_locked(app, *id));
            let open = s.open == Some(Open::Channel);
            let opts = list.iter().map(|(id, n)| (channel_icon(k, is_locked(app, *id)), n.clone(), id.0 as i64, Some(*id) == s.channel)).collect();
            col = col.child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .child(field_label(label.clone(), true))
                    .child(
                        channel_field(label, current.map(|(_, n)| (channel_icon(k, locked), n)))
                            .when(open, |d| d.border_color(c(tok(idx::INPUT_BORDER_ACTIVE))))
                            .on_click(cx.listener(toggle(Open::Channel))),
                    )
                    .when(open, |d| {
                        d.child(channel_list(
                            opts,
                            Rc::new(|v| {
                                set_state(|s| {
                                    s.channel = Some(Id(v as u64));
                                    s.open = None;
                                })
                            }),
                            cx,
                        ))
                    })
                    .when(locked, |d| d.child(text(phoenix_i18n::t!("event.private_hint"), 14., 18., idx::TEXT_SUBTLE).mt(z(8.)))),
            );
        }
        None => {}
    }
    if show_stage_upsell {
        col = col.child(stage_callout(cx));
    }
    if show_age_notice {
        col = col.child(age_notice());
    }
    col.into_any_element()
}

fn stage_callout<H: EventHost>(cx: &mut Context<H>) -> AnyElement {
    let chips = [
        phoenix_i18n::t!("event.stage_upsell_qa"),
        phoenix_i18n::t!("event.stage_upsell_ama"),
        phoenix_i18n::t!("event.stage_upsell_panel"),
        phoenix_i18n::t!("event.stage_upsell_discussion"),
    ];
    let mut row = div().mt(z(8.)).flex().flex_wrap().items_center().gap(z(6.)).child(text(phoenix_i18n::t!("event.stage_upsell_good_for"), 12., 16., idx::TEXT_DEFAULT));
    for chip in chips {
        row = row.child(
            div()
                .px(z(6.))
                .py(z(2.))
                .rounded(z(4.))
                .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                .text_size(z(12.))
                .line_height(z(16.))
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(chip),
        );
    }
    div()
        .p(z(16.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
        .flex()
        .flex_col()
        .child(text(phoenix_i18n::t!("event.stage_upsell_title"), 14., 18., idx::TEXT_STRONG).font_weight(FontWeight::SEMIBOLD))
        .child(text(phoenix_i18n::t!("event.stage_upsell_body"), 12., 16., idx::TEXT_DEFAULT).mt(z(4.)))
        .child(row)
        .child(
            div()
                .mt(z(12.))
                .flex()
                .items_center()
                .gap(z(12.))
                .child(
                    button("event-stage-upsell-create", phoenix_i18n::t!("event.stage_upsell_create"), BtnKind::Secondary)
                        .h(z(32.))
                        .text_size(z(14.))
                        .on_click(cx.listener(|a, _, _, cx| {
                            a.set_event_kind(Kind::Stage, cx);
                        })),
                )
                .child(
                    div()
                        .id("event-stage-upsell-dismiss")
                        .cursor_pointer()
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(tok(idx::TEXT_SUBTLE)))
                        .hover(|d| d.text_color(c(tok(idx::TEXT_DEFAULT))))
                        .a11y_button(|| phoenix_i18n::t!("event.stage_upsell_dismiss"))
                        .on_click(cx.listener(|_, _, _, cx| {
                            set_state(|s| s.stage_upsell_dismissed = true);
                            cx.notify();
                        }))
                        .child(phoenix_i18n::t!("event.stage_upsell_dismiss")),
                ),
        )
        .into_any_element()
}

fn age_notice() -> AnyElement {
    div()
        .p(z(12.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
        .flex()
        .items_start()
        .gap(z(8.))
        .child(gpui::svg().path(phoenix_theme::icons::path("warning")).size(z(18.)).flex_none().mt(z(1.)).text_color(c(tok(idx::TEXT_FEEDBACK_WARNING))))
        .child(text(phoenix_i18n::t!("event.age_notice"), 14., 18., idx::TEXT_DEFAULT).flex_1())
        .into_any_element()
}

fn channel_field(label: SharedString, current: Option<(&'static str, SharedString)>) -> gpui::Stateful<gpui::Div> {
    let (icon, name) = match current {
        Some((i, n)) => (Some(i), n),
        None => (None, SharedString::default()),
    };
    let spoken = name.clone();
    select_field("event-channel", label.clone(), SharedString::default()).a11y_combo(|| phoenix_ui_kit::a11y::titled(&label, &spoken), || spoken.clone()).child(
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(z(12.))
            .right(z(40.))
            .flex()
            .items_center()
            .gap(z(8.))
            .when_some(icon, |d, i| d.child(gpui::svg().path(phoenix_theme::icons::path(i)).size(z(24.)).flex_none().text_color(c(tok(idx::TEXT_STRONG)))))
            .child(div().min_w_0().truncate().text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_STRONG))).child(name)),
    )
    .relative()
}

fn channel_list<H: EventHost>(options: Vec<(&'static str, SharedString, i64, bool)>, pick: Rc<dyn Fn(i64)>, cx: &mut Context<H>) -> AnyElement {
    let mut col = div()
        .id("event-channel-list")
        .absolute()
        .top(z(8.))
        .left_0()
        .right_0()
        .max_h(z(220.))
        .overflow_y_scroll()
        .p(z(4.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)))
        .flex()
        .flex_col();
    for (n, (icon, name, v, sel)) in options.into_iter().enumerate() {
        let pick = pick.clone();
        let spoken = name.clone();
        col = col.child(
            div()
                .id(("event-channel-opt", n))
                .h(z(40.))
                .px(z(8.))
                .rounded(z(4.))
                .flex()
                .items_center()
                .gap(z(8.))
                .cursor_pointer()
                .text_size(z(16.))
                .text_color(c(tok(if sel { idx::TEXT_STRONG } else { idx::TEXT_DEFAULT })))
                .when(sel, |d| d.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
                .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
                .a11y_selected(gpui::Role::ListBoxOption, sel, || spoken.clone())
                .on_click(cx.listener(move |_, _, _, cx| {
                    pick(v);
                    cx.notify();
                }))
                .child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(24.)).flex_none().text_color(c(tok(if sel { idx::TEXT_STRONG } else { idx::TEXT_DEFAULT }))))
                .child(div().min_w_0().truncate().child(name)),
        );
    }
    div().relative().child(gpui::deferred(col).with_priority(30)).into_any_element()
}

fn pick_cover<H: EventHost>(cx: &mut Context<H>) {
    crate::file_pick::pick(&crate::file_pick::IMAGES, cx, |_, path, _| set_state(|s| s.crop = Some(CoverCrop::new(path))));
}

fn cover_crop_modal<H: EventHost>(crop: &CoverCrop, cx: &mut Context<H>) -> AnyElement {
    let pct = (crop.zoom * 100.0).round() as u32;
    let zoom = crop.zoom;
    let ox = crop.offset_x;
    let oy = crop.offset_y;
    let path = crop.path.clone();
    let close = close_action(cx);
    let viewport_w = 440.0_f32;
    let viewport_h = viewport_w * COVER_ASPECT_H / COVER_ASPECT_W;
    let shift_x = -ox * viewport_w * (zoom - 1.0) * 0.5;
    let shift_y = -oy * viewport_h * (zoom - 1.0) * 0.5;
    let el = div()
        .relative()
        .w(z(482.))
        .rounded(z(12.))
        .bg(c(tok(idx::MODAL_BACKGROUND)))
        .border_1()
        .border_color(c(tok(idx::BORDER_NORMAL)))
        .flex()
        .flex_col()
        .child(
            div()
                .p(z(16.))
                .flex()
                .flex_col()
                .gap(z(16.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(text(phoenix_i18n::t!("event.crop_title"), 20., 26., idx::TEXT_STRONG).font_weight(FontWeight::SEMIBOLD))
                        .child(
                            div()
                                .id("event-crop-close")
                                .cursor_pointer()
                                .a11y_button(|| phoenix_i18n::t!("common.close"))
                                .on_click(cx.listener(|_, _, _, cx| {
                                    set_state(|s| s.crop = None);
                                    cx.notify();
                                }))
                                .child(gpui::svg().path(phoenix_theme::icons::path("close-small")).size(z(24.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .w(z(viewport_w))
                        .h(z(viewport_h))
                        .rounded(z(8.))
                        .overflow_hidden()
                        .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
                        .border_2()
                        .border_color(c(tok(idx::TEXT_BRAND)))
                        .child(
                            div()
                                .absolute()
                                .left(z(shift_x))
                                .top(z(shift_y))
                                .w(z(viewport_w * zoom))
                                .h(z(viewport_h * zoom))
                                .child(gpui::img(path).size_full().object_fit(gpui::ObjectFit::Cover)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(z(8.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(z(6.))
                                .child(button("event-crop-left", "←", BtnKind::Secondary).h(z(28.)).on_click(cx.listener(|_, _, _, cx| {
                                    set_state(|s| {
                                        if let Some(c) = &mut s.crop {
                                            c.offset_x = (c.offset_x - 0.2).clamp(-1.0, 1.0);
                                        }
                                    });
                                    cx.notify();
                                })))
                                .child(button("event-crop-right", "→", BtnKind::Secondary).h(z(28.)).on_click(cx.listener(|_, _, _, cx| {
                                    set_state(|s| {
                                        if let Some(c) = &mut s.crop {
                                            c.offset_x = (c.offset_x + 0.2).clamp(-1.0, 1.0);
                                        }
                                    });
                                    cx.notify();
                                })))
                                .child(button("event-crop-up", "↑", BtnKind::Secondary).h(z(28.)).on_click(cx.listener(|_, _, _, cx| {
                                    set_state(|s| {
                                        if let Some(c) = &mut s.crop {
                                            c.offset_y = (c.offset_y - 0.2).clamp(-1.0, 1.0);
                                        }
                                    });
                                    cx.notify();
                                })))
                                .child(button("event-crop-down", "↓", BtnKind::Secondary).h(z(28.)).on_click(cx.listener(|_, _, _, cx| {
                                    set_state(|s| {
                                        if let Some(c) = &mut s.crop {
                                            c.offset_y = (c.offset_y + 0.2).clamp(-1.0, 1.0);
                                        }
                                    });
                                    cx.notify();
                                }))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(z(6.))
                                .child(button("event-crop-zout", "-", BtnKind::Secondary).h(z(28.)).on_click(cx.listener(|_, _, _, cx| {
                                    set_state(|s| {
                                        if let Some(c) = &mut s.crop {
                                            c.zoom = (c.zoom - 0.1).clamp(1.0, 2.0);
                                        }
                                    });
                                    cx.notify();
                                })))
                                .child(text(format!("{pct}%"), 12., 16., idx::TEXT_DEFAULT).min_w(z(38.)).text_center())
                                .child(button("event-crop-zin", "+", BtnKind::Secondary).h(z(28.)).on_click(cx.listener(|_, _, _, cx| {
                                    set_state(|s| {
                                        if let Some(c) = &mut s.crop {
                                            c.zoom = (c.zoom + 0.1).clamp(1.0, 2.0);
                                        }
                                    });
                                    cx.notify();
                                }))),
                        ),
                ),
        )
        .child(
            div()
                .px(z(24.))
                .py(z(16.))
                .rounded_b(z(12.))
                .bg(c(tok(idx::MODAL_FOOTER_BACKGROUND)))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .id("event-crop-reset")
                        .cursor_pointer()
                        .text_size(z(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .hover(|d| d.underline())
                        .a11y_button(|| phoenix_i18n::t!("admin.reset"))
                        .on_click(cx.listener(|_, _, _, cx| {
                            set_state(|s| {
                                if let Some(c) = &mut s.crop {
                                    c.zoom = 1.0;
                                    c.offset_x = 0.0;
                                    c.offset_y = 0.0;
                                }
                            });
                            cx.notify();
                        }))
                        .child(phoenix_i18n::t!("event.crop_reset")),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(z(8.))
                        .child(button("event-crop-cancel", phoenix_i18n::t!("common.cancel"), BtnKind::Secondary).on_click(cx.listener(|_, _, _, cx| {
                            set_state(|s| s.crop = None);
                            cx.notify();
                        })))
                        .child(button("event-crop-apply", phoenix_i18n::t!("event.crop_apply"), BtnKind::Primary).on_click(cx.listener(|_, _, _, cx| {
                            set_state(|s| {
                                if let Some(c) = s.crop.take() {
                                    s.cover_bytes = crop_cover_png(&c.path, c.zoom, c.offset_x, c.offset_y);
                                    s.cover = Some(c.path);
                                }
                            });
                            cx.notify();
                        }))),
                ),
        );
    phoenix_ui_kit::modal::frame("event-crop-backdrop", close, el)
}

fn cover_field<H: EventHost>(s: &State, cx: &mut Context<H>) -> AnyElement {
    let Some(path) = s.cover.clone() else {
        return div()
            .flex()
            .child(button("event-cover", phoenix_i18n::t!("event.cover_upload"), BtnKind::Primary).h(z(32.)).text_size(z(14.)).on_click(cx.listener(|_, _, _, cx| pick_cover(cx))))
            .into_any_element();
    };
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .id("event-cover-preview")
                .group("event-cover")
                .relative()
                .w_full()
                .h(z(138.))
                .mb(z(8.))
                .cursor_pointer()
                .a11y_button(|| phoenix_i18n::t!("a11y.event_cover"))
                .on_click(cx.listener(|_, _, _, cx| pick_cover(cx)))
                .child(div().size_full().rounded(z(8.)).overflow_hidden().child(gpui::img(path).size_full().object_fit(gpui::ObjectFit::Cover)))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(z(8.))
                        .bg(gpui::hsla(0., 0., 0., 0.6))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(z(12.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui::white())
                        .opacity(0.)
                        .group_hover("event-cover", |d| d.opacity(1.))
                        .child(phoenix_i18n::t!("event.cover_change")),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .size(z(28.))
                        .rounded_full()
                        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(gpui::img(SharedString::from(COVER_EDIT_ICON)).size(z(18.))),
                ),
        )
        .child(
            div().flex().child(
                button("event-cover-remove", phoenix_i18n::t!("event.cover_remove"), BtnKind::Primary).h(z(32.)).text_size(z(14.)).on_click(cx.listener(|_, _, _, cx| {
                    set_state(|s| {
                        s.cover = None;
                        s.cover_bytes = None;
                    });
                    cx.notify();
                })),
            ),
        )
        .into_any_element()
}

fn pick_date(which: Open) -> Rc<dyn Fn(CalPick)> {
    Rc::new(move |pk| {
        set_state(|s| match pk {
            CalPick::Day(d) => {
                let cur = if which == Open::EndDate { s.end.unwrap_or(s.start) } else { s.start };
                let t = local(cur).time();
                let at = Local.from_local_datetime(&d.and_time(t)).earliest().map(|x| x.timestamp()).unwrap_or(cur);
                if which == Open::EndDate {
                    s.end = Some(at);
                } else {
                    s.set_start(at);
                }
                s.open = None;
                s.month = None;
            }
            CalPick::Month(m) => s.month = Some(m),
        })
    })
}

impl State {
    pub fn schedule_issue(&self, now: i64) -> Option<&'static str> {
        let original = self.edit.as_ref().map(|e| e.original.start);
        schedule_error(self.kind, self.start, self.end, start_floor(original, self.start, now))
    }

    fn set_start(&mut self, at: i64) {
        self.start = at;
        if let Some(e) = self.end
            && e < at
        {
            self.end = Some(at + 3600);
        }
    }
}

fn date_time<H: EventHost>(s: &State, now: i64, end: bool, cx: &mut Context<H>) -> AnyElement {
    let (date_open, time_open) = if end { (Open::EndDate, Open::EndTime) } else { (Open::StartDate, Open::StartTime) };
    let at = if end { s.end.unwrap_or(s.start) } else { s.start };
    let cur = local(at);
    let today = local(now).date_naive();
    let (first, last) = if end { (local(s.start).date_naive(), today + Duration::days(366)) } else { (today, today + Duration::days(365)) };
    let last = if s.recur != Recur::None { last + Duration::days(4 * 365 + 1) } else { last };
    let shown = if end { s.end.is_some() } else { true };
    let date_label = if end { phoenix_i18n::t!("event.end_date") } else { phoenix_i18n::t!("event.start_date") };
    let time_label = if end { phoenix_i18n::t!("event.end_time") } else { phoenix_i18n::t!("event.start_time") };
    let time_value: SharedString = if shown && (s.edit.is_some() || slots(cur.date_naive()).contains(&at)) { phoenix_i18n::clock(cur).into() } else { SharedString::default() };
    let date_value: SharedString = if shown { phoenix_i18n::medium_date(cur.date_naive()).into() } else { SharedString::default() };
    let opts = slots(cur.date_naive()).into_iter().map(|t| (SharedString::from(phoenix_i18n::clock(local(t))), t, t == at)).collect();
    let date = div()
        .flex_1()
        .w_0()
        .mr(z(8.))
        .relative()
        .flex()
        .flex_col()
        .child(field_label(date_label, true))
        .child(H::event_date_field(if end { "event-end-date" } else { "event-start-date" }, date_value).when(s.open == Some(date_open), |d| d.border_color(c(tok(idx::INPUT_BORDER_ACTIVE)))).on_click(cx.listener(toggle(date_open))))
        .when(s.open == Some(date_open), |d| {
            d.child(div().relative().child(H::event_calendar(cur.date_naive(), s.month, first, Some(last), now, pick_date(date_open), cx)))
        });
    let time = div()
        .flex_1()
        .w_0()
        .ml(z(8.))
        .relative()
        .flex()
        .flex_col()
        .child(field_label(time_label.clone(), true))
        .child(select_field(if end { "event-end-time" } else { "event-start-time" }, time_label.clone(), time_value).when(s.open == Some(time_open), |d| d.border_color(c(tok(idx::INPUT_BORDER_ACTIVE)))).on_click(cx.listener(toggle(time_open))))
        .when(s.open == Some(time_open), |d| {
            d.child(dropdown(
                opts,
                Rc::new(move |t| {
                    set_state(|s| {
                        if end {
                            s.end = Some(t);
                        } else {
                            s.set_start(t);
                        }
                        s.open = None;
                    })
                }),
                cx,
            ))
        });
    div().relative().flex().flex_row().mb(z(16.)).child(date).child(time).into_any_element()
}

fn info_step<H: EventHost>(s: &State, cx: &mut Context<H>) -> AnyElement {
    let now = Local::now().timestamp();
    let sched_err = s.schedule_issue(now);
    let recur = recur_options(s.start);
    let recur_label = recur.iter().find(|(r, _)| *r == s.recur).map(|(_, l)| l.clone()).unwrap_or_default();
    let recur_open = s.open == Some(Open::Recur);
    let recur_opts = recur.iter().enumerate().map(|(n, (r, l))| (l.clone(), n as i64, *r == s.recur)).collect();
    let kinds: Vec<Recur> = recur.iter().map(|(r, _)| *r).collect();
    let schedule = div()
        .mt(z(24.))
        .w_full()
        .flex()
        .flex_col()
        .child(date_time(s, now, false, cx))
        .when(s.kind == Some(Kind::External), |d| d.child(date_time(s, now, true, cx)))
        .child(
            div()
                .relative()
                .flex()
                .flex_col()
                .child(field_label(phoenix_i18n::t!("event.frequency"), true))
                .child(select_field("event-recur", phoenix_i18n::t!("event.frequency"), recur_label).when(recur_open, |d| d.border_color(c(tok(idx::INPUT_BORDER_ACTIVE)))).on_click(cx.listener(toggle(Open::Recur))))
                .when(recur_open, |d| {
                    d.child(dropdown(
                        recur_opts,
                        Rc::new(move |n| {
                            let r = kinds.get(n as usize).copied().unwrap_or(Recur::None);
                            set_state(|s| {
                                s.recur = r;
                                s.open = None;
                            })
                        }),
                        cx,
                    ))
                }),
        );
    let cover = div()
        .flex()
        .flex_col()
        .gap(z(4.))
        .child(text(phoenix_i18n::t!("event.cover"), 16., 20., idx::TEXT_STRONG).font_weight(FontWeight::MEDIUM))
        .child(text(phoenix_i18n::t!("event.cover_hint"), 14., 18., idx::TEXT_SUBTLE))
        .child(cover_field(s, cx));
    let form = div()
        .flex()
        .flex_col()
        .gap(z(16.))
        .child(div().flex().flex_col().child(field_label(phoenix_i18n::t!("event.topic"), true)).children(s.topic.as_ref().map(|i| crate::card::input_box_named(i, Some(phoenix_i18n::t!("event.topic"))))))
        .child(schedule)
        .when_some(sched_err, |d, e| d.child(text(phoenix_i18n::t!(e), 12., 16., idx::TEXT_FEEDBACK_CRITICAL).mb(z(8.))))
        .child(
            div()
                .flex()
                .flex_col()
                .child(field_label(phoenix_i18n::t!("event.description"), false))
                .children(s.description.as_ref().map(|a| {
                    let empty = a.read(cx).value().is_empty();
                    div()
                        .relative()
                        .min_h(z(44.))
                        .px(z(10.))
                        .py(z(12.))
                        .rounded(z(8.))
                        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
                        .border_1()
                        .border_color(c(tok(idx::INPUT_BORDER_DEFAULT)))
                        .text_size(z(16.))
                        .when(empty, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top(z(12.))
                                    .left(z(10.))
                                    .right(z(10.))
                                    .text_size(z(16.))
                                    .line_height(z(20.))
                                    .text_color(c(tok(idx::INPUT_PLACEHOLDER_TEXT_DEFAULT)))
                                    .child(phoenix_i18n::t!("event.description_ph")),
                            )
                        })
                        .child(Textarea::new(a).appearance(false).bordered(false).aria_label(phoenix_i18n::t!("a11y.event_description")))
                })),
        )
        .child(cover);
    div()
        .flex()
        .flex_col()
        .child(div().my(z(16.)).child(heading(phoenix_i18n::t!("event.info_title"), phoenix_i18n::t!("event.info_sub"))))
        .child(form)
        .into_any_element()
}

fn review_step<H: EventHost>(app: &H, s: &State, cx: &mut Context<H>) -> AnyElement {
    let name = value(&s.topic, TOPIC_MAX, cx);
    let description = s.description.as_ref().map(|a| a.read(cx).value().chars().take(DESCRIPTION_MAX).collect::<String>()).unwrap_or_default();
    let location = (s.kind == Some(Kind::External)).then(|| value(&s.location, LOCATION_MAX, cx));
    let kept = s.edit.as_ref().map(|e| &e.event);
    let ev = GuildEvent {
        id: kept.map_or(Id(0), |e| e.id),
        image: kept.filter(|_| s.cover.is_none()).and_then(|e| e.image.clone()),
        user_count: kept.map_or(0, |e| e.user_count),
        name,
        description,
        start: s.start,
        end: s.end,
        status: 1,
        channel: if s.kind == Some(Kind::External) { None } else { s.channel },
        location,
        creator: kept.map_or(Some(app.me().id), |e| e.creator),
        ..Default::default()
    };
    let card = app.event_card(s.guild, &ev).rounded(z(8.)).bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))).border_color(c(tok(idx::BORDER_SUBTLE)));
    div()
        .pt(z(24.))
        .flex()
        .flex_col()
        .child(card)
        .child(
            div()
                .pt(z(24.))
                .flex()
                .flex_col()
                .items_center()
                .child(text(phoenix_i18n::t!("event.preview_title"), 24., 32., idx::TEXT_STRONG).font_weight(FontWeight::SEMIBOLD))
                .child(text(phoenix_i18n::t!("event.preview_auto"), 16., 20., idx::TEXT_SUBTLE).mt(z(8.)).mb(z(16.)).text_center())
                .when_some(s.error.clone(), |d, e| d.child(text(e, 12., 16., idx::TEXT_FEEDBACK_CRITICAL).mt(z(8.)).mb(z(16.)).text_center())),
        )
        .into_any_element()
}

pub fn validity(s: &State, cx: &gpui::App) -> [bool; 3] {
    let now = Local::now().timestamp();
    let location = value(&s.location, LOCATION_MAX, cx);
    let loc = if s.kind == Some(Kind::External) { location } else { String::new() };
    let channel = if s.kind == Some(Kind::External) { None } else { s.channel };
    [
        entity_error(s.kind, channel, &loc).is_none(),
        s.schedule_issue(now).is_none() && topic_error(&value(&s.topic, TOPIC_MAX, cx)).is_none(),
        true,
    ]
}

fn success_slide<H: EventHost>(s: &State, cx: &mut Context<H>) -> AnyElement {
    let link = s.link.clone();
    let copy = link.clone();
    div()
        .relative()
        .w(z(440.))
        .p(z(8.))
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .id("event-success-close")
                .absolute()
                .top(z(4.))
                .right(z(4.))
                .cursor_pointer()
                .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                .hover(|d| d.text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER))))
                .a11y_button(|| phoenix_i18n::t!("common.close"))
                .on_click(cx.listener(|a, _, _, cx| a.close_modal(cx)))
                .child(gpui::svg().path(phoenix_theme::icons::path("close-small")).size(z(24.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))),
        )
        .child(
            div()
                .size(z(64.))
                .rounded_full()
                .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
                .flex()
                .items_center()
                .justify_center()
                .child(gpui::svg().path(phoenix_theme::icons::path("calendar")).size(z(30.)).text_color(c(tok(idx::TEXT_STRONG)))),
        )
        .child(text(phoenix_i18n::t!("event.success_title"), 24., 32., idx::TEXT_STRONG).font_weight(FontWeight::SEMIBOLD).mt(z(24.)).text_center())
        .child(text(phoenix_i18n::t!("event.success_body"), 16., 20., idx::TEXT_DEFAULT).mt(z(8.)).text_center())
        .child(
            div()
                .mt(z(24.))
                .w_full()
                .h(z(40.))
                .rounded(z(8.))
                .border_1()
                .border_color(c(tok(idx::INPUT_BORDER_DEFAULT)))
                .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
                .flex()
                .items_center()
                .child(div().flex_1().min_w_0().pl(z(10.)).mr(z(10.)).truncate().text_size(z(16.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(link.unwrap_or_default()))
                .child(
                    button("event-success-copy", phoenix_i18n::t!("common.copy"), BtnKind::Primary)
                        .h(z(32.))
                        .mr(z(4.))
                        .text_size(z(14.))
                        .when(copy.is_none(), |d| d.opacity(0.5).cursor_default())
                        .on_click(cx.listener(move |a, _, _, cx| {
                            if let Some(l) = &copy {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(l.to_string()));
                                a.parity_toast(phoenix_i18n::t!("gs.eng.copied"), cx);
                            }
                        })),
                ),
        )
        .child(text(phoenix_i18n::t!("invite.expires"), 12., 16., idx::TEXT_DEFAULT).mt(z(8.)).w_full())
        .into_any_element()
}

const CONFETTI: usize = 160;
pub const CONFETTI_COLORS: [u32; 8] = [0xFF73FA, 0xFFC0FF, 0xFFD836, 0xFF9A15, 0xA5F7DE, 0x51BC9D, 0xAEC7FF, 0x3E70DD];

pub fn confetti_size(n: usize) -> f32 {
    let mut seed = (n as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x517C_C1B7_2722_0A95;
    seed ^= seed << 13;
    seed ^= seed >> 7;
    seed ^= seed << 17;
    14. + ((seed % 10_000) as f32 / 10_000.) * 14.
}

pub fn confetti_at(n: usize, width: f32, frame: f32) -> (f32, f32) {
    let mut seed = (n as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut rnd = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % 10_000) as f32 / 10_000.
    };
    let right = n % 2 == 1;
    let ox = if right { width } else { 0. } - 100. + 200. * rnd();
    let oy = -100. + 200. * rnd();
    let speed_x = 20. + 40. * rnd();
    let mut vx = if right { speed_x } else { -speed_x } * 0.25;
    let mut vy = -(20. + 40. * rnd()) * 0.25;
    let (mut x, mut y) = (ox, oy);
    let mut f = 0.;
    while f < frame {
        vx *= 0.96;
        vy = vy * 0.96 + 0.25;
        x += vx;
        y += vy;
        f += 1.;
    }
    (x, y)
}

fn confetti(width: f32) -> AnyElement {
    use gpui::{Animation, AnimationExt};
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_0()
        .with_animation("event-confetti", Animation::new(std::time::Duration::from_millis(3000)), move |d, t| {
            let frame = t * 180.;
            let fade = if t > 0.8 { (1. - t) / 0.2 } else { 1. };
            d.children((0..CONFETTI).map(|n| {
                let (x, y) = confetti_at(n, width, frame);
                let size = confetti_size(n) * 0.5;
                div()
                    .absolute()
                    .left(z(x))
                    .top(z(y))
                    .w(z(size))
                    .h(z(if n % 2 == 0 { size } else { size * 0.55 }))
                    .when(n % 4 == 0, |d| d.rounded_full())
                    .bg(c(CONFETTI_COLORS[n % CONFETTI_COLORS.len()]))
                    .opacity(fade)
            }))
        })
        .into_any_element()
}

pub fn render<H: EventHost>(app: &H, s: &State, cx: &mut Context<H>) -> AnyElement {
    if let Some(crop) = &s.crop {
        return cover_crop_modal(crop, cx);
    }
    if s.done {
        let close = close_action(cx);
        let el = div()
            .relative()
            .w(z(482.))
            .rounded(z(12.))
            .bg(c(tok(idx::MODAL_BACKGROUND)))
            .border_1()
            .border_color(c(tok(idx::BORDER_NORMAL)))
            .child(div().p(z(16.)).child(success_slide(s, cx)))
            .when(!phoenix_base::prefs::reduced_motion(), |d| d.child(confetti(482.)));
        return phoenix_ui_kit::modal::frame("event-backdrop", close, el);
    }
    let valid = validity(s, cx);
    let ok = valid.iter().take(s.step + 1).all(|v| *v);
    let slide = match s.step {
        0 => location_step(app, s, cx),
        1 => info_step(s, cx),
        _ => review_step(app, s, cx),
    };
    let content = div().id("event-content").p(z(16.)).flex().flex_col().max_h(z(620.)).overflow_y_scroll().child(steps(s, valid, cx)).child(div().w(z(440.)).child(slide));
    let primary = if s.step == 2 && s.edit.is_some() { phoenix_i18n::t!("common.save") } else if s.step == 2 { phoenix_i18n::t!("menu.create_event") } else { phoenix_i18n::t!("event.next") };
    let saving = s.saving;
    let footer = div()
        .px(z(24.))
        .py(z(16.))
        .rounded_b(z(12.))
        .bg(c(tok(idx::MODAL_FOOTER_BACKGROUND)))
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .child(if s.step > 0 {
            div()
                .flex()
                .items_center()
                .py(z(3.))
                .px(z(11.))
                .child(
                    div()
                        .id("event-back")
                        .cursor_pointer()
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .hover(|d| d.underline())
                        .a11y_button(|| phoenix_i18n::t!("common.back"))
                        .on_click(cx.listener(|_, _, _, cx| {
                            set_state(|s| {
                                s.step = s.step.saturating_sub(1);
                                s.open = None;
                            });
                            cx.notify();
                        }))
                        .child(phoenix_i18n::t!("event.back")),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        })
        .child(
            div()
                .ml_auto()
                .flex()
                .items_center()
                .child(button("event-cancel", phoenix_i18n::t!("common.cancel"), BtnKind::Secondary).on_click(cx.listener(|a, _, _, cx| a.close_modal(cx))))
                .child(
                    button("event-next", primary, BtnKind::Primary)
                        .ml(z(8.))
                        .when(!ok || saving, |d| d.opacity(0.5).cursor_default())
                        .on_click(cx.listener(|a, _, _, cx| a.event_next(cx))),
                ),
        );
    let close = close_action(cx);
    let el = div()
        .relative()
        .w(z(482.))
        .rounded(z(12.))
        .bg(c(tok(idx::MODAL_BACKGROUND)))
        .border_1()
        .border_color(c(tok(idx::BORDER_NORMAL)))
        .flex()
        .flex_col()
        .child(content)
        .child(footer);
    phoenix_ui_kit::modal::frame("event-backdrop", close, el)
}


fn cover_data(s: &State) -> Option<String> {
    s.cover_bytes
        .as_deref()
        .map(|b| crate::file_pick::encode(b, "image/png"))
        .or_else(|| s.cover.as_deref().and_then(crate::file_pick::data_uri))
}

pub fn edit_request(s: &State, cx: &gpui::App) -> Option<ActionRequest> {
    let edit = s.edit.as_ref()?;
    let new = EventDraft {
        name: value(&s.topic, TOPIC_MAX, cx),
        description: s.description.as_ref().map(|a| a.read(cx).value().chars().take(DESCRIPTION_MAX).collect()).unwrap_or_default(),
        start: s.start,
        end: s.end,
        kind: s.kind?,
        channel: if s.kind == Some(Kind::External) { None } else { s.channel },
        location: if s.kind == Some(Kind::External) { value(&s.location, LOCATION_MAX, cx) } else { String::new() },
        recur: s.recur,
    };
    let mut body = event_changes(&edit.original, &new);
    if let Some(image) = cover_data(s) {
        body.get_or_insert_with(|| json!({}))["image"] = Value::String(image);
    }
    Some(ActionRequest::Admin(AdminCall::EditEvent { guild: sf(s.guild), event: sf(edit.event.id), body: body? }))
}

pub fn create_request(s: &State, cx: &gpui::App) -> Option<ActionRequest> {
    let place = match s.kind? {
        Kind::External => EventPlace::External(value(&s.location, LOCATION_MAX, cx)),
        Kind::Voice => EventPlace::Voice(s.channel?),
        Kind::Stage => EventPlace::Stage(s.channel?),
    };
    Some(ActionRequest::CreateEvent {
        guild: s.guild,
        name: value(&s.topic, TOPIC_MAX, cx),
        description: s.description.as_ref().map(|a| a.read(cx).value().chars().take(DESCRIPTION_MAX).collect()).unwrap_or_default(),
        start_unix: s.start.max(0) as u64,
        end_unix: s.end.map(|e| e.max(0) as u64),
        place,
        recurrence: recurrence_rule(s.recur, s.start),
        image: cover_data(s),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_start_rounds_like_the_client() {
        let at = |h, m| Local.with_ymd_and_hms(2026, 11, 25, h, m, 0).unwrap();
        assert_eq!(default_start(at(10, 10)), at(11, 0).timestamp());
        assert_eq!(default_start(at(10, 40)), at(12, 0).timestamp());
    }

    #[test]
    fn validation_follows_the_client() {
        assert_eq!(entity_error(None, None, ""), Some("event.err_type"));
        assert_eq!(entity_error(Some(Kind::External), None, "  "), Some("event.err_place"));
        assert_eq!(entity_error(Some(Kind::Voice), Some(Id(1)), ""), None);
        assert_eq!(schedule_error(Some(Kind::External), 100, None, 0), Some("event.err_end_required"));
        assert_eq!(schedule_error(Some(Kind::Voice), 10, None, 50), Some("event.err_start_past"));
        assert_eq!(schedule_error(Some(Kind::External), 100, Some(90), 0), Some("event.err_end_before"));
        assert_eq!(schedule_error(Some(Kind::Voice), 100, None, 0), None);
        assert_eq!(topic_error(" "), Some("event.err_topic"));
    }

    #[test]
    fn edit_and_cancel_follow_the_permissions() {
        let me = Id(7);
        let mine = GuildEvent { creator: Some(me), status: 1, ..Default::default() };
        let other = GuildEvent { creator: Some(Id(8)), status: 1, ..Default::default() };
        assert_eq!(event_rights(0, me, &mine), (false, false));
        assert_eq!(event_rights(CREATE_EVENTS, me, &mine), (true, true));
        assert_eq!(event_rights(CREATE_EVENTS, me, &other), (false, false));
        assert_eq!(event_rights(MANAGE_EVENTS, me, &other), (true, true));
        assert_eq!(event_rights(1 << 3, me, &other), (true, true));
        assert_eq!(event_rights(MANAGE_EVENTS, me, &GuildEvent { status: 2, ..other }), (true, false));
    }

    #[test]
    fn recurrence_is_read_back_from_the_rule() {
        let start = Utc.with_ymd_and_hms(2026, 11, 25, 18, 0, 0).unwrap().timestamp();
        for r in [Recur::Weekly, Recur::Biweekly, Recur::Monthly, Recur::Yearly, Recur::Daily, Recur::Weekdays] {
            assert_eq!(recur_of(recurrence_rule(r, start).as_ref()), r);
        }
        assert_eq!(recur_of(None), Recur::None);
        assert_eq!(recur_of(Some(&json!({ "frequency": 2, "interval": 5 }))), Recur::None);
        assert_eq!(recur_of(Some(&json!({ "frequency": 3, "interval": 1, "by_weekday": [5, 6] }))), Recur::None);
    }

    #[test]
    fn picking_the_current_kind_again_keeps_an_edited_event() {
        assert!(keeps_choice(true, Some(Kind::External), Kind::External));
        assert!(!keeps_choice(true, Some(Kind::Voice), Kind::External));
        assert!(!keeps_choice(false, Some(Kind::External), Kind::External));
    }

    #[test]
    fn an_edit_sends_only_the_changed_fields() {
        let ev = GuildEvent { name: "Night".into(), description: "Snacks".into(), start: 2_000_000_000, channel: Some(Id(9)), ..Default::default() };
        let old = EventDraft::of(&ev, Kind::Voice);
        assert_eq!(event_changes(&old, &old.clone()), None);
        let renamed = EventDraft { name: "Day".into(), ..old.clone() };
        assert_eq!(event_changes(&old, &renamed), Some(json!({ "name": "Day" })));
        let cleared = EventDraft { description: String::new(), ..old.clone() };
        assert_eq!(event_changes(&old, &cleared), Some(json!({ "description": "" })));
        let moved = EventDraft { kind: Kind::External, channel: None, location: "Paris".into(), end: Some(2_000_007_200), ..old.clone() };
        assert_eq!(
            event_changes(&old, &moved),
            Some(json!({ "entity_type": 3, "channel_id": null, "entity_metadata": { "location": "Paris" }, "scheduled_end_time": "2033-05-18T05:33:20Z" }))
        );
        let back = EventDraft { kind: Kind::Voice, channel: Some(Id(9)), location: String::new(), ..moved.clone() };
        let v = event_changes(&moved, &back).unwrap();
        assert_eq!((v["entity_type"].clone(), v["entity_metadata"].clone(), v.get("name")), (json!(2), Value::Null, None));
        let weekly = EventDraft { recur: Recur::Weekly, ..old.clone() };
        let v = event_changes(&old, &weekly).unwrap();
        assert_eq!((v.as_object().unwrap().len(), v["recurrence_rule"]["frequency"].clone()), (1, json!(2)));
        let later = EventDraft { start: 2_000_086_400, ..weekly.clone() };
        let v = event_changes(&weekly, &later).unwrap();
        assert!(v.get("scheduled_start_time").is_some() && v.get("recurrence_rule").is_some());
        let v = event_changes(&weekly, &old).unwrap();
        assert_eq!(v, json!({ "recurrence_rule": null }));
    }

    #[test]
    fn event_links_carry_the_event_id() {
        assert_eq!(event_link("abc", Some(Id(42))), "https://discord.gg/abc?event=42");
        assert_eq!(event_link("abc", None), "https://discord.gg/abc");
    }

    #[test]
    fn confetti_rises_then_falls_from_both_corners() {
        let (lx, ly) = confetti_at(0, 482., 0.);
        let (rx, _) = confetti_at(1, 482., 0.);
        assert!(lx < 100. && rx > 382.);
        let (lx2, ly2) = confetti_at(0, 482., 20.);
        assert!(lx2 < lx && ly2 < ly);
        let (_, ly3) = confetti_at(0, 482., 180.);
        assert!(ly3 > ly2);
        assert_eq!(CONFETTI_COLORS.len(), 8);
        assert!((14.0..=28.0).contains(&confetti_size(0)));
    }

    #[test]
    fn cover_crop_enforces_five_by_two_ratio_and_zoom() {
        assert_eq!(crop_cover_rect(1000, 1000, 1.0, 0.0, 0.0), (0, 300, 1000, 400));
        assert_eq!(crop_cover_rect(1000, 1000, 2.0, 0.0, 0.0), (250, 400, 500, 200));
        assert_eq!(crop_cover_rect(1000, 1000, 2.0, -1.0, -1.0), (0, 0, 500, 200));
        assert_eq!(crop_cover_rect(1000, 1000, 2.0, 1.0, 1.0), (500, 800, 500, 200));
        assert_eq!(crop_cover_rect(2000, 400, 1.0, 0.0, 0.0), (500, 0, 1000, 400));
    }

    #[test]
    fn recurrence_matches_rrule_options() {
        let start = Utc.with_ymd_and_hms(2026, 11, 25, 18, 0, 0).unwrap().timestamp();
        assert!(recurrence_rule(Recur::None, start).is_none());
        let w = recurrence_rule(Recur::Biweekly, start).unwrap();
        assert_eq!((w["frequency"].clone(), w["interval"].clone(), w["by_weekday"].clone()), (json!(2), json!(2), json!([2])));
        assert_eq!(w["start"], "2026-11-25T18:00:00.000Z");
        assert!(w.get("by_n_weekday").is_none());
        let m = recurrence_rule(Recur::Monthly, start).unwrap();
        assert_eq!(m["by_n_weekday"], json!([{"n": 4, "day": 2}]));
        assert_eq!(m["by_weekday"], Value::Null);
        let y = recurrence_rule(Recur::Yearly, start).unwrap();
        assert_eq!((y["by_month"].clone(), y["by_month_day"].clone(), y["frequency"].clone()), (json!([11]), json!([25]), json!(0)));
        assert_eq!(recurrence_rule(Recur::Daily, start).unwrap()["frequency"], 3);
    }
}
