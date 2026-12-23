use std::rc::Rc;

use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use phoenix_backend::backend::{AccountStatus, BackendError};
use phoenix_theme::z;
use phoenix_ui_kit::controls::{BtnKind, button};

use crate::{
    host::{LoginAction, LoginHost},
    login,
};

pub const WIDTH: f32 = 800.;

fn close_action<H: LoginHost>(cx: &mut Context<H>) -> phoenix_ui_kit::modal::Action {
    let e = cx.entity();
    Rc::new(move |w, cx| e.update(cx, |a, cx| a.login_action(LoginAction::AddAccountClose, w, cx)))
}

fn form<H: LoginHost>(app: &H, window: &Window, cx: &mut Context<H>) -> gpui::Div {
    let err: Option<&str> = app.login().error.as_ref().map(AsRef::<str>::as_ref);
    let (err_login, err_password) = match err.and_then(BackendError::field_errors) {
        Some(fields) => fields,
        None => (err, err),
    };
    let reveal = login::reveal_button(app.login_ui().reveal_password, cx);
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(z(20.))
        .child(
            div()
                .flex()
                .flex_col()
                .child(login::label(phoenix_i18n::t!("login.email")))
                .child(login::field(&app.login().email, (44., 10.), err_login.is_some(), None, &login::email_access(), window, cx))
                .children(login::error_line("addacct-email-error", err_login)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .child(login::label(phoenix_i18n::t!("login.password")))
                .child(login::field(&app.login().password, (40., 12.), err_password.is_some(), Some(reveal), &login::password_access(), window, cx))
                .children(login::error_line("addacct-password-error", err_password))
                .child(div().mt(z(4.)).flex().child(login::text_link("addacct-forgot", phoenix_i18n::t!("login.forgot")))),
        )
}

pub fn render<H: LoginHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    let close = close_action(cx);
    if app.login().mfa_step {
        return phoenix_ui_kit::modal::frame("addacct-mfa", close, crate::mfa::render(app, window, cx));
    }
    match app.login().account {
        Some(AccountStatus::PhoneAuthorization) => return phoenix_ui_kit::modal::frame("addacct-gate", close, crate::gate::phone_form(app, window, cx)),
        Some(s @ (AccountStatus::Disabled | AccountStatus::ScheduledForDeletion)) => return phoenix_ui_kit::modal::frame("addacct-gate", close, login::account_status(app, s, cx)),
        _ => {}
    }
    let body = div().pb(z(8.)).flex().items_center().gap(z(32.)).child(form(app, window, cx)).child(login::qr_panel(app, cx));
    let back_btn = button("addacct-back", phoenix_i18n::t!("addacct.back"), BtnKind::Secondary).on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::AddAccountBack, w, cx)));
    let label: SharedString = if app.login().busy { "…".into() } else { phoenix_i18n::t!("addacct.continue") };
    let go = button("addacct-continue", label, BtnKind::Primary).on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::Submit, w, cx)));
    let footer = div().w_full().flex().items_center().justify_between().child(back_btn).child(go);
    phoenix_modals_ui::card::card_with(WIDTH, phoenix_i18n::t!("addacct.title"), Some(phoenix_i18n::t!("addacct.subtitle")), body.into_any_element(), Some(footer.into_any_element()), close)
}
