use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_api::{models::Snowflake, rest::guild_manage::AdminCall};
use serde_json::Value;

use super::{
    State,
    kit::{self, Cx, text},
    with_state,
};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_model::Id;
use phoenix_ui_kit::controls::BtnKind;
use crate::host::sf;
use crate::host::ModalsHost;
use phoenix_backend::backend::Backend as _;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sort {
    #[default]
    JoinedDesc,
    JoinedAsc,
    NameAsc,
    NameDesc,
}

impl Sort {
    pub fn next(self, col: u8) -> Self {
        match (col, self) {
            (0, Sort::NameAsc) => Sort::NameDesc,
            (0, _) => Sort::NameAsc,
            (_, Sort::JoinedDesc) => Sort::JoinedAsc,
            _ => Sort::JoinedDesc,
        }
    }
}

pub struct Row {
    pub id: u64,
    pub name: SharedString,
    pub tag: SharedString,
    pub joined: Option<i64>,
    pub created: i64,
    pub roles: Vec<u64>,
}

pub const SEARCH_LIMIT: u32 = 250;

fn is_snowflake(t: &str) -> bool {
    (17..=20).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filters {
    pub flags: [bool; 4],
    pub roles: Vec<u64>,
    pub joined: usize,
    pub open: Option<u8>,
}

pub const UNUSUAL_DM_WINDOW_MS: u64 = 2 * 86_400_000;
pub const JOIN_OPTIONS: [(&str, u64); 7] = [
    ("gs.members.join_all", 0),
    ("gs.members.join_1h", 3_600_000),
    ("gs.members.join_24h", 86_400_000),
    ("gs.members.join_7d", 7 * 86_400_000),
    ("gs.members.join_2w", 14 * 86_400_000),
    ("gs.members.join_4w", 28 * 86_400_000),
    ("gs.members.join_3m", 0),
];
pub const FLAG_LABELS: [&str; 4] = ["gs.members.flag_dm", "gs.members.flag_timeout", "gs.members.flag_account", "gs.members.flag_quarantine"];

pub fn join_after(option: usize, now_ms: u64) -> Option<u64> {
    match option {
        0 => None,
        6 => {
            use chrono::TimeZone;
            let now = chrono::Local.timestamp_millis_opt(now_ms as i64).single()?;
            Some(now.checked_sub_months(chrono::Months::new(3))?.timestamp_millis() as u64)
        }
        i => JOIN_OPTIONS.get(i).map(|o| now_ms.saturating_sub(o.1)),
    }
}

pub fn filtered_body(query: &str, sort: Sort, f: &Filters, now_ms: u64) -> Value {
    let mut b = search_body(query, sort);
    let mut sig = serde_json::Map::new();
    if f.flags[0] {
        sig.insert("unusual_dm_activity_until".into(), serde_json::json!({ "range": { "gte": now_ms.saturating_sub(UNUSUAL_DM_WINDOW_MS) } }));
    }
    if f.flags[1] {
        sig.insert("communication_disabled_until".into(), serde_json::json!({ "range": { "gte": now_ms } }));
    }
    if f.flags[2] {
        sig.insert("unusual_account_activity".into(), Value::Bool(true));
    }
    if f.flags[3] {
        sig.insert("automod_quarantined_username".into(), Value::Bool(true));
    }
    if !sig.is_empty() {
        b["or_query"]["safety_signals"] = Value::Object(sig);
    }
    if !f.roles.is_empty() {
        b["and_query"]["role_ids"] = serde_json::json!({ "and_query": f.roles.iter().map(|r| r.to_string()).collect::<Vec<_>>() });
    }
    if let Some(after) = join_after(f.joined, now_ms) {
        b["and_query"]["guild_joined_at"] = serde_json::json!({ "range": { "gte": after } });
    }
    b
}

pub fn retry_after(v: &Value) -> Option<f64> {
    if v.get("members").is_some() {
        return None;
    }
    v.get("retry_after")?.as_f64()
}

fn filter_bar<H: ModalsHost>(s: &State, cx: &mut Cx<H>) -> AnyElement {
    let f = &s.mfilters;
    let mut roles: Vec<(u64, String)> = s.list("roles").iter().filter(|r| kit::n(r, "id") != s.guild.0).map(|r| (kit::n(r, "id"), kit::s(r, "name"))).collect();
    roles.sort_by_key(|r| std::cmp::Reverse(r.0));
    let names: Vec<String> = roles.iter().filter(|(id, _)| f.roles.contains(id)).map(|(_, n)| n.clone()).collect();
    let n_flags = f.flags.iter().filter(|b| **b).count();
    let flags_label: SharedString = if n_flags == 0 { phoenix_i18n::t!("gs.members.flags") } else { format!("{} ({n_flags})", phoenix_i18n::t!("gs.members.flags")).into() };
    let roles_label: SharedString = if names.is_empty() { phoenix_i18n::t!("gs.members.roles_filter") } else { names.join(", ").into() };
    let join_label: SharedString = if f.joined == 0 { phoenix_i18n::t!("gs.members.col_joined") } else { phoenix_i18n::t!(JOIN_OPTIONS[f.joined].0) };
    let toggle = |n: u8| move |_: &mut H, _: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut gpui::Context<H>| {
        with_state(|s| s.mfilters.open = if s.mfilters.open == Some(n) { None } else { Some(n) });
        cx.notify();
    };
    let boxed = |id: &'static str, title: SharedString, label: SharedString, n: u8, cx: &mut Cx<H>| div().relative().w(z(220.)).child(kit::select_box(id, text(label.clone(), 14., 18., FontWeight::MEDIUM, idx::TEXT_DEFAULT).truncate().into_any_element(), f.open == Some(n)).h(z(32.)).a11y_combo(|| phoenix_ui_kit::a11y::titled(&title, &label), || label.clone()).on_click(cx.listener(toggle(n))));
    let mut flags_box = boxed("ss-mf-flags", phoenix_i18n::t!("gs.members.flags"), flags_label, 0, cx);
    if f.open == Some(0) {
        let rows = FLAG_LABELS
            .iter()
            .enumerate()
            .map(|(i, k)| {
                prune_option(("ss-mf-flag", i), phoenix_i18n::t!(*k), f.flags[i], true)
                    .on_click(cx.listener(move |a, _, _, cx| {
                        with_state(|s| s.mfilters.flags[i] = !s.mfilters.flags[i]);
                        super::reload(a, "msearch", cx);
                    }))
                    .into_any_element()
            })
            .collect();
        flags_box = flags_box.child(prune_list("ss-mf-flags-list", rows));
    }
    let mut roles_box = boxed("ss-mf-roles", phoenix_i18n::t!("gs.members.roles_filter"), roles_label, 1, cx);
    if f.open == Some(1) {
        let rows = roles
            .iter()
            .enumerate()
            .map(|(i, (id, n))| {
                let id = *id;
                prune_option(("ss-mf-role", i), n.clone().into(), f.roles.contains(&id), true)
                    .on_click(cx.listener(move |a, _, _, cx| {
                        with_state(|s| {
                            let r = &mut s.mfilters.roles;
                            if let Some(p) = r.iter().position(|x| *x == id) {
                                r.remove(p);
                            } else {
                                r.push(id);
                            }
                        });
                        super::reload(a, "msearch", cx);
                    }))
                    .into_any_element()
            })
            .collect();
        roles_box = roles_box.child(prune_list("ss-mf-roles-list", rows));
    }
    let mut join_box = boxed("ss-mf-join", phoenix_i18n::t!("gs.members.col_joined"), join_label, 2, cx);
    if f.open == Some(2) {
        let rows = JOIN_OPTIONS
            .iter()
            .enumerate()
            .map(|(i, (k, _))| {
                prune_option(("ss-mf-join-opt", i), phoenix_i18n::t!(*k), f.joined == i, false)
                    .on_click(cx.listener(move |a, _, _, cx| {
                        with_state(|s| {
                            s.mfilters.joined = i;
                            s.mfilters.open = None;
                        });
                        super::reload(a, "msearch", cx);
                    }))
                    .into_any_element()
            })
            .collect();
        join_box = join_box.child(prune_list("ss-mf-join-list", rows));
    }
    div().flex().items_center().gap(z(8.)).child(flags_box).child(roles_box).child(join_box).into_any_element()
}

pub fn search_body(query: &str, sort: Sort) -> Value {
    let mut and = serde_json::Map::new();
    if query.chars().count() > 1 {
        let (ids, names): (Vec<&str>, Vec<&str>) = query.split(',').map(str::trim).partition(|t| is_snowflake(t));
        if !names.is_empty() {
            and.insert("usernames".into(), serde_json::json!({ "or_query": names }));
        }
        if !ids.is_empty() {
            and.insert("user_id".into(), serde_json::json!({ "or_query": ids }));
        }
    }
    let order = if sort == Sort::JoinedAsc { 2 } else { 1 };
    serde_json::json!({ "or_query": {}, "and_query": and, "sort": order, "limit": SEARCH_LIMIT })
}

pub fn search_rows(v: &Value, sort: Sort) -> Vec<Row> {
    let mut out: Vec<Row> = v
        .get("members")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let m = e.get("member")?;
            let u = m.get("user")?;
            let id = kit::n(u, "id");
            let nick = m.get("nick").and_then(Value::as_str).map(str::to_owned);
            Some(Row {
                id,
                name: nick.unwrap_or_else(|| kit::user_name(u).to_string()).into(),
                tag: kit::s(u, "username").into(),
                joined: m.get("joined_at").and_then(Value::as_str).and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map(|t| t.timestamp()),
                created: kit::snowflake_unix(id),
                roles: m.get("roles").and_then(Value::as_array).into_iter().flatten().filter_map(|r| r.as_str()?.parse().ok()).collect(),
            })
        })
        .collect();
    match sort {
        Sort::NameAsc => out.sort_by_key(|r| r.name.to_lowercase()),
        Sort::NameDesc => out.sort_by_key(|r| std::cmp::Reverse(r.name.to_lowercase())),
        _ => {}
    }
    out
}

pub fn rows<H: ModalsHost>(app: &H, guild: Id, q: &str, sort: Sort) -> Vec<Row> {
    let q = q.trim().to_lowercase();
    let mut out: Vec<Row> = app
        .members(guild)
        .into_iter()
        .flatten()
        .map(|m| {
            let u = app.user(m.user);
            Row {
                id: m.user.0,
                name: m.nick.clone().or_else(|| u.map(|u| u.display_name.clone())).unwrap_or_else(|| m.user.0.to_string().into()),
                tag: u.map(|u| u.name.clone()).unwrap_or_default(),
                joined: m.joined_at,
                created: kit::snowflake_unix(m.user.0),
                roles: m.roles.iter().map(|r| r.0).collect(),
            }
        })
        .filter(|r| q.is_empty() || r.name.to_lowercase().contains(&q) || r.tag.to_lowercase().contains(&q) || r.id.to_string() == q)
        .collect();
    match sort {
        Sort::JoinedDesc => out.sort_by_key(|r| std::cmp::Reverse(r.joined.unwrap_or(0))),
        Sort::JoinedAsc => out.sort_by_key(|r| r.joined.unwrap_or(0)),
        Sort::NameAsc => out.sort_by_key(|r| r.name.to_lowercase()),
        Sort::NameDesc => out.sort_by_key(|r| std::cmp::Reverse(r.name.to_lowercase())),
    }
    out
}

fn ago(secs: i64) -> String {
    let now = phoenix_backend::reminders::now_unix() as i64;
    let d = (now - secs).max(0);
    let day = 86_400;
    if d < day {
        phoenix_i18n::t!("gs.members.today").to_string()
    } else if d < 30 * day {
        phoenix_i18n::t!("gs.members.days", n = d / day).to_string()
    } else if d < 365 * day {
        phoenix_i18n::t!("gs.members.months", n = d / (30 * day)).to_string()
    } else {
        phoenix_i18n::t!("gs.members.years", n = d / (365 * day)).to_string()
    }
}

fn role_chip(s: &State, id: u64) -> Option<AnyElement> {
    let r = s.list("roles").iter().find(|r| kit::n(r, "id") == id)?;
    Some(
        div()
            .h(z(24.))
            .px(z(6.))
            .rounded(z(4.))
            .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
            .flex()
            .items_center()
            .gap(z(4.))
            .child(super::roles::circle(&super::roles::colors_of(r), 12.))
            .child(text(kit::s(r, "name"), 12., 16., FontWeight::MEDIUM, idx::TEXT_DEFAULT).truncate().max_w(z(120.)))
            .into_any_element(),
    )
}

fn col_head<H: ModalsHost>(id: (&'static str, usize), label: SharedString, sorted: Option<bool>, w: Option<f32>, cx: &mut Cx<H>) -> AnyElement {
    let col = id.1 as u8;
    let spoken = label.clone();
    div()
        .id(id)
        .when_some(w, |d, w| d.w(z(w)).flex_none())
        .when(w.is_none(), |d| d.flex_1().min_w_0())
        .flex()
        .items_center()
        .gap(z(4.))
        .cursor_pointer()
        .child(text(label, 12., 16., FontWeight::SEMIBOLD, idx::TEXT_SUBTLE))
        .when_some(sorted, |d, asc| d.child(gpui::svg().path(phoenix_theme::icons::path(if asc { "chevron-up" } else { "chevron" })).size(z(16.)).text_color(c(tok(idx::ICON_SUBTLE)))))
        .a11y_button(|| spoken.clone())
        .on_click(cx.listener(move |a, _, _, cx| {
            with_state(|s| s.member_sort = s.member_sort.next(col));
            super::reload(a, "msearch", cx);
        }))
        .into_any_element()
}

pub fn members<H: ModalsHost>(app: &H, s: &State, cx: &mut Cx<H>) -> AnyElement {
    let q = kit::input_value(s.inputs.get("member_search"), cx);
    let found = s.get("msearch").filter(|v| v.get("members").is_some());
    let list = match found {
        Some(v) => search_rows(v, s.member_sort),
        None => rows(app, s.guild, &q, s.member_sort),
    };
    let total = found.map(|v| kit::n(v, "total_result_count") as usize).unwrap_or_else(|| app.members(s.guild).map_or(0, <[_]>::len));
    let sort = s.member_sort;
    let head = div()
        .h(z(36.))
        .px(z(16.))
        .flex()
        .items_center()
        .gap(z(16.))
        .border_b_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .child(col_head(("ss-mcol", 0), phoenix_i18n::t!("gs.members.col_name"), matches!(sort, Sort::NameAsc | Sort::NameDesc).then_some(sort == Sort::NameAsc), None, cx))
        .child(col_head(("ss-mcol", 1), phoenix_i18n::t!("gs.members.col_joined"), matches!(sort, Sort::JoinedAsc | Sort::JoinedDesc).then_some(sort == Sort::JoinedAsc), Some(110.), cx))
        .child(div().w(z(110.)).flex_none().child(text(phoenix_i18n::t!("gs.members.col_age"), 12., 16., FontWeight::SEMIBOLD, idx::TEXT_SUBTLE)))
        .child(div().w(z(160.)).flex_none().child(text(phoenix_i18n::t!("gs.members.col_roles"), 12., 16., FontWeight::SEMIBOLD, idx::TEXT_SUBTLE)))
        .child(div().w(z(32.)).flex_none());
    let mut body = div().flex().flex_col();
    for (i, r) in list.iter().take(200).enumerate() {
        let u = app.user(Id(r.id));
        let raw = found.and_then(|v| v.get("members")?.as_array()?.iter().find(|e| e.get("member").and_then(|m| m.get("user")).is_some_and(|u| kit::n(u, "id") == r.id))).and_then(|e| e.get("member")?.get("user"));
        let uid = r.id;
        let mut roles = div().w(z(160.)).flex_none().flex().gap(z(4.)).overflow_hidden();
        for rid in r.roles.iter().take(2) {
            if let Some(ch) = role_chip(s, *rid) {
                roles = roles.child(ch);
            }
        }
        if r.roles.len() > 2 {
            roles = roles.child(text(format!("+{}", r.roles.len() - 2), 12., 16., FontWeight::MEDIUM, idx::TEXT_SUBTLE));
        }
        let guild = s.guild;
        body = body.child(
            div()
                .id(("ss-member", i))
                .relative()
                .h(z(56.))
                .px(z(16.))
                .flex()
                .items_center()
                .gap(z(16.))
                .border_b_1()
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(z(12.))
                        .child(match (u, raw) {
                            (None, Some(raw)) => kit::avatar(kit::user_avatar(raw, 64), 32.).into_any_element(),
                            _ => phoenix_ui_kit::avatar::avatar(u, 32.).into_any_element(),
                        })
                        .child(div().flex().flex_col().min_w_0().child(text(r.name.clone(), 14., 18., FontWeight::SEMIBOLD, idx::TEXT_STRONG).truncate()).child(text(r.tag.clone(), 12., 16., FontWeight::NORMAL, idx::TEXT_SUBTLE).truncate())),
                )
                .child(text(r.joined.map(ago).unwrap_or_default(), 14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT).w(z(110.)).flex_none())
                .child(text(ago(r.created), 14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT).w(z(110.)).flex_none())
                .child(roles)
                .child(
                    kit::icon_btn(("ss-member-more", i), "more-vertical", 32., 16., false).a11y_button(|| phoenix_i18n::t!("header.more")).on_click(move |ev, w, cx| {
                        cx.stop_propagation();
                        (super::hooks::get().user_menu)(Id(uid), Some(guild), ev.position(), w)
                    }),
                )
                .on_mouse_down(gpui::MouseButton::Right, move |ev, w, cx| {
                    cx.stop_propagation();
                    (super::hooks::get().user_menu)(Id(uid), Some(guild), ev.position, w)
                }),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap(z(16.))
        .child(kit::page_head(phoenix_i18n::t!("menu.gs.members"), Some(phoenix_i18n::t!("gs.members.desc", n = total))))
        .child(div().flex().items_center().gap(z(16.)).child(kit::search_box(s.inputs.get("member_search")).flex_1()).child(kit::critical_secondary("ss-members-prune", phoenix_i18n::t!("gs.members.prune")).h(z(32.)).px(z(12.)).on_click(cx.listener(|_, _, _, cx| {
            with_state(|s| s.prune = Some(Prune::default()));
            cx.notify();
        }))))
        .child(filter_bar(s, cx))
        .when(s.get("msearch").and_then(retry_after).is_some(), |d| d.child(text(phoenix_i18n::t!("gs.members.indexing"), 14., 18., FontWeight::NORMAL, idx::TEXT_MUTED)))
        .child(div().rounded(z(8.)).border_1().border_color(c(tok(idx::BORDER_SUBTLE))).flex().flex_col().child(head).child(body))
        .into_any_element()
}

pub fn member_calls(guild: Id, user: u64) -> [AdminCall; 2] {
    [AdminCall::Kick { guild: sf(guild), user: Snowflake(user) }, AdminCall::Ban { guild: sf(guild), user: Snowflake(user), delete_message_seconds: 0 }]
}

pub fn invite_rows(list: &[Value]) -> Vec<&Value> {
    let mut v: Vec<&Value> = list.iter().collect();
    v.sort_by_key(|i| std::cmp::Reverse(kit::s(i, "created_at")));
    v
}

fn expires(inv: &Value) -> SharedString {
    if inv.get("expires_at").and_then(Value::as_str).is_none() && kit::n(inv, "max_age") == 0 {
        return "∞".into();
    }
    let at = inv.get("expires_at").and_then(Value::as_str).and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map(|t| t.timestamp()).unwrap_or(0);
    let left = at - phoenix_backend::reminders::now_unix() as i64;
    if left <= 0 {
        return phoenix_i18n::t!("gs.inv.expired");
    }
    let (d, h, m) = (left / 86_400, (left % 86_400) / 3600, (left % 3600) / 60);
    format!("{d:02}:{h:02}:{m:02}").into()
}

pub fn invites<H: ModalsHost>(app: &H, s: &State, cx: &mut Cx<H>) -> AnyElement {
    let list = invite_rows(s.list("invites"));
    let head = div()
        .flex()
        .pb(z(12.))
        .child(text(phoenix_i18n::t!("gs.inv.host"), 16., 20., FontWeight::MEDIUM, idx::TEXT_DEFAULT).w(z(193.4)))
        .child(text(phoenix_i18n::t!("gs.inv.code"), 16., 20., FontWeight::MEDIUM, idx::TEXT_DEFAULT).w(z(155.)))
        .child(text(phoenix_i18n::t!("gs.inv.uses"), 16., 20., FontWeight::MEDIUM, idx::TEXT_DEFAULT).w(z(98.2)))
        .child(text(phoenix_i18n::t!("gs.inv.expires"), 16., 20., FontWeight::MEDIUM, idx::TEXT_DEFAULT).w(z(116.7)))
        .child(text(phoenix_i18n::t!("gs.inv.roles"), 16., 20., FontWeight::MEDIUM, idx::TEXT_DEFAULT).flex_1());
    let mut body = div().flex().flex_col();
    for (i, inv) in list.iter().enumerate() {
        let u = inv.get("inviter").cloned().unwrap_or(Value::Null);
        let ch = inv.get("channel").map(|c| kit::s(c, "name")).unwrap_or_default();
        let code = kit::s(inv, "code");
        let group: SharedString = format!("ss-inv-{code}").into();
        let revoke = AdminCall::DeleteInvite { code: code.clone() };
        let rid = code.clone();
        body = body.child(
            div()
                .id(("ss-inv", i))
                .group(group.clone())
                .relative()
                .h(z(62.))
                .flex()
                .items_center()
                .border_t_1()
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .child(
                    div()
                        .w(z(193.4))
                        .flex()
                        .items_center()
                        .gap(z(12.))
                        .child(kit::avatar(kit::user_avatar(&u, 64), 24.))
                        .child(div().flex().flex_col().min_w_0().child(text(kit::user_name(&u), 16., 20., FontWeight::NORMAL, idx::TEXT_STRONG).truncate()).child(text(format!("#{ch}"), 12., 16., FontWeight::NORMAL, idx::TEXT_SUBTLE).truncate())),
                )
                .child(text(code.clone(), 14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT).w(z(155.)).pl(z(16.)))
                .child(text(kit::n(inv, "uses").to_string(), 14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT).w(z(98.2)).pl(z(24.)))
                .child(text(expires(inv), 14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT).w(z(116.7)).pl(z(0.)))
                .child(div().flex_1())
                .child(
                    div()
                        .id(("ss-inv-revoke", i))
                        .absolute()
                        .right(z(-12.))
                        .size(z(24.))
                        .rounded_full()
                        .bg(c(tok(idx::BACKGROUND_FEEDBACK_CRITICAL)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .invisible()
                        .group_hover(group.clone(), |s| s.visible())
                        .cursor_pointer()
                        .child(gpui::svg().path(phoenix_theme::icons::path("close-small")).size(z(16.)).text_color(gpui::white()))
                        .a11y_button(|| phoenix_i18n::t!("common.delete"))
                        .on_click(cx.listener(move |a, _, _, cx| {
                            let code = rid.clone();
                            a.admin_toast(revoke.clone(), Some(phoenix_i18n::t!("gs.inv.revoked")), cx);
                            with_state(|s| {
                                if let Some(Value::Array(v)) = s.data.get_mut("invites") {
                                    v.retain(|i| kit::s(i, "code") != code);
                                }
                            });
                            cx.notify();
                        })),
                ),
        );
    }
    let guild = s.guild;
    let paused = app.backend().guild_features(guild).iter().any(|f| f == "INVITES_DISABLED");
    let pause = if paused {
        phoenix_ui_kit::controls::button("ss-inv-pause", phoenix_i18n::t!("gs.inv.resume"), BtnKind::Primary)
    } else {
        kit::critical_secondary("ss-inv-pause", phoenix_i18n::t!("gs.inv.pause")).h(z(40.)).px(z(16.)).text_size(z(14.))
    };
    div()
        .flex()
        .flex_col()
        .child(kit::h2(phoenix_i18n::t!("menu.gs.invites")))
        .child(text(phoenix_i18n::t!("gs.inv.desc"), 16., 20., FontWeight::MEDIUM, idx::TEXT_DEFAULT).mt(z(8.)))
        .child(
            div()
                .mt(z(40.))
                .mb(z(24.))
                .flex()
                .items_center()
                .gap(z(16.))
                .child(text(phoenix_i18n::t!("gs.inv.active"), 14., 18.7, FontWeight::MEDIUM, idx::TEXT_STRONG).flex_1())
                .child(pause.on_click(cx.listener(move |a, _, _, cx| {
                    let sec = a.security_state(guild);
                    with_state(|s| s.security = Some(sec));
                    cx.notify();
                })))
                .child(phoenix_ui_kit::controls::button("ss-inv-create", phoenix_i18n::t!("gs.inv.create"), BtnKind::Primary).on_click(cx.listener(move |a, _, _, cx| a.open_invite_people(guild, cx)))),
        )
        .child(head)
        .child(body)
        .into_any_element()
}

pub const BANS_PER_PAGE: usize = 100;

pub fn page_count(n: usize) -> usize {
    n.div_ceil(BANS_PER_PAGE).max(1)
}

fn page_button(id: (&'static str, usize), label: SharedString, active: bool) -> gpui::Stateful<gpui::Div> {
    let spoken = label.clone();
    div()
        .id(id)
        .a11y_button(|| spoken)
        .m(z(4.))
        .min_w(z(28.))
        .h(z(28.))
        .px(z(6.))
        .rounded(z(14.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_size(z(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .when(active, |d| d.bg(c(tok(idx::BRAND_500))).text_color(c(tok(idx::WHITE))))
        .when(!active, |d| d.text_color(c(tok(idx::TEXT_STRONG))).hover(|d| d.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))))
        .child(label)
}

pub fn bans<H: ModalsHost>(_app: &H, s: &State, cx: &mut Cx<H>) -> AnyElement {
    let q = kit::input_value(s.inputs.get("ban_search"), cx).to_lowercase();
    let all = s.list("bans");
    let shown: Vec<&Value> = all
        .iter()
        .filter(|b| {
            let u = b.get("user").cloned().unwrap_or(Value::Null);
            q.is_empty() || kit::user_name(&u).to_lowercase().contains(&q) || kit::s(&u, "username").to_lowercase().contains(&q) || kit::s(&u, "id") == q
        })
        .collect();
    let pages = page_count(shown.len());
    let page = s.ban_page.min(pages - 1);
    let mut list = div().flex().flex_col();
    for (i, b) in shown.iter().enumerate().skip(page * BANS_PER_PAGE).take(BANS_PER_PAGE) {
        let u = b.get("user").cloned().unwrap_or(Value::Null);
        let uid = kit::n(&u, "id");
        list = list.child(
            div()
                .id(("ss-ban", i))
                .a11y_button(|| kit::user_name(&u).into())
                .on_click(cx.listener(move |_, _, _, cx| {
                    with_state(|s| s.ban_open = Some(uid));
                    cx.notify();
                }))
                .h(z(56.))
                .mb(z(4.))
                .p(z(8.))
                .rounded(z(8.))
                .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                .flex()
                .items_center()
                .cursor_pointer()
                .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
                .child(kit::avatar(kit::user_avatar(&u, 80), 40.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .pl(z(8.))
                        .flex()
                        .flex_col()
                        .child(text(kit::user_name(&u), 16., 20., FontWeight::SEMIBOLD, idx::TEXT_STRONG).truncate())
                        .child(text(kit::s(&u, "username"), 14., 18., FontWeight::MEDIUM, idx::TEXT_DEFAULT).truncate()),
                ),
        );
    }
    let body: AnyElement = if shown.is_empty() && !s.pending.contains("bans") {
        text(phoenix_i18n::t!(if q.is_empty() { "gs.bans.empty" } else { "gs.bans.no_match" }), 14., 18., FontWeight::NORMAL, idx::TEXT_SUBTLE).into_any_element()
    } else {
        div()
            .h(z(760.))
            .p(z(8.))
            .rounded(z(12.))
            .border_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .bg(c(tok(idx::CARD_BACKGROUND_DEFAULT)))
            .child(div().id("ss-bans-scroll").size_full().overflow_y_scroll().pr(z(8.)).child(list))
            .into_any_element()
    };
    let mut pager = div().flex().items_center().justify_end().py(z(4.));
    if pages > 1 {
        pager = pager.child(page_button(("ss-ban-prev", 0), phoenix_i18n::t!("gs.bans.prev"), false).px(z(12.)).on_click(cx.listener(move |_, _, _, cx| {
            super::with_state(|s| s.ban_page = s.ban_page.saturating_sub(1));
            cx.notify();
        })));
        for n in 0..pages {
            pager = pager.child(page_button(("ss-ban-page", n), SharedString::from((n + 1).to_string()), n == page).on_click(cx.listener(move |_, _, _, cx| {
                super::with_state(|s| s.ban_page = n);
                cx.notify();
            })));
        }
        pager = pager.child(page_button(("ss-ban-next", 0), phoenix_i18n::t!("gs.bans.next"), false).px(z(12.)).on_click(cx.listener(move |_, _, _, cx| {
            super::with_state(|s| s.ban_page = (s.ban_page + 1).min(pages - 1));
            cx.notify();
        })));
    }
    let lead = phoenix_i18n::t!("gs.bans.desc_lead");
    let link = lead.len()..lead.len() + phoenix_i18n::t!("gs.bans.desc_link").len();
    let styled = gpui::StyledText::new(format!("{lead}{}.", phoenix_i18n::t!("gs.bans.desc_link"))).with_highlights([(link.clone(), gpui::HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() })]);
    let ent = cx.entity();
    let desc = div().mb(z(20.)).text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(gpui::InteractiveText::new("ss-bans-desc", styled).on_click(vec![link], move |_, _, cx| {
        let guild = with_state(|s| {
            s.section = super::section_index("menu.gs.safety");
            s.guild
        });
        if let Some(g) = guild {
            (super::hooks::get().open_dm_spam)(g);
        }
        ent.update(cx, |a, cx| {
            super::load(a, cx);
            cx.notify();
        });
    }));
    div()
        .pt(z(56.))
        .px(z(24.))
        .pb(z(24.))
        .flex()
        .flex_col()
        .gap(z(12.))
        .child(div().flex().flex_col().child(text(phoenix_i18n::t!("gs.bans.title"), 20., 24., FontWeight::SEMIBOLD, idx::TEXT_STRONG)).child(desc))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(8.))
                .child(div().flex_1().min_w_0().child(kit::search_box(s.inputs.get("ban_search"))))
                .child(phoenix_ui_kit::controls::button("ss-ban-search", phoenix_i18n::t!("gs.bans.search_btn"), BtnKind::Primary).on_click(cx.listener(|_, _, _, cx| {
                    super::with_state(|s| s.ban_page = 0);
                    cx.notify();
                }))),
        )
        .child(body)
        .child(pager)
        .into_any_element()
}

pub fn ban_modal<H: ModalsHost>(s: &State, user: u64, cx: &mut Cx<H>) -> Option<AnyElement> {
    let ban = s.list("bans").iter().find(|b| b.get("user").map(|u| kit::n(u, "id")) == Some(user))?.clone();
    let u = ban.get("user").cloned().unwrap_or(Value::Null);
    let reason = ban.get("reason").and_then(Value::as_str).filter(|r| !r.is_empty()).map(str::to_owned);
    let guild = s.guild;
    let ent = cx.entity();
    let close: phoenix_ui_kit::modal::Action = std::rc::Rc::new(move |_, cx| {
        with_state(|s| s.ban_open = None);
        ent.update(cx, |_, cx| cx.notify());
    });
    let body = div()
        .flex()
        .flex_col()
        .gap(z(4.))
        .child(text(phoenix_i18n::t!("gs.bans.reason"), 16., 20., FontWeight::MEDIUM, idx::TEXT_DEFAULT))
        .child(text(reason.map(SharedString::from).unwrap_or_else(|| phoenix_i18n::t!("gs.bans.no_reason")), 12., 16., FontWeight::MEDIUM, idx::TEXT_SUBTLE));
    let c2 = close.clone();
    let c3 = close.clone();
    let footer = div()
        .w_full()
        .flex()
        .justify_end()
        .gap(z(8.))
        .child(kit::critical_secondary("ss-ban-revoke", phoenix_i18n::t!("gs.bans.revoke")).h(z(40.)).px(z(16.)).on_click(cx.listener(move |a, _, w, cx| {
            c2(w, cx);
            a.blocked_write(phoenix_backend::guard::GuardedWrite::unban(guild.0, user), cx);
        })))
        .child(phoenix_ui_kit::controls::button("ss-ban-done", phoenix_i18n::t!("gs.bans.done"), BtnKind::Primary).on_click(move |_, w, cx| c3(w, cx)));
    Some(crate::card::card_with(440., kit::s(&u, "username").into(), None, body.into_any_element(), Some(footer.into_any_element()), close))
}

pub const PRUNE_DAYS: [u32; 2] = [7, 30];

#[derive(Clone, Debug, PartialEq)]
pub struct Prune {
    pub days: u32,
    pub roles: Vec<u64>,
    pub days_open: bool,
    pub roles_open: bool,
}

impl Default for Prune {
    fn default() -> Self {
        Self { days: PRUNE_DAYS[0], roles: Vec::new(), days_open: false, roles_open: false }
    }
}

impl Prune {
    pub fn count_call(&self, guild: Id) -> phoenix_api::rest::guild_server::ServerCall {
        let mut roles: Vec<u64> = self.roles.clone();
        roles.sort_unstable();
        phoenix_api::rest::guild_server::ServerCall::PruneCount { guild: sf(guild), days: self.days, roles: roles.into_iter().map(Snowflake).collect() }
    }

    pub fn write(&self, guild: Id) -> phoenix_backend::guard::GuardedWrite {
        phoenix_backend::guard::GuardedWrite::prune(guild.0, self.days, &self.roles)
    }

    pub fn toggle(&mut self, role: u64) {
        if let Some(i) = self.roles.iter().position(|r| *r == role) {
            self.roles.remove(i);
        } else {
            self.roles.push(role);
        }
    }
}

pub fn prunable_roles(roles: &[Value], guild: Id, mine: &[u64], owner: bool) -> Vec<(u64, String)> {
    let pos = |r: &Value| r.get("position").and_then(Value::as_i64).unwrap_or(0);
    let top = roles.iter().filter(|r| mine.contains(&kit::n(r, "id"))).map(pos).max().unwrap_or(0);
    let mut v: Vec<&Value> = roles
        .iter()
        .filter(|r| kit::n(r, "id") != guild.0 && !r.get("managed").and_then(Value::as_bool).unwrap_or(false) && (owner || pos(r) < top))
        .collect();
    v.sort_by_key(|r| (-pos(r), kit::n(r, "id")));
    v.into_iter().map(|r| (kit::n(r, "id"), kit::s(r, "name"))).collect()
}

fn prune_text(p: &Prune, count: Option<u64>) -> SharedString {
    let days = p.days.to_string();
    let members = count.map_or_else(|| "-1".to_owned(), |n| n.to_string());
    let one = |n: u64| phoenix_i18n::intl::plural(phoenix_i18n::locale(), n as f64) == "one" || (n == 0 && phoenix_i18n::locale().starts_with("fr"));
    let mp = match count {
        Some(n) => phoenix_i18n::t(if one(n) { "gs.prune.members_one" } else { "gs.prune.members_other" }, &[("n", &phoenix_i18n::number(n as i64))]),
        None => phoenix_i18n::t!("gs.prune.members_loading"),
    };
    let dp = phoenix_i18n::t(if one(u64::from(p.days)) { "gs.prune.days_one" } else { "gs.prune.days_other" }, &[("n", &days)]);
    let key = match (p.roles.is_empty(), count.is_some()) {
        (true, true) => "gs.prune.count",
        (true, false) => "gs.prune.count_loading",
        (false, true) => "gs.prune.count_roles",
        (false, false) => "gs.prune.count_roles_loading",
    };
    phoenix_i18n::t(key, &[("members", &members), ("days", &days), ("mp", &mp), ("dp", &dp)])
}

fn prune_body(p: &Prune, count: Option<u64>) -> gpui::StyledText {
    let (plain, ranges) = crate::card::strong_ranges(&prune_text(p, count));
    gpui::StyledText::new(plain).with_highlights(ranges.into_iter().map(|r| (r, gpui::HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() })))
}

fn prune_option(id: (&'static str, usize), label: SharedString, on: bool, multi: bool) -> gpui::Stateful<gpui::Div> {
    let spoken = label.clone();
    let name = div().flex_1().min_w_0().truncate().text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_STRONG))).child(label);
    if multi {
        return phoenix_ui_kit::controls::checkbox_option_el(id, name.into_any_element(), on).a11y_toggle(gpui::Role::CheckBox, on, || spoken).h(z(40.)).px(z(8.)).items_center().rounded(z(4.)).hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))));
    }
    div()
        .id(id)
        .a11y_selected(gpui::Role::ListBoxOption, on, || spoken)
        .h(z(40.))
        .pl(z(8.))
        .pr(z(4.))
        .rounded(z(4.))
        .flex()
        .items_center()
        .gap(z(8.))
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
        .child(name)
        .when(on, |d| d.child(gpui::svg().path(phoenix_theme::icons::path("circle-check")).flex_none().size(z(20.)).text_color(c(tok(idx::CONTROL_BRAND_FOREGROUND_NEW)))))
}

fn prune_list(id: &'static str, rows: Vec<AnyElement>) -> AnyElement {
    gpui::deferred(
        div()
            .id(id)
            .absolute()
            .top(z(44.))
            .left_0()
            .w_full()
            .max_h(z(400.))
            .overflow_y_scroll()
            .p(z(4.))
            .rounded(z(8.))
            .border_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)))
            .occlude()
            .children(rows),
    )
    .with_priority(40)
    .into_any_element()
}

fn with_prune(f: impl FnOnce(&mut Prune)) {
    with_state(|s| {
        if let Some(p) = s.prune.as_mut() {
            f(p)
        }
    });
}

pub fn prune_modal<H: ModalsHost>(app: &H, s: &State, p: &Prune, cx: &mut Cx<H>) -> AnyElement {
    let guild = s.guild;
    let g = app.guilds().iter().find(|g| g.id == guild);
    let name = g.map(|g| g.name.to_string()).unwrap_or_default();
    let owner = g.and_then(|g| g.owner) == Some(app.me().id);
    let mine: Vec<u64> = app.members(guild).into_iter().flatten().find(|m| m.user == app.me().id).map(|m| m.roles.iter().map(|r| r.0).collect()).unwrap_or_default();
    let roles = prunable_roles(s.list("roles"), guild, &mine, owner);
    let count = app.server_fetch(guild, p.count_call(guild), cx).and_then(|v| v.get("pruned").and_then(Value::as_u64));
    let e = cx.entity();
    let close: phoenix_ui_kit::modal::Action = std::rc::Rc::new(move |_, cx| {
        with_state(|s| s.prune = None);
        e.update(cx, |_, cx| cx.notify());
    });
    let days_label = |d: u32| phoenix_i18n::t("gs.prune.days", &[("days", &d.to_string())]);
    let mut days_box = div().relative().w_full().child(
        kit::select_box("ss-prune-days", days_label(p.days).into_any_element(), p.days_open).a11y_combo(|| phoenix_i18n::t!("gs.prune.last_seen"), || days_label(p.days)).on_click(cx.listener(|_, _, _, cx| {
            with_prune(|p| {
                p.days_open = !p.days_open;
                p.roles_open = false;
            });
            cx.notify();
        })),
    );
    if p.days_open {
        let rows = PRUNE_DAYS
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let d = *d;
                prune_option(("ss-prune-day", i), days_label(d), d == p.days, false)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        with_prune(|p| {
                            p.days = d;
                            p.days_open = false;
                        });
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        days_box = days_box.child(prune_list("ss-prune-days-list", rows));
    }
    let picked: Vec<String> = roles.iter().filter(|(id, _)| p.roles.contains(id)).map(|(_, n)| n.clone()).collect();
    let mut roles_box = div().relative().w_full().child(
        kit::select_box("ss-prune-roles", SharedString::from(picked.join(", ")).into_any_element(), p.roles_open).a11y_combo(|| phoenix_i18n::t!("gs.prune.roles"), || picked.join(", ").into()).on_click(cx.listener(|_, _, _, cx| {
            with_prune(|p| {
                p.roles_open = !p.roles_open;
                p.days_open = false;
            });
            cx.notify();
        })),
    );
    if p.roles_open {
        let rows = roles
            .iter()
            .enumerate()
            .map(|(i, (id, n))| {
                let id = *id;
                prune_option(("ss-prune-role", i), n.clone().into(), p.roles.contains(&id), true)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        with_prune(|p| p.toggle(id));
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        roles_box = roles_box.child(prune_list("ss-prune-roles-list", rows));
    }
    let body = div()
        .flex()
        .flex_col()
        .gap(z(16.))
        .child(div().flex().flex_col().gap(z(8.)).child(text(phoenix_i18n::t!("gs.prune.last_seen"), 14., 18., FontWeight::MEDIUM, idx::TEXT_STRONG)).child(days_box))
        .child(div().flex().flex_col().gap(z(8.)).child(text(phoenix_i18n::t!("gs.prune.roles"), 14., 18., FontWeight::MEDIUM, idx::TEXT_STRONG)).child(roles_box))
        .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::NORMAL).text_color(c(tok(idx::TEXT_DEFAULT))).whitespace_normal().child(prune_body(p, count)));
    let c2 = close.clone();
    let c3 = close.clone();
    let footer = div()
        .w_full()
        .flex()
        .justify_end()
        .gap(z(8.))
        .child(phoenix_ui_kit::controls::button("ss-prune-cancel", phoenix_i18n::t!("common.cancel"), BtnKind::Secondary).on_click(move |_, w, cx| c2(w, cx)))
        .child(phoenix_ui_kit::controls::button("ss-prune-ok", phoenix_i18n::t!("gs.prune.submit"), BtnKind::Primary).on_click(cx.listener(move |a, _, w, cx| {
            let draft = with_state(|s| s.prune.clone()).flatten();
            c3(w, cx);
            if let Some(d) = draft {
                a.blocked_write(d.write(guild), cx);
            }
        })));
    crate::card::card_with(440., format!("{}\u{2014}{name}", phoenix_i18n::t!("gs.prune.title")).into(), None, body.into_any_element(), Some(footer.into_any_element()), close)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn member_filters_match_the_client() {
        let now = 1_000_000_000_000;
        let f = Filters { flags: [true, true, true, true], roles: vec![7, 8], joined: 3, open: None };
        let b = filtered_body("", Sort::JoinedDesc, &f, now);
        let sig = &b["or_query"]["safety_signals"];
        assert_eq!(sig["unusual_dm_activity_until"]["range"]["gte"], now - 172_800_000);
        assert_eq!(sig["communication_disabled_until"]["range"]["gte"], now);
        assert_eq!((sig["unusual_account_activity"].clone(), sig["automod_quarantined_username"].clone()), (Value::Bool(true), Value::Bool(true)));
        assert_eq!(b["and_query"]["role_ids"]["and_query"], serde_json::json!(["7", "8"]));
        assert_eq!(b["and_query"]["guild_joined_at"]["range"]["gte"], now - 7 * 86_400_000);
        let plain = filtered_body("", Sort::JoinedDesc, &Filters::default(), now);
        assert_eq!(plain, search_body("", Sort::JoinedDesc));
        assert!(join_after(6, now).is_some_and(|t| t < now - 85 * 86_400_000 && t > now - 95 * 86_400_000));
        assert_eq!(retry_after(&serde_json::json!({ "retry_after": 2.5 })), Some(2.5));
        assert_eq!(retry_after(&serde_json::json!({ "members": [], "retry_after": 1 })), None);
    }

    #[test]
    fn member_search_matches_the_client() {
        let b = search_body("", Sort::JoinedDesc);
        assert_eq!(b, serde_json::json!({ "or_query": {}, "and_query": {}, "sort": 1, "limit": 250 }));
        let b = search_body("bob, 123456789012345678 ,al", Sort::JoinedAsc);
        assert_eq!(b["and_query"]["usernames"]["or_query"], serde_json::json!(["bob", "al"]));
        assert_eq!(b["and_query"]["user_id"]["or_query"], serde_json::json!(["123456789012345678"]));
        assert_eq!(b["sort"], 2);
        assert_eq!(search_body("b", Sort::JoinedDesc)["and_query"], serde_json::json!({}));
        let r = phoenix_api::rest::guild_manage::build(&AdminCall::MemberSafetySearch { guild: Snowflake(1), body: b });
        assert_eq!((r.method.as_str(), r.path.as_str()), ("POST", "/guilds/1/members-search"));
        assert!(phoenix_backend::guard::read_only_action(&phoenix_backend::types::actions::ActionRequest::Admin(AdminCall::MemberSafetySearch { guild: Snowflake(1), body: Value::Null })));
        let v = serde_json::json!({ "members": [{ "member": { "user": { "id": "5", "username": "bob", "global_name": "Bob" }, "nick": null, "roles": ["7"], "joined_at": "2024-01-02T03:04:05.000000+00:00" } }], "total_result_count": 1 });
        let rows = search_rows(&v, Sort::JoinedDesc);
        assert_eq!((rows[0].id, rows[0].tag.as_ref(), rows[0].roles.clone(), rows[0].joined), (5, "bob", vec![7], Some(1704164645)));
    }
    use serde_json::json;

    #[test]
    fn prune_follows_the_client() {
        let roles = vec![
            json!({ "id": "1", "name": "@everyone", "position": 0 }),
            json!({ "id": "2", "name": "Bot", "position": 3, "managed": true }),
            json!({ "id": "3", "name": "Mod", "position": 2 }),
            json!({ "id": "4", "name": "Membre", "position": 1 }),
            json!({ "id": "5", "name": "Admin", "position": 4 }),
        ];
        assert_eq!(prunable_roles(&roles, Id(1), &[3], false), vec![(4, "Membre".to_owned())]);
        assert_eq!(prunable_roles(&roles, Id(1), &[], true).iter().map(|r| r.0).collect::<Vec<_>>(), [5, 3, 4]);
        let mut p = Prune::default();
        assert_eq!(p.days, 7);
        p.toggle(4);
        p.toggle(3);
        p.toggle(4);
        assert_eq!(p.roles, [3]);
        let r = phoenix_api::rest::guild_server::build(&p.count_call(Id(9)));
        assert_eq!((r.method.as_str(), r.path.as_str()), ("GET", "/guilds/9/prune?days=7&include_roles=3"));
        let w = p.write(Id(9));
        assert_eq!((w.method.as_str(), w.path.as_str()), ("POST", "/guilds/9/prune"));
        assert!(w.refusal().is_write_blocked());
    }

    #[test]
    fn bans_paginate_by_100() {
        assert_eq!(page_count(0), 1);
        assert_eq!(page_count(100), 1);
        assert_eq!(page_count(101), 2);
    }

    #[test]
    fn sort_cycles_per_column() {
        assert_eq!(Sort::default().next(0), Sort::NameAsc);
        assert_eq!(Sort::NameAsc.next(0), Sort::NameDesc);
        assert_eq!(Sort::JoinedDesc.next(1), Sort::JoinedAsc);
        assert_eq!(Sort::JoinedAsc.next(1), Sort::JoinedDesc);
    }

    #[test]
    fn invites_newest_first_and_writes_are_coded() {
        let l = vec![json!({ "code": "a", "created_at": "2025-01-01T00:00:00Z" }), json!({ "code": "b", "created_at": "2026-01-01T00:00:00Z" })];
        assert_eq!(invite_rows(&l).iter().map(|i| kit::s(i, "code")).collect::<Vec<_>>(), ["b", "a"]);
        assert_eq!(expires(&json!({ "max_age": 0, "expires_at": null })).as_ref(), "∞");
        let [kick, ban] = member_calls(Id(1), 2);
        assert_eq!(phoenix_api::rest::guild_manage::build(&kick).path, "/guilds/1/members/2");
        assert_eq!(phoenix_api::rest::guild_manage::build(&ban).method.as_str(), "PUT");
    }
}
