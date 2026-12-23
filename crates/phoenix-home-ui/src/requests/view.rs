use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use phoenix_backend::backend::Backend as _;
use phoenix_backend::types::home::{NavReply, NavRequest};
use phoenix_model::Id;
use phoenix_theme::{Palette, c, generated::idx, m, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button_sm};

use super::model::*;
use crate::host::FriendsHost;

pub fn render<H: FriendsHost>(app: &mut H, cx: &mut Context<H>) -> AnyElement {
    let spam = app.nav().requests_spam_tab;
    let source = if spam { app.nav().spam_requests.clone() } else { app.nav().message_requests.clone() };
    let present: Vec<Id> = source.into_iter().filter(|c| app.channel(*c).is_some()).collect();
    let ids = sorted(&present, |c| app.backend().channel_last_message(c));
    load_previews(app, &ids, cx);
    let panel = side_panel(app, &ids, cx);
    for ch in &ids {
        if let Some(u) = app.channel(*ch).and_then(|c| c.voice_users.first().copied()) {
            app.ensure_dm_profile(u, cx);
        }
    }
    let body = if ids.is_empty() {
        empty(spam).into_any_element()
    } else {
        let title: SharedString = if spam {
            phoenix_i18n::t!("requests.spam_section", n = ids.len())
        } else {
            phoenix_i18n::t!("requests.pending_section", n = ids.len())
        };
        let mut list = div().id("msg-requests").flex_1().min_h_0().overflow_y_scroll().px(z(24.)).pt(z(24.)).pb(z(24.)).flex().flex_col().child(
            div()
                .h(z(26.))
                .flex_none()
                .flex()
                .items_center()
                .ml(z(10.))
                .mb(z(10.))
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .child(title),
        );
        for (i, ch) in ids.iter().enumerate() {
            list = list.child(row(app, *ch, i == 0, spam, cx));
        }
        list.into_any_element()
    };
    let page = div().flex_1().min_w_0().h_full().flex().flex_col().bg(c(Palette::BG_PRIMARY)).child(header(app, spam, cx)).child(body);
    match panel {
        Some(p) => div().flex_1().min_w_0().h_full().flex().flex_row().child(page).child(p).into_any_element(),
        None => page.into_any_element(),
    }
}

fn side_panel<H: FriendsHost>(app: &mut H, ids: &[Id], cx: &mut Context<H>) -> Option<AnyElement> {
    let ch = app.nav().request_panel?;
    if app.side_panel_channel() != Some(ch) {
        app.nav_mut().request_panel = None;
        return None;
    }
    if !ids.contains(&ch) {
        app.nav_mut().request_panel = None;
        app.close_side_panel(cx);
        return None;
    }
    if app.side_panel_replied() {
        let n = app.nav_mut();
        n.request_panel = None;
        n.message_requests.retain(|c| *c != ch);
        n.spam_requests.retain(|c| *c != ch);
        let entity = cx.entity();
        cx.defer(move |cx| entity.update(cx, |a, cx| a.select_channel(ch, cx)));
        return None;
    }
    app.request_side_panel(cx)
}

fn open_request<H: FriendsHost>(app: &mut H, ch: Id, window: &mut gpui::Window, cx: &mut Context<H>) {
    let uid = app.channel(ch).and_then(|c| c.voice_users.first().copied());
    let nick = uid.and_then(|id| app.nav().relationship(id)).and_then(|r| r.nickname.clone());
    let name = nick.or_else(|| uid.and_then(|id| app.known_user(id)).map(|u| u.display_name.clone())).unwrap_or_default();
    app.nav_mut().request_panel = Some(ch);
    app.open_thread(phoenix_model::ThreadRef { id: ch, name, message_count: 0 }, window, cx);
}

fn header<H: FriendsHost>(app: &H, spam: bool, cx: &mut Context<H>) -> impl IntoElement {
    let pill = |id: &'static str, label: SharedString, sel: bool, to_spam: bool, cx: &mut Context<H>| {
        let spoken = label.clone();
        phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Tab, || spoken)
            .when(phoenix_ui_kit::a11y::on(), |d| d.aria_selected(sel))
            .mx(z(8.))
            .px(z(12.))
            .py(z(4.))
            .h(z(32.))
            .rounded(z(8.))
            .flex()
            .items_center()
            .cursor_pointer()
            .text_size(z(16.))
            .line_height(z(20.))
            .text_color(c(tok(if sel { idx::TEXT_STRONG } else { idx::TEXT_SUBTLE })))
            .when(sel, |d| d.bg(c(tok(idx::BACKGROUND_MOD_STRONG))))
            .when(!sel, |d| {
                d.hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))).text_color(c(tok(idx::TEXT_STRONG))))
                    .active(|s| s.bg(c(tok(idx::BACKGROUND_MOD_STRONG))).text_color(c(tok(idx::TEXT_STRONG))))
            })
            .on_click(cx.listener(move |a, _, _, cx| {
                a.nav_mut().requests_spam_tab = to_spam;
                cx.notify();
            }))
            .child(label)
    };
    let spam_n = app.nav().spam_requests.iter().filter(|c| app.channel(**c).is_some()).count();
    div()
        .h(px(m::HEADER_H))
        .flex_none()
        .pl(z(20.))
        .pr(z(8.))
        .py(z(8.))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(c(Palette::HEADER_SHADOW))
        .child(
            div()
                .size(z(32.))
                .flex()
                .items_center()
                .justify_center()
                .child(gpui::svg().path(phoenix_theme::icons::path("server/envelope")).size(z(24.)).text_color(c(Palette::CHANNEL_ICON))),
        )
        .child(
            div()
                .mr(z(8.))
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(Palette::TEXT_HEADER))
                .child(phoenix_i18n::t!("friends.message_requests")),
        )
        .child(div().mx(z(4.)).size(z(4.)).rounded_full().bg(c(Palette::BG_MOD_SELECTED)))
        .child(pill("req-tab-requests", phoenix_i18n::t!("requests.tab"), !spam, false, cx))
        .child(pill("req-tab-spam", spam_tab_label(spam_n), spam, true, cx))
}

fn empty(spam: bool) -> impl IntoElement {
    let light = phoenix_theme::is_light();
    div().flex_1().flex().items_center().justify_center().child(
        div()
            .w(z(440.))
            .flex()
            .flex_col()
            .items_center()
            .child(div().w(z(415.)).h(z(200.)).mb(z(40.)).child(gpui::img(if light { EMPTY_LIGHT } else { EMPTY_DARK }).size_full()))
            .child(
                div()
                    .mt(z(8.))
                    .text_center()
                    .text_size(z(16.))
                    .line_height(z(20.))
                    .text_color(c(tok(idx::TEXT_MUTED)))
                    .child(if spam { phoenix_i18n::t!("friends.spam_empty") } else { phoenix_i18n::t!("friends.no_message_requests") }),
            ),
    )
}

fn row<H: FriendsHost>(app: &H, ch: Id, first: bool, spam: bool, cx: &mut Context<H>) -> AnyElement {
    let uid = app.channel(ch).and_then(|c| c.voice_users.first().copied());
    let u = uid.and_then(|id| app.known_user(id));
    let nick = uid.and_then(|id| app.nav().relationship(id)).and_then(|r| r.nickname.clone());
    let name = nick.or_else(|| u.map(|u| u.display_name.clone())).unwrap_or_default();
    let username = u.map(|u| u.name.clone()).unwrap_or_default();
    let show_username = u.is_some_and(|u| u.display_name != u.name);
    let now = chrono::Utc::now();
    let last = app.backend().channel_last_message(ch).unwrap_or(ch);
    let secs = snowflake_secs(last);
    let date = chrono::DateTime::from_timestamp(secs, 0).map(|d| d.with_timezone(&chrono::Local).date_naive()).unwrap_or_default();
    let stamp = ago(now.timestamp() - secs, date);
    let mutual: Vec<Id> = uid.and_then(|id| app.profile(id)).map(|p| p.mutual_guild_ids.clone()).unwrap_or_default();
    let mutual_line = if mutual.is_empty() {
        div().pt(z(4.)).text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_MUTED))).child(phoenix_i18n::t!("requests.no_mutual")).into_any_element()
    } else {
        let icons = mutual.iter().filter_map(|g| app.guild(*g)).take(3).map(|g| phoenix_ui_kit::guild_icon::guild_icon(Some(&g.icon), &g.name, 16.));
        let label = if mutual.len() == 1 { phoenix_i18n::t!("requests.mutual_one", n = 1) } else { phoenix_i18n::t!("requests.mutual_n", n = mutual.len()) };
        div()
            .pt(z(4.))
            .flex()
            .items_center()
            .gap(z(4.))
            .child(div().flex().items_center().gap(z(4.)).children(icons))
            .child(div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_MUTED))).child(label))
            .into_any_element()
    };
    let actions = if spam {
        div()
            .flex()
            .flex_none()
            .ml_auto()
            .gap(z(16.))
            .child(button_sm(("req-accept", ch.0), phoenix_i18n::t!("requests.accept"), BtnKind::Secondary).on_click(cx.listener(move |a, _, _, cx| {
                cx.stop_propagation();
                answer_message_request(a, ch, true, cx);
            })))
            .children(report_spam_button(app, ch, cx))
    } else {
        div()
            .flex()
            .flex_none()
            .ml_auto()
            .gap(z(16.))
            .child(button_sm(("req-ignore", ch.0), phoenix_i18n::t!("requests.ignore"), BtnKind::Secondary).on_click(cx.listener(move |a, _, _, cx| {
                cx.stop_propagation();
                answer_message_request(a, ch, false, cx);
            })))
            .child(button_sm(("req-accept", ch.0), phoenix_i18n::t!("requests.accept"), BtnKind::Primary).on_click(cx.listener(move |a, _, _, cx| {
                cx.stop_propagation();
                answer_message_request(a, ch, true, cx);
            })))
    };
    let deco = H::deco_source(u);
    let group: SharedString = format!("req-row-{}", ch.0).into();
    let second_line = div()
        .relative()
        .min_w_0()
        .child(div().group_hover(group.clone(), |s| s.invisible()).child(mutual_line))
        .child(div().absolute().top_0().left_0().right_0().invisible().group_hover(group.clone(), |s| s.visible()).child(preview_line(app, ch)));
    let spoken: SharedString = format!("{name}, {stamp}").into();
    phoenix_ui_kit::a11y::named(div().id(("req", ch.0)), gpui::Role::ListItem, || spoken)
        .group(group)
        .flex_none()
        .px(z(10.))
        .py(z(16.))
        .flex()
        .items_center()
        .cursor_pointer()
        .when(!first, |d| d.border_t_1().border_color(c(tok(idx::BORDER_SUBTLE))))
        .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))).rounded(z(8.)).border_color(gpui::transparent_black()))
        .when(app.nav().request_panel == Some(ch), |d| d.bg(c(tok(idx::INTERACTIVE_BACKGROUND_SELECTED))).rounded(z(8.)).border_color(gpui::transparent_black()))
        .on_click(cx.listener(move |a, _, window, cx| open_request(a, ch, window, cx)))
        .child(
            div()
                .relative()
                .mr(z(12.))
                .size(z(40.))
                .flex_none()
                .child(phoenix_ui_kit::avatar::avatar(u, 40.))
                .when_some(deco, |d, src| d.child(phoenix_ui_kit::deco::layer(src, 40.))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .min_w(gpui::relative(0.25))
                .mr(z(16.))
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(z(8.))
                        .child(
                            div()
                                .flex()
                                .items_end()
                                .mt(z(2.))
                                .overflow_hidden()
                                .gap(z(4.))
                                .text_size(z(16.))
                                .line_height(z(20.))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c(tok(idx::TEXT_STRONG)))
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(name),
                                )
                                .when(show_username, |d| {
                                    d.child(div().font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_MUTED))).whitespace_nowrap().child(username))
                                }),
                        )
                        .child(div().whitespace_nowrap().text_size(z(12.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_MUTED))).child(stamp)),
                )
                .child(second_line),
        )
        .child(actions)
        .into_any_element()
}

fn load_previews<H: FriendsHost>(app: &mut H, ids: &[Id], cx: &mut Context<H>) {
    let want: Vec<Id> = ids
        .iter()
        .copied()
        .filter(|ch| {
            let n = app.nav();
            if n.request_previews_loading.contains(ch) || n.request_previews_failed.contains(ch) {
                return false;
            }
            match n.request_previews.get(ch) {
                None => true,
                Some(Some(m)) => app.backend().channel_last_message(*ch).is_some_and(|last| last.0 > m.id.0),
                Some(None) => false,
            }
        })
        .collect();
    for batch in want.chunks(25) {
        let batch = batch.to_vec();
        app.nav_mut().request_previews_loading.extend(batch.iter().copied());
        app.nav_request(NavRequest::MessageRequestPreviews(batch.clone()), cx, move |a, res, cx| {
            let n = a.nav_mut();
            for ch in &batch {
                n.request_previews_loading.remove(ch);
            }
            match res {
                Ok(NavReply::Previews(p)) => n.request_previews.extend(p),
                _ => n.request_previews_failed.extend(batch.iter().copied()),
            }
            cx.notify();
        });
    }
}

fn preview_line<H: FriendsHost>(app: &H, ch: Id) -> AnyElement {
    let line = || div().pt(z(4.)).flex().items_center().gap(z(4.)).min_w_0().overflow_hidden().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_MUTED)));
    let n = app.nav();
    let notice = |key: &'static str| line().child(div().whitespace_nowrap().overflow_hidden().text_ellipsis().child(phoenix_i18n::t!(key))).into_any_element();
    if n.request_previews_failed.contains(&ch) {
        return notice("requests.preview_error");
    }
    let Some(Some(m)) = n.request_previews.get(&ch) else { return line().into_any_element() };
    if n.is_blocked(m.author) {
        return notice("requests.preview_blocked");
    }
    if n.is_ignored(m.author) {
        return notice("requests.preview_ignored");
    }
    let text = app.reply_preview_text(&m.content);
    let wrapper = phoenix_model::Message { reply_ref: Some(Box::new(m.clone())), ..Default::default() };
    let (key, trailing) = app.reply_placeholder(&wrapper, text.is_empty());
    let text = key.map_or(text, |k| phoenix_i18n::t!(k));
    line()
        .child(div().min_w_0().whitespace_nowrap().overflow_hidden().text_ellipsis().child(app.emoji_text_label(text, 14.)))
        .children(trailing)
        .into_any_element()
}

fn report_spam_button<H: FriendsHost>(app: &H, ch: Id, cx: &mut Context<H>) -> Option<gpui::Stateful<gpui::Div>> {
    let n = app.nav();
    let button = button_sm(("req-report", ch.0), phoenix_i18n::t!("requests.report_spam"), BtnKind::Critical);
    match n.request_previews.get(&ch) {
        Some(Some(m)) => {
            let msg = m.id;
            Some(button.on_click(cx.listener(move |a, _, _, cx| {
                cx.stop_propagation();
                a.report_spam_request(ch, msg, cx);
            })))
        }
        Some(None) => None,
        None if n.request_previews_failed.contains(&ch) => None,
        None => Some(button.opacity(0.5).cursor_default()),
    }
}

pub fn answer_message_request<H: FriendsHost>(app: &mut H, ch: Id, accept: bool, cx: &mut Context<H>) {
    let single = app.nav().message_requests.len() == 1;
    app.nav_request(NavRequest::MessageRequest { channel: ch, accept }, cx, move |a, res, cx| {
        if let Ok(NavReply::Done) = res {
            a.nav_mut().message_requests.retain(|c| *c != ch);
            a.nav_mut().spam_requests.retain(|c| *c != ch);
            if a.nav().request_panel == Some(ch) {
                a.nav_mut().request_panel = None;
                a.close_side_panel(cx);
            }
            if accept && single {
                a.select_channel(ch, cx);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_request_first() {
        let last = |c: Id| match c.0 {
            1 => Some(Id(500)),
            2 => Some(Id(900)),
            _ => None,
        };
        assert_eq!(sorted(&[Id(1), Id(2), Id(3)], last), vec![Id(2), Id(1), Id(3)]);
    }

    #[test]
    fn relative_stamp_then_long_date() {
        let d = chrono::NaiveDate::from_ymd_opt(2025, 1, 2).unwrap();
        assert_eq!(ago(31_104_000, d).as_ref(), phoenix_i18n::long_date(d));
        assert_eq!(ago(120, d), phoenix_model::thread_recent::ago(120));
    }
}
