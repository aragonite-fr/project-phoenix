use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, FontWeight, Hsla, IntoElement, MouseButton, ParentElement,
    Pixels, Point, SharedString, Styled, Window, div, prelude::*, px, svg,
};
use phoenix_backend::types::voice::{Quality, StatusKind, VoiceStatus};
use phoenix_backend::voice_flags::{channel_has_video, flags};
use phoenix_i18n::t;
use phoenix_model::Id;
use phoenix_settings_ui::slider::{DB_MIN, meter_bar, slider};
use phoenix_settings_ui::voice_video::{NoiseMode, cameras};
use phoenix_text::fonts::styled_name;
use phoenix_theme::icons::{self, lottie_icons::Lottie};
use phoenix_theme::{Palette, c, generated::idx, tok, z};
use phoenix_ui_kit::context_menu::{self, MenuItem};
use phoenix_ui_kit::icon::{Icon, icon};
use phoenix_ui_kit::tag::Tag as _;
use phoenix_ui_kit::tooltip::Tipped as _;
use phoenix_ui_kit::{focus_ring, hover, hover_icon};
use phoenix_voice_session::call::refresh_video_preferences;
use phoenix_voice_session::prefs::{self, PROFILE_STUDIO, prefs, update};
use phoenix_voice_session::soundboard::is_user_playing;

use crate::panel::*;
use crate::panel_host::VoicePanelHost;
use crate::panel_view::*;

fn tk(i: usize) -> Hsla {
    c(tok(i))
}

thread_local! {
    static USER_MENU: Cell<Option<(Id, Point<Pixels>)>> = const { Cell::new(None) };
    static POPOUT: Cell<Option<Tab>> = const { Cell::new(None) };
    static NOISE_POPOUT: Cell<Option<Id>> = const { Cell::new(None) };
    static NOISE_ANCHOR: Cell<Option<gpui::Bounds<Pixels>>> = const { Cell::new(None) };
    static AUDIO_MENU: RefCell<Option<AudioMenu>> = const { RefCell::new(None) };
    static AUDIO_FULL: Cell<bool> = const { Cell::new(false) };
    static AUDIO_GROUP: Cell<[Option<gpui::Bounds<Pixels>>; 2]> = const { Cell::new([None; 2]) };
    static CAMERA_MENU: RefCell<Option<(Point<Pixels>, Vec<String>)>> = const { RefCell::new(None) };
}

type AudioMenu = (Audio, Point<Pixels>, Vec<String>);

pub fn panel_button(
    id: impl Into<gpui::ElementId>,
    glyph: AnyElement,
    red: bool,
) -> gpui::Stateful<gpui::Div> {
    let id: gpui::ElementId = id.into();
    let key = hover::key(("panel-btn", id.to_string(), red));
    let (rest, hover) = if red {
        (tk(idx::OPACITY_RED_12), tk(idx::OPACITY_RED_24))
    } else {
        (
            gpui::transparent_black(),
            tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER),
        )
    };
    hover::track(div().id(id), key)
        .relative()
        .child(hover::fade_layer(key, rest, hover, 200, hover::EASE, 8.))
        .size(z(32.))
        .flex_none()
        .rounded(z(8.))
        .when(phoenix_theme::high_contrast(), |d| {
            d.border_1().border_color(if red {
                tk(idx::OPACITY_RED_52)
            } else {
                gpui::transparent_black()
            })
        })
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .group("panel-btn")
        .child(div().relative().child(glyph))
        .map(|d| focus_ring::ring_inset_edges(d, key, 8., -1., -1., 1., 1.))
}

pub fn panel_key(id: &str, red: bool) -> u64 {
    hover::key((
        "panel-btn",
        gpui::ElementId::from(SharedString::from(id.to_owned())).to_string(),
        red,
    ))
}

pub fn lottie_glyph(
    key: u64,
    kind: Lottie,
    on: bool,
    red: bool,
    fallback: impl FnOnce() -> AnyElement,
) -> AnyElement {
    let rest = tk(if red {
        idx::ICON_FEEDBACK_CRITICAL
    } else {
        idx::ICON_SUBTLE
    });
    let hover = if red {
        rest
    } else {
        tk(idx::INTERACTIVE_TEXT_HOVER)
    };
    hover_icon::icon(
        key,
        kind,
        on,
        20. * phoenix_theme::zoom(),
        (rest, hover),
        fallback,
    )
}

pub fn panel_glyph(i: Icon, red: bool) -> AnyElement {
    let g = icon(
        i,
        20. * phoenix_theme::zoom(),
        tk(if red {
            idx::ICON_FEEDBACK_CRITICAL
        } else {
            idx::ICON_SUBTLE
        }),
    );
    if red {
        g.into_any_element()
    } else {
        g.group_hover("panel-btn", |s| {
            s.text_color(tk(idx::INTERACTIVE_TEXT_HOVER))
        })
        .into_any_element()
    }
}

pub fn audio_button<H: VoicePanelHost>(
    kind: Audio,
    i: Icon,
    red: bool,
    tip: SharedString,
    on_click: impl Fn(&mut H, &mut Context<H>) + 'static,
    cx: &mut Context<H>,
) -> AnyElement {
    let group: SharedString = format!("audio-{kind:?}").into();
    let base = |d: gpui::Stateful<gpui::Div>| {
        d.h(z(32.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(red, |d| {
                d.bg(tk(idx::OPACITY_RED_12))
                    .hover(|s| s.bg(tk(idx::OPACITY_RED_24)))
            })
            .when(!red, |d| {
                d.group_hover(group.clone(), |s| s.bg(tk(idx::BACKGROUND_MOD_MUTED)))
                    .hover(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)))
            })
    };
    let open = AUDIO_MENU.with(|m| m.borrow().as_ref().is_some_and(|(k, _, _)| *k == kind));
    let hk = hover::key(("audio-btn", format!("{kind:?}")));
    let lottie = match kind {
        Audio::Mic => Lottie::Mute,
        Audio::Deafen => Lottie::Deafen,
    };
    div()
        .group(group.clone())
        .relative()
        .flex()
        .flex_none()
        .gap(z(1.))
        .child(
            gpui::canvas(
                move |b, _, _| {
                    AUDIO_GROUP.with(|g| {
                        let mut all = g.get();
                        all[kind as usize] = Some(b);
                        g.set(all);
                    })
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .child(
            base(hover::track(
                div().id(SharedString::from(format!("audio-btn-{kind:?}"))),
                hk,
            ))
            .when(phoenix_ui_kit::a11y::on(), |d| {
                d.role(gpui::Role::Switch)
                    .aria_label(match kind {
                        Audio::Mic => t!("a11y.mute"),
                        Audio::Deafen => t!("a11y.deafen"),
                    })
                    .aria_toggled(if red {
                        gpui::Toggled::True
                    } else {
                        gpui::Toggled::False
                    })
            })
            .w(z(32.))
            .rounded_l(z(8.))
            .node("button", move || match kind {
                Audio::Mic => "user-panel-mic".into(),
                Audio::Deafen => "user-panel-deafen".into(),
            })
            .child(lottie_glyph(hk, lottie, red, red, || panel_glyph(i, red)))
            .tip(tip)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |_, ev: &gpui::MouseDownEvent, _, cx| {
                    let at = AUDIO_GROUP
                        .with(|g| g.get()[kind as usize])
                        .map_or(ev.position, |b| gpui::point(b.origin.x, b.origin.y - z(4.)));
                    toggle_audio_menu(kind, at);
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |a, _, _, cx| on_click(a, cx))),
        )
        .child(
            base(div().id(SharedString::from(format!("audio-chev-{kind:?}"))))
                .when(phoenix_ui_kit::a11y::on(), |d| {
                    d.role(gpui::Role::Button).aria_label(match kind {
                        Audio::Mic => t!("voice.input_options"),
                        Audio::Deafen => t!("voice.output_options"),
                    })
                })
                .w(z(16.))
                .rounded_r(z(8.))
                .when(open && !red, |d| d.bg(tk(idx::BACKGROUND_MOD_MUTED)))
                .node("button", move || match kind {
                    Audio::Mic => "user-panel-mic-menu".into(),
                    Audio::Deafen => "user-panel-deafen-menu".into(),
                })
                .child(
                    gpui::svg()
                        .path(icons::path(if open { "chevron-up" } else { "chevron" }))
                        .size(z(16.))
                        .flex_none()
                        .text_color(tk(if red {
                            idx::ICON_FEEDBACK_CRITICAL
                        } else {
                            idx::ICON_SUBTLE
                        })),
                )
                .tip(match kind {
                    Audio::Mic => t!("voice.input_options"),
                    Audio::Deafen => t!("voice.output_options"),
                })
                .on_click(cx.listener(move |_, ev: &gpui::ClickEvent, _, cx| {
                    let at = AUDIO_GROUP
                        .with(|g| g.get()[kind as usize])
                        .map_or(ev.position(), |b| {
                            gpui::point(b.origin.x, b.origin.y - z(4.))
                        });
                    toggle_audio_menu(kind, at);
                    cx.notify();
                })),
        )
        .into_any_element()
}

pub fn toggle_audio_menu(kind: Audio, pos: Point<Pixels>) {
    let now = AUDIO_MENU.with(|m| m.borrow().as_ref().map(|(k, _, _)| *k));
    let next = (now != Some(kind)).then(|| {
        let (inputs, outputs) = phoenix_voice_session::call::devices();
        (kind, pos, if kind == Audio::Mic { inputs } else { outputs })
    });
    AUDIO_MENU.with(|m| *m.borrow_mut() = next);
    AUDIO_FULL.with(|f| f.set(false));
}

pub fn toggle_call_audio_menu(pos: Point<Pixels>) {
    toggle_audio_menu(Audio::Mic, pos);
    AUDIO_FULL.with(|f| f.set(true));
}

fn device_submenu(kind: Audio, devices: Vec<String>) -> MenuItem {
    let current = {
        let p = prefs().lock();
        if kind == Audio::Mic {
            p.input_device.clone()
        } else {
            p.output_device.clone()
        }
    };
    let mut list = vec![MenuItem::radio(
        t!("voice.default"),
        current.is_none(),
        move |_, _, _| {
            update(
                move |p| {
                    if kind == Audio::Mic {
                        p.input_device = None
                    } else {
                        p.output_device = None
                    }
                },
                true,
            )
        },
    )];
    for d in devices {
        let on = current.as_deref() == Some(d.as_str());
        let name = d.clone();
        list.push(MenuItem::radio(d, on, move |_, _, _| {
            let name = name.clone();
            update(
                move |p| {
                    if kind == Audio::Mic {
                        p.input_device = Some(name)
                    } else {
                        p.output_device = Some(name)
                    }
                },
                true,
            )
        }));
    }
    MenuItem::Submenu {
        label: if kind == Audio::Mic {
            t!("voice.input_device_menu")
        } else {
            t!("voice.output_device_menu")
        },
        items: list,
        icon: None,
        subtext: Some(
            current
                .map(Into::into)
                .unwrap_or_else(|| t!("voice.default")),
        ),
        danger: false,
        on_click: None,
    }
}

fn profile_submenu() -> MenuItem {
    let now = prefs().lock().audio_profile.min(2);
    let items = PROFILES
        .iter()
        .enumerate()
        .map(|(i, k)| {
            MenuItem::radio(t!(*k), now == i as u32, move |_, _, _| {
                update(move |p| p.audio_profile = i as u32, true)
            })
        })
        .collect();
    MenuItem::Submenu {
        label: t!("voice.input_profile_menu"),
        items,
        icon: None,
        subtext: Some(t!(PROFILES[now as usize])),
        danger: false,
        on_click: None,
    }
}

fn volume_row<H: VoicePanelHost>(kind: Audio, cx: &mut Context<H>) -> AnyElement {
    let vol_now = {
        let p = prefs().lock();
        if kind == Audio::Mic {
            p.input_volume
        } else {
            p.output_volume
        }
    };
    let max = if kind == Audio::Mic { 100 } else { 200 };
    let frac = (vol_now as f32 / max as f32).clamp(0., 1.);
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .p(z(8.))
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(tk(idx::TEXT_STRONG))
                .child(if kind == Audio::Mic {
                    t!("voice.input_volume_menu")
                } else {
                    t!("voice.output_volume_menu")
                }),
        )
        .child(div().px(z(8.)).mt(z(-4.)).child(slider(
            if kind == Audio::Mic {
                "menu-input-volume"
            } else {
                "menu-output-volume"
            },
            frac,
            format!("{vol_now}%").into(),
            Some((
                tok(idx::SLIDER_INDICATOR_BACKGROUND),
                tok(idx::SLIDER_TRACK_BACKGROUND),
            )),
            Rc::new(move |_, f, done, _| {
                let v = (f * max as f32).round() as u32;
                update(
                    move |p| {
                        if kind == Audio::Mic {
                            p.input_volume = v
                        } else {
                            p.output_volume = v
                        }
                    },
                    done,
                );
            }),
            cx,
        )))
        .pb(z(4.))
        .into_any_element()
}

fn meter_row<H: VoicePanelHost>() -> AnyElement {
    let level = H::live_level();
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .p(z(8.))
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(tk(idx::TEXT_STRONG))
                .child(t!("voice.input_level_menu")),
        )
        .child(
            div()
                .mt(z(-4.))
                .mx(z(6.))
                .mb(z(16.))
                .flex()
                .child(meter_bar(
                    level.map_or(DB_MIN, |(db, _)| db),
                    level.is_some(),
                    28.,
                    idx::BACKGROUND_SURFACE_HIGHER,
                )),
        )
        .when(level.is_some(), |d| {
            d.child(gpui::canvas(|_, _, _| {}, |_, _, w, _| w.request_animation_frame()).size_0())
        })
        .into_any_element()
}

pub fn toggle_camera_menu(pos: Point<Pixels>) {
    let open = CAMERA_MENU.with(|m| m.borrow().is_some());
    let next = (!open).then(|| (pos, cameras()));
    CAMERA_MENU.with(|m| *m.borrow_mut() = next);
}

pub fn camera_menu_open() -> bool {
    CAMERA_MENU.with(|m| m.borrow().is_some())
}

fn camera_menu<H: VoicePanelHost>(
    pos: Point<Pixels>,
    cams: Vec<String>,
    cx: &mut Context<H>,
) -> AnyElement {
    let e = cx.entity();
    let dismiss: context_menu::Dismiss = Rc::new(move |_: &mut Window, cx: &mut App| {
        CAMERA_MENU.with(|m| *m.borrow_mut() = None);
        e.update(cx, |_, cx| cx.notify());
    });
    let current = prefs().lock().camera_device.clone();
    let on = picked_camera(&cams, current.as_deref());
    let mut items: Vec<MenuItem> = Vec::new();
    if cams.is_empty() {
        items.push(MenuItem::disabled(t!("voice.no_video"), None));
    }
    for (i, name) in cams.into_iter().enumerate() {
        let e = cx.entity();
        let pick = name.clone();
        items.push(MenuItem::radio(
            name,
            on == Some(i),
            move |_, _, cx: &mut App| {
                CAMERA_MENU.with(|m| *m.borrow_mut() = None);
                let pick = pick.clone();
                update(|p| p.camera_device = Some(pick.clone()), true);
                e.update(cx, |a, cx| {
                    a.set_camera_device(pick);
                    cx.notify();
                });
            },
        ));
    }
    items.push(MenuItem::Separator);
    let e = cx.entity();
    items.push(MenuItem::action(
        t!("voice.video_settings"),
        Some(icons::path("gear")),
        move |_, _, cx| {
            CAMERA_MENU.with(|m| *m.borrow_mut() = None);
            e.update(cx, |a, cx| {
                a.open_voice_settings(cx);
            });
        },
    ));
    context_menu::render_anchored(
        pos - gpui::point(px(0.), px(12.)),
        gpui::Anchor::BottomLeft,
        items,
        dismiss,
    )
}

pub fn audio_menu_open(kind: Audio) -> bool {
    AUDIO_MENU.with(|m| m.borrow().as_ref().is_some_and(|(k, _, _)| *k == kind))
}

fn audio_menu<H: VoicePanelHost>(
    kind: Audio,
    pos: Point<Pixels>,
    devices: Vec<String>,
    deafened: bool,
    in_voice: bool,
    cx: &mut Context<H>,
) -> AnyElement {
    let e = cx.entity();
    let dismiss: context_menu::Dismiss = Rc::new(move |_: &mut Window, cx: &mut App| {
        AUDIO_MENU.with(|m| *m.borrow_mut() = None);
        e.update(cx, |_, cx| cx.notify());
    });
    let full = kind == Audio::Mic && AUDIO_FULL.with(Cell::get);
    let e = cx.entity();
    let ptt = (kind == Audio::Mic).then(|| {
        let p = prefs().lock();
        p.ptt_key.as_ref().map(|_| {
            (
                p.input_mode == prefs::InputMode::PushToTalk,
                p.audio_profile == PROFILE_STUDIO,
            )
        })
    });
    let mut items = vec![device_submenu(kind, devices)];
    if kind == Audio::Mic {
        items.push(profile_submenu());
    }
    if full {
        items.push(device_submenu(
            Audio::Deafen,
            phoenix_voice_session::call::devices().1,
        ));
    }
    items.push(MenuItem::Separator);
    items.push(MenuItem::Custom(volume_row(kind, cx)));
    if full || (kind == Audio::Mic && in_voice) {
        items.push(MenuItem::Custom(meter_row::<H>()));
    }
    if full {
        items.push(MenuItem::Custom(volume_row(Audio::Deafen, cx)));
    }
    items.push(MenuItem::Separator);
    if let Some(Some((on, studio))) = ptt {
        if studio {
            items.push(MenuItem::Disabled {
                label: t!("voice.ptt_menu"),
                icon: None,
            });
        } else {
            items.push(MenuItem::check(t!("voice.ptt_menu"), on, move |_, _, _| {
                update(move |p| p.input_mode = ptt_toggled(on), true)
            }));
        }
    }
    if full {
        let d = cx.entity();
        items.push(MenuItem::check(
            t!("voice.deafen"),
            deafened,
            move |_, _, cx: &mut App| {
                d.update(cx, |a, cx| {
                    a.toggle_self_deafen();
                    cx.notify();
                })
            },
        ));
    }
    items.push(MenuItem::action(
        t!("voice.voice_settings"),
        Some(icons::path("gear")),
        move |_, _, cx| {
            AUDIO_MENU.with(|m| *m.borrow_mut() = None);
            e.update(cx, |a, cx| {
                a.open_voice_settings(cx);
            });
        },
    ));
    if full {
        return context_menu::render_anchored(
            pos - gpui::point(px(0.), px(8.)),
            gpui::Anchor::BottomCenter,
            items,
            dismiss,
        );
    }
    context_menu::render_anchored(pos, gpui::Anchor::BottomLeft, items, dismiss)
}

fn toggle_advanced_noise_suppression(p: &mut prefs::VoicePrefs) {
    if p.audio_profile == prefs::PROFILE_CUSTOM {
        let next = if NoiseMode::effective(p) == NoiseMode::Rnnoise {
            NoiseMode::Standard
        } else {
            NoiseMode::Rnnoise
        };
        next.apply(p);
    }
}

pub fn ptt_toggled(on: bool) -> prefs::InputMode {
    use prefs::InputMode;
    if on {
        InputMode::VoiceActivity
    } else {
        InputMode::PushToTalk
    }
}

fn action_button<H: VoicePanelHost>(
    id: &'static str,
    path: &'static str,
    label: SharedString,
    cx: &mut Context<H>,
) -> impl IntoElement {
    let hk = hover::key(id);
    let spoken = label.clone();
    let fg = tk(idx::CONTROL_SECONDARY_TEXT_DEFAULT);
    hover::track(div().id(id), hk)
        .flex_1()
        .min_w_0()
        .h(z(32.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(Palette::BORDER_MUTED))
        .bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
        .node("button", || id.into())
        .hover(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .child(hover_icon::icon(
            hk,
            Lottie::Activities,
            false,
            20. * phoenix_theme::zoom(),
            (fg, fg),
            || asset_icon(path, 20. * phoenix_theme::zoom(), fg).into_any_element(),
        ))
        .tip(label)
        .a11y_button(|| spoken.clone())
        .on_click(cx.listener(move |a, _, _, cx| {
            hover_icon::clicked(hk);
            a.open_activities(cx)
        }))
}

fn camera_button<H: VoicePanelHost>(app: &H, cx: &mut Context<H>) -> impl IntoElement {
    let on = flags(app.me().id).video;
    let (bg, hover, fg) = if on {
        (
            tk(idx::OPACITY_GREEN_12),
            tk(idx::OPACITY_GREEN_24),
            tk(idx::GREEN_300),
        )
    } else {
        (
            tk(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT),
            tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER),
            tk(idx::CONTROL_SECONDARY_TEXT_DEFAULT),
        )
    };
    let hk = hover::key("voice-camera");
    hover::track(div().id("voice-camera"), hk)
        .flex_1()
        .min_w_0()
        .h(z(32.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(Palette::BORDER_MUTED))
        .bg(bg)
        .node(if on { "button-on" } else { "button" }, || "voice-camera".into())
        .hover(move |s| s.bg(hover))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .child(hover_icon::icon(
            hk,
            Lottie::Camera,
            on,
            20. * phoenix_theme::zoom(),
            (fg, fg),
            || {
                asset_icon(
                    if on {
                        CAMERA
                    } else {
                        "icons/call/camera-off.svg"
                    },
                    20. * phoenix_theme::zoom(),
                    fg,
                )
                .into_any_element()
            },
        ))
        .tip(if on {
            t!("voice.camera_off")
        } else {
            t!("voice.camera_on")
        })
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|_, ev: &gpui::MouseDownEvent, _, cx| {
                toggle_camera_menu(ev.position);
                cx.notify();
            }),
        )
        .a11y_button(|| if on { t!("voice.camera_off") } else { t!("voice.camera_on") })
        .on_click(cx.listener(move |a, _, _, cx| {
            a.set_camera(!on, cx);
        }))
}

fn screen_button<H: VoicePanelHost>(app: &H, cx: &mut Context<H>) -> impl IntoElement {
    let on = crate::go_live::live(app);
    let (bg, hover, fg) = if on {
        (
            tk(idx::OPACITY_GREEN_12),
            tk(idx::OPACITY_GREEN_24),
            tk(idx::GREEN_300),
        )
    } else {
        (
            tk(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT),
            tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER),
            tk(idx::CONTROL_SECONDARY_TEXT_DEFAULT),
        )
    };
    let hk = hover::key("voice-screen");
    hover::track(div().id("voice-screen"), hk)
        .flex_1()
        .min_w_0()
        .h(z(32.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(Palette::BORDER_MUTED))
        .bg(bg)
        .node(if on { "button-on" } else { "button" }, || "voice-screen".into())
        .hover(move |s| s.bg(hover))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .child(hover_icon::icon(
            hk,
            Lottie::Stream,
            on,
            20. * phoenix_theme::zoom(),
            (fg, fg),
            || asset_icon(SCREEN, 20. * phoenix_theme::zoom(), fg).into_any_element(),
        ))
        .tip(crate::go_live::label(app))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |_, _, _, cx| {
                if on {
                    crate::call_menus::toggle(crate::call_menus::TrayMenu::Streams);
                    cx.notify();
                }
            }),
        )
        .a11y_button(|| crate::go_live::label(app))
        .on_click(cx.listener(|a, _, _, cx| a.toggle_go_live(cx)))
}

pub fn self_speaking_ring<H: VoicePanelHost>(app: &H) -> Option<AnyElement> {
    app.voice_channel()?;
    let me = app.me().id;
    let soundboard = is_user_playing(me);
    self_ring_inset(app.voice().is_speaking(me), soundboard)
        .map(|inset| self_speaking_overlay(inset, soundboard))
}

pub fn voice_panel<H: VoicePanelHost>(app: &H, cx: &mut Context<H>) -> impl IntoElement {
    let ch = app.voice_channel().and_then(|v| app.channel(v));
    let guild = ch
        .and_then(|c| c.guild)
        .and_then(|g| app.guild(g))
        .map(|g| g.name.clone())
        .unwrap_or_default();
    let name = ch
        .map(|c| app.channel_label(c).to_string())
        .unwrap_or_default();
    let label: SharedString = if guild.is_empty() {
        name.into()
    } else {
        format!("{name} / {guild}").into()
    };
    let v = app.voice();
    const OK: (usize, usize) = (
        idx::TEXT_FEEDBACK_POSITIVE,
        idx::BACKGROUND_FEEDBACK_MOD_POSITIVE,
    );
    const WARN: (usize, usize) = (
        idx::TEXT_FEEDBACK_WARNING,
        idx::BACKGROUND_FEEDBACK_MOD_WARNING,
    );
    const BAD: (usize, usize) = (
        idx::TEXT_FEEDBACK_CRITICAL,
        idx::BACKGROUND_FEEDBACK_MOD_CRITICAL,
    );
    let (key, kind) = v.status.label(channel_has_video(
        ch.map_or(&[][..], |c| app.call_members(c)),
    ));
    let title = t!(key);
    let (fg, bg) = match kind {
        StatusKind::Connected => match v.quality() {
            Quality::Fair => WARN,
            Quality::Bad => BAD,
            _ => OK,
        },
        StatusKind::Connecting => WARN,
        StatusKind::Error => BAD,
    };
    let color = tk(fg);
    let ping: SharedString = match (v.ping_ms, &v.last_error) {
        (_, Some(e)) if matches!(v.status, VoiceStatus::Failed | VoiceStatus::NoRoute) => {
            e.clone().into()
        }
        (Some(p), _) => t!("voice.ping", p = p),
        (None, _) => t!("voice.waiting_server"),
    };
    let noise = NoiseMode::effective(&prefs().lock()) == NoiseMode::Rnnoise;
    let noise_available = voice_status_has_noise_popout(app);
    let noise_open = noise_popout_open(app);
    let enlarge = app.enlarge_targets(cx);
    let bx = panel_box(enlarge);
    let rtc_channel = app.voice_channel();
    let entity = cx.entity();
    let states: Vec<AnyElement> = if app.local_prefs().flag(SHOW_VOICE_STATES, false) {
        ch.map(|c| c.voice_users.clone())
            .unwrap_or_default()
            .into_iter()
            .map(|u| voice_user_row(app, &entity, u))
            .collect()
    } else {
        Vec::new()
    };
    div()
        .id("rtc-panel")
        .on_mouse_down(gpui::MouseButton::Right, move |ev, w, cx| {
            if let Some(id) = rtc_channel {
                cx.stop_propagation();
                H::open_rtc_channel_menu(id, ev.position, w);
            }
        })
        .flex_none()
        .border_b_1()
        .border_color(c(Palette::BORDER_MUTED))
        .px(z(panel_pad()))
        .pt(z(bx.pad_top))
        .pb(z(bx.pad_bottom))
        .flex()
        .flex_col()
        .gap(z(bx.gap))
        .node("region", || "rtc-panel".into())
        .child(
            div()
                .when(!enlarge, |d| d.h(z(32.)).items_center())
                .when(enlarge, |d| d.items_start())
                .flex()
                .gap(z(10.))
                .child(
                    div()
                        .id("voice-status")
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .when(!enlarge, |d| d.items_center())
                        .when(enlarge, |d| d.items_start())
                        .gap(z(8.))
                        .cursor_pointer()
                        .node("button", || "voice-status".into())
                        .tooltip(move |window, cx| {
                            gpui_component::tooltip::Tooltip::new(ping.clone()).build(window, cx)
                        })
                        .a11y_button(|| t!("a11y.voice_status"))
                        .on_click(cx.listener(|_, _, _, cx| {
                            POPOUT.with(|p| {
                                p.set(if p.get().is_some() {
                                    None
                                } else {
                                    Some(Tab::Connection)
                                })
                            });
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex_none()
                                .mt(z(bx.ping_top))
                                .node("img", || "voice-ping".into())
                                .child(large_ping(v.quality(), tk(bg))),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .mt(z(bx.label_top))
                                .when(enlarge, |d| d.pb(z(1.)))
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .h(z(bx.label_h))
                                        .pt(z(bx.label_h - 20.))
                                        .node("text", || "voice-status-title".into())
                                        .text_size(z(16.))
                                        .line_height(z(20.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(color)
                                        .flex()
                                        .items_center()
                                        .gap(z(4.))
                                        .child(div().min_w_0().text_ellipsis().child(title)),
                                )
                                .child(
                                    div()
                                        .id("voice-channel-link")
                                        .debug_selector(|| "voice-channel-link".to_owned())
                                        .text_size(z(12.))
                                        .line_height(z(16.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(c(Palette::TEXT_MUTED))
                                        .text_ellipsis()
                                        .hover(|s| s.underline())
                                        .node("link", || "voice-channel-link".into())
                                        .a11y_named(gpui::Role::Link, || label.clone())
                                        .on_click(cx.listener(|a, _, _, cx| {
                                            cx.stop_propagation();
                                            a.open_voice_channel(cx);
                                        }))
                                        .child(label),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .mt(z(bx.buttons_top))
                        .gap(z(4.))
                        .child(
                            panel_button(
                                "voice-noise",
                                lottie_glyph(
                                    panel_key("voice-noise", false),
                                    Lottie::Krisp,
                                    noise,
                                    false,
                                    || {
                                        asset_icon(
                                            if noise { NOISE } else { NOISE_OFF },
                                            20. * phoenix_theme::zoom(),
                                            tk(idx::ICON_SUBTLE),
                                        )
                                        .into_any_element()
                                    },
                                ),
                                false,
                            )
                            .node("button", || "voice-noise".into())
                            .when(noise_available, |button| {
                                button
                                    .role(gpui::Role::Button)
                                    .aria_label(t!("voice.noise"))
                                    .aria_expanded(noise_open)
                                    .child(
                                        gpui::canvas(
                                            |bounds, window, _| {
                                                let previous = NOISE_ANCHOR
                                                    .with(|anchor| anchor.replace(Some(bounds)));
                                                if previous != Some(bounds)
                                                    && NOISE_POPOUT.with(Cell::get).is_some()
                                                {
                                                    window.on_next_frame(|window, _| {
                                                        window.refresh()
                                                    });
                                                }
                                            },
                                            |_, _, _, _| {},
                                        )
                                        .absolute()
                                        .size_full(),
                                    )
                                    .tip(t!("voice.noise"))
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        if !close_noise_popout::<H>()
                                            && voice_status_has_noise_popout(app)
                                        {
                                            POPOUT.with(|open| open.set(None));
                                            NOISE_POPOUT.with(|open| open.set(app.voice_channel()));
                                        }
                                        cx.notify();
                                    }))
                            })
                            .when(!noise_available, |button| {
                                button.cursor(gpui::CursorStyle::OperationNotAllowed)
                            }),
                        )
                        .child(
                            panel_button(
                                "hangup",
                                lottie_glyph(
                                    panel_key("hangup", false),
                                    Lottie::Disconnect,
                                    false,
                                    false,
                                    || panel_glyph(Icon::PhoneHangup, false),
                                ),
                                false,
                            )
                            .node("button", || "voice-disconnect".into())
                            .tip(t!("voice.disconnect"))
                            .a11y_button(|| t!("voice.disconnect"))
                            .on_click(cx.listener(|a, _, _, cx| a.leave_voice(cx))),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .gap(z(phoenix_theme::space::xs()))
                .node("toolbar", || "voice-actions".into())
                .child(camera_button(app, cx))
                .child(screen_button(app, cx))
                .child(action_button(
                    "voice-activity",
                    ACTIVITY,
                    t!("voice.start_activity"),
                    cx,
                ))
                .child(app.soundboard_button(cx)),
        )
        .when(!states.is_empty(), |d| {
            d.child(div().flex().flex_col().children(states))
        })
}

pub fn voice_user_row<H: VoicePanelHost>(app: &H, entity: &Entity<H>, user: Id) -> AnyElement {
    let u = app.user(user);
    let me = user == app.me().id;
    let in_call = app.voice_channel().is_some_and(|ch| {
        app.channel(ch)
            .is_some_and(|c| app.call_members(c).contains(&user))
    });
    let local_muted = !me && prefs().lock().user(user).muted;
    let speaking = app.voice().is_speaking(user) && !local_muted;
    let mut f = flags(user);
    if me && app.voice().status != VoiceStatus::Idle {
        f.self_mute = app.vc().mic_muted;
        f.self_deaf = app.vc().deafened;
    }
    let state = tk(idx::CHANNELS_DEFAULT);
    let red = tk(idx::ICON_FEEDBACK_CRITICAL);
    let tag = u.and_then(|u| u.tag.clone());
    let e2 = entity.clone();
    let selected = app.profile_popout_user() == Some(user);
    let guild = app.selected_guild();
    let name_color = if speaking || selected {
        tk(idx::INTERACTIVE_TEXT_ACTIVE)
    } else {
        state
    };
    div()
        .id(("voice-user-row", user.0))
        .a11y_button(|| u.map(|u| u.display_name.clone()).unwrap_or_default())
        .group("voice-user-row")
        .cursor_pointer()
        .child(
            gpui::canvas(move |b, _, _| H::voice_row_record(user, b), |_, _, _, _| {})
                .absolute()
                .size_full(),
        )
        .ml(z(38.))
        .mr(z(8.))
        .h(z(32.))
        .px(z(10.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .gap(z(8.))
        .relative()
        .when(selected, |d| d.bg(tk(idx::INTERACTIVE_BACKGROUND_SELECTED)))
        .when(!selected, |d| {
            d.hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
        })
        .active(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
        .on_click(move |ev, window, cx| {
            let at = H::voice_row_anchor(user, ev.position());
            e2.update(cx, |a, cx| a.open_profile_at(user, guild, at, window, cx));
        })
        .on_hover({
            let e = entity.clone();
            move |h: &bool, _, cx| H::voice_row_hovered(&e, user, *h, cx)
        })
        .children(app.voice_row_stream_preview(user, entity.clone()))
        .child(speaking_ring_alpha(
            H::speaking_avatar(u, 24., Some(32), speaking),
            24.,
            speaking_alpha(speaking || is_user_playing(user)),
            is_user_playing(user),
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .child(
                    styled_name(
                        div()
                            .min_w_0()
                            .text_size(z(14.))
                            .line_height(z(18.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(name_color)
                            .group_hover("voice-user-row", |s| {
                                s.text_color(tk(idx::INTERACTIVE_TEXT_HOVER))
                            })
                            .text_ellipsis(),
                        u,
                        false,
                    )
                    .child(app.voice_user_label(user)),
                )
                .when_some(tag, |d, t| d.child(server_tag(&t, 12.))),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(z(4.))
                .when(f.video, |d| d.child(asset_icon(VIDEO, 16., state)))
                .when(local_muted, |d| {
                    d.child(
                        svg()
                            .path(icons::path("mic-deny"))
                            .size(z(16.))
                            .flex_none()
                            .text_color(red),
                    )
                })
                .when(f.server_mute && !local_muted, |d| {
                    d.child(
                        svg()
                            .path(icons::path("mic-deny"))
                            .size(z(16.))
                            .flex_none()
                            .text_color(red),
                    )
                })
                .when(
                    (f.self_mute || f.self_deaf) && !f.server_mute && !local_muted,
                    |d| d.child(icon(Icon::MicOff, 16., state)),
                )
                .when(f.server_deaf, |d| {
                    d.child(
                        svg()
                            .path(icons::path("headphones-deny"))
                            .size(z(16.))
                            .flex_none()
                            .text_color(red),
                    )
                })
                .when(f.self_deaf && !f.server_deaf, |d| {
                    d.child(icon(Icon::HeadphonesOff, 16., state))
                })
                .when(f.stream, |d| {
                    d.child(
                        div()
                            .h(z(16.))
                            .px(z(8.))
                            .rounded_full()
                            .bg(tk(idx::BACKGROUND_FEEDBACK_NOTIFICATION))
                            .flex()
                            .items_center()
                            .text_size(z(12.))
                            .line_height(z(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::white())
                            .child(t!("voice.live")),
                    )
                }),
        )
        .child(
            div()
                .id(("voice-row-opts", user.0))
                .hidden()
                .group_hover("voice-user-row", |s| s.flex())
                .child(H::voice_row_options(user, guild, in_call)),
        )
        .on_mouse_down(MouseButton::Right, move |ev, window, cx| {
            cx.stop_propagation();
            H::open_user_context_menu(user, guild, ev.position, window);
        })
        .into_any_element()
}

fn check_row<H: VoicePanelHost>(
    label: SharedString,
    on: bool,
    f: impl Fn(&mut H) + 'static,
    cx: &mut Context<H>,
) -> MenuItem {
    let e = cx.entity();
    MenuItem::check(label, on, move |_, _, cx: &mut App| {
        e.update(cx, |a, cx| {
            f(a);
            cx.notify();
        })
    })
}

pub fn user_menu_items<H: VoicePanelHost>(
    app: &H,
    user: Id,
    tile: bool,
    cx: &mut Context<H>,
) -> Vec<MenuItem> {
    let mut items = Vec::new();
    if user == app.me().id {
        items.push(check_row(
            t!("voice.mute"),
            app.vc().mic_muted,
            |a| {
                a.toggle_self_mute();
            },
            cx,
        ));
        items.push(check_row(
            t!("voice.deafen"),
            app.vc().deafened,
            |a| {
                a.toggle_self_deafen();
            },
            cx,
        ));
        let e = cx.entity();
        items.push(MenuItem::Separator);
        items.push(MenuItem::action(
            t!("voice.voice_settings"),
            None,
            move |_, _, cx| {
                e.update(cx, |a, cx| {
                    a.open_voice_settings(cx);
                });
            },
        ));
        return items;
    }
    let ua = prefs().lock().user(user);
    let vol = ua.volume;
    items.push(MenuItem::Custom(
        div()
            .px(z(8.))
            .py(z(6.))
            .flex()
            .flex_col()
            .gap(z(8.))
            .child(
                div()
                    .text_size(z(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tk(idx::TEXT_DEFAULT))
                    .child(t!("voice.user_volume")),
            )
            .child(slider(
                "user-volume",
                vol as f32 / 200.,
                format!("{vol}%").into(),
                None,
                Rc::new(move |_, f, done, _| {
                    let v = (f * 200.).round() as u32;
                    update(move |p| p.users.entry(user.0).or_default().volume = v, done);
                }),
                cx,
            ))
            .into_any_element(),
    ));
    items.push(MenuItem::Separator);
    items.push(check_row(
        t!("voice.mute"),
        ua.muted,
        move |_| {
            update(
                |p| {
                    let u = p.users.entry(user.0).or_default();
                    u.muted = !u.muted;
                },
                true,
            );
        },
        cx,
    ));
    items.push(check_row(
        t!("voice.mute_soundboard"),
        ua.soundboard_muted,
        move |_| {
            update(
                |p| {
                    let u = p.users.entry(user.0).or_default();
                    u.soundboard_muted = !u.soundboard_muted;
                },
                true,
            );
        },
        cx,
    ));
    items.push(check_row(
        t!("voice.disable_video"),
        ua.video_disabled,
        move |_| {
            update(
                |p| {
                    let u = p.users.entry(user.0).or_default();
                    u.video_disabled = !u.video_disabled;
                },
                true,
            );
            refresh_video_preferences();
        },
        cx,
    ));
    if let Some(channel) = app.voice_channel()
        && app
            .channel(channel)
            .is_some_and(|ch| ch.voice_users.contains(&user))
    {
        if app.voice().e2ee && app.voice().privacy_code.is_some() {
            let entity = cx.entity();
            items.push(MenuItem::action(
                t!("voice.show_call_code"),
                None,
                move |_, _, cx| {
                    POPOUT.with(|p| p.set(Some(Tab::Privacy)));
                    entity.update(cx, |_, cx| cx.notify());
                },
            ));
        }
        if tile {
            let entity = cx.entity();
            let focused = matches!(crate::call::focus(), crate::call::Focus::Tile(u, false) if u == user);
            let label = if focused { t!("voice.unfocus_participant") } else { t!("voice.focus_participant") };
            items.push(MenuItem::action(label, None, move |_, _, cx| {
                entity.update(cx, |app, cx| {
                    if focused {
                        crate::call::set_focus(crate::call::Focus::Grid);
                        cx.notify();
                    } else if app.voice_channel() == Some(channel) {
                        app.focus_call_tile(channel, user, cx);
                    }
                });
            }));
        }
    }
    items
}

fn user_menu<H: VoicePanelHost>(
    app: &H,
    user: Id,
    pos: Point<Pixels>,
    cx: &mut Context<H>,
) -> AnyElement {
    let e = cx.entity();
    let dismiss: context_menu::Dismiss = Rc::new(move |_: &mut Window, cx: &mut App| {
        USER_MENU.with(|m| m.set(None));
        e.update(cx, |_, cx| cx.notify());
    });
    context_menu::render(pos, user_menu_items(app, user, false, cx), dismiss)
}

fn voice_status_has_noise_popout<H: VoicePanelHost>(app: &H) -> bool {
    app.voice_channel().is_some()
        && app.voice().status == VoiceStatus::Connected
        && app.settings().is_none()
}

pub fn noise_popout_open<H: VoicePanelHost>(app: &H) -> bool {
    voice_status_has_noise_popout(app) && NOISE_POPOUT.with(Cell::get) == app.voice_channel()
}

fn close_noise_popout<H: VoicePanelHost>() -> bool {
    let was_open = NOISE_POPOUT.with(|open| open.take().is_some());
    if was_open {
        H::stop_quick_mic_test();
    }
    was_open
}

fn noise_popout<H: VoicePanelHost>(
    anchor: gpui::Bounds<Pixels>,
    cx: &mut Context<H>,
) -> AnyElement {
    use prefs::{PROFILE_CUSTOM, PROFILE_ISOLATION};

    let (mode, profile) = {
        let p = prefs().lock();
        (NoiseMode::effective(&p), p.audio_profile)
    };
    let on = mode == NoiseMode::Rnnoise;
    let editable = profile == PROFILE_CUSTOM;
    let switch_description = match profile {
        PROFILE_ISOLATION => t!("voice.noise_by_iso"),
        PROFILE_STUDIO => t!("voice.noise_by_studio"),
        _ => t!("voice.noise_quick_switch_note"),
    };
    let chrome = div()
        .id("voice-noise-popout")
        .w(z(276.))
        .p(z(16.))
        .rounded(z(8.))
        .bg(c(Palette::BG_FLOATING))
        .shadow_lg()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(8.))
                .child(
                    div()
                        .flex_1()
                        .text_size(z(14.))
                        .line_height(z(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tk(idx::TEXT_STRONG))
                        .when(!editable, |d| d.opacity(0.5))
                        .child(t!("voice.noise")),
                )
                .child(
                    phoenix_ui_kit::controls::switch("voice-noise-switch", on)
                        .role(gpui::Role::Switch)
                        .aria_label(t!("voice.noise_krisp"))
                        .aria_description(switch_description.clone())
                        .aria_toggled(if on {
                            gpui::Toggled::True
                        } else {
                            gpui::Toggled::False
                        })
                        .tip(switch_description)
                        .when(!editable, |switch| {
                            switch
                                .opacity(0.5)
                                .cursor(gpui::CursorStyle::OperationNotAllowed)
                        })
                        .when(editable, |switch| {
                            focus_ring::ring(switch, hover::key("voice-noise-switch"), 16.)
                                .on_click(cx.listener(|_, _, _, cx| {
                                    update(toggle_advanced_noise_suppression, true);
                                    cx.notify();
                                }))
                        }),
                ),
        )
        .child(
            div()
                .text_size(z(14.))
                .line_height(z(18.))
                .child(t!("voice.noise_quick_intro")),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(z(12.))
                .child(
                    div()
                        .text_size(z(14.))
                        .line_height(z(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t!("voice.quick_mic_title")),
                )
                .child(H::quick_mic_test(cx)),
        )
        .child(
            div()
                .pt(z(4.))
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(
                    div()
                        .text_size(z(14.))
                        .line_height(z(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t!("voice.noise_quick_mode")),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .id("voice-noise-wordmark")
                                .flex()
                                .items_center()
                                .h(z(24.))
                                .aria_label(t!("voice.noise_krisp"))
                                .aria_description(t!("voice.noise_krisp_engine"))
                                .child(
                                    svg()
                                        .path(KRISP_WORDMARK)
                                        .w(z(42.))
                                        .h(z(20.))
                                        .text_color(tk(idx::TEXT_STRONG)),
                                )
                                .tip(t!("voice.noise_krisp_engine")),
                        )
                        .child(
                            focus_ring::ring(
                                div().id("voice-noise-learn-more"),
                                hover::key("voice-noise-learn-more"),
                                4.,
                            )
                            .role(gpui::Role::Link)
                            .text_size(z(13.))
                            .line_height(z(18.))
                            .text_color(tk(idx::TEXT_LINK))
                            .cursor_pointer()
                            .hover(|d| d.underline())
                            .child(t!("voice.noise_quick_learn"))
                            .a11y_named(gpui::Role::Link, || t!("voice.noise_quick_learn"))
                            .on_click(|_, _, cx| cx.open_url("https://krisp.ai/discord/")),
                        ),
                ),
        );
    let close = cx.listener(|_, _, _, cx| {
        close_noise_popout::<H>();
        cx.notify();
    });
    gpui::deferred(
        div()
            .id("voice-noise-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .on_mouse_down(MouseButton::Left, close)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|_, _, _, cx| {
                    close_noise_popout::<H>();
                    cx.notify();
                }),
            )
            .child(
                gpui::anchored()
                    .attach(anchor, gpui::Anchor::TopCenter)
                    .anchor(gpui::Anchor::BottomCenter)
                    .offset(gpui::point(px(0.), z(-8.)))
                    .snap_to_window_with_margin(z(8.))
                    .child(chrome),
            ),
    )
    .with_priority(4)
    .into_any_element()
}

fn popout<H: VoicePanelHost>(app: &H, tab: Tab, cx: &mut Context<H>) -> AnyElement {
    let tab_button = |id: &'static str, label: SharedString, t: Tab, cx: &mut Context<H>| {
        let spoken = label.clone();
        let sel = t == tab;
        div()
            .id(id)
            .pb(z(6.))
            .border_b_2()
            .border_color(if sel {
                c(Palette::BLURPLE)
            } else {
                gpui::transparent_black()
            })
            .cursor_pointer()
            .text_size(z(14.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(c(if sel {
                Palette::TEXT_HEADER
            } else {
                Palette::TEXT_MUTED
            }))
            .hover(|s| s.text_color(c(Palette::TEXT_NORMAL)))
            .child(label)
            .a11y_selected(gpui::Role::Tab, sel, || spoken.clone())
            .on_click(cx.listener(move |_, _, _, cx| {
                POPOUT.with(|p| p.set(Some(t)));
                cx.notify();
            }))
    };
    let body = match tab {
        Tab::Connection => connection_body(app.voice()),
        Tab::Privacy => privacy_body(app.voice(), H::mono_font()),
    };
    let close = cx.listener(|_, _, _, cx| {
        POPOUT.with(|p| p.set(None));
        cx.notify();
    });
    gpui::deferred(
        div()
            .id("voice-popout-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .on_click(close)
            .child(
                div()
                    .id("voice-popout")
                    .absolute()
                    .left(z(80.))
                    .bottom(z(150.))
                    .w(z(320.))
                    .p(z(16.))
                    .rounded(z(8.))
                    .bg(c(Palette::BG_FLOATING))
                    .border_1()
                    .border_color(c(Palette::DIVIDER))
                    .shadow_lg()
                    .occlude()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .flex()
                    .flex_col()
                    .gap(z(12.))
                    .child(
                        div()
                            .flex()
                            .gap(z(16.))
                            .border_b_1()
                            .border_color(c(Palette::DIVIDER))
                            .child(tab_button(
                                "vp-tab-conn",
                                t!("voice.connection"),
                                Tab::Connection,
                                cx,
                            ))
                            .child(tab_button(
                                "vp-tab-privacy",
                                t!("voice.privacy"),
                                Tab::Privacy,
                                cx,
                            )),
                    )
                    .child(body),
            ),
    )
    .with_priority(3)
    .into_any_element()
}

pub fn overlays<H: VoicePanelHost>(
    app: &H,
    _window: &mut Window,
    cx: &mut Context<H>,
) -> Vec<AnyElement> {
    let mut out = Vec::new();
    if let Some((kind, pos, devices)) = AUDIO_MENU.with(|m| m.borrow().clone()) {
        out.push(audio_menu(
            kind,
            pos,
            devices,
            app.vc().deafened,
            app.voice_channel().is_some(),
            cx,
        ));
    }
    if let Some((pos, cams)) = CAMERA_MENU.with(|m| m.borrow().clone()) {
        out.push(camera_menu(pos, cams, cx));
    }
    if noise_popout_open(app) {
        if let Some(anchor) = NOISE_ANCHOR.with(Cell::get) {
            out.push(noise_popout(anchor, cx));
        }
    } else {
        close_noise_popout::<H>();
    }
    if app.voice_channel().is_none() {
        USER_MENU.with(|m| m.set(None));
        POPOUT.with(|p| p.set(None));
        return out;
    }
    if let Some(tab) = POPOUT.with(Cell::get) {
        out.push(popout(app, tab, cx));
    }
    if let Some((user, pos)) = USER_MENU.with(Cell::get) {
        out.push(user_menu(app, user, pos, cx));
    }
    out
}

pub fn close_popout<H: VoicePanelHost>() -> bool {
    close_noise_popout::<H>()
        || POPOUT.with(|p| p.take().is_some())
        || USER_MENU.with(|m| m.take().is_some())
}

pub fn open_user_menu(user: Id, pos: Point<Pixels>, cx: &mut App) {
    USER_MENU.with(|m| m.set(Some((user, pos))));
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_voice_session::prefs::{InputMode, PROFILE_CUSTOM, PROFILE_ISOLATION, VoicePrefs};

    #[test]
    fn call_mic_menu_lists_the_client_input_profiles() {
        use phoenix_i18n::t_in;
        assert_eq!(
            PROFILES.map(|k| t_in("en-US", k, &[]).to_string()),
            ["Voice Isolation", "Studio", "Custom"]
        );
        assert_eq!(
            t_in("fr", "voice.input_profile_menu", &[]).as_ref(),
            "Profil d'entrée audio"
        );
        assert_eq!(PROFILE_STUDIO, 1);
    }

    #[test]
    fn push_to_talk_check_flips_the_input_mode() {
        assert_eq!(ptt_toggled(true), InputMode::VoiceActivity);
        assert_eq!(ptt_toggled(false), InputMode::PushToTalk);
    }

    #[test]
    fn noise_switch_toggles_the_advanced_filter_only_in_custom() {
        for mode in [NoiseMode::Standard, NoiseMode::Off] {
            let mut p = VoicePrefs {
                audio_profile: PROFILE_CUSTOM,
                ..Default::default()
            };
            mode.apply(&mut p);
            toggle_advanced_noise_suppression(&mut p);
            assert_eq!(NoiseMode::effective(&p), NoiseMode::Rnnoise);
            toggle_advanced_noise_suppression(&mut p);
            assert_eq!(NoiseMode::effective(&p), NoiseMode::Standard);
        }
        for (profile, expected) in [
            (PROFILE_ISOLATION, NoiseMode::Rnnoise),
            (PROFILE_STUDIO, NoiseMode::Off),
        ] {
            let mut p = VoicePrefs {
                audio_profile: profile,
                ..Default::default()
            };
            NoiseMode::Standard.apply(&mut p);
            let before = p.clone();
            toggle_advanced_noise_suppression(&mut p);
            assert_eq!(NoiseMode::effective(&p), expected);
            assert!(p == before);
        }
    }
}
