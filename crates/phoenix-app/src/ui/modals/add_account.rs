use gpui::{Context, Window};

pub use phoenix_login_ui::add_account::{WIDTH, render};

use crate::{app::PhoenixApp, ui::modals::Modal};

pub fn is_open() -> bool {
    crate::actions::with_modal(|m| matches!(m, Some(Modal::AddAccount)))
}

pub fn close(a: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    crate::actions::close_modal();
    end(a);
    cx.notify();
}

pub fn back(a: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    crate::actions::close_modal();
    end(a);
    a.open_switch_accounts(cx);
}

pub fn end(a: &mut PhoenixApp) {
    if !a.login_ui.adding {
        return;
    }
    a.login_ui.adding = false;
    a.login_ui.clear_fields = true;
    a.backend.cancel_remote_auth();
    a.backend.reset_mfa();
    a.login_ui.qr = crate::auth::QrState::Idle;
    a.login_ui.qr_retry_gen += 1;
    a.login_ui.mfa = Default::default();
    a.login_ui.reveal_password = false;
    a.login.mfa_step = false;
    a.login.account = None;
    a.login.error = None;
}

pub fn sync(a: &mut PhoenixApp, window: &mut Window, cx: &mut Context<PhoenixApp>) {
    if a.login_ui.adding && !is_open() {
        end(a);
    }
    if std::mem::take(&mut a.login_ui.logged_out) {
        for f in [a.login.email.clone(), a.login.password.clone(), a.login.token.clone(), a.login.mfa.clone()] {
            f.update(cx, |s, cx| s.set_value("", window, cx));
        }
    }
    if !a.login_ui.clear_fields || a.screen != crate::app::Screen::Main {
        return;
    }
    a.login_ui.clear_fields = false;
    for f in [a.login.email.clone(), a.login.password.clone(), a.login.mfa.clone()] {
        f.update(cx, |s, cx| s.set_value("", window, cx));
    }
    a.login.password.update(cx, |s, cx| s.set_masked(true, window, cx));
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{app::Screen, backend::AccountStatus, mock::MockBackend};

    fn type_login(app: &mut PhoenixApp, who: &str, window: &mut Window, cx: &mut Context<PhoenixApp>) {
        app.login.email.update(cx, |s, cx| s.set_value(who, window, cx));
        app.login.password.update(cx, |s, cx| s.set_value("pw", window, cx));
        app.submit_login(window, cx);
    }

    fn signed_in(cx: &mut gpui::TestAppContext) -> gpui::WindowHandle<PhoenixApp> {
        crate::actions::close_modal();
        let backend = Arc::new(MockBackend::synchronous());
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window.update(cx, |app, window, cx| type_login(app, "first@phoenix.demo", window, cx)).unwrap();
        cx.run_until_parked();
        window.update(cx, |app, _, _| assert!(app.screen == Screen::Main)).unwrap();
        window
    }

    #[gpui::test]
    fn adding_an_account_opens_a_modal_over_the_session(cx: &mut gpui::TestAppContext) {
        let window = signed_in(cx);
        window
            .update(cx, |app, _, cx| {
                let me = app.me.id;
                app.add_account(cx);
                assert!(is_open());
                assert!(app.login_ui.adding);
                assert!(app.screen == Screen::Main);
                assert_eq!(app.me.id, me);
            })
            .unwrap();
        crate::actions::close_modal();
    }

    #[gpui::test]
    fn cancelling_changes_nothing(cx: &mut gpui::TestAppContext) {
        let window = signed_in(cx);
        window
            .update(cx, |app, window, cx| {
                let me = app.me.id;
                app.add_account(cx);
                app.login.email.update(cx, |s, cx| s.set_value("other@phoenix.demo", window, cx));
                crate::actions::close_modal();
                sync(app, window, cx);
                assert!(!app.login_ui.adding);
                assert!(app.screen == Screen::Main);
                assert_eq!(app.me.id, me);
                assert!(app.login.email.read(cx).value().is_empty());
            })
            .unwrap();
    }

    #[gpui::test]
    fn a_failed_login_keeps_the_session_and_the_modal(cx: &mut gpui::TestAppContext) {
        let window = signed_in(cx);
        window
            .update(cx, |app, window, cx| {
                app.add_account(cx);
                type_login(app, "invalid@phoenix.demo", window, cx);
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |app, _, _| {
                assert!(is_open());
                assert!(app.login.error.is_some());
                assert!(app.screen == Screen::Main);
            })
            .unwrap();
        crate::actions::close_modal();
    }

    #[gpui::test]
    fn a_successful_login_closes_the_modal(cx: &mut gpui::TestAppContext) {
        let window = signed_in(cx);
        window
            .update(cx, |app, window, cx| {
                app.add_account(cx);
                type_login(app, "second@phoenix.demo", window, cx);
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |app, _, _| {
                assert!(!is_open());
                assert!(!app.login_ui.adding);
                assert!(app.screen == Screen::Main);
            })
            .unwrap();
    }

    #[gpui::test]
    fn a_suspended_account_closes_the_modal_and_opens_the_safety_hub(cx: &mut gpui::TestAppContext) {
        let window = signed_in(cx);
        window
            .update(cx, |app, window, cx| {
                app.add_account(cx);
                type_login(app, "suspended@phoenix.demo", window, cx);
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |app, window, cx| {
                assert!(!is_open());
                assert!(!app.login_ui.adding);
                assert!(app.screen == Screen::Main);
                assert_eq!(app.login.account, Some(AccountStatus::Suspended));
                assert!(matches!(app.login_ui.suspended.hub, crate::auth::gate::HubState::Ready(_)));
                crate::auth::gate::close_suspended(app, window, cx);
                assert_eq!(app.login.account, None);
                assert!(app.screen == Screen::Main);
            })
            .unwrap();
    }

    #[gpui::test]
    fn five_saved_accounts_show_the_limit_instead_of_the_modal(cx: &mut gpui::TestAppContext) {
        use crate::ui::modals::accounts::{MAX_ACCOUNTS, limit_shown, request_add};
        let window = signed_in(cx);
        window
            .update(cx, |app, window, cx| {
                app.open_switch_accounts(cx);
                assert!(!limit_shown());
                request_add(app, MAX_ACCOUNTS, window, cx);
                assert!(limit_shown());
                assert!(!is_open());
                assert!(!app.login_ui.adding);
                app.open_switch_accounts(cx);
                assert!(!limit_shown());
                request_add(app, MAX_ACCOUNTS - 1, window, cx);
                assert!(!limit_shown());
                assert!(is_open());
                assert!(app.login_ui.adding);
            })
            .unwrap();
        crate::actions::close_modal();
    }

    fn add(window: &gpui::WindowHandle<PhoenixApp>, who: &str, cx: &mut gpui::TestAppContext) -> u64 {
        window
            .update(cx, |app, window, cx| {
                app.add_account(cx);
                type_login(app, who, window, cx);
            })
            .unwrap();
        cx.run_until_parked();
        window.update(cx, |app, _, _| app.me.id.0).unwrap()
    }

    fn switch(window: &gpui::WindowHandle<PhoenixApp>, id: u64, cx: &mut gpui::TestAppContext) {
        window.update(cx, |app, _, cx| app.switch_account(id, cx)).unwrap();
        cx.run_until_parked();
    }

    #[gpui::test]
    fn switching_goes_to_the_other_account_and_back(cx: &mut gpui::TestAppContext) {
        let window = signed_in(cx);
        let first = window.update(cx, |app, _, _| app.me.id.0).unwrap();
        let second = add(&window, "second@phoenix.demo", cx);
        assert_ne!(first, second);
        for id in [first, second] {
            switch(&window, id, cx);
            window.update(cx, |app, _, _| assert!(app.screen == Screen::Main && app.me.id.0 == id)).unwrap();
        }
    }

    #[gpui::test]
    fn a_failed_switch_stays_on_the_current_account(cx: &mut gpui::TestAppContext) {
        let window = signed_in(cx);
        for who in ["offline@phoenix.demo", "expired@phoenix.demo"] {
            let other = add(&window, who, cx);
            let current = add(&window, "current@phoenix.demo", cx);
            switch(&window, other, cx);
            window
                .update(cx, |app, _, _| {
                    assert!(app.screen == Screen::Main);
                    assert_eq!(app.me.id.0, current);
                    assert!(!app.login_ui.logged_out);
                    assert!(!app.channels.is_empty());
                    assert!(app.backend.saved_accounts().iter().any(|a| a.id == current));
                })
                .unwrap();
        }
    }
}
