use gpui::{
    AnyElement, Context, Focusable, FontWeight, HighlightStyle, InteractiveText, IntoElement, ParentElement, SharedString, Styled,
    StyledText, Window, div, prelude::*, px, svg,
};

use phoenix_backend::backend::Violation;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button};

use crate::{
    host::{LoginAction, LoginHost},
    state::{CODE_LEN, HELP_LINK, HubState},
    text::violation_text,
};

type Cx<'a, H> = Context<'a, H>;

fn text(t: impl Into<SharedString>, size: f32, line: f32, weight: FontWeight, color: usize) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).font_weight(weight).text_color(c(tok(color))).child(t.into())
}

fn code_boxes<H: LoginHost>(app: &H, window: &Window, cx: &Cx<H>) -> AnyElement {
    let state = app.login().phone.read(cx);
    let focused = state.focus_handle(cx).is_focused(window);
    let value: Vec<char> = state.value().chars().collect();
    let mut row = div().relative().flex().items_center().justify_center();
    for i in 0..CODE_LEN {
        if i == CODE_LEN / 2 {
            row = row.child(div().w(z(16.)));
        }
        let active = focused && i == value.len().min(CODE_LEN - 1);
        row = row.child(
            div()
                .mx(z(4.))
                .w(z(40.))
                .h(z(48.))
                .rounded(z(8.))
                .border_1()
                .border_color(c(tok(if active { idx::INPUT_BORDER_ACTIVE } else { idx::INPUT_BORDER_DEFAULT })))
                .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
                .flex()
                .items_center()
                .justify_center()
                .text_size(z(24.))
                .text_color(c(tok(idx::INPUT_TEXT_DEFAULT)))
                .children(value.get(i).map(|ch| SharedString::from(ch.to_string()))),
        );
    }
    let hidden = div().absolute().top_0().left_0().w(px(1.)).h(px(1.)).overflow_hidden().opacity(0.).child(crate::login::access_input(&app.login().phone, &crate::login::phone_access()));
    div()
        .id("login-phone-code")
        .relative()
        .cursor_text()
        .on_click(cx.listener(|a, _, window, cx| a.login().phone.update(cx, |s, cx| s.focus(window, cx))))
        .child(row)
        .child(hidden)
        .into_any_element()
}

fn resend_subtitle<H: LoginHost>(cx: &Cx<H>) -> AnyElement {
    let lead = phoenix_i18n::t!("login.phone.subtitle").to_string();
    let link = phoenix_i18n::t!("login.phone.resend").to_string();
    let full = format!("{lead}{link}");
    let range = lead.len()..full.len();
    let style = HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() };
    let styled = StyledText::new(full).with_highlights([(range.clone(), style)]);
    let this = cx.entity().downgrade();
    div()
        .mb(z(20.))
        .text_size(z(16.))
        .line_height(z(20.))
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .text_center()
        .child(InteractiveText::new("login-phone-resend", styled).on_click(vec![range], move |_, window, cx| {
            let _ = this.update(cx, |a, cx| a.login_action(LoginAction::PhoneResend, window, cx));
        }))
        .when(phoenix_ui_kit::a11y::on(), |d| {
            let this = cx.entity().downgrade();
            d.child(
                phoenix_ui_kit::a11y::named(div().id("login-phone-resend-link"), gpui::Role::Link, || phoenix_i18n::t!("login.phone.resend"))
                    .absolute()
                    .size(px(0.))
                    .on_a11y_action(gpui::AccessibleAction::Click, move |_, window, cx| {
                        let _ = this.update(cx, |a, cx| a.login_action(LoginAction::PhoneResend, window, cx));
                    }),
            )
        })
        .into_any_element()
}

pub fn phone_form<H: LoginHost>(app: &H, window: &Window, cx: &mut Cx<H>) -> AnyElement {
    phoenix_ui_kit::a11y::announce_changed("login-phone-error", app.login_ui().phone.error.as_deref());
    let error = app.login_ui().phone.error.clone().map(|e| {
        phoenix_ui_kit::a11y::named(div().id("login-phone-error"), gpui::Role::Alert, || SharedString::from(e.to_string()))
            .mt(z(8.))
            .child(text(e.clone(), 14., 18., FontWeight::NORMAL, idx::TEXT_FEEDBACK_CRITICAL))
    });
    let cancel = button("login-phone-cancel", phoenix_i18n::t!("common.cancel"), BtnKind::Secondary)
        .w_full()
        .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::PhoneCancel, w, cx)));
    crate::login::card()
        .w(z(480.))
        .p(z(32.))
        .flex()
        .flex_col()
        .child(
            phoenix_ui_kit::a11y::named(div().id("login-phone-title"), gpui::Role::Heading, || phoenix_i18n::t!("login.phone.title"))
                .mb(z(8.))
                .text_size(z(24.))
                .line_height(z(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .text_center()
                .child(phoenix_i18n::t!("login.phone.title")),
        )
        .child(resend_subtitle(cx))
        .child(div().flex().flex_col().child(code_boxes(app, window, cx)).children(error))
        .child(div().mt(z(20.)).child(cancel))
        .into_any_element()
}

fn notice_button(id: &'static str, label: SharedString) -> gpui::Stateful<gpui::Div> {
    let spoken = label.clone();
    phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Button, || spoken)
        .ml(z(10.))
        .h(z(24.))
        .px(z(10.))
        .flex()
        .items_center()
        .rounded(z(3.))
        .border_1()
        .border_color(c(tok(idx::TEXT_OVERLAY_LIGHT)))
        .line_height(z(22.))
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
        .child(label)
}

fn nagbar(message: SharedString, action: gpui::Stateful<gpui::Div>) -> gpui::Div {
    div()
        .w_full()
        .min_h(z(36.))
        .px(z(28.))
        .bg(c(tok(idx::NOTICE_BACKGROUND_CRITICAL)))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_center()
        .text_size(z(16.))
        .line_height(z(36.))
        .text_color(c(tok(idx::TEXT_OVERLAY_LIGHT)))
        .child(message)
        .child(action)
}

pub fn inline_notice(message: SharedString, action: Option<AnyElement>) -> gpui::Div {
    div()
        .w_full()
        .flex()
        .items_start()
        .gap(z(16.))
        .p(z(12.))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_FEEDBACK_MOD_CRITICAL)))
        .border_1()
        .border_color(c(tok(idx::INLINENOTICE_BORDER_CRITICAL)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .gap(z(8.))
                .child(
                    div().h(z(18.)).flex().flex_none().items_center().child(
                        svg().path(phoenix_theme::icons::path("settings/circle-error")).size(z(16.)).text_color(c(tok(idx::ICON_FEEDBACK_CRITICAL))),
                    ),
                )
                .child(div().flex_1().min_w_0().child(text(message, 14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT))),
        )
        .children(action)
}

fn badge(label: SharedString, new: bool) -> gpui::Div {
    div()
        .px(z(6.))
        .py(z(3.))
        .rounded(z(8.))
        .bg(c(tok(if new { idx::BRAND_500 } else { idx::BACKGROUND_BASE_LOWEST })))
        .text_size(z(12.))
        .line_height(z(16.))
        .font_weight(if new { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
        .text_color(if new { gpui::white() } else { c(tok(idx::TEXT_DEFAULT)) })
        .child(label)
}

fn violation_row<H: LoginHost>(v: &Violation, now: chrono::DateTime<chrono::Utc>, time_ago: String, cx: &mut Cx<H>) -> AnyElement {
    let at = ((v.id >> 22) as i64 + 1_420_070_400_000) / 1000;
    let age = now.timestamp() - at;
    let label = if age.abs() < 86_400 {
        badge(phoenix_i18n::t!("login.suspended.new"), true)
    } else {
        badge(time_ago.into(), false)
    };
    let (body, range) = violation_text(v);
    let spoken = SharedString::from(body.to_string());
    let hl = HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() };
    let id = v.id;
    phoenix_ui_kit::a11y::named(div().id(("suspended-violation", id as usize)), gpui::Role::Button, || spoken)
        .cursor_pointer()
        .on_click(cx.listener(move |a, _, w, cx| a.login_action(LoginAction::OpenDetail(id), w, cx)))
        .w_full()
        .mt(z(8.))
        .mx(z(4.))
        .p(z(16.))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_MOD_STRONG)))
        .when(age.abs() < 86_400, |d| d.border_1().border_color(c(tok(idx::BRAND_500))))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(div().flex().child(label))
                .child(
                    div()
                        .text_size(z(20.))
                        .line_height(z(24.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(tok(idx::TEXT_STRONG)))
                        .child(StyledText::new(body).with_highlights([(range, hl)])),
                ),
        )
        .into_any_element()
}

fn violations<H: LoginHost>(app: &H, list: usize, items: &[Violation], now: chrono::DateTime<chrono::Utc>, cx: &mut Cx<H>) -> AnyElement {
    let view = &app.login_ui().suspended;
    let open = view.open[list];
    let active = list == 0;
    let count = items.len().to_string();
    let title = if active {
        phoenix_i18n::t!("login.suspended.active", count = count)
    } else {
        phoenix_i18n::t!("login.suspended.expired", count = count)
    };
    let subtitle = if active { phoenix_i18n::t!("login.suspended.active_d") } else { phoenix_i18n::t!("login.suspended.expired_d") };
    let spoken = title.clone();
    let header = phoenix_ui_kit::a11y::named(div().id(("suspended-violations", list)), gpui::Role::Button, || spoken);
    let header = if phoenix_ui_kit::a11y::on() { header.aria_expanded(open) } else { header };
    let header = header
        .w_full()
        .p(z(8.))
        .flex()
        .items_center()
        .cursor_pointer()
        .on_click(cx.listener(move |a, _, w, cx| a.login_action(LoginAction::ToggleList(list), w, cx)))
        .child(
            div().m(z(5.)).size(z(40.)).flex_none().rounded(z(16.)).bg(c(tok(idx::BACKGROUND_BASE_LOWEST))).flex().items_center().justify_center().child(
                svg()
                    .path(phoenix_theme::icons::path("standing/warning"))
                    .size(z(24.))
                    .text_color(c(tok(if active { idx::INTERACTIVE_TEXT_ACTIVE } else { idx::ICON_MUTED }))),
            ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .mx(z(10.))
                .flex()
                .flex_col()
                .child(text(title, 16., 20., FontWeight::SEMIBOLD, idx::TEXT_DEFAULT))
                .child(text(subtitle, 14., 18., FontWeight::NORMAL, idx::TEXT_MUTED)),
        )
        .child(
            svg()
                .path(phoenix_theme::icons::path("chevron"))
                .m(z(8.))
                .size(z(18.))
                .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                .when(open, |s| s.with_transformation(gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI)))),
        );
    let mut body = None;
    if open {
        let shown = view.shown(list, items.len());
        let step = view.next_page(list, items.len());
        let total = items.len();
        let mut col = div().w_full().p(z(8.)).flex().flex_col().items_center().gap(z(8.)).child(div().w_full().h(px(1.)).bg(c(tok(idx::BORDER_SUBTLE))));
        col = col.children(items[..shown].iter().map(|v| {
            let at = ((v.id >> 22) as i64 + 1_420_070_400_000) / 1000;
            let ago = app.time_ago(now.timestamp() - at);
            violation_row(v, now, ago, cx)
        }).collect::<Vec<_>>());
        if shown < total {
            col = col.child(div().w_full().h(px(1.)).bg(c(tok(idx::BORDER_SUBTLE)))).child(
                phoenix_ui_kit::a11y::named(div().id(("suspended-more", list)), gpui::Role::Button, || phoenix_i18n::t!("login.suspended.more", count = step.to_string()))
                    .mt(z(-8.))
                    .px(z(64.))
                    .py(z(8.))
                    .rounded_b(z(8.))
                    .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                    .text_size(z(13.))
                    .text_color(gpui::white())
                    .cursor_pointer()
                    .on_click(cx.listener(move |a, _, w, cx| a.login_action(LoginAction::More(list, total), w, cx)))
                    .child(phoenix_i18n::t!("login.suspended.more", count = step.to_string())),
            );
        }
        if items.is_empty() {
            let empty = if active {
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(z(8.))
                    .child(text(phoenix_i18n::t!("login.suspended.no_active"), 16., 20., FontWeight::SEMIBOLD, idx::TEXT_STRONG))
                    .child(text(phoenix_i18n::t!("login.suspended.no_active_d"), 12., 16., FontWeight::NORMAL, idx::TEXT_DEFAULT))
            } else {
                div().child(text(phoenix_i18n::t!("login.suspended.no_expired"), 12., 16., FontWeight::NORMAL, idx::TEXT_DEFAULT))
            };
            col = col.child(div().my(z(12.)).child(empty));
        }
        body = Some(col);
    }
    div().w_full().mb(z(8.)).rounded(z(8.)).bg(c(tok(idx::BACKGROUND_BASE_LOWER))).child(header).children(body).into_any_element()
}

pub fn suspended_page<H: LoginHost>(app: &H, cx: &mut Cx<H>) -> AnyElement {
    let learn = notice_button("suspended-learn-more", phoenix_i18n::t!("login.suspended.learn_more")).on_click(|_, _, cx| cx.open_url(HELP_LINK));
    let now = chrono::Utc::now();
    let mut page = div().w_full().max_w(z(740.)).px(z(40.)).pt(z(64.)).pb(z(80.)).flex().flex_col().gap(z(32.));
    match &app.login_ui().suspended.hub {
        HubState::Expired => {
            let login = button("suspended-login", phoenix_i18n::t!("login.suspended.log_in"), BtnKind::Secondary)
                .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::CloseSuspended, w, cx)));
            page = page.child(inline_notice(phoenix_i18n::t!("login.suspended.expired_session"), Some(login.into_any_element())));
        }
        HubState::Loading => page = page.child(div().flex().justify_center().child(phoenix_ui_kit::spinner::spinner())),
        HubState::Failed => {
            let retry = notice_button("suspended-retry", phoenix_i18n::t!("login.suspended.retry")).on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::LoadHub, w, cx)));
            page = page.child(div().rounded_b(z(10.)).mt(z(-24.)).overflow_hidden().child(nagbar(phoenix_i18n::t!("login.suspended.fetch_failed"), retry)));
        }
        HubState::Ready(hub) => {
            let (active, expired) = hub.split(now);
            let mut col = div().flex().flex_col().child(app.standing_card(hub.state));
            if !active.is_empty() || !expired.is_empty() {
                col = col.child(violations(app, 0, &active, now, cx)).child(violations(app, 1, &expired, now, cx));
            }
            page = page.child(col);
        }
    }
    let layers = crate::appeal::layers(app, cx);
    let page = div()
        .id("suspended-page")
        .size_full()
        .pt(z(phoenix_theme::m::TITLE_BAR_H))
        .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
        .flex()
        .flex_col()
        .items_center()
        .overflow_y_scroll()
        .child(nagbar(phoenix_i18n::t!("login.suspended.banner"), learn))
        .child(page);
    div().relative().size_full().child(page).children(layers).into_any_element()
}

