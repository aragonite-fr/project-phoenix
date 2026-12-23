use std::rc::Rc;

use gpui::{App, ClickEvent, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px};
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::controls::{BtnKind, button_sm};

use crate::tk;

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct NewMessagesBar {
    text: SharedString,
    on_jump: Handler,
    on_mark_read: Handler,
    pill: Option<gpui::AnyElement>,
}

impl NewMessagesBar {
    pub fn new(text: SharedString, on_jump: impl Fn(&mut Window, &mut App) + 'static, on_mark_read: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self { text, on_jump: Rc::new(on_jump), on_mark_read: Rc::new(on_mark_read), pill: None }
    }

    pub fn pill(mut self, pill: Option<gpui::AnyElement>) -> Self {
        self.pill = pill;
        self
    }
}

impl RenderOnce for NewMessagesBar {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (jump, read) = (self.on_jump, self.on_mark_read);
        div()
            .id("new-messages-bar")
            .absolute()
            .top_0()
            .left(z(8.))
            .right(z(16.))
            .h(z(32.))
            .px(z(16.))
            .rounded_b(z(8.))
            .border_1()
            .border_color(tk(idx::BORDER_SUBTLE))
            .bg(tk(idx::BRAND_500))
            .shadow(vec![gpui::BoxShadow {
                color: gpui::hsla(0., 0., 0., 0.2),
                offset: gpui::point(px(0.), px(1.)),
                blur_radius: px(0.),
                spread_radius: px(0.),
                inset: false,
            }])
            .flex()
            .items_center()
            .text_size(z(14.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(tk(idx::WHITE))
            .children(self.pill.map(|p| div().flex_none().ml(z(-8.)).child(p)))
            .child(
                phoenix_ui_kit::a11y::named(div().id("new-messages-jump"), gpui::Role::Button, || self.text.clone())
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .pl(z(4.))
                    .pr(z(12.))
                    .cursor_pointer()
                    .on_click(move |_: &ClickEvent, w, cx| jump(w, cx))
                    .child(div().truncate().child(self.text)),
            )
            .child(
                phoenix_ui_kit::a11y::named(div().id("mark-read"), gpui::Role::Button, || phoenix_i18n::t!("menu.mark_read"))
                    .flex_none()
                    .flex()
                    .items_center()
                    .py(z(4.))
                    .pl(z(4.))
                    .pr(z(8.))
                    .rounded(z(8.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)))
                    .on_click(move |_: &ClickEvent, w, cx| {
                        cx.stop_propagation();
                        read(w, cx)
                    })
                    .child(phoenix_i18n::t!("menu.mark_read"))
                    .child(gpui::svg().path(phoenix_theme::icons::path("chat-check")).flex_none().size(z(16.)).ml(z(8.)).mt(z(-1.)).text_color(tk(idx::WHITE))),
            )
    }
}

#[derive(IntoElement)]
pub struct JumpBar {
    reply: bool,
    loading: Option<std::time::Instant>,
    on_go: Handler,
}

impl JumpBar {
    pub fn new(reply: bool, loading: Option<std::time::Instant>, on_go: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self { reply: reply && loading.is_none(), loading, on_go: Rc::new(on_go) }
    }
}

impl RenderOnce for JumpBar {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (a, b) = (self.on_go.clone(), self.on_go);
        let (reply, loading) = (self.reply, self.loading);
        div().absolute().bottom(z(36.)).left_0().right(z(16.)).flex().justify_center().child(
            div()
                .id("jump-present")
                .min_w(z(284.))
                .min_h(z(44.))
                .py(z(8.))
                .px(z(12.))
                .rounded(z(16.))
                .border_1()
                .border_color(tk(idx::BORDER_NORMAL))
                .bg(tk(idx::BACKGROUND_SURFACE_HIGHEST))
                .shadow(phoenix_ui_kit::shadow::shadow_medium())
                .cursor_pointer()
                .flex()
                .items_center()
                .text_color(tk(idx::TEXT_DEFAULT))
                .when(loading.is_none(), |d| d.on_click(move |_: &ClickEvent, w, cx| a(w, cx)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .pl(z(4.))
                        .pr(z(12.))
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(if reply { phoenix_i18n::t!("chat.viewing_reply") } else { phoenix_i18n::t!("chat.older") }),
                )
                .child(match loading {
                    Some(since) => div()
                        .id("jump-present-loading")
                        .pr(z(12.))
                        .child(phoenix_ui_kit::spinner::pulsing_ellipsis(since, tk(idx::WHITE)))
                        .into_any_element(),
                    None => button_sm("jump-present-btn", if reply { phoenix_i18n::t!("chat.jump_original") } else { phoenix_i18n::t!("chat.jump_present") }, BtnKind::Primary)
                        .on_click(move |_: &ClickEvent, w, cx| b(w, cx))
                        .into_any_element(),
                }),
        )
    }
}

pub trait BarsHost: crate::actions::ChatActionsHost {
    fn bar_time_short(ts: i64) -> SharedString {
        phoenix_i18n::stamps::format_time_short(ts)
    }
    fn bar_day(ts: i64) -> SharedString {
        phoenix_i18n::stamps::format_day(ts)
    }
    fn bar_jump_to_first_unread(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) {
        crate::actions::ChatActionsHost::jump_to_first_unread(self, window, cx)
    }
    fn bar_mark_read(&mut self, cx: &mut gpui::Context<Self>);
    fn bar_jump_to_message(&mut self, channel: phoenix_model::Id, msg: phoenix_model::Id, cx: &mut gpui::Context<Self>) {
        crate::actions::ChatActionsHost::jump_to_message(self, channel, msg, cx)
    }
    fn bar_jump_to_present(&mut self, cx: &mut gpui::Context<Self>) {
        crate::actions::ChatActionsHost::jump_to_present(self, cx)
    }
}

pub fn new_messages_text<H: BarsHost>(nm: crate::state::NewMessages) -> SharedString {
    let crate::state::NewMessages { count: n, since: ts, estimated } = nm;
    let today = chrono::TimeZone::timestamp_opt(&chrono::Local, ts, 0)
        .single()
        .is_some_and(|d| d.date_naive() == chrono::Local::now().date_naive());
    let since: SharedString = if today {
        H::bar_time_short(ts)
    } else {
        phoenix_i18n::t!("chat.new_since_date", date = H::bar_day(ts), time = H::bar_time_short(ts))
    };
    if estimated {
        phoenix_i18n::t!("chat.new_since_estimated", n = n, since = since)
    } else if n == 1 {
        phoenix_i18n::t!("chat.new_since_one", since = since)
    } else {
        phoenix_i18n::t!("chat.new_since_many", n = n, since = since)
    }
}

pub fn new_messages_bar<H: BarsHost>(nm: Option<crate::state::NewMessages>, pill: Option<gpui::AnyElement>, cx: &mut gpui::Context<H>) -> Option<gpui::AnyElement> {
    let text = new_messages_text::<H>(nm?);
    let (j, r) = (cx.entity().downgrade(), cx.entity().downgrade());
    Some(
        NewMessagesBar::new(
            text,
            move |w, cx| {
                j.update(cx, |a, cx| a.bar_jump_to_first_unread(w, cx)).ok();
            },
            move |_, cx| {
                r.update(cx, |a, cx| a.bar_mark_read(cx)).ok();
            },
        )
        .pill(pill)
        .into_any_element(),
    )
}

pub fn jump_bar<H: BarsHost>(scrolled_up: bool, reply: Option<(phoenix_model::Id, phoenix_model::Id)>, loading: Option<std::time::Instant>, cx: &mut gpui::Context<H>) -> Option<gpui::AnyElement> {
    if !scrolled_up {
        return None;
    }
    let e = cx.entity().downgrade();
    Some(
        JumpBar::new(reply.is_some(), loading, move |_, cx| {
            e.update(cx, |a, cx| match reply {
                Some((ch, msg)) => a.bar_jump_to_message(ch, msg, cx),
                None => a.bar_jump_to_present(cx),
            })
            .ok();
        })
        .into_any_element(),
    )
}
