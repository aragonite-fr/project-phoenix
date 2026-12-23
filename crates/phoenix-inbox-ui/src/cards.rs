use gpui::{AnyElement, Context, FontWeight, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_host::AppHost;
use phoenix_model::{ChannelKind, Id, Message};
use phoenix_theme::{c, generated::idx, z};
use phoenix_ui_kit::tag::Tag as _;
use phoenix_ui_kit::{
    avatar::avatar,
    tokens::{named, tk},
};

use crate::{
    parts::{Stick, inbox_box, sm_icon_button, stick_at, sticky_head},
    state::UnreadCard,
};

thread_local! {
    pub static INBOX_SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
}

pub fn channel_label<H: AppHost>(app: &H, ch: Id) -> (SharedString, Option<SharedString>) {
    let c = app.find_channel(ch);
    let name = c.map(|c| c.name.to_string()).unwrap_or_else(|| phoenix_i18n::t!("common.unknown_channel").to_string());
    let guild = c.and_then(|c| c.guild).and_then(|g| app.guild(g)).map(|g| g.name.clone());
    let category = c.and_then(|c| c.parent).and_then(|p| app.channel(p)).filter(|p| p.kind == ChannelKind::Category);
    let guild = match (guild, category) {
        (Some(g), Some(cat)) => Some(format!("{g} \u{203a} {}", cat.name).into()),
        (g, _) => g,
    };
    (name.into(), guild)
}

pub fn head_height<H: AppHost>(app: &H, ch: Id, collapsed: bool) -> gpui::Pixels {
    let text = if channel_label(app, ch).1.is_some() { z(36.) } else { z(20.) };
    z(24.) + text.max(z(32.)) + if collapsed { gpui::px(0.) } else { gpui::px(1.) }
}

pub fn stick(ix: usize, head_h: gpui::Pixels) -> Stick {
    let (edge, radius) = (gpui::px(1.), z(12.));
    INBOX_SCROLL.with(|h| match h.bounds_for_item(ix) {
        Some(card) => stick_at(card.top() - h.bounds().top() + h.offset().y, card.size.height, head_h, edge, radius),
        None => Stick { top: (radius - edge).max(gpui::px(0.)), ..Stick::default() },
    })
}

pub fn channel_head<H: AppHost>(app: &H, ch: Id, buttons: Vec<gpui::Stateful<gpui::Div>>, s: Stick) -> gpui::Div {
    channel_head_with(app, ch, buttons, false, 0, s)
}

pub fn channel_head_with<H: AppHost>(app: &H, ch: Id, buttons: Vec<gpui::Stateful<gpui::Div>>, collapsed: bool, mentions: u32, s: Stick) -> gpui::Div {
    let (name, guild_name) = channel_label(app, ch);
    let channel = app.find_channel(ch);
    let guild = channel.and_then(|c| c.guild).and_then(|g| app.guild(g));
    let glyph = app.channel_glyph(ch);
    div()
        .p(z(12.))
        .rounded_tl(s.top)
        .rounded_tr(s.top)
        .rounded_bl(s.bottom)
        .rounded_br(s.bottom)
        .flex()
        .items_center()
        .gap(z(8.))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGHER))
        .when(!collapsed, |d| d.border_b_1())
        .border_color(tk(idx::BORDER_SUBTLE))
        .node("header", move || format!("inbox-channel-head-{}", ch.0))
        .child(match guild {
            Some(g) => div().size(z(32.)).rounded(z(8.)).overflow_hidden().child(phoenix_ui_kit::guild_icon::guild_icon(Some(&g.icon), &g.name, 32. * phoenix_theme::zoom())),
            None => div().size(z(32.)).rounded(z(8.)).overflow_hidden().child(avatar(channel.and_then(|c| c.voice_users.first()).and_then(|u| app.user(*u)), 32.)),
        })
        .child(named("chevron-right", 12., tk(idx::INTERACTIVE_ICON_DEFAULT)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(z(4.))
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tk(idx::TEXT_DEFAULT))
                        .group("inbox-head-name")
                        .child(named(glyph, 12., tk(idx::INTERACTIVE_ICON_DEFAULT)))
                        .child(div().min_w_0().whitespace_nowrap().overflow_hidden().text_ellipsis().group_hover("inbox-head-name", |s| s.underline()).child(name))
                        .when(mentions > 0, |d| d.child(div().flex_none().ml(z(4.)).child(app.unread_badge(mentions)))),
                )
                .when_some(guild_name, |d, g| {
                    d.child(div().text_size(z(12.)).line_height(z(16.)).text_color(tk(idx::TEXT_DEFAULT)).hover(|s| s.underline()).whitespace_nowrap().overflow_hidden().text_ellipsis().child(g))
                }),
        )
        .child(div().flex().flex_none().items_center().gap(z(8.)).children(buttons))
}

pub fn cozy_message<H: AppHost>(app: &H, m: &Message, pad_y: f32, cx: &mut Context<H>) -> gpui::Div {
    cozy_message_with(app, m, pad_y, cx, None)
}

pub fn cozy_message_with<H: AppHost>(app: &H, m: &Message, pad_y: f32, cx: &mut Context<H>, editor: Option<AnyElement>) -> gpui::Div {
    if editor.is_none() && let Some(sys) = app.system_message(m, cx) {
        return div().child(sys);
    }
    let guild = app.channel_guild(m.channel);
    let author_cow = app.member_user(guild, m.author);
    let u = author_cow.as_deref();
    let name: SharedString = m
        .author_nick
        .clone()
        .or_else(|| app.guild_nick(guild, m.author))
        .or_else(|| u.map(|u| u.display_name.clone()))
        .unwrap_or_else(|| phoenix_i18n::t!("common.unknown"));
    let (name_color, role_gradient) = app.author_role_style_in(guild, m.author);
    let name_color = name_color.map(c).unwrap_or_else(|| tk(idx::TEXT_STRONG));
    let role_dot = app.author_role_dot_in(guild, m.author);
    let bot = u.is_some_and(|u| u.bot).then(|| app.bot_tag_chip(u, false));
    let reply = reply_line(app, m, guild);
    let open_author = app.open_user_click(m.author, m.channel, cx);
    let deco = app.avatar_deco(u, 40. * phoenix_theme::zoom());
    let dot = role_dot.map(|(col, gradient)| app.role_dot(("inbox-role-dot", m.id.0).into(), col, gradient));
    let tag = app.member_server_tag(m.author, u);
    let role_icon = app.role_icon(guild, m.author);
    let time = app.format_timestamp_full(m.timestamp);
    let reply_h = if reply.is_some() { 22. } else { 0. };
    div()
        .relative()
        .pl(z(80.))
        .pr(z(20.))
        .py(z(pad_y))
        .min_h(z(44.))
        .children(reply)
        .child(
            div()
                .absolute()
                .left(z(20.))
                .top(z(pad_y + 2. + reply_h))
                .child(avatar(u, 40.))
                .children(deco),
        )
        .child(
            div()
                .flex()
                .items_center()
                .child(
                    phoenix_text::fonts::styled_name(
                        div()
                            .mr(z(4.))
                            .when(role_dot.is_some(), |d| d.flex().items_center())
                            .text_size(z(16.))
                            .line_height(z(22.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(name_color),
                        u,
                        false,
                    )
                    .id(("inbox-author", m.id.0))
                    .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Link, || name.clone()))
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .on_click(open_author)
                    .children(dot.map(|d| div().flex_none().mr(z(4.)).child(d)))
                    .child(app.role_name_label(name, u, 16., guild.is_some(), role_gradient)),
                )
                .children(tag)
                .children(role_icon)
                .children(bot)
                .child(div().ml(z(4.)).text_size(z(12.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::CHAT_TEXT_MUTED)).child(time)),
        )
        .map(|d| match editor {
            Some(ed) => d.child(ed).children(message_extras(app, m, cx)),
            None => d.children(message_body(app, m, cx)),
        })
}

pub fn reply_line<H: AppHost>(app: &H, m: &Message, guild: Option<Id>) -> Option<AnyElement> {
    m.reply_to?;
    let (ru, nick, text) = match &m.reply_preview {
        Some((a, nick, text)) => {
            (app.member_user(guild, *a), nick.clone().or_else(|| app.guild_nick(guild, *a)), app.reply_preview_text(text))
        }
        None => (None, None, phoenix_i18n::t!("chat.reply_deleted")),
    };
    let ru = ru.as_deref();
    let name = format!(
        "{}{}",
        if m.reply_mentions_author { "@" } else { "" },
        nick.map(|n| n.to_string()).or_else(|| ru.map(|u| u.display_name.to_string())).unwrap_or_else(|| phoenix_i18n::t!("common.unknown").to_string())
    );
    let (color, gradient) = ru.map_or((None, None), |u| app.author_role_style_in(guild, u.id));
    let color = color.map(c).unwrap_or_else(|| tk(idx::TEXT_STRONG));
    let (key, trailing) = if m.reply_preview.is_some() { app.reply_placeholder(m, text.is_empty()) } else { (None, None) };
    let empty = m.reply_preview.is_none() || key.is_some();
    let text = key.map_or(text, |k| phoenix_i18n::t!(k));
    let bot = ru.is_some_and(|u| u.bot).then(|| app.bot_tag_chip(ru, true));
    let label = app.emoji_text_label(text, 14.);
    Some(
        div()
            .relative()
            .h(z(18.))
            .mb(z(4.))
            .flex()
            .items_center()
            .gap(z(4.))
            .text_size(z(14.))
            .line_height(z(18.))
            .child(
                div()
                    .absolute()
                    .left(z(-41.))
                    .top(z(9.))
                    .w(z(37.))
                    .h(z(13.))
                    .border_l_2()
                    .border_t_2()
                    .rounded_tl(z(6.))
                    .border_color(tk(idx::SPINE_DEFAULT)),
            )
            .child(avatar(ru, 16.))
            .children(bot)
            .child(
                phoenix_text::fonts::styled_name(div().flex_none().font_weight(FontWeight::MEDIUM).text_color(color).opacity(0.64), ru, false)
                    .child(app.role_name_label(name.into(), ru, 14., guild.is_some(), gradient)),
            )
            .when_some(ru.and_then(|u| u.tag.clone()), |d, tg| d.child(app.reply_server_tag(&tg)))
            .child(
                div()
                    .flex_initial()
                    .min_w_0()
                    .text_color(tk(idx::TEXT_DEFAULT))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .when(empty, |d| d.italic().pr(z(2.)))
                    .child(label),
            )
            .children(trailing)
            .into_any_element(),
    )
}

pub fn message_extras<H: AppHost>(app: &H, m: &Message, cx: &mut Context<H>) -> Vec<AnyElement> {
    app.message_extras(m, cx)
}

pub fn message_body<H: AppHost>(app: &H, m: &Message, cx: &mut Context<H>) -> Vec<AnyElement> {
    app.message_body(m, cx)
}

pub fn message_entry<H: AppHost>(
    app: &H,
    m: &Message,
    ix: usize,
    cx: &mut Context<H>,
    close_glyph: &'static str,
    close: impl Fn(&mut H, &mut Context<H>) + 'static,
) -> AnyElement {
    let (ch, id) = (m.channel, m.id);
    let s = stick(ix, head_height(app, ch, false));
    let head = channel_head(
        app,
        ch,
        vec![
            phoenix_ui_kit::a11y::named(sm_icon_button(("inbox-jump", id.0), "inbox/jump"), gpui::Role::Button, || phoenix_i18n::t!("inbox.jump")).on_click(cx.listener(move |a, _, _, cx| a.jump_from_inbox(ch, id, cx))),
            phoenix_ui_kit::a11y::named(sm_icon_button(("inbox-x", id.0), close_glyph), gpui::Role::Button, || match close_glyph {
                "close" => phoenix_i18n::t!("tb.remove_bookmark"),
                _ => phoenix_i18n::t!("common.done"),
            }).on_click(cx.listener(move |a, _, _, cx| close(a, cx))),
        ],
        s,
    );
    inbox_box()
        .node("listitem", move || format!("inbox-item-{}", id.0))
        .flex_col_reverse()
        .child(div().pt(z(12.)).pb(z(12.)).child(phoenix_ui_kit::a11y::scoped(("inbox-msg", id.0), cozy_message(app, m, 2., cx))))
        .child(sticky_head(div().id(("inbox-head", id.0)).child(head), s))
        .into_any_element()
}

pub fn card_mentions<H: AppHost>(app: &H, card: &UnreadCard) -> u32 {
    let ch = card.entry.channel;
    let live = app.find_channel(ch).map_or(0, |c| c.mentions);
    card.entry.mentions.max(live)
}

pub fn set_inbox_scroll(y: f32) {
    INBOX_SCROLL.with(|h| h.set_offset(gpui::point(gpui::px(0.), gpui::px(-y))));
}
