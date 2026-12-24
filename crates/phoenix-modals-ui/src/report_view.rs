use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, FontWeight, ParentElement, SharedString, Size, Styled, div, prelude::*, px};
use phoenix_api::rest::reporting::{ReportNode, ReportTarget};
use phoenix_backend::{backend::Backend as _, types::synced::SettingsPatch};
use phoenix_i18n::t;
use phoenix_model::{Id, Message, User};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button};

use crate::{card::close_action, host::ModalsHost, report::*};

pub trait ReportHost: ModalsHost {
    fn with_report<R>(f: impl FnOnce(&mut Report) -> R) -> Option<R>;
    fn reported_message(&self, channel: Id, message: Id) -> Option<&Message>;
    fn report_name(&self, name: SharedString, user: Option<&User>, size: f32, in_guild: bool, gradient: Option<[u32; 3]>) -> AnyElement;
    fn is_blocked(&self, user: Id) -> bool;
    fn is_ignored(&self, user: Id) -> bool;
    fn block_user(&mut self, user: Id, cx: &mut Context<Self>);
    fn mute_dm(&mut self, dm: Id, cx: &mut Context<Self>);
    fn open_privacy_settings(&mut self, cx: &mut Context<Self>);
    fn report_go(&mut self, label: String, node: u64, cx: &mut Context<Self>);
    fn report_submit(&mut self, cx: &mut Context<Self>);
}

fn message_preview<H: ReportHost>(app: &H, channel: Id, message: Id) -> Option<gpui::Div> {
    let m = app.reported_message(channel, message)?;
    let author = app.member_user(app.selected_guild(), m.author);
    let u = author.as_deref();
    let name: SharedString = m
        .author_nick
        .clone()
        .or_else(|| app.member_nick(m.author))
        .or_else(|| u.map(|u| u.display_name.clone()))
        .unwrap_or_else(|| t!("common.unknown"));
    let when = chrono::DateTime::from_timestamp(m.timestamp, 0).map(|t| phoenix_i18n::clock(t.with_timezone(&chrono::Local))).unwrap_or_default();
    let content: SharedString = if m.content.is_empty() && !m.attachments.is_empty() { t!("msg.attachments", n = m.attachments.len()) } else { m.content.clone() };
    let header = div()
        .flex()
        .items_center()
        .gap(z(4.))
        .min_w_0()
        .child({
            let (role_color, role_gradient) = app.author_role_style(m.author);
            phoenix_text::fonts::styled_name(div(), u, false)
                .flex_none()
                .text_size(z(16.))
                .line_height(z(22.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(role_color.map(c).unwrap_or_else(|| c(tok(idx::TEXT_STRONG))))
                .child(app.report_name(name, u, 16., app.selected_guild().is_some(), role_gradient))
        })
        .children(u.and_then(|u| u.tag.as_ref()).map(phoenix_members_ui::parts::server_tag))
        .child(div().ml(z(4.)).text_size(z(12.)).line_height(z(22.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_MUTED))).child(when));
    Some(
        div().flex().flex_col().child(section_title(t!("report.selected_message"))).child(
            div()
                .id("report-msg-preview")
                .max_h(z(100.))
                .overflow_y_scroll()
                .py(z(16.))
                .pr(z(16.))
                .rounded(z(8.))
                .border_1()
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .child(
                    div()
                        .flex()
                        .gap(z(20.))
                        .pl(z(20.))
                        .pr(z(20.))
                        .py(z(2.))
                        .child(div().flex_none().mt(z(2.)).child(phoenix_ui_kit::avatar::avatar(u, 40.)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(header)
                                .child(
                                    div()
                                        .text_size(z(16.))
                                        .line_height(z(22.))
                                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                                        .child(app.inline_markdown(&content, c(tok(idx::TEXT_DEFAULT)), FontWeight::NORMAL, 16., true)),
                                ),
                        ),
                ),
        ),
    )
}

fn user_preview<H: ReportHost>(app: &H, user: Id) -> gpui::Div {
    let u = app.user(user);
    div().flex().flex_col().child(section_title(t!("report.selected_user"))).child(
        div()
            .p(z(16.))
            .rounded(z(8.))
            .border_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .flex()
            .items_center()
            .gap(z(12.))
            .child(phoenix_ui_kit::avatar::avatar(u, 40.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .children(u.map(|u| div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).child(u.display_name.clone())))
                    .children(u.map(|u| div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(u.name.clone()))),
            ),
    )
}

fn guild_preview<H: ReportHost>(app: &H, guild: Id) -> gpui::Div {
    let name = app.guild(guild).map(|g| g.name.clone()).unwrap_or_default();
    div().flex().flex_col().child(section_title(t!("report.selected_server"))).child(
        div()
            .p(z(16.))
            .rounded(z(8.))
            .border_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .text_size(z(16.))
            .line_height(z(20.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c(tok(idx::TEXT_STRONG)))
            .child(name),
    )
}

fn reported_user<H: ReportHost>(app: &H, target: &ReportTarget) -> Option<(Id, Option<Id>)> {
    match *target {
        ReportTarget::Message { channel, message } | ReportTarget::FirstDm { channel, message } => {
            let ch = Id(channel.0);
            let m = app.reported_message(ch, Id(message.0))?;
            Some((m.author, Some(ch)))
        }
        ReportTarget::User { user, .. } => Some((Id(user.0), None)),
        ReportTarget::Guild { .. } => None,
    }
}

fn user_name<H: ReportHost>(app: &H, user: Id, channel: Option<Id>) -> String {
    let guild = channel.and_then(|c| app.channel(c)).and_then(|c| c.guild).or(app.selected_guild());
    app.member_nick_in(guild, user)
        .or_else(|| app.user(user).map(|u| if u.display_name.is_empty() { u.name.clone() } else { u.display_name.clone() }))
        .map(|s| s.to_string())
        .unwrap_or_default()
}

fn dm_with<H: ReportHost>(app: &H, user: Id) -> Option<Id> {
    app.dm_ids().iter().copied().find(|d| app.channel(*d).is_some_and(|c| c.guild.is_none() && c.voice_users.len() == 1 && c.voice_users[0] == user))
}

fn mark_done<H: ReportHost>(key: &'static str) {
    H::with_report(|r| {
        if !r.done.contains(&key) {
            r.done.push(key);
        }
    });
}

fn action_row<H: ReportHost>(row: MoreRow, last: bool, cx: &mut Context<H>, on: impl Fn(&mut H, &mut Context<H>) + 'static) -> gpui::Div {
    let key = row.key;
    let b = phoenix_ui_kit::controls::button_sm(gpui::ElementId::Name(format!("report-more-{key}").into()), row.label, row.kind).flex_none();
    let b = if row.disabled {
        b.opacity(0.5).cursor_default()
    } else {
        b.on_click(cx.listener(move |a, _, _, cx| {
            mark_done::<H>(key);
            on(a, cx);
            cx.notify();
        }))
    };
    div()
        .mx(z(16.))
        .py(z(16.))
        .flex()
        .items_center()
        .justify_between()
        .gap(z(16.))
        .when(!last, |d| d.border_b_1().border_color(c(tok(idx::BORDER_MUTED))))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(z(2.))
                .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).child(row.title))
                .child(div().text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_SUBTLE))).child(row.description)),
        )
        .child(b)
}

fn more_you_can_do<H: ReportHost>(app: &H, r: &Report, n: &ReportNode, cx: &mut Context<H>) -> Option<gpui::Div> {
    if !MORE_ELEMENTS.iter().any(|k| n.has(k)) {
        return None;
    }
    let (user, channel) = reported_user(app, &r.target)?;
    let msg_target = matches!(r.target, ReportTarget::Message { .. } | ReportTarget::FirstDm { .. });
    let name = user_name(app, user, channel);
    let blocked = app.is_blocked(user);
    let ignored = app.is_ignored(user);
    let done = |k: &'static str| r.done.contains(&k);
    let ignore = n.has("ignore_users");
    let mut rows: Vec<MoreRow> = Vec::new();
    if ignore {
        let off = ignored || blocked || done("ignore");
        rows.push(MoreRow { key: "ignore", title: t!("report.more_ignore", username = name).to_string(), description: t!("report.more_ignore_desc"), label: t!(if off { "report.ignored" } else { "report.ignore" }), kind: BtnKind::Secondary, disabled: off });
    }
    if n.has("block_users") {
        let off = blocked || done("block");
        rows.push(MoreRow { key: "block", title: t!("report.more_block", username = name).to_string(), description: t!("report.more_block_desc"), label: t!(if off { "report.blocked" } else { "report.block" }), kind: BtnKind::Critical, disabled: off });
    }
    let dm = dm_with(app, user);
    if !ignore && n.has("mute_users") {
        let off = done("mute") || dm.and_then(|d| app.channel(d)).is_some_and(|c| c.muted);
        rows.push(MoreRow { key: "mute", title: t!("report.more_mute", username = name).to_string(), description: t!("report.more_mute_desc"), label: t!(if off { "report.muted" } else { "report.mute" }), kind: BtnKind::Secondary, disabled: off });
    }
    if msg_target && n.has("delete_message") {
        let guild = channel.and_then(|c| app.channel(c)).and_then(|c| c.guild);
        let can = guild.is_some_and(|g| phoenix_backend::perms::has_perm(app.backend().guild_permissions(g), 1 << 13));
        if can {
            let off = done("delete");
            rows.push(MoreRow { key: "delete", title: t!("report.more_delete").to_string(), description: t!("report.more_delete_desc"), label: t!(if off { "report.deleted" } else { "report.delete" }), kind: BtnKind::Critical, disabled: off });
        }
    }
    if rows.is_empty() {
        return None;
    }
    let target = r.target;
    let k = rows.len();
    let mut list = div().rounded(z(12.)).border_1().border_color(c(tok(idx::BORDER_SUBTLE))).bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)));
    for (i, row) in rows.into_iter().enumerate() {
        let key = row.key;
        list = list.child(action_row(row, i + 1 == k, cx, move |a, cx| match key {
            "ignore" => a.toggle_ignore(user, cx),
            "block" => a.block_user(user, cx),
            "mute" => {
                if let Some(d) = dm {
                    a.mute_dm(d, cx);
                }
            }
            _ => {
                if let ReportTarget::Message { message, .. } | ReportTarget::FirstDm { message, .. } = target {
                    a.delete_message(Id(message.0), cx);
                }
            }
        }));
    }
    Some(
        div()
            .mb(z(8.))
            .flex()
            .flex_col()
            .child(div().mb(z(8.)).text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_DEFAULT))).child(t!("report.more")))
            .child(list),
    )
}

fn recommended_settings<H: ReportHost>(app: &H, r: &Report, n: &ReportNode, cx: &mut Context<H>) -> Option<gpui::Div> {
    let (ReportTarget::Message { channel, .. } | ReportTarget::FirstDm { channel, .. }) = r.target else { return None };
    if !n.has("settings_upsells") {
        return None;
    }
    let dm = app.channel(Id(channel.0)).is_none_or(|c| c.guild.is_none());
    let proto = &app.synced().proto;
    let upsells = settings_upsells(report_subtype(r).as_deref(), dm, proto);
    if upsells.is_empty() {
        return None;
    }
    let k = upsells.len();
    let mut list = div().mb(z(8.)).rounded(z(8.)).bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)));
    for (i, u) in upsells.into_iter().enumerate() {
        let (title, description) = u.texts();
        let done = r.done.contains(&u.key());
        let patches = u.patches(proto);
        let row = MoreRow { key: u.key(), title: title.to_string(), description, label: t!(if done { "report.upsell_applied" } else { "report.upsell_apply" }), kind: BtnKind::Secondary, disabled: done };
        list = list.child(action_row(row, i + 1 == k, cx, move |a, cx| {
            for &(id, pick) in &patches {
                a.save_settings(SettingsPatch::Proto(id, phoenix_backend::types::synced_map::pick_wire(id, pick)), cx);
            }
        }));
    }
    let link = div()
        .id("report-upsell-settings")
        .cursor_pointer()
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::TEXT_BRAND)))
        .hover(|s| s.underline())
        .child(t!("report.upsell_settings"))
        .a11y_named(gpui::Role::Link, || t!("report.upsell_settings"))
        .on_click(cx.listener(|a, _, _, cx| {
            a.close_modal(cx);
            a.open_privacy_settings(cx);
            cx.notify();
        }));
    Some(
        div()
            .mb(z(16.))
            .flex()
            .flex_col()
            .child(div().mb(z(8.)).text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_DEFAULT))).child(t!("report.upsell_title")))
            .child(list)
            .child(div().flex().child(link)),
    )
}

pub fn render<H: ReportHost>(app: &H, r: &Report, cx: &mut Context<H>) -> AnyElement {
    let vp = r.viewport.unwrap_or(Size { width: px(1536.), height: px(840.) });
    let width = z(440.).min(vp.width);
    let max_h = z(720.).min(vp.height * 0.7);
    let node = r.current();
    let close = close_action(cx);
    let header = node.map(|n| n.header.clone()).filter(|h| !h.is_empty());
    let success = node.is_some_and(|n| n.has("success"));
    let mut top = div().flex_none().flex().flex_col().px(z(24.));
    let mut body = div().flex().flex_col().gap(z(16.));
    let mut footer_btns: Vec<(SharedString, BtnKind, u8)> = Vec::new();
    match (node, &r.load_error) {
        (_, Some(e)) => body = body.child(notice(e.clone(), true)),
        (None, None) => body = body.child(div().text_color(c(tok(idx::TEXT_SUBTLE))).child(t!("common.loading"))),
        (Some(n), None) => {
            let mut sub = div().flex().flex_col();
            if let Some(s) = n.subheader.clone().filter(|s| !s.is_empty() && !n.header.is_empty()) {
                sub = sub.child(div().mt(z(8.)).text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_SUBTLE))).child(s));
            }
            if n.button_kind() == Some("submit") {
                sub = sub.child(legal());
            }
            if let Some(info) = n.info.clone().filter(|s| !s.is_empty()) {
                sub = sub.child(div().mt(z(8.)).child(notice(info.into(), false)));
            }
            if success {
                body = body.child(
                    div()
                        .mb(z(8.))
                        .flex()
                        .flex_col()
                        .items_start()
                        .child(div().w_full().pt(z(24.)).mb(z(16.)).flex().justify_center().child(gpui::img(SUCCESS_ART).w(z(288.)).h(z(162.)).flex_none()))
                        .child(sub),
                );
            } else {
                top = top.child(sub);
            }
            match r.target {
                ReportTarget::Message { channel, message } | ReportTarget::FirstDm { channel, message } if n.has("message_preview") => {
                    body = body.children(message_preview(app, Id(channel.0), Id(message.0)).map(|d| d.mb(z(8.))));
                }
                ReportTarget::User { user, .. } if n.has("user_preview") => body = body.child(user_preview(app, Id(user.0)).mb(z(8.))),
                ReportTarget::Guild { guild } if n.has("guild_preview") => body = body.child(guild_preview(app, Id(guild.0)).mb(z(8.))),
                _ => {}
            }
            if n.has("breadcrumbs") {
                let crumbs = r.breadcrumbs();
                if !crumbs.is_empty() {
                    let k = crumbs.len();
                    let mut list = div().flex().flex_col().mb(z(8.)).child(
                        div().mb(z(8.)).text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_DEFAULT))).child(t!("report.category")),
                    );
                    for (i, t) in crumbs.into_iter().enumerate() {
                        list = list.child(
                            div()
                                .flex()
                                .when(i + 1 < k, |d| d.mb(z(8.)))
                                .child(div().flex_none().size(z(4.)).mt(z(8.)).mr(z(8.)).rounded(z(2.)).bg(c(tok(idx::BRAND_500))))
                                .child(div().flex_1().min_w_0().line_clamp(2).text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(t)),
                        );
                    }
                    body = body.child(list);
                }
            }
            if let Some(cb) = n.element("checkbox") {
                let opts = cb.checkbox_options();
                let k = opts.len();
                let mut col = div().flex().flex_col();
                for (i, o) in opts.into_iter().enumerate() {
                    let on = r.picks.iter().any(|(key, _)| *key == o.key);
                    let (key, label) = (o.key.clone(), o.label.clone());
                    col = col.child(
                        checkbox_row(i, o.label.into(), o.description, on)
                            .when(i + 1 < k, |d| d.mb(z(16.)))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                H::with_report(|r| r.toggle(&key, &label));
                                cx.notify();
                            })),
                    );
                }
                body = body.child(col);
            }
            body = body.children(more_you_can_do(app, r, n, cx));
            body = body.children(recommended_settings(app, r, n, cx));
            let has_links = n.links().any(|e| e.link_localized());
            if !n.children.is_empty() || has_links {
                let k = n.children.len();
                let mut list = div().flex().flex_col();
                for (i, (label, target)) in n.children.iter().enumerate() {
                    let (l, t) = (label.clone(), *target);
                    list = list.child(
                        list_row(("report-opt", i), i == 0, i + 1 == k && !has_links, 60., label.clone().into(), "chevron-right", 24.)
                            .on_click(cx.listener(move |a, _, _, cx| a.report_go(l.clone(), t, cx))),
                    );
                }
                list = list.children(links(n, k == 0));
                body = body.child(list);
            }
            let kind = n.button_kind();
            if !r.history.is_empty() && kind != Some("done") {
                footer_btns.push((t!("common.back"), BtnKind::Secondary, 0));
            }
            match kind {
                Some("submit") => footer_btns.push((t!("report.submit"), BtnKind::Critical, 1)),
                Some("next") => footer_btns.push((t!("common.next"), BtnKind::Primary, 2)),
                Some("done") => footer_btns.push((t!("common.done"), BtnKind::Primary, 3)),
                _ => {}
            }
        }
    }
    if let Some(e) = &r.error {
        body = body.child(notice(e.clone(), true));
    }
    let blocked = node.is_some_and(|n| n.next_blocked(&r.picks));
    let has_footer = !footer_btns.is_empty();
    let footer = has_footer.then(|| {
        let inner = f32::from(width) - f32::from(z(48.));
        let half = (inner - f32::from(z(8.))) / 2.;
        let vertical = footer_btns.iter().any(|(l, _, _)| text_width(cx, z(16.), l) + f32::from(z(32.)) > half);
        let mut row = div().w_full().flex().gap(z(8.)).when(vertical, |d| d.flex_col());
        for (label, kind, act) in footer_btns {
            let disabled = (act == 2 && blocked) || (act == 1 && r.sending) || (act == 0 && r.sending);
            let next_target = node.and_then(|n| n.button.as_ref()).and_then(|b| b.target);
            let b = button(("report-btn", act as usize), label, kind)
                .min_w_0()
                .when(!vertical, |d| d.flex_1())
                .when(vertical, |d| d.w_full())
                .when(disabled, |d| d.opacity(0.5).cursor_default());
            row = row.child(if disabled {
                b
            } else {
                b.on_click(cx.listener(move |a, _, _, cx| match act {
                    0 => {
                        H::with_report(|r| r.back());
                        cx.notify();
                    }
                    1 => a.report_submit(cx),
                    2 => {
                        if let Some(t) = next_target {
                            a.report_go(String::new(), t, cx)
                        }
                    }
                    _ => a.close_modal(cx),
                }))
            });
        }
        div().flex_none().p(z(24.)).bg(c(tok(idx::MODAL_FOOTER_BACKGROUND))).rounded_b(z(12.)).child(row)
    });
    let scroll = CONTENT_SCROLL.with(|h| h.clone());
    let content = div()
        .flex_auto()
        .min_h_0()
        .relative()
        .flex()
        .flex_col()
        .child(
            div()
                .id("report-content")
                .track_scroll(&scroll)
                .flex_auto()
                .min_h_0()
                .overflow_y_scroll()
                .when(!success, |d| d.pt(z(24.)))
                .pl(z(24.))
                .pr(z(16.))
                .mr(z(8.))
                .when(!has_footer, |d| d.pb(z(24.)))
                .child(body),
        )
        .children(phoenix_ui_kit::scrollbar::thin_scrollbar_div(&scroll));
    let el = div()
        .relative()
        .w(width)
        .max_h(max_h)
        .min_h(z(220.).min(max_h))
        .rounded(z(12.))
        .bg(c(tok(idx::MODAL_BACKGROUND)))
        .border_1()
        .border_color(c(tok(idx::BORDER_NORMAL)))
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_none()
                .pt(z(24.))
                .px(z(24.))
                .children(header.map(|h| div().w_full().text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).child(h))),
        )
        .child(top)
        .child(content)
        .children(footer)
        .child(
            div()
                .id("report-close")
                .absolute()
                .top(z(8.))
                .right(z(8.))
                .size(z(40.))
                .rounded(z(8.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(c(tok(idx::CONTROL_ICON_ONLY_BACKGROUND_HOVER))))
                .a11y_button(|| t!("common.close"))
                .on_click({
                    let close = close.clone();
                    move |_, w, cx| close(w, cx)
                })
                .child(gpui::svg().path(phoenix_theme::icons::path("close")).size(z(20.)).text_color(c(tok(idx::CONTROL_ICON_ONLY_ICON_DEFAULT)))),
        );
    phoenix_ui_kit::modal::frame("report-backdrop", close, el)
}
