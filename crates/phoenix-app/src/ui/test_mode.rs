use phoenix_ui_kit::a11y::A11yExt as _;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, svg};
use phoenix_host::AppHost;
use phoenix_modals_ui::form::Field;
use phoenix_settings_ui::test_mode::{self as tm, Active, Request};

use crate::{
    app::PhoenixApp,
    model::Id,
    theme::{c, generated::idx, m, tok, z},
    ui::modals::{Form, Modal},
};

static RESTORED: AtomicBool = AtomicBool::new(false);

pub fn reset(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    tm::set_active(None);
    crate::ui::settings::update_local(app, |p| {
        p.ui.remove(tm::PREF_ID);
        p.ui.remove(tm::PREF_PROXY);
        p.ui.remove(tm::PREF_PORT);
    }, cx);
    cx.notify();
}

pub fn authorize(app: &mut PhoenixApp, id: u64, localhost: bool, port: String, cx: &mut Context<PhoenixApp>) {
    let fut = app.backend().activity_test_mode(Id(id));
    let origin = tm::origin_url(localhost, &port, &id.to_string());
    cx.spawn(async move |this, cx| {
        let res = fut.await.ok().flatten();
        let _ = this.update(cx, |a, cx| match res {
            Some(name) => {
                tm::set_active(Some(Active { app: id, name, origin: Some(origin) }));
                let port_n = port.parse::<u64>().unwrap_or(8080);
                crate::ui::settings::update_local(a, |p| {
                    p.ui.insert(tm::PREF_ID.to_owned(), id);
                    p.ui.insert(tm::PREF_PROXY.to_owned(), u64::from(!localhost));
                    p.ui.insert(tm::PREF_PORT.to_owned(), port_n);
                }, cx);
                cx.notify();
            }
            None => {
                a.toast(tm::NO_ACCESS.into(), cx);
                open(id.to_string(), localhost, port, cx);
            }
        });
    })
    .detach();
}

pub fn form(id: String, localhost: bool, port: String) -> Form {
    let active = tm::active().filter(|a| a.app.to_string() == id).is_some();
    Form {
        title: crate::t!("test_mode.title"),
        subtitle: Some(crate::t!("test_mode.subtitle")),
        fields: vec![
            Field::new(crate::t!("test_mode.app_id"), "".into(), id).required().max_len(tm::MAX_ID_LEN),
            Field::new(crate::t!("test_mode.port"), "".into(), port).required().max_len(tm::MAX_PORT_LEN),
        ],
        choices: vec![crate::t!("test_mode.localhost"), crate::t!("test_mode.proxy")],
        choice: Some(usize::from(!localhost)),
        check: None,
        submit: if active { crate::t!("test_mode.clear") } else { crate::t!("test_mode.activate") },
        danger: active,
        preview: None,
        width: 440.,
        on_submit: std::rc::Rc::new(move |a: &mut PhoenixApp, v: Vec<String>, choice: Option<usize>, cx: &mut Context<PhoenixApp>| {
            if active {
                reset(a, cx);
                return;
            }
            let id = v.first().cloned().unwrap_or_default();
            let port = v.get(1).cloned().unwrap_or_default();
            let localhost = choice.unwrap_or(0) == 0;
            if !tm::can_submit(&id, localhost, &port) {
                if !tm::valid_id(&id) {
                    a.toast(crate::t!("test_mode.invalid"), cx);
                }
                open(id, localhost, port, cx);
                return;
            }
            match id.parse::<u64>() {
                Ok(n) => authorize(a, n, localhost, port, cx),
                Err(_) => {
                    a.toast(crate::t!("test_mode.invalid"), cx);
                    open(id, localhost, port, cx);
                }
            }
        }),
    }
}

fn open(id: String, localhost: bool, port: String, cx: &mut Context<PhoenixApp>) {
    cx.defer(move |_| crate::actions::open_modal(Modal::Form(form(id, localhost, port)), None));
}

pub fn pump(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    if !RESTORED.swap(true, Ordering::Relaxed) {
        let id = app.prefs.local.ui.get(tm::PREF_ID).copied().unwrap_or(0);
        if id > 0 {
            let localhost = app.prefs.local.ui.get(tm::PREF_PROXY).copied().unwrap_or(0) == 0;
            let port = app.prefs.local.ui.get(tm::PREF_PORT).copied().unwrap_or(8080).to_string();
            authorize(app, id, localhost, port, cx);
        }
    }
    match tm::take_request() {
        Some(Request::Open) => open(String::new(), true, tm::DEFAULT_PORT.into(), cx),
        Some(Request::Reset) => {
            let app_ent = cx.entity();
            cx.defer(move |cx| app_ent.update(cx, reset));
        }
        None => {}
    }
}

pub fn notice(_app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) -> Option<AnyElement> {
    let a = tm::active()?;
    let text = c(tok(idx::NOTICE_TEXT_WARNING));
    let close = div()
        .id("test-mode-close")
        .absolute()
        .top_0()
        .right_0()
        .size(z(36.))
        .flex()
        .items_center()
        .cursor_pointer()
        .a11y_button(|| crate::t!("common.close"))
        .on_click(cx.listener(|a, _, _, cx| reset(a, cx)))
        .child(svg().path(crate::icons::path("close-small")).size(z(18.)).text_color(text));
    Some(
        div()
            .id("test-mode-notice")
            .absolute()
            .top_0()
            .right_0()
            .left(z(m::server_bar_w()))
            .h(z(crate::streamer::NOTICE_H))
            .pl(z(4.))
            .pr(z(28.))
            .bg(c(tok(idx::NOTICE_BACKGROUND_WARNING)))
            .border_t_1()
            .border_l_1()
            .border_color(c(tok(idx::APP_FRAME_BORDER)))
            .rounded_tl(z(8.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(z(14.))
            .line_height(z(36.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(text)
            .child(close)
            .child(crate::t!("test_mode.active"))
            .child(div().ml(z(4.)).font_weight(FontWeight::BOLD).child(a.name))
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::{app::PhoenixApp, backend::Backend, mock::MockBackend};
    use phoenix_settings_ui::test_mode as tm;

    #[gpui::test]
    fn the_switch_opens_the_modal_and_authorizing_shows_the_notice(cx: &mut gpui::TestAppContext) {
        let backend = Arc::new(MockBackend::synchronous());
        let ready = futures::executor::block_on(backend.login(crate::backend::Credentials::Token("x".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                tm::set_active(None);
                assert!(super::notice(app, cx).is_none());
                let f = super::form(String::new(), true, tm::DEFAULT_PORT.into());
                assert_eq!(f.fields.len(), 2);
                assert_eq!(f.choice, Some(0));
                assert!(!f.danger);
                super::authorize(app, 1234, true, "8080".into(), cx);
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |app, _, cx| {
                let a = tm::active().expect("authorized");
                assert_eq!(a.app, 1234);
                assert_eq!(a.origin.as_deref(), Some("https://localhost:8080"));
                assert_eq!(app.prefs.local.ui.get(tm::PREF_ID).copied().unwrap_or(0), 1234);
                assert!(super::notice(app, cx).is_some());
                assert!(super::form("1234".into(), true, "8080".into()).danger);
                super::reset(app, cx);
                assert!(tm::active().is_none());
                assert_eq!(app.prefs.local.ui.get(tm::PREF_ID).copied().unwrap_or(0), 0);
                assert!(super::notice(app, cx).is_none());
            })
            .unwrap();
    }
}
