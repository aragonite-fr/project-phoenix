use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::Cell;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use phoenix_backend::types::voice::VoiceControl;
use phoenix_i18n::t;
use phoenix_model::{Id, VoiceFlags};
use phoenix_theme::{generated::idx, tok, z};
use phoenix_ui_kit::context_menu::{self, Dismiss, MenuItem};
use phoenix_ui_kit::tooltip::Tipped as _;
use phoenix_voice_session::prefs::{self, set_stream_slider, stream_audio, stream_slider, toggle_stream_mute};

use crate::call::{CHAT_W, Focus, SPLIT_MIN_H, chat_open, current_split_height, set_focus, set_split_height, toggle_chat, voice_status_icon};
use crate::call_controls::{POPOUT, glyph, named, t as col};
use crate::call_header::{header_stream_title, header_viewers, header_warning, live_indicator, lobby_bg, lobby_subtitle};
use crate::call_tile::STREAM_MENU;
use crate::panel_host::VoicePanelHost;
use crate::stage_view::{StageHost, audience_toggle, header_summary, header_topic};

fn c(i: usize) -> gpui::Hsla {
    phoenix_theme::c(tok(i))
}

pub trait CallRoomHost: StageHost + VoicePanelHost + phoenix_host::SharedHost {
    fn call_voice_control(&mut self, control: VoiceControl);
    fn call_private_split(&self) -> bool {
        crate::call_access::private_split(self)
    }
    fn call_lobby(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn call_solo_tile_allowed(&self, ch: Id) -> bool {
        crate::call_access::solo_tile_allowed(self, ch)
    }
    fn call_chat(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement;
    fn call_toasts(&self, ch: Id, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn call_menus(&self, ch: Id, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn call_header_status(&self, ch: Id, cx: &mut Context<Self>) -> Option<gpui::Div>;
    fn call_channel_activities(&self, ch: Id) -> Vec<(u64, Vec<u64>)>;
    fn call_activity_tile(&self, app_id: u64, w: f32, h: f32, cx: &mut Context<Self>) -> AnyElement;
    fn call_activity_badge(&self, user: Id, width: f32, cx: &mut App) -> Option<AnyElement>;
    fn call_deco_avatar(&self, user: Id, size: f32, speaking: bool) -> AnyElement;
    fn call_profile_theme(&self, user: Id, cx: &mut Context<Self>) -> Option<(u32, u32)>;
    fn call_avatar_color(url: &str, cx: &mut Context<Self>) -> Option<u32>;
    fn call_choose_activity(&mut self, cx: &mut Context<Self>);
    fn close_call_popout(cx: &mut App);
    fn call_sidebar_width() -> f32;
    fn call_effects_active() -> bool;
    fn call_effect_overlay(user: Id, w: f32, h: f32) -> Option<AnyElement>;
}

thread_local! {
    static SPLIT_DRAG: Cell<bool> = const { Cell::new(false) };
    static SPLIT_TOP: Cell<f32> = const { Cell::new(0.) };
}

pub fn header_icon<H: CallRoomHost>(app: &H, ch: Id, stage: bool) -> &'static str {
    crate::call_header::header_icon(app.channel_locked(ch), stage)
}

fn menu_slider<H: 'static>(label: SharedString, id: &'static str, frac: f32, bubble: SharedString, on_change: phoenix_settings_ui::slider::OnSlide<H>, cx: &mut Context<H>) -> MenuItem {
    MenuItem::Custom(
        div()
            .px(z(8.))
            .py(z(6.))
            .flex()
            .flex_col()
            .gap(z(8.))
            .child(div().text_size(z(14.)).font_weight(FontWeight::MEDIUM).text_color(col(idx::INTERACTIVE_TEXT_DEFAULT)).child(label))
            .child(phoenix_settings_ui::slider::slider(id, frac, bubble, None, on_change, cx))
            .into_any_element(),
    )
}

pub fn stream_menu<H: CallRoomHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let (owner, pos) = STREAM_MENU.with(Cell::get)?;
    let key = app.stream_key(owner)?;
    let watching = app.voice().watching.contains(&key);
    let own = owner == app.me().id;
    let e = cx.entity();
    let dismiss: Dismiss = Rc::new(move |_, cx| {
        STREAM_MENU.with(|m| m.set(None));
        e.update(cx, |_, cx| cx.notify());
    });
    let e = cx.entity();
    let k = key.clone();
    let watch_label = if own {
        t!("call.stop_streaming")
    } else if watching {
        t!("voice.stop_watching")
    } else {
        t!("voice.watch_stream")
    };
    let mut items = vec![MenuItem::action(watch_label, None, move |_, _, cx| {
        let k = k.clone();
        e.update(cx, |a, cx| {
            let c = if own {
                VoiceControl::StopStream
            } else if watching {
                VoiceControl::StopWatching(k)
            } else {
                VoiceControl::WatchStream(k)
            };
            a.call_voice_control(c);
            cx.notify();
        });
    })];
    if watching && !own {
        let e = cx.entity();
        items.push(MenuItem::check(t!("call.stream_menu_mute"), stream_audio(owner).muted, move |_, _, cx| {
            toggle_stream_mute(owner);
            e.update(cx, |_, cx| cx.notify());
        }));
        let vol = (stream_slider(owner) * 200.).round() as u32;
        items.push(MenuItem::Separator);
        items.push(menu_slider(
            t!("call.stream_volume"),
            "stream-volume",
            vol as f32 / 200.,
            format!("{vol}%").into(),
            Rc::new(move |_: &mut H, f: f32, done: bool, cx: &mut Context<H>| {
                set_stream_slider(owner, f, done);
                cx.notify();
            }),
            cx,
        ));
        let p = prefs::prefs().lock().clone();
        let e = cx.entity();
        items.push(MenuItem::Separator);
        items.push(MenuItem::Check {
            label: t!("sp.vo.stream_att"),
            checked: p.attenuate_others,
            radio: false,
            subtext: Some(t!("sp.vo.stream_att_d")),
            icon: None,
            danger: false,
            disabled: false,
            dot: None,
            on_click: Rc::new(move |_, _, cx| {
                prefs::update(|p| p.attenuate_others = !p.attenuate_others, true);
                e.update(cx, |_, cx| cx.notify());
            }),
        });
        if p.attenuate_others {
            let force = p.attenuation;
            items.push(menu_slider(
                t!("sp.vo.stream_att_force"),
                "stream-attenuation",
                force as f32 / 100.,
                format!("{force}%").into(),
                Rc::new(move |_: &mut H, f: f32, done: bool, cx: &mut Context<H>| {
                    let v = (f.clamp(0., 1.) * 100.).round() as _;
                    prefs::update(move |p| p.attenuation = v, done);
                    cx.notify();
                }),
                cx,
            ));
        }
    }
    if watching {
        items.push(MenuItem::Separator);
        items.push(MenuItem::action(t!("call.fullscreen"), None, move |_, w, _| {
            set_focus(Focus::Tile(owner, true));
            w.toggle_fullscreen();
        }));
    }
    if let Some(channel) = app.voice_channel().filter(|_| own) {
        let shown = !crate::call_menus::self_stream_hidden(channel);
        let e = cx.entity();
        items.push(MenuItem::Separator);
        items.push(MenuItem::check(t!("call.show_my_stream"), shown, move |_, _, cx| {
            crate::call_menus::set_self_stream_hidden(channel, shown);
            if shown && matches!(crate::call::focus(), Focus::Tile(u, true) if u == owner) {
                set_focus(Focus::Auto);
            }
            e.update(cx, |_, cx| cx.notify());
        }));
    }
    Some(context_menu::render(pos, items, dismiss))
}

pub struct AvatarState {
    pub flags: VoiceFlags,
    pub local_muted: bool,
    pub ring_alpha: f32,
    pub soundboard: bool,
}

pub fn voice_avatar(user: Id, size: f32, s: AvatarState, avatar: AnyElement) -> AnyElement {
    let f = s.flags;
    let ring_color = col(if s.soundboard { idx::BRAND_500 } else { idx::STATUS_SPEAKING });
    let status = voice_status_icon(f, s.local_muted);
    let (badge_box, badge_icon) = if size >= 72. { (24., 16.) } else { (16., 10.) };
    let cutout = c(idx::BACKGROUND_SURFACE_HIGH);
    div()
        .id(SharedString::from(format!("dm-call-avatar-{}", user.0)))
        .relative()
        .mx(z(8.))
        .size(z(size))
        .flex_none()
        .rounded_full()
        .child(avatar)
        .when(s.ring_alpha > 0.001, |d| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded_full()
                    .opacity(s.ring_alpha)
                    .border(z(2.))
                    .border_color(ring_color)
                    .child(div().size_full().rounded_full().border(z(1.)).border_color(col(idx::BACKGROUND_BASE_LOWER))),
            )
        })
        .when(f.stream, |d| {
            d.child(
                div()
                    .absolute()
                    .top(z(-2.))
                    .right(z(-6.))
                    .h(z(16.))
                    .px(z(6.))
                    .rounded_full()
                    .bg(col(idx::BACKGROUND_FEEDBACK_NOTIFICATION))
                    .flex()
                    .items_center()
                    .text_size(z(10.))
                    .line_height(z(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(col(idx::WHITE))
                    .child(t!("voice.live")),
            )
        })
        .when(f.video && !f.stream, |d| {
            d.child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .size(z(badge_box))
                    .rounded_full()
                    .bg(col(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_DEFAULT))
                    .border(z(2.))
                    .border_color(cutout)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(glyph("icons/voice/camera.svg", badge_icon - 2., col(idx::WHITE))),
            )
        })
        .when_some(status, |d, (icon_name, _)| {
            d.child(
                div()
                    .absolute()
                    .bottom_0()
                    .right_0()
                    .size(z(badge_box))
                    .rounded_full()
                    .bg(col(idx::RED_400))
                    .border(z(2.))
                    .border_color(cutout)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(named(icon_name, badge_icon, col(idx::WHITE))),
            )
        })
        .into_any_element()
}

pub fn split_handle<H: 'static>(max: f32, cx: &mut Context<H>) -> impl IntoElement + use<H> {
    use gpui::{Bounds, DispatchPhase, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, canvas};
    let weak = cx.entity().downgrade();
    let probe = canvas(
        |b: Bounds<Pixels>, _, _| SPLIT_TOP.with(|t| t.set(f32::from(b.origin.y))),
        move |_, _, window, _| {
            if !SPLIT_DRAG.with(Cell::get) {
                return;
            }
            let w1 = weak.clone();
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble || !SPLIT_DRAG.with(Cell::get) {
                    return;
                }
                let h = (f32::from(ev.position.y) - SPLIT_TOP.with(Cell::get)) / phoenix_theme::zoom();
                set_split_height(Some(h.min(max).max(SPLIT_MIN_H)), false);
                let _ = w1.update(cx, |_, cx| cx.notify());
            });
            let w2 = weak.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble || !SPLIT_DRAG.with(Cell::get) {
                    return;
                }
                SPLIT_DRAG.with(|d| d.set(false));
                set_split_height(current_split_height(), true);
                let _ = w2.update(cx, |_, cx| cx.notify());
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();
    div().absolute().top_0().left_0().size_full().child(probe).child(
        div()
            .id("dm-call-resize")
            .absolute()
            .left_0()
            .w_full()
            .bottom(z(-2.))
            .h(z(4.))
            .cursor_ns_resize()
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                SPLIT_DRAG.with(|d| d.set(true));
                cx.stop_propagation();
            }),
    )
}

pub fn popped_out<H: 'static>(close: fn(&mut App), cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    div()
        .id("call-popped-out")
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(z(16.))
        .bg(col(idx::BLACK))
        .child(glyph(POPOUT, 40., col(idx::INTERACTIVE_TEXT_DEFAULT)))
        .child(div().text_size(z(16.)).font_weight(FontWeight::MEDIUM).text_color(col(idx::TEXT_STRONG)).child(t!("call.popped_out_notice")))
        .child(
            div()
                .id("call-bring-back")
                .px(z(16.))
                .py(z(8.))
                .rounded(z(8.))
                .bg(col(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
                .hover(|s| s.bg(col(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)))
                .text_size(z(14.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(col(idx::CONTROL_SECONDARY_TEXT_DEFAULT))
                .cursor_pointer()
                .child(t!("call.return_main"))
                .a11y_button(|| t!("call.return_main"))
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.defer(close);
                    cx.notify();
                })),
        )
}

fn chat_button<H: 'static>(id: &'static str, ch: Id, occlude: bool, cx: &mut Context<H>) -> impl IntoElement + use<H> {
    let open = chat_open(ch);
    div()
        .id(id)
        .when(occlude, |d| d.occlude())
        .size(z(24.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .tip(if open { t!("call.hide_chat") } else { t!("call.show_chat") })
        .child(named("chat", 24., col(if open { idx::INTERACTIVE_TEXT_ACTIVE } else { idx::INTERACTIVE_TEXT_DEFAULT })))
        .on_click(cx.listener(move |_, _, _, cx| {
            toggle_chat(ch);
            cx.notify();
        }))
}

pub fn chat_column(chat: AnyElement) -> gpui::Div {
    div()
        .flex()
        .bg(c(idx::BACKGROUND_BASE_LOWEST))
        .when(phoenix_theme::frame_borders(), |d| d.border_l_1().border_color(c(idx::APP_FRAME_BORDER)))
        .overflow_hidden()
        .child(div().w(z(CHAT_W)).h_full().flex().flex_col().child(chat))
}

pub fn top_bar<H: CallRoomHost>(app: &H, name: SharedString, selected: Option<(Id, bool)>, cx: &mut Context<H>) -> impl IntoElement + use<H> {
    let voice = app.voice_channel();
    let chat_ch = voice.unwrap_or(Id(0));
    let streamer = selected.filter(|s| s.1).map(|s| s.0);
    let stage = voice.filter(|c| crate::stage::stage_channel(app, *c).is_some());
    let me = app.me().id;
    div()
        .h(z(33.))
        .flex_none()
        .px(z(24.))
        .flex()
        .items_center()
        .gap(z(10.))
        .children(voice.map(|ch| named(header_icon(app, ch, stage.is_some()), 20., col(idx::CHANNEL_ICON))))
        .child(
            div()
                .when(stage.is_none() && streamer.is_none(), |d| d.flex_1())
                .min_w_0()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(col(idx::TEXT_STRONG))
                .text_ellipsis()
                .child(name),
        )
        .when_some(streamer.filter(|_| stage.is_none()), |d, owner| d.child(header_stream_title(app, owner)).child(div().flex_1()))
        .when_some(stage, |d, ch| d.children(header_summary(app, ch)).children(header_topic(app, ch, cx)).child(div().flex_1()))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(20.))
                .children(stage.and_then(|ch| audience_toggle(app, ch, cx)))
                .children(streamer.and_then(|o| header_viewers(app, &app.stream_key(o)?)))
                .children(streamer.and_then(|o| header_warning(o, me)))
                .children(streamer.map(|o| live_indicator(o, me)))
                .child(chat_button("call-chat", chat_ch, true, cx)),
        )
}

pub struct Lobby {
    pub ch: Id,
    pub icon: &'static str,
    pub header_name: AnyElement,
    pub title: AnyElement,
    pub names: Vec<String>,
    pub tiles: Vec<AnyElement>,
    pub can_connect: bool,
    pub chat: Option<AnyElement>,
}

pub fn lobby<H: 'static>(l: Lobby, on_join: fn(&mut H, Id, &mut Context<H>), cx: &mut Context<H>) -> AnyElement {
    let ch_id = l.ch;
    let can_connect = l.can_connect;
    let tiles_el = (!l.tiles.is_empty()).then(|| {
        let row = |slice: Vec<AnyElement>| div().flex().flex_row().items_center().justify_center().gap(z(8.)).children(slice);
        let mut tiles = l.tiles;
        let mut col_el = div().flex().flex_col().items_center().gap(z(8.)).mb(z(24.));
        if tiles.len() <= 3 {
            col_el = col_el.child(row(tiles));
        } else {
            let rest = tiles.split_off(3);
            col_el = col_el.child(row(tiles)).child(row(rest));
        }
        col_el
    });

    let header = div().flex_none().pt(z(8.)).pb(z(8.)).child(
        div()
            .h(z(33.))
            .px(z(24.))
            .flex()
            .items_center()
            .gap(z(10.))
            .child(named(l.icon, 20., col(idx::CHANNEL_ICON)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(z(16.))
                    .line_height(z(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(col(idx::TEXT_STRONG))
                    .text_ellipsis()
                    .child(l.header_name),
            )
            .child(chat_button("lobby-chat", ch_id, false, cx)),
    );

    let center = div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .px(z(24.))
        .children(tiles_el)
        .child(
            div()
                .my(z(8.))
                .max_w(gpui::relative(0.75))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(z(28.))
                .line_height(z(34.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(col(idx::TEXT_STRONG))
                .child(l.title),
        )
        .child(div().text_size(z(14.)).line_height(z(20.)).text_color(col(idx::TEXT_DEFAULT)).child(lobby_subtitle(&l.names)))
        .child(
            div()
                .id("lobby-join-voice")
                .mt(z(24.))
                .h(z(40.))
                .px(z(16.))
                .rounded(z(8.))
                .bg(col(idx::WHITE))
                .flex()
                .items_center()
                .justify_center()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(gpui::rgba(0x060607ff))
                .when(!can_connect, |d| d.opacity(0.5))
                .when(can_connect, |d| d.cursor_pointer().hover(|s| s.bg(gpui::rgba(0xe3e5e8ff))).a11y_button(|| if can_connect { t!("call.lobby_join") } else { t!("call.lobby_locked") }).on_click(cx.listener(move |a, _, _, cx| on_join(a, ch_id, cx))))
                .child(if can_connect { t!("call.lobby_join") } else { t!("call.lobby_locked") }),
        );

    let lobby = div()
        .id("voice-lobby")
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .when(phoenix_theme::frame_borders(), |d| d.border_t_1().border_color(col(idx::APP_FRAME_BORDER)))
        .child(gpui::img(gpui::ImageSource::Render(lobby_bg())).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Fill))
        .child(div().relative().size_full().flex().flex_col().child(header).child(center));

    div()
        .relative()
        .flex_1()
        .min_w_0()
        .size_full()
        .overflow_hidden()
        .flex()
        .flex_row()
        .bg(c(idx::BACKGROUND_BASE_LOWEST))
        .child(lobby)
        .when_some(l.chat, |d, chat| d.child(chat_column(chat).absolute().top_0().right_0().bottom_0().w(z(CHAT_W))))
        .into_any_element()
}

pub fn lobby_tile(user: Id, background: gpui::Background, avatar: AnyElement) -> AnyElement {
    div()
        .id(SharedString::from(format!("lobby-tile-{}", user.0)))
        .w(z(160.))
        .h(z(90.))
        .flex_none()
        .rounded(z(8.))
        .overflow_hidden()
        .bg(background)
        .flex()
        .items_center()
        .justify_center()
        .child(avatar)
        .into_any_element()
}
