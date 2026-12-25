use std::sync::Arc;

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput, VisualTestContext, WindowHandle};

use crate::{
    actions::{close_modal, with_modal},
    app::PhoenixApp,
    backend::{Backend, Credentials},
    mock::MockBackend,
    model::Id,
    ui::modals::app_install::{self, State, Step},
};

fn setup(cx: &mut gpui::TestAppContext) -> (MockBackend, WindowHandle<PhoenixApp>) {
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    let backend = mock.clone();
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(Arc::new(backend), w, cx));
    window.update(cx, |app, _, cx| app.apply_ready(ready, cx)).unwrap();
    cx.run_until_parked();
    (mock, window)
}

fn start(window: WindowHandle<PhoenixApp>, cx: &mut VisualTestContext, id: u64) {
    window.update(cx, |app, window, cx| {
        app_install::start(app, id, window, cx);
        cx.notify();
    })
    .unwrap();
    cx.run_until_parked();
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    cx.run_until_parked();
    let bounds = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not on screen"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.run_until_parked();
}

fn press(window: &mut gpui::Window, cx: &mut gpui::App, at: gpui::Point<gpui::Pixels>) {
    window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: at, modifiers: Modifiers::default(), click_count: 1, first_mouse: false }), cx);
    window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: at, modifiers: Modifiers::default(), click_count: 1 }), cx);
}

fn state<R>(f: impl FnOnce(&State) -> R) -> Option<R> {
    phoenix_modals_ui::slot::with(|s: &mut State| f(s))
}

fn installed(mock: &MockBackend) -> usize {
    mock.authorizations().iter().filter(|(_, b)| b["authorize"] == true).count()
}

fn pick_guild(cx: &mut VisualTestContext, option: &'static str) {
    click(cx, "oauth-guild");
    click(cx, option);
}

#[gpui::test]
fn add_button_on_the_app_profile_opens_the_install_screen(cx: &mut gpui::TestAppContext) {
    let (mock, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    window.update(cx, |_, _, cx| {
        crate::ui::discovery::open(crate::ui::discovery::Tab::Apps);
        crate::ui::app_profile::open(9001);
        cx.notify();
    })
    .unwrap();
    cx.run_until_parked();
    click(cx, "app-profile-add");
    assert_eq!(state(|s| (s.app_id, s.step.clone())), Some((9001, Step::Scopes)));
    assert!(mock.authorizations().is_empty());
    window.update(cx, |app, _, _| assert!(app.parity.toast.is_none())).unwrap();
    close_modal();
    crate::ui::app_profile::close();
    crate::ui::discovery::close();
}

#[gpui::test]
fn only_the_final_button_installs(cx: &mut gpui::TestAppContext) {
    let (mock, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    start(window, cx, 9001);
    click(cx, "oauth-next");
    assert!(mock.authorizations().is_empty());
    assert_eq!(state(|s| s.step.clone()), Some(Step::Scopes));
    pick_guild(cx, "oauth-guild-opt-101");
    click(cx, "oauth-next");
    assert_eq!(state(|s| s.step.clone()), Some(Step::BotPermissions));
    assert!(mock.authorizations().is_empty());
    click(cx, "oauth-authorize");
    let sent = mock.authorizations();
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].0, &sent[0].1["authorize"], &sent[0].1["guild_id"]), (9001, &serde_json::json!(true), &serde_json::json!("101")));
    assert_eq!(sent[0].1["permissions"], ((1u64 << 2) | (1 << 10) | (1 << 11) | (1 << 41)).to_string());
    assert!(with_modal(|m| m.is_none()));
    window.update(cx, |app, _, _| assert!(app.members[&Id(101)].iter().any(|m| m.user == Id(9001)))).unwrap();
}

#[gpui::test]
fn two_clicks_install_once(cx: &mut gpui::TestAppContext) {
    let (mock, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    start(window, cx, 9001);
    pick_guild(cx, "oauth-guild-opt-101");
    click(cx, "oauth-next");
    let at = cx.debug_bounds("oauth-authorize").unwrap().center();
    cx.update(|window, cx| {
        press(window, cx, at);
        press(window, cx, at);
    });
    cx.run_until_parked();
    assert_eq!(installed(&mock), 1);
}

#[gpui::test]
fn cancel_installs_nothing(cx: &mut gpui::TestAppContext) {
    let (mock, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    start(window, cx, 9001);
    pick_guild(cx, "oauth-guild-opt-101");
    click(cx, "oauth-cancel");
    assert!(with_modal(|m| m.is_none()));
    assert_eq!(installed(&mock), 0);
}

#[gpui::test]
fn nothing_is_sent_when_the_authorize_read_failed(cx: &mut gpui::TestAppContext) {
    let (mock, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    start(window, cx, 9001);
    phoenix_modals_ui::slot::with(|s: &mut State| s.step = Step::Failed("nope".into()));
    window.update(cx, |_, _, cx| cx.notify()).unwrap();
    let card = cx.debug_bounds("modal-card").unwrap();
    cx.simulate_click(gpui::point(card.right() - gpui::px(28.), card.top() + gpui::px(28.)), Modifiers::default());
    cx.run_until_parked();
    assert!(with_modal(|m| m.is_none()));
    assert!(mock.authorizations().is_empty());
}

#[gpui::test]
fn a_late_answer_for_another_app_is_ignored(cx: &mut gpui::TestAppContext) {
    let (_, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    start(window, cx, 9002);
    window.update(cx, |app, window, cx| app_install::load(app, 9001, window, cx)).unwrap();
    cx.run_until_parked();
    assert_eq!(state(|s| (s.app_id, s.types.len(), s.step.clone())), Some((9002, 2, Step::SelectType)));
    close_modal();
}

#[gpui::test]
fn the_answer_to_an_install_does_not_close_another_app(cx: &mut gpui::TestAppContext) {
    let (mock, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    start(window, cx, 9001);
    pick_guild(cx, "oauth-guild-opt-101");
    click(cx, "oauth-next");
    let at = cx.debug_bounds("oauth-authorize").unwrap().center();
    let app = window.root(cx).unwrap();
    cx.update(|window, cx| {
        press(window, cx, at);
        app.update(cx, |app, cx| app_install::start(app, 9002, window, cx));
    });
    cx.run_until_parked();
    assert_eq!(installed(&mock), 1);
    assert_eq!(state(|s| s.app_id), Some(9002));
    close_modal();
}

#[gpui::test]
fn a_refused_install_keeps_the_screen_and_says_why(cx: &mut gpui::TestAppContext) {
    let (mock, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    start(window, cx, 9001);
    pick_guild(cx, "oauth-guild-opt-101");
    click(cx, "oauth-next");
    phoenix_modals_ui::slot::with(|s: &mut State| s.guild = Some(102));
    window.update(cx, |_, _, cx| cx.notify()).unwrap();
    click(cx, "oauth-authorize");
    assert_eq!(installed(&mock), 1);
    assert_eq!(state(|s| (s.busy, s.step.clone())), Some((false, Step::BotPermissions)));
    window.update(cx, |app, _, _| assert_eq!(app.parity.toast, Some(phoenix_i18n::t!("acct.blocked")))).unwrap();
    close_modal();
}
