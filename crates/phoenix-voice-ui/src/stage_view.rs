use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::Cell;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, FontWeight, Hsla, IntoElement, ParentElement, Pixels, Point, SharedString, Styled, Window, div, prelude::*};
use gpui_component::input::InputState;
use phoenix_backend::backend::Backend as _;
use phoenix_backend::voice_flags::flags;
use phoenix_host::AppHost;
use phoenix_model::{Channel, Id};
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::context_menu::{self, MenuItem};
use phoenix_ui_kit::icon::{Icon, icon};
use phoenix_ui_kit::tooltip::Tipped as _;

use crate::call::name_key;
use crate::call_controls::{FULLSCREEN, Look, POPOUT, center_button, center_button_ex, glyph, named, section, t, tray_icon};
use crate::stage::*;

pub trait StageHost: AppHost {
    fn stage_live(ch: &Channel) -> bool;
    fn stage_topic(ch: &Channel) -> Option<String>;
    fn stage_search_box(input: Option<&gpui::Entity<InputState>>) -> gpui::Div;
    fn stage_raise_hand(&mut self, ch: Id, raise: bool, cx: &mut Context<Self>);
    fn stage_set_self_suppress(&mut self, ch: Id, suppress: bool, cx: &mut Context<Self>);
    fn stage_set_user_suppress(&mut self, ch: Id, user: Id, suppress: bool, cx: &mut Context<Self>);
    fn stage_invite_to_speak(&mut self, ch: Id, user: Id, cx: &mut Context<Self>);
    fn stage_move_to_audience(&mut self, ch: Id, user: Id, cx: &mut Context<Self>);
    fn stage_end(&mut self, ch: Id, cx: &mut Context<Self>);
    fn open_stage_topic(&mut self, ch: Id, cx: &mut Context<Self>);
    fn stage_set_everyone_requests(&mut self, ch: Id, on: bool, cx: &mut Context<Self>);
    fn stage_leave(&mut self, cx: &mut Context<Self>);
}

pub fn voice_user_name<H: AppHost>(app: &H, user: Id) -> SharedString {
    app.member_nick(user).or_else(|| app.user(user).map(|u| u.display_name.clone())).unwrap_or_default()
}

pub fn audience<H: AppHost>(app: &H, ch: &Channel) -> Vec<Id> {
    let mut v: Vec<(String, u64)> = ch
        .voice_users
        .iter()
        .copied()
        .filter(|u| rts(flags(*u)) != Rts::OnStage)
        .map(|u| (name_key(&voice_user_name(app, u), u), u.0))
        .collect();
    v.sort();
    v.into_iter().map(|(_, u)| Id(u)).collect()
}

pub fn show_start<H: StageHost>(app: &H, ch: &Channel) -> bool {
    app.voice_channel() == Some(ch.id) && is_moderator(app, ch) && !H::stage_live(ch) && START_SKIPPED.with(|s| s.get()) != Some(ch.id)
}

thread_local! {
    static SIDEBAR: Cell<Option<Id>> = const { Cell::new(None) };
    static START_SKIPPED: Cell<Option<Id>> = const { Cell::new(None) };
    static LEAVE_MENU: Cell<Option<Point<Pixels>>> = const { Cell::new(None) };
    static QUERY: std::cell::RefCell<Option<gpui::Entity<InputState>>> = const { std::cell::RefCell::new(None) };
}

pub fn ensure_search<H: StageHost>(window: &mut Window, cx: &mut Context<H>) {
    if QUERY.with(|q| q.borrow().is_some()) {
        return;
    }
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(phoenix_i18n::t!("stage.search_audience")));
    cx.observe(&input, |_, _, cx| cx.notify()).detach();
    QUERY.with(|q| *q.borrow_mut() = Some(input));
}

pub fn set_query(text: &str, window: &mut Window, cx: &mut App) {
    if let Some(i) = QUERY.with(|q| q.borrow().clone()) {
        i.update(cx, |s, cx| s.set_value(text.to_string(), window, cx));
    }
}

pub fn open_sidebar(ch: Id) {
    SIDEBAR.with(|s| s.set(Some(ch)));
}

fn query(cx: &App) -> String {
    QUERY.with(|q| q.borrow().as_ref().map(|i| i.read(cx).value().trim().to_string()).unwrap_or_default())
}

pub fn filter_audience<'a>(query: &str, people: impl IntoIterator<Item = (Id, [&'a str; 3])>) -> Vec<Id> {
    people
        .into_iter()
        .filter(|(_, names)| query.is_empty() || names.iter().any(|n| !n.is_empty() && phoenix_search_ui::query::fuzzy(query, n)))
        .map(|(u, _)| u)
        .collect()
}

pub fn sidebar_open(ch: Id) -> bool {
    SIDEBAR.with(|s| s.get()) == Some(ch)
}

fn toggle_sidebar(ch: Id) {
    SIDEBAR.with(|s| s.set(if s.get() == Some(ch) { None } else { Some(ch) }));
}

fn requests_toggle<H: StageHost>(app: &H, ch: Id, cx: &mut Context<H>) -> AnyElement {
    let on = app.backend().everyone_overwrite(ch).is_some_and(|(e, _, _)| everyone_can_request(e));
    div()
        .id("stage-rts-toggle")
        .flex()
        .items_center()
        .gap(z(8.))
        .group(phoenix_ui_kit::controls::SWITCH_ROW)
        .cursor_pointer()
        .child(text(16., 20., FontWeight::MEDIUM, t(idx::TEXT_STRONG), phoenix_i18n::t!("stage.allow_requests")).flex_1().min_w_0())
        .child(div().flex_none().child(phoenix_ui_kit::controls::switch(("stage-rts-switch", ch.0), on)))
        .a11y_toggle(gpui::Role::Switch, on, || phoenix_i18n::t!("stage.allow_requests"))
        .on_click(cx.listener(move |a, _, _, cx| {
            a.stage_set_everyone_requests(ch, !on, cx);
            cx.notify();
        }))
        .into_any_element()
}

fn text(size: f32, line: f32, weight: FontWeight, color: Hsla, s: impl Into<SharedString>) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).font_weight(weight).text_color(color).child(s.into())
}

fn speaking_label(n: usize) -> SharedString {
    if n == 0 { phoenix_i18n::t!("stage.speaking_zero", n = n) } else { phoenix_i18n::t!("stage.speaking_other", n = n) }
}

pub fn header_summary<H: StageHost>(app: &H, ch: Id) -> Option<AnyElement> {
    let chan = stage_channel(app, ch)?;
    let muted = t(idx::TEXT_MUTED);
    let speaking = speakers(chan).len();
    let listening = chan.voice_users.len() - speaking;
    Some(
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(z(4.))
            .child(named("mic", 16., muted))
            .child(text(14., 18., FontWeight::NORMAL, muted, speaking_label(speaking)))
            .child(named("members", 16., muted))
            .child(text(14., 18., FontWeight::NORMAL, muted, phoenix_i18n::t!("stage.in_audience", n = listening)))
            .into_any_element(),
    )
}

pub fn header_topic<H: StageHost>(app: &H, ch: Id, cx: &mut Context<H>) -> Option<AnyElement> {
    let chan = stage_channel(app, ch)?;
    let topic = H::stage_topic(chan)?;
    let edit = is_moderator(app, chan);
    Some(
        div()
            .id("stage-topic")
            .flex_none()
            .max_w(z(320.))
            .min_w_0()
            .text_size(z(14.))
            .line_height(z(18.))
            .text_color(t(idx::TEXT_DEFAULT))
            .text_ellipsis()
            .child(SharedString::from(topic))
            .when(edit, |d| {
                d.cursor_pointer().tip(phoenix_i18n::t!("stage.edit")).a11y_button(|| phoenix_i18n::t!("stage.edit")).on_click(cx.listener(move |a, _, _, cx| a.open_stage_topic(ch, cx)))
            })
            .into_any_element(),
    )
}

pub fn audience_toggle<H: StageHost>(app: &H, ch: Id, cx: &mut Context<H>) -> Option<AnyElement> {
    let chan = stage_channel(app, ch)?;
    let open = sidebar_open(ch);
    let count = if can_mute(app, chan) { pending(chan) } else { 0 };
    let label = if open {
        phoenix_i18n::t!("stage.hide_audience")
    } else if count == 1 {
        phoenix_i18n::t!("stage.show_audience_pending_one", n = count)
    } else if count > 1 {
        phoenix_i18n::t!("stage.show_audience_pending_other", n = count)
    } else {
        phoenix_i18n::t!("stage.show_audience")
    };
    let color = t(if open { idx::INTERACTIVE_TEXT_ACTIVE } else { idx::INTERACTIVE_TEXT_DEFAULT });
    let badge = (count > 0).then(|| {
        div()
            .absolute()
            .bottom(z(-4.))
            .left(z(12.))
            .h(z(16.))
            .min_w(z(16.))
            .px(z(4.))
            .rounded_full()
            .bg(t(idx::BACKGROUND_FEEDBACK_NOTIFICATION))
            .flex()
            .items_center()
            .justify_center()
            .child(text(12., 16., FontWeight::SEMIBOLD, t(idx::WHITE), if count > 99 { "99+".to_owned() } else { count.to_string() }))
    });
    Some(
        div()
            .id("stage-audience-toggle")
            .relative()
            .size(z(24.))
            .rounded(z(8.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .tip(label)
            .child(named("members", 24., color))
            .children(badge)
            .on_click(cx.listener(move |_, _, _, cx| {
                toggle_sidebar(ch);
                cx.notify();
            }))
            .into_any_element(),
    )
}

fn icon_button(id: (&'static str, u64), icon: &str, tip: SharedString, enabled: bool) -> gpui::Stateful<gpui::Div> {
    let spoken = tip.clone();
    div()
        .id(id)
        .a11y_button(|| spoken)
        .size(z(32.))
        .flex_none()
        .rounded(z(8.))
        .flex()
        .items_center()
        .justify_center()
        .bg(t(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(t(idx::CONTROL_SECONDARY_BACKGROUND_HOVER))))
        .when(!enabled, |d| d.opacity(0.5))
        .tip(tip)
        .child(named(icon, 16., t(idx::CONTROL_SECONDARY_TEXT_DEFAULT)))
}

fn member_row<H: StageHost>(app: &H, ch: Id, user: Id, actions: bool, cx: &mut Context<H>) -> AnyElement {
    let name = voice_user_name(app, user);
    let awaiting = rts(flags(user)) == Rts::Awaiting;
    let row = div()
        .h(z(40.))
        .flex()
        .items_center()
        .gap(z(8.))
        .child(
            div()
                .id(("stage-member", user.0))
                .flex_1()
                .min_w_0()
                .h_full()
                .ml(z(-8.))
                .px(z(8.))
                .rounded(z(4.))
                .flex()
                .items_center()
                .gap(z(8.))
                .cursor_pointer()
                .hover(|s| s.bg(t(idx::BACKGROUND_MOD_SUBTLE)))
                .child(div().flex_none().child(phoenix_ui_kit::avatar::avatar(app.user(user), 32. * phoenix_theme::zoom())))
                .child(text(14., 18., FontWeight::MEDIUM, t(idx::TEXT_STRONG), name).flex_1().min_w_0().text_ellipsis()),
        );
    if !actions {
        return row.into_any_element();
    }
    let invite_tip = if awaiting { phoenix_i18n::t!("stage.invite_sent") } else { phoenix_i18n::t!("stage.invite_to_speak") };
    row.child(
        div()
            .flex()
            .gap(z(8.))
            .child(icon_button(("stage-invite", user.0), "sys/mic-arrow-right", invite_tip, !awaiting).when(!awaiting, |d| {
                d.on_click(cx.listener(move |a, _, _, cx| a.stage_set_user_suppress(ch, user, false, cx)))
            }))
            .child(
                icon_button(("stage-dismiss", user.0), "close-small", phoenix_i18n::t!("stage.dismiss"), true)
                    .on_click(cx.listener(move |a, _, _, cx| a.stage_set_user_suppress(ch, user, true, cx))),
            ),
    )
    .into_any_element()
}

fn section_header(label: SharedString) -> gpui::Div {
    div().h(z(40.)).pt(z(16.)).child(text(12., 16., FontWeight::SEMIBOLD, t(idx::TEXT_MUTED), label))
}

pub fn sidebar<H: StageHost>(app: &H, ch: Id, cx: &mut Context<H>) -> Option<AnyElement> {
    let chan = stage_channel(app, ch)?;
    if !sidebar_open(ch) {
        return None;
    }
    let mods = can_mute(app, chan);
    let manage = can_manage_requests(perms(app, chan));
    let reqs = requests(chan);
    let all = audience(app, chan);
    let q = if mods { query(cx) } else { String::new() };
    let searching = !q.is_empty();
    let names: Vec<(Id, [String; 3])> = all
        .iter()
        .map(|&u| {
            let user = app.user(u);
            let field = |f: fn(&phoenix_model::User) -> &SharedString| user.map(|x| f(x).to_string()).unwrap_or_default();
            (u, [field(|x| &x.name), field(|x| &x.display_name), app.member_nick(u).map(|n| n.to_string()).unwrap_or_default()])
        })
        .collect();
    let crowd = filter_audience(&q, names.iter().map(|(u, [a, b, c])| (*u, [a.as_str(), b.as_str(), c.as_str()])));
    let mut list = div().id("stage-audience-list").flex_1().min_h_0().px(z(16.)).overflow_y_scroll().flex().flex_col();
    if !reqs.is_empty() {
        list = list.child(section_header(phoenix_i18n::t!("stage.requests_count", n = reqs.len())));
        for &u in &reqs {
            list = list.child(member_row(app, ch, u, mods, cx));
        }
    }
    list = list.child(section_header(if searching {
        phoenix_i18n::t!("stage.audience_filtered", n = crowd.len(), total = all.len())
    } else {
        phoenix_i18n::t!("stage.audience_count", n = crowd.len())
    }));
    if crowd.is_empty() {
        let (title, body) = if searching {
            (phoenix_i18n::t!("stage.nobody_found"), phoenix_i18n::t!("stage.no_audience_match", query = q.clone()))
        } else {
            (phoenix_i18n::t!("stage.no_listeners"), phoenix_i18n::t!("stage.no_listeners_body"))
        };
        list = list.child(
            div()
                .h(z(88.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .text_center()
                .child(text(20., 24., FontWeight::SEMIBOLD, t(idx::TEXT_STRONG), title))
                .child(text(14., 18., FontWeight::NORMAL, t(idx::TEXT_DEFAULT), body).mt(z(8.))),
        );
    }
    for &u in &crowd {
        list = list.child(member_row(app, ch, u, false, cx));
    }
    let header = div()
        .h(z(48.))
        .flex_none()
        .px(z(16.))
        .flex()
        .items_center()
        .gap(z(8.))
        .border_b_1()
        .border_color(t(idx::BORDER_SUBTLE))
        .child(named("members", 24., t(idx::ICON_MUTED)))
        .child(text(16., 20., FontWeight::SEMIBOLD, t(idx::TEXT_STRONG), phoenix_i18n::t!("stage.audience")).flex_1())
        .child(
            div()
                .id("stage-audience-close")
                .size(z(24.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .tip(phoenix_i18n::t!("common.close"))
                .child(named("close-small", 24., t(idx::INTERACTIVE_TEXT_DEFAULT)))
                .on_click(cx.listener(move |_, _, _, cx| {
                    toggle_sidebar(ch);
                    cx.notify();
                })),
        );
    Some(
        div()
            .w(z(SIDEBAR_W))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(t(idx::BACKGROUND_BASE_LOW))
            .rounded_l(z(8.))
            .overflow_hidden()
            .child(header)
            .when(mods || manage, |d| {
                d.child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap(z(20.))
                        .pt(z(20.))
                        .px(z(16.))
                        .when(manage, |d| d.child(requests_toggle(app, ch, cx)))
                        .when(mods, |d| d.child(QUERY.with(|q| H::stage_search_box(q.borrow().as_ref())))),
                )
            })
            .child(list)
            .into_any_element(),
    )
}

pub fn empty_state() -> AnyElement {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(text(20., 24., FontWeight::MEDIUM, t(idx::TEXT_STRONG), phoenix_i18n::t!("stage.nobody_on_stage")))
        .into_any_element()
}

fn waiting_line(names: &[SharedString]) -> SharedString {
    match names {
        [] => SharedString::default(),
        [a] => phoenix_i18n::t!("stage.waiting_one", first = a),
        [a, b] => phoenix_i18n::t!("stage.waiting_two", first = a, second = b),
        [a, b, rest @ ..] if rest.len() == 1 => phoenix_i18n::t!("stage.waiting_more_one", first = a, second = b, n = rest.len()),
        [a, b, rest @ ..] => phoenix_i18n::t!("stage.waiting_more_other", first = a, second = b, n = rest.len()),
    }
}

fn prompt_card(id: &'static str, icon: &str, title: SharedString, body: Option<SharedString>) -> gpui::Stateful<gpui::Div> {
    let spoken = title.clone();
    div()
        .id(id)
        .a11y_button(|| spoken)
        .w(z(400.))
        .mt(z(8.))
        .p(z(16.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .gap(z(16.))
        .bg(t(idx::BACKGROUND_MOD_SUBTLE))
        .hover(|s| s.bg(t(idx::BACKGROUND_MOD_NORMAL)))
        .cursor_pointer()
        .child(
            div()
                .size(z(40.))
                .flex_none()
                .rounded_full()
                .bg(t(idx::BACKGROUND_BASE_LOW))
                .flex()
                .items_center()
                .justify_center()
                .child(named(icon, 20., t(idx::INTERACTIVE_TEXT_ACTIVE))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(text(16., 20., FontWeight::SEMIBOLD, t(idx::TEXT_STRONG), title))
                .children(body.map(|b| text(14., 18., FontWeight::NORMAL, t(idx::TEXT_DEFAULT), b))),
        )
}

pub fn start_screen<H: StageHost>(app: &H, ch: Id, cx: &mut Context<H>) -> Option<AnyElement> {
    let chan = stage_channel(app, ch)?;
    let names: Vec<SharedString> = chan.voice_users.iter().filter(|u| **u != app.me().id).map(|u| voice_user_name(app, *u)).collect();
    let waiting = waiting_line(&names);
    Some(
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(
                div()
                    .mt(z(24.))
                    .mb(z(24.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .text_center()
                    .child(text(32., 40., FontWeight::MEDIUM, t(idx::TEXT_STRONG), phoenix_i18n::t!("stage.waiting_title")))
                    .child(text(20., 24., FontWeight::MEDIUM, t(idx::TEXT_DEFAULT), phoenix_i18n::t!("stage.waiting_sub")).mt(z(8.))),
            )
            .child(prompt_card("stage-start", "stage", phoenix_i18n::t!("stage.start"), None).on_click(cx.listener(move |a, _, _, cx| a.open_stage_topic(ch, cx))))
            .child(
                prompt_card("stage-continue", "mic", phoenix_i18n::t!("stage.continue_without"), Some(phoenix_i18n::t!("stage.continue_without_body"))).on_click(cx.listener(
                    move |_, _, _, cx| {
                        START_SKIPPED.with(|s| s.set(Some(ch)));
                        cx.notify();
                    },
                )),
            )
            .when(!names.is_empty(), |d| {
                d.child(
                    div()
                        .mt(z(24.))
                        .max_w(z(400.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(z(8.))
                        .children(chan.voice_users.iter().filter(|u| **u != app.me().id).take(3).map(|u| phoenix_ui_kit::avatar::avatar(app.user(*u), 16. * phoenix_theme::zoom())))
                        .child(text(14., 18., FontWeight::NORMAL, t(idx::TEXT_DEFAULT), waiting)),
                )
            })
            .into_any_element(),
    )
}

fn mic_button<H: StageHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let muted = app.call_mic_muted();
    let (glyph_icon, look, color) = if muted {
        (Icon::MicOff, Look::Red, t(idx::RED_400))
    } else {
        (Icon::Mic, Look::Dark, t(idx::WHITE))
    };
    center_button_ex(
        "stage-mic",
        icon(glyph_icon, 20. * phoenix_theme::zoom(), color),
        look,
        true,
        Some(Rc::new(|a: &mut H, pos: Point<Pixels>, cx: &mut Context<H>| a.toggle_call_audio_menu(pos, cx))),
        app.call_audio_menu_open(),
        if muted { phoenix_i18n::t!("voice.unmute") } else { phoenix_i18n::t!("voice.mute") },
        |a: &mut H, cx| a.toggle_call_mic(cx),
        cx,
    )
}

fn hand_button<H: StageHost>(app: &H, chan: &Channel, cx: &mut Context<H>) -> AnyElement {
    let raised = flags(app.me().id).hand.is_some();
    let allowed = can_request(app, chan);
    let enabled = raised || allowed;
    let label = if raised {
        phoenix_i18n::t!("stage.cancel_request")
    } else if allowed {
        phoenix_i18n::t!("stage.request_to_speak")
    } else {
        phoenix_i18n::t!("stage.raise_disabled")
    };
    let color = t(if raised { idx::GREEN_300 } else { idx::WHITE });
    let ch = chan.id;
    let btn = center_button(
        "stage-hand",
        named("sys/hand-request-speak", 20., color),
        if raised { Look::Green } else { Look::Dark },
        false,
        label,
        move |a, cx| {
            if enabled {
                a.stage_raise_hand(ch, !raised, cx);
            }
        },
        cx,
    );
    if enabled { btn } else { div().opacity(0.5).child(btn).into_any_element() }
}

fn more_button<H: StageHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let open = app.call_tray_open(true);
    div()
        .relative()
        .child(center_button_ex(
            "stage-more",
            named("more-horizontal", 20., t(idx::WHITE)),
            Look::Dark,
            false,
            None,
            open,
            phoenix_i18n::t!("call.more"),
            |a: &mut H, cx| a.toggle_call_tray(true, cx),
            cx,
        ))
        .child(app.call_tray_probe(true))
        .into_any_element()
}

fn leave_button<H: StageHost>(app: &H, chan: &Channel, cx: &mut Context<H>) -> AnyElement {
    let split = H::stage_live(chan) && is_moderator(app, chan);
    let bg = t(idx::CONTROL_CRITICAL_PRIMARY_BACKGROUND_DEFAULT);
    let hover = t(idx::CONTROL_CRITICAL_PRIMARY_BACKGROUND_HOVER);
    let fg = t(idx::CONTROL_CRITICAL_PRIMARY_TEXT_DEFAULT);
    let main = div()
        .id("stage-leave")
        .w(z(65.))
        .h(z(49.))
        .flex()
        .items_center()
        .justify_center()
        .bg(bg)
        .hover(|s| s.bg(hover))
        .cursor_pointer()
        .when(split, |d| d.rounded_l(z(12.)))
        .when(!split, |d| d.rounded(z(12.)))
        .tip(phoenix_i18n::t!("stage.disconnect_quietly"))
        .child(icon(Icon::PhoneHangup, 20. * phoenix_theme::zoom(), fg))
        .a11y_button(|| phoenix_i18n::t!("stage.disconnect_quietly"))
        .on_click(cx.listener(|a, _, _, cx| a.stage_leave(cx)));
    if !split {
        return main.into_any_element();
    }
    div()
        .flex()
        .items_center()
        .child(main)
        .child(
            div()
                .id("stage-leave-caret")
                .w(z(24.))
                .h(z(49.))
                .ml(z(1.))
                .rounded_r(z(12.))
                .flex()
                .items_center()
                .justify_center()
                .bg(bg)
                .hover(|s| s.bg(hover))
                .cursor_pointer()
                .child(icon(Icon::Chevron, 16. * phoenix_theme::zoom(), fg))
                .a11y_button(|| phoenix_i18n::t!("a11y.leave_options"))
                .on_click(cx.listener(|_, ev: &gpui::ClickEvent, _, cx| {
                    LEAVE_MENU.with(|m| m.set(if m.get().is_some() { None } else { Some(ev.position()) }));
                    cx.notify();
                })),
        )
        .into_any_element()
}

pub fn leave_menu<H: StageHost>(ch: Id, cx: &mut Context<H>) -> Option<AnyElement> {
    let pos = LEAVE_MENU.with(|m| m.get())?;
    let e = cx.entity();
    let end = MenuItem::danger(phoenix_i18n::t!("stage.end_for_everyone"), Some(phoenix_theme::icons::path("settings/circle-x")), move |_, w: &mut Window, cx: &mut App| {
        LEAVE_MENU.with(|m| m.set(None));
        e.update(cx, |a, cx| a.stage_end(ch, cx));
        w.refresh();
    });
    let dismiss: context_menu::Dismiss = Rc::new(|w: &mut Window, _: &mut App| {
        LEAVE_MENU.with(|m| m.set(None));
        w.refresh();
    });
    Some(context_menu::render_anchored(pos, gpui::Anchor::BottomLeft, vec![end], dismiss))
}

pub fn tray<H: StageHost>(app: &H, chan: &Channel, cx: &mut Context<H>) -> AnyElement {
    let ch = chan.id;
    let me = flags(app.me().id);
    let connected = app.voice_channel() == Some(ch);
    let state = rts(me);
    let mute = can_mute(app, chan);
    let row = div().flex().items_center().gap(z(12.));
    if show_start(app, chan) {
        return row.child(leave_button(app, chan, cx)).into_any_element();
    }
    let mut buttons = section();
    if connected {
        buttons = buttons.child(hand_button(app, chan, cx));
    }
    let row = if state == Rts::OnStage || state == Rts::Awaiting || mute {
        if connected && ((mute && me.suppress) || state == Rts::Awaiting) {
            buttons = buttons.child(center_button(
                "stage-speak",
                named("sys/mic-arrow-right", 20., t(idx::WHITE)),
                Look::Dark,
                false,
                phoenix_i18n::t!("stage.speak_on_stage"),
                move |a, cx| a.stage_set_self_suppress(ch, false, cx),
                cx,
            ));
        }
        if connected && !me.suppress {
            buttons = buttons.child(center_button(
                "stage-audience",
                named("stage/group-arrow-down", 20., t(idx::WHITE)),
                Look::Dark,
                false,
                phoenix_i18n::t!("stage.leave_stage"),
                move |a, cx| a.stage_set_self_suppress(ch, true, cx),
                cx,
            ));
        }
        row.when(connected && !me.suppress, |r| r.child(section().child(mic_button(app, cx))))
    } else {
        row
    };
    row.child(buttons.child(more_button(app, cx))).child(leave_button(app, chan, cx)).into_any_element()
}

pub fn bottom<H: StageHost>(app: &H, ch: Id, cx: &mut Context<H>) -> Option<AnyElement> {
    let chan = stage_channel(app, ch)?;
    let tray_color = t(idx::INTERACTIVE_TEXT_DEFAULT);
    Some(
        div()
            .h(z(49.))
            .mt(z(19.))
            .mb(z(20.))
            .px(z(20.))
            .flex_none()
            .flex()
            .items_center()
            .gap(z(24.))
            .child(div().flex_1())
            .child(div().flex_none().flex().justify_center().child(tray(app, chan, cx)))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .justify_end()
                    .gap(z(24.))
                    .child(tray_icon("stage-popout", glyph(POPOUT, 24., tray_color), phoenix_i18n::t!("call.popout")).on_click(cx.listener(|a: &mut H, _, _, cx| a.open_call_popout(cx))))
                    .child(tray_icon("stage-fullscreen", glyph(FULLSCREEN, 24., tray_color), phoenix_i18n::t!("call.fullscreen")).on_click(cx.listener(|_, _, w, _| w.toggle_fullscreen()))),
            )
            .into_any_element(),
    )
}

pub fn user_items<H: StageHost>(app: &H, ch: Id, user: Id, e: &gpui::Entity<H>) -> Vec<MenuItem> {
    let Some(chan) = stage_channel(app, ch) else { return Vec::new() };
    if user == app.me().id || !can_mute(app, chan) {
        return Vec::new();
    }
    let e = e.clone();
    if rts(flags(user)) == Rts::OnStage {
        vec![MenuItem::action(phoenix_i18n::t!("stage.move_to_audience"), None, move |_, _, cx: &mut App| {
            e.update(cx, |a, cx| a.stage_move_to_audience(ch, user, cx))
        })]
    } else {
        vec![MenuItem::action(phoenix_i18n::t!("stage.invite_to_speak_menu"), None, move |_, _, cx: &mut App| {
            e.update(cx, |a, cx| a.stage_invite_to_speak(ch, user, cx))
        })]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_backend::perms::{ADMINISTRATOR, MANAGE_CHANNELS, MANAGE_ROLES, MUTE_MEMBERS};
    use phoenix_model::VoiceFlags;

    #[test]
    fn everyone_request_toggle_follows_the_client_overwrite_math() {
        assert_eq!(toggled_overwrite(0, REQUEST_TO_SPEAK, REQUEST_TO_SPEAK, true), (REQUEST_TO_SPEAK, 0));
        assert_eq!(toggled_overwrite(REQUEST_TO_SPEAK | 1, 0, REQUEST_TO_SPEAK, false), (1, REQUEST_TO_SPEAK));
        assert!(everyone_can_request(REQUEST_TO_SPEAK | 1));
        assert!(!everyone_can_request(1));
        assert!(can_manage_requests(MANAGE_ROLES));
        assert!(can_manage_requests(MANAGE_CHANNELS));
        assert!(can_manage_requests(ADMINISTRATOR));
        assert!(!can_manage_requests(MUTE_MEMBERS));
    }

    #[test]
    fn start_notification_defaults_on_up_to_fifty_thousand_members() {
        assert!(notify_by_default(Some(50_000)));
        assert!(!notify_by_default(Some(50_001)));
        assert!(!notify_by_default(None));
    }

    fn f(suppress: bool, hand: Option<i64>) -> VoiceFlags {
        VoiceFlags { suppress, hand, ..Default::default() }
    }

    #[test]
    fn request_to_speak_state_follows_the_client() {
        assert_eq!(rts(f(true, Some(1))), Rts::Requested);
        assert_eq!(rts(f(false, Some(1))), Rts::Awaiting);
        assert_eq!(rts(f(false, None)), Rts::OnStage);
        assert_eq!(rts(f(true, None)), Rts::None);
    }

    #[test]
    fn audience_search_matches_username_global_name_or_nick() {
        let people = [(Id(1), ["roxas", "Roxas", ""]), (Id(2), ["glados", "GLaDOS", "Caroline"]), (Id(3), ["wheatley", "", ""])];
        assert_eq!(filter_audience("", people), vec![Id(1), Id(2), Id(3)]);
        assert_eq!(filter_audience("crl", people), vec![Id(2)]);
        assert_eq!(filter_audience("WHT", people), vec![Id(3)]);
        assert!(filter_audience("zz", people).is_empty());
    }

    #[test]
    fn requests_sort_by_raise_time_then_id() {
        let users = [(Id(9), f(true, Some(20))), (Id(3), f(true, Some(10))), (Id(4), f(false, None)), (Id(2), f(false, Some(20))), (Id(5), f(true, None))];
        assert_eq!(request_order(&users), vec![Id(3), Id(2), Id(9)]);
    }

    #[test]
    fn stage_moderator_needs_all_three_permissions() {
        assert!(has_all(STAGE_MODERATOR, STAGE_MODERATOR));
        assert!(!has_all(MANAGE_CHANNELS | MUTE_MEMBERS, STAGE_MODERATOR));
        assert!(has_all(ADMINISTRATOR, STAGE_MODERATOR));
        assert!(!has_all(0, REQUEST_TO_SPEAK));
    }

    #[test]
    fn waiting_summary_lists_two_names_then_counts_the_rest() {
        assert!(waiting_line(&[]).is_empty());
        let names: Vec<SharedString> = ["A", "B", "C", "D"].into_iter().map(SharedString::from).collect();
        assert!(waiting_line(&names[..1]).contains('A'));
        let two = waiting_line(&names[..2]);
        assert!(two.contains('A') && two.contains('B'));
        assert!(waiting_line(&names).contains('2'));
    }
}
