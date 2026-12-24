use phoenix_ui_kit::a11y::A11yExt as _;
use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, StyledText, Window, div, prelude::*};
use phoenix_model::{AttachmentKind, Id, Message, MessageKind, User};
use phoenix_text::markdown::{Block, Inline, Span, Style};
use phoenix_text::richtext::RichText;
use phoenix_text::runs::slice_runs;
use phoenix_text::simple_embed::hides_simple_embed_content;
use phoenix_theme::{AppTheme, generated::idx, tok, z};

use crate::call_toasts::*;

pub trait ToastHost: phoenix_backend::state::Slices + 'static {
    fn toast_blocked(&self, user: Id) -> bool;
    fn toast_ignored(&self, user: Id) -> bool;
    fn toast_user(&self, user: Id) -> Option<&User>;
    fn toast_stored(&self, channel: Id, id: Id) -> Option<Message>;
    fn toast_parse(&self, text: &str) -> Vec<Block>;
    fn toast_jump(&mut self, channel: Id, id: Id, cx: &mut Context<Self>)
    where
        Self: Sized;
}

fn d(i: usize) -> gpui::Hsla {
    phoenix_theme::c_for(tok(i), AppTheme::Dark)
}

pub fn on_message<H: ToastHost>(app: &H, m: &Message, cx: &mut Context<H>) {
    if !accepts(m, app.vc().voice_channel) {
        return;
    }
    push(m.channel, m.id, Instant::now());
    add_message(m.clone());
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(LINGER + Duration::from_millis(50)).await;
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

pub fn joined_inline(blocks: &[Block]) -> Inline {
    let mut out = Inline::default();
    for b in blocks {
        let piece = match b {
            Block::Code { code, .. } => Inline {
                text: code.clone(),
                spans: vec![Span { range: 0..code.len(), style: Style::CODE, link: None, mention: None, spoiler: None }],
                channel_icons: Vec::new(),
            },
            other => other.inline().cloned().unwrap_or_default(),
        };
        if piece.text.is_empty() {
            continue;
        }
        if !out.text.is_empty() {
            let at = out.text.len();
            out.text.push(' ');
            out.spans.push(Span { range: at..at + 1, style: Style::PLAIN, link: None, mention: None, spoiler: None });
        }
        let off = out.text.len();
        out.channel_icons.extend(piece.channel_icons.iter().map(|(at, n)| (at + off, *n)));
        out.text.push_str(&piece.text.replace(['\n', '\r'], " "));
        out.spans.extend(piece.spans.into_iter().map(|mut sp| {
            sp.range = sp.range.start + off..sp.range.end + off;
            sp
        }));
    }
    out
}

fn mentioned<H: ToastHost>(app: &H, m: &Message) -> bool {
    let me = app.my_id().0;
    m.mention_everyone || m.content.contains(&format!("<@{me}>")) || m.content.contains(&format!("<@!{me}>"))
}

fn line(rt: &RichText) -> gpui::Div {
    let emoji = 22.;
    let mut row = div().flex().items_center().min_w_0().overflow_hidden().whitespace_nowrap();
    let mut last = 0;
    let seg = |r: std::ops::Range<usize>| StyledText::new(SharedString::from(rt.text[r.clone()].to_owned())).with_runs(slice_runs(&rt.runs, r));
    for (r, token) in &rt.emoji {
        if last < r.start {
            row = row.child(div().flex_none().child(seg(last..r.start)));
        }
        row = row.child(div().flex_none().mx(z(1.)).size(z(emoji)).overflow_hidden().child(phoenix_media::emoji::emoji_element(token, emoji * phoenix_theme::zoom())));
        last = r.end;
    }
    if last < rt.text.len() {
        row = row.child(div().min_w_0().text_ellipsis().child(seg(last..rt.text.len())));
    }
    row
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trailing {
    Image,
    Sticker,
    Command,
    Voice,
}

const FLAG_COMPONENTS_V2: u64 = 1 << 15;

pub fn placeholder(m: &Message, blocked: bool, ignored: bool) -> (Option<&'static str>, Option<Trailing>) {
    let empty = m.content.trim().is_empty() || hides_simple_embed_content(&m.content, &m.embeds);
    let has_sticker = !stickers(m).is_empty() || m.attachments.iter().any(|a| matches!(a.kind, AttachmentKind::Sticker(_)));
    let command = m.interaction.is_some();
    let voice = m.flags & phoenix_voice::audio::voice_message::FLAG_IS_VOICE_MESSAGE != 0;
    let poll_result = matches!(m.kind, MessageKind::PollResult(_));
    let mut trailing = None;
    let key = if blocked {
        Some("call_toast.blocked")
    } else if ignored {
        Some("call_toast.ignored")
    } else if m.kind == MessageKind::Pin {
        Some("call_toast.pinned")
    } else if empty && !poll_result {
        Some(if has_sticker {
            "chat.reply_click_to_see_sticker"
        } else if command {
            "chat.reply_click_to_see_command"
        } else if voice {
            "chat.reply_click_to_see_voice"
        } else if m.flags & FLAG_COMPONENTS_V2 != 0 {
            "chat.reply_click_to_see_message"
        } else {
            trailing = Some(Trailing::Image);
            "chat.reply_click_to_see"
        })
    } else {
        None
    };
    if has_sticker {
        trailing = Some(Trailing::Sticker);
    } else if command {
        trailing = Some(Trailing::Command);
    } else if voice {
        trailing = Some(Trailing::Voice);
    } else if (!m.attachments.is_empty() || !m.embeds.is_empty()) && !poll_result {
        trailing = Some(Trailing::Image);
    }
    (key, trailing)
}

pub fn trailing_icon(t: Trailing) -> AnyElement {
    trailing_icon_with(t, d(idx::TEXT_DEFAULT))
}

pub fn themed_trailing_icon(t: Trailing) -> AnyElement {
    trailing_icon_with(t, phoenix_theme::c(tok(idx::TEXT_DEFAULT)))
}

fn trailing_icon_with(t: Trailing, color: gpui::Hsla) -> AnyElement {
    let size = 20. * phoenix_theme::zoom();
    let (path, w) = match t {
        Trailing::Image => (phoenix_ui_kit::icon::Icon::Image.path(), size),
        Trailing::Sticker => (phoenix_theme::icons::path("chat/sticker-small"), size),
        Trailing::Command => (phoenix_theme::icons::path("chat/slash-box"), size),
        Trailing::Voice => (phoenix_ui_kit::icon::Icon::Mic.path(), size * 19. / 24.),
    };
    div().flex_none().ml(z(4.)).child(gpui::svg().path(path).w(gpui::px(w)).h(gpui::px(size)).text_color(color)).into_any_element()
}

fn body<H: ToastHost>(app: &H, m: &Message) -> AnyElement {
    let (key, trailing) = placeholder(m, app.toast_blocked(m.author), app.toast_ignored(m.author));
    let has_stickers = !stickers(m).is_empty();
    let main = match key {
        Some(k) if !has_stickers => div().min_w_0().truncate().child(phoenix_i18n::t(k, &[])).into_any_element(),
        Some(_) => sticker_row(m),
        None => content(app, m),
    };
    let size = 20. * phoenix_theme::zoom();
    div()
        .flex()
        .items_center()
        .min_w_0()
        .when(m.forward.is_some() && !has_stickers, |r| {
            r.child(div().flex_none().mr(z(4.)).child(gpui::svg().path(phoenix_theme::icons::path("chat/forwarded")).size(gpui::px(size)).text_color(d(idx::TEXT_DEFAULT))))
        })
        .child(main)
        .when_some(trailing.filter(|_| !has_stickers), |r, tr| r.child(trailing_icon(tr)))
        .into_any_element()
}

fn sticker_row(m: &Message) -> AnyElement {
    div()
        .flex()
        .gap(z(4.))
        .children(stickers(m).into_iter().map(|a| {
            let im = match a.kind {
                AttachmentKind::Sticker(phoenix_model::StickerFormat::Lottie) => phoenix_media::lottie::image(a.url.clone(), 128, true),
                _ => gpui::img(a.url.clone()),
            };
            im.size(z(128.)).object_fit(gpui::ObjectFit::Contain).into_any_element()
        }))
        .into_any_element()
}

fn content<H: ToastHost>(app: &H, m: &Message) -> AnyElement {
    let text = m.content.as_ref();
    if text.is_empty() {
        return if stickers(m).is_empty() { div().into_any_element() } else { sticker_row(m) };
    }
    let blocks = app.toast_parse(text);
    let rt = phoenix_text::richtext::rich_inline(&joined_inline(&blocks), &|_| false, d(idx::TEXT_DEFAULT));
    line(&rt).into_any_element()
}

fn toast<H: ToastHost>(app: &H, m: &Message, opacity: f32, cx: &mut Context<H>) -> AnyElement {
    let shadow = vec![gpui::BoxShadow { color: d(idx::OPACITY_BLACK_20), offset: gpui::point(z(0.), z(2.)), blur_radius: z(10.), spread_radius: z(0.), inset: false }];
    let group: SharedString = format!("call-toast-{}", m.id.0).into();
    let (channel, id) = (m.channel, m.id);
    div()
        .id(("call-toast", m.id.0))
        .w_full()
        .flex()
        .justify_end()
        .opacity(opacity)
        .child(
            div()
                .group(group.clone())
                .max_w_full()
                .flex()
                .flex_row()
                .overflow_hidden()
                .cursor_pointer()
                .child(
                    div()
                        .relative()
                        .min_w_0()
                        .min_h(z(32.))
                        .px(z(12.))
                        .py(z(4.))
                        .rounded(z(16.))
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .bg(d(idx::BACKGROUND_BASE_LOWEST))
                        .group_hover(group, |s| s.bg(d(idx::BACKGROUND_BASE_LOWER)))
                        .shadow(shadow.clone())
                        .text_size(z(16.))
                        .line_height(z(22.))
                        .text_color(d(idx::TEXT_DEFAULT))
                        .when(mentioned(app, m), |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .rounded(z(16.))
                                    .bg(d(idx::YELLOW_300).opacity(0.15))
                                    .border(z(2.))
                                    .border_color(d(idx::YELLOW_300).opacity(0.3)),
                            )
                        })
                        .child(body(app, m)),
                )
                .child(div().flex_none().ml(z(8.)).size(z(32.)).rounded_full().shadow(shadow).child(phoenix_ui_kit::avatar::avatar(app.toast_user(m.author), 32. * phoenix_theme::zoom()))),
        )
        .occlude()
        .a11y_button(|| phoenix_i18n::t!("a11y.open_message"))
        .on_click(cx.listener(move |a, _, _, cx| {
            crate::call::set_chat_open(channel, true);
            a.toast_jump(channel, id, cx);
        }))
        .into_any_element()
}

pub fn render<H: ToastHost>(app: &H, channel: Id, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    if crate::call::chat_open(channel) || !crate::call_menus::chat_toasts(channel) {
        return None;
    }
    let now = Instant::now();
    let ids = shown(channel, now);
    let Snapshot { msgs: kept, born, leaving, fading } = snapshot();
    let list: Vec<Message> = ids.iter().filter_map(|id| app.toast_stored(channel, *id).or_else(|| kept.iter().find(|m| m.id == *id).cloned())).collect();
    let fading_all = fading.filter(|_| list.is_empty());
    if list.is_empty() && leaving.is_empty() && fading_all.is_none() {
        return None;
    }
    let mut animating = false;
    let mut shift = 0.;
    let mut out_items = Vec::new();
    for (m, at) in &leaving {
        let s = spring(now.duration_since(*at));
        animating |= s < 1.;
        let h = est_height(m) + 8.;
        out_items.push((m.clone(), -h * s + shift, 1. - s));
        shift += h * (1. - s);
    }
    let fade_out = fading_all.as_ref().map(|(_, at)| 1. - spring(now.duration_since(*at)));
    let shown_list = match &fading_all {
        Some((msgs, _)) => msgs.clone(),
        None => list,
    };
    let opacity_of = |m: &Message| -> f32 {
        if let Some(o) = fade_out {
            return o;
        }
        born.iter().find(|(i, _)| *i == m.id).map_or(1., |(_, at)| spring(now.duration_since(*at)))
    };
    let items: Vec<(Message, f32)> = shown_list.iter().map(|m| (m.clone(), opacity_of(m))).collect();
    animating |= fade_out.is_some_and(|o| o > 0.) || items.iter().any(|(_, o)| *o < 1.);
    if animating {
        window.request_animation_frame();
    }
    Some(
        div()
            .id("call-chat-toasts")
            .absolute()
            .top(z(48.))
            .right(z(12.))
            .w(z(304.))
            .h(gpui::relative(0.5))
            .overflow_hidden()
            .on_hover(|on, _, _| set_frozen(*on))
            .child(
                div()
                    .relative()
                    .top(z(shift))
                    .flex()
                    .flex_col()
                    .gap(z(8.))
                    .children(items.iter().map(|(m, o)| toast(app, m, *o, cx))),
            )
            .children(out_items.iter().map(|(m, y, o)| div().absolute().left_0().right_0().top(z(*y)).child(toast(app, m, *o, cx))))
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_placeholders_follow_the_client_order() {
        use phoenix_model::{Attachment, Embed, EmbedMedia, MessageKind};
        let gif = Attachment { filename: "caption.gif".into(), is_image: true, ..Default::default() };
        let only_file = Message { attachments: vec![gif.clone()], ..Default::default() };
        assert_eq!(placeholder(&only_file, false, false), (Some("chat.reply_click_to_see"), Some(Trailing::Image)));
        let media = Some(EmbedMedia { url: "https://media.tenor.com/a.mp4".into(), width: 1, height: 1 });
        let tenor = Message {
            content: "https://tenor.com/view/cat-gif-123".into(),
            embeds: vec![Embed { kind: Some("gifv".into()), url: Some("https://tenor.com/view/cat-gif-123".into()), video: media.clone(), ..Default::default() }],
            ..Default::default()
        };
        assert_eq!(placeholder(&tenor, false, false), (Some("chat.reply_click_to_see"), Some(Trailing::Image)));
        let rich = Message { embeds: vec![Embed { title: Some("Title".into()), ..Default::default() }], ..Default::default() };
        assert_eq!(placeholder(&rich, false, false), (Some("chat.reply_click_to_see"), Some(Trailing::Image)));
        let text_and_file = Message { content: "hello".into(), attachments: vec![gif], ..Default::default() };
        assert_eq!(placeholder(&text_and_file, false, false), (None, Some(Trailing::Image)));
        let sticker = Message { attachments: vec![Attachment { kind: AttachmentKind::Sticker(Default::default()), ..Default::default() }], ..Default::default() };
        assert_eq!(placeholder(&sticker, false, false), (Some("chat.reply_click_to_see_sticker"), Some(Trailing::Sticker)));
        let voice = Message { flags: phoenix_voice::audio::voice_message::FLAG_IS_VOICE_MESSAGE, ..Default::default() };
        assert_eq!(placeholder(&voice, false, false), (Some("chat.reply_click_to_see_voice"), Some(Trailing::Voice)));
        let pin = Message { kind: MessageKind::Pin, ..Default::default() };
        assert_eq!(placeholder(&pin, false, false).0, Some("call_toast.pinned"));
        assert_eq!(placeholder(&text_and_file, true, false).0, Some("call_toast.blocked"));
        assert_eq!(placeholder(&text_and_file, false, true).0, Some("call_toast.ignored"));
        assert_eq!(placeholder(&Message { content: "hi".into(), ..Default::default() }, false, false), (None, None));
    }

    #[test]
    fn preview_joins_blocks_on_one_line_with_their_styles() {
        let blocks = phoenix_text::markdown::parse("# Titre\n_italique_ et **gras**\n```\ncode\n```", &phoenix_text::markdown::NoResolve);
        let i = joined_inline(&blocks);
        assert_eq!(i.text, "Titre italique et gras code");
        let covered: usize = i.spans.iter().map(|s| s.range.len()).sum();
        assert_eq!(covered, i.text.len());
        let italic = i.spans.iter().find(|s| s.style.has(Style::ITALIC)).unwrap();
        assert_eq!(&i.text[italic.range.clone()], "italique");
        assert!(i.spans.iter().any(|s| s.style.has(Style::CODE) && &i.text[s.range.clone()] == "code"));
    }

    #[test]
    fn attachment_only_previews_use_the_client_placeholder() {
        use phoenix_model::{Attachment, AttachmentKind, MessageKind};
        let file = Attachment { filename: "a.png".into(), kind: AttachmentKind::Image, ..Default::default() };
        let m = Message { attachments: vec![file.clone()], ..Default::default() };
        assert_eq!(placeholder(&m, false, false), (Some("chat.reply_click_to_see"), Some(Trailing::Image)));
        let text = Message { content: "salut".into(), ..m.clone() };
        assert_eq!(placeholder(&text, false, false), (None, Some(Trailing::Image)));
        assert_eq!(placeholder(&text, true, false).0, Some("call_toast.blocked"));
        assert_eq!(placeholder(&text, false, true).0, Some("call_toast.ignored"));
        assert_eq!(placeholder(&Message { kind: MessageKind::Pin, ..Default::default() }, false, false), (Some("call_toast.pinned"), None));
        let voice = Message { flags: phoenix_voice::audio::voice_message::FLAG_IS_VOICE_MESSAGE, attachments: vec![file], ..Default::default() };
        assert_eq!(placeholder(&voice, false, false), (Some("chat.reply_click_to_see_voice"), Some(Trailing::Voice)));
        let v2 = Message { flags: FLAG_COMPONENTS_V2, ..Default::default() };
        assert_eq!(placeholder(&v2, false, false), (Some("chat.reply_click_to_see_message"), None));
        assert_eq!(placeholder(&Message { content: "x".into(), ..Default::default() }, false, false), (None, None));
    }

    #[test]
    fn only_messages_of_the_call_channel() {
        let m = Message { channel: Id(5), ..Default::default() };
        assert!(accepts(&m, Some(Id(5))));
        assert!(!accepts(&m, Some(Id(6))));
        assert!(!accepts(&Message { type_id: 27, ..m.clone() }, Some(Id(5))));
    }
}
