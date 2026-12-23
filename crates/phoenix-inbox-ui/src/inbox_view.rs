use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use phoenix_home_ui::slices::UiSlices;
use phoenix_host::{AppHost, SharedHost};
use phoenix_model::{Id, Message};
use phoenix_theme::{generated::idx, m, space, z};
use phoenix_ui_kit::{
    shadow::{popout_shadow, shadow_high},
    tag::Tag as _,
    tokens::{named, tk},
    tooltip::Tipped as _,
};

use crate::{
    cards::*,
    host::InboxHost,
    parts::*,
    pins::{PinsHost, close_on_press_outside},
    state::{InboxState, InboxTab, UnreadCard},
};

pub trait InboxViewHost: InboxHost + PinsHost + SharedHost + UiSlices + AppHost<Inbox = InboxState> {
    fn inbox_hides(&self, channel: Id) -> bool;
    fn inbox_unread_card(&self, card: &UnreadCard, ix: usize, cx: &mut Context<Self>) -> AnyElement;
    fn set_inbox_tab_view(&mut self, tab: InboxTab, cx: &mut Context<Self>);
    fn load_inbox_tab_view(&mut self, fresh: bool, cx: &mut Context<Self>);
    fn inbox_mark_all_read(&mut self, cx: &mut Context<Self>);
    fn inbox_confirm_mark_all(&mut self, cx: &mut Context<Self>);
    fn inbox_dismiss_mention(&mut self, id: Id, cx: &mut Context<Self>);
    fn inbox_unsave(&mut self, channel: Id, id: Id, cx: &mut Context<Self>);
    fn inbox_clear_reminder(&mut self, channel: Id, id: Id, cx: &mut Context<Self>);
    fn inbox_sched_send_now(&mut self, id: Id, cx: &mut Context<Self>);
    fn inbox_sched_edit_message(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>);
    fn inbox_sched_edit_time(&mut self, id: Id, at: i64, cx: &mut Context<Self>);
    fn inbox_sched_cancel(&mut self, id: Id, cx: &mut Context<Self>);
    fn inbox_sched_cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn inbox_sched_save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>);
}

pub fn filter_menu<H: InboxViewHost>(i: &InboxState, cx: &mut Context<H>) -> AnyElement {
    let toggle = |f: fn(&mut InboxState)| {
        cx.listener(move |a: &mut H, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<H>| {
            f(a.inbox_mut());
            a.load_inbox_tab_view(true, cx);
            cx.notify();
        })
    };
    let row = |id: &'static str, label: SharedString, on: bool| {
        let spoken = label.clone();
        phoenix_ui_kit::a11y::check(div().id(id), gpui::Role::CheckBox, spoken, on)
            .min_h(z(32.))
            .p(z(8.))
            .rounded(z(4.))
            .cursor_pointer()
            .hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
            .flex()
            .items_center()
            .justify_between()
            .gap(z(8.))
            .text_size(z(14.))
            .line_height(z(18.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
            .child(label)
            .child(
                div()
                    .size(z(18.))
                    .rounded(z(4.))
                    .border_1()
                    .border_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
                    .when(on, |d| d.bg(tk(idx::CONTROL_BRAND_FOREGROUND)).border_color(tk(idx::CONTROL_BRAND_FOREGROUND)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(on, |d| d.child(named("check", 14., gpui::white()))),
            )
    };
    div()
        .absolute()
        .top(z(56.))
        .right(z(56.))
        .w(z(220.))
        .p(z(8.))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGHER))
        .shadow(shadow_high())
        .occlude()
        .flex()
        .flex_col()
        .child(row("f-everyone", phoenix_i18n::t!("inbox.f_everyone"), i.everyone).on_click(toggle(|i| i.everyone = !i.everyone)))
        .child(row("f-roles", phoenix_i18n::t!("inbox.f_roles"), i.roles).on_click(toggle(|i| i.roles = !i.roles)))
        .child(row("f-server", phoenix_i18n::t!("inbox.f_server"), i.this_server).on_click(toggle(|i| i.this_server = !i.this_server)))
        .into_any_element()
}

pub fn inbox_popout<H: InboxViewHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let i = app.inbox();
    if !i.open {
        return None;
    }
    let pending = app.nav().pending_requests();
    let mut controls = div().ml_auto().flex().items_center().gap(z(8.));
    match i.tab {
        InboxTab::Unreads => {
            controls = controls.child(
                phoenix_ui_kit::a11y::named(sm_icon_button("inbox-read-all", "inbox/read-all"), gpui::Role::Button, || phoenix_i18n::t!("inbox.read_all"))
                    .node("button", || "inbox-read-all".into())
                    .tip(phoenix_i18n::t!("inbox.read_all"))
                    .on_click(cx.listener(|a, ev: &gpui::ClickEvent, _, cx| {
                        if ev.modifiers().shift {
                            a.inbox_mark_all_read(cx);
                        } else {
                            a.inbox_confirm_mark_all(cx);
                        }
                    })),
            )
        }
        InboxTab::Mentions => {
            controls = controls.child(phoenix_ui_kit::a11y::named(sm_icon_button("inbox-filter", "inbox/filter"), gpui::Role::Button, || phoenix_i18n::t!("inbox.filter")).node("button", || "inbox-filter".into()).on_click(cx.listener(|a, _, _, cx| {
                a.inbox_mut().filter_menu = !a.inbox().filter_menu;
                cx.notify();
            })))
        }
        _ => {}
    }
    controls = controls.child(
        phoenix_ui_kit::a11y::named(sm_icon_button("inbox-friend-requests", "friends"), gpui::Role::Button, || match pending { 0 => phoenix_i18n::t!("friends.pending"), n => format!("{}, {n}", phoenix_i18n::t!("friends.pending")).into() })
            .px(z(8.))
            .w_auto()
            .min_w(z(32.))
            .gap(z(8.))
            .when(pending > 0, |d| d.child(phoenix_ui_kit::count_badge::badge(pending)))
            .node("button", || "inbox-friend-requests".into())
            .on_click(cx.listener(|a, _, _, cx| {
                a.inbox_mut().open = false;
                a.select_guild(None, cx);
                a.nav_mut().friends_tab = phoenix_home_ui::state::FriendsTab::Pending;
                cx.notify();
            })),
    );
    let header = div()
        .flex_none()
        .pt(z(space::md()))
        .px(z(space::md()))
        .node("header", || "inbox-header".into())
        .child(
            div()
                .flex()
                .items_center()
                .child(named("inbox", 20., tk(idx::ICON_STRONG)).mr(z(8.)))
                .child(div().flex_1().text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).node("heading", || "inbox-title".into()).child(phoenix_i18n::t!("inbox.title")))
                .child(controls),
        )
        .child(tab_bar(i.tab, std::rc::Rc::new(|a: &mut H, t: InboxTab, cx: &mut Context<H>| a.set_inbox_tab_view(t, cx)), cx));

    let inbox_scroll = INBOX_SCROLL.with(|h| h.clone());
    let mut list = div().id("inbox-list").flex_1().min_h_0().overflow_y_scroll().track_scroll(&inbox_scroll).flex().flex_col().node("list", || "inbox-list".into());
    let scroller = |l: gpui::Stateful<gpui::Div>| l.pt(z(16. - STUCK_GAP)).pl(z(16.)).pr(z(24.));
    let mut padded = false;
    match i.tab {
        InboxTab::Mentions => {
            let shown: Vec<&Message> = i.mentions.iter().filter(|m| !app.inbox_hides(m.channel)).collect();
            if shown.is_empty() && !i.loading {
                list = list.child(caught_up(None));
            } else {
                (list, padded) = (scroller(list), true);
            }
            for (ix, m) in shown.into_iter().enumerate() {
                let id = m.id;
                list = list.child(message_entry(app, m, ix, cx, "check", move |a, cx| a.inbox_dismiss_mention(id, cx)));
            }
            if !i.reached_end && !i.mentions.is_empty() && !i.loading {
                list = list.child(
                    div()
                        .id("inbox-more")
                        .pb(z(16.))
                        .flex()
                        .justify_center()
                        .child(sm_text_button("inbox-more-btn", phoenix_i18n::t!("common.load_more"), false).on_click(cx.listener(|a, _, _, cx| a.load_inbox_tab_view(false, cx)))),
                );
            }
        }
        InboxTab::Saved => {
            if i.saved.is_empty() && !i.loading {
                list = list.child(upsell(
                    "inbox/bookmark",
                    phoenix_i18n::t!("inbox.saved_title"),
                    bold_middle(phoenix_i18n::t!("inbox.saved_body_a"), phoenix_i18n::t!("inbox.saved_body_b"), phoenix_i18n::t!("inbox.saved_body_c")),
                    wumpus_demo(false, phoenix_i18n::stamps::format_time_full(chrono::Local::now().timestamp())),
                ));
            } else {
                (list, padded) = (scroller(list), true);
            }
            for (ix, m) in i.saved.iter().enumerate() {
                let (ch, id) = (m.channel, m.id);
                list = list.child(message_entry(app, m, ix, cx, "close", move |a, cx| a.inbox_unsave(ch, id, cx)));
            }
        }
        InboxTab::Reminders if !phoenix_actions::reminders::list().is_empty() => {
            (list, padded) = (scroller(list), true);
            for (ix, m) in phoenix_actions::reminders::list().into_iter().enumerate() {
                let (ch, id) = (m.channel, m.id);
                list = list.child(message_entry(app, &m, ix, cx, "check", move |a, cx| a.inbox_clear_reminder(ch, id, cx)));
            }
        }
        InboxTab::Reminders => {
            list = list.child(upsell(
                "inbox/clock",
                phoenix_i18n::t!("inbox.reminders_title"),
                bold_middle(phoenix_i18n::t!("inbox.reminders_body_a"), phoenix_i18n::t!("inbox.reminders_body_b"), phoenix_i18n::t!("inbox.reminders_body_c")),
                wumpus_demo(true, phoenix_i18n::stamps::format_time_full(chrono::Local::now().timestamp())),
            ));
        }
        InboxTab::Scheduled if !i.scheduled.is_empty() => {
            (list, padded) = (scroller(list), true);
            for (ix, m) in i.scheduled.iter().enumerate() {
                let (id, at) = (m.id, m.timestamp);
                let tip = phoenix_ui_kit::tooltip::tip;
                let buttons = vec![
                    phoenix_ui_kit::a11y::named(sm_icon_button(("sched-send", id.0), "send"), gpui::Role::Button, || phoenix_i18n::t!("sched.send_now"))
                        .tooltip(tip(phoenix_i18n::t!("sched.send_now")))
                        .on_click(cx.listener(move |a, _, _, cx| a.inbox_sched_send_now(id, cx))),
                    phoenix_ui_kit::a11y::named(sm_icon_button(("sched-text", id.0), "pen"), gpui::Role::Button, || phoenix_i18n::t!("sched.edit_message"))
                        .tooltip(tip(phoenix_i18n::t!("sched.edit_message")))
                        .on_click(cx.listener(move |a, _, w, cx| a.inbox_sched_edit_message(id, w, cx))),
                    phoenix_ui_kit::a11y::named(sm_icon_button(("sched-edit", id.0), "inbox/clock"), gpui::Role::Button, || phoenix_i18n::t!("sched.edit_time"))
                        .tooltip(tip(phoenix_i18n::t!("sched.edit_time")))
                        .on_click(cx.listener(move |a, _, _, cx| a.inbox_sched_edit_time(id, at, cx))),
                    phoenix_ui_kit::a11y::named(sm_icon_button(("sched-cancel", id.0), "settings/circle-x"), gpui::Role::Button, || phoenix_i18n::t!("sched.cancel"))
                        .tooltip(tip(phoenix_i18n::t!("sched.cancel")))
                        .on_click(cx.listener(move |a, _, _, cx| a.inbox_sched_cancel(id, cx))),
                ];
                let editor = i.sched_edit.as_ref().filter(|e| e.id == id).map(|e| {
                    phoenix_chat_ui::message_ext::edit_frame(&e.input, &cx.entity(), |a: &mut H, w, cx| a.inbox_sched_cancel_edit(w, cx), |a: &mut H, w, cx| a.inbox_sched_save_edit(w, cx))
                        .into_any_element()
                });
                let s = stick(ix, head_height(app, m.channel, false));
                list = list.child(
                    inbox_box()
                        .node("listitem", move || format!("inbox-scheduled-{}", id.0))
                        .flex_col_reverse()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .pt(z(8.))
                                        .text_size(z(12.))
                                        .line_height(z(16.))
                                        .text_color(tk(idx::TEXT_MUTED))
                                        .child(phoenix_chat_ui::scheduled::done_text(at)),
                                )
                                .child(div().pt(z(12.)).pb(z(12.)).child(phoenix_ui_kit::a11y::scoped(("inbox-msg", id.0), cozy_message_with(app, m, 2., cx, editor)))),
                        )
                        .child(sticky_head(div().id(("sched-head", id.0)).child(channel_head(app, m.channel, buttons, s)), s)),
                );
            }
        }
        InboxTab::Scheduled => {
            list = list.child(upsell(
                "inbox/schedule",
                phoenix_i18n::t!("inbox.scheduled_title"),
                bold_middle(phoenix_i18n::t!("inbox.scheduled_body_a"), phoenix_i18n::t!("inbox.scheduled_body_b"), phoenix_i18n::t!("inbox.scheduled_body_c")),
                scheduled_demo(),
            ));
        }
        InboxTab::Unreads => {
            let shown: Vec<&UnreadCard> = i.unreads.iter().filter(|c| !app.inbox_hides(c.entry.channel)).collect();
            if shown.is_empty() {
                list = list.child(caught_up(Some(phoenix_i18n::t!("inbox.unreads_tip"))));
            } else {
                (list, padded) = (scroller(list), true);
            }
            let mut prev_sort = None;
            let mut ix = 0;
            for card in shown.into_iter().filter(|c| c.loaded) {
                let sort = card.entry.sort;
                if prev_sort != Some(sort) {
                    let label = match sort {
                        crate::inbox_unreads::SORT_REALLY_OLD => Some(phoenix_i18n::t!("inbox.older_than_10_days")),
                        crate::inbox_unreads::SORT_NO_NOTIFICATIONS => Some(phoenix_i18n::t!("inbox.notifications_disabled")),
                        _ => None,
                    };
                    if let Some(l) = label {
                        list = list.child(day_divider(l).flex_none().mx(z(0.)).mt(z(48.)).mb(z(32.)));
                        ix += 1;
                    }
                }
                prev_sort = Some(sort);
                list = list.child(app.inbox_unread_card(card, ix, cx));
                ix += 1;
            }
            if i.unreads_loading {
                list = list.child(loading_spinner(!i.unreads.iter().any(|c| c.loaded)));
            }
        }
    }
    if i.loading {
        let empty = match i.tab {
            InboxTab::Mentions => i.mentions.is_empty(),
            InboxTab::Saved => i.saved.is_empty(),
            InboxTab::Scheduled => i.scheduled.is_empty(),
            _ => true,
        };
        list = list.child(loading_spinner(empty));
    }
    let filter = (i.filter_menu && i.tab == InboxTab::Mentions).then(|| filter_menu(i, cx));
    Some(
        gpui::deferred(
            div()
                .id("inbox-popout")
                .debug_selector(|| "inbox-popout".into()).tag(|| "inbox-popout".into())
                .map(|d| close_on_press_outside(d, cx))
                .absolute()
                .top(z(m::TITLE_BAR_H + 4.))
                .right(z(phoenix_shell_ui::title_bar::inbox_right_inset()))
                .w(z(560.))
                .max_h(gpui::relative(match H::viewport_h_css() {
                    h if h > 0. && h <= 700. => 0.85,
                    h if h > 0. && h <= 800. => 0.8,
                    _ => 0.7,
                }))
                .rounded(z(8.))
                .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
                .shadow(popout_shadow())
                .occlude()
                .flex()
                .flex_col()
                .child(header)
                .child(
                    div().flex_1().min_h_0().flex().flex_col().when(padded, |d| d.pt(z(STUCK_GAP))).child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .child(list)
                            .children(phoenix_ui_kit::scrollbar::thin_scrollbar_div(&inbox_scroll)),
                    ),
                )
                .children(filter),
        )
        .with_priority(10)
        .into_any_element(),
    )
}
