use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::Cell;

use gpui::{
    AnyElement, Context, FontWeight, Hsla, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, SharedString,
    Styled, Window, div, prelude::*,
};
use phoenix_backend::backend::Backend as _;
use phoenix_backend::types::voice::VoiceControl;
use phoenix_backend::voice_flags::flags;
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z, zoom};
use phoenix_ui_kit::tooltip::Tipped as _;

use crate::pip::*;
use crate::video::VideoImage;
use crate::voice_row::VoiceRowHost;

pub trait PipHost: VoiceRowHost {
    fn pip_tile_color(&self, user: Id) -> Hsla;
    fn stream_image(owner: Id, own: bool) -> Option<VideoImage>;
    fn camera_image() -> Option<VideoImage>;
    fn remote_image(user: Id) -> Option<VideoImage>;
    fn schedule_video_refresh(window: &Window, cx: &gpui::App);
    fn set_pip_view();
    fn set_stream_view(key: &str, width: u32, height: u32);
    fn jump_to_call(&mut self, cx: &mut Context<Self>);
    fn open_pip_switch(channel: Id, shown: Id, pos: gpui::Point<gpui::Pixels>, window: &mut Window);
}

fn t(i: usize) -> Hsla {
    c(tok(i))
}

const IDLE_MS: i64 = 1800;
const FADE_MS: f32 = 200.;

#[derive(Clone, Copy, Default)]
struct Controls {
    hovered: bool,
    last_active: i64,
    shown: bool,
    changed: i64,
    from: f32,
    timer_at: i64,
}

thread_local! {
    static CONTROLS: Cell<Controls> = Cell::new(Controls::default());
}

fn controls_activity<H: PipHost>(active: bool, cx: &mut Context<H>) {
    let now = now_ms();
    let mut c = CONTROLS.with(Cell::get);
    c.hovered = active;
    if active {
        c.last_active = now;
        if now - c.timer_at > 200 {
            c.timer_at = now;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(IDLE_MS as u64 + 20)).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
    }
    CONTROLS.with(|s| s.set(c));
    cx.notify();
}

pub fn controls_visible(hovered: bool, idle_for_ms: i64) -> bool {
    hovered && idle_for_ms < IDLE_MS
}

pub fn fade_at(from: f32, shown: bool, elapsed_ms: i64) -> Option<f32> {
    let to = if shown { 1. } else { 0. };
    let t = elapsed_ms as f32 / FADE_MS;
    (t < 1.).then(|| from + (to - from) * phoenix_ui_kit::hover::cubic_bezier(0.42, 0., 0.58, 1.)(t.max(0.)))
}

fn controls_fade(window: &mut Window) -> f32 {
    let now = now_ms();
    let mut c = CONTROLS.with(Cell::get);
    let shown = controls_visible(c.hovered, now - c.last_active);
    if shown != c.shown {
        c.from = fade_at(c.from, c.shown, now - c.changed).unwrap_or(if c.shown { 1. } else { 0. });
        c.shown = shown;
        c.changed = now;
    }
    CONTROLS.with(|s| s.set(c));
    match fade_at(c.from, c.shown, now - c.changed) {
        Some(v) => {
            window.request_animation_frame();
            v
        }
        None if c.shown => 1.,
        None => 0.,
    }
}

fn tray_icon(id: &'static str, path: SharedString, tip: SharedString) -> gpui::Stateful<gpui::Div> {
    let spoken = tip.clone();
    div()
        .id(id)
        .a11y_button(|| spoken)
        .ml(z(16.))
        .flex()
        .cursor_pointer()
        .group(id)
        .tip(tip)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            gpui::svg()
                .path(path)
                .size(z(24.))
                .text_color(t(idx::INTERACTIVE_TEXT_DEFAULT))
                .group_hover(id, |s| s.text_color(t(idx::INTERACTIVE_TEXT_ACTIVE))),
        )
}

pub fn render<H: PipHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    crate::video::release_video_images(window, cx);
    if !active(app) {
        MOTION.with(|m| m.set(Motion::new()));
        return None;
    }
    let ch_id = app.voice_channel()?;
    let ch = app.channel(ch_id)?;
    let (user_id, is_stream) = select_subject(app, ch_id)?;
    let k = zoom();
    let vp = window.viewport_size();
    let chat_w = if app.selected_channel() == Some(ch_id) && crate::call::chat_open(ch_id) {
        crate::call::CHAT_W
    } else {
        0.
    };
    let vw = f32::from(vp.width) / k - chat_w;
    let vh = f32::from(vp.height) / k;

    let mut motion = MOTION.with(Cell::get);
    let fit = snap_width(MAX_W, vw);
    if motion.resizing.is_none() && width() > fit {
        set_width(fit);
    }
    let card_w = match (motion.resizing, motion.width_anim) {
        (Some(r), _) => r.2,
        (None, Some((from, start))) => match width_at(from, width(), now_ms() - start) {
            Some(w) => {
                window.request_animation_frame();
                w
            }
            None => {
                motion.width_anim = None;
                width()
            }
        },
        (None, None) => width(),
    };
    let size = (card_w, height_for(card_w));
    if motion.animating() {
        let now = now_ms();
        motion.x.update(now);
        motion.y.update(now);
        if !motion.animating() && !motion.dragging {
            let (x, y) = corner_position(corner(), vw, vh, size);
            motion.x.set(f64::from(x));
            motion.y.set(f64::from(y));
        }
        window.request_animation_frame();
    } else if !motion.dragging {
        let (x, y) = corner_position(corner(), vw, vh, size);
        motion.x.set(f64::from(x));
        motion.y.set(f64::from(y));
    }
    MOTION.with(|m| m.set(motion));
    let (left, top) = (motion.x.pos as f32, motion.y.pos as f32);
    let pressed = motion.pressed;
    let dragging = motion.dragging;
    let resizing = motion.resizing.is_some();
    let cur_corner = corner();

    let me = user_id == app.me().id;
    let flags = flags(user_id);
    let speaking = !is_stream && app.voice().is_speaking(user_id);
        let name = crate::stage_view::voice_user_name(app, user_id);
    let video = if is_stream {
        let skey = app.stream_key(user_id);
        let watching = skey.as_ref().is_some_and(|k| app.voice().watching.contains(k));
        if me || watching {
            H::stream_image(user_id, me)
        } else {
            None
        }
    } else if flags.video && !app.user_video_disabled(user_id) {
        if me {
            H::camera_image()
        } else {
            H::remote_image(user_id)
        }
    } else {
        None
    };

    if video.is_some() {
        H::schedule_video_refresh(window, cx);
    }
    H::set_pip_view();
    if is_stream
        && !me
        && let Some(key) = app.stream_key(user_id)
    {
        let (pw, ph) = crate::call::device_pixels(size.0 * k, size.1 * k, window.scale_factor());
        H::set_stream_view(&key, pw, ph);
    }

    let white = t(idx::WHITE);
    let black = t(idx::BLACK);
    let show_name = ch.guild.is_some();
    let fade = controls_fade(window);
    let channel_name = ch.name.clone();

    let card = div()
        .id("voice-pip-card")
        .group("pip-card")
        .size_full()
        .rounded(z(8.))
        .overflow_hidden()
        .bg(if video.is_some() || is_stream {
            t(idx::BACKGROUND_BASE_LOWER)
        } else {
            app.pip_tile_color(user_id)
        })
        .border_1()
        .border_color(if speaking { t(idx::STATUS_POSITIVE) } else { t(idx::BORDER_SUBTLE) })
        .shadow(phoenix_ui_kit::shadow::popout_shadow())
        .map(|d| if dragging { d.cursor_grabbing() } else { d.cursor_grab() })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |_, ev: &gpui::MouseDownEvent, _, cx| {
                let mx = f32::from(ev.position.x) / k;
                let my = f32::from(ev.position.y) / k;
                MOTION.with(|m| {
                    let mut st = m.get();
                    st.pressed = true;
                    st.dragging = false;
                    st.drag_start = (mx, my);
                    st.offset = (mx - st.x.pos as f32, my - st.y.pos as f32);
                    m.set(st);
                });
                cx.stop_propagation();
                cx.notify();
            }),
        )
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match video {
            Some(img) => d.child(gpui::img(img).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Contain)),
            None if is_stream => d.child(gpui::svg().path("icons/voice/screen.svg").size(z(36.)).text_color(white)),
            None => d.child(app.speaking_avatar(user_id, 64. * k, speaking)),
        })
        .when(is_stream, |d| {
            d.child(
                div()
                    .absolute()
                    .top(z(8.))
                    .right(z(8.))
                    .px(z(6.))
                    .rounded(z(4.))
                    .bg(t(idx::STATUS_DANGER))
                    .text_size(z(11.))
                    .line_height(z(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(white)
                    .child(phoenix_i18n::t!("voice.live")),
            )
        })
        .on_hover(cx.listener(|_, h: &bool, _, cx| {
            controls_activity(*h, cx);
        }))
        .on_mouse_move(cx.listener(|_, _: &MouseMoveEvent, _, cx| {
            controls_activity(true, cx);
        }))
        .child(
            div()
                .absolute()
                .inset_0()
                .opacity(fade)
                .child(div().absolute().top_0().left_0().right_0().h(gpui::relative(0.3)).bg(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(black, 0.),
                    gpui::linear_color_stop(black.opacity(0.), 1.),
                )))
                .child(div().absolute().bottom_0().left_0().right_0().h(gpui::relative(0.4)).bg(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(black.opacity(0.), 0.),
                    gpui::linear_color_stop(black, 1.),
                )))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .p(z(8.))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .child(
                            div().pt(z(4.)).mt(z(-8. * (1. - fade))).flex().justify_between().gap(z(4.)).overflow_hidden().child(
                                div()
                                    .id("pip-title")
                                    .flex()
                                    .items_center()
                                    .min_w_0()
                                    .border_b_1()
                                    .border_color(gpui::transparent_black())
                                    .hover(move |s| s.border_color(white).cursor_pointer())
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .mr(z(2.))
                                            .child(
                                                gpui::svg()
                                                    .path(phoenix_theme::icons::path("title/back"))
                                                    .size(z(20.))
                                                    .text_color(t(idx::PRIMARY_300))
                                                    .group_hover("pip-title-row", move |s| s.text_color(white)),
                                            ),
                                    )
                                    .group("pip-title-row")
                                    .child(
                                        div()
                                            .min_w_0()
                                            .text_size(z(16.))
                                            .line_height(z(20.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(white)
                                            .text_ellipsis()
                                            .child(channel_name),
                                    )
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .a11y_button(|| phoenix_i18n::t!("a11y.open_call"))
                                    .on_click(cx.listener(|a, _, _, cx| a.jump_to_call(cx))),
                            )
                                .when(watched_streams(app, ch_id).len() >= 2, |d| {
                                    d.child(
                                        div()
                                            .id("pip-switch")
                                            .size(z(28.))
                                            .rounded(z(6.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .bg(t(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_DEFAULT))
                                            .hover(|s| s.bg(t(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_HOVER)))
                                            .cursor_pointer()
                                            .child(gpui::svg().path("icons/more-vertical.svg").size(z(20.)).text_color(white))
                                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                            .a11y_button(|| phoenix_i18n::t!("a11y.switch_stream"))
                                            .on_click(move |ev, w, _| {
                                                H::open_pip_switch(ch_id, user_id, ev.position(), w)
                                            }),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .mb(z(-8. * (1. - fade)))
                                .flex()
                                .items_center()
                                .child(
                                    div()
                                        .flex_basis(gpui::relative(0.5))
                                        .flex_shrink(1.)
                                        .min_w_0()
                                        .flex()
                                        .items_center()
                                        .when_some(show_name.then_some(name), |d, name| {
                                            d.child(
                                                div()
                                                    .ml(z(8.))
                                                    .min_w_0()
                                                    .text_size(z(16.))
                                                    .line_height(z(20.))
                                                    .text_color(white)
                                                    .text_ellipsis()
                                                    .child(name),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex_basis(gpui::relative(0.5))
                                        .flex_shrink(1.)
                                        .flex()
                                        .items_center()
                                        .justify_end()
                                        .when(is_stream && !me, |d| {
                                            d.child(tray_icon("pip-popout", phoenix_theme::icons::path("call/popout"), phoenix_i18n::t!("call.popout")).on_click(cx.listener(|a, _, _, cx| a.open_call_popout(cx))))
                                        })
                                        .when(is_stream, |d| {
                                            let label = if me { phoenix_i18n::t!("call.stop_streaming") } else { phoenix_i18n::t!("voice.stop_watching") };
                                            let key = app.stream_key(user_id);
                                            d.child(tray_icon("pip-stop-stream", phoenix_theme::icons::path("voice/screen-x"), label).on_click(cx.listener(move |a, _, _, cx| {
                                                let c = if me {
                                                    Some(VoiceControl::StopStream)
                                                } else {
                                                    key.clone().map(VoiceControl::StopWatching)
                                                };
                                                if let Some(c) = c {
                                                    drop(a.backend().voice_control(c));
                                                }
                                                cx.notify();
                                            })))
                                        })
                                        .when(!is_stream, |d| {
                                            d.child(tray_icon("pip-hangup", phoenix_theme::icons::path("phone-hangup"), phoenix_i18n::t!("voice.disconnect")).on_click(cx.listener(|a, _, _, cx| a.join_voice(None, cx))))
                                        }),
                                ),
                        ),
                ),
        );

    let handle = div()
        .id("voice-pip-resize")
        .absolute()
        .size(z(20.))
        .map(|d| match cur_corner {
            Corner::BottomRight => d.top(z(-7.)).left(z(-7.)).cursor_nwse_resize(),
            Corner::BottomLeft => d.top(z(-7.)).right(z(-7.)).cursor_nesw_resize(),
            Corner::TopRight => d.bottom(z(-7.)).left(z(-7.)).cursor_nesw_resize(),
            Corner::TopLeft => d.bottom(z(-7.)).right(z(-7.)).cursor_nwse_resize(),
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |_, ev: &gpui::MouseDownEvent, _, cx| {
                let mx = f32::from(ev.position.x) / k;
                MOTION.with(|m| {
                    let mut st = m.get();
                    st.resizing = Some((mx, card_w, card_w));
                    m.set(st);
                });
                cx.stop_propagation();
                cx.notify();
            }),
        );
    let card = div()
        .id("voice-pip-frame")
        .absolute()
        .left(z(left))
        .top(z(top))
        .w(z(size.0))
        .h(z(size.1))
        .child(card)
        .child(handle);

    if pressed || resizing {
        Some(
            div()
                .id("voice-pip-drag-layer")
                .absolute()
                .inset_0()
                .when(dragging, |d| d.cursor_grabbing())
                .map(|d| match (resizing, cur_corner) {
                    (false, _) => d,
                    (true, Corner::BottomRight | Corner::TopLeft) => d.cursor_nwse_resize(),
                    (true, _) => d.cursor_nesw_resize(),
                })
                .on_mouse_move(cx.listener(move |_, ev: &MouseMoveEvent, _, cx| {
                    let mut st = MOTION.with(Cell::get);
                    let mx = f32::from(ev.position.x) / k;
                    let my = f32::from(ev.position.y) / k;
                    if let Some((start, start_w, _)) = st.resizing {
                        let dx = if cur_corner.grows_left() { start - mx } else { mx - start };
                        st.resizing = Some((start, start_w, (start_w + dx).clamp(MIN_W, MAX_W + RESIZE_SLACK)));
                        MOTION.with(|m| m.set(st));
                        cx.notify();
                        return;
                    }
                    if !st.pressed {
                        return;
                    }
                    let now = now_ms();
                    if !st.dragging {
                        let dx = mx - st.drag_start.0;
                        let dy = my - st.drag_start.1;
                        if dx * dx + dy * dy > DRAG_THRESHOLD_SQ {
                            st.dragging = true;
                            st.velocity = (0., 0.);
                            st.last_move = (mx, my);
                            st.last_move_ms = now;
                        }
                    }
                    if st.dragging {
                        let (x, y) = translate(mx - st.offset.0, my - st.offset.1, vw, vh, size);
                        st.x.animate_to(f64::from(x), FOLLOW, now);
                        st.y.animate_to(f64::from(y), FOLLOW, now);
                        let dt = now - st.last_move_ms;
                        if dt != 0 {
                            st.velocity = ((mx - st.last_move.0) / dt as f32, (my - st.last_move.1) / dt as f32);
                            st.last_move = (mx, my);
                            st.last_move_ms = now;
                        }
                    }
                    MOTION.with(|m| m.set(st));
                    cx.notify();
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |a, ev: &MouseUpEvent, _, cx| {
                        let mut st = MOTION.with(Cell::get);
                        if let Some((_, _, w)) = st.resizing.take() {
                            set_width(snap_width(w, vw));
                            st.width_anim = Some((w, now_ms()));
                            MOTION.with(|m| m.set(st));
                            cx.notify();
                            return;
                        }
                        st.pressed = false;
                        if st.dragging {
                            st.dragging = false;
                            let mouse = (f32::from(ev.position.x) / k, f32::from(ev.position.y) / k);
                            let corner = release_corner(mouse, st.velocity, vw, vh);
                            set_corner(corner);
                            let (x, y) = corner_position(corner, vw, vh, size);
                            let now = now_ms();
                            st.x.animate_to(f64::from(x), SETTLE, now);
                            st.y.animate_to(f64::from(y), SETTLE, now);
                            MOTION.with(|m| m.set(st));
                        } else {
                            MOTION.with(|m| m.set(st));
                            if ev.click_count >= 2 {
                                a.jump_to_call(cx);
                            }
                        }
                        cx.notify();
                    }),
                )
                .child(card)
                .into_any_element(),
        )
    } else {
        Some(card.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::{controls_visible, fade_at};
    use crate::pip::{
        Corner, EDGE_BOTTOM, EDGE_LEFT, EDGE_RIGHT, EDGE_TOP, FOLLOW, PIP_H, PIP_W, SETTLE, Spring, corner_position, height_for, parse_saved,
        release_corner, saved_json, snap_width, translate, width_at,
    };

    fn run(origami: (f64, f64), samples: &[i64]) -> Vec<f64> {
        let mut s = Spring::at(0.);
        s.animate_to(100., origami, 0);
        let mut out = Vec::new();
        let mut ms = 0;
        while ms < *samples.last().unwrap() {
            ms += 16;
            s.update(ms);
            if samples.contains(&ms) {
                out.push(s.pos);
            }
        }
        out
    }

    #[test]
    fn settle_spring_matches_client_integrator() {
        let got = run(SETTLE, &[16, 48, 96, 160, 240, 320, 480, 640, 960]);
        let want = [2.59977872001, 18.4409859835, 50.5006026014, 83.8317732577, 101.368366466, 103.535348338, 100.348850833, 99.8830818878, 100.003668043];
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-8, "{g} vs {w}");
        }
    }

    #[test]
    fn follow_spring_matches_client_integrator() {
        let got = run(FOLLOW, &[16, 48, 96, 160, 240, 320, 480, 640, 960]);
        let want = [4.16209564415, 28.1731551584, 70.4452962788, 101.798881165, 106.253902272, 101.478920730, 99.6792224200, 100.035389364, 99.9995515070];
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-8, "{g} vs {w}");
        }
    }

    #[test]
    fn settle_spring_overshoots_then_rests() {
        let mut s = Spring::at(0.);
        s.animate_to(100., SETTLE, 0);
        let mut peak: f64 = 0.;
        let mut ms = 0;
        while s.active {
            ms += 1;
            s.update(ms);
            peak = peak.max(s.pos);
        }
        assert!((peak - 103.6840426).abs() < 1e-6);
        assert_eq!(ms, 1182);
        assert_eq!(s.pos, 100.);
    }

    #[test]
    fn frame_gap_is_capped_at_64_ms() {
        let mut s = Spring::at(0.);
        s.animate_to(100., SETTLE, 0);
        s.update(200);
        assert!((s.pos - 28.9437605205).abs() < 1e-8);
    }

    #[test]
    fn retarget_keeps_velocity() {
        let mut s = Spring::at(0.);
        s.animate_to(100., FOLLOW, 0);
        s.update(48);
        let v = s.vel;
        s.animate_to(300., SETTLE, 48);
        assert_eq!(s.vel, v);
    }

    #[test]
    fn release_corner_uses_cursor_and_throw() {
        let (vw, vh) = (1280., 800.);
        assert_eq!(release_corner((100., 100.), (0., 0.), vw, vh), Corner::TopLeft);
        assert_eq!(release_corner((1100., 100.), (0., 0.), vw, vh), Corner::TopRight);
        assert_eq!(release_corner((100., 700.), (0., 0.), vw, vh), Corner::BottomLeft);
        assert_eq!(release_corner((1100., 700.), (0., 0.), vw, vh), Corner::BottomRight);
        assert_eq!(release_corner((640., 400.), (0., 0.), vw, vh), Corner::TopLeft);
        assert_eq!(release_corner((500., 300.), (1., 0.6), vw, vh), Corner::BottomRight);
        assert_eq!(release_corner((1000., 600.), (-2., -1.5), vw, vh), Corner::TopLeft);
    }

    const SIZE: (f32, f32) = (PIP_W, PIP_H);

    #[test]
    fn corner_positions_use_client_edge_offsets() {
        let (vw, vh) = (1280., 800.);
        assert_eq!(corner_position(Corner::TopLeft, vw, vh, SIZE), (EDGE_LEFT, EDGE_TOP));
        assert_eq!(corner_position(Corner::TopRight, vw, vh, SIZE), (vw - EDGE_RIGHT - PIP_W, EDGE_TOP));
        assert_eq!(corner_position(Corner::BottomLeft, vw, vh, SIZE), (EDGE_LEFT, vh - EDGE_BOTTOM - PIP_H));
        assert_eq!(corner_position(Corner::BottomRight, vw, vh, SIZE), (vw - EDGE_RIGHT - PIP_W, vh - EDGE_BOTTOM - PIP_H));
        assert_eq!(corner_position(Corner::BottomRight, vw, vh, (480., 270.)), (1280. - 80. - 480., 800. - 132. - 270.));
    }

    #[test]
    fn drag_is_clamped_to_the_window() {
        assert_eq!(translate(-50., -10., 1280., 800., SIZE), (0., 0.));
        assert_eq!(translate(2000., 2000., 1280., 800., SIZE), (1280. - PIP_W, 800. - PIP_H));
    }

    #[test]
    fn released_width_eases_in_out_over_200_ms() {
        assert_eq!(width_at(337., 320., 0), Some(337.));
        let mid = width_at(300., 340., 100).unwrap();
        assert!((mid - 320.).abs() < 1e-3);
        let early = width_at(300., 340., 40).unwrap();
        assert!(early > 300. && early < 304.);
        assert_eq!(width_at(300., 340., 200), None);
    }

    #[test]
    fn controls_hide_after_idle_and_fade_in_200_ms() {
        assert!(controls_visible(true, 0));
        assert!(controls_visible(true, 1799));
        assert!(!controls_visible(true, 1800));
        assert!(!controls_visible(false, 0));
        assert_eq!(fade_at(0., true, 0), Some(0.));
        assert!((fade_at(0., true, 100).unwrap() - 0.5).abs() < 1e-3);
        assert_eq!(fade_at(0., true, 200), None);
        assert!((fade_at(1., false, 100).unwrap() - 0.5).abs() < 1e-3);
    }

    #[test]
    fn resize_snaps_to_40_px_steps_within_limits() {
        assert_eq!(snap_width(337., 1280.), 320.);
        assert_eq!(snap_width(341., 1280.), 360.);
        assert_eq!(snap_width(150., 1280.), 200.);
        assert_eq!(snap_width(980., 1280.), 960.);
        assert_eq!(snap_width(960., 800.), 640.);
        assert_eq!(height_for(480.), 270.);
    }

    #[test]
    fn saved_state_uses_the_client_store_shape() {
        let v = serde_json::json!({ "openPosition": "topLeft", "pipWidths": { "0": 520, "1": 160 } });
        let s = parse_saved(&v);
        assert_eq!((s.corner, s.width), (Corner::TopLeft, 520.));
        assert_eq!(parse_saved(&saved_json(s)), s);
        let d = parse_saved(&serde_json::json!({}));
        assert_eq!((d.corner, d.width), (Corner::BottomRight, PIP_W));
        assert!(Corner::TopRight.grows_left() && !Corner::BottomLeft.grows_left());
    }
}
