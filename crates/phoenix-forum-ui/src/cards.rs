use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, div, img, prelude::*};
use phoenix_backend::{
    backend::Backend as _,
    types::commands::{ForumPost, ForumTag},
};
use phoenix_model::{Attachment, AttachmentKind, ChannelKind, Id, Reaction, ThreadRef};
use phoenix_theme::{Palette, c, generated::idx, tok, z};
use phoenix_ui_kit::icon::{Icon, icon};
use phoenix_ui_kit::tag::Tag as _;

use phoenix_backend::file_types::is_gif;

use crate::{ForumHost, forum_kit::*, thread_menu::open_post};

pub const THREE_BY_TWO: f32 = 2. / 3.;
pub const SIXTEEN_BY_NINE: f32 = 0.5625;

pub fn open_forum<H: ForumHost>(app: &H) -> Option<Id> {
    let id = app.selected_channel()?;
    (app.channel(id)?.kind == ChannelKind::Forum).then_some(id)
}

pub fn is_unread<H: ForumHost>(app: &H, p: &ForumPost) -> bool {
    if p.archived {
        return false;
    }
    match app.backend().last_read(p.thread) {
        Some(r) => p.last_message.is_some_and(|l| l.0 > r.0),
        None => open_forum(app).and_then(|f| app.backend().last_read(f)).is_some_and(|r| p.thread.0 > r.0),
    }
}


pub fn card_reaction<H: ForumHost>(r: &Reaction, count: bool, thread: Id, msg: Option<Id>, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let rc = r.clone();
    div()
        .id(if count { "card-reaction" } else { "card-default-reaction" })
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || if count { phoenix_ui_kit::a11y::reaction(&r.emoji, r.count, r.me) } else { phoenix_i18n::t!("msg.add_reaction") }))
        .group("card-reaction")
        .flex_none()
        .mr(z(4.))
        .rounded(z(8.))
        .border_1()
        .cursor_pointer()
        .when(r.me, |d| d.bg(c(tok(idx::REACTION_BACKGROUND_REACTED_DEFAULT))).border_color(c(tok(idx::REACTION_BORDER_REACTED_DEFAULT))))
        .when(!r.me, |d| {
            d.bg(c(tok(idx::REACTION_BACKGROUND_DEFAULT)))
                .border_color(gpui::transparent_black())
                .hover(|s| s.bg(c(tok(idx::REACTION_BACKGROUND_HOVER))).border_color(c(tok(idx::REACTION_BORDER_HOVER))))
        })
        .active(|s| s.bg(c(tok(idx::REACTION_BACKGROUND_ACTIVE))).border_color(c(tok(idx::REACTION_BORDER_ACTIVE))))
        .on_click(cx.listener(move |a, _: &gpui::ClickEvent, _, cx| {
            cx.stop_propagation();
            if let Some(m) = msg {
                a.toggle_reaction(thread, m, &rc, cx);
            }
        }))
        .child(
            div()
                .py(z(1.))
                .px(z(6.))
                .flex()
                .items_center()
                .child(div().my(z(2.)).child(phoenix_media::emoji::emoji_element(&r.emoji, 20.)))
                .when(count, |d| {
                    d.child(
                        div()
                            .ml(z(6.))
                            .text_size(z(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(tok(if r.me { idx::REACTION_TEXT_REACTED_DEFAULT } else { idx::TEXT_SUBTLE })))
                            .group_hover("card-reaction", |s| s.text_color(c(tok(idx::REACTION_TEXT_HOVER))))
                            .child(r.count.to_string()),
                    )
                }),
        )
}

fn card_label<H: ForumHost>(app: &H, p: &ForumPost) -> SharedString {
    let author = p.first_message.as_ref().map(|m| m.author).or(p.owner).and_then(|u| app.user(u));
    let author = author.map(|u| u.display_name.clone()).unwrap_or_else(|| phoenix_i18n::t!("forum.deleted_user"));
    format!("{}, {author}", p.title).into()
}

pub fn post_card<H: ForumHost>(app: &H, p: &ForumPost, tags: &[ForumTag], now: i64, cx: &mut Context<H>) -> AnyElement {
    let first = p.first_message.as_ref();
    let author_id = first.map(|m| m.author).or(p.owner);
    let author = author_id.and_then(|u| app.user(u));
    let guild = app.channel(p.thread).and_then(|ch| ch.guild).or(app.selected_guild());
    let (author_color, author_gradient) = author_id.map_or((None, None), |u| app.author_style_in(guild, u));
    let preview: SharedString =
        first.map(|m| app.reply_preview(&preview_text(&m.content).into())).unwrap_or_default();
    let thumb = first.and_then(|m| m.attachments.iter().find(|a| a.kind == AttachmentKind::Image)).map(|a| a.url.clone());
    let reaction = first.and_then(|m| m.reactions.iter().max_by_key(|r| r.count)).cloned();
    let first_id = first.map(|m| m.id);
    let default_reaction = first
        .filter(|m| m.reactions.is_empty())
        .and_then(|_| app.channel(p.thread).and_then(|t| t.parent).or_else(|| open_forum(app)))
        .and_then(|f| app.backend().forum_settings(f))
        .and_then(|s| s.reaction)
        .map(|(id, name)| Reaction { emoji: default_emoji_token(id, &name).into(), count: 0, me: false, emoji_id: id, ..Default::default() });
    let r = ThreadRef { id: p.thread, name: p.title.clone().into(), message_count: p.message_count };
    let unread = is_unread(app, p);
    let new_count = app.unread_label(p.thread.0, p.message_count, unread);
    let title_color = if unread { c(Palette::TEXT_HEADER) } else { c(Palette::TEXT_MUTED) };
    let preview_color = if unread { c(Palette::TEXT_NORMAL) } else { c(Palette::TEXT_MUTED) };
    let post_tags: Vec<&ForumTag> = p.tags.iter().filter_map(|t| tags.iter().find(|x| x.id == *t)).collect();
    div().pb(z(16.)).child(
        div()
            .id(("forum-post", p.thread.0))
            .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || card_label(app, p)))
            .node("listitem", || format!("forum-post-{}", p.thread.0))
            .py(z(12.))
            .px(z(10.))
            .rounded(z(12.))
            .bg(c(Palette::BG_BASE_LOW))
            .border_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .cursor_pointer()
            .hover(|s| {
                s.bg(c(tok(idx::BACKGROUND_SURFACE_HIGH))).border_color(c(tok(idx::BORDER_STRONG))).shadow(phoenix_ui_kit::shadow::low_shadow())
            })
            .active(|s| {
                s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                    .border_color(c(tok(idx::BORDER_STRONG)))
                    .shadow(phoenix_ui_kit::shadow::popout_shadow())
            })
            .flex()
            .items_start()
            .on_click(cx.listener(move |a, _, w, cx| a.open_thread(r.clone(), w, cx)))
            .when_some(open_forum(app), |d, forum| {
                let post = p.clone();
                d.on_mouse_down(gpui::MouseButton::Right, move |ev, w, _| open_post(post.clone(), forum, ev.position, w))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .when(p.pinned || !post_tags.is_empty(), |d| {
                        d.child(
                            div()
                                .h(z(24.))
                                .mb(z(8.))
                                .flex()
                                .items_center()
                                .gap(z(8.))
                                .overflow_hidden()
                                .when(p.pinned, |d| {
                                    d.child(
                                        div()
                                            .size(z(22.))
                                            .flex_none()
                                            .rounded_full()
                                            .bg(c(Palette::BLURPLE))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(icon(Icon::Pin, 14., gpui::white())),
                                    )
                                })
                                .children(post_tags.iter().map(|t| card_tag(t))),
                        )
                    })
                    .child(
                        div()
                            .pb(z(6.))
                            .text_size(z(20.))
                            .line_height(z(24.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(title_color)
                            .line_clamp(2)
                            .text_ellipsis()
                            .child(SharedString::from(p.title.clone())),
                    )
                    .child(
                        div()
                            .flex()
                            .h(z(18.))
                            .text_size(z(14.))
                            .line_height(z(18.))
                            .min_w_0()
                            .overflow_hidden()
                            .child({
                                let author_name: SharedString = author.map(|u| u.display_name.clone()).unwrap_or_else(|| phoenix_i18n::t!("forum.deleted_user"));
                                phoenix_text::fonts::styled_name(
                                    div().flex_none().font_weight(FontWeight::SEMIBOLD).text_color(author_color.map(c).unwrap_or(c(Palette::TEXT_HEADER))),
                                    author,
                                    false,
                                )
                                .child(app.role_name(author_name, author, 14., guild.is_some(), author_gradient))
                            })
                            .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).text_color(c(Palette::TEXT_NORMAL)).child(":"))
                            .child(
                                div()
                                    .ml(z(4.))
                                    .min_w_0()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_color(preview_color)
                                    .child(preview),
                            ),
                    )
                    .child(
                        div()
                            .mt(z(8.))
                            .h(z(20.))
                            .flex()
                            .items_center()
                            .gap(z(8.))
                            .text_size(z(14.))
                            .line_height(z(18.))
                            .text_color(c(Palette::TEXT_NORMAL))
                            .when_some(default_reaction, |d, re| d.child(card_reaction(&re, false, p.thread, first_id, cx)))
                            .when_some(reaction, |d, re| d.child(card_reaction(&re, true, p.thread, first_id, cx)))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(z(4.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(gpui::svg().path(phoenix_theme::icons::path("chat")).size(z(14.)).flex_none().text_color(c(Palette::TEXT_NORMAL)))
                                    .child(p.message_count.to_string())
                                    .when_some(new_count, |d, n| d.child(new_messages(n))),
                            )
                            .child(div().text_color(c(tok(idx::BORDER_SUBTLE))).child("\u{2022}"))
                            .child(footer_time(now, p)),
                    ),
            )
            .when_some(thumb, |d, u| d.child(img(u).ml(z(12.)).size(z(72.)).flex_none().rounded(z(8.)).object_fit(gpui::ObjectFit::Cover))),
    )
    .into_any_element()
}


pub fn grid_card<H: ForumHost>(app: &H, p: &ForumPost, tags: &[ForumTag], now: i64, width: f32, media: bool, cx: &mut Context<H>) -> AnyElement {
    let first = p.first_message.as_ref();
    let author_id = first.map(|m| m.author).or(p.owner);
    let author = author_id.and_then(|u| app.user(u));
    let guild = app.channel(p.thread).and_then(|ch| ch.guild).or(app.selected_guild());
    let (author_color, author_gradient) = author_id.map_or((None, None), |u| app.author_style_in(guild, u));
    let media_atts: Vec<&Attachment> =
        first.map(|m| m.attachments.iter().filter(|a| matches!(a.kind, AttachmentKind::Image | AttachmentKind::Video)).collect()).unwrap_or_default();
    let (mw, mh) = grid_media_size(width, if media { SIXTEEN_BY_NINE } else { THREE_BY_TWO });
    let images: Vec<SharedString> = media_atts
        .iter()
        .map(|a| if a.kind == AttachmentKind::Video { phoenix_media::video_poster(&a.url, phoenix_media::device_px(mw), phoenix_media::device_px(mh)) } else { a.url.clone() })
        .collect();
    let badges = MediaBadges { video: media_atts.iter().any(|a| a.kind == AttachmentKind::Video), gif: media_atts.iter().any(|a| is_gif(a)) };
    let media_total = first.map_or(0, |m| m.attachments.iter().filter(|a| matches!(a.kind, AttachmentKind::Image | AttachmentKind::Video)).count());
    let reaction = first.and_then(|m| m.reactions.iter().max_by_key(|r| r.count)).cloned();
    let first_id = first.map(|m| m.id);
    let default_reaction = first
        .filter(|m| m.reactions.is_empty())
        .and_then(|_| app.channel(p.thread).and_then(|t| t.parent).or_else(|| open_forum(app)))
        .and_then(|f| app.backend().forum_settings(f))
        .and_then(|s| s.reaction)
        .map(|(id, name)| Reaction { emoji: default_emoji_token(id, &name).into(), count: 0, me: false, emoji_id: id, ..Default::default() });
    let r = ThreadRef { id: p.thread, name: p.title.clone().into(), message_count: p.message_count };
    let unread = is_unread(app, p);
    let new_count = app.unread_label(p.thread.0, p.message_count, unread);
    let post_tags: Vec<&ForumTag> = p.tags.iter().filter_map(|t| tags.iter().find(|x| x.id == *t)).collect();
    let has_tags = p.pinned || !post_tags.is_empty();
    let tag_row = {
        let shadow = phoenix_ui_kit::shadow::low_shadow();
        div()
            .flex()
            .items_center()
            .gap(z(4.))
            .when(p.pinned, |d| {
                d.child(
                    div()
                        .size(z(24.))
                        .flex_none()
                        .rounded_full()
                        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
                        .shadow(shadow.clone())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(Icon::Pin, 14., c(tok(idx::TEXT_DEFAULT)))),
                )
            })
            .children(post_tags.iter().take(3).map(|t| card_tag(t).bg(c(tok(idx::BACKGROUND_SURFACE_HIGH))).shadow(shadow.clone())))
            .when(post_tags.len() > 3, |d| {
                d.child(
                    card_tag(&ForumTag { id: Id(0), name: format!("+{}", post_tags.len() - 3).into(), emoji: None, moderated: false })
                        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
                        .shadow(shadow.clone()),
                )
            })
    };
    let body = if !images.is_empty() {
        div()
            .relative()
            .child(media_mosaic(&images[..images.len().min(4)], media_total, mw, mh, media, badges))
            .when(has_tags, |d| d.child(div().absolute().bottom(z(-2.)).left(z(18.)).child(tag_row)))
    } else {
        let preview: SharedString =
            first.map(|m| app.reply_preview(&preview_text(&m.content).into())).unwrap_or_default();
        div().relative().child(
            div()
                .relative()
                .mx(z(12.))
                .w(z(mw))
                .h(z(mh))
                .pt(z(12.))
                .px(z(12.))
                .rounded(z(8.))
                .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
                .border_1()
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .overflow_hidden()
                .child(
                    div()
                        .overflow_hidden()
                        .text_size(z(16.))
                        .line_height(z(22.))
                        .text_color(c(tok(if unread { idx::TEXT_STRONG } else { idx::TEXT_MUTED })))
                        .child(preview),
                )
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(gpui::relative(if has_tags { 0.5 } else { 0.1 }))
                        .px(z(12.))
                        .pb(z(8.))
                        .flex()
                        .items_end()
                        .bg(gpui::linear_gradient(
                            0.,
                            gpui::linear_color_stop(c(tok(idx::BACKGROUND_BASE_LOW)), 0.2),
                            gpui::linear_color_stop(c(tok(idx::BACKGROUND_BASE_LOW)).opacity(0.), 1.),
                        ))
                        .when(has_tags, |d| d.child(tag_row)),
                ),
        )
    };
    let author_name: SharedString = author.map(|u| u.display_name.clone()).unwrap_or_else(|| phoenix_i18n::t!("forum.deleted_user"));
    div()
        .id(("forum-grid-post", p.thread.0))
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || card_label(app, p)))
        .node("listitem", || format!("forum-post-{}", p.thread.0))
        .w(z(width))
        .h(z(mh + 120.))
        .flex_none()
        .flex()
        .flex_col()
        .justify_center()
        .pb(z(16.))
        .overflow_hidden()
        .rounded(z(12.))
        .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
        .border_1()
        .border_color(c(tok(idx::BORDER_MUTED)))
        .cursor_pointer()
        .hover(|s| {
            s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER)))
                .border_color(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER)))
                .shadow(phoenix_ui_kit::shadow::popout_shadow())
        })
        .active(|s| {
            s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                .border_color(c(tok(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                .shadow(phoenix_ui_kit::shadow::popout_shadow())
        })
        .on_click(cx.listener(move |a, _, w, cx| a.open_thread(r.clone(), w, cx)))
        .when_some(open_forum(app), |d, forum| {
            let post = p.clone();
            d.on_mouse_down(gpui::MouseButton::Right, move |ev, w, _| open_post(post.clone(), forum, ev.position, w))
        })
        .child(
            div()
                .mt(z(12.))
                .mx(z(12.))
                .mb(z(10.))
                .flex()
                .flex_col()
                .child(
                    div().pt(z(12.)).flex().justify_between().child(
                        div()
                            .flex()
                            .gap(z(8.))
                            .min_w_0()
                            .child(
                                phoenix_text::fonts::styled_name(
                                    div()
                                        .flex_none()
                                        .text_size(z(14.))
                                        .line_height(z(18.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(author_color.map(c).unwrap_or(c(tok(idx::TEXT_STRONG)))),
                                    author,
                                    false,
                                )
                                .child(app.role_name(author_name, author, 14., guild.is_some(), author_gradient)),
                            )
                            .child(
                                div()
                                    .pt(z(1.))
                                    .text_size(z(12.))
                                    .line_height(z(18.))
                                    .text_color(c(tok(idx::TEXT_DEFAULT)))
                                    .child(ago(now, snowflake_time(p.thread))),
                            ),
                    ),
                )
                .child(
                    div()
                        .mt(z(4.))
                        .w(z(width - 24.))
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(tok(if unread { idx::TEXT_STRONG } else { idx::TEXT_MUTED })))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(SharedString::from(p.title.clone())),
                ),
        )
        .child(body)
        .child(
            div().w_full().p(z(12.)).flex().justify_between().child(
                div()
                    .h(z(24.))
                    .flex()
                    .items_center()
                    .gap(z(4.))
                    .text_size(z(14.))
                    .line_height(z(18.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(tok(idx::TEXT_DEFAULT)))
                    .child(gpui::svg().path(phoenix_theme::icons::path("chat")).size(z(16.)).flex_none().text_color(c(tok(idx::TEXT_DEFAULT))))
                    .child(p.message_count.to_string())
                    .when_some(new_count, |d, n| d.child(new_messages(n))),
            )
            .child(
                div()
                    .h(z(24.))
                    .flex()
                    .items_center()
                    .when_some(default_reaction, |d, re| d.child(card_reaction(&re, false, p.thread, first_id, cx)))
                    .when_some(reaction, |d, re| d.child(card_reaction(&re, true, p.thread, first_id, cx))),
            ),
        )
        .into_any_element()
}

