use std::cell::Cell;

use gpui::{
    AnyElement, App, Context, Div, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, Point, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use gpui_component::input::{Input, InputState};
use phoenix_i18n::t;
use phoenix_model::Id;
use phoenix_theme::{generated::idx, icons, z};
use phoenix_ui_kit::tooltip::Tipped as _;

use crate::icons::{ChatIcon, icon};
use crate::tk;

pub trait ThreadHost: crate::actions::ChatActionsHost + crate::message_ext::MessageExtHost {
    fn thread_add_reaction(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        crate::message_ext::MessageExtHost::open_emoji_picker(self, crate::state::EmojiTarget::Reaction { channel, msg }, cx)
    }
    fn thread_set_followed(&mut self, thread: Id, follow: bool, cx: &mut Context<Self>);
    fn thread_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::actions::ChatActionsHost::close_thread_and_focus(self, window, cx)
    }
    fn thread_bell(thread: Id, at: Point<Pixels>, window: &mut Window);
    fn thread_more(thread: Id, at: Point<Pixels>, window: &mut Window);
}

thread_local! {
    static POST_LINK_COPIED: Cell<Option<Id>> = const { Cell::new(None) };
}

fn copy_post_link(thread: Id, link: String, cx: &mut App) {
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(link));
    POST_LINK_COPIED.with(|c| c.set(Some(thread)));
    cx.refresh_windows();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
        cx.update(|cx| {
            POST_LINK_COPIED.with(|c| {
                if c.get() == Some(thread) {
                    c.set(None);
                }
            });
            cx.refresh_windows();
        });
    })
    .detach();
}

pub struct PostStarter {
    pub channel: Id,
    pub msg: Id,
    pub has_reactions: bool,
    pub default_reaction: Option<AnyElement>,
    pub pills: Vec<AnyElement>,
}

pub struct ForumPostBar {
    pub thread: Id,
    pub link: String,
    pub followed: bool,
    pub lurking: bool,
    pub starter: Option<PostStarter>,
}

fn icon_btn(id: &'static str, path: &'static str, tip: SharedString) -> Stateful<Div> {
    phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Button, || tip.clone())
        .size(z(32.))
        .flex_none()
        .rounded(z(8.))
        .bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
        .border_1()
        .border_color(tk(idx::CONTROL_SECONDARY_BORDER_DEFAULT))
        .hover(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .tip(tip)
        .child(gpui::svg().path(icons::path(path)).size(z(16.)).flex_none().text_color(tk(idx::CONTROL_SECONDARY_TEXT_DEFAULT)))
}

fn text_btn(id: &'static str, path: &'static str, label: SharedString) -> Stateful<Div> {
    phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Button, || label.clone())
        .h(z(32.))
        .px(z(12.))
        .flex_none()
        .rounded(z(8.))
        .bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
        .border_1()
        .border_color(tk(idx::CONTROL_SECONDARY_BORDER_DEFAULT))
        .hover(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)))
        .cursor_pointer()
        .flex()
        .items_center()
        .gap(z(4.))
        .child(gpui::svg().path(icons::path(path)).size(z(16.)).flex_none().text_color(tk(idx::CONTROL_SECONDARY_TEXT_DEFAULT)))
        .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::CONTROL_SECONDARY_TEXT_DEFAULT)).child(label))
}

pub fn forum_post_bar<H: ThreadHost>(bar: ForumPostBar, scroll: &ScrollHandle, cx: &mut Context<H>) -> AnyElement {
    let ForumPostBar { thread, link, followed, lurking, starter } = bar;
    let mut reacts = div().flex_1().min_w_0().flex().items_center().overflow_hidden().mr(z(20.));
    if let Some(PostStarter { channel, msg, has_reactions: has, default_reaction, pills }) = starter {
        if !has && let Some(r) = default_reaction {
            reacts = reacts.child(r);
        }
        if has {
            reacts = reacts.child(div().flex().items_center().flex_wrap().gap(z(4.)).children(pills));
        }
        reacts = reacts.child(
            phoenix_ui_kit::a11y::named(div().id("forum-post-add-react"), gpui::Role::Button, || phoenix_i18n::t!("forum.add_reaction"))
                .h(z(24.))
                .min_w(z(32.))
                .mx(z(2.))
                .py(z(2.))
                .when(!has, |d| d.px(z(8.)))
                .flex_none()
                .rounded(z(8.))
                .bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
                .border_1()
                .border_color(tk(idx::CONTROL_SECONDARY_BORDER_DEFAULT))
                .text_color(tk(idx::CONTROL_SECONDARY_TEXT_DEFAULT))
                .hover(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)).border_color(tk(idx::CONTROL_SECONDARY_BORDER_HOVER)).text_color(tk(idx::CONTROL_SECONDARY_TEXT_HOVER)))
                .active(|s| {
                    s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_ACTIVE)).border_color(tk(idx::CONTROL_SECONDARY_BORDER_ACTIVE)).text_color(tk(idx::CONTROL_SECONDARY_TEXT_ACTIVE))
                })
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .gap(z(8.))
                .text_size(z(14.))
                .line_height(z(16.))
                .font_weight(FontWeight::MEDIUM)
                .child(icon(ChatIcon::AddReaction, 18., tk(idx::CONTROL_SECONDARY_TEXT_DEFAULT)))
                .when(!has, |d| d.child(t!("forum.add_reaction")))
                .on_click(cx.listener(move |h, _, _, cx| h.thread_add_reaction(channel, msg, cx))),
        );
    }
    let follow_btn = (!lurking).then(|| {
        text_btn("forum-post-follow", if followed { "check" } else { "bell" }, if followed { t!("forum.following") } else { t!("forum.follow") })
            .tip(t!("forum.follow_tip"))
            .on_click(cx.listener(move |h, _, _, cx| h.thread_set_followed(thread, !followed, cx)))
    });
    let copied = POST_LINK_COPIED.with(|c| c.get()) == Some(thread);
    let link_btn = if copied { text_btn("forum-post-link", "check", t!("invite.copied")).tip(t!("menu.copy_link")) } else { icon_btn("forum-post-link", "chat/link", t!("menu.copy_link")) }
        .on_click(move |_, _, cx| copy_post_link(thread, link.clone(), cx));
    let stuck = f32::from(scroll.offset().y) < 0.;
    let top = scroll.clone();
    div()
        .flex_none()
        .px(z(16.))
        .py(z(6.))
        .mt(z(8.))
        .flex()
        .items_center()
        .justify_between()
        .child(reacts)
        .child(div().flex_none().flex().items_center().gap(z(4.)).children(follow_btn).child(link_btn).when(stuck, |d| {
            d.child(icon_btn("forum-post-top", "nav/up", t!("forum.go_top")).on_click(cx.listener(move |_, _, _, cx| {
                top.scroll_to_item(0);
                cx.notify();
            })))
        }))
        .into_any_element()
}

pub fn thread_intro(name: SharedString, owner_name: Option<SharedString>) -> Div {
    let mut d = div()
        .m(z(20.))
        .flex_none()
        .flex()
        .flex_col()
        .justify_end()
        .child(
            div()
                .mt(z(16.))
                .size(z(64.))
                .rounded_full()
                .bg(tk(idx::BACKGROUND_MOD_STRONG))
                .flex()
                .items_center()
                .justify_center()
                .child(gpui::svg().path(icons::path("chat/thread")).size(z(32.)).text_color(tk(idx::ICON_SUBTLE))),
        )
        .child(div().my(z(8.)).text_size(z(32.)).line_height(z(40.)).font_weight(FontWeight::BOLD).text_color(tk(idx::TEXT_STRONG)).child(name));
    if let Some(n) = owner_name {
        d = d.child(
            div()
                .mb(z(2.))
                .flex()
                .flex_wrap()
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(tk(idx::TEXT_DEFAULT))
                .child(t!("thread.started_by"))
                .child(div().font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).child(n)),
        );
    }
    d
}

pub struct ThreadFrame {
    pub thread: Id,
    pub name: SharedString,
    pub is_post: bool,
    pub dm: bool,
    pub width: Pixels,
    pub input: Entity<InputState>,
    pub empty: bool,
    pub tray: Option<AnyElement>,
    pub overlay: Option<AnyElement>,
}

fn header_btn(id: &'static str, path: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .group(id)
        .size(z(32.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(gpui::svg().path(icons::path(path)).size(z(20.)).flex_none().text_color(tk(idx::ICON_MUTED)).group_hover(id, |s| s.text_color(tk(idx::ICON_SUBTLE))))
}

pub fn thread_frame<H: ThreadHost>(root: Stateful<Div>, f: ThreadFrame, body: impl IntoElement, cx: &mut Context<H>) -> AnyElement {
    let ThreadFrame { thread: id, name, is_post, dm, width, input, empty, tray, overlay } = f;
    root.w(width)
        .flex_none()
        .h_full()
        .border_l_1()
        .border_t_1()
        .border_r_1()
        .rounded_tl(z(12.))
        .overflow_hidden()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .flex()
        .flex_col()
        .child(
            div()
                .h(z(phoenix_theme::m::HEADER_H))
                .flex_none()
                .pt(z(8.))
                .pr(z(8.))
                .pb(z(8.))
                .pl(z(20.))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(tk(idx::BORDER_SUBTLE))
                .when(!is_post && !dm, |d| {
                    d.child(
                        div()
                            .size(z(32.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(gpui::svg().path(icons::path("chat/thread")).size(z(20.)).flex_none().text_color(tk(idx::ICON_MUTED))),
                    )
                })
                .child(div().flex_1().min_w_0().text_ellipsis().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_STRONG)).child(name.clone()))
                .child(
                    div()
                        .flex_none()
                        .pl(z(10.))
                        .flex()
                        .gap(z(10.))
                        .when(!is_post && !dm, |d| d.child(phoenix_ui_kit::a11y::named(header_btn("thread-notify", "bell"), gpui::Role::Button, || t!("menu.notify_settings")).tip(t!("menu.notify_settings")).on_click(move |ev, w, _| H::thread_bell(id, ev.position(), w))))
                        .when(!dm, |d| d.child(phoenix_ui_kit::a11y::named(header_btn("thread-more", "more-horizontal"), gpui::Role::Button, || t!("header.more")).tip(t!("header.more")).on_click(move |ev, w, _| H::thread_more(id, ev.position(), w))))
                        .child(phoenix_ui_kit::a11y::named(header_btn("close-thread", "close"), gpui::Role::Button, || t!("common.close")).on_click(cx.listener(|h, _, window, cx| h.thread_close(window, cx)))),
                ),
        )
        .child(body)
        .child(
            div()
                .flex_none()
                .mx(z(phoenix_theme::space::xs()))
                .mb(z(phoenix_theme::space::xs()))
                .rounded(z(8.))
                .border_1()
                .border_color(tk(idx::BORDER_SUBTLE))
                .bg(tk(idx::CHAT_BACKGROUND_DEFAULT))
                .flex()
                .flex_col()
                .children(tray)
                .child(
                    div()
                        .min_h(z(58.))
                        .px(z(16.))
                        .relative()
                        .flex()
                        .items_center()
                        .text_size(z(16.))
                        .line_height(z(22.))
                        .child(div().flex_1().min_w_0().child(Input::new(&input).aria_label(phoenix_i18n::t!("chat.placeholder_thread", name = name)).appearance(false).bordered(false)))
                        .when(empty, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .left(z(18.))
                                    .right(z(16.))
                                    .top_0()
                                    .bottom_0()
                                    .flex()
                                    .items_center()
                                    .text_color(tk(idx::TEXT_MUTED))
                                    .child(div().flex_1().min_w_0().text_ellipsis().child(t!("chat.placeholder_thread", name = name))),
                            )
                        }),
                ),
        )
        .children(overlay)
        .into_any_element()
}
