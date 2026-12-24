use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, prelude::*};

use crate::{
    app::PhoenixApp,
    theme::z,
    ui::{
        controls::{BtnKind, button},
        modals::Modal,
    },
    voice::VoiceControl,
};

pub const SETTING: &str = "vo-always-preview";
pub const PREVIEW_W: f32 = 430.;
pub const PREVIEW_H: f32 = 242.;
pub const WIDTH: f32 = 480.;

thread_local! {
    static SELECT_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn wants_preview(app: &PhoenixApp) -> bool {
    app.prefs.synced.flag(SETTING)
}

pub fn set_camera(app: &mut PhoenixApp, on: bool, cx: &mut Context<PhoenixApp>) {
    if on && wants_preview(app) {
        crate::voice::call::start_video_test();
        crate::actions::open_modal(Modal::CameraPreview, None);
    } else {
        drop(app.backend.voice_control(VoiceControl::SetCamera(on)));
    }
    cx.notify();
}

fn turn_on(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    SELECT_OPEN.with(|o| o.set(false));
    crate::actions::close_modal();
    drop(app.backend.voice_control(VoiceControl::SetCamera(true)));
    cx.notify();
}

pub fn render(app: &PhoenixApp, cx: &mut Context<PhoenixApp>) -> AnyElement {
    let running = crate::voice::call::video_test_running();
    let frame = running.then(crate::voice::call::video_test_frame).flatten();
    let image = crate::ui::call_view::mirrored_image(frame);
    let preview = div()
        .w(z(PREVIEW_W))
        .h(z(PREVIEW_H))
        .rounded(z(4.))
        .overflow_hidden()
        .bg(gpui::black())
        .flex()
        .items_center()
        .justify_center()
        .children(image.map(|img| gpui::img(gpui::ImageSource::Render(img)).size_full().object_fit(gpui::ObjectFit::Contain)))
        .when(running, |d| d.child(gpui::canvas(|_, _, _| {}, |_, _, w, _| w.request_animation_frame()).size_0()));
    let cams = phoenix_settings_ui::voice_video::cameras();
    let picked = phoenix_voice_session::prefs::prefs().lock().camera_device.clone();
    let cur = phoenix_settings_ui::voice_sounds::picked_camera(&cams, picked.as_deref()).unwrap_or(0);
    let opts: Vec<gpui::SharedString> =
        if cams.is_empty() { vec![crate::t!("voice.no_video")] } else { cams.iter().cloned().map(gpui::SharedString::from).collect() };
    let entity = cx.entity();
    let backend = app.backend.clone();
    let select = phoenix_modals_ui::settings_form::dropdown(
        "campreview-camera",
        crate::t!("voice.camera"),
        opts,
        cur,
        SELECT_OPEN.with(|o| o.get()),
        std::rc::Rc::new(|_| SELECT_OPEN.with(|o| o.set(!o.get()))),
        std::rc::Rc::new(move |i, _, cx| {
            SELECT_OPEN.with(|o| o.set(false));
            if let Some(name) = cams.get(i).cloned() {
                phoenix_voice_session::prefs::update(|p| p.camera_device = Some(name.clone()), true);
                drop(backend.voice_control(VoiceControl::SetCameraDevice(Some(name))));
                crate::voice::call::restart_video_test();
            }
            entity.update(cx, |_, cx| cx.notify());
        }),
        cx,
    );
    let checked = wants_preview(app);
    let footer = div()
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .child(crate::ui::controls::checkbox_option("campreview-always", crate::t!("voice.camera_preview.always"), checked).on_click(cx.listener(
            move |a, _, _, cx| crate::ui::settings::set_proto_bool(a, SETTING, !checked, cx),
        )))
        .child(button("campreview-on", crate::t!("voice.camera_preview.turn_on"), BtnKind::Primary).on_click(cx.listener(|a, _, _, cx| turn_on(a, cx))));
    crate::ui::modals::card(
        WIDTH,
        crate::t!("voice.camera_preview.title"),
        None,
        div().flex().flex_col().gap(z(20.)).child(div().flex().justify_center().child(preview)).child(select).into_any_element(),
        Some(footer.into_any_element()),
        cx,
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::{app::PhoenixApp, backend::Backend, mock::MockBackend};

    #[gpui::test]
    fn the_preview_modal_only_opens_when_always_preview_is_on(cx: &mut gpui::TestAppContext) {
        let backend = Arc::new(MockBackend::synchronous());
        let ready = futures::executor::block_on(backend.login(crate::backend::Credentials::Token("x".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                assert!(!super::wants_preview(app));
                super::set_camera(app, true, cx);
                assert!(!crate::actions::with_modal(|m| matches!(m, Some(crate::ui::modals::Modal::CameraPreview))));
            })
            .unwrap();
    }
}
