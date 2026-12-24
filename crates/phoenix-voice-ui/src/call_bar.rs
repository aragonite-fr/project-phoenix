use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{Context, IntoElement, ParentElement, Styled, div, prelude::*};
use phoenix_host::AppHost;
use phoenix_model::Id;
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::icon::{Icon, icon};
use phoenix_ui_kit::tag::Tag as _;
use phoenix_ui_kit::tooltip::Tipped as _;

use crate::call::Collapse;
use crate::call_controls::*;

pub fn bottom_controls<H: AppHost>(app: &H, level: Collapse, fullscreen: bool, selected: Option<(Id, bool)>, cx: &mut Context<H>) -> impl IntoElement + use<H> {
    let white = t(idx::WHITE);
    let tray = t(idx::WHITE);
    let muted = app.call_mic_muted();
    let video = app.call_self_video();
    let (mic_i, mic_look) = if muted { (Icon::MicOff, Look::Red) } else { (Icon::Mic, Look::Dark) };
    let icon_color = |l: Look| match l {
        Look::Red => t(idx::RED_400),
        Look::Green => t(idx::GREEN_300),
        Look::Dark => white,
    };
    let live = app.call_stream_live();
    let streams_open = app.call_tray_open(false);
    let more_open = app.call_tray_open(true);
    let (hangup_disconnects, hangup_icon, hangup_label) = (app.call_hangup_disconnects(), app.call_hangup_icon(), app.call_hangup_label());
    let hangup_fg = t(idx::CONTROL_CRITICAL_PRIMARY_TEXT_DEFAULT);
    let screen_look = if live { Look::Green } else { Look::Dark };
    let cam_look = if video { Look::Green } else { Look::Dark };
    div()
        .h(z(49.))
        .mt(z(19.))
        .mb(z(20.))
        .px(z(20.))
        .flex_none()
        .flex()
        .items_center()
        .gap(z(24.))
        .node("toolbar", || "call-bar".into())
        .child(
            div()
                .flex_1()
                .flex()
                .gap(z(24.))
                .when(level < Collapse::NoInvite, |d| {
                    d.child(tray_icon("call-invite", named("invite", 24., tray), phoenix_i18n::t!("call.invite")).on_click(cx.listener(|a: &mut H, _, _, cx| a.invite_to_voice(cx))))
                }),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .justify_center()
                .gap(z(12.))
                .child(
                    section()
                        .child(center_button_full(
                            "call-mic",
                            anim("call-mic", phoenix_theme::icons::lottie_icons::Lottie::Mute, muted, icon_color(mic_look), icon(mic_i, 20. * phoenix_theme::zoom(), icon_color(mic_look))),
                            mic_look,
                            true,
                            Some(std::rc::Rc::new(|a: &mut H, pos: gpui::Point<gpui::Pixels>, cx: &mut Context<H>| a.toggle_call_audio_menu(pos, cx))),
                            Some(phoenix_i18n::t!("call.mic_options")),
                            app.call_audio_menu_open(),
                            if muted { phoenix_i18n::t!("voice.unmute") } else { phoenix_i18n::t!("voice.mute") },
                            |a: &mut H, cx| a.toggle_call_mic(cx),
                            cx,
                        ))
                        .child(center_button_full(
                            "call-camera",
                            anim(
                                "call-camera",
                                phoenix_theme::icons::lottie_icons::Lottie::Camera,
                                video,
                                icon_color(cam_look),
                                glyph(if video { "icons/voice/camera.svg" } else { CAMERA_OFF }, 20., icon_color(cam_look)),
                            ),
                            cam_look,
                            true,
                            Some(std::rc::Rc::new(|a: &mut H, pos: gpui::Point<gpui::Pixels>, cx: &mut Context<H>| a.toggle_call_camera_menu(pos, cx))),
                            Some(phoenix_i18n::t!("call.camera_options")),
                            app.call_camera_menu_open(),
                            if video { phoenix_i18n::t!("voice.camera_off") } else { phoenix_i18n::t!("voice.camera_on") },
                            |a: &mut H, cx| {
                                let on = !a.call_self_video();
                                a.set_call_camera(on, cx);
                            },
                            cx,
                        )),
                )
                .when(level < Collapse::Minimal, |d| d.child(
                    section()
                        .child(
                            div()
                                .relative()
                                .child(center_button_full(
                                    "call-screen",
                                    anim("call-screen", phoenix_theme::icons::lottie_icons::Lottie::Stream, live, icon_color(screen_look), glyph("icons/voice/screen.svg", 20., icon_color(screen_look))),
                                    screen_look,
                                    live,
                                    Some(std::rc::Rc::new(|a: &mut H, _: gpui::Point<gpui::Pixels>, cx: &mut Context<H>| a.toggle_call_tray(false, cx))),
                                    Some(phoenix_i18n::t!("call.screen_options")),
                                    streams_open,
                                    crate::go_live::label(app),
                                    |a: &mut H, cx| a.toggle_go_live(cx),
                                    cx,
                                ))
                                .child(app.call_tray_probe(false)),
                        )
                        .child(center_button(
                            "call-activity",
                            anim("call-activity", phoenix_theme::icons::lottie_icons::Lottie::Activities, false, white, glyph("icons/voice/activity.svg", 20., white)),
                            Look::Dark,
                            false,
                            phoenix_i18n::t!("voice.start_activity"),
                            |a: &mut H, cx| a.open_call_activities(cx),
                            cx,
                        ))
                        .child(app.call_soundboard_button(cx))
                        .child(
                            div()
                                .relative()
                                .child(center_button_ex(
                                    "call-more",
                                    named("more-horizontal", 20., white),
                                    Look::Dark,
                                    false,
                                    None,
                                    more_open,
                                    phoenix_i18n::t!("call.more"),
                                    |a: &mut H, cx| a.toggle_call_tray(true, cx),
                                    cx,
                                ))
                                .child(app.call_tray_probe(true)),
                        ),
                ))
                .child(
                    phoenix_ui_kit::hover::track(div().id("call-disconnect"), call_key("call-disconnect"))
                        .w(z(65.))
                        .h(z(49.))
                        .rounded(z(12.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(t(idx::CONTROL_CRITICAL_PRIMARY_BACKGROUND_DEFAULT))
                        .hover(|s| s.bg(t(idx::CONTROL_CRITICAL_PRIMARY_BACKGROUND_HOVER)))
                        .cursor_pointer()
                        .node("button", || "call-disconnect".into())
                        .occlude()
                        .tip(hangup_label)
                        .child(if hangup_disconnects {
                            anim(
                                "call-disconnect",
                                phoenix_theme::icons::lottie_icons::Lottie::Disconnect,
                                false,
                                hangup_fg,
                                icon(Icon::PhoneHangup, 20. * phoenix_theme::zoom(), hangup_fg),
                            )
                            .into_any_element()
                        } else {
                            glyph(hangup_icon, 20., hangup_fg).into_any_element()
                        })
                        .a11y_button(|| phoenix_i18n::t!("voice.disconnect"))
                        .on_click(cx.listener(|a: &mut H, _, _, cx| a.run_call_hangup(cx))),
                ),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .justify_end()
                .gap(z(24.))
                .children(selected.filter(|(u, _)| *u != app.me().id).map(|(u, stream)| app.call_volume_control(u, stream, cx)))
                .child(
                    tray_icon("call-popout", glyph(POPOUT, 24., tray), phoenix_i18n::t!("call.popout")).on_click(cx.listener(|a: &mut H, _, _, cx| a.open_call_popout(cx))),
                )
                .child(
                    tray_icon(
                        "call-fullscreen",
                        glyph(if fullscreen { "icons/call/fullscreen-exit.svg" } else { FULLSCREEN }, 24., tray),
                        if fullscreen { phoenix_i18n::t!("call.exit_fullscreen") } else { phoenix_i18n::t!("call.fullscreen") },
                    )
                    .on_click(cx.listener(|_, _, w, _| w.toggle_fullscreen())),
                ),
        )
}
