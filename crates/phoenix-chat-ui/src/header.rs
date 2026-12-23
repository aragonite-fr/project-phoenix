use gpui::{AnyElement, Bounds, IntoElement, Context, FontWeight, InteractiveElement, ParentElement, Pixels, Point, SharedString, Size, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder};
use phoenix_home_ui::host::FriendsHost;
use phoenix_i18n::t;
use phoenix_model::{Channel, ChannelKind, Id};
use phoenix_theme::{Palette, c, generated::idx, m, space, z};
use phoenix_ui_kit::avatar::{avatar, avatar_with_status};
use phoenix_ui_kit::emoji_text::markup_label;
use phoenix_ui_kit::icon::{Icon, icon};
use phoenix_ui_kit::tag::Tag as _;
use phoenix_ui_kit::tooltip::Tipped as _;

use crate::host::ChatHost;
use crate::message_bits::discovery_notice_text;
use phoenix_backend::backend::Backend as _;
use crate::intro::IntroHost;
use crate::row::{HDR_ICON, HEADER_W, NOTICE_CLOSED, NOTICES_HIDDEN, discovery_arrow, discovery_label_probe, header_search_w, width_probe};
use crate::tk;

pub trait ChatHeaderHost: IntroHost + ChatHost + FriendsHost + phoenix_backend::state::Slices {
    fn hdr_channel_name(&self, ch: &Channel) -> SharedString;
    fn hdr_nav_thread_parent(&self, ch: Id) -> Option<Id>;
    fn hdr_locked(&self, ch: Id) -> bool;
    fn hdr_is_rules(&self, ch: &Channel) -> bool;
    fn hdr_icon_override(kind: ChannelKind, rules: bool, locked: bool) -> Option<&'static str>;
    fn hdr_cross_dm(&self) -> bool;
    fn hdr_peer_in_voice(&self) -> bool;
    fn hdr_topic_preview(&self, topic: &SharedString) -> SharedString;
    fn hdr_pins_open(&self) -> bool;
    fn hdr_toggle_members(&mut self);
    fn hdr_members_shown(&self) -> bool;
    fn hdr_select_channel(&mut self, ch: Id, cx: &mut Context<Self>) {
        self.select_channel(ch, cx)
    }
    fn hdr_ring_call(&mut self, ch: Id, cx: &mut Context<Self>);
    fn hdr_toggle_pins(&mut self, cx: &mut Context<Self>);
    fn hdr_add_to_dm(&mut self, ch: Id, cx: &mut Context<Self>);
    fn hdr_toggle_threads(&mut self, cx: &mut Context<Self>);
    fn hdr_open_search(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn hdr_follow_button(ch: Id) -> AnyElement;
    fn hdr_dm_profile_fits() -> bool;
    fn hdr_header_button(id: &'static str, path: SharedString, selected: bool, label: SharedString) -> gpui::Stateful<gpui::Div> {
        phoenix_ui_kit::hover_buttons::header_button(id, path, selected, label)
    }
    fn hdr_button_disabled(id: &'static str, path: SharedString, label: SharedString) -> gpui::Stateful<gpui::Div> {
        phoenix_ui_kit::hover_buttons::header_button_disabled(id, path, label)
    }
    fn hdr_channel_menu(ch: Id, pos: Point<Pixels>, window: &mut Window);
    fn hdr_bell_open() -> bool;
    fn hdr_toggle_bell(ch: Id, pos: Point<Pixels>, window: &mut Window);
    fn hdr_thread_menu(thread: Id, pos: Point<Pixels>, window: &mut Window);
    fn hdr_note_pin_button(bounds: Bounds<Pixels>, viewport: Size<Pixels>);
    fn hdr_close_call_chat(ch: Id);
}

fn guild_discoverable<H: ChatHeaderHost>(app: &H) -> bool {
    app.selected_guild().and_then(|g| app.guild(g)).is_some_and(|g| g.discoverable)
}

pub fn discovery_notice<H: ChatHeaderHost>(app: &H, cx: &mut Context<H>) -> Option<gpui::AnyElement> {
    let gid = app.selected_guild()?;
    let ch = app.selected_channel().and_then(|c| app.channel(c))?;
    let locked = app.hdr_locked(ch.id);
    let thread = app.hdr_nav_thread_parent(ch.id).is_some();
    if ch.guild.is_none() || locked || thread || !guild_discoverable(app) || *NOTICES_HIDDEN || NOTICE_CLOSED.lock().ok()?.contains(&gid.0) {
        return None;
    }
    let hair = z(phoenix_ui_kit::viewport::hairline_css());
    Some(
        div()
            .flex_none()
            .mt(z(-1.))
            .py(z(4.))
            .pl(z(16.))
            .pr(z(8.))
            .flex()
            .items_center()
            .gap(z(8.))
            .bg(tk(idx::BACKGROUND_FEEDBACK_MOD_INFO))
            .border_b(hair)
            .border_color(tk(idx::INLINENOTICE_BORDER_INFO))
            .relative()
            .child(discovery_arrow())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(z(14.))
                    .line_height(z(18.))
                    .text_color(tk(idx::TEXT_DEFAULT))
                    .child(discovery_notice_text()),
            )
            .child(
                phoenix_ui_kit::a11y::named(div().id("discovery-notice-close"), gpui::Role::Button, || phoenix_i18n::t!("common.close"))
                    .group("discovery-notice-close")
                    .flex_none()
                    .size(z(32.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if let Ok(mut v) = NOTICE_CLOSED.lock() {
                            v.push(gid.0);
                        }
                        cx.notify();
                    }))
                    .child(
                        gpui::svg()
                            .path(phoenix_theme::icons::path("close"))
                            .size(z(18.))
                            .text_color(tk(idx::ICON_MUTED))
                            .group_hover("discovery-notice-close", |s| s.text_color(tk(idx::ICON_DEFAULT))),
                    ),
            )
            .into_any_element(),
    )
}

fn hdr_button<H: ChatHeaderHost>(id: &'static str, i: Icon, color: gpui::Hsla, size: f32) -> gpui::Stateful<gpui::Div> {
    let _ = size;
    hdr::<H>(id, i.path(), color)
}

fn pin_button<H: ChatHeaderHost>(app: &H, color: gpui::Hsla) -> gpui::Stateful<gpui::Div> {
    let b = hdr_button::<H>("pin", Icon::Pin, color, HDR_ICON).child(
        gpui::canvas(|b, window, _| H::hdr_note_pin_button(b, window.viewport_size()), |_, _, _, _| {})
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
    );
    let unread = app.selected_channel().is_some_and(|c| app.backend().has_unread_pins(c)) && !app.hdr_pins_open();
    b.when(unread, |b| {
        b.child(
            div()
                .absolute()
                .left(z(16.))
                .top(z(16.))
                .size(z(10.))
                .rounded_full()
                .bg(c(Palette::BG_PRIMARY))
                .flex()
                .items_center()
                .justify_center()
                .child(div().size(z(8.)).rounded(z(8.)).bg(tk(idx::BACKGROUND_BRAND))),
        )
    })
}

fn hdr_named<H: ChatHeaderHost>(id: &'static str, name: &str, color: gpui::Hsla) -> gpui::Stateful<gpui::Div> {
    hdr::<H>(id, phoenix_theme::icons::path(name), color)
}

fn hdr<H: ChatHeaderHost>(id: &'static str, path: SharedString, color: gpui::Hsla) -> gpui::Stateful<gpui::Div> {
    let selected = color == tk(idx::ICON_STRONG);
    let label = crate::message_bits::header_label(id, selected);
    H::hdr_header_button(id, path, selected, label).debug_selector(move || format!("hdr-{id}")).tag(move || format!("hdr-{id}"))
}

fn call_chat_header<H: ChatHeaderHost>(app: &H, cx: &mut Context<H>) -> gpui::Div {
    let ch = app.selected_channel().and_then(|c| app.channel(c));
    let name = ch.map(|c| app.hdr_channel_name(c)).unwrap_or_default();
    let ic = tk(idx::ICON_MUTED);
    div()
        .h(z(m::HEADER_H + 1.))
        .flex_none()
        .pl(z(space::md()))
        .pr(z(8.))
        .py(z(8.))
        .flex()
        .items_center()
        .gap(z(8.))
        .bg(phoenix_theme::client_theme::surface(phoenix_theme::client_theme::Level::Chat, Some(phoenix_theme::client_theme::Level::Chat), Palette::BG_PRIMARY))
        .border_t_1()
        .border_b_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .child(gpui::svg().path(phoenix_theme::icons::path("chat")).size(z(24.)).flex_none().text_color(ic))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tk(idx::TEXT_STRONG))
                .child(phoenix_ui_kit::emoji_text::label(name, 16.)),
        )
        .child(
            hdr_named::<H>("close-voice-chat", "close", ic)
                .flex_none()
                .when(phoenix_ui_kit::a11y::on(), |d| d.aria_label(t!("call.hide_chat")))
                .tip(t!("call.hide_chat"))
                .on_click(cx.listener(|a, _, _, cx| {
                    if let Some(ch) = a.selected_channel() {
                        H::hdr_close_call_chat(ch);
                    }
                    cx.notify();
                })),
        )
}

pub fn header<H: ChatHeaderHost>(app: &H, cx: &mut Context<H>, in_voice_panel: bool) -> gpui::Div {
    if in_voice_panel {
        return call_chat_header(app, cx);
    }
    let ch = app.selected_channel().and_then(|c| app.channel(c));
    let is_dm = ch.is_some_and(|c| c.guild.is_none());
    let name = ch.map(|c| app.hdr_channel_name(c)).unwrap_or_default();
    let topic = ch.and_then(|c| c.topic.clone());
    let is_forum = ch.is_some_and(|c| c.kind == ChannelKind::Forum);
    let topic = topic.filter(|_| !is_forum);
    let thread_parent = ch
        .and_then(|c| app.hdr_nav_thread_parent(c.id).or_else(|| app.backend().thread_info(c.id).and_then(|i| i.parent)))
        .and_then(|p| app.channel(p));
    let thread_info = thread_parent.and(ch).and_then(|c| app.backend().thread_info(c.id));
    let kind = thread_parent.or(ch).map(|c| c.kind).unwrap_or(ChannelKind::Text);
    let locked = ch.is_some_and(|c| app.hdr_locked(c.id));
    let discoverable = !is_dm && !locked && thread_parent.is_none() && guild_discoverable(app);
    let ic = tk(idx::ICON_MUTED);
    let on = tk(idx::ICON_STRONG);
    let is_group_dm = ch.is_some_and(|c| app.intro_is_group(c.id));
    let peer = ch.filter(|c| !app.intro_is_group(c.id)).and_then(|c| c.voice_users.first()).and_then(|u| app.user(*u));
    let system_dm = is_dm && peer.is_some_and(phoenix_model::User::is_system);
    let scope: SharedString = if is_dm {
        peer.map(|u| u.name.clone()).unwrap_or_else(|| name.clone())
    } else {
        app.selected_guild().and_then(|g| app.guild(g)).map(|g| g.name.clone()).unwrap_or_default()
    };
    let search_ph = if is_dm && app.hdr_cross_dm() {
        t!("search.in_dms")
    } else {
        t!("search.placeholder_in", name = scope)
    };
    let pad_start = if is_group_dm { space::md() / 2. } else { space::md() };
    div()
        .tag(|| "channel-header".into())
        .relative()
        .child(width_probe(&HEADER_W))
        .h(z(m::HEADER_H + 1.))
        .flex_none()
        .pl(z(pad_start))
        .pr(z(8.))
        .py(z(8.))
        .flex()
        .items_center()
        .bg(phoenix_theme::client_theme::surface(phoenix_theme::client_theme::Level::Chat, Some(phoenix_theme::client_theme::Level::Chat), Palette::BG_PRIMARY))
        .border_t_1()
        .border_b_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .flex()
                .items_center()
                .when_some(ch.map(|c| c.id).filter(|_| !is_dm && thread_parent.is_none()), |d, id| {
                    d.on_mouse_down(gpui::MouseButton::Right, move |ev, w, cx| {
                        cx.stop_propagation();
                        H::hdr_channel_menu(id, ev.position, w)
                    })
                })
                .child(if let Some(gc) = ch.map(|c| c.id).filter(|_| is_group_dm) {
                    let half = space::md() / 2.;
                    div()
                        .id("gdm-name")
                        .group("gdm-name")
                        .flex_shrink_0()
                        .h(z(32.))
                        .px(z(half))
                        .gap(z(half))
                        .rounded(z(8.))
                        .flex()
                        .items_center()
                        .whitespace_nowrap()
                        .cursor_pointer()
                        .hover(|s| s.bg(tk(idx::BACKGROUND_MOD_SUBTLE)))
                        .child(div().mr(z(4.)).child(app.intro_group_avatar(gc, 24. * phoenix_theme::zoom(), c(Palette::BG_PRIMARY))))
                        .child(
                            div()
                                .text_size(z(16.))
                                .line_height(z(20.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(tk(idx::TEXT_STRONG))
                                .child(phoenix_ui_kit::emoji_text::label(name.clone(), 16.)),
                        )
                        .child(
                            div().id("gdm-name-pen").hidden().group_hover("gdm-name", |s| s.flex()).child(
                                gpui::svg().path(phoenix_theme::icons::path("pen")).size(z(16.)).flex_none().text_color(tk(idx::TEXT_DEFAULT)),
                            ),
                        )
                        .into_any_element()
                } else if system_dm {
                    div().into_any_element()
                } else if is_dm {
                    {
                    let ring = phoenix_theme::client_theme::surface(phoenix_theme::client_theme::Level::Chat, Some(phoenix_theme::client_theme::Level::Chat), Palette::BG_PRIMARY);
                    let child = match peer {
                        Some(u) => avatar_with_status(Some(u), 20. * phoenix_theme::zoom(), app.presence_of(u.id), ring).into_any_element(),
                        None => avatar(None, 20. * phoenix_theme::zoom()),
                    };
                    div().mr(z(8.)).child(child).into_any_element()
                }
                } else {
                    div()
                        .ml(z(-1.))
                        .mr(z(11.))
                        .w(z(20.))
                        .h(z(32.))
                        .flex()
                        .items_center()
                        .map(|d| match H::hdr_icon_override(
                            kind,
                            ch.is_some_and(|ch| app.hdr_is_rules(ch)),
                            locked && thread_parent.is_none(),
                        ) {
                            Some(n) => d.child(gpui::svg().path(phoenix_theme::icons::path(n)).size(z(20.)).flex_none().text_color(tk(idx::CHANNEL_ICON))),
                            None => d.child(icon(H::intro_channel_icon(kind), 20. * phoenix_theme::zoom(), tk(idx::CHANNEL_ICON))),
                        })
                        .into_any_element()
                })
                .when_some(thread_parent.map(|p| (p.id, p.name.clone())), |d, (pid, pname)| {
                    d.child(
                        phoenix_ui_kit::a11y::named(div().id("thread-parent"), gpui::Role::Link, || pname.clone())
                            .flex_none()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .mr(z(8.))
                            .h(z(24.))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .text_size(z(16.))
                            .line_height(z(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(tk(idx::TEXT_DEFAULT))
                            .on_click(cx.listener(move |a, _, _, cx| a.hdr_select_channel(pid, cx)))
                            .child(phoenix_ui_kit::emoji_text::label(pname, 16.)),
                    )
                    .child(
                        div().flex_none().mr(z(8.)).w(z(10.)).h(z(24.)).flex().items_center().justify_center().child(
                            gpui::svg().path(phoenix_theme::icons::path("chevron-right")).size(z(10.)).text_color(tk(idx::ICON_MUTED)),
                        ),
                    )
                })
                .when(!is_group_dm, |d| d.child(
                    phoenix_text::fonts::styled_name(
                        div(),
                        peer.filter(|_| is_dm),
                        false,
                    )
                        .flex_shrink(if thread_parent.is_some() { 1. } else { 0. })
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .mr(z(8.))
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(tk(idx::TEXT_STRONG))
                        .child(phoenix_ui_kit::emoji_text::label(name.clone(), 16.)),
                ))
                .when(is_dm && !is_group_dm && app.hdr_peer_in_voice(), |d| {
                    d.child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(z(4.))
                            .text_size(z(16.))
                            .line_height(z(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(tk(idx::TEXT_DEFAULT))
                            .child(gpui::svg().path(phoenix_theme::icons::path("speaker")).size(z(16.)).flex_none().text_color(tk(idx::STATUS_ONLINE)))
                            .child(t!("members.in_voice")),
                    )
                })
                .when_some(ch.filter(|_| kind == ChannelKind::Announcement && thread_parent.is_none()).map(|c| c.id), |d, id| d.child(H::hdr_follow_button(id)))
                .when(discoverable, |d| {
                    d.child(div().flex_none().ml(z(4.)).mr(z(12.)).size(z(4.)).rounded_full().bg(tk(idx::BACKGROUND_MOD_STRONG)))
                        .child(
                            div()
                                .flex_none()
                                .text_size(z(14.))
                                .line_height(z(18.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(tk(idx::TEXT_MUTED))
                                .relative()
                                .child(t!("chat.discovery_mode"))
                                .child(discovery_label_probe()),
                        )
                })
                .when_some(topic.filter(|_| !is_dm), |d, t| {
                    let topic_click = phoenix_home_ui::topic::on_click(app, cx);
                    d.child(if discoverable {
                        div().flex_none().ml(z(8.)).w(z(1.)).h(z(16.)).bg(tk(idx::BORDER_SUBTLE))
                    } else {
                        div().flex_none().mx(z(4.)).size(z(4.)).rounded_full().bg(tk(idx::BACKGROUND_MOD_STRONG))
                    })
                        .child(
                            phoenix_ui_kit::a11y::named(div().id("channel-topic"), gpui::Role::Button, || app.hdr_topic_preview(&t).to_string().into())
                                .ml(z(8.))
                                .flex_1()
                                .min_w_0()
                                .cursor_pointer()
                                .text_size(z(14.))
                                .line_height(z(18.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(tk(idx::TEXT_MUTED))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .on_click(topic_click)
                                .child(markup_label(app.hdr_topic_preview(&t), 14.)),
                        )
                }),
        )
        .child(
            div()
                .flex_none()
                .pl(z(space::xs()))
                .flex()
                .items_center()
                .gap(z(space::xs()))
                .when(is_dm && !system_dm, |d| {
                    let cid = ch.map(|c| c.id);
                    let ring = move |a: &mut H, cx: &mut Context<H>| {
                        if let Some(c) = cid {
                            a.hdr_ring_call(c, cx);
                        }
                    };
                    d.child(hdr_named::<H>("dm-call", "phone-call", ic).on_click(cx.listener(move |a, _, _, cx| ring(a, cx))))
                        .child(hdr_named::<H>("dm-video", "video-call", ic).on_click(cx.listener(move |a, _, _, cx| ring(a, cx))))
                        .child(
                            pin_button(app, if app.hdr_pins_open() { on } else { ic })
                                .on_click(cx.listener(|a, _, _, cx| a.hdr_toggle_pins(cx))),
                        )
                        .child(hdr_named::<H>(if is_group_dm { "gdm-add" } else { "dm-add" }, "add-to-dm", ic).on_click(cx.listener(move |a, _, _, cx| {
                            if let Some(c) = cid {
                                a.hdr_add_to_dm(c, cx);
                            }
                        })))
                        .map(|d| {
                            if !is_group_dm && !H::hdr_dm_profile_fits() {
                                return d.child(
                                    H::hdr_button_disabled(
                                        "dm-profile",
                                        phoenix_theme::icons::path("user-profile"),
                                        t!("header.profile_unavailable"),
                                    )
                                    .debug_selector(|| "hdr-dm-profile".to_owned()).tag(|| "hdr-dm-profile".to_owned()),
                                );
                            }
                            d.child(hdr_named::<H>(if is_group_dm { "gdm-members" } else { "dm-profile" }, "user-profile", if app.view().show_members { on } else { ic }).on_click(cx.listener(|a, _, _, cx| {
                                a.hdr_toggle_members();
                                cx.notify();
                            })))
                        })
                })
                .when(!is_dm, |d| {
                    d.when(thread_parent.is_none() && !is_forum, |d| d.child(hdr_button::<H>("threads", Icon::Threads, ic, HDR_ICON).on_click(cx.listener(|a, _, _, cx| a.hdr_toggle_threads(cx)))))
                        .map(|d| {
                            let slashed = ch.is_some_and(|c| {
                                thread_info.as_ref().is_some_and(|i| !i.joined || i.member_muted || i.notify_level() != 2)
                                    || c.muted
                                    || app.backend().notify_prefs().is_some_and(|p| {
                                        p.header_bell_slashed(c.guild.map(|g| g.0), c.id.0, c.parent.map(|p| p.0))
                                    })
                            });
                            let bell_col = if H::hdr_bell_open() { on } else { ic };
                            let bell_ch = ch.map(|c| c.id);
                            let btn = if slashed {
                                hdr_named::<H>("bell", "bell-slash", bell_col)
                            } else {
                                hdr_button::<H>("bell", Icon::Bell, bell_col, HDR_ICON)
                            };
                            d.child(btn.on_click(move |ev, w, _| {
                                if let Some(id) = bell_ch {
                                    H::hdr_toggle_bell(id, ev.position(), w);
                                }
                            }))
                        })
                        .when(!is_forum, |d| {
                            d.child(
                                pin_button(app, if app.hdr_pins_open() { on } else { ic })
                                    .on_click(cx.listener(|a, _, _, cx| a.hdr_toggle_pins(cx))),
                            )
                        })
                        .when(!thread_info.as_ref().is_some_and(|i| i.archived), |d| {
                            d.child(hdr_button::<H>("members", Icon::Members, if app.hdr_members_shown() { on } else { ic }, HDR_ICON).on_click(
                                cx.listener(|a, _, _, cx| {
                                    a.hdr_toggle_members();
                                    cx.notify();
                                }),
                            ))
                        })
                        .when_some(thread_parent.and(ch.map(|c| c.id)), |d, t| {
                            d.child(hdr_named::<H>("thread-more", "more-horizontal", ic).on_click(move |ev, w, _| {
                                H::hdr_thread_menu(t, ev.position(), w)
                            }))
                        })
                })
                .child(
                    div()
                        .ml(z(4.))
                        .flex_none()
                        .tag(|| "hdr-search".to_owned())
                        .child(
                            phoenix_ui_kit::a11y::named(div().id("hdr-search"), gpui::Role::Button, || search_ph.clone())
                                .debug_selector(|| "hdr-search".to_owned())
                                .cursor(gpui::CursorStyle::IBeam)
                                .on_click(cx.listener(|a, _, w, cx| a.hdr_open_search(w, cx)))
                                .w(z(header_search_w(pad_start)))
                                .h(z(if phoenix_theme::density() == phoenix_theme::Density::Compact { 28. } else { 32. }))
                                .rounded(z(8.))
                                .bg(tk(idx::INPUT_BACKGROUND_DEFAULT))
                                .border_1()
                                .border_color(tk(idx::INPUT_BORDER_DEFAULT))
                                .flex()
                                .items_center()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .pl(z(8.))
                                        .pr(z(6.))
                                        .pb(z(1.))
                                        .text_size(z(14.))
                                        .line_height(z(18.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(tk(idx::INPUT_PLACEHOLDER_TEXT_DEFAULT))
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(phoenix_ui_kit::bidi::label(search_ph)),
                                )
                                .child(div().size(z(24.)).p(z(4.)).flex().items_center().child(icon(Icon::Search, 16. * phoenix_theme::zoom(), tk(idx::ICON_MUTED)))),
                        ),
                ),
        )
}
