use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::Cell;

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::*,
};
use phoenix_host::AppHost;
use phoenix_i18n::t;
use phoenix_model::Id;
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::tag::Tag as _;
use phoenix_ui_kit::tooltip::Tipped as _;

use crate::call::{Focus, focus, set_focus, stream_empty_preview, stream_mute_shown, video_fit};
use crate::call_controls::{named, tile_overlay_button};
use crate::video::{VideoImage, video_loading};

fn c(i: usize) -> gpui::Hsla {
    crate::call_controls::t(i)
}

pub const STREAM_PREVIEW_OPACITY: f32 = 0.15;

thread_local! {
    pub static STREAM_MENU: Cell<Option<(Id, gpui::Point<gpui::Pixels>)>> = const { Cell::new(None) };
    pub static HOVER_TILE: Cell<Option<(Id, bool)>> = const { Cell::new(None) };
    pub static MORE_USER: Cell<Option<Id>> = const { Cell::new(None) };
}

#[derive(Clone, Copy)]
pub struct TileBox {
    pub w: f32,
    pub h: f32,
    pub rule_w: f32,
    pub fade: f32,
}

pub struct TileHead {
    pub user: Id,
    pub stream: bool,
    pub me: bool,
    pub name: SharedString,
    pub guild: Option<Id>,
}

pub struct StreamTile {
    pub key: Option<String>,
    pub watching: bool,
    pub still: Option<gpui::ImageSource>,
    pub aspect: Option<f32>,
    pub muted: bool,
}

pub struct UserTile {
    pub state_icon: Option<(&'static str, bool)>,
    pub ring_alpha: f32,
    pub soundboard: bool,
    pub background: gpui::Background,
    pub video: Option<VideoImage>,
    pub aspect: Option<f32>,
    pub loading: bool,
    pub avatar: Option<AnyElement>,
    pub effect: Option<AnyElement>,
    pub badge: Option<AnyElement>,
}

pub enum TileBody {
    Stream(StreamTile),
    User(UserTile),
}

pub fn tile<H: AppHost>(
    head: TileHead,
    body: TileBody,
    bx: TileBox,
    cx: &mut Context<H>,
) -> AnyElement {
    let TileBox { w, h, rule_w, fade } = bx;
    let TileHead {
        user: owner,
        stream,
        me,
        name,
        guild: tile_guild,
    } = head;
    let in_strip = crate::call_layers::in_strip();
    let key = (owner, stream);
    let hovered = HOVER_TILE.with(Cell::get) == Some(key);
    let spoken = name.clone();
    let base = div()
        .id(SharedString::from(format!(
            "call-tile-{}-{}",
            owner.0, stream
        )))
        .on_hover(move |h, w, _| {
            let now = HOVER_TILE.with(Cell::get);
            let next = if *h {
                Some(key)
            } else if now == Some(key) {
                None
            } else {
                now
            };
            if next != now {
                HOVER_TILE.with(|c| c.set(next));
                w.refresh();
            }
        })
        .a11y_button(|| spoken.clone())
        .on_click(cx.listener(move |_, _, _, cx| {
            let cur = focus();
            let focused =
                matches!(cur, Focus::Tile(u, s) if (u, s) == key) || (cur == Focus::Auto && key.1);
            set_focus(if focused {
                Focus::Grid
            } else {
                Focus::Tile(key.0, key.1)
            });
            cx.notify();
        }))
        .relative()
        .w(z(w))
        .h(z(h))
        .flex_none()
        .rounded(z(8.))
        .overflow_hidden()
        .cursor_pointer()
        .node("card", move || format!("call-tile-{}-{}", owner.0, stream));

    let look = crate::layout::tile_look(rule_w);
    let pill = |icon: Option<AnyElement>, label: Option<SharedString>| {
        div()
            .flex()
            .flex_initial()
            .items_center()
            .gap(z(4.))
            .min_w_0()
            .min_h(z(20.))
            .px(z(8.))
            .py(z(6.))
            .rounded(z(8.))
            .bg(c(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_DEFAULT))
            .text_color(c(idx::CONTROL_OVERLAY_SECONDARY_TEXT_DEFAULT))
            .text_size(z(look.name_size.0))
            .line_height(z(look.name_size.1))
            .children(icon)
            .children(label.map(|l| div().min_w_0().text_ellipsis().whitespace_nowrap().child(l)))
    };
    let white = c(idx::WHITE);

    let base = if stream {
        base.on_mouse_down(
            gpui::MouseButton::Right,
            cx.listener(move |_, ev: &gpui::MouseDownEvent, _, cx| {
                STREAM_MENU.with(|m| m.set(Some((owner, ev.position))));
                cx.notify();
            }),
        )
    } else {
        base.on_mouse_down(
            gpui::MouseButton::Right,
            move |ev: &gpui::MouseDownEvent, window, cx| {
                cx.stop_propagation();
                H::open_call_tile_menu(owner, tile_guild, ev.position, window);
            },
        )
    };
    let inner = match body {
        TileBody::Stream(s) => {
            let StreamTile {
                key: skey,
                watching,
                still,
                aspect,
                muted,
            } = s;
            let has_still = still.is_some();
            let idle_preview = !me && !watching;
            base.bg(c(if idle_preview {
                idx::PRIMARY_700
            } else {
                idx::BACKGROUND_BASE_LOWER
            }))
            .flex()
            .items_center()
            .justify_center()
            .children(still.map(|src| {
                gpui::img(src)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(video_fit(in_strip, aspect))
                    .when(idle_preview, |i| i.opacity(STREAM_PREVIEW_OPACITY))
            }))
            .map(|d| {
                if idle_preview {
                    let small = w < 195.;
                    let label = if w < 175. {
                        t!("call.watch_short")
                    } else {
                        t!("voice.watch_stream")
                    };
                    d.child(
                        div()
                            .id(SharedString::from(format!("call-watch-{}", owner.0)))
                            .relative()
                            .flex_none()
                            .rounded(z(8.))
                            .border_1()
                            .border_color(c(idx::CONTROL_SECONDARY_BORDER_DEFAULT))
                            .bg(c(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
                            .hover(|s| {
                                s.bg(c(idx::CONTROL_SECONDARY_BACKGROUND_HOVER))
                                    .border_color(c(idx::CONTROL_SECONDARY_BORDER_HOVER))
                                    .text_color(c(idx::CONTROL_SECONDARY_TEXT_HOVER))
                            })
                            .active(|s| {
                                s.bg(c(idx::CONTROL_SECONDARY_BACKGROUND_ACTIVE))
                                    .border_color(c(idx::CONTROL_SECONDARY_BORDER_ACTIVE))
                                    .text_color(c(idx::CONTROL_SECONDARY_TEXT_ACTIVE))
                            })
                            .when(small, |d| {
                                d.min_w(z(60.))
                                    .min_h(z(30.))
                                    .px(z(11.))
                                    .py(z(3.))
                                    .text_size(z(14.))
                                    .line_height(z(18.))
                            })
                            .when(!small, |d| {
                                d.min_w(z(100.))
                                    .min_h(z(38.))
                                    .px(z(15.))
                                    .py(z(7.))
                                    .text_size(z(16.))
                                    .line_height(z(20.))
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c(idx::CONTROL_SECONDARY_TEXT_DEFAULT))
                            .child(label.clone())
                            .a11y_button(|| label)
                            .on_click(cx.listener({
                                let skey = skey.clone();
                                move |a: &mut H, _, _, cx| {
                                    cx.stop_propagation();
                                    if let Some(k) = skey.clone() {
                                        a.watch_call_stream(k, cx);
                                    }
                                    cx.notify();
                                }
                            })),
                    )
                } else if has_still {
                    d
                } else {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(z(10.))
                            .child(
                                div().w(gpui::relative(0.8)).h(gpui::relative(0.6)).child(
                                    gpui::img(SharedString::from(stream_empty_preview(
                                        phoenix_theme::is_light(),
                                    )))
                                    .size_full()
                                    .object_fit(gpui::ObjectFit::Contain),
                                ),
                            )
                            .child(
                                div()
                                    .text_center()
                                    .text_size(z(14.))
                                    .line_height(z(18.))
                                    .text_color(c(idx::TEXT_DEFAULT))
                                    .child(t!("voice.stream_just_started")),
                            ),
                    )
                }
            })
            .child(
                div()
                    .absolute()
                    .top(z(8.))
                    .right(z(8.))
                    .px(z(8.))
                    .rounded(z(4.))
                    .bg(c(idx::STATUS_DANGER))
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(white)
                    .child(t!("voice.live")),
            )
            .when(look.show_name, |d| {
                let idle = fade < 0.5;
                let menu_open = STREAM_MENU.with(Cell::get).is_some_and(|(o, _)| o == owner);
                let show_mute = stream_mute_shown(me, watching, w, muted);
                let more = !idle && (hovered || menu_open);
                let mute_btn = (!idle && show_mute && (hovered || muted || menu_open)).then(|| {
                    tile_overlay_button(
                        SharedString::from(format!("call-stream-mute-{}", owner.0)),
                        if muted { "volume-off" } else { "speaker" },
                        if muted {
                            t!("call.stream_tile_unmute")
                        } else {
                            t!("call.stream_tile_mute")
                        },
                        fade,
                    )
                    .on_click(cx.listener(move |a: &mut H, _, _, cx| {
                        cx.stop_propagation();
                        a.toggle_call_stream_mute(owner);
                        cx.notify();
                    }))
                });
                let more_btn = more.then(|| {
                    tile_overlay_button(
                        SharedString::from(format!("call-stream-more-{}", owner.0)),
                        "more-horizontal",
                        t!("call.tile_options"),
                        fade,
                    )
                    .on_click(cx.listener(
                        move |_, ev: &gpui::ClickEvent, _, cx| {
                            cx.stop_propagation();
                            STREAM_MENU.with(|m| m.set(Some((owner, ev.position()))));
                            cx.notify();
                        },
                    ))
                });
                d.child(
                    div()
                        .absolute()
                        .left(z(look.inset))
                        .bottom(z(look.inset))
                        .right(z(look.inset))
                        .flex()
                        .items_end()
                        .justify_between()
                        .child(
                            pill(
                                Some(named("golive/screen", 16., white).into_any_element()),
                                Some(name),
                            )
                            .opacity(fade),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_end()
                                .gap(z(8.))
                                .children(more_btn)
                                .children(mute_btn),
                        ),
                )
            })
        }
        TileBody::User(u) => {
            let UserTile {
                state_icon,
                ring_alpha,
                soundboard: sb,
                background,
                video,
                aspect,
                loading,
                avatar,
                effect,
                badge,
            } = u;
            let state_icon = state_icon.map(|(name, critical)| {
                let color = if critical {
                    c(idx::ICON_FEEDBACK_CRITICAL)
                } else {
                    white
                };
                named(name, 16., color).into_any_element()
            });
            base.bg(background)
                .flex()
                .items_center()
                .justify_center()
                .map(|d| match video {
                    Some(img) => d.bg(c(idx::BACKGROUND_BASE_LOWER)).child(
                        gpui::img(img)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .object_fit(video_fit(in_strip, aspect)),
                    ),
                    None if loading => d.bg(c(idx::BLACK)).child(video_loading()),
                    None => d.children(avatar),
                })
                .children(effect)
                .when(look.show_name, |d| {
                    let keep = state_icon.is_some();
                    let idle = fade < 0.5;
                    let user = owner;
                    d.child(
                        div()
                            .absolute()
                            .left(z(look.inset))
                            .bottom(z(look.inset))
                            .right(z(look.inset))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_initial()
                                    .min_w_0()
                                    .items_center()
                                    .gap(z(if look.compact { 4. } else { 8. }))
                                    .mr(z(if look.compact { 4. } else { 8. }))
                                    .child(
                                        pill(state_icon, (!idle).then_some(name))
                                            .opacity(if keep { 1. } else { fade }),
                                    )
                                    .children(badge.filter(|_| !idle).map(|b| {
                                        div().flex_initial().min_w_0().opacity(fade).child(b)
                                    })),
                            )
                            .when(
                                !idle
                                    && (hovered
                                        || (H::call_tile_menu_open()
                                            && MORE_USER.with(Cell::get) == Some(user))),
                                |d| {
                                    d.child(
                                        div()
                                            .id(SharedString::from(format!(
                                                "call-tile-more-{}",
                                                user.0
                                            )))
                                            .flex_none()
                                            .size(z(32.))
                                            .rounded(z(8.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .opacity(fade)
                                            .bg(c(
                                                idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_DEFAULT,
                                            ))
                                            .hover(|s| {
                                                s.bg(c(
                                                    idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_HOVER,
                                                ))
                                            })
                                            .tip(t!("call.tile_options"))
                                            .child(named(
                                                "more-horizontal",
                                                16.,
                                                c(idx::CONTROL_OVERLAY_SECONDARY_TEXT_DEFAULT),
                                            ))
                                            .on_click(move |ev, window, cx| {
                                                cx.stop_propagation();
                                                MORE_USER.with(|m| m.set(Some(user)));
                                                H::open_call_tile_menu(
                                                    user,
                                                    tile_guild,
                                                    ev.position(),
                                                    window,
                                                );
                                            }),
                                    )
                                },
                            ),
                    )
                })
                .when(ring_alpha > 0.001, |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(z(8.))
                            .opacity(ring_alpha)
                            .border(z(2.))
                            .border_color(c(if sb {
                                idx::BRAND_500
                            } else {
                                idx::STATUS_SPEAKING
                            }))
                            .child(
                                div()
                                    .size_full()
                                    .rounded(z(6.))
                                    .border(z(1.))
                                    .border_color(c(idx::BLACK)),
                            ),
                    )
                })
        }
    };
    inner.into_any_element()
}
