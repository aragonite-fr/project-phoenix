use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::RefCell;

use gpui::{AnyElement, ClipboardItem, Context, Div, FontWeight, Hsla, IntoElement, ParentElement, Pixels, Point, SharedString, Stateful, Styled, Window, div, prelude::*};
use phoenix_backend::{backend::Backend as _, types::search::{SearchPage, SearchRequest}};
use phoenix_i18n::t;
use phoenix_modals_ui::host::ModalsHost;
use phoenix_model::{Id, Message};
use phoenix_search_ui::parts::{group_digits, pager_with};
use phoenix_theme::{c, generated::idx, icons, profile_theme, role_color, tok, z};
use phoenix_ui_kit::{
    avatar::{avatar, avatar_with_status},
    guild_icon::guild_icon,
    scrollbar,
    tooltip::tip,
};
use serde_json::Value;

use crate::mod_view::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModAction {
    Kick,
    Ban,
    Timeout,
    RemoveTimeout,
}

pub trait ModViewHost: ModalsHost {
    fn mod_view_open_tag(&mut self, guild: Id, tag: SharedString, badge: Option<SharedString>, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>);
    fn mod_view_message(&mut self, user: Id, cx: &mut Context<Self>);
    fn mod_view_moderate(&mut self, guild: Id, user: Id, action: ModAction, cx: &mut Context<Self>);
    fn mod_view_role_menu(user: Id, guild: Id, at: Point<Pixels>, window: &mut Window);
    fn mod_view_refresh(&mut self, cx: &mut Context<Self>);
    fn mod_view_profile_theme(&self, user: Id) -> Option<(u32, u32)>;
    fn mod_view_history(&self, messages: &[Message], cx: &mut Context<Self>) -> Div;
}

pub fn format_date(ts: i64) -> SharedString {
    chrono::DateTime::from_timestamp(ts, 0).map(|d| phoenix_i18n::medium_date(d.with_timezone(&chrono::Local).date_naive())).unwrap_or_default().into()
}

#[derive(Default)]
pub struct Data {
    pub member: Option<Option<MemberInfo>>,
    pub roles: Option<Vec<RoleInfo>>,
    pub counts: [Option<u32>; 3],
    pub recent: [Option<Vec<Message>>; 3],
    pub history_tab: Tab,
    pub history_page: u32,
    pub history_page_results: Option<Option<SearchPage>>,
    pub audit: Option<Result<Vec<Value>, ()>>,
    pub audit_users: Value,
    pub join: Option<JoinInfo>,
}

pub struct ModView {
    pub guild: Id,
    pub user: Id,
    pub panel: Panel,
    pub data: Data,
    pub refreshing: bool,
    pub perm_query: Option<gpui::Entity<gpui_component::input::InputState>>,
    pub slide: Option<Slide>,
    seq: u64,
}

thread_local! {
    static VIEW: RefCell<Option<ModView>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut ModView) -> R) -> Option<R> {
    VIEW.with(|v| v.borrow_mut().as_mut().map(f))
}

pub fn current() -> Option<(Id, Id, Panel)> {
    VIEW.with(|v| v.borrow().as_ref().map(|m| (m.guild, m.user, m.panel)))
}

pub fn is_open() -> bool {
    current().is_some()
}

pub fn close() {
    VIEW.with(|v| *v.borrow_mut() = None);
}

pub fn escape() -> bool {
    match current() {
        None => false,
        Some((_, _, Panel::Info)) => {
            close();
            true
        }
        Some(_) => {
            navigate(Panel::Info);
            true
        }
    }
}

pub fn settle() {
    with(|m| m.slide = None);
}

pub fn navigate(p: Panel) {
    with(|m| {
        if m.panel != p {
            m.slide = Some(Slide { from: m.panel, forwards: p != Panel::Info, start: std::time::Instant::now() });
            m.panel = p;
        }
    });
}

fn live(seq: u64) -> bool {
    VIEW.with(|v| v.borrow().as_ref().is_some_and(|m| m.seq == seq))
}

pub fn update(seq: u64, f: impl FnOnce(&mut Data)) {
    if live(seq) {
        with(|m| f(&mut m.data));
    }
}

pub fn install(guild: Id, user: Id) -> u64 {
    let seq = VIEW.with(|v| v.borrow().as_ref().map_or(0, |m| m.seq) + 1);
    VIEW.with(|v| *v.borrow_mut() = Some(ModView { guild, user, panel: Panel::Info, data: Data::default(), refreshing: false, perm_query: None, slide: None, seq }));
    seq
}

pub fn begin_refresh() -> Option<(Id, Id, u64)> {
    with(|m| {
        m.refreshing = true;
        m.seq += 1;
        (m.guild, m.user, m.seq)
    })
}

pub fn refreshed() {
    with(|m| m.refreshing = false);
}

pub fn search_request(guild: Id, user: Id, tab: Tab) -> SearchRequest {
    let mut r = SearchRequest { guild: Some(guild), authors: vec![user], ..Default::default() };
    match tab {
        Tab::Messages => {}
        Tab::Links => r.has = vec!["link".into()],
        Tab::Media => r.attachment_extensions = MEDIA_EXTENSIONS.iter().map(|s| (*s).to_owned()).collect(),
    }
    r
}
pub fn spec_bits() -> impl Iterator<Item = (&'static str, u32)> {
    phoenix_modals_ui::server_settings::roles::PERMS.iter().flat_map(|(t, bits)| bits.iter().map(move |b| (*t, *b)))
}

pub fn mod_chips(roles: &[RoleInfo], guild: Id, member_roles: &[Id], owner: bool) -> Vec<u32> {
    let p = member_permissions(roles, guild, member_roles, owner);
    spec_bits().map(|(_, b)| b).filter(|b| MOD_PERMISSIONS.contains(b) && has(p, *b)).collect()
}

pub fn granted_count(roles: &[RoleInfo], guild: Id, member_roles: &[Id], owner: bool) -> usize {
    let p = member_permissions(roles, guild, member_roles, owner);
    spec_bits().filter(|(_, b)| has(p, *b)).count()
}

fn tk(i: usize) -> Hsla {
    c(tok(i))
}

fn mix80(i: usize) -> Hsla {
    let mut h = tk(i);
    h.a *= 0.8;
    h
}

fn shadow(stroke: bool, low: bool) -> Vec<gpui::BoxShadow> {
    let light = phoenix_theme::is_light();
    let mk = |y: f32, spread: f32, a: f32| gpui::BoxShadow { color: gpui::hsla(0., 0., 0., a), offset: gpui::point(z(0.), z(y)), blur_radius: z(0.), spread_radius: z(spread), inset: false };
    let mut v = Vec::new();
    if stroke {
        v.push(mk(0., 1., if light { 0.08 } else { 0.16 }));
    }
    if low {
        v.push(mk(1., 0., if light { 0.12 } else { 0.2 }));
        v.push(mk(1.5, 0., 0.04));
        v.push(mk(2., 0., 0.04));
    }
    v
}

fn icon(name: &str, size: f32, color: Hsla) -> gpui::Svg {
    gpui::svg().path(icons::path(name)).flex_none().size(z(size)).text_color(color)
}

fn text(t: impl Into<SharedString>, size: f32, line: f32, weight: FontWeight, color: usize) -> Div {
    div().text_size(z(size)).line_height(z(line)).font_weight(weight).text_color(tk(color)).child(t.into())
}

fn body_sm(t: impl Into<SharedString>, weight: FontWeight, color: usize) -> Div {
    text(t, 14., 18., weight, color)
}

fn spinner() -> Div {
    div().size(z(16.)).flex_none().rounded_full().border_2().border_color(tk(idx::INTERACTIVE_TEXT_DEFAULT)).opacity(0.5)
}

fn key_combo<H: ModViewHost>(id: &'static str, cx: &mut Context<H>, back: bool) -> Stateful<Div> {
    div()
        .id(id)
        .rounded(z(8.))
        .bg(tk(idx::INTERACTIVE_BACKGROUND_SELECTED))
        .cursor_pointer()
        .child(
            div()
                .h(z(23.))
                .min_w(z(14.))
                .pt(z(3.))
                .pb(z(4.))
                .px(z(6.))
                .rounded(z(4.))
                .border_1()
                .border_color(tk(idx::INTERACTIVE_BACKGROUND_HOVER))
                .bg(tk(if back { idx::BACKGROUND_MOD_SUBTLE } else { idx::INTERACTIVE_BACKGROUND_SELECTED }))
                .shadow(vec![gpui::BoxShadow { color: tk(idx::INTERACTIVE_BACKGROUND_SELECTED), offset: gpui::point(z(0.), z(-4.)), blur_radius: z(0.), spread_radius: z(0.), inset: true }])
                .flex()
                .items_center()
                .justify_center()
                .text_size(z(12.))
                .line_height(z(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tk(idx::TEXT_DEFAULT))
                .child(t!("modview.esc").to_uppercase()),
        )
        .a11y_button(|| if back { t!("modview.back") } else { t!("common.close") })
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.stop_propagation();
            if back {
                navigate(Panel::Info);
            } else {
                close();
            }
            cx.notify();
        }))
}

fn panel_header<H: ModViewHost>(title: Div, trailing: Option<AnyElement>, back: bool, cx: &mut Context<H>) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(z(8.))
        .px(z(16.))
        .py(z(12.))
        .bg(mix80(idx::BACKGROUND_BASE_LOWER))
        .shadow(shadow(true, true))
        .child(title.flex_1())
        .child(div().flex().items_center().gap(z(8.)).children(trailing).child(key_combo(if back { "modview-esc-back" } else { "modview-esc" }, cx, back)))
}

fn back_title<H: ModViewHost>(cx: &mut Context<H>) -> Div {
    div().flex().items_center().child(
        div()
            .id("modview-back")
            .flex()
            .items_center()
            .gap(z(4.))
            .cursor_pointer()
            .child(icon("settings/arrow-left", 20., tk(idx::TEXT_STRONG)))
            .child(text(t!("modview.back"), 16., 20., FontWeight::SEMIBOLD, idx::TEXT_STRONG))
            .a11y_button(|| t!("modview.back"))
            .on_click(cx.listener(|_, _, _, cx| {
                navigate(Panel::Info);
                cx.notify();
            })),
    )
}

fn container(children: Vec<AnyElement>) -> Div {
    div().flex().flex_col().rounded(z(8.)).overflow_hidden().shadow(shadow(true, false)).children(children)
}

struct Row {
    icon: Option<AnyElement>,
    name: Option<AnyElement>,
    value: AnyElement,
    nav: Option<Panel>,
    tab: Option<Tab>,
    id: &'static str,
}

fn row<H: ModViewHost>(r: Row, last: bool, cx: &mut Context<H>) -> AnyElement {
    let (nav, tab, group) = (r.nav, r.tab, SharedString::from(r.id));
    let spoken = match nav {
        Some(Panel::AuditLog) => t!("modview.audit_log"),
        Some(Panel::Permissions) => t!("modview.mod_permissions"),
        _ => match tab {
            Some(Tab::Links) => t!("a11y.history_links"),
            Some(Tab::Media) => t!("a11y.history_media"),
            _ => t!("a11y.history_messages"),
        },
    };
    let wide = r.name.is_none();
    div()
        .id(r.id)
        .flex()
        .items_center()
        .gap(z(8.))
        .p(z(12.))
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .shadow(shadow(true, false))
        .when(!last, |d| d.mb(z(1.)))
        .children(r.icon.map(|i| div().flex_none().size(z(16.)).flex().items_center().justify_center().child(i)))
        .children(r.name.map(|n| div().flex_1().min_w_0().child(n)))
        .child(div().when(wide, |d| d.flex_1().min_w_0()).child(r.value))
        .when_some(nav, |d, p| {
            d.cursor_pointer()
                .group(group.clone())
                .hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                .child(icon("mod/chevron-large-right", 16., tk(idx::TEXT_MUTED)).group_hover(group, |s| s.text_color(tk(idx::INTERACTIVE_TEXT_HOVER))))
                .a11y_button(|| spoken.clone())
                .on_click(cx.listener(move |_, _, _, cx| {
                    if let Some(t) = tab {
                        with(|m| {
                            m.data.history_tab = t;
                            m.data.history_page = 0;
                            m.data.history_page_results = None;
                        });
                    }
                    navigate(p);
                    cx.notify();
                }))
        })
        .into_any_element()
}

fn rows<H: ModViewHost>(list: Vec<Row>, cx: &mut Context<H>) -> Div {
    let n = list.len();
    container(list.into_iter().enumerate().map(|(i, r)| row(r, i + 1 == n, cx)).collect())
}

fn section(label: SharedString, body: impl IntoElement) -> Div {
    div().flex().flex_col().gap(z(8.)).child(text(label, 16., 20., FontWeight::MEDIUM, idx::TEXT_STRONG)).child(body)
}

fn check(ok: bool) -> AnyElement {
    if ok {
        icon("check", 16., tk(idx::STATUS_POSITIVE)).into_any_element()
    } else {
        icon("close", 16., tk(idx::ICON_FEEDBACK_CRITICAL)).into_any_element()
    }
}

fn value(t: impl Into<SharedString>) -> AnyElement {
    body_sm(t, FontWeight::MEDIUM, idx::TEXT_DEFAULT).into_any_element()
}

fn role_pill(r: &RoleInfo, highest: bool) -> Div {
    div()
        .flex()
        .items_center()
        .min_h(z(24.))
        .max_w(z(400.))
        .pl(z(2.))
        .pr(z(8.))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::USER_PROFILE_BORDER))
        .when(highest, |d| d.shadow(shadow(true, false)))
        .text_size(z(12.))
        .line_height(z(16.))
        .text_color(tk(idx::TEXT_DEFAULT))
        .child(div().size(z(12.)).mx(z(4.)).flex_none().rounded_full().bg(role_color(r.color.or(Some(0x99AAB5)))))
        .child(div().min_w_0().truncate().child(r.name.clone()))
}

fn chip(bit: u32) -> Div {
    let elevated = ELEVATED_PERMISSIONS.contains(&bit);
    div()
        .flex()
        .items_center()
        .gap(z(4.))
        .p(z(4.))
        .rounded(z(4.))
        .bg(tk(if elevated { idx::BACKGROUND_MOD_STRONG } else { idx::BACKGROUND_MOD_SUBTLE }))
        .when(elevated, |d| d.child(icon("shield-lock", 16., tk(idx::TEXT_BRAND))))
        .child(text(t!(&format!("gs.perm.p{bit}")), 12., 16., FontWeight::MEDIUM, idx::INTERACTIVE_TEXT_DEFAULT))
}

struct Ctx<'a> {
    guild: Id,
    user: Id,
    owner: bool,
    member: Option<&'a MemberInfo>,
    roles: &'a [RoleInfo],
    member_roles: Vec<Id>,
}

fn header_card<H: ModViewHost>(app: &H, x: &Ctx, cx: &mut Context<H>) -> Div {
    let u = app.member_user(Some(x.guild), x.user);
    let u = u.as_deref();
    let name: SharedString = x
        .member
        .and_then(|m| m.nick.clone())
        .map(SharedString::from)
        .or_else(|| u.map(|u| u.display_name.clone()))
        .unwrap_or_else(|| t!("common.unknown_user"));
    let username: SharedString = u.map(|u| u.name.clone()).unwrap_or_default();
    let top = div()
        .flex()
        .items_center()
        .justify_between()
        .px(z(8.))
        .py(z(12.))
        .bg(mix80(idx::BACKGROUND_BASE_LOWER))
        .child(
            div()
                .flex()
                .gap(z(8.))
                .min_w_0()
                .child(avatar_with_status(u, 48., app.presence_of(x.user), mix80(idx::BACKGROUND_BASE_LOWER)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(z(8.))
                                .min_w_0()
                                .child(text(name, 20., 24., FontWeight::MEDIUM, idx::TEXT_STRONG).min_w_0().truncate())
                                .when_some(u.and_then(|u| u.tag.clone()), |d, t| {
                                    let gid = u.and_then(|u| u.tag_guild);
                                    let tag_tip = t!("tag_popout.tooltip", tag = t.0.as_ref());
                                    let (tag_s, badge_s) = (t.0.clone(), t.1.clone());
                                    d.child(
                                        clan_tag(&t)
                                            .cursor_pointer()
                                            .hover(|s| s.bg(tk(idx::BACKGROUND_MOD_MUTED)))
                                            .tooltip(tip(tag_tip))
                                            .when_some(gid, |el, gid| {
                                                el.on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()).a11y_button(|| t.0.clone()).on_click(cx.listener(move |a, ev: &gpui::ClickEvent, w, cx| {
                                                    cx.stop_propagation();
                                                    a.mod_view_open_tag(gid, tag_s.clone(), badge_s.clone(), ev.position(), w, cx);
                                                }))
                                            }),
                                    )
                                }),
                        )
                        .child(text(username, 16., 20., FontWeight::MEDIUM, idx::TEXT_DEFAULT).truncate()),
                ),
        )
        .child(
            div()
                .id("modview-close")
                .p(z(4.))
                .cursor_pointer()
                .child(icon("close-small", 24., tk(idx::TEXT_DEFAULT)))
                .a11y_button(|| t!("common.close"))
                .on_click(cx.listener(|_, _, _, cx| {
                    close();
                    cx.notify();
                })),
        );
    let me = app.me().id;
    let my_roles = app.members(x.guild).and_then(|m| m.iter().find(|m| m.user == me)).map(|m| m.roles.clone()).unwrap_or_default();
    let me_owner = app.guild(x.guild).and_then(|g| g.owner) == Some(me);
    let perms = app.backend().guild_permissions(x.guild);
    let above = outranks(x.roles, &my_roles, me_owner, &x.member_roles, x.owner);
    let can = |bit: u32| (has(perms, ADMINISTRATOR) || has(perms, bit)) && above && x.user != me;
    let in_guild = x.member.is_some();
    let timed_out = x.member.and_then(|m| m.timeout_until).is_some_and(|t| t > chrono::Utc::now().timestamp());
    let (g, uid) = (x.guild, x.user);
    let mut actions = vec![action("modview-dm", "chat", t!("modview.message"), x.user == me, cx, move |a, cx| a.mod_view_message(uid, cx))];
    if in_guild {
        actions.push(action("modview-kick", "mod/user-minus", t!("modview.kick"), !can(KICK_MEMBERS), cx, move |a, cx| a.mod_view_moderate(g, uid, ModAction::Kick, cx)));
    }
    actions.push(action("modview-ban", "mod/hammer", t!("modview.ban"), !can(BAN_MEMBERS), cx, move |a, cx| a.mod_view_moderate(g, uid, ModAction::Ban, cx)));
    if in_guild {
        let (label, kind) = if timed_out {
            (t!("modview.remove_timeout"), ModAction::RemoveTimeout)
        } else {
            (t!("modview.timeout"), ModAction::Timeout)
        };
        actions.push(action("modview-timeout", "mod/clock-warning", label, !can(MODERATE_MEMBERS), cx, move |a, cx| a.mod_view_moderate(g, uid, kind, cx)));
    }
    actions.push(action("modview-copy-id", "id", t!("modview.copy_id"), false, cx, move |_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(uid.0.to_string()));
    }));
    div()
        .flex_none()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(z(8.))
        .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
        .shadow(shadow(false, true))
        .child(top)
        .child(div().mt(z(1.)).flex().items_center().justify_between().gap(z(1.)).children(actions))
}

pub fn clan_tag(tag: &(SharedString, Option<SharedString>)) -> Stateful<Div> {
    div()
        .id("modview-clan-tag")
        .flex_none()
        .mt(z(-2.))
        .p(z(4.))
        .rounded(z(4.))
        .bg(tk(idx::BACKGROUND_MOD_STRONG))
        .flex()
        .items_center()
        .text_size(z(16.))
        .line_height(z(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tk(idx::TEXT_DEFAULT))
        .when_some(tag.1.clone(), |d, url| d.child(gpui::img(url).size(z(16.)).mr(z(2.)).flex_none()))
        .child(div().max_w(z(70.)).overflow_hidden().whitespace_nowrap().child(tag.0.clone()))
}

fn action<H: ModViewHost>(
    id: &'static str,
    glyph: &'static str,
    label: SharedString,
    disabled: bool,
    cx: &mut Context<H>,
    f: impl Fn(&mut H, &mut Context<H>) + 'static,
) -> AnyElement {
    let inner = div()
        .id((id, 1usize))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(z(4.))
        .h(z(52.))
        .px(z(8.))
        .py(z(12.))
        .w_full()
        .map(|d| {
            if disabled {
                d.bg(tk(idx::BACKGROUND_MOD_SUBTLE)).text_color(tk(idx::TEXT_MUTED)).opacity(0.5)
            } else {
                d.text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT)).hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_SELECTED)).text_color(tk(idx::INTERACTIVE_TEXT_HOVER)))
            }
        })
        .child(gpui::svg().path(icons::path(glyph)).size(z(24.)).flex_none().text_color(tk(if disabled { idx::TEXT_MUTED } else { idx::TEXT_DEFAULT })));
    div()
        .id(id)
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .px(z(8.))
        .bg(mix80(idx::BACKGROUND_BASE_LOWER))
        .child(inner)
        .tooltip(tip(label))
        .map(|d| {
            if disabled {
                d.cursor(gpui::CursorStyle::OperationNotAllowed)
            } else {
                d.cursor_pointer().on_click(cx.listener(move |a, _, _, cx| f(a, cx)))
            }
        })
        .into_any_element()
}

fn signals<H: ModViewHost>(x: &Ctx, cx: &mut Context<H>) -> Option<AnyElement> {
    let m = x.member?;
    let now = chrono::Utc::now().timestamp();
    let mut list = Vec::new();
    if let Some(t) = m.unusual_dm_until {
        list.push(Row {
            icon: Some(icon("mod/chat-warning", 16., tk(idx::TEXT_DEFAULT)).into_any_element()),
            name: Some(body_sm(t!("modview.unusual_dm"), FontWeight::SEMIBOLD, idx::TEXT_DEFAULT).into_any_element()),
            value: body_sm(format_date(t), FontWeight::SEMIBOLD, idx::TEXT_DEFAULT).into_any_element(),
            nav: None,
            tab: None,
            id: "modview-unusual-dm",
        });
    }
    if let Some(t) = m.timeout_until.filter(|t| *t > now) {
        list.push(Row {
            icon: Some(icon("mod/clock-warning", 16., tk(idx::TEXT_DEFAULT)).into_any_element()),
            name: Some(body_sm(t!("modview.timed_out"), FontWeight::SEMIBOLD, idx::TEXT_DEFAULT).into_any_element()),
            value: body_sm(countdown(t - now), FontWeight::SEMIBOLD, idx::TEXT_DEFAULT).into_any_element(),
            nav: None,
            tab: None,
            id: "modview-timed-out",
        });
    }
    (!list.is_empty()).then(|| section(t!("modview.signals"), rows(list, cx)).into_any_element())
}

fn count_value(n: Option<u32>) -> AnyElement {
    match n {
        None => spinner().into_any_element(),
        Some(n) => body_sm(group_digits(n), FontWeight::SEMIBOLD, idx::INTERACTIVE_TEXT_DEFAULT).into_any_element(),
    }
}

fn activity<H: ModViewHost>(d: &Data, cx: &mut Context<H>) -> AnyElement {
    let item = |id: &'static str, glyph: &str, label: SharedString, n: Option<u32>, tab: Tab| Row {
        icon: Some(icon(glyph, 16., tk(idx::TEXT_DEFAULT)).into_any_element()),
        name: Some(body_sm(label, FontWeight::SEMIBOLD, idx::TEXT_DEFAULT).into_any_element()),
        value: count_value(n),
        nav: n.filter(|n| *n > 0).map(|_| Panel::MessageHistory),
        tab: Some(tab),
        id,
    };
    let mut list = vec![
        item("modview-messages", "chat", t!("modview.messages"), d.counts[0], Tab::Messages),
        item("modview-links", "chat/link", t!("modview.links"), d.counts[1], Tab::Links),
        item("modview-media", "images", t!("modview.media"), d.counts[2], Tab::Media),
    ];
    let (audit_value, audit_nav) = match &d.audit {
        None => (spinner().into_any_element(), None),
        Some(Err(())) => (body_sm(t!("modview.awkward"), FontWeight::SEMIBOLD, idx::TEXT_FEEDBACK_CRITICAL).into_any_element(), None),
        Some(Ok(v)) => (count_value(Some(v.len() as u32)), (!v.is_empty()).then_some(Panel::AuditLog)),
    };
    list.push(Row {
        icon: Some(icon("settings/shield-user", 16., tk(idx::TEXT_DEFAULT)).into_any_element()),
        name: Some(body_sm(t!("modview.audit_log"), FontWeight::SEMIBOLD, idx::TEXT_DEFAULT).into_any_element()),
        value: audit_value,
        nav: audit_nav,
        tab: None,
        id: "modview-audit",
    });
    section(t!("modview.server_activity"), rows(list, cx)).into_any_element()
}

fn mod_permissions<H: ModViewHost>(x: &Ctx, cx: &mut Context<H>) -> Option<AnyElement> {
    x.member?;
    let chips = mod_chips(x.roles, x.guild, &x.member_roles, x.owner);
    let all = granted_count(x.roles, x.guild, &x.member_roles, x.owner);
    let head = div()
        .mb(z(8.))
        .flex()
        .items_center()
        .justify_between()
        .gap(z(8.))
        .child(text(t!("modview.mod_permissions"), 16., 20., FontWeight::MEDIUM, idx::TEXT_STRONG))
        .child(
            div()
                .id("modview-all-perms")
                .flex()
                .items_center()
                .cursor_pointer()
                .child(body_sm(t!("modview.all_count", n = all), FontWeight::MEDIUM, idx::INTERACTIVE_TEXT_DEFAULT))
                .child(icon("chevron-right", 16., tk(idx::INTERACTIVE_TEXT_DEFAULT)))
                .a11y_button(|| t!("modview.all_count", n = all))
                .on_click(cx.listener(|_, _, _, cx| {
                    navigate(Panel::Permissions);
                    cx.notify();
                })),
        );
    let body = if chips.is_empty() {
        div().flex().p(z(4.)).rounded(z(4.)).bg(tk(idx::BACKGROUND_MOD_SUBTLE)).child(body_sm(t!("modview.no_mod_permissions"), FontWeight::NORMAL, idx::TEXT_FEEDBACK_POSITIVE))
    } else {
        div().flex().flex_wrap().gap(z(8.)).children(chips.into_iter().map(chip))
    };
    let item = div().flex().items_start().p(z(12.)).bg(tk(idx::BACKGROUND_BASE_LOWER)).shadow(shadow(true, false)).child(div().w_full().child(body));
    Some(div().flex().flex_col().child(head).child(container(vec![item.into_any_element()])).into_any_element())
}

fn roles_section<H: ModViewHost>(app: &H, x: &Ctx, cx: &mut Context<H>) -> Option<AnyElement> {
    x.member?;
    let mut mine: Vec<&RoleInfo> = x.roles.iter().filter(|r| x.member_roles.contains(&r.id)).collect();
    mine.sort_by_key(|r| -r.position);
    let can_add = has(app.backend().guild_permissions(x.guild), ADMINISTRATOR) || has(app.backend().guild_permissions(x.guild), MANAGE_ROLES);
    let body = if mine.is_empty() && !can_add {
        div().flex().p(z(4.)).rounded(z(4.)).bg(tk(idx::BACKGROUND_MOD_SUBTLE)).child(body_sm(t!("modview.no_roles"), FontWeight::NORMAL, idx::TEXT_DEFAULT))
    } else {
        let (g, u) = (x.guild, x.user);
        let add = can_add.then(|| {
            div()
                .id("modview-add-role")
                .cursor_pointer()
                .tooltip(tip(t!("modview.add_role")))
                .child(icon("plus-circle", 20., tk(idx::INTERACTIVE_TEXT_DEFAULT)))
                .a11y_button(|| t!("modview.add_role"))
                .on_click(cx.listener(move |_, ev: &gpui::ClickEvent, w, cx| {
                    H::mod_view_role_menu(u, g, ev.position(), w);
                    cx.notify();
                }))
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(z(4.))
            .children(mine.iter().enumerate().map(|(i, r)| {
                let pill = role_pill(r, i == 0);
                if i == 0 {
                    div().id("modview-highest-role").child(pill).tooltip(tip(t!("modview.highest_role"))).into_any_element()
                } else {
                    pill.into_any_element()
                }
            }))
            .children(add)
    };
    Some(section(t!("modview.roles"), rows(vec![Row { icon: None, name: None, value: body.into_any_element(), nav: None, tab: None, id: "modview-roles" }], cx)).into_any_element())
}

fn join_method<H: ModViewHost>(app: &H, x: &Ctx, d: &Data) -> AnyElement {
    let unknown = || {
        div().id("modview-join-unknown").child(body_sm(t!("modview.join_unknown"), FontWeight::MEDIUM, idx::TEXT_MUTED)).tooltip(tip(t!("modview.join_unavailable"))).into_any_element()
    };
    let Some(j) = &d.join else { return spinner().into_any_element() };
    let Some(kind) = j.source_type.filter(|k| *k != 0) else { return unknown() };
    let (glyph, label): (Option<&str>, SharedString) = match kind {
        1 => (Some("mod/robot"), t!("modview.join_bot")),
        2 => (Some("settings/webhook"), t!("modview.join_integration")),
        3 => (Some("compass"), t!("modview.join_discovery")),
        4 => (None, t!("modview.join_hub")),
        5 | 6 => (Some("chat/link"), j.invite_code.clone().map(SharedString::from).unwrap_or_else(|| t!("modview.join_invite"))),
        7 => (None, j.invite_code.clone().map(|c| t!("modview.join_manual_code", code = c)).unwrap_or_else(|| t!("modview.join_manual"))),
        8 => (None, t!("modview.join_linked")),
        _ => return unknown(),
    };
    let pill = div()
        .flex()
        .items_center()
        .gap(z(4.))
        .px(z(4.))
        .rounded(z(4.))
        .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
        .children(glyph.map(|g| icon(g, 12., tk(if kind == 1 { idx::TEXT_LINK } else { idx::TEXT_DEFAULT }))))
        .child(body_sm(label, FontWeight::MEDIUM, idx::TEXT_DEFAULT).whitespace_nowrap());
    let inviter = j.inviter.and_then(|i| app.member_user(Some(x.guild), i).map(|u| u.into_owned()));
    let footer = inviter.map(|u| {
        div()
            .mt(z(4.))
            .flex()
            .items_center()
            .gap(z(4.))
            .child(text(if kind == 1 { t!("modview.added_by_bot") } else { t!("modview.invited_by") }, 12., 16., FontWeight::MEDIUM, idx::TEXT_DEFAULT))
            .child(avatar(Some(&u), 16.))
            .child(text(u.display_name.clone(), 12., 16., FontWeight::MEDIUM, idx::TEXT_DEFAULT))
    });
    div().flex().flex_col().items_end().child(pill).children(footer).into_any_element()
}

fn account<H: ModViewHost>(app: &H, x: &Ctx, d: &Data, cx: &mut Context<H>) -> AnyElement {
    let name = |t: SharedString| body_sm(t, FontWeight::MEDIUM, idx::TEXT_DEFAULT).into_any_element();
    let mut list = Vec::new();
    if let Some(m) = x.member {
        list.push(Row {
            icon: Some(icon("settings/shield-user", 16., tk(idx::TEXT_DEFAULT)).into_any_element()),
            name: Some(name(t!("modview.verification"))),
            value: check(m.joined_at.is_some() || m.flags & FLAG_BYPASSES_VERIFICATION != 0),
            nav: None,
            tab: None,
            id: "modview-verified",
        });
        if let Some(agreed) = rules_state(&app.backend().guild_features(x.guild), m) {
            list.push(Row { icon: Some(icon("forum/book-check", 16., tk(idx::TEXT_DEFAULT)).into_any_element()), name: Some(name(t!("modview.rules"))), value: check(agreed), nav: None, tab: None, id: "modview-rules" });
        }
    }
    list.push(Row {
        icon: Some(icon("discord-logo", 16., tk(idx::TEXT_DEFAULT)).into_any_element()),
        name: Some(name(t!("modview.discord_join"))),
        value: value(format_date(phoenix_modals_ui::server_settings::kit::snowflake_unix(x.user.0))),
        nav: None,
        tab: None,
        id: "modview-created",
    });
    if let Some(m) = x.member {
        let g = app.guild(x.guild);
        list.push(Row {
            icon: Some(div().size(z(16.)).rounded(z(8.)).overflow_hidden().child(guild_icon(g.map(|g| &g.icon), g.map_or("", |g| g.name.as_ref()), 16. * phoenix_theme::zoom())).into_any_element()),
            name: Some(name(t!("modview.server_join"))),
            value: value(m.joined_at.map(format_date).unwrap_or_default()),
            nav: None,
            tab: None,
            id: "modview-joined",
        });
        list.push(Row {
            icon: Some(icon("add-to-dm", 16., tk(idx::TEXT_DEFAULT)).into_any_element()),
            name: Some(name(t!("modview.join_method"))),
            value: join_method(app, x, d),
            nav: None,
            tab: None,
            id: "modview-join-method",
        });
    }
    section(t!("modview.account"), rows(list, cx)).into_any_element()
}

fn scroller(id: &'static str, body: Div) -> AnyElement {
    let h = scrollbar::handle(id);
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .child(div().id(id).size_full().overflow_y_scroll().track_scroll(&h).child(body))
        .children(scrollbar::thin_scrollbar_div(&h))
        .into_any_element()
}

fn info_panel<H: ModViewHost>(app: &H, m: &ModView, x: &Ctx, cx: &mut Context<H>) -> AnyElement {
    let refreshing = m.refreshing;
    let refresh = div()
        .id("modview-refresh")
        .size(z(24.))
        .rounded(z(4.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
        .tooltip(tip(t!("modview.refresh")))
        .map(|d| {
            if refreshing {
                d.opacity(0.5).cursor(gpui::CursorStyle::OperationNotAllowed).child(div().size(z(16.)).flex().items_center().justify_center().child(spinner().size(z(8.))))
            } else {
                d.cursor_pointer()
                    .hover(|s| s.text_color(tk(idx::INTERACTIVE_TEXT_HOVER)))
                    .child(icon("refresh", 12., tk(idx::INTERACTIVE_TEXT_DEFAULT)))
                    .a11y_button(|| t!("modview.refresh"))
                    .on_click(cx.listener(|a: &mut H, _, _, cx| a.mod_view_refresh(cx)))
            }
        });
    let title = div()
        .flex()
        .items_center()
        .gap(z(8.))
        .child(icon("mod/shield-user", 16., tk(idx::TEXT_STRONG)))
        .child(text(t!("modview.title"), 16., 20., FontWeight::SEMIBOLD, idx::TEXT_STRONG));
    let body = div()
        .flex()
        .flex_col()
        .gap(z(20.))
        .px(z(16.))
        .py(z(12.))
        .children(signals(x, cx))
        .child(activity(&m.data, cx))
        .children(mod_permissions(x, cx))
        .children(roles_section(app, x, cx))
        .child(account(app, x, &m.data, cx));
    panel_frame(vec![panel_header(title, Some(refresh.into_any_element()), false, cx).into_any_element(), scroller("modview-info-scroll", body)])
}

fn panel_frame(children: Vec<AnyElement>) -> AnyElement {
    div().flex_1().min_h_0().flex().flex_col().rounded(z(8.)).overflow_hidden().bg(mix80(idx::BACKGROUND_SURFACE_HIGH)).shadow(shadow(false, true)).children(children).into_any_element()
}

fn permissions_panel<H: ModViewHost>(m: &ModView, x: &Ctx, cx: &mut Context<H>) -> AnyElement {
    let q = m.perm_query.as_ref().map(|i| i.read(cx).value().to_lowercase()).unwrap_or_default();
    let mut list = div().flex().flex_col().gap(z(12.));
    if let Some(i) = &m.perm_query {
        list = list.child(phoenix_modals_ui::server_settings::kit::search_box(Some(i)));
    }
    if x.member.is_none() {
        list = list.child(body_sm(t!("modview.not_member"), FontWeight::NORMAL, idx::TEXT_MUTED));
    } else {
        let mut n = 0;
        for (cat, bit) in spec_bits() {
            let Some(by) = granted_by(x.roles, x.guild, &x.member_roles, x.user, x.owner, bit) else { continue };
            let title = t!(&format!("gs.perm.p{bit}"));
            let desc = t!(&format!("gs.perm.p{bit}_desc"));
            let category = t!(cat);
            let elevated = ELEVATED_PERMISSIONS.contains(&bit);
            let moderator = MOD_PERMISSIONS.contains(&bit);
            let tag = if elevated { Some(t!("modview.elevated")) } else if moderator { Some(t!("modview.moderator")) } else { None };
            if !q.is_empty() && ![&title, &desc, &category].iter().any(|s| s.to_lowercase().contains(&q)) && !tag.as_ref().is_some_and(|t| t.to_lowercase().contains(&q)) {
                continue;
            }
            n += 1;
            list = list.child(permission_item(x, title, desc, category, tag, elevated, by));
        }
        if n == 0 {
            list = list.child(body_sm(t!("modview.no_permissions_found"), FontWeight::NORMAL, idx::TEXT_DEFAULT));
        }
    }
    let body = div().p(z(16.)).flex().flex_col().gap(z(8.)).child(text(t!("modview.all_granted"), 16., 20., FontWeight::MEDIUM, idx::TEXT_STRONG)).child(list);
    panel_frame(vec![panel_header(back_title(cx), None, true, cx).into_any_element(), scroller("modview-perms-scroll", body)])
}

#[allow(clippy::too_many_arguments)]
fn permission_item(x: &Ctx, title: SharedString, desc: SharedString, category: SharedString, tag: Option<SharedString>, elevated: bool, by: Vec<Id>) -> Div {
    let dot = || div().size(z(4.)).rounded_full().bg(tk(idx::ICON_MUTED));
    let sub = div()
        .flex()
        .items_center()
        .gap(z(8.))
        .child(text(category, 12., 16., FontWeight::NORMAL, idx::TEXT_MUTED))
        .when_some(tag, |d, t| {
            d.child(dot()).child(
                div()
                    .flex()
                    .items_center()
                    .gap(z(2.))
                    .when(elevated, |d| d.child(icon("shield-lock", 12., tk(idx::TEXT_BRAND))))
                    .child(text(t, 12., 16., FontWeight::NORMAL, if elevated { idx::TEXT_BRAND } else { idx::TEXT_MUTED })),
            )
        });
    let chips = by.iter().filter_map(|id| {
        let pill = |label: SharedString, color: Option<u32>| {
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .p(z(4.))
                .rounded(z(4.))
                .bg(tk(idx::BACKGROUND_MOD_STRONG))
                .when_some(color, |d, c| d.child(div().size(z(12.)).rounded_full().bg(role_color(Some(c)))))
                .child(text(label, 12., 16., FontWeight::MEDIUM, idx::TEXT_DEFAULT))
        };
        if *id == x.user {
            Some(pill(t!("modview.server_owner"), None))
        } else {
            x.roles.iter().find(|r| r.id == *id).map(|r| pill(r.name.clone(), Some(r.color.unwrap_or(0x99AAB5))))
        }
    });
    div()
        .flex()
        .flex_col()
        .gap(z(12.))
        .p(z(12.))
        .rounded(z(8.))
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .when(elevated, |d| d.shadow(shadow(true, false)))
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .child(div().flex().flex_col().min_w_0().child(text(title, 16., 20., FontWeight::MEDIUM, idx::TEXT_STRONG).truncate()).child(sub))
                .child(body_sm(t!("modview.role_count", n = by.len()), FontWeight::MEDIUM, idx::TEXT_DEFAULT).flex_none()),
        )
        .when(!desc.is_empty(), |d| d.child(body_sm(desc, FontWeight::NORMAL, idx::TEXT_SUBTLE)))
        .child(div().flex().flex_wrap().items_center().gap(z(8.)).children(chips))
}

fn audit_panel<H: ModViewHost>(app: &H, m: &ModView, cx: &mut Context<H>) -> AnyElement {
    let entries = match &m.data.audit {
        None => vec![div().p(z(12.)).bg(tk(idx::BACKGROUND_BASE_LOWER)).child(spinner()).into_any_element()],
        Some(Err(())) => vec![div()
            .p(z(12.))
            .flex()
            .flex_col()
            .bg(tk(idx::BACKGROUND_BASE_LOWER))
            .child(body_sm(t!("modview.awkward"), FontWeight::SEMIBOLD, idx::TEXT_DEFAULT))
            .child(body_sm(t!("modview.broke"), FontWeight::NORMAL, idx::TEXT_MUTED))
            .into_any_element()],
        Some(Ok(list)) => list.iter().map(|e| audit_entry(app, m, e)).collect(),
    };
    let body = div()
        .flex()
        .flex_col()
        .gap(z(16.))
        .mt(z(1.))
        .px(z(16.))
        .py(z(12.))
        .child(div().flex().flex_col().child(text(t!("modview.action_log"), 14., 18., FontWeight::MEDIUM, idx::TEXT_DEFAULT).mb(z(8.))).child(container(entries)));
    panel_frame(vec![panel_header(back_title(cx), None, true, cx).into_any_element(), scroller("modview-audit-scroll", body)])
}

fn audit_entry<H: ModViewHost>(app: &H, m: &ModView, e: &Value) -> AnyElement {
    use phoenix_modals_ui::server_settings::audit;
    let action = e.get("action_type").and_then(Value::as_u64).unwrap_or(0) as u32;
    let actor = e.get("user_id").and_then(sf);
    let users = m.data.audit_users.as_array().cloned().unwrap_or_default();
    let name_of = |id: u64| -> String {
        users
            .iter()
            .find(|u| u.get("id").and_then(sf) == Some(id))
            .map(phoenix_modals_ui::server_settings::kit::user_name)
            .or_else(|| app.user(Id(id)).map(|u| u.display_name.to_string()))
            .unwrap_or_default()
    };
    let log = serde_json::json!({ "users": m.data.audit_users });
    let target = audit::target_name(&log, e, app);
    let count = e.get("options").and_then(|o| o.get("count")).and_then(|c| c.as_str().and_then(|s| s.parse().ok()).or_else(|| c.as_u64())).unwrap_or(0);
    let title = audit::sentence(action, &actor.map(name_of).unwrap_or_default(), &target, "", count);
    let id = e.get("id").and_then(sf).unwrap_or(0);
    let date = chrono::DateTime::from_timestamp(phoenix_modals_ui::server_settings::kit::snowflake_unix(id), 0).map(|d| phoenix_i18n::short_date(d.with_timezone(&chrono::Local))).unwrap_or_default();
    let reason = e.get("reason").and_then(Value::as_str).map(str::to_owned);
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(z(8.))
        .p(z(12.))
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .shadow(shadow(true, false))
        .mb(z(1.))
        .child(
            div()
                .w_full()
                .flex()
                .gap(z(4.))
                .child(div().flex_1().min_w_0().child(body_sm(title, FontWeight::SEMIBOLD, idx::TEXT_STRONG)))
                .child(body_sm(date, FontWeight::MEDIUM, idx::TEXT_STRONG).flex_none()),
        )
        .when_some(reason, |d, r| {
            d.child(
                div()
                    .flex()
                    .gap(z(4.))
                    .when_some(actor, |d, a| d.child(body_sm(format!("@{}", name_of(a)), FontWeight::MEDIUM, idx::TEXT_DEFAULT)))
                    .child(body_sm(r, FontWeight::NORMAL, idx::TEXT_MUTED)),
            )
        })
        .into_any_element()
}

pub fn go_history_page<H: ModViewHost>(app: &mut H, page: u32, cx: &mut Context<H>) {
    let Some((guild, user, tab, seq)) = with(|m| {
        m.data.history_page = page;
        m.data.history_page_results = if page == 0 { None } else { Some(None) };
        (m.guild, m.user, m.data.history_tab, m.seq)
    }) else {
        return;
    };
    scrollbar::handle("modview-history-scroll").set_offset(gpui::point(gpui::px(0.), gpui::px(0.)));
    cx.notify();
    if page == 0 {
        return;
    }
    let mut req = search_request(guild, user, tab);
    req.offset = page * HISTORY_PAGE;
    let fut = app.backend().search_messages(req);
    cx.spawn(async move |this, cx| {
        let r = fut.await;
        let _ = this.update(cx, |_, cx| {
            update(seq, |d| {
                if d.history_page == page && d.history_tab == tab {
                    d.history_page_results = Some(Some(r.unwrap_or_default()));
                }
            });
            cx.notify();
        });
    })
    .detach();
}

fn history_panel<H: ModViewHost>(app: &H, m: &ModView, cx: &mut Context<H>) -> AnyElement {
    let i = tab_index(m.data.history_tab);
    let total = m.data.counts[i].unwrap_or(0);
    let page = m.data.history_page;
    let list = if page == 0 { m.data.recent[i].as_ref() } else { m.data.history_page_results.as_ref().and_then(|r| r.as_ref()).map(|p| &p.messages) };
    let body = match list {
        None => div().p(z(16.)).child(spinner()),
        Some(list) => {
            let pages = history_pages(total);
            let pager = (pages > 1).then(|| {
                pager_with(page + 1, pages, std::rc::Rc::new(|a: &mut H, p: u32, cx: &mut Context<H>| go_history_page(a, p.saturating_sub(1), cx)), cx)
            });
            div().flex().flex_col().gap(z(16.)).mt(z(1.)).px(z(16.)).py(z(12.)).child(app.mod_view_history(list, cx)).children(pager)
        }
    };
    panel_frame(vec![panel_header(back_title(cx), None, true, cx).into_any_element(), scroller("modview-history-scroll", body)])
}

pub fn ensure_inputs<H: ModViewHost>(window: &mut gpui::Window, cx: &mut Context<H>) {
    let need = with(|m| m.panel == Panel::Permissions && m.perm_query.is_none()).unwrap_or(false);
    if need {
        let input = cx.new(|cx| gpui_component::input::InputState::new(window, cx).placeholder(t!("modview.search_permissions")));
        cx.observe(&input, |_, _, cx| cx.notify()).detach();
        with(|m| m.perm_query = Some(input));
    }
}

pub fn render<H: ModViewHost>(app: &H, window: &mut gpui::Window, cx: &mut Context<H>) -> Option<AnyElement> {
    let (guild, _, _) = current()?;
    if app.selected_guild() != Some(guild) {
        return None;
    }
    ensure_inputs(window, cx);
    VIEW.with(|v| {
        let v = v.borrow();
        let m = v.as_ref()?;
        let member = m.data.member.as_ref().and_then(|o| o.as_ref());
        let roles = m.data.roles.as_deref().unwrap_or_default();
        let owner = app.guild(m.guild).and_then(|g| g.owner) == Some(m.user);
        let member_roles = member.map(|mm| mm.roles.clone()).unwrap_or_default();
        let x = Ctx { guild: m.guild, user: m.user, owner, member, roles, member_roles };
        let theme = app.mod_view_profile_theme(m.user);
        let bg = theme.map(|t| c(profile_theme::composite(t, t.0))).unwrap_or(tk(idx::BACKGROUND_SURFACE_HIGH));
        let loading = m.data.member.is_none() || m.data.roles.is_none();
        let inner = if loading {
            div().flex_1().flex().items_center().justify_center().child(spinner())
        } else {
            let panel = |p: Panel, cx: &mut Context<H>| match p {
                Panel::Info => info_panel(app, m, &x, cx),
                Panel::Permissions => permissions_panel(m, &x, cx),
                Panel::AuditLog => audit_panel(app, m, cx),
                Panel::MessageHistory => history_panel(app, m, cx),
            };
            let elapsed = m.slide.map(|s| s.start.elapsed().as_secs_f32());
            let area = match (m.slide, elapsed) {
                (Some(s), Some(t)) if !spring_done(t) && s.from != m.panel => {
                    window.request_animation_frame();
                    let x = spring(t);
                    let reduced = phoenix_base::prefs::reduced_motion();
                    let (enter, leave) = if reduced { (0., 0.) } else { slide_offsets(x, s.forwards) };
                    let layer = |child: AnyElement, left: f32, opacity: f32| {
                        div().absolute().top_0().bottom_0().left(z(left)).w(z(AREA_W)).flex().flex_col().opacity(opacity).child(child)
                    };
                    let old = panel(s.from, cx);
                    let new = panel(m.panel, cx);
                    div()
                        .flex_1()
                        .min_h_0()
                        .relative()
                        .overflow_hidden()
                        .child(layer(old, leave, if reduced { x.clamp(0., 1.) } else { 1. }))
                        .child(layer(new, enter, if reduced { (1. - x.abs()).clamp(0., 1.) } else { 1. }))
                }
                _ => div().flex_1().min_h_0().flex().flex_col().child(panel(m.panel, cx)),
            };
            div().flex_1().min_h_0().relative().flex().flex_col().gap(z(8.)).p(z(8.)).text_color(tk(idx::TEXT_DEFAULT)).child(header_card(app, &x, cx)).child(area)
        };
        Some(
            div()
                .id("mod-view")
                .w(z(WIDTH))
                .flex_none()
                .h_full()
                .child(div().ml(z(8.)).h_full().flex().flex_col().gap(z(8.)).child(div().flex_1().min_h_0().flex().flex_col().rounded_l(z(8.)).overflow_hidden().bg(bg).child(inner)))
                .into_any_element(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn role(id: u64, position: i32, permissions: u64) -> RoleInfo {
        RoleInfo { id: Id(id), name: SharedString::from(format!("r{id}")), color: None, position, permissions }
    }

    #[test]
    fn permissions_follow_roles_and_ownership() {
        let roles = vec![role(1, 0, 1 << 10), role(5, 3, (1 << 1) | (1 << 40)), role(6, 2, 1 << 3)];
        assert_eq!(granted_by(&roles, Id(1), &[Id(5)], Id(7), false, 1), Some(vec![Id(5)]));
        assert_eq!(granted_by(&roles, Id(1), &[Id(5)], Id(7), false, 2), None);
        assert_eq!(granted_by(&roles, Id(1), &[Id(5), Id(6)], Id(7), false, 2), Some(vec![Id(6)]));
        assert_eq!(granted_by(&roles, Id(1), &[], Id(7), true, 2), Some(vec![Id(7)]));
        assert_eq!(granted_by(&roles, Id(1), &[], Id(7), false, 10), Some(vec![Id(1)]));
        assert_eq!(mod_chips(&roles, Id(1), &[Id(5)], false), vec![1, 40]);
        assert!(mod_chips(&roles, Id(1), &[], false).is_empty());
    }

    #[test]
    fn search_tabs_match_the_client() {
        let r = search_request(Id(1), Id(2), Tab::Media);
        assert_eq!((r.guild, r.authors.clone()), (Some(Id(1)), vec![Id(2)]));
        assert_eq!(r.attachment_extensions.len(), 12);
        assert_eq!(search_request(Id(1), Id(2), Tab::Links).has, vec!["link".to_string()]);
        assert_eq!(countdown(90_061), "1d 1h 1m 1s");
        assert_eq!(countdown(59), "59s");
    }
}
