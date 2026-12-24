use chrono::{Datelike, NaiveDate};
use gpui::{AnyElement, App, Context, Entity, FontWeight, ParentElement, SharedString, Styled, Window, div, prelude::*};
use gpui_component::input::{InputEvent, InputState};
use phoenix_api::rest::search::{FilterKey, PendingFilter, complete_filter, pending_filter};
use phoenix_theme::{generated::idx, m as layout, z};
use phoenix_ui_kit::{
    avatar::avatar,
    tag::Tag as _,
    tokens::{named, tk},
};

use crate::{
    host::SearchHost,
    parts::{HistorySeg, MIN_SEARCH_DATE, divider, group_header, history_segments, option_row, quote, row_lead, text_14, two_line},
    query::{self as sq, Answer, AnswerLead},
    results::{Search, SearchHistory, SearchState, close, live_bar, run, results_shown, close_dm_menu, close_sort_menu},
};

pub fn open<H: SearchHost>(_app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    if let Some(s) = cx.try_global::<Search>().and_then(|s| s.0.as_ref()) {
        let input = s.input.clone();
        if let Some(s) = cx.global_mut::<Search>().0.as_mut() {
            s.idle = false;
        }
        input.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
        return;
    }
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(phoenix_i18n::t!("search.placeholder")));
    let sub = cx.subscribe_in(&input, window, |app, _, ev: &InputEvent, _, cx| {
        if let InputEvent::PressEnter { .. } = ev {
            submit(app, cx);
        }
    });
    input.update(cx, |s, cx| s.focus(window, cx));
    cx.set_global(Search(Some(SearchState {
        input,
        request: None,
        page: None,
        loading: false,
        error: None,
        sort_menu: false,
        dm_menu: false,
        seq: 0,
        idle: false,
        ac: (String::new(), None),
        cal: None,
        attempts: 0,
        _sub: sub,
    })));
    cx.notify();
}

fn set_idle<H: SearchHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    let empty = cx.try_global::<Search>().and_then(|s| s.0.as_ref()).is_none_or(|s| s.input.read(cx).value().trim().is_empty());
    if empty {
        close(app, window, cx);
        return;
    }
    if let Some(s) = cx.global_mut::<Search>().0.as_mut() {
        s.idle = true;
    }
    app.focus_chat_composer(window, cx);
    cx.notify();
}

pub fn on_key<H: SearchHost>(app: &mut H, key: &str, window: &mut Window, cx: &mut Context<H>) -> bool {
    if key == "escape" && crate::filters::is_open(cx) {
        if !crate::filters::close_popover(cx) {
            crate::filters::close(cx);
        }
        return true;
    }
    if key == "escape" && (close_sort_menu(cx) | close_dm_menu(cx)) {
        return true;
    }
    if matches!(key, "up" | "down" | "enter") && !results_shown(cx) {
        let Some(text) = cx.try_global::<Search>().and_then(|s| s.0.as_ref()).map(|s| s.input.read(cx).value().to_string()) else { return false };
        let shape = popout_layout(app, &text, cx);
        let rows = shape.rows();
        if !rows.is_empty() {
            let first = shape.first_selected();
            let Some(s) = cx.global_mut::<Search>().0.as_mut() else { return false };
            if s.ac.0 != text {
                s.ac = (text, first);
            }
            let n = rows.len();
            let cur = s.ac.1.map(|c| c.min(n - 1));
            match key {
                "up" => s.ac.1 = Some(cur.map_or(n - 1, |c| (c + n - 1) % n)),
                "down" => s.ac.1 = Some(cur.map_or(0, |c| (c + 1) % n)),
                _ => {
                    let Some(c) = cur else { return false };
                    activate(app, rows[c].clone(), window, cx);
                    return true;
                }
            }
            cx.notify();
            return true;
        }
    }
    if key == "escape" {
        let input = cx.try_global::<Search>().and_then(|s| s.0.as_ref()).map(|s| s.input.clone());
        if let Some(input) = input.filter(|i| !i.read(cx).value().is_empty() && !results_shown(cx)) {
            input.update(cx, |s, cx| s.set_value("", window, cx));
            cx.notify();
            return true;
        }
        close(app, window, cx);
        return true;
    }
    false
}

fn pick_answer<H: SearchHost>(app: &mut H, value: &str, window: &mut Window, cx: &mut Context<H>) {
    let Some(input) = cx.try_global::<Search>().and_then(|s| s.0.as_ref()).map(|s| s.input.clone()) else { return };
    let text = input.read(cx).value().to_string();
    let Some(p) = pending_filter(&text, &sq::keys()) else { return };
    let next = complete_filter(&text, &p, value);
    input.update(cx, |s, cx| s.set_value(next, window, cx));
    submit(app, cx);
}

pub fn submit<H: SearchHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(s) = cx.global::<Search>().0.as_ref() else { return };
    let text = s.input.read(cx).value().to_string();
    match app.build_search_request(&text) {
        Ok(req) => {
            let t = text.trim().to_owned();
            let h = &mut cx.default_global::<SearchHistory>().0;
            h.retain(|x| *x != t);
            h.insert(0, t);
            h.truncate(5);
            run(app, req, cx)
        }
        Err(e) => {
            if let Some(s) = cx.global_mut::<Search>().0.as_mut() {
                s.error = (!e.is_empty()).then(|| e.into());
                s.page = None;
                s.request = None;
            }
            cx.notify();
        }
    }
}

pub fn append_and_submit<H: SearchHost>(app: &mut H, tokens: &str, window: &mut Window, cx: &mut Context<H>) {
    let Some(input) = cx.global::<Search>().0.as_ref().map(|s| s.input.clone()) else { return };
    if !tokens.is_empty() {
        input.update(cx, |s, cx| {
            let v = s.value().trim_end().to_string();
            let sep = if v.is_empty() { "" } else { " " };
            s.set_value(format!("{v}{sep}{tokens}"), window, cx);
        });
    }
    submit(app, cx);
}

fn add_filter<H: SearchHost>(key: FilterKey, window: &mut Window, cx: &mut Context<H>) {
    let Some(s) = cx.global::<Search>().0.as_ref() else { return };
    let input = s.input.clone();
    let prefix = sq::token(key);
    input.update(cx, |s, cx| {
        let v = s.value().to_string();
        let sep = if v.is_empty() || v.ends_with(' ') { "" } else { " " };
        s.set_value(format!("{v}{sep}{prefix}"), window, cx);
        s.focus(window, cx);
    });
}

const FILTERS: [(FilterKey, &str, &str, &str); 4] = [
    (FilterKey::From, "search/user", "search.f_from", "search.v_user"),
    (FilterKey::In, "hash", "search.f_in", "search.v_channel"),
    (FilterKey::Has, "search/attachment", "search.f_has", "search.v_has"),
    (FilterKey::Mentions, "search/at", "search.f_mentions", "search.v_user"),
];

fn history_pills<H: SearchHost>(app: &H, q: &str) -> gpui::Div {
    let mut row = div().flex().items_center().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).whitespace_nowrap().overflow_hidden();
    let pill = || div().py(z(3.)).bg(tk(idx::BACKGROUND_MOD_STRONG));
    for seg in history_segments(q) {
        row = match seg {
            HistorySeg::Text(t) => row.child(div().mr(z(8.)).child(t)),
            HistorySeg::Filter { key, value } => {
                let label: SharedString = sq::token(key).into();
                let user = matches!(key, FilterKey::From | FilterKey::Mentions)
                    .then(|| {
                        let n = value.to_lowercase();
                        app.search_user_named(&n)
                    })
                    .flatten();
                let mut answer = pill().pl(z(2.)).pr(z(6.)).mr(z(8.)).rounded_r(z(4.)).flex().items_center().gap(z(4.));
                if let Some(u) = user {
                    answer = answer.child(avatar(Some(u), 16.));
                }
                row.child(pill().pl(z(6.)).pr(z(2.)).rounded_l(z(4.)).child(label)).child(answer.child(value))
            }
        };
    }
    row
}

fn answer_lead<H: SearchHost>(app: &H, lead: &AnswerLead) -> Option<AnyElement> {
    Some(match lead {
        AnswerLead::User(id) => avatar(app.user(*id), 20.),
        AnswerLead::Dm(ch) => avatar(app.dm_peer(*ch), 20.),
        AnswerLead::Channel(kind) => {
            gpui::svg().path(app.channel_kind_svg(*kind)).flex_none().size(z(20.)).text_color(tk(idx::TEXT_MUTED)).into_any_element()
        }
        AnswerLead::Glyph(g) => named(g, 20., tk(idx::TEXT_MUTED)).into_any_element(),
        AnswerLead::None => return None,
    })
}

fn answer_label(a: &Answer) -> AnyElement {
    let base = || div().text_size(z(14.)).line_height(z(18.));
    match (&a.lead, &a.sub) {
        (AnswerLead::User(_), Some(sub)) => div()
            .flex()
            .gap(z(3.))
            .min_w_0()
            .child(base().font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_DEFAULT)).child(a.label.clone()))
            .child(base().font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_SUBTLE)).child(sub.clone()))
            .into_any_element(),
        (AnswerLead::Channel(_) | AnswerLead::Dm(_), _) => base().font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).child(a.label.clone()).into_any_element(),
        _ => base().font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_STRONG)).child(a.label.clone()).into_any_element(),
    }
}

fn answers_body<H: SearchHost>(app: &H, key: FilterKey, list: &[Answer], selected: usize, cx: &mut Context<H>) -> gpui::Div {
    let title = sq::group_title(key);
    let header = if title.is_empty() { div().h(z(8.)) } else { group_header(title) };
    let mut group = div().flex().flex_col().gap(z(4.)).child(header);
    for (i, a) in list.iter().enumerate() {
        let value = a.value.clone();
        group = group.child(
            option_row(("search-answer", i))
                .when(i == selected, |d| d.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
                .on_click(cx.listener(move |a, _, w, cx| pick_answer(a, &value, w, cx)))
                .map(|d| phoenix_ui_kit::a11y::option(d, i == selected, || match &a.sub {
                    Some(sub) if *sub != a.label => format!("{}, {sub}", a.label).into(),
                    _ => a.label.clone(),
                }))
                .children(answer_lead(app, &a.lead).map(|l| div().flex_none().mr(z(8.)).child(l)))
                .child(answer_label(a)),
        );
    }
    group
}

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Answer(String),
    SearchFor,
    Filter(FilterKey),
    MoreFilters(bool),
    Cross(FilterKey, Answer),
    FindIn(String, SharedString),
    History(String),
}

enum Item {
    Row(Row),
    Group { title: SharedString, clear: bool, rows: Vec<Row> },
}

enum Layout {
    Answers(FilterKey, Vec<Answer>),
    Calendar(PendingFilter),
    Hidden,
    Items(Vec<Item>),
}

impl Layout {
    fn rows(&self) -> Vec<Row> {
        match self {
            Self::Answers(_, list) => list.iter().map(|a| Row::Answer(a.value.clone())).collect(),
            Self::Items(items) => items
                .iter()
                .flat_map(|i| match i {
                    Item::Row(r) => vec![r.clone()],
                    Item::Group { rows, .. } => rows.clone(),
                })
                .collect(),
            Self::Calendar(_) | Self::Hidden => Vec::new(),
        }
    }

    fn first_selected(&self) -> Option<usize> {
        matches!(self, Self::Answers(..)).then_some(0)
    }
}

fn filter_rows(skip_in: bool) -> Vec<Row> {
    FILTERS.iter().filter(|(k, ..)| !(skip_in && *k == FilterKey::In)).map(|(k, ..)| Row::Filter(*k)).chain([Row::MoreFilters(true)]).collect()
}

fn popout_layout<H: SearchHost>(app: &H, raw: &str, cx: &App) -> Layout {
    let keys = sq::keys();
    if let Some(p) = pending_filter(raw, &keys) {
        if p.key.is_date() {
            return Layout::Calendar(p);
        }
        let list = app.search_answers(p.key, &p.partial);
        return if list.is_empty() { Layout::Hidden } else { Layout::Answers(p.key, list) };
    }
    let dm = app.selected_guild().is_none() && app.selected_channel().is_some();
    let all_dms = dm && app.search_cross_dm();
    let skip_in = dm && !all_dms;
    let filters = || Item::Group { title: phoenix_i18n::t!("search.filters"), clear: false, rows: filter_rows(skip_in) };
    let mut items = Vec::new();
    if raw.trim().is_empty() {
        if all_dms && let Some(cur) = app.selected_channel() {
            let tag = app.dm_tag(cur);
            items.push(Item::Row(Row::FindIn(format!("{}{}", sq::token(FilterKey::In), quote(&tag)), tag)));
        }
        items.push(filters());
        let history = cx.try_global::<SearchHistory>().map(|h| h.0.clone()).unwrap_or_default();
        if !history.is_empty() {
            items.push(Item::Group { title: phoenix_i18n::t!("search.history"), clear: true, rows: history.into_iter().map(Row::History).collect() });
        }
        return Layout::Items(items);
    }
    items.push(Item::Row(Row::SearchFor));
    let cross = sq::free_word(raw, &keys).map(|(_, w)| app.search_cross_answers(&w, skip_in)).unwrap_or_default();
    if cross.is_empty() {
        items.push(filters());
    } else {
        items.push(Item::Row(Row::MoreFilters(false)));
        for (k, list) in cross {
            items.push(Item::Group { title: sq::group_title(k), clear: false, rows: list.into_iter().map(|a| Row::Cross(k, a)).collect() });
        }
    }
    Layout::Items(items)
}

fn set_and_submit<H: SearchHost>(app: &mut H, q: String, window: &mut Window, cx: &mut Context<H>) {
    let Some(inp) = cx.global::<Search>().0.as_ref().map(|s| s.input.clone()) else { return };
    inp.update(cx, |s, cx| s.set_value(q, window, cx));
    submit(app, cx);
}

fn activate<H: SearchHost>(app: &mut H, row: Row, window: &mut Window, cx: &mut Context<H>) {
    match row {
        Row::Answer(v) => pick_answer(app, &v, window, cx),
        Row::SearchFor => submit(app, cx),
        Row::Filter(k) => add_filter(k, window, cx),
        Row::MoreFilters(_) => app.open_search_filters(window, cx),
        Row::Cross(k, a) => pick_cross(k, &a.value, window, cx),
        Row::FindIn(q, _) | Row::History(q) => set_and_submit(app, q, window, cx),
    }
}

fn pick_cross<H: SearchHost>(key: FilterKey, value: &str, window: &mut Window, cx: &mut Context<H>) {
    let Some(input) = cx.try_global::<Search>().and_then(|s| s.0.as_ref()).map(|s| s.input.clone()) else { return };
    let text = input.read(cx).value().to_string();
    let Some((start, _)) = sq::free_word(&text, &sq::keys()) else { return };
    let next = sq::replace_word(&text, start, key, value);
    input.update(cx, |s, cx| {
        s.set_value(next, window, cx);
        s.focus(window, cx);
    });
    cx.notify();
}

fn pick_date<H: SearchHost>(app: &mut H, d: NaiveDate, window: &mut Window, cx: &mut Context<H>) {
    let Some(input) = cx.try_global::<Search>().and_then(|s| s.0.as_ref()).map(|s| s.input.clone()) else { return };
    let text = input.read(cx).value().to_string();
    let Some(p) = pending_filter(&text, &sq::keys()) else { return };
    let next = complete_filter(&text, &p, &d.format("%Y-%m-%d").to_string());
    if let Some(s) = cx.global_mut::<Search>().0.as_mut() {
        s.cal = None;
    }
    input.update(cx, |s, cx| s.set_value(next, window, cx));
    submit(app, cx);
}

fn date_popout<H: SearchHost>(p: &PendingFilter, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let today = chrono::Local::now().date_naive();
    let first = |d: NaiveDate| d.with_day(1).unwrap_or(d);
    let start = p.start;
    let month = cx.try_global::<Search>().and_then(|s| s.0.as_ref()).and_then(|s| s.cal).filter(|(at, _)| *at == start).map_or(first(today), |(_, m)| m);
    let (y, m, d) = MIN_SEARCH_DATE;
    let spec = crate::filters::CalSpec { key: "popout".into(), month, selected: today, min: NaiveDate::from_ymd_opt(y, m, d), six: true, width: 356. };
    let on_month: crate::filters::OnMonth = std::rc::Rc::new(move |to: NaiveDate, cx: &mut App| {
        if let Some(s) = cx.global_mut::<Search>().0.as_mut() {
            s.cal = Some((start, to));
        }
    });
    let on_day: crate::filters::OnDay<H> = std::rc::Rc::new(|d: NaiveDate, a: &mut H, w: &mut Window, cx: &mut Context<H>| pick_date(a, d, w, cx));
    crate::filters::calendar_box(spec, on_month, on_day, cx)
}

fn cross_row<H: SearchHost>(app: &H, key: FilterKey, a: &Answer) -> Vec<AnyElement> {
    let glyph = match key {
        FilterKey::Mentions => "search/at",
        FilterKey::In => "hash",
        _ => "search/user",
    };
    let token: SharedString = sq::token(key).into();
    let body = match &a.lead {
        AnswerLead::User(id) => {
            let user = app.user(*id);
            two_line(
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .child(avatar(user, 16.))
                .child(text_14(FontWeight::SEMIBOLD, idx::TEXT_DEFAULT, a.label.clone()))
                .into_any_element(),
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .child(text_14(FontWeight::SEMIBOLD, idx::TEXT_SUBTLE, token))
                .child(text_14(FontWeight::MEDIUM, idx::TEXT_MUTED, a.sub.clone().unwrap_or_default()))
                .into_any_element(),
            )
        }
        lead => {
            let icon = match lead {
                AnswerLead::Channel(kind) => {
                    gpui::svg().path(app.channel_kind_svg(*kind)).flex_none().size(z(14.)).mr(z(4.)).text_color(tk(idx::TEXT_DEFAULT)).into_any_element()
                }
                AnswerLead::Dm(ch) => div().flex_none().mr(z(4.)).child(avatar(app.dm_peer(*ch), 16.)).into_any_element(),
                _ => div().into_any_element(),
            };
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .min_w_0()
                .child(text_14(FontWeight::MEDIUM, idx::TEXT_STRONG, token))
                .child(div().flex().items_center().min_w_0().child(icon).child(text_14(FontWeight::SEMIBOLD, idx::TEXT_STRONG, a.label.clone()).truncate()))
        }
    };
    vec![row_lead(glyph).into_any_element(), body.into_any_element()]
}

fn row_el<H: SearchHost>(app: &H, row: &Row, ix: usize, selected: bool, query: &str, cx: &mut Context<H>) -> AnyElement {
    let base = option_row(("search-row", ix)).when(selected, |d| d.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)));
    let picked = row.clone();
    let base = base.on_click(cx.listener(move |a, _, w, cx| activate(a, picked.clone(), w, cx)));
    let children: Vec<AnyElement> = match row {
        Row::Answer(_) => Vec::new(),
        Row::SearchFor => vec![
            row_lead("search").into_any_element(),
            div()
                .flex()
                .gap(z(4.))
                .child(text_14(FontWeight::MEDIUM, idx::TEXT_STRONG, phoenix_i18n::t!("search.search_for")))
                .child(text_14(FontWeight::SEMIBOLD, idx::TEXT_STRONG, query.to_owned()).mr(z(8.)))
                .into_any_element(),
        ],
        Row::Filter(k) => {
            let (glyph, label, value) = FILTERS.iter().find(|(f, ..)| f == k).map_or(("search", "", ""), |(_, g, l, v)| (*g, *l, *v));
            vec![
                row_lead(glyph).into_any_element(),
                two_line(
                    text_14(FontWeight::MEDIUM, idx::TEXT_STRONG, phoenix_i18n::t!(label)).into_any_element(),
                    div()
                        .flex()
                        .gap(z(4.))
                        .child(text_14(FontWeight::SEMIBOLD, idx::TEXT_SUBTLE, sq::token(*k)))
                        .child(text_14(FontWeight::MEDIUM, idx::TEXT_MUTED, phoenix_i18n::t!(value)))
                        .into_any_element(),
                )
                .into_any_element(),
            ]
        }
        Row::MoreFilters(true) => vec![
            row_lead("inbox/filter").into_any_element(),
            two_line(
                text_14(FontWeight::MEDIUM, idx::TEXT_STRONG, phoenix_i18n::t!("search.f_more")).into_any_element(),
                text_14(FontWeight::MEDIUM, idx::TEXT_MUTED, phoenix_i18n::t!("search.v_more")).into_any_element(),
            )
            .into_any_element(),
        ],
        Row::MoreFilters(false) => {
            vec![row_lead("inbox/filter").into_any_element(), text_14(FontWeight::MEDIUM, idx::TEXT_STRONG, phoenix_i18n::t!("search.f_add")).into_any_element()]
        }
        Row::Cross(k, a) => cross_row(app, *k, a),
        Row::FindIn(_, tag) => vec![
            row_lead("search").into_any_element(),
            text_14(FontWeight::MEDIUM, idx::TEXT_STRONG, phoenix_i18n::t!("search.find_in", name = tag.clone())).into_any_element(),
        ],
        Row::History(q) => vec![row_lead("search").into_any_element(), history_pills(app, q).into_any_element()],
    };
    base.map(|d| phoenix_ui_kit::a11y::option(d, selected, || row_label(row, query))).children(children).into_any_element()
}

fn row_label(row: &Row, query: &str) -> SharedString {
    let join = |parts: &[&str]| SharedString::from(parts.join(" "));
    match row {
        Row::Answer(v) => v.clone().into(),
        Row::SearchFor => join(&[&phoenix_i18n::t!("search.search_for"), query]),
        Row::Filter(k) => {
            let (label, value) = FILTERS.iter().find(|(f, ..)| f == k).map_or(("", ""), |(_, _, l, v)| (*l, *v));
            join(&[&phoenix_i18n::t!(label), &sq::token(*k), &phoenix_i18n::t!(value)])
        }
        Row::MoreFilters(true) => join(&[&phoenix_i18n::t!("search.f_more"), &phoenix_i18n::t!("search.v_more")]),
        Row::MoreFilters(false) => phoenix_i18n::t!("search.f_add"),
        Row::Cross(k, a) => join(&[&sq::token(*k), &a.label]),
        Row::FindIn(_, tag) => phoenix_i18n::t!("search.find_in", name = tag.clone()),
        Row::History(q) => q.clone().into(),
    }
}

pub fn options_popout<H: SearchHost>(app: &H, input: Entity<InputState>, error: Option<SharedString>, loading: bool, cx: &mut Context<H>) -> AnyElement {
    let raw = input.read(cx).value().to_string();
    let shape = popout_layout(app, &raw, cx);
    let stored = cx.try_global::<Search>().and_then(|s| s.0.as_ref()).filter(|s| s.ac.0 == raw).map(|s| s.ac.1);
    let selected = stored.unwrap_or_else(|| shape.first_selected());
    let mut body = div().flex().flex_col();
    match shape {
        Layout::Calendar(p) => {
            let cal = date_popout(&p, cx);
            return popout_frame(input, div().child(cal), false, cx);
        }
        Layout::Answers(key, list) => {
            let sel = selected.unwrap_or(0).min(list.len() - 1);
            body = body.child(answers_body(app, key, &list, sel, cx));
        }
        Layout::Hidden => {
            if error.is_none() && !loading {
                return div().absolute().top_0().left_0().right_0().bottom_0().child(live_bar(&input, true, cx)).into_any_element();
            }
        }
        Layout::Items(items) => {
            let query = raw.trim().to_owned();
            let mut n = 0;
            for item in items {
                match item {
                    Item::Row(r) => {
                        body = body.child(row_el(app, &r, n, selected == Some(n), &query, cx));
                        n += 1;
                    }
                    Item::Group { title, clear, rows } => {
                        if n > 0 {
                            body = body.child(divider());
                        }
                        let mut header = group_header(title);
                        if clear {
                            header = header.child(
                                div()
                                    .id("search-clear-history")
                                    .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("search.clear_history")))
                                    .cursor_pointer()
                                    .child(named("chat/trash", 18., tk(idx::TEXT_SUBTLE)))
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.default_global::<SearchHistory>().0.clear();
                                        cx.notify();
                                    })),
                            );
                        }
                        let mut group = div().flex().flex_col().gap(z(4.)).child(header);
                        for r in rows {
                            group = group.child(row_el(app, &r, n, selected == Some(n), &query, cx));
                            n += 1;
                        }
                        body = body.child(group);
                    }
                }
            }
        }
    }
    if let Some(e) = error {
        body = body.child(div().px(z(8.)).pt(z(8.)).text_size(z(14.)).text_color(tk(idx::TEXT_FEEDBACK_CRITICAL)).child(e));
    }
    if loading {
        body = body.child(div().px(z(8.)).pt(z(8.)).text_size(z(14.)).text_color(tk(idx::TEXT_MUTED)).child(phoenix_i18n::t!("search.searching")));
    }
    popout_frame(input, body, true, cx)
}

fn popout_frame<H: SearchHost>(input: Entity<InputState>, body: gpui::Div, pad: bool, cx: &mut Context<H>) -> AnyElement {
    let bar = live_bar(&input, true, cx);
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .child(bar)
        .child(
            div()
                .id("search-popout")
                .debug_selector(|| "search-options-popout".into()).tag(|| "search-options-popout".into())
                .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Dialog, || phoenix_i18n::t!("search.placeholder")))
                .on_mouse_down_out(cx.listener(|a, ev: &gpui::MouseDownEvent, w, cx| {
                    let bar = gpui::Bounds::new(
                        gpui::point(w.viewport_size().width - z(8. + 244.), z(layout::TITLE_BAR_H + 8.)),
                        gpui::size(z(244.), z(32.)),
                    );
                    if !bar.contains(&ev.position) && !crate::filters::is_open(cx) {
                        set_idle(a, w, cx);
                    }
                }))
                .absolute()
                .top(z(layout::TITLE_BAR_H + layout::HEADER_H))
                .right(z(12.))
                .w(z(356.))
                .when(pad, |d| d.px(z(8.)).py(z(12.)))
                .when(!pad, |d| d.overflow_hidden())
                .rounded(z(8.))
                .border_1()
                .border_color(tk(idx::BORDER_SUBTLE))
                .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
                .shadow(phoenix_ui_kit::shadow::popout_shadow())
                .occlude()
                .child(body),
        )
        .into_any_element()
}

