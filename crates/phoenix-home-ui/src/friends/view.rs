use gpui::{
    AnyElement, Context, Focusable, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::*, px,
};
use gpui_component::Sizable as _;
use gpui_component::input::{Input, InputEvent, InputState};
use phoenix_backend::types::home::{NavRequest, RelAction, Relationship, RelationshipKind};
use phoenix_model::{Id, Presence};
use phoenix_ui_kit::count_badge::badge;
use phoenix_theme::{Palette, c, generated::idx, m, tok, z};
use phoenix_ui_kit::icon::{Icon, icon};
use phoenix_ui_kit::tag::Tag as _;
use phoenix_ui_kit::tooltip::Tipped as _;

use super::{model::*, parts::*};
use crate::{
    host::FriendsHost,
    state::{FriendsTab, HomeView},
};

pub fn render<H: FriendsHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) -> impl IntoElement {
    if app.nav().home == HomeView::MessageRequests {
        return crate::requests::view::render(app, cx);
    }
    if app.nav().friends_tab == FriendsTab::AddFriend && app.nav().add_friend_input.is_none() {
        ensure_add_input(app, window, cx);
    }
    if app.nav().friends_search.is_none() {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(phoenix_i18n::t!("search.placeholder")));
        let sub = cx.subscribe_in(&input, window, |_: &mut H, _, ev: &InputEvent, _w, cx| {
            if let InputEvent::Change = ev {
                cx.notify();
            }
        });
        app.nav_mut().subs.push(sub);
        app.nav_mut().friends_search = Some(input);
    }
    if let Some(i) = app.nav().friends_search.clone() {
        H::keep_placeholder(&i, "search.placeholder", window, cx);
    }
    if let Some(i) = app.nav().add_friend_input.clone() {
        H::keep_placeholder(&i, "friends.add_placeholder", window, cx);
        if app.nav().add_friend_reset {
            i.update(cx, |s, cx| {
                s.set_value("", window, cx);
                s.focus(window, cx);
            });
        }
    }
    if let Some(n) = app.nav().add_friend_note.clone()
        && std::mem::take(&mut app.nav_mut().add_friend_reset)
    {
        n.update(cx, |s, cx| s.set_value("", window, cx));
    }
    let body: AnyElement = match app.nav().friends_tab {
        FriendsTab::AddFriend => add_friend(app, window, cx).into_any_element(),
        tab => list(app, tab, cx).into_any_element(),
    };
    let sf = window.scale_factor().max(1.);
    let hair = px((phoenix_theme::zoom() * sf).floor().max(1.) / sf);
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .bg(c(Palette::BG_PRIMARY))
        .border_t(hair)
        .border_color(c(Palette::APP_FRAME_BORDER))
        .child(header(app, cx))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_row()
                .child(div().flex_1().min_w_0().h_full().node("tabpanel", || "friends-column".into()).child(body))
                .when(phoenix_shell_ui::title_bar::active_now_shown(phoenix_ui_kit::viewport::viewport_w_css()), |d| d.child(super::active_now::active_now(app, cx))),
        )
        .into_any_element()
}

fn ensure_add_input<H: FriendsHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    use crate::add_friend::{NOTE_MAX, TAG_MAX};
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(phoenix_i18n::t!("friends.add_placeholder")));
    let last = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let sub = cx.subscribe_in(&input, window, move |this: &mut H, st, ev: &InputEvent, window, cx| match ev {
        InputEvent::PressEnter { .. } => {
            if this.nav().add_friend.can_send {
                send_request(this, cx);
            }
        }
        InputEvent::Change => {
            let now = st.read(cx).value().to_string();
            let now = match phoenix_modals_ui::fields::clamp_insert(&last.borrow(), &now, TAG_MAX) {
                Some((text, cursor)) => {
                    st.update(cx, |s, cx| {
                        s.set_value(text.clone(), window, cx);
                        s.set_selected_range(cursor..cursor, cx);
                    });
                    text
                }
                None => now,
            };
            this.nav_mut().add_friend.on_change(&now);
            this.nav_mut().add_friend_success_tag = None;
            *last.borrow_mut() = now;
            cx.notify();
        }
        _ => {}
    });
    app.nav_mut().subs.push(sub);
    app.nav_mut().add_friend_input = Some(input);
    let note = cx.new(|cx| {
        gpui_component::input::TextareaState::new(window, cx).auto_grow(2, 2).placeholder(phoenix_i18n::t!("friends.add_note_placeholder"))
    });
    let last = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let sub = cx.subscribe_in(&note, window, move |_: &mut H, st, ev: &InputEvent, window, cx| {
        if !matches!(ev, InputEvent::Change) {
            return;
        }
        let raw = st.read(cx).value().to_string();
        let flat = raw.replace('\n', "");
        let next = phoenix_modals_ui::fields::clamp_insert(&last.borrow(), &flat, NOTE_MAX).map(|(t, _)| t).unwrap_or(flat);
        if next != raw {
            let cursor = next.len();
            st.update(cx, |s, cx| {
                s.set_value(next.clone(), window, cx);
                s.set_selected_range(cursor..cursor, cx);
            });
        }
        *last.borrow_mut() = next;
        cx.notify();
    });
    app.nav_mut().subs.push(sub);
    app.nav_mut().add_friend_note = Some(note);
}

fn send_request<H: FriendsHost>(app: &mut H, cx: &mut Context<H>) {
    use crate::add_friend as af;
    let Some(input) = app.nav().add_friend_input.clone() else { return };
    let tag = af::normalize(&input.read(cx).value());
    let raw_note = app.nav().add_friend_note.as_ref().map(|n| n.read(cx).value().to_string()).unwrap_or_default();
    if !af::valid(&tag) {
        app.nav_mut().add_friend.on_error(phoenix_i18n::t!("friends.request_failed"));
        cx.notify();
        return;
    }
    if af::note_too_long(&raw_note) {
        app.nav_mut().add_friend.on_error(phoenix_i18n::t!("friends.err_note"));
        cx.notify();
        return;
    }
    let note = af::clean_note(&raw_note);
    app.nav_request(NavRequest::Relationship { user: Id(0), action: RelAction::AddByTag { tag: tag.clone(), note } }, cx, move |this, res, _cx| {
        match res {
            Ok(_) => {
                this.nav_mut().add_friend.on_success(&tag);
                this.nav_mut().add_friend_success_tag = Some(tag.clone().into());
                this.nav_mut().add_friend_reset = true;
            }
            Err(e) => {
                let f = af::Failure::decode(&e.0).unwrap_or(af::Failure { status: 0, code: None, note_rejected: false });
                if let Some(d) = af::dialog(&f, &tag) {
                    open_failure_dialog::<H>(d);
                }
                this.nav_mut().add_friend.on_error(af::inline_error(&f, &tag));
            }
        }
    });
}

fn open_failure_dialog<H: FriendsHost>(d: crate::add_friend::Dialog) {
    use crate::add_friend::Dialog;
    let (title, body, ok) = match d {
        Dialog::TooFast => (phoenix_i18n::t!("friends.too_fast_title"), phoenix_i18n::t!("friends.too_fast_body"), phoenix_i18n::t!("friends.too_fast_ok")),
        Dialog::VerifyEmail => (phoenix_i18n::t!("friends.verify_title"), phoenix_i18n::t!("friends.verify_body"), phoenix_i18n::t!("friends.verify_ok")),
        Dialog::Failed(body) => (phoenix_i18n::t!("friends.fail_title"), body, phoenix_i18n::t!("friends.fail_ok")),
    };
    H::open_notice_dialog(title, body, ok);
}

fn header<H: FriendsHost>(app: &H, cx: &mut Context<H>) -> impl IntoElement {
    let pending = app.nav().pending_requests();
    let friends = app.nav().count(RelationshipKind::Friend);
    let online = app.nav().relationships.iter().any(|r| r.kind == RelationshipKind::Friend && app.presence_of(r.user) != Presence::Offline);
    let has_pending = app.nav().count(RelationshipKind::Incoming) + app.nav().count(RelationshipKind::Outgoing) > 0;
    let pill = || {
        div()
            .mx(z(8.))
            .px(z(12.))
            .py(z(4.))
            .h(z(32.))
            .rounded(z(8.))
            .flex()
            .items_center()
            .gap(z(6.))
            .cursor_pointer()
            .text_size(z(16.))
            .line_height(z(20.))
    };
    let tab = |id: &'static str, label: SharedString, t: FriendsTab, cx: &mut Context<H>| {
        let sel = app.nav().friends_tab == t;
        let spoken = label.clone();
        phoenix_ui_kit::a11y::named(pill().id(id), gpui::Role::Tab, || match t {
            FriendsTab::Pending if pending > 0 => format!("{spoken}, {pending}").into(),
            _ => spoken.clone(),
        })
            .when(phoenix_ui_kit::a11y::on(), |d| d.aria_selected(sel))
            .text_color(c(tok(if sel { idx::TEXT_STRONG } else { idx::TEXT_SUBTLE })))
            .when(sel, |d| d.bg(c(tok(idx::BACKGROUND_MOD_STRONG))))
            .when(!sel, |d| {
                d.hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))).text_color(c(tok(idx::TEXT_STRONG))))
                    .active(|s| s.bg(c(tok(idx::BACKGROUND_MOD_STRONG))).text_color(c(tok(idx::TEXT_STRONG))))
            })
            .node(if sel { "tab-selected" } else { "tab" }, move || format!("friends-{id}"))
            .on_click(cx.listener(move |a, _, _, cx| {
                a.nav_mut().friends_tab = t;
                cx.notify();
            }))
            .child(label)
            .when(t == FriendsTab::Pending && pending > 0, |d| d.child(badge(pending)))
    };
    let add_sel = app.nav().friends_tab == FriendsTab::AddFriend;
    div()
        .h(px(m::HEADER_H))
        .flex_none()
        .pl(z(phoenix_theme::space::md()))
        .pr(z(8.))
        .py(z(8.))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(c(Palette::HEADER_SHADOW))
        .node("header", || "friends-header".into())
        .child(div().size(z(32.)).flex().items_center().justify_center().child(icon(Icon::Friends, 20. * phoenix_theme::zoom(), c(Palette::CHANNEL_ICON))))
        .child(
            div()
                .mr(z(8.))
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(Palette::TEXT_HEADER))
                .node("heading", || "friends-title".into())
                .child(phoenix_i18n::t!("friends.title")),
        )
        .child(div().mx(z(4.)).size(z(4.)).rounded_full().bg(c(Palette::BG_MOD_SELECTED)))
        .when(online, |d| d.child(tab("tab-online", phoenix_i18n::t!("status.online"), FriendsTab::Online, cx)))
        .when(friends > 0, |d| d.child(tab("tab-all", phoenix_i18n::t!("friends.all"), FriendsTab::All, cx)))
        .when(has_pending, |d| d.child(tab("tab-pending", phoenix_i18n::t!("friends.pending"), FriendsTab::Pending, cx)))
        .child(
            phoenix_ui_kit::a11y::named(pill().id("tab-add"), gpui::Role::Tab, || phoenix_i18n::t!("friends.add_tab"))
                .when(phoenix_ui_kit::a11y::on(), |d| d.aria_selected(add_sel))
                .when(add_sel, |d| d.bg(c(tok(idx::OPACITY_BLURPLE_16))).text_color(c(tok(idx::TEXT_BRAND))))
                .when(!add_sel, |d| {
                    d.bg(c(tok(idx::CONTROL_PRIMARY_BACKGROUND_DEFAULT)))
                        .text_color(gpui::white())
                        .hover(|s| s.bg(c(tok(idx::CONTROL_PRIMARY_BACKGROUND_HOVER))))
                        .active(|s| s.bg(c(tok(idx::CONTROL_PRIMARY_BACKGROUND_ACTIVE))))
                })
                .node(if add_sel { "tab-selected" } else { "tab" }, || "friends-tab-add".into())
                .on_click(cx.listener(|a, _, _, cx| {
                    a.nav_mut().friends_tab = FriendsTab::AddFriend;
                    cx.notify();
                }))
                .child(div().font_weight(FontWeight::MEDIUM).child(phoenix_i18n::t!("friends.add_tab"))),
        )
        .child(div().flex_1())
        .when(phoenix_shell_ui::title_bar::friends_invite_shown(phoenix_ui_kit::viewport::viewport_w_css()), |d| {
            d.child(
                div()
                    .pl(z(10.))
                    .pr(z(8.))
                    .child(
                        phoenix_ui_kit::a11y::named(div().id("fr-new-group-dm"), gpui::Role::Button, || phoenix_i18n::t!("friends.new_group_dm"))
                            .group("fr-new-group-dm")
                            .size(z(32.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .node("button", || "friends-new-group-dm".into())
                            .tip(phoenix_i18n::t!("friends.new_group_dm"))
                            .on_click(cx.listener(|a, _, _, cx| a.open_group_dm_picker(cx)))
                            .child(
                                gpui::svg()
                                    .path(phoenix_theme::icons::path("new-group-dm"))
                                    .size(z(20.))
                                    .text_color(c(tok(idx::ICON_MUTED)))
                                    .group_hover("fr-new-group-dm", |s| s.text_color(c(tok(idx::ICON_SUBTLE)))),
                            ),
                    ),
            )
        })
}

fn visible<H: FriendsHost>(app: &H, tab: FriendsTab) -> Vec<Relationship> {
    let mut v: Vec<Relationship> = app
        .nav()
        .relationships
        .iter()
        .filter(|r| app.known_user(r.user).is_some() && in_tab(r, tab, app.presence_of(r.user) != Presence::Offline))
        .cloned()
        .collect();
    order(
        &mut v,
        |r| {
            let u = app.known_user(r.user);
            r.nickname
                .as_ref()
                .map(|n| n.to_lowercase())
                .unwrap_or_else(|| u.map(|u| u.display_name.to_lowercase()).unwrap_or_default())
        },
        tab,
    );
    v
}

fn list<H: FriendsHost>(app: &H, tab: FriendsTab, cx: &mut Context<H>) -> impl IntoElement {
    let q = app.nav().friends_search.as_ref().map(|i| i.read(cx).value().to_lowercase()).unwrap_or_default();
    let rows: Vec<Relationship> = visible(app, tab)
        .into_iter()
        .filter(|r| app.known_user(r.user).is_some_and(|u| matches_query(r, &u.name, Some(u.display_name.as_ref()), &q)))
        .collect();
    let others = tab == FriendsTab::Pending
        && app.nav().relationships.iter().any(|r| r.kind == RelationshipKind::Incoming && (r.spam || r.ignored));
    let search = div()
        .flex_none()
        .mt(z(12.))
        .mr(z(16.))
        .mb(z(8.))
        .ml(z(24.))
        .h(z(40.))
        .pl(z(4.))
        .gap(z(4.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(Palette::BG_MOD_SELECTED))
        .bg(c(gpui_input_bg()))
        .flex()
        .items_center()
        .node("searchbox", || "friends-search".into())
        .child(div().size(z(30.)).flex().items_center().justify_center().child(icon(Icon::Search, 16. * phoenix_theme::zoom(), c(Palette::TEXT_MUTED))))
        .when_some(app.nav().friends_search.clone(), |d, i| {
            d.child(div().flex_1().child(Input::new(&i).aria_label(phoenix_i18n::t!("search.placeholder")).appearance(false).bordered(false).pl(z(0.)).text_size(z(16.)).line_height(z(20.))))
        });
    if rows.is_empty() && q.is_empty() {
        return empty_state(tab, others, cx).into_any_element();
    }
    let scroll = FRIENDS_SCROLL.with(|h| h.clone());
    let mut col =
        div().id("friends-list").size_full().overflow_y_scroll().track_scroll(&scroll).pb(z(8.)).pr(z(16.)).flex().flex_col().node("list", || "friends-list".into());
    if rows.is_empty() {
        col = col.child(
            div().flex_1().flex().items_center().justify_center().child(
                div()
                    .w_full()
                    .max_w(z(440.))
                    .mt(z(8.))
                    .text_center()
                    .text_size(z(16.))
                    .line_height(z(20.))
                    .text_color(c(tok(idx::TEXT_MUTED)))
                    .child(phoenix_i18n::t!("friends.empty_search")),
            ),
        );
    } else {
        let incoming = rows.iter().filter(|r| r.kind == RelationshipKind::Incoming).count();
        let mut sections: Vec<(SharedString, Vec<Relationship>)> = Vec::new();
        match tab {
            FriendsTab::Pending => {
                let (inc, out): (Vec<_>, Vec<_>) = rows.into_iter().partition(|r| r.kind == RelationshipKind::Incoming);
                if !inc.is_empty() {
                    sections.push((phoenix_i18n::t!("friends.sec_received", n = inc.len()), inc));
                }
                if !out.is_empty() {
                    sections.push((phoenix_i18n::t!("friends.sec_sent", n = out.len()), out));
                }
            }
            FriendsTab::Online => sections.push((phoenix_i18n::t!("friends.sec_online", n = rows.len()), rows)),
            FriendsTab::All => sections.push((phoenix_i18n::t!("friends.sec_all", n = rows.len()), rows)),
            _ => sections.push((phoenix_i18n::t!("friends.sec_blocked", n = rows.len()), rows)),
        }
        for (n, (title, rows)) in sections.into_iter().enumerate() {
            let clear = tab == FriendsTab::Pending && n == 0 && incoming >= 5;
            col = col.child(
                div()
                    .h(z(50.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex_grow(1.)
                            .ml(z(24.))
                            .mr(z(20.))
                            .text_size(z(14.))
                            .line_height(z(18.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c(Palette::TEXT_NORMAL))
                            .node_opt("heading", phoenix_ui_kit::tag::seq("friends-section-title"))
                            .child(title),
                    )
                    .when(clear, |d| {
                        d.child(
                            text_button("fr-clear-all", phoenix_i18n::t!("friends.clear_all"), 14., 18., idx::TEXT_BRAND)
                                .mr(z(24.))
                                .on_click(cx.listener(move |a, _, _, cx| a.confirm_clear_pending(incoming, cx))),
                        )
                    }),
            );
            for r in rows {
                col = col.child(div().flex_none().h(z(1.)).ml(z(30.)).mr(z(20.)).bg(c(Palette::DIVIDER)));
                col = col.child(friend_row(app, &r, cx));
            }
        }
        if others {
            col = col.child(
                text_button("fr-other-requests", phoenix_i18n::t!("friends.view_other_requests"), 12., 16., idx::TEXT_STRONG)
                    .mx(z(24.))
                    .py(z(4.))
                    .pr(z(8.))
                    .on_click(cx.listener(|a, _, _, cx| a.open_spam_requests(cx))),
            );
        }
    }
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(search)
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(col)
                .children(phoenix_ui_kit::scrollbar::auto_scrollbar_div(&scroll)),
        )
        .into_any_element()
}

fn empty_state<H: FriendsHost>(tab: FriendsTab, others: bool, cx: &mut Context<H>) -> impl IntoElement {
    let msg = match tab {
        FriendsTab::Online => phoenix_i18n::t!("friends.empty_online"),
        FriendsTab::Pending => phoenix_i18n::t!("friends.empty_pending"),
        FriendsTab::Blocked => phoenix_i18n::t!("friends.empty_blocked"),
        _ => phoenix_i18n::t!("friends.empty_all"),
    };
    let button: Option<AnyElement> = match tab {
        FriendsTab::All => Some(
            phoenix_ui_kit::controls::button("friends-empty-add", phoenix_i18n::t!("friends.add_tab"), phoenix_ui_kit::controls::BtnKind::Primary)
                .mt(z(20.))
                .on_click(cx.listener(|a, _, _, cx| {
                    a.nav_mut().friends_tab = FriendsTab::AddFriend;
                    cx.notify();
                }))
                .into_any_element(),
        ),
        FriendsTab::Pending if others => Some(
            phoenix_ui_kit::controls::button("friends-empty-spam", phoenix_i18n::t!("friends.view_spam_requests"), phoenix_ui_kit::controls::BtnKind::Secondary)
                .mt(z(20.))
                .h(z(32.))
                .min_w(z(60.))
                .px(z(12.))
                .text_size(z(14.))
                .line_height(z(18.))
                .on_click(cx.listener(|a, _, _, cx| a.open_spam_requests(cx)))
                .into_any_element(),
        ),
        _ => None,
    };
    div().size_full().flex().items_center().justify_center().child(
        div()
            .w_full()
            .max_w(z(440.))
            .flex()
            .flex_col()
            .items_center()
            .child(div().mt(z(8.)).text_center().text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_MUTED))).child(msg))
            .children(button),
    )
}

thread_local! {
    static DISCOVERY_ARROW_W: std::cell::Cell<f32> = const { std::cell::Cell::new(20.) };
}

thread_local! {
    static FRIENDS_SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
}

fn friend_row<H: FriendsHost>(app: &H, r: &Relationship, cx: &mut Context<H>) -> impl IntoElement {
    let user = r.user;
    let u = app.known_user(user);
    let p = app.presence_of(user);
    let name = r
        .nickname
        .clone()
        .or_else(|| u.map(|u| u.display_name.clone()))
        .unwrap_or_else(|| SharedString::from(user.0.to_string()));
    let username = u.map(|u| u.name.clone()).unwrap_or_default();
    let sub: SharedString = match r.kind {
        RelationshipKind::None => SharedString::default(),
        RelationshipKind::Incoming | RelationshipKind::Outgoing => username.clone(),
        RelationshipKind::Blocked => phoenix_i18n::t!("friends.blocked"),
        RelationshipKind::Friend if r.ignored => phoenix_i18n::t!("friends.ignored"),
        RelationshipKind::Friend => app.nav().activities.get(&user).cloned().unwrap_or_else(|| {
            match p {
                Presence::Online => phoenix_i18n::t!("status.online"),
                Presence::Idle => phoenix_i18n::t!("status.idle"),
                Presence::Dnd => phoenix_i18n::t!("status.dnd"),
                Presence::Offline => phoenix_i18n::t!("status.offline"),
            }
        }),
    };
    let pending = matches!(r.kind, RelationshipKind::Incoming | RelationshipKind::Outgoing);
    let spoken = if phoenix_ui_kit::a11y::on() { friend_label(app, user, r.kind, &name, &sub) } else { SharedString::default() };
    let sub = friend_activity(app, user, r.kind).unwrap_or_else(|| sub.into_any_element());
    let mut actions = div().flex().gap(z(10.)).when(pending, |d| d.ml(z(8.)));
    let act = |action: RelAction| {
        cx.listener(move |a: &mut H, _: &gpui::ClickEvent, _, cx| {
            cx.stop_propagation();
            a.relationship_action(user, action.clone(), cx);
        })
    };
    let hover = c(tok(idx::INTERACTIVE_TEXT_HOVER));
    match r.kind {
        RelationshipKind::None => {}
        RelationshipKind::Friend => {
            actions = actions
                .child(round_button(("fr-msg", user.0), "chat", hover, phoenix_i18n::t!("profile.message")).node("button", move || format!("friend-msg-{}", user.0)).on_click(cx.listener(move |a, _, _, cx| {
                    cx.stop_propagation();
                    a.open_dm_with(user, cx)
                })))
                .child({
                    round_button(("fr-more", user.0), "more-vertical", hover, phoenix_i18n::t!("header.more")).node("button", move || format!("friend-more-{}", user.0)).on_click(move |ev, window, cx| {
                        cx.stop_propagation();
                        H::open_friend_row_menu(user, ev.position(), window);
                    })
                });
        }
        RelationshipKind::Incoming => {
            actions = actions
                .child(action_button(("fr-ok", user.0), "check", true, phoenix_i18n::t!("friends.accept")).node("button", move || format!("friend-accept-{}", user.0)).on_click(cx.listener(move |a, _, _, cx| {
                    cx.stop_propagation();
                    a.accept_friend_request(user, cx);
                })))
                .child(action_button(("fr-no", user.0), "close", false, phoenix_i18n::t!("friends.ignore")).node("button", move || format!("friend-ignore-{}", user.0)).on_click(act(RelAction::Remove)));
        }
        RelationshipKind::Outgoing => {
            actions = actions.child(action_button(("fr-cancel", user.0), "close", false, phoenix_i18n::t!("common.cancel")).node("button", move || format!("friend-cancel-{}", user.0)).on_click(act(RelAction::Remove)));
        }
        RelationshipKind::Blocked => {
            actions = actions.child(
                round_button(("fr-unblock", user.0), "members", c(tok(idx::ICON_FEEDBACK_CRITICAL)), phoenix_i18n::t!("friends.unblock"))
                    .node("button", move || format!("friend-unblock-{}", user.0))
                    .on_click(act(RelAction::Remove)),
            );
        }
    }
    let revealed = app.nav().revealed_notes.contains(&user);
    let note_line: Option<AnyElement> = r.note.clone().filter(|_| pending && app.synced().flag("fr-msg")).map(|note| {
        if r.kind == RelationshipKind::Incoming && !revealed {
            phoenix_ui_kit::a11y::named(div().id(("fr-note", user.0)), gpui::Role::Button, || phoenix_i18n::t!("friends.view_request"))
                .flex()
                .items_center()
                .gap(z(4.))
                .cursor_pointer()
                .text_size(z(14.))
                .line_height(z(17.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_BRAND)))
                .hover(|s| s.underline())
                .on_click(cx.listener(move |a, _, _, cx| {
                    cx.stop_propagation();
                    a.nav_mut().revealed_notes.insert(user);
                    cx.notify();
                }))
                .child(gpui::svg().path(phoenix_theme::icons::path("chat/eye")).size(z(16.)).text_color(c(tok(idx::TEXT_BRAND))))
                .child(phoenix_i18n::t!("friends.view_request"))
                .into_any_element()
        } else {
            div()
                .flex()
                .items_start()
                .gap(z(4.))
                .italic()
                .text_size(z(14.))
                .line_height(z(17.5))
                .text_color(c(tok(idx::TEXT_SUBTLE)))
                .child(div().pt(z(3.)).child(gpui::svg().path(phoenix_theme::icons::path("settings/quote")).size(z(12.)).text_color(c(tok(idx::ICON_SUBTLE)))))
                .child(div().min_w_0().text_ellipsis().child(note))
                .into_any_element()
        }
    });
    let tag = u.and_then(|u| u.tag.clone());
    phoenix_ui_kit::a11y::named(div().id(("friend", user.0)), gpui::Role::ListItem, || spoken)
        .group("friend-row")
        .h(z(61.))
        .flex_none()
        .ml(z(14.))
        .mr(z(10.))
        .px(z(10.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
        .node("listitem", move || format!("friend-row-{}", user.0))
        .on_click(cx.listener(move |a, _, _, cx| if pending { a.open_profile_modal(user, cx) } else { a.open_dm_with(user, cx) }))
        .on_mouse_down(gpui::MouseButton::Right, move |ev, w, cx| {
            cx.stop_propagation();
            H::open_user_menu(user, ev.position, w);
        })
        .child(div().flex_1().min_w_0().flex().items_start().child(div().mr(z(12.)).node("avatar", move || format!("friend-avatar-{}", user.0)).child(if pending && p == Presence::Offline {
            div()
                .relative()
                .size(z(32.))
                .child(phoenix_ui_kit::avatar::avatar(u, 32.))
                .when_some(H::deco_source(u), |d, src| d.child(phoenix_ui_kit::deco::layer(src, 32.)))
        } else {
            phoenix_ui_kit::avatar::avatar_with_status_deco(
                u,
                32.,
                p,
                c(Palette::BG_PRIMARY),
                |d| d.group_hover("friend-row", |s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))),
                H::deco_source(u),
            )
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(z(20.))
                        .min_w_0()
                        .flex()
                        .items_center()
                        .child(
                            phoenix_text::fonts::styled_name(div(), u, false)
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(z(16.))
                                .line_height(z(20.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c(Palette::TEXT_HEADER))
                                .text_ellipsis()
                                .node("text", move || format!("friend-name-{}", user.0))
                                .child(name),
                        )
                        .when_some(tag, |d, t| d.child(H::server_tag(&t).ml(z(4.))))
                        .when(!pending, |d| d.child(
                            div()
                                .ml(z(5.))
                                .text_size(z(14.))
                                .line_height(z(16.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(c(Palette::TEXT_NORMAL))
                                .opacity(0.)
                                .group_hover("friend-row", |s| s.opacity(1.))
                                .child(username),
                        )),
                )
                .map(|d| match note_line {
                    Some(n) => d.child(n),
                    None => d.child(
                        div()
                            .text_size(z(14.))
                            .line_height(z(if pending { 18. } else { 17.5 }))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c(if pending { tok(idx::TEXT_SUBTLE) } else { Palette::TEXT_MUTED }))
                            .text_ellipsis()
                            .node("status", move || format!("friend-status-{}", user.0))
                            .child(sub),
                    ),
                }),
        ))
        .child(actions)
}

fn friend_label<H: FriendsHost>(app: &H, user: Id, kind: RelationshipKind, name: &str, sub: &str) -> SharedString {
    use phoenix_backend::types::presence::ActivityKind as K;
    let mut parts = vec![name.to_owned()];
    let online = kind == RelationshipKind::Friend && app.presence_of(user) != Presence::Offline;
    let acts: Vec<SharedString> = app
        .activities(user)
        .filter(|_| online)
        .map(|acts| {
            let main = acts.iter().find(|a| a.kind != K::Custom).and_then(|a| H::activity_text(a));
            let custom = acts.iter().find(|a| a.kind == K::Custom).and_then(|a| a.state.clone()).filter(|t| !t.trim().is_empty());
            let label = phoenix_ui_kit::a11y::spoiler_label();
            main.into_iter().chain(custom.map(|t| phoenix_ui_kit::a11y::spoken_source(&t, &label))).collect()
        })
        .unwrap_or_default();
    if acts.is_empty() {
        parts.extend((!sub.is_empty()).then(|| sub.to_owned()));
    } else {
        parts.extend(acts.iter().map(|t| t.to_string()));
    }
    parts.join(", ").into()
}

fn friend_activity<H: FriendsHost>(app: &H, user: Id, kind: RelationshipKind) -> Option<gpui::AnyElement> {
    use phoenix_backend::types::presence::ActivityKind as K;
    if kind != RelationshipKind::Friend || app.presence_of(user) == Presence::Offline {
        return None;
    }
    let acts = app.activities(user)?;
    let main = acts.iter().find(|a| a.kind != K::Custom);
    let custom = acts
        .iter()
        .find(|a| a.kind == K::Custom)
        .map(|a| (a.emoji.clone(), a.state.clone().filter(|t| !t.trim().is_empty())))
        .filter(|(e, t)| e.is_some() || t.is_some());
    if main.is_none() && custom.is_none() {
        return None;
    }
    let label = |t: SharedString| div().min_w_0().text_ellipsis().whitespace_nowrap().overflow_hidden().child(app.status_text(t, 16. * phoenix_theme::zoom() / 1.375));
    let mut row = div().min_w_0().flex().items_center().gap(z(4.)).overflow_hidden();
    if let Some(a) = main {
        if let Some(icon) = H::activity_icon(a) {
            row = row.child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(14.)).flex_none().text_color(c(tok(idx::STATUS_ONLINE))));
        }
        if let Some(t) = H::activity_text(a) {
            row = row.child(label(t));
        }
    }
    if let Some((emoji, state)) = custom {
        if main.is_some() {
            row = row.child(div().flex_none().child("•"));
        }
        if let Some(e) = emoji {
            row = row.child(H::status_emoji(&e, 16.));
        }
        if let Some(t) = state {
            row = row.child(label(t));
        }
    }
    Some(row.into_any_element())
}

fn add_friend<H: FriendsHost>(app: &H, window: &Window, cx: &mut Context<H>) -> impl IntoElement {
    use crate::add_friend::NOTE_MAX;
    let input = app.nav().add_friend_input.clone();
    let note = app.nav().add_friend_note.clone();
    let form = app.nav().add_friend.clone();
    let note_len: usize = note.as_ref().map(|n| n.read(cx).value().chars().map(char::len_utf16).sum()).unwrap_or(0);
    let focused = input.as_ref().is_some_and(|i| i.read(cx).focus_handle(cx).contains_focused(window, cx))
        || note.as_ref().is_some_and(|n| n.read(cx).focus_handle(cx).contains_focused(window, cx));
    let (bg, border) = if form.error.is_some() {
        (tok(idx::INPUT_BACKGROUND_ERROR_DEFAULT), tok(idx::INPUT_BORDER_ERROR_DEFAULT))
    } else if form.success.is_some() {
        (tok(idx::INPUT_BACKGROUND_DEFAULT), tok(idx::GREEN_360))
    } else if focused {
        (tok(idx::INPUT_BACKGROUND_DEFAULT), tok(idx::TEXT_LINK))
    } else {
        (tok(idx::INPUT_BACKGROUND_DEFAULT), tok(idx::INPUT_BORDER_DEFAULT))
    };
    let sf = window.scale_factor().max(1.);
    let hair = gpui::px((phoenix_theme::zoom() * sf).floor().max(1.) / sf);
    let can_send = form.can_send;
    let send = phoenix_ui_kit::controls::button("send-fr", phoenix_i18n::t!("friends.send_request"), phoenix_ui_kit::controls::BtnKind::Primary)
        .border(hair)
        .h(z(30.) + hair * 2.)
        .min_w(z(60.))
        .px(z(11.))
        .text_size(z(14.))
        .line_height(z(18.))
        .when(!can_send, |b| b.opacity(0.5).cursor_default())
        .node("button", || "add-friend-send".into())
        .on_click(cx.listener(move |a, _, _, cx| {
            if a.nav().add_friend.can_send {
                send_request(a, cx);
            }
        }));
    let status_line = |text: AnyElement| div().mt(z(8.)).text_size(z(14.)).line_height(z(18.)).child(text);
    let message: AnyElement = match (&form.error, &form.success) {
        (Some(e), _) => status_line(div().text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL))).child(e.clone()).into_any_element()).into_any_element(),
        (None, Some(ok)) => {
            let tag = app.nav().add_friend_success_tag.clone().unwrap_or_default();
            let text = gpui::StyledText::new(ok.clone()).with_highlights(
                ok.find(tag.as_ref())
                    .filter(|_| !tag.is_empty())
                    .map(|i| (i..i + tag.len(), gpui::HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() })),
            );
            status_line(div().text_color(c(tok(idx::TEXT_FEEDBACK_POSITIVE))).child(text).into_any_element()).into_any_element()
        }
        (None, None) => status_line(div().text_color(c(tok(idx::TEXT_SUBTLE))).child(phoenix_i18n::t!("friends.add_note_hint")).into_any_element())
            .into_any_element(),
    };
    let heading = |t: SharedString| {
        div().text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).child(t)
    };
    let lead = |t: SharedString| {
        div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_DEFAULT))).child(t)
    };
    let field_weight = if phoenix_theme::is_light() { FontWeight::MEDIUM } else { FontWeight::NORMAL };
    let form_box = div()
        .mt(z(16.))
        .px(z(12.))
        .rounded(z(16.))
        .border(hair)
        .border_color(c(border))
        .bg(c(bg))
        .flex()
        .flex_col()
        .node("form", || "add-friend-form".into())
        .child(
            div()
                .py(z(2.))
                .flex()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .mr(z(16.))
                        .h(z(52.))
                        .py(z(4.))
                        .flex()
                        .items_center()
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .font_weight(field_weight)
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .node("textbox", || "add-friend-input".into())
                        .when_some(input, |d, i| d.child(Input::new(&i).aria_label(phoenix_i18n::t!("friends.add_placeholder")).appearance(false).bordered(false).pl(z(0.)).text_size(z(16.)).line_height(z(20.)).letter_spacing(z(16. * 0.04)))),
                )
                .child(send),
        )
        .child(
            div()
                .border_t(hair)
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .py(z(12.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(z(41.))
                        .mb(z(2.67))
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .font_weight(field_weight)
                        .text_color(c(tok(idx::TEXT_SUBTLE)))
                        .node("textbox", || "add-friend-note".into())
                        .when_some(note, |d, n| {
                            d.child(
                                gpui_component::input::Textarea::new(&n)
                                    .aria_label(phoenix_i18n::t!("friends.add_note_placeholder"))
                                    .appearance(false)
                                    .bordered(false)
                                    .xsmall()
                                    .px(z(0.))
                                    .text_size(z(16.))
                                    .line_height(z(20.))
                                    .letter_spacing(z(16. * 0.04)),
                            )
                        }),
                )
                .child(
                    div().pt(z(4.)).flex().justify_end().child(
                        div()
                            .text_size(z(14.))
                            .line_height(z(18.))
                            .text_color(c(tok(if note_len >= NOTE_MAX { idx::TEXT_FEEDBACK_CRITICAL } else { idx::TEXT_SUBTLE })))
                            .child(SharedString::from(NOTE_MAX.saturating_sub(note_len).to_string())),
                    ),
                ),
        );
    let explore_label: SharedString = phoenix_i18n::t!("friends.explore_discovery");
    let explore_w = {
        let mut font = phoenix_text::richtext::ui_font();
        font.weight = FontWeight::MEDIUM;
        let run = gpui::TextRun { len: explore_label.len(), font, color: c(tok(idx::TEXT_DEFAULT)), background_color: None, underline: None, strikethrough: None };
        window.text_system().shape_line(explore_label.clone(), z(16.), &[run], None).width
    };
    let explore = phoenix_ui_kit::a11y::named(div().id("add-friend-discovery"), gpui::Role::Button, || phoenix_i18n::t!("friends.explore_discovery"))
        .group("add-friend-discovery")
        .w_full()
        .min_w_0()
        .px(z(6.))
        .py(z(1.))
        .flex()
        .items_center()
        .rounded(z(8.))
        .border(hair)
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
        .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
        .active(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_ACTIVE))))
        .cursor_pointer()
        .node("button", || "add-friend-discovery".into())
        .on_click(cx.listener(|_, _, _, cx| {
            H::open_discovery_servers();
            cx.notify();
        }))
        .child(
            div()
                .m(z(8.))
                .size(z(36.))
                .flex_none()
                .rounded(z(8.))
                .bg(c(tok(idx::GREEN_360)))
                .flex()
                .items_center()
                .justify_center()
                .child(gpui::svg().path(phoenix_theme::icons::path("compass")).size(z(24.)).text_color(gpui::white())),
        )
        .child(
            div()
                .flex_initial()
                .flex_basis(explore_w)
                .min_w_0()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .child(explore_label),
        )
        .child({
            let w = DISCOVERY_ARROW_W.with(std::cell::Cell::get);
            div()
                .relative()
                .flex_initial()
                .flex_basis(z(20.))
                .min_w_0()
                .h(z(20.))
                .ml_auto()
                .mr(z(16.))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    gpui::svg()
                        .path(phoenix_theme::icons::path("friends/discovery-arrow"))
                        .flex_none()
                        .size(gpui::px(w))
                        .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                        .group_hover("add-friend-discovery", |s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER)))),
                )
                .child(
                    gpui::canvas(
                        |b, window, _| {
                            let side = f32::from(b.size.width).min(f32::from(b.size.height));
                            if (DISCOVERY_ARROW_W.with(std::cell::Cell::get) - side).abs() > 0.1 {
                                DISCOVERY_ARROW_W.with(|c| c.set(side));
                                window.refresh();
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
        });
    div()
        .id("add-friend-page")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_none()
                .px(z(30.))
                .py(z(20.))
                .border_b(hair)
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .flex()
                .flex_col()
                .node("header", || "add-friend-header".into())
                .child(heading(phoenix_i18n::t!("friends.h_add")).mb(z(8.)).node("heading", || "add-friend-title".into()))
                .child(
                    div()
                        .relative()
                        .pr(z(128.))
                        .flex()
                        .items_start()
                        .child(lead(phoenix_i18n::t!("friends.add_hint")).flex_1().min_w_0())
                        .child(div().absolute().right(z(16.)).bottom(z(-16.)).w(z(84.)).h(z(72.)).child(gpui::img(WUMPUS_WAVING).size_full())),
                )
                .child(form_box)
                .child(message),
        )
        .child(
            div()
                .flex_none()
                .px(z(30.))
                .py(z(20.))
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(heading(phoenix_i18n::t!("friends.other_places")))
                .child(lead(phoenix_i18n::t!("friends.other_places_body"))),
        )
        .child(div().flex_none().px(z(20.)).flex().gap(z(32.)).child(div().flex_1().min_w_0().child(explore)).child(div().flex_1()))
}
