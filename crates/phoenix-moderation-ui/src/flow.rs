use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, svg};
use phoenix_backend::{
    backend::BackendError,
    types::{connections::LinkedAccount, home::{Membership, NavReply, NavRequest}},
};
use phoenix_i18n::t;
use phoenix_media::emoji::emoji_element;
use phoenix_modals_ui::{host::ModalsHost, server_settings::kit::btn_sm};
use phoenix_model::{Id, ImageRef, acronym};
use phoenix_settings_ui::{art::connection_icon, platforms::platform_label};
use phoenix_theme::{c, generated::{global, idx}, icons, tok, z};
use phoenix_ui_kit::{controls::{BtnKind, button}, tooltip::tip};
use serde_json::Value;

use crate::join::*;

pub trait JoinHost: ModalsHost {
    const NOTICE_H: f32;
    fn join_nav(&mut self, req: NavRequest, cx: &mut Context<Self>, done: impl FnOnce(&mut Self, Result<NavReply, BackendError>, &mut Context<Self>) + 'static);
    fn join_fetch_connections(&self, cx: &mut Context<Self>);
    fn join_linked_accounts() -> Option<Vec<LinkedAccount>>;
    fn join_connect(&mut self, kind: &str, cx: &mut Context<Self>);
    fn join_discovery_open() -> bool;
    fn join_guild_left(&mut self, guild: Id, cx: &mut Context<Self>);
    fn join_channel_nsfw(&self, channel: Id) -> bool;
    fn join_channel_spoiler(&self, channel: Id) -> Option<(SharedString, Option<SharedString>)>;
    fn join_leave_nsfw(&mut self, cx: &mut Context<Self>);
    fn join_checkbox(on: bool) -> Div;
    fn join_splash_tint(url: &str, cx: &mut gpui::App) -> Option<[u8; 3]>;
    fn join_membership(&self, guild: Id) -> Option<Membership>;
    fn join_features(&self, guild: Id) -> Vec<String>;
}

const DROPDOWN_REOPEN_GUARD: std::time::Duration = std::time::Duration::from_millis(250);
const DROPDOWN_MAX_H: f32 = 320.;

#[derive(Default)]
struct JoinFlowState {
    lurking: HashSet<Id>,
    lurking_pending: HashSet<Id>,
    nsfw_accepted_channels: HashSet<Id>,
    nsfw_accepted_guilds: HashSet<Id>,
    spoiler_agreed: HashSet<Id>,
    verification_levels: HashMap<Id, u8>,
    active_screen: Option<ActiveScreen>,
    onboarding: HashMap<Id, OnboardingData>,
    step: Step,
    cover_shown: Option<std::time::Instant>,
    onboarding_selected: HashMap<String, HashSet<String>>,
    verification: HashMap<Id, MemberVerification>,
    rules_read: bool,
    error: Option<SharedString>,
    busy: bool,
    preview: bool,
    member_counts: HashMap<Id, HashMap<String, u64>>,
    count_shown: Option<(String, std::time::Instant)>,
    dropdown_open: bool,
    dropdown_closed: Option<std::time::Instant>,
    applications: HashMap<String, (String, Option<String>)>,
    rules_accepted: HashSet<(Id, Id)>,
    onboarding_offered: HashSet<(Id, Id)>,
}

thread_local! {
    static STATE: RefCell<JoinFlowState> = RefCell::new(JoinFlowState::default());
}

pub fn mark_lurking(guild: Id) {
    STATE.with(|s| {
        s.borrow_mut().lurking.insert(guild);
    });
}

pub fn clear_lurking(guild: Id) {
    STATE.with(|s| {
        let mut state = s.borrow_mut();
        state.lurking.remove(&guild);
        state.lurking_pending.remove(&guild);
    });
}

pub fn is_lurking(guild: Id) -> bool {
    STATE.with(|s| s.borrow().lurking.contains(&guild))
}

pub fn set_verification_level(guild: Id, level: u8) {
    STATE.with(|s| {
        s.borrow_mut().verification_levels.insert(guild, level);
    });
}

pub fn is_nsfw_accepted(channel: Id, guild: Option<Id>) -> bool {
    STATE.with(|s| {
        let st = s.borrow();
        st.nsfw_accepted_channels.contains(&channel)
            || guild.is_some_and(|g| st.nsfw_accepted_guilds.contains(&g))
    })
}

pub fn spoiler_agreed(channel: Id) -> bool {
    STATE.with(|s| s.borrow().spoiler_agreed.contains(&channel))
}

pub fn set_spoiler_agreed(channel: Id, on: bool) {
    STATE.with(|s| {
        let set = &mut s.borrow_mut().spoiler_agreed;
        if on {
            set.insert(channel);
        } else {
            set.remove(&channel);
        }
    });
}

pub fn accept_nsfw_channel(channel: Id) {
    STATE.with(|s| {
        s.borrow_mut().nsfw_accepted_channels.insert(channel);
    });
}

pub fn accept_nsfw_guild(guild: Id) {
    STATE.with(|s| {
        s.borrow_mut().nsfw_accepted_guilds.insert(guild);
    });
}

pub fn open_onboarding_preview<H: JoinHost>(guild: Id, data: OnboardingData, cx: &mut Context<H>) {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.active_screen = Some(ActiveScreen::Onboarding(guild));
        st.step = Step::Cover;
        st.cover_shown = None;
        st.rules_read = false;
        st.onboarding_selected.clear();
        st.error = None;
        st.busy = false;
        st.preview = true;
        st.count_shown = None;
        st.dropdown_open = false;
        st.onboarding.insert(guild, data);
    });
    cx.notify();
}

pub fn preview_jump(step: Step, rules: Option<(Id, MemberVerification)>) {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.step = step;
        if let Some((g, v)) = rules {
            st.verification.insert(g, v);
        }
    });
}

pub fn preview_select(prompt: &str, option: &str, counts: Option<(Id, HashMap<String, u64>)>, dropdown_open: bool) {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.onboarding_selected.entry(prompt.to_owned()).or_default().insert(option.to_owned());
        st.count_shown = Some((option.to_owned(), std::time::Instant::now()));
        st.dropdown_open = dropdown_open;
        if let Some((g, c)) = counts {
            st.member_counts.insert(g, c);
        }
    });
}

pub fn is_preview() -> bool {
    STATE.with(|s| s.borrow().preview)
}

fn rules_pending<H: JoinHost>(app: &H, guild: Id) -> Option<Membership> {
    if is_lurking(guild) {
        return None;
    }
    let member = app.join_membership(guild);
    if !rules_due(&app.join_features(guild), member) {
        return None;
    }
    member.filter(|m| !STATE.with(|s| s.borrow().rules_accepted.contains(&(m.user, guild))))
}

pub fn offer_onboarding<H: JoinHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(guild) = app.selected_guild() else { return };
    if is_lurking(guild) || STATE.with(|s| s.borrow().active_screen.is_some()) {
        return;
    }
    let member = app.join_membership(guild);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let Some(m) = member.filter(|_| onboarding_due(&app.join_features(guild), member, now)) else { return };
    if STATE.with(|s| s.borrow_mut().onboarding_offered.insert((m.user, guild))) {
        open_onboarding(app, guild, cx);
    }
}

pub fn forget_guild(guild: Id) {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.rules_accepted.retain(|(_, g)| *g != guild);
        st.onboarding_offered.retain(|(_, g)| *g != guild);
        if matches!(st.active_screen, Some(ActiveScreen::Onboarding(g) | ActiveScreen::Rules(g)) if g == guild) {
            st.active_screen = None;
        }
    });
}

pub fn open_onboarding<H: JoinHost>(app: &mut H, guild: Id, cx: &mut Context<H>) {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.active_screen = Some(ActiveScreen::Onboarding(guild));
        st.step = Step::Cover;
        st.cover_shown = None;
        st.rules_read = false;
        st.onboarding_selected.clear();
        st.onboarding.remove(&guild);
        st.verification.remove(&guild);
        st.error = None;
        st.busy = false;
        st.preview = false;
        st.count_shown = None;
        st.dropdown_open = false;
    });
    if rules_pending(app, guild).is_some() {
        fetch_verification(app, guild, cx);
    }
    app.join_nav(NavRequest::FetchRoleMemberCounts(guild), cx, move |_, res, cx| {
        if let Ok(NavReply::Json(v)) = res {
            STATE.with(|s| s.borrow_mut().member_counts.insert(guild, parse_role_member_counts(&v)));
            cx.notify();
        }
    });
    app.join_fetch_connections(cx);
    app.join_nav(NavRequest::FetchOnboarding(guild), cx, move |a, res, cx| {
        let data = match res {
            Ok(NavReply::Json(v)) => Some(parse_onboarding(&v)).filter(has_choices),
            _ => None,
        };
        let shown = STATE.with(|s| {
            let mut st = s.borrow_mut();
            if st.preview || st.active_screen != Some(ActiveScreen::Onboarding(guild)) {
                return false;
            }
            match data {
                Some(data) => {
                    st.onboarding.insert(guild, data);
                    true
                }
                None => {
                    st.active_screen = None;
                    false
                }
            }
        });
        if shown {
            fetch_applications(a, guild, cx);
        }
        cx.notify();
    });
    cx.notify();
}

pub fn open_rules<H: JoinHost>(app: &mut H, guild: Id, cx: &mut Context<H>) {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.active_screen = Some(ActiveScreen::Rules(guild));
        st.step = Step::Rules;
        st.rules_read = false;
        st.error = None;
        st.busy = false;
        st.preview = false;
    });
    fetch_verification(app, guild, cx);
    cx.notify();
}

fn fetch_verification<H: JoinHost>(app: &mut H, guild: Id, cx: &mut Context<H>) {
    app.join_nav(NavRequest::FetchMemberVerification(guild), cx, move |_, res, cx| {
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            match res {
                Ok(NavReply::Json(v)) => {
                    st.verification.insert(guild, parse_member_verification(&v));
                }
                Ok(_) => {}
                Err(e) if st.step == Step::Rules => st.error = Some(e.0.into()),
                Err(_) => {}
            }
        });
        cx.notify();
    });
}

pub fn close_screen<H: JoinHost>(cx: &mut Context<H>) {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.active_screen = None;
        st.busy = false;
        st.error = None;
        st.preview = false;
    });
    cx.notify();
}

pub fn escape_screen<H: JoinHost>(cx: &mut Context<H>) -> bool {
    let open = STATE.with(|s| s.borrow().active_screen.is_some());
    if open {
        close_screen(cx);
    }
    open
}

fn showing(guild: Id) -> bool {
    STATE.with(|s| matches!(s.borrow().active_screen, Some(ActiveScreen::Onboarding(g) | ActiveScreen::Rules(g)) if g == guild))
}

pub fn finish_lurking<H: JoinHost>(app: &mut H, guild: Id, join: bool, cx: &mut Context<H>) {
    if !is_lurking(guild) || !STATE.with(|s| s.borrow_mut().lurking_pending.insert(guild)) {
        return;
    }
    let request = if join { NavRequest::JoinGuild(guild) } else { NavRequest::LeaveGuild { guild, lurking: true } };
    app.join_nav(request, cx, move |app, result, cx| {
        STATE.with(|s| s.borrow_mut().lurking_pending.remove(&guild));
        match result {
            Ok(_) => {
                if !join && app.guild(guild).is_some() {
                    app.join_guild_left(guild, cx);
                } else {
                    clear_lurking(guild);
                }
            }
            Err(error) if is_lurking(guild) => {
                app.parity_toast(t!("join_flow.preview_action_failed", error = error.0), cx);
            }
            Err(_) => {}
        }
    });
    cx.notify();
}

pub fn lurker_banner<H: JoinHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    if H::join_discovery_open() {
        return None;
    }
    let gid = app.selected_guild()?;
    if !is_lurking(gid) {
        return None;
    }
    let guild_name = app.guild(gid).map(|g| g.name.clone()).unwrap_or_default();
    let pending = STATE.with(|s| s.borrow().lurking_pending.contains(&gid));
    let props = crate::gates::LurkerProps { guild_name, pending, left: phoenix_theme::m::server_bar_w(), height: H::NOTICE_H };
    Some(
        crate::gates::LurkerBanner::new(props)
            .on_back(cx.listener(move |app, _, _, cx| finish_lurking(app, gid, false, cx)))
            .on_join(cx.listener(move |app, _, _, cx| finish_lurking(app, gid, true, cx)))
            .into_any_element(),
    )
}

pub fn verification_banner<H: JoinHost>(app: &H, _cx: &mut Context<H>) -> Option<AnyElement> {
    let gid = app.selected_guild()?;
    let level = STATE.with(|s| s.borrow().verification_levels.get(&gid).copied().unwrap_or(0));
    let message = crate::gates::verification_message(verification_gate(level))?;
    Some(crate::gates::VerificationBanner { message }.into_any_element())
}

pub fn rules_banner<H: JoinHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let gid = app.selected_guild()?;
    rules_pending(app, gid)?;
    Some(
        div()
            .id("member-rules-banner")
            .flex_none()
            .mx(z(16.))
            .mb(z(8.))
            .px(z(16.))
            .py(z(8.))
            .rounded(z(8.))
            .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
            .flex()
            .items_center()
            .justify_between()
            .gap(z(12.))
            .child(txt(t!("join_flow.pending_notice"), 14., 18., FontWeight::MEDIUM, idx::TEXT_DEFAULT).min_w_0())
            .child(
                nav_button("member-rules-open", t!("join_flow.pending_button"), BtnKind::Primary, None, false)
                    .flex_none()
                    .on_click(cx.listener(move |a, _, _, cx| open_rules(a, gid, cx))),
            )
            .into_any_element(),
    )
}

pub fn nsfw_gate<H: JoinHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let ch_id = app.selected_channel()?;
    let is_nsfw = app.join_channel_nsfw(ch_id);
    if !is_nsfw || is_nsfw_accepted(ch_id, app.selected_guild()) {
        return None;
    }
    Some(
        crate::gates::NsfwGate::new()
            .on_nope(cx.listener(|a, _, _, cx| {
                a.join_leave_nsfw(cx);
            }))
            .on_continue(cx.listener(move |_, _, _, cx| {
                accept_nsfw_channel(ch_id);
                cx.notify();
            }))
            .into_any_element(),
    )
}

pub fn spoiler_gate<H: JoinHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let ch_id = app.selected_channel()?;
    if spoiler_agreed(ch_id) || (app.join_channel_nsfw(ch_id) && !is_nsfw_accepted(ch_id, app.selected_guild())) {
        return None;
    }
    let (name, topic) = app.join_channel_spoiler(ch_id)?;
    Some(
        crate::gates::NsfwGate::spoiler(name, topic)
            .on_nope(cx.listener(|a, _, _, cx| a.join_leave_nsfw(cx)))
            .on_continue(cx.listener(move |_, _, _, cx| {
                set_spoiler_agreed(ch_id, true);
                cx.notify();
            }))
            .into_any_element(),
    )
}

pub fn render_screen<H: JoinHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let active = STATE.with(|s| s.borrow().active_screen)?;
    let screen = match active {
        ActiveScreen::Onboarding(guild) => render_onboarding(app, guild, cx),
        ActiveScreen::Rules(guild) => render_rules(app, guild, cx),
    };
    if is_preview() {
        return Some(screen);
    }
    let close = nav_button("join-close", t!("common.close"), BtnKind::Secondary, None, false).on_click(cx.listener(|_, _, _, cx| close_screen(cx)));
    Some(div().absolute().inset_0().child(screen).child(div().absolute().top(z(16.)).right(z(16.)).child(close)).into_any_element())
}

thread_local! {
    static RULES_SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
}

fn txt(t: impl Into<SharedString>, size: f32, line: f32, weight: FontWeight, color: usize) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).font_weight(weight).text_color(c(tok(color))).child(t.into())
}

fn nav_button(id: &'static str, label: SharedString, kind: BtnKind, icon: Option<(&'static str, bool)>, disabled: bool) -> gpui::Stateful<gpui::Div> {
    let spoken = label.clone();
    let fg = if matches!(kind, BtnKind::Primary) { idx::CONTROL_PRIMARY_TEXT_DEFAULT } else { idx::CONTROL_SECONDARY_TEXT_DEFAULT };
    let b = button(id, SharedString::default(), kind).a11y_button(|| spoken).gap(z(8.));
    let ic = |name: &'static str| gpui::svg().path(icons::path(name)).flex_none().size(z(20.)).text_color(c(tok(fg)));
    let b = match icon {
        Some((name, true)) => b.child(ic(name)).child(label),
        Some((name, false)) => b.child(label).child(ic(name)),
        None => b.child(label),
    };
    b.when(disabled, |d| d.opacity(0.5).cursor_not_allowed())
}

fn panel(id: &'static str, scroller: gpui::Stateful<gpui::Div>, nav: gpui::Div, overlay: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .w(z(800.))
        .max_w(gpui::relative(0.9))
        .h(z(640.))
        .max_h(gpui::relative(0.9))
        .rounded(z(12.))
        .bg(c(tok(idx::MODAL_BACKGROUND)))
        .flex()
        .flex_col()
        .relative()
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(scroller.flex_1().min_h_0().px(z(100.)).pt(z(80.)).pb(z(40.)))
        .when(overlay, |d| {
            d.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(z(78.))
                    .h(z(80.))
                    .bg(gpui::linear_gradient(
                        0.,
                        gpui::linear_color_stop(c(tok(idx::MODAL_BACKGROUND)), 0.),
                        gpui::linear_color_stop(c(tok(idx::MODAL_BACKGROUND)).opacity(0.), 1.),
                    )),
            )
        })
        .child(nav.flex_none().flex().flex_wrap().items_center().justify_between().gap(z(12.)).p(z(20.)).rounded_b(z(12.)).bg(c(tok(idx::BACKGROUND_BASE_LOWER))))
}

fn splash_of<H: JoinHost>(app: &H, guild: Id) -> Option<SharedString> {
    let hash = app.guild(guild)?.splash.clone()?;
    Some(splash_url(guild, &hash, 1920., 1.5))
}

pub fn splash_tint_stops(rgb: [u8; 3]) -> (gpui::Hsla, gpui::Hsla) {
    let [r, g, b] = rgb.map(|v| f32::from(v) / 255.);
    let top = gpui::Rgba { r, g, b, a: 0.16 }.into();
    let bottom = gpui::Rgba { r, g, b, a: 1. }.into();
    (top, bottom)
}

fn page<H: JoinHost>(id: &'static str, splash: Option<SharedString>, content: impl IntoElement, footer: Option<SharedString>, cx: &mut gpui::App) -> AnyElement {
    let shade = c(tok(idx::PRIMARY_800));
    let tint = splash.as_ref().and_then(|url| H::join_splash_tint(url, cx));
    div()
        .id(id)
        .absolute()
        .inset_0()
        .occlude()
        .overflow_hidden()
        .when(splash.is_none(), |d| d.bg(c(tok(idx::BG_ANIMATED_GRADIENT_BACKGROUND_NOT_BLACK))).rounded(z(16.)))
        .when_some(splash, |d, url| {
            d.child(gpui::img(url).absolute().top_0().left_0().size_full().object_fit(gpui::ObjectFit::Cover))
                .when_some(tint.map(splash_tint_stops), |d, (top, bottom)| {
                    d.child(div().absolute().top_0().left_0().size_full().bg(gpui::linear_gradient(180., gpui::linear_color_stop(top, 0.), gpui::linear_color_stop(bottom, 1.))))
                })
                .child(
                div().absolute().top_0().left_0().size_full().bg(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(shade.opacity(0.5), 0.),
                    gpui::linear_color_stop(shade, 1.),
                )),
            )
        })
        .flex()
        .items_center()
        .justify_center()
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(content)
        .when_some(footer, |d, f| {
            d.child(
                div()
                    .absolute()
                    .bottom(z(16.))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(txt(f, 14., 18., FontWeight::MEDIUM, idx::TEXT_DEFAULT).text_center()),
            )
        })
        .into_any_element()
}

fn cover<H: JoinHost>(app: &H, guild: Id) -> gpui::Div {
    let g = app.guild(guild);
    let name = g.map(|g| g.name.to_string()).unwrap_or_default();
    let icon = match g.map(|g| &g.icon) {
        Some(ImageRef::Url(u)) => gpui::img(gpui::ImageSource::from(u.clone())).size(z(135.)).rounded(z(42.)).into_any_element(),
        _ => div()
            .size(z(135.))
            .rounded(z(42.))
            .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
            .flex()
            .items_center()
            .justify_center()
            .text_size(z(40.))
            .text_color(c(tok(idx::TEXT_STRONG)))
            .child(acronym(&name))
            .into_any_element(),
    };
    div()
        .h(z(640.))
        .px(z(24.))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(z(12.))
                .child(icon)
                .child(
                    div()
                        .max_w(z(500.))
                        .p(z(24.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .text_center()
                        .child(txt(t!("join_flow.welcome", name = name), 20., 24., FontWeight::NORMAL, idx::TEXT_OVERLAY_LIGHT).mb(z(16.)))
                        .child(txt(t!("join_flow.customize"), 32., 40., FontWeight::MEDIUM, idx::TEXT_OVERLAY_LIGHT)),
                ),
        )
}

pub const MEMBER_COUNT_FOR: std::time::Duration = std::time::Duration::from_secs(3);

fn shown_count(opt: &OnboardingOption, selected: bool, counts: Option<&HashMap<String, u64>>, shown: Option<&(String, std::time::Instant)>) -> u64 {
    match (counts, shown) {
        (Some(c), Some((id, at))) if selected && *id == opt.id && at.elapsed() < MEMBER_COUNT_FOR => option_member_count(&opt.role_ids, c),
        _ => 0,
    }
}

fn member_bubble(n: u64) -> gpui::Div {
    div()
        .absolute()
        .top(z(-10.))
        .right(z(20.))
        .h(z(20.))
        .px(z(8.))
        .rounded(z(10.))
        .bg(c(tok(idx::BRAND_500)))
        .flex()
        .items_center()
        .justify_center()
        .whitespace_nowrap()
        .child(txt(format!("+{n}"), 12., 16., FontWeight::NORMAL, idx::TEXT_OVERLAY_LIGHT))
}

fn option_card<H: JoinHost>(idx_: usize, opt: &OnboardingOption, selected: bool, pid: String, single: bool, count: u64, cx: &mut Context<H>) -> AnyElement {
    let oid = opt.id.clone();
    let emoji = opt.emoji.clone();
    let spoken: SharedString = opt.title.clone().into();
    div()
        .id(("onb-opt", idx_))
        .relative()
        .flex()
        .items_center()
        .rounded(z(12.))
        .border_1()
        .when(!selected, |d| {
            d.bg(c(tok(idx::BACKGROUND_MOD_MUTED)))
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))).border_color(c(tok(idx::BORDER_MUTED))))
                .active(|s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
        })
        .when(selected, |d| {
            d.bg(c(tok(idx::OPACITY_BLURPLE_8)))
                .border_color(c(tok(idx::BACKGROUND_BRAND)))
                .active(|s| s.bg(c(tok(idx::OPACITY_BLURPLE_12))))
        })
        .cursor_pointer()
        .a11y_toggle(gpui::Role::CheckBox, selected, || spoken.clone())
        .on_click(cx.listener(move |_, _, _, cx| {
            pick_option(&pid, &oid, single, cx);
        }))
        .child(
            div()
                .flex_grow(1.)
                .flex()
                .items_center()
                .px(z(16.))
                .py(z(12.))
                .when(!emoji.is_empty(), |d| d.child(div().flex_none().mr(z(12.)).child(emoji_element(&emoji, f32::from(z(22.))))))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(z(4.))
                        .child(txt(opt.title.clone(), 16., 20., FontWeight::MEDIUM, idx::TEXT_STRONG))
                        .when(!opt.description.is_empty(), |d| d.child(txt(opt.description.clone(), 12., 16., FontWeight::NORMAL, idx::TEXT_DEFAULT))),
                ),
        )
        .when(selected, |d| {
            d.child(
                div()
                    .absolute()
                    .top(z(-10.))
                    .right(z(-10.))
                    .size(z(20.))
                    .rounded_full()
                    .bg(c(tok(idx::BRAND_500)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(gpui::svg().path(icons::path("check")).size(z(10.)).text_color(gpui::white())),
            )
        })
        .when(count > 0, |d| d.child(member_bubble(count)))
        .into_any_element()
}

fn pick_option<H: JoinHost>(pid: &str, oid: &str, single: bool, cx: &mut Context<H>) {
    let now_selected = STATE.with(|s| {
        let mut st = s.borrow_mut();
        let set = st.onboarding_selected.entry(pid.to_owned()).or_default();
        toggle_option(set, oid, single);
        let on = set.contains(oid);
        st.count_shown = on.then(|| (oid.to_owned(), std::time::Instant::now()));
        on
    });
    if now_selected {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(MEMBER_COUNT_FOR).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
    cx.notify();
}

fn help_line(text: &str) -> gpui::Div {
    let mut d = div()
        .max_w(z(300.))
        .ml(z(12.))
        .flex()
        .flex_wrap()
        .justify_end()
        .text_size(z(12.))
        .line_height(z(16.))
        .text_color(c(tok(idx::TEXT_MUTED)));
    let mut words = Vec::new();
    for (seg, on) in help_segments(text) {
        for w in seg.split_inclusive(' ') {
            words.push((w.to_owned(), on));
        }
    }
    for (w, on) in words {
        let w = w.replace(' ', "\u{a0}");
        d = d.child(div().when(on, |d| d.text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE)))).child(w));
    }
    d
}

fn chosen_titles(picked: &[&OnboardingOption]) -> SharedString {
    picked.iter().map(|o| o.title.to_string()).collect::<Vec<_>>().join(", ").into()
}

fn dropdown<H: JoinHost>(prompt: &OnboardingPrompt, chosen: &HashSet<String>, open: bool, cx: &mut Context<H>) -> gpui::Div {
    let picked: Vec<&OnboardingOption> = prompt.options.iter().filter(|o| chosen.contains(&o.id)).collect();
    let mut field = div()
        .id("onb-dropdown")
        .min_h(z(40.))
        .pl(z(12.))
        .py(z(4.))
        .flex()
        .items_center()
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(if open { idx::INPUT_BORDER_ACTIVE } else { idx::INPUT_BORDER_DEFAULT })))
        .hover(|s| s.border_color(c(tok(idx::INPUT_BORDER_HOVER))))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .cursor_pointer()
        .a11y_combo(|| phoenix_ui_kit::a11y::titled(&prompt.title, &chosen_titles(&picked)), || chosen_titles(&picked))
        .on_click(cx.listener(|_, _, _, cx| {
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                let just_closed = st.dropdown_closed.take().is_some_and(|t| t.elapsed() < DROPDOWN_REOPEN_GUARD);
                st.dropdown_open = !st.dropdown_open && !just_closed;
            });
            cx.notify();
        }));
    let mut pills = div().flex_1().min_w_0().flex().flex_wrap().gap(z(4.));
    if picked.is_empty() {
        pills = pills.child(txt(t!("obe.select"), 16., 20., FontWeight::NORMAL, idx::TEXT_MUTED));
    }
    for o in &picked {
        pills = pills.child(
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .h(z(24.))
                .px(z(8.))
                .rounded(z(4.))
                .bg(c(tok(idx::BACKGROUND_MOD_NORMAL)))
                .when(!o.emoji.is_empty(), |d| d.child(emoji_element(&o.emoji, f32::from(z(16.)))))
                .child(txt(o.title.clone(), 14., 18., FontWeight::MEDIUM, idx::TEXT_STRONG)),
        );
    }
    field = field.child(pills).child(
        div().w(z(36.)).flex().items_center().justify_center().pr(z(4.)).child(
            gpui::svg().path("icons/chevron.svg").size(z(20.)).text_color(c(tok(idx::TEXT_STRONG))).when(open, |s| s.with_transformation(gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI)))),
        ),
    );
    let mut list = div()
        .id("onb-dd-list")
        .occlude()
        .max_h(z(DROPDOWN_MAX_H))
        .overflow_y_scroll()
        .p(z(4.))
        .flex()
        .flex_col()
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)))
        .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.16), offset: gpui::point(z(0.), z(2.)), blur_radius: z(8.), spread_radius: z(0.), inset: false }])
        .on_mouse_down_out(cx.listener(|_, _, _, cx| {
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                if st.dropdown_open {
                    st.dropdown_open = false;
                    st.dropdown_closed = Some(std::time::Instant::now());
                }
            });
            cx.notify();
        }));
    for (n, o) in prompt.options.iter().enumerate() {
        let on = chosen.contains(&o.id);
        let (pid, oid, single) = (prompt.id.clone(), o.id.clone(), prompt.single_select);
        let spoken: SharedString = o.title.clone().into();
        list = list.child(
            div()
                .id(("onb-dd-opt", n))
                .flex()
                .items_center()
                .gap(z(8.))
                .min_h(z(40.))
                .px(z(8.))
                .rounded(z(4.))
                .cursor_pointer()
                .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
                .a11y_toggle(gpui::Role::CheckBox, on, || spoken.clone())
                .on_click(cx.listener(move |_, _, _, cx| pick_option(&pid, &oid, single, cx)))
                .when(!o.emoji.is_empty(), |d| d.child(emoji_element(&o.emoji, f32::from(z(20.)))))
                .child(txt(o.title.clone(), 16., 20., FontWeight::MEDIUM, idx::TEXT_STRONG).flex_1())
                .child(H::join_checkbox(on)),
        );
    }
    div().mb(z(24.)).relative().child(field).when(open, |d| d.child(gpui::deferred(div().absolute().top(gpui::relative(1.)).left_0().w_full().pt(z(4.)).child(list)).with_priority(30)))
}

fn finish<H: JoinHost>(a: &mut H, guild: Id, cx: &mut Context<H>) {
    if is_preview() {
        close_screen(cx);
        return;
    }
    let (options, prompts, rules) = STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.busy = true;
        let opts: Vec<String> = st.onboarding_selected.values().flatten().cloned().collect();
        let prm: Vec<String> = st.onboarding.get(&guild).map(|o| o.prompts.iter().map(|p| p.id.clone()).collect()).unwrap_or_default();
        let rules = (st.step == Step::Rules).then(|| st.verification.get(&guild).cloned()).flatten();
        (opts, prm, rules)
    });
    let accepted = a.join_membership(guild).is_some_and(|m| STATE.with(|s| s.borrow().rules_accepted.contains(&(m.user, guild))));
    let done = move |res: Result<NavReply, BackendError>, cx: &mut Context<H>| match res {
        _ if !showing(guild) => {}
        Ok(_) => close_screen(cx),
        Err(e) => {
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.busy = false;
                st.error = Some(e.0.into());
            });
            cx.notify();
        }
    };
    let onboarding = matches!(STATE.with(|s| s.borrow().active_screen), Some(ActiveScreen::Onboarding(_)));
    if accepted && !onboarding {
        close_screen(cx);
        return;
    }
    match rules.filter(|_| !accepted) {
        Some(v) => a.join_nav(NavRequest::SubmitMemberVerification { guild, version: v.version, form_fields: v.form_fields }, cx, move |a, res, cx| {
            if res.is_ok()
                && let Some(m) = a.join_membership(guild)
            {
                STATE.with(|s| s.borrow_mut().rules_accepted.insert((m.user, guild)));
            }
            if onboarding && res.is_ok() {
                a.join_nav(NavRequest::SubmitOnboarding { guild, options, prompts }, cx, move |_, res, cx| done(res, cx));
            } else {
                done(res, cx);
            }
        }),
        None => a.join_nav(NavRequest::SubmitOnboarding { guild, options, prompts }, cx, move |_, res, cx| done(res, cx)),
    }
}

fn go<H: JoinHost>(step: Option<Step>, a: &mut H, guild: Id, cx: &mut Context<H>) {
    match step {
        Some(s) => {
            STATE.with(|st| {
                let mut st = st.borrow_mut();
                st.step = s;
                st.rules_read = false;
            });
            cx.notify();
        }
        None => finish(a, guild, cx),
    }
}

fn fetch_applications<H: JoinHost>(app: &mut H, guild: Id, cx: &mut Context<H>) {
    let ids: Vec<Id> = STATE.with(|s| {
        let st = s.borrow();
        st.onboarding
            .get(&guild)
            .map(|d| d.connections.iter().filter(|c| !c.provider && !st.applications.contains_key(&c.application_id)).filter_map(|c| c.application_id.parse().ok().map(Id)).collect())
            .unwrap_or_default()
    });
    if ids.is_empty() {
        return;
    }
    app.join_nav(NavRequest::FetchApplications(ids), cx, |_, res, cx| {
        if let Ok(NavReply::Json(v)) = res {
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                for a in v.as_array().into_iter().flatten() {
                    let id = a.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
                    let name = a.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
                    let icon = a.get("icon").and_then(Value::as_str).map(str::to_owned);
                    st.applications.insert(id, (name, icon));
                }
            });
            cx.notify();
        }
    });
}

pub fn preview_applications(apps: Vec<(String, String, Option<String>)>) {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        for (id, name, icon) in apps {
            st.applications.insert(id, (name, icon));
        }
    });
}

fn connection_card<H: JoinHost>(n: usize, conn: &OnboardingConnection, apps: &HashMap<String, (String, Option<String>)>, connected: bool, cx: &mut Context<H>) -> gpui::Div {
    let (name, icon): (SharedString, AnyElement) = if conn.provider {
        let label = platform_label(&conn.provider_id);
        let name = if label == "Connection" { t!("join_flow.conn_unknown_provider") } else { SharedString::from(label) };
        let icon = match connection_icon(&conn.provider_id) {
            Some((url, _)) => gpui::img(SharedString::from(url)).size(z(40.)).object_fit(gpui::ObjectFit::Contain).into_any_element(),
            None => gpui::svg().path(icons::path("chat/link")).size(z(40.)).text_color(c(tok(idx::TEXT_DEFAULT))).into_any_element(),
        };
        (name, icon)
    } else {
        let app = apps.get(&conn.application_id);
        let name = app.map(|a| a.0.clone()).filter(|n| !n.is_empty()).map(SharedString::from).unwrap_or_else(|| t!("join_flow.conn_unknown_app"));
        let icon = match app.and_then(|a| a.1.clone()) {
            Some(h) => gpui::img(SharedString::from(format!("https://cdn.discordapp.com/app-icons/{}/{h}.webp?size=80", conn.application_id))).size(z(40.)).object_fit(gpui::ObjectFit::Cover).into_any_element(),
            None => div().size(z(40.)).bg(c(tok(idx::BACKGROUND_MOD_NORMAL))).into_any_element(),
        };
        (name, icon)
    };
    let desc = connection_description(conn);
    let right: AnyElement = if connected {
        div()
            .flex()
            .items_center()
            .gap(z(8.))
            .child(txt(t!("join_flow.conn_connected"), 16., 20., FontWeight::MEDIUM, idx::TEXT_FEEDBACK_POSITIVE))
            .child(svg().path(icons::path("circle-check")).size(z(20.)).text_color(c(tok(idx::STATUS_POSITIVE))))
            .into_any_element()
    } else {
        let (provider, kind, app_id) = (conn.provider, conn.provider_id.clone(), conn.application_id.clone());
        btn_sm(("onb-conn-connect", n), t!("join_flow.conn_connect"), BtnKind::Primary)
            .on_click(cx.listener(move |a, _, _, cx| {
                if provider {
                    a.join_connect(&kind, cx);
                } else if !app_id.is_empty() {
                    cx.open_url(&format!("https://discord.com/oauth2/authorize?client_id={app_id}"));
                }
            }))
            .into_any_element()
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(z(12.))
        .p(z(16.))
        .rounded(z(global::RADIUS_MD))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHEST)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(z(12.))
                .child(div().flex_none().size(z(40.)).rounded(z(global::RADIUS_SM)).overflow_hidden().flex().items_center().justify_center().child(icon))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(z(4.))
                        .child(txt(name, 16., 20., FontWeight::MEDIUM, idx::TEXT_STRONG))
                        .when(!desc.is_empty(), |d| d.child(txt(desc, 14., 18., FontWeight::MEDIUM, idx::TEXT_MUTED))),
                ),
        )
        .child(right)
}

fn render_connections<H: JoinHost>(app: &H, guild: Id, d: &OnboardingData, last: bool, next: Option<Step>, busy: bool, cx: &mut Context<H>) -> AnyElement {
    let apps = STATE.with(|s| s.borrow().applications.clone());
    let accounts = H::join_linked_accounts().unwrap_or_default();
    let mut any = false;
    let mut list = div().flex().flex_col().gap(z(8.));
    for (n, conn) in d.connections.iter().enumerate() {
        let on = provider_connected(conn, &accounts);
        any |= on;
        list = list.child(connection_card(n, conn, &apps, on, cx));
    }
    let label = match connections_label(any, last) {
        NextLabel::Finish => SharedString::from(format!("{} \u{1F389}", t!("join_flow.finish"))),
        NextLabel::Skip => t!("join_flow.skip"),
        NextLabel::Next => t!("join_flow.next"),
    };
    let kind = if any { BtnKind::Primary } else { BtnKind::Secondary };
    let next_btn = nav_button("onb-conn-next", label, kind, (!last).then_some(("nav/forward", false)), busy).on_click(cx.listener(move |a, _, _, cx| {
        if !busy {
            go(next, a, guild, cx);
        }
    }));
    let body = div()
        .id("onb-connections")
        .w(z(800.))
        .max_w(gpui::relative(0.9))
        .h(z(640.))
        .max_h(gpui::relative(0.9))
        .rounded(z(global::RADIUS_MD))
        .bg(c(tok(idx::MODAL_BACKGROUND)))
        .flex()
        .flex_col()
        .relative()
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .overflow_hidden()
                .pt(z(80.))
                .px(z(100.))
                .pb(z(40.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(z(8.))
                        .mb(z(24.))
                        .child(txt(t!("join_flow.conn_title"), 24., 32., FontWeight::SEMIBOLD, idx::TEXT_STRONG).mb(z(8.)))
                        .child(txt(t!("join_flow.conn_desc"), 16., 20., FontWeight::NORMAL, idx::TEXT_MUTED)),
                )
                .child(div().id("onb-conn-list").flex_1().min_h_0().overflow_y_scroll().pr(z(8.)).child(list)),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_between()
                .p(z(20.))
                .rounded_b(z(global::RADIUS_MD))
                .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
                .child(div())
                .child(div().flex().gap(z(12.)).child(next_btn)),
        );
    page::<H>("onboarding-page", splash_of(app, guild), body, None, cx)
}

fn render_onboarding<H: JoinHost>(app: &H, guild: Id, cx: &mut Context<H>) -> AnyElement {
    let (data, step, selected, verification, err, busy, shown) = STATE.with(|s| {
        let mut st = s.borrow_mut();
        if st.step == Step::Cover && st.cover_shown.is_none() && st.onboarding.contains_key(&guild) {
            st.cover_shown = Some(std::time::Instant::now());
        }
        (st.onboarding.get(&guild).cloned(), st.step, st.onboarding_selected.clone(), st.verification.get(&guild).cloned(), st.error.clone(), st.busy, st.cover_shown)
    });
    let (member_counts, count_shown, dropdown_open) = STATE.with(|s| {
        let st = s.borrow();
        (st.member_counts.clone(), st.count_shown.clone(), st.dropdown_open)
    });
    let privacy = Some(t!("join_flow.privacy"));
    let Some(d) = data else {
        return page::<H>("onboarding-page", splash_of(app, guild), cover(app, guild), privacy, cx);
    };
    let total = d.prompts.len();
    let has_rules = verification.as_ref().is_some_and(|v| !v.rules.is_empty());
    let conns = !d.connections.is_empty();
    match step {
        Step::Cover => {
            if let Some(t) = shown {
                let wait = COVER_DELAY.saturating_sub(t.elapsed());
                if wait.is_zero() {
                    let next = next_step(Step::Cover, total, has_rules, conns);
                    let e = cx.entity();
                    cx.defer(move |cx| e.update(cx, |a, cx| go(next, a, guild, cx)));
                } else {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(wait).await;
                        let _ = this.update(cx, |_, cx| cx.notify());
                    })
                    .detach();
                }
            }
            page::<H>("onboarding-page", splash_of(app, guild), cover(app, guild), privacy, cx)
        }
        Step::Connections => {
            let next = next_step(Step::Connections, total, has_rules, conns);
            render_connections(app, guild, &d, next.is_none(), next, busy, cx)
        }
        Step::Prompt(i) if i < total => {
            let prompt = &d.prompts[i];
            let chosen = selected.get(&prompt.id).cloned().unwrap_or_default();
            let none = chosen.is_empty();
            let blocked = none && prompt.required;
            let last = i + 1 >= total && !has_rules;
            let counts = member_counts.get(&guild);
            let body = if prompt.dropdown {
                dropdown(prompt, &chosen, dropdown_open, cx)
            } else {
                let mut grid = div().grid().grid_cols(2).gap(z(12.)).mb(z(24.));
                for (n, opt) in prompt.options.iter().enumerate() {
                    let on = chosen.contains(&opt.id);
                    let count = shown_count(opt, on, counts, count_shown.as_ref());
                    grid = grid.child(option_card(n, opt, on, prompt.id.clone(), prompt.single_select, count, cx));
                }
                grid
            };
            let picked: Vec<&OnboardingOption> = prompt.options.iter().filter(|o| chosen.contains(&o.id)).collect();
            let mut role_ids: Vec<&String> = Vec::new();
            let mut chan_ids: Vec<&String> = Vec::new();
            for o in &picked {
                for r in &o.role_ids {
                    if !role_ids.contains(&r) {
                        role_ids.push(r);
                    }
                }
                for ch in &o.channel_ids {
                    if !chan_ids.contains(&ch) {
                        chan_ids.push(ch);
                    }
                }
            }
            let guild_roles = app.roles(guild);
            let role_names: Vec<String> = role_ids
                .iter()
                .filter_map(|r| r.parse::<u64>().ok())
                .filter_map(|r| guild_roles?.iter().find(|x| x.id.0 == r).map(|x| x.name.to_string()))
                .collect();
            let chan_names: Vec<String> = chan_ids
                .iter()
                .filter_map(|ch| ch.parse::<u64>().ok())
                .filter_map(|ch| app.channel(Id(ch)).map(|x| format!("#{}", x.name)))
                .collect();
            let help = help_text(prompt.single_select, &role_names, &chan_names);
            let scroller = div()
                .id("onb-scroller")
                .overflow_y_scroll()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(txt(t!("join_flow.question_of", cur = i + 1, total = total), 14., 18., FontWeight::MEDIUM, idx::TEXT_MUTED))
                        .when(prompt.required, |d| {
                            d.child(div().flex_none().size(z(4.)).mx(z(8.)).rounded(z(4.)).bg(c(tok(idx::BORDER_SUBTLE))))
                                .child(txt(t!("join_flow.required"), 14., 18., FontWeight::MEDIUM, idx::TEXT_BRAND))
                        }),
                )
                .child(txt(prompt.title.clone(), 24., 32., FontWeight::SEMIBOLD, idx::TEXT_STRONG).mt(z(8.)).mb(z(24.)))
                .child(body)
                .when_some(err, |d, e| d.child(txt(e, 12., 16., FontWeight::NORMAL, idx::TEXT_FEEDBACK_CRITICAL)));
            let label = match next_label(last, none) {
                NextLabel::Finish => SharedString::from(format!("{} \u{1F389}", t!("join_flow.finish"))),
                NextLabel::Skip => t!("join_flow.skip"),
                NextLabel::Next => t!("join_flow.next"),
            };
            let kind = if none && !last { BtnKind::Secondary } else { BtnKind::Primary };
            let next_btn = nav_button("onb-next", label, kind, (!last).then_some(("nav/forward", false)), blocked || busy)
                .when(blocked, |d| d.tooltip(tip(t!("join_flow.required_tip"))))
                .on_click(cx.listener(move |a, _, _, cx| {
                    if blocked || busy {
                        return;
                    }
                    go(next_step(Step::Prompt(i), total, has_rules, conns), a, guild, cx);
                }));
            let nav = div()
                .child(div().flex().items_center().gap(z(16.)).when(i > 0 || conns, |d| {
                    d.child(nav_button("onb-back", t!("join_flow.back"), BtnKind::Secondary, Some(("nav/back", true)), false).on_click(cx.listener(move |a, _, _, cx| go(prev_step(Step::Prompt(i), total, conns), a, guild, cx))))
                }))
                .child(div().flex().items_center().gap(z(16.)).when(!help.is_empty(), |d| d.child(help_line(&help))).child(next_btn));
            page::<H>("onboarding-page", splash_of(app, guild), panel("onb-prompt", scroller, nav, false), None, cx)
        }
        _ => render_rules_step(verification, total, conns, err, busy, guild, splash_of(app, guild), cx),
    }
}

#[allow(clippy::too_many_arguments)]
fn render_rules_step<H: JoinHost>(v: Option<MemberVerification>, prompts: usize, conns: bool, err: Option<SharedString>, busy: bool, guild: Id, splash: Option<SharedString>, cx: &mut Context<H>) -> AnyElement {
    let Some(v) = v else {
        return page::<H>("rules-page", splash.clone(), div().child(txt(t!("join_flow.loading"), 16., 20., FontWeight::NORMAL, idx::TEXT_MUTED)), None, cx);
    };
    let (off, max) = RULES_SCROLL.with(|h| (f32::from(h.offset().y), f32::from(h.max_offset().y)));
    let read = STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.rules_read |= rules_read(off, max, 50.);
        st.rules_read
    });
    let mut rows = div().mt(z(32.)).px(z(16.)).rounded(z(12.)).bg(c(tok(idx::BACKGROUND_BASE_LOWER))).flex().flex_col();
    let n = v.rules.len();
    for (i, r) in v.rules.iter().enumerate() {
        rows = rows.child(
            div()
                .flex()
                .items_start()
                .gap(z(8.))
                .py(z(16.))
                .when(i + 1 < n, |d| d.border_b_1().border_color(c(tok(idx::BORDER_SUBTLE))))
                .child(txt(format!("{}.", i + 1), 14., 18., FontWeight::NORMAL, idx::TEXT_MUTED))
                .child(txt(r.clone(), 14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT).pl(z(8.)).min_w_0()),
        );
    }
    let scroller = div()
        .id("rules-scroller")
        .overflow_y_scroll()
        .track_scroll(&RULES_SCROLL.with(|h| h.clone()))
        .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
        .child(txt(t!("join_flow.last_step"), 14., 18., FontWeight::MEDIUM, idx::TEXT_MUTED))
        .child(txt(t!("join_flow.rules_read_title"), 24., 32., FontWeight::SEMIBOLD, idx::TEXT_STRONG))
        .child(rows)
        .when_some(err, |d, e| d.child(txt(e, 12., 16., FontWeight::NORMAL, idx::TEXT_FEEDBACK_CRITICAL).mt(z(8.))));
    let disabled = !read || busy;
    let nav = div()
        .child(div().flex().items_center().gap(z(16.)).when(prev_step(Step::Rules, prompts, conns).is_some(), |d| {
            d.child(nav_button("rules-back", t!("join_flow.back"), BtnKind::Secondary, Some(("nav/back", true)), false).on_click(cx.listener(move |a, _, _, cx| go(prev_step(Step::Rules, prompts, conns), a, guild, cx))))
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(16.))
                .child(txt(if read { t!("join_flow.rules_done_hint") } else { t!("join_flow.rules_read_hint") }, 12., 16., FontWeight::NORMAL, idx::TEXT_MUTED).ml(z(12.)).max_w(z(300.)).text_right())
                .child(nav_button("rules-finish", SharedString::from(format!("{} \u{1F389}", t!("join_flow.finish"))), BtnKind::Primary, None, disabled).on_click(cx.listener(move |a, _, _, cx| {
                    if !disabled {
                        finish(a, guild, cx);
                    }
                }))),
        );
    page::<H>("rules-page", splash, panel("rules-prompt", scroller, nav, true), None, cx)
}

fn render_rules<H: JoinHost>(app: &H, guild: Id, cx: &mut Context<H>) -> AnyElement {
    let (v, err, busy) = STATE.with(|s| {
        let st = s.borrow();
        (st.verification.get(&guild).cloned(), st.error.clone(), st.busy)
    });
    render_rules_step(v, 0, false, err, busy, guild, splash_of(app, guild), cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verification_levels_and_nsfw_and_lurker_state() {
        assert_eq!(verification_gate(0), VerificationGate::None);
        assert_eq!(verification_gate(1), VerificationGate::Email);
        assert_eq!(verification_gate(2), VerificationGate::Wait5Min);
        assert_eq!(verification_gate(3), VerificationGate::Wait10Min);
        assert_eq!(verification_gate(4), VerificationGate::Phone);

        let g = Id(999);
        let ch = Id(888);
        assert!(!is_lurking(g));
        mark_lurking(g);
        assert!(is_lurking(g));
        clear_lurking(g);
        assert!(!is_lurking(g));

        assert!(!is_nsfw_accepted(ch, Some(g)));
        accept_nsfw_channel(ch);
        assert!(is_nsfw_accepted(ch, Some(g)));
        let ch2 = Id(889);
        accept_nsfw_guild(g);
        assert!(is_nsfw_accepted(ch2, Some(g)));
    }
}
