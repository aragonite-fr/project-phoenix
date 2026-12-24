use gpui::{AnyElement, App, ClickEvent, Context, Div, Entity, FontWeight, InteractiveElement, IntoElement, MouseDownEvent, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder};
use phoenix_host::AppHost;
use phoenix_i18n::t;
use phoenix_model::{Attachment, AttachmentKind, Embed, Id, Message, ThreadRef, User};
use phoenix_text::fonts::Motion;
use phoenix_text::richtext::{RBlock, RenderedMessage};
use phoenix_theme::{Palette, c, fz, generated::idx, space, z};
use phoenix_ui_kit::avatar::{avatar, avatar_hover};
use phoenix_ui_kit::tag::Tag as _;

use crate::components_view::ComponentsHost;
use crate::header::ChatHeaderHost;
use crate::invite_embed::InviteHost;
use crate::history::ChannelMessages;
use crate::message_bits::{edited_marker, time_tooltip};
use crate::row::{compact_header_measured, compact_header_overflow, compact_header_probe, dated_divider, day_divider, flash_overlay, indent_rich_cached, msg_avatar, msg_left, new_member_badge, role_icon, row_wrapper, server_tag_chip, silent_badge};
use crate::state::ChatState;
use crate::{safety_notice, selection, tk};

pub type ClickFn = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub type MouseFn = Box<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>;

pub enum BlockedRow {
    Normal,
    Hidden,
    Collapsed(AnyElement),
    Expanded(Option<AnyElement>),
}

pub trait ChatViewHost: ChatHeaderHost + ComponentsHost + InviteHost + AppHost<Chat = ChatState> {
    fn mv_suppress_embeds(&mut self, channel: Id, id: Id, shift: bool, cx: &mut Context<Self>);
    fn mv_messages(&self, ch: Id) -> Option<&ChannelMessages>;
    fn mv_blocked_row(&self, entity: &Entity<Self>, entry: &ChannelMessages, i: usize) -> BlockedRow;
    fn mv_wave_block(&self, entity: &Entity<Self>, ch: Id, entry: &ChannelMessages) -> Option<AnyElement>;
    fn mv_top_row_probe() -> AnyElement;
    fn mv_system(&self, entity: &Entity<Self>, msg: &Message, r: &RenderedMessage) -> Option<AnyElement>;
    fn mv_system_hidden(&self, msg: &Message) -> bool;
    fn mv_new_divider(before_group: bool) -> AnyElement {
        crate::rich_emoji::new_divider(before_group)
    }
    fn mv_ui_font() -> &'static str;
    fn mv_hides_simple_embed_content(content: &str, embeds: &[Embed]) -> bool {
        phoenix_text::simple_embed::hides_simple_embed_content(content, embeds)
    }
    fn mv_harm_context(&self, msg: &Message) -> phoenix_base::prefs::HarmContext;
    fn mv_set_media_owner(msg: Option<&Message>);
    fn mv_is_visual(a: &Attachment) -> bool {
        crate::mosaic::is_visual(a)
    }
    fn mv_mosaic(items: &[&Attachment], cx: &App) -> AnyElement;
    fn mv_reactions(&self, entity: &Entity<Self>, msg: &Message, after_accessory: bool) -> AnyElement;
    fn mv_thread_chip(&self, entity: &Entity<Self>, t: &ThreadRef) -> AnyElement;
    fn mv_command_status(&self, entity: &Entity<Self>, msg: &Message) -> Vec<AnyElement>;
    fn mv_ephemeral_footer(entity: &Entity<Self>, msg: &Message) -> AnyElement;
    fn mv_edit_box(&self, entity: &Entity<Self>, msg: &Message, cx: &App) -> Option<Div>;
    fn mv_upload_card(&self, entity: &Entity<Self>, msg: &Message) -> Option<AnyElement>;
    fn mv_reply_preview(&self, id: Id, text: &str) -> (SharedString, Vec<phoenix_text::richtext::PreviewSpan>);
    fn mv_reply_placeholder(&self, referenced: Option<&Message>, voice: bool, preview_empty: bool) -> (Option<&'static str>, Option<AnyElement>);
    fn mv_command_header(&self, entity: &Entity<Self>, msg: &Message, compact: bool, cx: &App) -> Option<AnyElement>;
    fn mv_bot_tag(user: Option<&User>) -> Div;
    fn mv_role_name(text: SharedString, user: Option<&User>, size: f32, in_guild: bool, gradient: Option<[u32; 3]>, show_effect: bool, motion: Motion) -> AnyElement;
    fn mv_open_user(entity: &Entity<Self>, user: Id, channel: Id) -> ClickFn;
    fn mv_open_user_menu(entity: &Entity<Self>, user: Id, channel: Id) -> MouseFn;
    fn mv_open_author(entity: &Entity<Self>, msg: &Message) -> ClickFn;
    fn mv_open_author_menu(entity: &Entity<Self>, msg: &Message) -> MouseFn;
    fn mv_on_right_click(entity: &Entity<Self>, msg: &Message) -> MouseFn;
    fn mv_hovered(key: u64) -> bool {
        phoenix_ui_kit::deco::hovered(key)
    }
    fn mv_plays(key: u64) -> bool;
    fn mv_deco_src(deco: &SharedString, key: u64) -> SharedString;
    fn mv_focused() -> Option<(Id, Id)>;
    fn mv_notify_pane(entity: &Entity<Self>, cx: &mut App);
    fn mv_mark_unread_from(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn mv_jump_to_reply(&mut self, channel: Id, msg: Id, from: Id, cx: &mut Context<Self>);
    fn mv_tag_chip(chip: Div, id: (&'static str, u64), guild: Option<Id>, tag: &(SharedString, Option<SharedString>), entity: Entity<Self>) -> AnyElement;
    fn mv_role_icon(&self, user: Id) -> Option<(SharedString, SharedString)>;
    fn mv_is_new_member(&self, user: Id) -> bool;
    fn mv_is_op(&self, channel: Id, user: Id) -> bool;
    fn mv_op_tag() -> AnyElement;
    fn mv_thread_spine(top: f32) -> Div {
        crate::row::thread_spine(top)
    }
    fn mv_toolbar(&self, entity: &Entity<Self>, msg: &Message, shift: bool) -> AnyElement;
    fn mv_a11y_on() -> bool {
        phoenix_ui_kit::a11y::on()
    }
    fn mv_a11y_attachment(a: &Attachment) -> SharedString {
        phoenix_ui_kit::a11y::attachment(a)
    }
    fn mv_a11y_message(author: &str, replied: Option<&str>, content: &str, edited: bool, accessories: &[SharedString], time: &str) -> SharedString {
        phoenix_ui_kit::a11y::message(&phoenix_ui_kit::a11y::MessageParts { author, replied_author: replied, content, edited, accessories, time })
    }
}

pub fn row<H: ChatViewHost>(entity: &Entity<H>, ix: usize, cx: &mut App) -> AnyElement {
    let app = entity.read(cx);
    let Some(ch_id) = app.selected_channel() else { return div().into_any_element() };
    let Some(entry) = app.mv_messages(ch_id) else { return div().into_any_element() };
    if ix == 0 {
        return row_wrapper()
            .relative()
            .when(entry.msgs.is_empty() && !entry.reached_start, |d| d.pb(z(20.)))
            .child(crate::intro::intro(app, entity, ch_id, entry.reached_start))
            .when(entry.msgs.is_empty(), |d| d.children(app.mv_wave_block(entity, ch_id, entry)))
            .child(H::mv_top_row_probe())
            .into_any_element();
    }
    let i = ix - 1;
    let (Some(msg), Some(r)) = (entry.msgs.get(i), entry.rendered.get(i)) else {
        return div().into_any_element();
    };
    let el = match app.mv_blocked_row(entity, entry, i) {
        BlockedRow::Normal => message(app, entity, msg, r, entry, cx),
        BlockedRow::Hidden => div().into_any_element(),
        BlockedRow::Collapsed(bar) => bar,
        BlockedRow::Expanded(bar) => {
            let m = message(app, entity, msg, r, entry, cx);
            row_wrapper().bg(tk(idx::MESSAGE_BACKGROUND_HOVER)).children(bar).child(m).into_any_element()
        }
    };
    if i + 1 == entry.msgs.len() {
        return row_wrapper().pb(z(24.)).child(el).children(app.mv_wave_block(entity, ch_id, entry)).into_any_element();
    }
    el
}

pub fn message<H: ChatViewHost>(
    app: &H,
    entity: &Entity<H>,
    msg: &Message,
    r: &RenderedMessage,
    entry: &ChannelMessages,
    cx: &App,
) -> AnyElement {
    let author_cow = app.member_user(app.selected_guild(), msg.author);
    let author = author_cow.as_deref();
    let name = msg.author_nick.clone().or_else(|| app.member_nick(msg.author)).or_else(|| author.map(|u| u.display_name.clone())).unwrap_or_else(|| t!("common.unknown"));
    let (author_role_color, author_role_gradient) = app.author_role_style(msg.author);
    let color = author_role_color.map(c).unwrap_or_else(|| tk(idx::TEXT_STRONG));
    let id = msg.id;
    if crate::system::is_system(msg.kind) {
        let mut flat = r.clone();
        flat.group_start = false;
        flat.day_divider = None;
        if let Some(sys) = app.mv_system(entity, msg, &flat) {
            let new_marker = app.chat().unread_marker.is_some_and(|(_, m)| m == id);
            let hidden = app.mv_system_hidden(msg);
            return row_wrapper()
                .when_some(r.day_divider.clone(), |d, label| d.child(day_divider(label)))
                .when(!hidden && new_marker && r.day_divider.is_none(), |d| d.child(H::mv_new_divider(r.group_start)))
                .when(!hidden && r.group_start, |d| d.child(div().h(z(17.))))
                .child(if hidden { sys } else { system_row(app, entity, msg, sys) })
                .into_any_element();
        }
    }
    let compact = app.synced().compact;
    let editing = app.chat().edit.as_ref().is_some_and(|e| e.id == id);
    let replying = app.compose().replying_to == Some(id);
    let reply_pings_me = msg.reply_mentions_author
        && msg.reply_to.and_then(|rid| entry.index_of(rid)).is_some_and(|p| entry.msgs[p].author == app.me().id);
    let mentioned = r.mentions_me || msg.mention_everyone || reply_pings_me || (msg.author != app.me().id && msg.mention_users.contains(&app.me().id));
    let ts = msg.timestamp;
    let edited_at = if msg.edited_at > 0 { msg.edited_at } else { ts };

    let mut content = Content::new();
    let last_text = r.blocks.iter().rposition(|b| matches!(b, RBlock::Text(_)));
    let n_blocks = r.blocks.len();
    let compact_avatars = compact && app.synced().flag("avatars");
    let compact_header_left = 16. * phoenix_theme::font_scale();
    let is_bot = author.is_some_and(|a| a.bot);
    let overflow = if compact {
        compact_header_measured(id, compact_header_left).unwrap_or_else(|| compact_header_overflow(
            &r.time_short,
            &name,
            compact_avatars,
            is_bot,
            author.and_then(|u| u.tag.as_ref()).map(|t| t.0.as_ref()),
            compact_header_left,
            cx,
        ))
    } else {
        0.
    };
    if compact && !matches!(r.blocks.first(), Some(RBlock::Text(_))) {
        content = content.push(div().flex_none().h(fz(22.)));
    }
    let show_embed = |e: &&phoenix_model::Embed| {
        let sy = app.synced();
        let media = matches!(e.kind.as_deref(), Some("image" | "gifv" | "video"));
        let safety = matches!(e.kind.as_deref(), Some(safety_notice::SYSTEM_NOTIFICATION | safety_notice::POLICY_NOTICE));
        safety || (sy.flag("embeds") && (!media || sy.flag("media-links")))
    };
    let gif_only = msg.embeds.iter().all(|e| show_embed(&e)) && H::mv_hides_simple_embed_content(&msg.content, &msg.embeds);
    let mut text = div().flex().flex_col().min_w_0().tag(move || format!("message-content-{}", id.0));
    let has_text = !gif_only && !r.blocks.is_empty();
    let single_plain = match r.blocks.as_slice() {
        [RBlock::Text(t)] if !gif_only && !compact && !msg.edited && crate::rich_body::is_plain::<H>(t) => Some(t),
        _ => None,
    };
    if let Some(t) = single_plain {
        text = text.line_height(gpui::relative(1.375)).children(crate::rich_body::plain_parts::<H>(id, 0, t));
    }
    for (bi, b) in r.blocks.iter().enumerate().filter(|_| !gif_only && single_plain.is_none()) {
        let edited_here = (msg.edited && last_text == Some(bi) && bi + 1 == n_blocks).then_some(edited_at);
        match b {
            RBlock::Text(t) if compact && bi == 0 => {
                text = text.child(crate::rich_body::rich(entity, id, bi, &indent_rich_cached(id, bi, t, overflow, cx), edited_here));
            }
            _ => text = text.child(crate::rich_body::block(entity, id, bi, b, edited_here)),
        }
    }
    if has_text {
        content = content.text(text);
    }
    let edited_after_embeds = msg.edited && last_text.is_none();
    if msg.edited && !edited_after_embeds && !last_text.is_some_and(|l| l + 1 == n_blocks) {
        content = content.push(edited_marker(edited_at));
    }
    let has_media = !msg.attachments.is_empty() || !msg.embeds.is_empty();
    if has_media {
        phoenix_media::set_current_author(Some(phoenix_media::ViewerAuthor {
            user: author.cloned(),
            name: name.clone(),
            color,
            time: r.time_full.clone(),
        }));
    }
    content = content.extend(crate::invite_embed::render(app, entity, msg.author, &msg.content, cx));
    let before_accessories = content;
    let mut content = div().flex().flex_col().min_w_0().tag(move || format!("message-accessories-{}", id.0));
    if !msg.attachments.is_empty() {
        phoenix_base::prefs::set_harm_context(app.mv_harm_context(msg));
        H::mv_set_media_owner((msg.author == app.me().id).then_some(msg));
        let shown = || msg.attachments.iter().enumerate().filter(|(_, a)| !a.thumbnail);
        let visual: Vec<&Attachment> = shown().map(|(_, a)| a).filter(|a| H::mv_is_visual(a)).collect();
        if visual.len() >= 2 && phoenix_base::prefs::inline_attachments() {
            content = content.child(H::mv_mosaic(&visual, cx));
            for (i, a) in shown().filter(|(_, a)| !H::mv_is_visual(a)) {
                content = content.child(div().mt(z(4.)).child(phoenix_ui_kit::a11y::scoped(("attachment", i), crate::embed::message_attachment(a, entity, msg.id, i, cx))));
            }
        } else {
            for (i, a) in shown() {
                content = content.child(phoenix_ui_kit::a11y::scoped(("attachment", i), crate::embed::message_attachment(a, entity, msg.id, i, cx)));
            }
        }
        H::mv_set_media_owner(None);
        for (i, _) in msg.attachments.iter().enumerate().filter(|(_, a)| matches!(a.kind, AttachmentKind::Image)) {
            selection::note_image(id.0, i, t!("a11y.image"));
        }
    }
    let spoilered = !msg.embeds.is_empty() && msg.content.contains("||") && phoenix_text::markdown::has_spoiler_link(&msg.content);
    if !msg.embeds.is_empty() {
        phoenix_base::prefs::set_harm_context(app.mv_harm_context(msg));
    }
    let can_suppress = msg.type_id == 0 || msg.type_id == 19;
    let can_suppress = can_suppress
        && msg.send_state == phoenix_model::SendState::Sent
        && (msg.author == app.me().id || app.has_permission(app.channel(msg.channel).and_then(|c| c.guild), phoenix_backend::perms::MANAGE_MESSAGES));
    for (ei, e) in msg.embeds.iter().filter(show_embed).enumerate() {
        let spoiler = spoilered.then(|| SharedString::from(format!("embed-{}-{ei}", id.0)));
        let el = crate::embed::embed_for_msg(app, entity, e, Some((id.0, selection::EMBED_BASE + ei * selection::EMBED_STRIDE)), spoiler, cx);
        let el = if can_suppress { suppress_wrap(entity, msg.channel, id, ei, el) } else { el };
        content = content.child(phoenix_ui_kit::a11y::scoped(("embed", ei), el));
    }
    let has_accessories = !msg.attachments.is_empty() || msg.embeds.iter().any(|e| show_embed(&e));
    let mut content = if has_accessories { before_accessories.push(content) } else { before_accessories };
    phoenix_base::prefs::set_harm_context(phoenix_base::prefs::HarmContext::Own);
    if has_media {
        phoenix_media::set_current_author(None);
    }
    if let Some(f) = &msg.forward {
        content = Content::new().push(crate::forward::wrap(app, f, content.finish()));
    }
    phoenix_base::prefs::set_harm_context(app.mv_harm_context(msg));
    content = content.extend(crate::components_view::render(app, entity, msg, cx));
    phoenix_base::prefs::set_harm_context(phoenix_base::prefs::HarmContext::Own);
    content = content.extend(crate::poll_view::render_poll(app, entity, msg));
    if edited_after_embeds {
        content = content.push(div().mt(z(4.)).h(z(20.)).flex().items_center().child(edited_marker(edited_at)));
    }
    if !msg.reactions.is_empty() && app.synced().flag("reactions") {
        let after_accessory = !msg.attachments.is_empty() || msg.embeds.iter().any(|e| show_embed(&e)) || msg.forward.is_some();
        content = content.push(app.mv_reactions(entity, msg, after_accessory));
    }
    if let Some(t) = &msg.thread {
        content = content.push(app.mv_thread_chip(entity, t));
    }
    content = content.extend(app.mv_command_status(entity, msg));
    if msg.flags & phoenix_model::FLAG_EPHEMERAL != 0 {
        content = content.push(H::mv_ephemeral_footer(entity, msg));
    }
    let content = match app.mv_edit_box(entity, msg, cx) {
        Some(b) => b,
        None => content.finish(),
    };
    let content = if msg.send_state == phoenix_model::SendState::Sending && msg.interaction.is_none() { content.opacity(0.5) } else { content };
    let content = match app.mv_upload_card(entity, msg) {
        Some(card) => div().flex().flex_col().min_w_0().child(content).child(card),
        None => content,
    };

    let reply = msg.reply_to.map(|rid| {
        let found = entry.index_of(rid);
        let (ru, (preview, mranges), rnick) = match found {
            Some(p) => (
                app.member_user(app.selected_guild(), entry.msgs[p].author),
                (entry.rendered[p].preview.clone(), entry.rendered[p].preview_mentions.clone()),
                entry.msgs[p].author_nick.clone().or_else(|| app.member_nick(entry.msgs[p].author)).or_else(|| {
                    let a = entry.msgs[p].author;
                    entry.msgs.iter().rev().take(64).filter(|m| m.author == a).find_map(|m| m.author_nick.clone())
                }),
            ),
            None => match &msg.reply_preview {
                Some((a, nick, text)) => (
                    app.member_user(app.selected_guild(), *a),
                    app.mv_reply_preview(msg.id, text),
                    nick.clone().or_else(|| app.member_nick(*a)),
                ),
                None => (None, (t!("chat.reply_deleted"), Vec::new()), None),
            },
        };
        selection::note_reply(msg.id.0, ru.as_ref().and_then(|u| u.tag.as_ref()).map(|t| t.0.as_ref()));
        let (reply_key, reply_trailing) = app.mv_reply_placeholder( found.map(|p| &entry.msgs[p]).or(msg.reply_ref.as_deref()), msg.reply_voice, preview.is_empty());
        let reply_edited = found.map(|p| &entry.msgs[p]).filter(|m| m.edited && !m.content.trim().is_empty()).map(|m| m.edited_at);
        let spoken_preview = reply_key.is_none().then(|| {
            let spoiler = phoenix_ui_kit::a11y::spoiler_label();
            match found {
                Some(p) => {
                    let hidden = phoenix_ui_kit::a11y::hidden_spoilers(&entry.rendered[p].blocks);
                    (!hidden.is_empty()).then(|| phoenix_ui_kit::a11y::spoken_blocks(&entry.rendered[p].parsed, &|i| hidden.contains(&i), &spoiler).into())
                }
                None => msg.reply_preview.as_ref().filter(|(_, _, text)| text.contains("||")).map(|(_, _, text)| phoenix_ui_kit::a11y::spoken_source(text, &spoiler)),
            }
        }).flatten();
        let found = found.or_else(|| msg.reply_preview.as_ref().map(|_| usize::MAX));
        let (e, ch, from) = (entity.clone(), msg.channel, msg.id);
        crate::reply::ReplyLine {
            msg: msg.id.0,
            compact,
            avatar: (!compact).then(|| avatar(ru.as_deref(), 16.).into_any_element()),
            bot_tag: ru.as_deref().is_some_and(|u| u.bot).then(|| H::mv_bot_tag(ru.as_deref()).ml_0().into_any_element()),
            author: {
                let (reply_color, reply_gradient) = ru.as_deref().map(|u| app.author_role_style(u.id)).unwrap_or((None, None));
                let reply_text = SharedString::from(format!(
                    "{}{}",
                    if msg.reply_mentions_author { "@" } else { "" },
                    rnick.map(|n| n.to_string()).or_else(|| ru.as_deref().map(|u| u.display_name.to_string())).unwrap_or_else(|| t!("common.unknown").to_string())
                ));
                phoenix_text::fonts::styled_name(
                    div()
                        .flex_none()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(reply_color.map(c).unwrap_or_else(|| tk(idx::TEXT_STRONG)))
                        .opacity(0.64),
                    ru.as_deref(),
                    false,
                )
                .id(("reply-author", msg.id.0))
                .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || reply_text.clone()))
                .node("username", move || format!("message-reply-author-{}", msg.id.0))
                .when_some(ru.as_deref().map(|u| u.id), |d, uid| {
                    d.cursor_pointer()
                        .hover(|s| s.underline())
                        .on_click(H::mv_open_user(entity, uid, msg.channel))
                        .on_mouse_down(gpui::MouseButton::Right, H::mv_open_user_menu(entity, uid, msg.channel))
                })
                .child({
                    let hovered = H::mv_hovered(H::avatar_hover_key(2, msg.id.0));
                    let motion = if hovered { Motion::Loop } else { Motion::Still };
                    H::mv_role_name(reply_text, ru.as_deref(), 14., app.selected_guild().is_some(), reply_gradient, hovered, motion)
                })
            }.into_any_element(),
            server_tag: ru.and_then(|u| u.tag.clone()).map(|tg| server_tag_chip(&tg, true).opacity(0.64).into_any_element()),
            text: match reply_key {
                Some(k) if found.is_some() => t!(k),
                _ => preview,
            },
            spoken: spoken_preview,
            mentions: mranges,
            italic: found.is_none() || reply_key.is_some(),
            trailing: reply_trailing.filter(|_| found.is_some()),
            edited: reply_edited.map(|ts| div().flex_none().ml(z(-2.)).child(edited_marker(ts)).into_any_element()),
            on_jump: Box::new(move |_, cx| e.update(cx, |a, cx| a.mv_jump_to_reply(ch, rid, from, cx))),
        }
        .into_any_element()
    });

    let reply = reply.or_else(|| if msg.reply_to.is_none() { app.mv_command_header(entity, msg, compact, cx) } else { None });

    let a11y_name = name.clone();
    let author_name = (compact || r.group_start).then(|| {
        let role_dot = app.author_role_dot(msg.author);
        let open_author = H::mv_open_author(entity, msg);
        phoenix_text::fonts::styled_name(div(), author, false)
            .flex_none()
            .when(role_dot.is_some(), |d| d.flex().items_center())
            .text_size(fz(16.))
            .line_height(fz(22.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .id(("msg-author", id.0))
            .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || a11y_name.clone()))
            .relative()
            .tag(move || format!("message-username-{}", id.0))
            .cursor_pointer()
            .hover(|s| s.underline())
            .on_click(move |ev, w, cx| {
                if !selection::has_selection() {
                    open_author(ev, w, cx);
                }
            })
            .on_mouse_down(gpui::MouseButton::Right, H::mv_open_author_menu(entity, msg))
            .when(author_role_gradient.is_some(), |d| d.child(crate::message_ext::anchor_probe(id, crate::message_ext::NAME_ANCHOR)))
            .children(role_dot.map(|(col, gradient)| {
                let hovered = H::mv_hovered(H::avatar_hover_key(2, msg.id.0));
                div().flex_none().mr(z(4.)).child(phoenix_ui_kit::role_dot::role_dot(("msg-role-dot", id.0), col, gradient, hovered, fz(20.)))
            }))
            .map(|d| {
                let hovered = H::mv_hovered(H::avatar_hover_key(2, msg.id.0));
                let motion = if hovered { Motion::Loop } else { Motion::Still };
                selection::note(id.0, selection::AUTHOR_BLOCK, name.clone(), &[]);
                selection::note_header(id.0, author.and_then(|u| u.tag.as_ref()).map(|t| t.0.as_ref()), if compact { &r.time_short } else { &r.time_full }, compact);
                if author_role_gradient.is_none() {
                    let len = name.len();
                    let st = selection::inherited_text(id.0, selection::AUTHOR_BLOCK, 0, name);
                    let probe = selection::probe_with(st.layout().clone(), id.0, selection::AUTHOR_BLOCK, 0, len, move |b| {
                        crate::message_ext::note_author_anchor(id, crate::message_ext::NAME_ANCHOR, b)
                    });
                    d.child(st).child(probe)
                } else {
                    d.child(
                        div()
                            .relative()
                            .child(selection::ghost(id.0, selection::AUTHOR_BLOCK, name.clone()))
                            .child(H::mv_role_name(name, author, 16., app.selected_guild().is_some(), author_role_gradient, hovered, motion)),
                    )
                }
            })
    });

    let show_toolbar = H::mv_hovered(H::avatar_hover_key(2, id.0))
        || app.chat().menu.is_some_and(|m| m.msg == id)
        || H::mv_focused() == Some((msg.channel, id));
    let base = div()
        .id(("msg", id.0))
        .tag(move || format!("chat-messages-{}-{}", msg.channel.0, id.0))
        .when(H::mv_a11y_on(), |d| {
            let replied = msg.reply_to.map(|rid| match entry.index_of(rid) {
                Some(p) => {
                    let a = entry.msgs[p].author;
                    entry.msgs[p].author_nick.clone().or_else(|| app.member_nick(a)).or_else(|| app.member_user(app.selected_guild(), a).map(|u| u.display_name.clone()))
                }
                None => msg.reply_preview.as_ref().and_then(|(a, nick, _)| nick.clone().or_else(|| app.member_nick(*a)).or_else(|| app.member_user(app.selected_guild(), *a).map(|u| u.display_name.clone()))),
            });
            let replied = replied.flatten();
            let spoiler = phoenix_ui_kit::a11y::spoiler_label();
            let mut accessories: Vec<SharedString> = msg
                .attachments
                .iter()
                .map(|a| {
                    let media = matches!(a.kind, phoenix_model::AttachmentKind::Image | phoenix_model::AttachmentKind::Video);
                    if media && a.is_spoiler() && !phoenix_media::is_revealed(&a.url, cx) { spoiler.clone() } else { H::mv_a11y_attachment(a) }
                })
                .collect();
            let mut shown = 0;
            for e in &msg.embeds {
                let covered = show_embed(&e) && spoilered && !phoenix_media::is_revealed(&format!("embed-{}-{shown}", id.0).into(), cx);
                shown += usize::from(show_embed(&e));
                if covered {
                    accessories.push(spoiler.clone());
                } else if let Some(text) = e.title.as_ref().or(e.description.as_ref()) {
                    accessories.push(phoenix_ui_kit::a11y::spoken_source(text, &spoiler));
                }
            }
            let hidden = phoenix_ui_kit::a11y::hidden_spoilers(&r.blocks);
            let content = phoenix_ui_kit::a11y::spoken_blocks(&r.parsed, &|i| hidden.contains(&i), &spoiler);
            let label = H::mv_a11y_message(&a11y_name, replied.as_deref(), &content, msg.edited, &accessories, if r.group_start { &r.time_full } else { &r.time_short });
            let d = d.role(gpui::Role::Article).aria_label(label);
            if H::mv_focused() == Some((msg.channel, id)) { d.aria_active_descendant() } else { d }
        })
        .group("msg")
        .child(app.avatar_hover_guard(H::avatar_hover_key(2, id.0)))
        .on_hover({
            let e = entity.clone();
            move |h, _, cx| {
                if H::set_avatar_hover(H::avatar_hover_key(2, id.0), *h, cx) {
                    H::mv_notify_pane(&e, cx);
                }
            }
        })
        .on_mouse_down(gpui::MouseButton::Right, H::mv_on_right_click(entity, msg))
        .on_mouse_down(gpui::MouseButton::Left, {
            let (e, ch) = (entity.clone(), msg.channel);
            move |ev: &gpui::MouseDownEvent, _, cx| {
                if ev.modifiers.alt && !ev.modifiers.control && !ev.modifiers.platform {
                    cx.stop_propagation();
                    e.update(cx, |a, cx| a.mv_mark_unread_from(ch, id, cx));
                }
            }
        })
        .relative()
        .pr(z(space::xl()))
        .map(|d| {
            let ephemeral = msg.flags & phoenix_model::FLAG_EPHEMERAL != 0;
            let (bg, hover, bar) = if ephemeral {
                (idx::BRAND_05A, idx::BRAND_10A, Some(idx::BRAND_500))
            } else if replying {
                (idx::MESSAGE_HIGHLIGHT_BACKGROUND_DEFAULT, idx::BRAND_10A, Some(idx::BRAND_500))
            } else if mentioned {
                (idx::MESSAGE_MENTIONED_BACKGROUND_DEFAULT, idx::MESSAGE_MENTIONED_BACKGROUND_HOVER, Some(idx::ICON_FEEDBACK_WARNING))
            } else {
                (usize::MAX, idx::MESSAGE_BACKGROUND_HOVER, None)
            };
            let selected = editing || app.chat().menu.is_some_and(|m| m.msg == id) || H::mv_focused() == Some((msg.channel, id));
            let d = match (bar, selected) {
                (_, true) => d.bg(tk(hover)),
                (Some(_), false) => d.bg(tk(bg)),
                (None, false) => d,
            };
            d.hover(move |s| s.bg(tk(hover))).when_some(bar, |d, b| {
                d.child(div().absolute().left_0().top_0().bottom_0().w(z(2.)).bg(tk(b)))
            })
            .when(app.chat().flash == Some(id), |d| d.child(flash_overlay(id)))
        });

    let silent = msg.flags & phoenix_model::SUPPRESS_NOTIFICATIONS != 0;
    let body = if compact {
        base.pl(fz(80.))
            .py(fz(2.))
            .when_some(reply, |d, reply| d.child(reply))
            .child(
                div()
                    .absolute()
                    .left(z(compact_header_left))
                    .top(fz(if msg.reply_to.is_some() { 24. } else { 2. }))
                    .h(fz(22.))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .id(("msg-time", id.0))
                            .tag(move || format!("message-timestamp-{}", id.0))
                            .flex_none()
                            .mr(fz(4.))
                            .text_size(fz(11.))
                            .text_color(tk(idx::TEXT_MUTED))
                            .tooltip(time_tooltip(ts))
                            .children(selection::selectable_parts(
                                id.0,
                                selection::COMPACT_TIME_BLOCK,
                                1,
                                r.time_short.clone(),
                                gpui::Font { family: H::mv_ui_font().into(), ..Default::default() },
                                tk(idx::TEXT_MUTED),
                            )),
                    )
                    .when(compact_avatars, |d| {
                        d.child(
                            div()
                                .id(("msg-avatar-compact", id.0))
                                .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || a11y_name.clone()))
                                .relative()
                                .flex_none()
                                .ml(fz(1.6))
                                .mr(fz(4.))
                                .cursor_pointer()
                                .rounded_full()
                                .tag(move || format!("message-avatar-{}", id.0))
                                .on_click(H::mv_open_author(entity, msg))
            .on_mouse_down(gpui::MouseButton::Right, H::mv_open_author_menu(entity, msg))
                                .child(crate::message_ext::anchor_probe(id, crate::message_ext::AVATAR_ANCHOR))
                                .child(avatar(author, 16. * phoenix_theme::font_scale())),
                        )
                    })
                    .children(author_name)
                    .when_some(author.and_then(|u| u.tag.clone()), |d, tg| {
                        d.child(H::mv_tag_chip(server_tag_chip(&tg, false), ("msg-tag-c", id.0), author.and_then(|u| u.tag_guild), &tg, entity.clone()))
                    })
                    .when_some(app.mv_role_icon(msg.author), |d, u| d.child(role_icon(u).relative().when(selection::spanned(id.0, selection::TAG_BLOCK), |d| d.child(selection::overlay()))))
                    .when(app.mv_is_new_member(msg.author), |d| d.child(new_member_badge(msg.id)))
                    .when(is_bot, |d| d.child(H::mv_bot_tag(author)))
                    .when(app.mv_is_op(msg.channel, msg.author), |d| d.child(H::mv_op_tag()))
                    .when(silent, |d| d.child(silent_badge(id)))
                    .child(compact_header_probe(id)),
            )
            .child(content)
    } else {
        base.pl(z(msg_left()))
            .py(fz(2.))
            .when_some(reply, |d, reply| d.child(reply))
            .when(r.group_start, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(if phoenix_theme::font_scaled_down() { fz(16.) } else { z(space::md()) })
                        .top({
                            let pad = if phoenix_theme::font_scaled_down() { 4. * phoenix_theme::font_scale() } else { 4. };
                            z(if msg.reply_to.is_some() { 18. * phoenix_theme::font_scale() + 4. + pad } else { pad })
                        })
                        .id(("msg-avatar", id.0))
                        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || a11y_name.clone()))
                        .cursor_pointer()
                        .rounded_full()
                        .tag(move || format!("message-avatar-{}", id.0))
                        .hover(|s| {
                            s.shadow(vec![gpui::BoxShadow {
                                color: gpui::hsla(0., 0., 0., 0.16),
                                offset: gpui::point(z(0.), z(4.)),
                                blur_radius: z(4.),
                                spread_radius: z(0.),
                                inset: false,
                            }])
                        })
                        .active(|s| s.mt(z(1.)))
                        .on_click(H::mv_open_author(entity, msg))
            .on_mouse_down(gpui::MouseButton::Right, H::mv_open_author_menu(entity, msg))
                        .child(crate::message_ext::anchor_probe(id, crate::message_ext::AVATAR_ANCHOR))
                        .child(avatar_hover(author, msg_avatar(), H::mv_plays(H::avatar_hover_key(2, id.0))))
                        .when_some(author.and_then(|u| u.decoration.clone()), |d, deco| {
                            let s = msg_avatar() * 1.2;
                            let off = (s - msg_avatar()) / 2.;
                            d.child(
                                gpui::img(H::mv_deco_src(&deco, H::avatar_hover_key(2, id.0)))
                                    .id("deco-frames")
                                    .absolute()
                                    .size(z(s))
                                    .left(z(-off))
                                    .top(z(-off)),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .min_h(fz(22.))
                        .children(author_name)
                        .when_some(author.and_then(|u| u.tag.clone()), |d, tg| {
                            d.child(H::mv_tag_chip(server_tag_chip(&tg, false), ("msg-tag", id.0), author.and_then(|u| u.tag_guild), &tg, entity.clone()))
                        })
                        .when_some(app.mv_role_icon(msg.author), |d, u| d.child(role_icon(u).relative().when(selection::spanned(id.0, selection::TAG_BLOCK), |d| d.child(selection::overlay()))))
                    .when(app.mv_is_new_member(msg.author), |d| d.child(new_member_badge(msg.id)))
                        .when(is_bot, |d| d.child(H::mv_bot_tag(author)))
                        .when(app.mv_is_op(msg.channel, msg.author), |d| d.child(H::mv_op_tag()))
                        .child(
                            div()
                                .id(("msg-time", id.0))
                                .tag(move || format!("message-timestamp-{}", id.0))
                                .ml(fz(4.))
                                .h(fz(20.))
                                .flex()
                                .items_center()
                                .flex_none()
                                .text_size(fz(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(tk(idx::CHAT_TEXT_MUTED))
                                .tooltip(time_tooltip(ts))
                                .children(selection::selectable_parts(
                                    id.0,
                                    selection::TIME_BLOCK,
                                    selection::TIME_PREFIX,
                                    r.time_full.clone(),
                                    gpui::Font { family: H::mv_ui_font().into(), weight: FontWeight::MEDIUM, ..Default::default() },
                                    tk(idx::CHAT_TEXT_MUTED),
                                )),
                        )
                        .when(silent, |d| d.child(silent_badge(id))),
                )
            })
            .when(!r.group_start, |d| {
                d.child(
                    div()
                        .id(("msg-time", id.0))
                        .tag(move || format!("message-timestamp-{}", id.0))
                        .absolute()
                        .left_0()
                        .top(fz(2.))
                        .w(if phoenix_theme::font_scaled_down() { fz(56.) } else { z(56.) })
                        .h(fz(22.))
                        .flex()
                        .items_center()
                        .justify_end()
                        .text_size(fz(11.))
                        .text_color(gpui::transparent_black())
                        .group_hover("msg", |s| s.text_color(tk(idx::TEXT_MUTED)))
                        .tooltip(time_tooltip(ts))
                        .child(r.time_short.clone()),
                )
            })
            .child(content)
    }
    .when(!compact && msg.thread.is_some(), |d| d.child(H::mv_thread_spine(if msg.reply_to.is_some() { 70. } else { 48. })))
    .when(show_toolbar, |d| d.child(app.mv_toolbar(entity, msg, app.chat().shift_held)));
    let new_marker = app.chat().unread_marker.is_some_and(|(_, m)| m == id);
    let gap = if !r.group_start { 0. } else if compact { 4. } else { 17. * phoenix_theme::font_scale() };
    if gap == 0. && !new_marker && r.day_divider.is_none() {
        return body.w_full().into_any_element();
    }
    row_wrapper()
        .when_some(r.day_divider.clone(), |d, label| d.child(dated_divider(label, new_marker)))
        .when(new_marker && r.day_divider.is_none(), |d| d.child(H::mv_new_divider(r.group_start)))
        .child(body.mt(z(gap)))
        .into_any_element()
}

struct Content {
    div: Div,
    text: Option<Div>,
    shared: bool,
}

impl Content {
    fn new() -> Self {
        Self { div: div().flex().flex_col().min_w_0().text_size(fz(16.)).text_color(c(Palette::TEXT_NORMAL)), text: None, shared: false }
    }

    fn text(self, text: Div) -> Self {
        Self { text: Some(text), ..self }
    }

    fn push(self, el: impl IntoElement) -> Self {
        let div = match self.text {
            Some(t) => self.div.child(t),
            None => self.div,
        };
        Self { div: div.child(el), text: None, shared: true }
    }

    fn extend(self, els: impl IntoIterator<Item = AnyElement>) -> Self {
        let mut els = els.into_iter().peekable();
        if els.peek().is_none() {
            return self;
        }
        let div = match self.text {
            Some(t) => self.div.child(t),
            None => self.div,
        };
        Self { div: div.children(els), text: None, shared: true }
    }

    fn finish(self) -> Div {
        match self.text {
            Some(t) if !self.shared => t.text_size(fz(16.)).text_color(c(Palette::TEXT_NORMAL)),
            Some(t) => self.div.child(t),
            None => self.div,
        }
    }
}

fn system_row<H: ChatViewHost>(app: &H, entity: &Entity<H>, msg: &Message, sys: AnyElement) -> AnyElement {
    let id = msg.id;
    let key = H::avatar_hover_key(2, id.0);
    let selected = app.chat().menu.is_some_and(|m| m.msg == id) || H::mv_focused() == Some((msg.channel, id));
    let show_toolbar = selected || H::mv_hovered(key);
    div()
        .id(("sysrow", id.0))
        .group("msg")
        .relative()
        .child(app.avatar_hover_guard(key))
        .on_hover({
            let e = entity.clone();
            move |h, _, cx| {
                if H::set_avatar_hover(key, *h, cx) {
                    H::mv_notify_pane(&e, cx);
                }
            }
        })
        .on_mouse_down(gpui::MouseButton::Right, H::mv_on_right_click(entity, msg))
        .when(selected, |d| d.bg(tk(idx::MESSAGE_BACKGROUND_HOVER)))
        .hover(|s| s.bg(tk(idx::MESSAGE_BACKGROUND_HOVER)))
        .when_some(app.chat().flash.filter(|f| *f == id), |d, f| d.child(flash_overlay(f)))
        .child(sys)
        .when(show_toolbar, |d| d.child(app.mv_toolbar(entity, msg, app.chat().shift_held)))
        .into_any_element()
}

pub fn harm_context<H: AppHost + phoenix_home_ui::slices::UiSlices>(app: &H, msg: &Message) -> phoenix_base::prefs::HarmContext {
    use phoenix_base::prefs::HarmContext as C;
    if msg.author == app.me().id {
        C::Own
    } else if app.channel_guild(msg.channel).is_some() {
        C::Guild
    } else if app.nav().relationships.iter().any(|r| r.user == msg.author && r.kind == phoenix_backend::types::home::RelationshipKind::Friend) {
        C::FriendDm
    } else {
        C::NonFriendDm
    }
}

fn suppress_wrap<H: ChatViewHost>(entity: &Entity<H>, channel: Id, id: Id, index: usize, el: AnyElement) -> AnyElement {
    let group = SharedString::from(format!("embed-suppress-{}-{index}", id.0));
    let e = entity.clone();
    div()
        .relative()
        .self_start()
        .max_w_full()
        .group(group.clone())
        .child(el)
        .child(
            div()
                .id(("embed-suppress", (id.0 as usize).wrapping_mul(64).wrapping_add(index)))
                .absolute()
                .top(z(4.))
                .right(z(-28.))
                .size(z(20.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(z(4.))
                .cursor_pointer()
                .invisible()
                .group_hover(group, |s| s.visible())
                .hover(|s| s.bg(c(Palette::SURFACE_HIGHER)))
                .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || t!("msg.suppress_button")))
                .tooltip(phoenix_ui_kit::tooltip::tip(t!("msg.suppress_button")))
                .on_click(move |ev: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    let shift = ev.modifiers().shift;
                    e.update(cx, |a, cx| a.mv_suppress_embeds(channel, id, shift, cx));
                })
                .child(gpui::svg().path(phoenix_theme::icons::path("close")).size(z(16.)).text_color(c(Palette::INTERACTIVE))),
        )
        .into_any_element()
}
