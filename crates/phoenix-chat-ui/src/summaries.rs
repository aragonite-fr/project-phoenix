use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyElement, ClickEvent, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px};
use phoenix_backend::backend::Backend as _;
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{generated::idx, z};
use serde_json::Value;

use crate::tk;

pub const MAX_SUMMARIES: usize = 75;
pub const FEATURE_GA: &str = "SUMMARIES_ENABLED_GA";
pub const FEATURE_BY_USER: &str = "SUMMARIES_ENABLED_BY_USER";

#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub id: Id,
    pub topic: SharedString,
    pub short: SharedString,
    pub people: Vec<Id>,
    pub start: Id,
    pub end: Id,
    pub count: u32,
}

fn id_of(v: &Value) -> Option<Id> {
    match v {
        Value::String(s) => s.parse().ok(),
        Value::Number(n) => n.as_u64(),
        _ => None,
    }
    .filter(|v| *v > 0)
    .map(Id)
}

pub fn parse(v: &Value) -> Vec<Summary> {
    let list = v.get("summaries").or(Some(v)).and_then(Value::as_array).cloned().unwrap_or_default();
    let skip = list.len().saturating_sub(MAX_SUMMARIES);
    let mut out: Vec<Summary> = list
        .iter()
        .skip(skip)
        .filter_map(|s| {
            let text = |k: &str| SharedString::from(s.get(k).and_then(Value::as_str).unwrap_or_default().to_owned());
            let mut people: Vec<Id> = Vec::new();
            for p in s.get("people").and_then(Value::as_array).into_iter().flatten().filter_map(id_of) {
                if !people.contains(&p) {
                    people.push(p);
                }
            }
            Some(Summary {
                id: id_of(s.get("id")?)?,
                topic: text("topic"),
                short: text("summ_short"),
                people,
                start: id_of(s.get("start_id")?)?,
                end: id_of(s.get("end_id")?)?,
                count: s.get("count").and_then(Value::as_u64).unwrap_or(0) as u32,
            })
        })
        .collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.start.0));
    out
}

pub fn eligible(features: &[String], kind: ChannelKind, nsfw: bool, rules: bool) -> bool {
    let has = |f: &str| features.iter().any(|x| x == f);
    matches!(kind, ChannelKind::Text | ChannelKind::Announcement) && !nsfw && !rules && has(FEATURE_GA) && has(FEATURE_BY_USER)
}

pub fn pill_label(list: &[Summary]) -> SharedString {
    match list.first() {
        None => phoenix_i18n::t!("summaries.none"),
        Some(s) if s.topic.is_empty() => phoenix_i18n::t!("summaries.view_all"),
        Some(s) => s.topic.clone(),
    }
}

pub fn unread(s: &Summary, oldest_unread: Option<Id>) -> bool {
    oldest_unread.is_some_and(|u| s.end.0 > u.0)
}

fn stamp_of(id: Id) -> i64 {
    (((id.0 >> 22) + 1_420_070_400_000) / 1000) as i64
}

thread_local! {
    static CACHE: RefCell<HashMap<Id, Option<Rc<Vec<Summary>>>>> = RefCell::new(HashMap::new());
    static OPEN: Cell<Option<Id>> = const { Cell::new(None) };
}

pub trait SummariesHost: crate::panels_view::ChatPanelsHost {
    fn summaries_channel_nsfw(&self, _channel: Id) -> bool {
        false
    }
}

pub fn for_channel<H: SummariesHost>(app: &H, channel: Id, cx: &mut Context<H>) -> Option<Rc<Vec<Summary>>> {
    if let Some(entry) = CACHE.with(|c| c.borrow().get(&channel).cloned()) {
        return entry.filter(|l| !l.is_empty());
    }
    let ch = app.channel(channel)?;
    let guild = ch.guild?;
    let rules = app.guild(guild).is_some_and(|g| g.rules_channel == Some(channel));
    let ok = eligible(&app.backend().guild_features(guild), ch.kind, app.summaries_channel_nsfw(channel), rules);
    if !ok {
        CACHE.with(|c| c.borrow_mut().insert(channel, Some(Rc::new(Vec::new()))));
        return None;
    }
    CACHE.with(|c| c.borrow_mut().insert(channel, None));
    let fut = app.backend().channel_summaries(channel);
    cx.spawn(async move |this, cx| {
        let list = match fut.await {
            Ok(v) => parse(&v),
            Err(e) => {
                tracing::debug!("channel summaries unavailable: {e}");
                Vec::new()
            }
        };
        CACHE.with(|c| c.borrow_mut().insert(channel, Some(Rc::new(list))));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
    None
}

pub fn is_open(channel: Id) -> bool {
    OPEN.get() == Some(channel)
}

fn set_open<H: 'static>(channel: Option<Id>, this: &gpui::WeakEntity<H>, cx: &mut gpui::App) {
    OPEN.set(channel);
    let _ = this.update(cx, |_, cx| cx.notify());
}

pub fn pill<H: SummariesHost>(channel: Id, list: &[Summary], on_brand: bool, cx: &mut Context<H>) -> AnyElement {
    let open = is_open(channel);
    let this = cx.entity().downgrade();
    let fg = if on_brand { tk(idx::WHITE) } else { tk(idx::INTERACTIVE_TEXT_DEFAULT) };
    phoenix_ui_kit::a11y::named(div().id("summaries-pill"), gpui::Role::Button, || pill_label(list))
        .flex_none()
        .max_w(z(240.))
        .h(z(24.))
        .px(z(8.))
        .mr(z(8.))
        .rounded(z(12.))
        .flex()
        .items_center()
        .gap(z(4.))
        .cursor_pointer()
        .text_color(fg)
        .bg(if on_brand { gpui::hsla(0., 0., 1., if open { 0.24 } else { 0.16 }) } else { tk(idx::BACKGROUND_MOD_SUBTLE) })
        .hover(|s| s.bg(if on_brand { gpui::hsla(0., 0., 1., 0.24) } else { tk(idx::BACKGROUND_MOD_NORMAL) }))
        .on_click(move |_: &ClickEvent, _, cx| {
            cx.stop_propagation();
            set_open(if is_open(channel) { None } else { Some(channel) }, &this, cx);
        })
        .child(gpui::svg().path(phoenix_theme::icons::path("topics")).flex_none().size(z(16.)).text_color(fg))
        .child(div().min_w_0().truncate().text_size(z(14.)).font_weight(FontWeight::MEDIUM).child(pill_label(list)))
        .child(gpui::svg().path(phoenix_theme::icons::path("chevron")).flex_none().size(z(16.)).text_color(fg).when(open, |s| s.with_transformation(gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI)))))
        .into_any_element()
}

pub fn standalone_bar<H: SummariesHost>(channel: Id, list: &[Summary], cx: &mut Context<H>) -> AnyElement {
    div()
        .id("summaries-bar")
        .absolute()
        .top_0()
        .left(z(8.))
        .right(z(16.))
        .h(z(32.))
        .px(z(8.))
        .rounded_b(z(8.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGHER))
        .flex()
        .items_center()
        .child(pill(channel, list, false, cx))
        .into_any_element()
}

fn when_text(id: Id) -> SharedString {
    let ts = stamp_of(id);
    let today = chrono::TimeZone::timestamp_opt(&chrono::Local, ts, 0)
        .single()
        .is_some_and(|d| d.date_naive() == chrono::Local::now().date_naive());
    if today {
        phoenix_i18n::stamps::format_time_short(ts)
    } else {
        phoenix_i18n::t!("chat.new_since_date", date = phoenix_i18n::stamps::format_day(ts), time = phoenix_i18n::stamps::format_time_short(ts))
    }
}

fn dot() -> gpui::Div {
    div().flex_none().size(px(4.)).mx(z(6.)).rounded_full().bg(tk(idx::TEXT_MUTED))
}

fn item<H: SummariesHost>(app: &H, channel: Id, guild: Option<Id>, ix: usize, s: &Summary, oldest_unread: Option<Id>, cx: &mut Context<H>) -> AnyElement {
    let this = cx.entity().downgrade();
    let start = s.start;
    let people: Vec<(Option<Id>, phoenix_model::ImageRef, SharedString)> = s
        .people
        .iter()
        .filter_map(|u| app.member_user(guild, *u).map(|m| (Some(m.id), m.avatar.clone(), m.display_name.clone())))
        .collect();
    let new = unread(s, oldest_unread);
    phoenix_ui_kit::a11y::named(div().id(("summary-item", ix)), gpui::Role::Button, || s.topic.clone())
        .relative()
        .px(z(12.))
        .py(z(8.))
        .rounded(z(8.))
        .cursor_pointer()
        .hover(|st| st.bg(tk(idx::BACKGROUND_MOD_SUBTLE)))
        .on_click(move |_: &ClickEvent, _, cx| {
            cx.stop_propagation();
            OPEN.set(None);
            let _ = this.update(cx, |a, cx| {
                a.bar_jump_to_message(channel, start, cx);
                cx.notify();
            });
        })
        .when(new, |d| d.child(div().absolute().left(z(2.)).top(z(14.)).size(z(6.)).rounded_full().bg(tk(idx::TEXT_STRONG))))
        .child(
            div()
                .flex()
                .items_center()
                .text_size(z(12.))
                .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
                .child(when_text(s.start))
                .child(dot())
                .child(gpui::svg().path(phoenix_theme::icons::path("chat")).flex_none().size(z(12.)).mr(z(4.)).text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT)))
                .child(s.count.to_string())
                .when(!people.is_empty(), |d| d.child(dot()).children(crate::invite_embed::summary_avatars(&people, 3, 16.))),
        )
        .child(div().mt(z(4.)).text_size(z(14.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).child(s.topic.clone()))
        .child(div().mt(z(2.)).text_size(z(14.)).text_color(tk(idx::TEXT_DEFAULT)).child(s.short.clone()))
        .into_any_element()
}

fn empty() -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .px(z(16.))
        .py(z(24.))
        .gap(z(8.))
        .child(gpui::svg().path(phoenix_theme::icons::path("topics")).size(z(28.)).text_color(tk(idx::TEXT_MUTED)))
        .child(div().text_size(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).child(phoenix_i18n::t!("summaries.empty_title")))
        .child(div().text_size(z(16.)).text_color(tk(idx::TEXT_DEFAULT)).text_center().child(phoenix_i18n::t!("summaries.empty_body")))
        .into_any_element()
}

pub fn dropdown<H: SummariesHost>(app: &H, channel: Id, list: &[Summary], cx: &mut Context<H>) -> Option<AnyElement> {
    if !is_open(channel) {
        return None;
    }
    let guild = app.channel(channel).and_then(|c| c.guild);
    let oldest_unread = app.backend().last_read(channel);
    let this = cx.entity().downgrade();
    let items: Vec<AnyElement> = list.iter().enumerate().map(|(ix, s)| item(app, channel, guild, ix, s, oldest_unread, cx)).collect();
    Some(
        div()
            .id("summaries-dropdown")
            .absolute()
            .top(z(36.))
            .left(z(8.))
            .right(z(16.))
            .max_h(z(420.))
            .flex()
            .flex_col()
            .rounded(z(8.))
            .border_1()
            .border_color(tk(idx::BORDER_SUBTLE))
            .bg(tk(idx::BACKGROUND_SURFACE_HIGHER))
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.24), offset: gpui::point(px(0.), px(8.)), blur_radius: px(16.), spread_radius: px(0.), inset: false }])
            .occlude()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .h(z(48.))
                    .px(z(16.))
                    .border_b_1()
                    .border_color(tk(idx::BORDER_SUBTLE))
                    .child(gpui::svg().path(phoenix_theme::icons::path("topics")).flex_none().w(z(18.)).h(z(20.)).mr(z(8.)).text_color(tk(idx::ICON_DEFAULT)))
                    .child(div().flex_1().min_w_0().truncate().text_size(z(16.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).child(phoenix_i18n::t!("summaries.title")))
                    .child(
                        phoenix_ui_kit::a11y::named(div().id("summaries-close"), gpui::Role::Button, || phoenix_i18n::t!("common.close"))
                            .flex_none()
                            .size(z(24.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(z(4.))
                            .cursor_pointer()
                            .text_color(tk(idx::ICON_DEFAULT))
                            .hover(|s| s.bg(tk(idx::BACKGROUND_MOD_SUBTLE)))
                            .on_click(move |_: &ClickEvent, _, cx| {
                                cx.stop_propagation();
                                set_open(None, &this, cx);
                            })
                            .child(gpui::svg().path(phoenix_theme::icons::path("close-small")).size(z(20.)).text_color(tk(idx::ICON_DEFAULT))),
                    ),
            )
            .child(div().id("summaries-list").flex_1().min_h_0().overflow_y_scroll().p(z(8.)).children(if items.is_empty() { vec![empty()] } else { items }))
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn summaries_parse_like_the_client_store() {
        let v = json!({ "summaries": [
            { "id": "10", "topic": "Old", "summ_short": "a", "people": ["1", "2", "1"], "start_id": "100", "end_id": "150", "count": 4 },
            { "id": "11", "topic": "New", "summ_short": "b", "people": [], "start_id": "200", "end_id": "250", "count": 2 },
            { "topic": "broken" },
        ] });
        let l = parse(&v);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].topic, "New");
        assert_eq!(l[1].people, vec![Id(1), Id(2)]);
        assert_eq!(parse(&json!([{ "id": "1", "start_id": "1", "end_id": "1" }])).len(), 1);
        assert!(parse(&Value::Null).is_empty());
        let many: Vec<Value> = (1..=80).map(|n: u64| json!({ "id": n.to_string(), "start_id": n.to_string(), "end_id": n.to_string() })).collect();
        let l = parse(&json!({ "summaries": many }));
        assert_eq!(l.len(), MAX_SUMMARIES);
        assert_eq!(l.last().map(|s| s.start), Some(Id(6)));
    }

    #[test]
    fn only_summarizable_channels_of_opted_in_guilds_qualify() {
        let f = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let both = f(&[FEATURE_GA, FEATURE_BY_USER]);
        assert!(eligible(&both, ChannelKind::Text, false, false));
        assert!(eligible(&both, ChannelKind::Announcement, false, false));
        assert!(!eligible(&both, ChannelKind::Voice, false, false));
        assert!(!eligible(&both, ChannelKind::Text, true, false));
        assert!(!eligible(&both, ChannelKind::Text, false, true));
        assert!(!eligible(&f(&[FEATURE_GA]), ChannelKind::Text, false, false));
        assert!(!eligible(&f(&[]), ChannelKind::Text, false, false));
    }

    #[test]
    fn unread_marks_summaries_ending_after_the_read_point() {
        let s = Summary { id: Id(1), topic: "t".into(), short: "s".into(), people: vec![], start: Id(10), end: Id(20), count: 1 };
        assert!(unread(&s, Some(Id(15))));
        assert!(!unread(&s, Some(Id(20))));
        assert!(!unread(&s, None));
    }
}
