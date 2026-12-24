use phoenix_ui_kit::a11y::A11yExt as _;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Timelike};
use gpui::{
    AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, div, prelude::*,
};
use phoenix_api::{models::Snowflake, rest::guild_manage::AdminCall};
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::tag::Tag as _;

pub use phoenix_modals_ui::create_event::{CalPick, local, slots};

pub const MIN_AHEAD: i64 = 600;
pub const MAX_AHEAD: i64 = 691_200;

thread_local! {
    static DRAFTS: RefCell<HashMap<Id, i64>> = RefCell::new(HashMap::new());
}

pub fn draft(channel: Id) -> Option<i64> {
    DRAFTS.with(|d| d.borrow().get(&channel).copied())
}

pub fn set_draft(channel: Id, at: Option<i64>) {
    DRAFTS.with(|d| {
        let mut d = d.borrow_mut();
        match at {
            Some(t) => d.insert(channel, t),
            None => d.remove(&channel),
        };
    });
}

fn at_hour(day: DateTime<Local>, hour: u32) -> DateTime<Local> {
    let naive = day.date_naive().and_hms_opt(hour, 0, 0).unwrap_or_default();
    Local.from_local_datetime(&naive).earliest().unwrap_or(day)
}

pub fn presets(now: DateTime<Local>) -> Vec<(&'static str, i64)> {
    let min = now + Duration::seconds(MIN_AHEAD);
    let pick = |hour: u32, today: &'static str, tomorrow: &'static str| {
        let t = at_hour(now, hour);
        if t > min {
            (today, t.timestamp())
        } else {
            (tomorrow, at_hour(now + Duration::days(1), hour).timestamp())
        }
    };
    let monday = now.date_naive() - Duration::days(now.weekday().num_days_from_monday() as i64)
        + Duration::weeks(1);
    let monday = Local
        .from_local_datetime(&monday.and_hms_opt(9, 0, 0).unwrap_or_default())
        .earliest()
        .map(|d| d.timestamp())
        .unwrap_or_default();
    vec![
        pick(9, "sched.today_9", "sched.tomorrow_9"),
        pick(13, "sched.today_13", "sched.tomorrow_13"),
        ("sched.monday_9", monday),
    ]
}

pub fn default_at(now: DateTime<Local>) -> i64 {
    let hour = now
        .with_minute(0)
        .and_then(|d| d.with_second(0))
        .and_then(|d| d.with_nanosecond(0))
        .unwrap_or(now)
        + Duration::hours(1);
    let t = hour.timestamp();
    if t < now.timestamp() + MIN_AHEAD {
        t + 3600
    } else {
        t
    }
}

pub fn problem(at: i64, now: i64) -> Option<&'static str> {
    if at < now + MIN_AHEAD {
        Some("sched.too_close")
    } else if at > now + MAX_AHEAD {
        Some("sched.too_far")
    } else {
        None
    }
}

pub fn iso(at: i64) -> String {
    chrono::Utc
        .timestamp_opt(at, 0)
        .single()
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .unwrap_or_default()
}

pub fn day_month(d: NaiveDate) -> String {
    let month = phoenix_i18n::t!(&format!("month.{}", d.month()));
    if phoenix_i18n::locale() == "en" {
        format!("{month} {}", d.day())
    } else {
        format!("{} {month}", d.day())
    }
}

pub fn bar_text(at: i64) -> SharedString {
    let d = local(at);
    phoenix_i18n::t!(
        "sched.bar",
        date = day_month(d.date_naive()),
        time = phoenix_i18n::clock(d)
    )
}

pub fn done_text(at: i64) -> SharedString {
    let d = local(at);
    phoenix_i18n::t!(
        "sched.done",
        date = phoenix_i18n::long_date(d.date_naive()),
        time = phoenix_i18n::clock(d)
    )
}

pub struct Picker {
    pub channel: Id,
    pub at: i64,
    pub editing: bool,
    pub open: Option<u8>,
    pub existing: Option<Id>,
    pub month: Option<NaiveDate>,
    pub reminder: Option<Id>,
    pub poll: bool,
}

impl Picker {
    pub fn bounds(&self, now: i64) -> (NaiveDate, Option<NaiveDate>) {
        match self.reminder {
            Some(_) => (local(now).date_naive(), None),
            None => (
                local(now + MIN_AHEAD).date_naive(),
                Some(local(now + MAX_AHEAD).date_naive()),
            ),
        }
    }

    pub fn problem(&self, now: i64) -> Option<&'static str> {
        if self.reminder.is_some() {
            None
        } else {
            problem(self.at, now)
        }
    }

    pub fn time_label(&self) -> SharedString {
        if self.reminder.is_some() && !slots(local(self.at).date_naive()).contains(&self.at) {
            SharedString::default()
        } else {
            phoenix_i18n::clock(local(self.at)).into()
        }
    }
}

pub fn month_start(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

pub fn shift_month(d: NaiveDate, by: i32) -> NaiveDate {
    let m = d.year() * 12 + d.month0() as i32 + by;
    NaiveDate::from_ymd_opt(m.div_euclid(12), m.rem_euclid(12) as u32 + 1, 1).unwrap_or(d)
}

pub fn week_starts_sunday() -> bool {
    phoenix_i18n::locale() == "en"
}

pub fn month_grid(month: NaiveDate, sunday: bool) -> Vec<Vec<NaiveDate>> {
    let first = month_start(month);
    let back = if sunday {
        first.weekday().num_days_from_sunday()
    } else {
        first.weekday().num_days_from_monday()
    };
    let start = first - Duration::days(back as i64);
    (0..6).map(|w| (0..7).map(|i| start + Duration::days(w * 7 + i)).collect()).collect()
}

pub fn day_names(sunday: bool) -> Vec<SharedString> {
    (0..7)
        .map(|i| {
            let n = if sunday { (i + 6) % 7 } else { i };
            let name = phoenix_i18n::t!(&format!("weekday.{n}"));
            SharedString::from(name.chars().take(2).collect::<String>().to_uppercase())
        })
        .collect()
}

pub fn days(now: i64) -> Vec<NaiveDate> {
    let first = local(now + MIN_AHEAD).date_naive();
    let last = local(now + MAX_AHEAD).date_naive();
    first.iter_days().take_while(|d| *d <= last).collect()
}

pub fn with_day(at: i64, day: NaiveDate) -> i64 {
    let t = local(at).time();
    Local
        .from_local_datetime(&day.and_time(t))
        .earliest()
        .map(|d| d.timestamp())
        .unwrap_or(at)
}

pub fn date_field(id: &'static str, value: SharedString) -> gpui::Stateful<gpui::Div> {
    let spoken = value.clone();
    div()
        .id(id)
        .a11y_button(|| spoken)
        .h(z(40.))
        .px(z(12.))
        .py(z(8.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::INPUT_BORDER_DEFAULT)))
        .hover(|s| s.border_color(c(tok(idx::INPUT_BORDER_HOVER))))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .cursor_pointer()
        .flex()
        .items_center()
        .gap(z(8.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .child(value),
        )
        .child(
            gpui::svg()
                .path(phoenix_theme::icons::path("calendar"))
                .size(z(20.))
                .flex_none()
                .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))),
        )
}

pub fn time_list<H: 'static>(
    options: Vec<(SharedString, i64, bool)>,
    scroll: &gpui::ScrollHandle,
    pick: Rc<dyn Fn(i64)>,
    cx: &mut Context<H>,
) -> AnyElement {
    let mut col = div()
        .id("sched-list")
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::ListBox, || phoenix_i18n::t!("sched.time")))
        .track_scroll(scroll)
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
    for (n, (text, at, sel)) in options.into_iter().enumerate() {
        let pick = pick.clone();
        col = col.child(
            div()
                .id(("sched-opt", n))
                .h(z(40.))
                .px(z(8.))
                .rounded(z(4.))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(z(16.))
                .text_color(c(tok(if sel {
                    idx::TEXT_STRONG
                } else {
                    idx::TEXT_DEFAULT
                })))
                .map(|d| phoenix_ui_kit::a11y::option(d, sel, || text.clone()))
                .when(sel, |d| d.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
                .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
                .on_click(cx.listener(move |_, _, _, cx| {
                    pick(at);
                    cx.notify();
                }))
                .child(text),
        );
    }
    gpui::deferred(col).with_priority(30).into_any_element()
}

fn alpha(token: usize, a: f32) -> gpui::Hsla {
    let mut h = c(tok(token));
    h.a *= a;
    h
}

fn nav_button<H: 'static>(
    id: &'static str,
    next: bool,
    by: i32,
    month: NaiveDate,
    pick: Rc<dyn Fn(CalPick)>,
    cx: &mut Context<H>,
) -> AnyElement {
    let glyph = gpui::svg()
        .path(phoenix_theme::icons::path("chevron-right"))
        .size(z(12.))
        .text_color(c(tok(idx::TEXT_DEFAULT)));
    let glyph = if next {
        glyph
    } else {
        glyph.with_transformation(gpui::Transformation::rotate(gpui::radians(
            std::f32::consts::PI,
        )))
    };
    div()
        .id(id)
        .map(|d| {
            phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || {
                if next { phoenix_i18n::t!("a11y.next_month") } else { phoenix_i18n::t!("a11y.prev_month") }
            })
        })
        .absolute()
        .top(z(20.))
        .when(next, |d| d.right(z(20.)))
        .when(!next, |d| d.left(z(20.)))
        .size(z(18.))
        .rounded(z(2.))
        .border_1()
        .border_color(c(tok(idx::PRIMARY_800)))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .on_click(cx.listener(move |_, _, _, cx| {
            pick(CalPick::Month(shift_month(month, by)));
            cx.notify();
        }))
        .child(glyph)
        .into_any_element()
}

pub fn calendar_view<H: 'static>(
    selected: NaiveDate,
    month: Option<NaiveDate>,
    first: NaiveDate,
    last: Option<NaiveDate>,
    now: i64,
    pick: Rc<dyn Fn(CalPick)>,
    cx: &mut Context<H>,
) -> AnyElement {
    let month = month_start(month.unwrap_or(selected));
    let today = local(now).date_naive();
    let sunday = week_starts_sunday();
    let weeks = month_grid(month, sunday);
    let rows = weeks.len();
    let title = format!(
        "{} {}",
        phoenix_i18n::t!(&format!("month.{}", month.month())),
        month.year()
    )
    .to_uppercase();
    let names = div()
        .flex()
        .mb(z(18.))
        .children(day_names(sunday).into_iter().map(|n| {
            div()
                .w(z(40.))
                .flex()
                .justify_center()
                .text_size(z(13.))
                .line_height(z(13.))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(alpha(idx::PRIMARY_100, 0.6))
                .child(n)
        }));
    let mut grid = div().flex().flex_col();
    for (w, week) in weeks.into_iter().enumerate() {
        let mut row = div().flex();
        for (n, d) in week.into_iter().enumerate() {
            let outside = d.month() != month.month();
            let disabled = d < first || last.is_some_and(|l| d > l);
            let sel = d == selected && !outside;
            let pick = pick.clone();
            let day = d;
            row = row.child(
                div()
                    .id(("sched-day", (w * 7 + n) as u64))
                    .relative()
                    .size(z(40.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .border_t_1()
                    .border_l_1()
                    .border_color(c(tok(idx::BORDER_SUBTLE)))
                    .when(n == 6, |d| d.border_r_1())
                    .when(w + 1 == rows, |d| d.border_b_1())
                    .when(w == 0 && n == 0, |d| d.rounded_tl(z(3.)))
                    .when(w == 0 && n == 6, |d| d.rounded_tr(z(3.)))
                    .when(w + 1 == rows && n == 0, |d| d.rounded_bl(z(3.)))
                    .when(w + 1 == rows && n == 6, |d| d.rounded_br(z(3.)))
                    .text_size(z(12.8))
                    .text_color(c(tok(idx::TEXT_STRONG)))
                    .when(d == today, |d| d.font_weight(gpui::FontWeight::BOLD))
                    .when(outside || disabled, |d| {
                        d.font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(alpha(idx::PRIMARY_100, 0.3))
                    })
                    .when(disabled, |d| d.bg(c(tok(idx::PRIMARY_630))))
                    .when(!disabled, |d| {
                        d.cursor_pointer()
                            .hover(|s| s.bg(c(tok(idx::BRAND_500))).text_color(c(tok(idx::WHITE))))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                pick(CalPick::Day(day));
                                cx.notify();
                            }))
                            .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::medium_date(day).into()))
                            .when(phoenix_ui_kit::a11y::on(), |d| d.aria_selected(sel))
                    })
                    .child(SharedString::from(d.day().to_string()))
                    .when(sel, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .h(z(3.))
                                .bg(c(tok(idx::BRAND_500))),
                        )
                    }),
            );
        }
        grid = grid.child(row);
    }
    let cal = div()
        .id("sched-calendar")
        .occlude()
        .p(z(20.))
        .rounded(z(4.8))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)))
        .tag(|| "sched-calendar".into())
        .flex()
        .flex_col()
        .child(
            div()
                .mb(z(10.))
                .pb(z(20.))
                .border_b_1()
                .border_color(alpha(idx::PRIMARY_800, 0.3))
                .flex()
                .justify_center()
                .text_size(z(13.))
                .line_height(z(20.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(title),
        )
        .child(nav_button("sched-prev", false, -1, month, pick.clone(), cx))
        .child(nav_button("sched-next", true, 1, month, pick, cx))
        .child(names)
        .child(grid.tag(|| "sched-month".into()));
    gpui::deferred(
        gpui::anchored()
            .snap_to_window()
            .offset(gpui::point(gpui::px(0.), z(8.)))
            .child(div().pb(z(2.333)).child(cal)),
    )
    .with_priority(30)
    .into_any_element()
}

pub fn edit_content_call(id: Id, content: String, flags: u64) -> AdminCall {
    AdminCall::EditScheduled {
        id: Snowflake(id.0),
        at: None,
        content: Some(content),
        flags: Some(flags),
    }
}

pub fn create_call(channel: Id, at: i64, message: &phoenix_api::rest::CreateMessage) -> AdminCall {
    AdminCall::ScheduleMessage {
        channel: Snowflake(channel.0),
        at: iso(at),
        message: serde_json::to_value(message).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(y, mo, d, h, mi, 0).single().unwrap()
    }

    #[test]
    fn presets_follow_the_client_rules() {
        let wed_8 = at(2026, 11, 25, 8, 0);
        let p = presets(wed_8);
        assert_eq!(p[0], ("sched.today_9", at(2026, 11, 25, 9, 0).timestamp()));
        assert_eq!(
            p[1],
            ("sched.today_13", at(2026, 11, 25, 13, 0).timestamp())
        );
        assert_eq!(p[2], ("sched.monday_9", at(2026, 11, 30, 9, 0).timestamp()));
        let wed_855 = at(2026, 11, 25, 8, 55);
        assert_eq!(
            presets(wed_855)[0],
            ("sched.tomorrow_9", at(2026, 11, 26, 9, 0).timestamp())
        );
        let wed_14 = at(2026, 11, 25, 14, 0);
        assert_eq!(
            presets(wed_14)[1],
            ("sched.tomorrow_13", at(2026, 11, 26, 13, 0).timestamp())
        );
        let mon_8 = at(2026, 11, 30, 8, 0);
        assert_eq!(presets(mon_8)[2].1, at(2026, 12, 7, 9, 0).timestamp());
    }

    #[test]
    fn default_and_bounds() {
        assert_eq!(
            default_at(at(2026, 11, 25, 8, 20)),
            at(2026, 11, 25, 9, 0).timestamp()
        );
        assert_eq!(
            default_at(at(2026, 11, 25, 8, 55)),
            at(2026, 11, 25, 10, 0).timestamp()
        );
        let now = at(2026, 11, 25, 8, 0).timestamp();
        assert_eq!(problem(now + 599, now), Some("sched.too_close"));
        assert_eq!(problem(now + 600, now), None);
        assert_eq!(problem(now + MAX_AHEAD + 1, now), Some("sched.too_far"));
        assert_eq!(days(now).len(), 9);
        assert_eq!(slots(at(2026, 11, 25, 0, 0).date_naive()).len(), 96);
    }

    #[test]
    fn scheduled_body_matches_the_client() {
        let msg = phoenix_api::rest::CreateMessage::text("[Test Phoenix] hi").reply_to(
            Snowflake(5),
            Snowflake(6),
            false,
        );
        let call = create_call(Id(5), 1_795_600_800, &msg);
        let r = phoenix_api::rest::guild_manage::build(&call);
        assert_eq!(
            (r.method.as_str(), r.path.as_str()),
            ("POST", "/users/@me/scheduled-messages")
        );
        let b = r.body.unwrap();
        assert_eq!(b["channel_id"], "5");
        assert_eq!(b["content"], "[Test Phoenix] hi");
        assert_eq!(b["scheduled_timestamp"], "2026-11-25T10:00:00.000Z");
        assert_eq!(b["flags"], 0);
        assert_eq!(b["attachments"], serde_json::json!([]));
        assert_eq!(b["message_reference"]["message_id"], "6");
        assert_eq!(b["allowed_mentions"]["replied_user"], false);
        assert!(b.get("nonce").is_none());
    }

    #[test]
    fn calendar_grid() {
        let nov = NaiveDate::from_ymd_opt(2026, 11, 25).unwrap();
        let g = month_grid(nov, false);
        assert_eq!(g.len(), 6);
        assert_eq!(g[0][0], NaiveDate::from_ymd_opt(2026, 10, 26).unwrap());
        assert_eq!(g[5][6], NaiveDate::from_ymd_opt(2026, 12, 6).unwrap());
        let g = month_grid(nov, true);
        assert_eq!(g[0][0], NaiveDate::from_ymd_opt(2026, 11, 1).unwrap());
        assert_eq!(g.len(), 6);
        assert_eq!(g[5][6], NaiveDate::from_ymd_opt(2026, 12, 12).unwrap());
        let g = month_grid(NaiveDate::from_ymd_opt(2026, 12, 10).unwrap(), false);
        assert_eq!(g[0][0], NaiveDate::from_ymd_opt(2026, 11, 30).unwrap());
        assert_eq!(g[5][6], NaiveDate::from_ymd_opt(2027, 1, 10).unwrap());
        assert_eq!(
            shift_month(nov, 2),
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()
        );
        assert_eq!(
            shift_month(nov, -11),
            NaiveDate::from_ymd_opt(2025, 12, 1).unwrap()
        );
    }

    #[test]
    fn content_edit_matches_the_client() {
        let r = phoenix_api::rest::guild_manage::build(&edit_content_call(
            Id(9),
            "[Test Phoenix] edited".into(),
            4096,
        ));
        assert_eq!(
            (r.method.as_str(), r.path.as_str()),
            ("PATCH", "/users/@me/scheduled-messages/9")
        );
        assert_eq!(
            r.body.unwrap(),
            serde_json::json!({"content": "[Test Phoenix] edited", "flags": 4096})
        );
    }
}
