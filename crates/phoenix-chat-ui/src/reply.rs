use std::ops::Range;

use gpui::{AnyElement, App, ClickEvent, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, prelude::*};
use phoenix_text::richtext::{PreviewKind, PreviewSpan};
use phoenix_theme::{Palette, c, ca, fz, generated::idx, tok, z};
use phoenix_ui_kit::tag::Tag as _;

use crate::tk;

type Callback = Box<dyn Fn(&mut Window, &mut App)>;

#[derive(Debug, PartialEq, Eq)]
enum PreviewPart {
    Text(Range<usize>),
    Emoji { range: Range<usize>, in_mention: bool },
}

fn preview_parts(text: &str, spans: &[PreviewSpan]) -> Vec<PreviewPart> {
    let tokens = phoenix_text::richtext::emoji_ranges(text);
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut parts = Vec::new();
    let mut at = 0;
    for (r, _) in tokens {
        if r.start > at {
            parts.push(PreviewPart::Text(at..r.start));
        }
        let in_mention = spans.iter().any(|m| m.kind == PreviewKind::Mention && m.range.start <= r.start && r.end <= m.range.end);
        parts.push(PreviewPart::Emoji { range: r.clone(), in_mention });
        at = r.end;
    }
    if at < text.len() {
        parts.push(PreviewPart::Text(at..text.len()));
    }
    parts
}

fn span_highlight(kind: PreviewKind) -> gpui::HighlightStyle {
    match kind {
        PreviewKind::Mention => gpui::HighlightStyle { color: Some(c(Palette::MENTION_FG)), background_color: Some(ca(Palette::MENTION_BG)), font_weight: Some(FontWeight::MEDIUM), ..Default::default() },
        PreviewKind::Link => gpui::HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() },
    }
}

fn segment_highlights(spans: &[PreviewSpan], a: usize, b: usize) -> Vec<(Range<usize>, PreviewKind)> {
    spans.iter().filter(|s| s.range.start < b && s.range.end > a).map(|s| (s.range.start.max(a) - a..s.range.end.min(b) - a, s.kind)).collect()
}

pub fn preview_text(d: gpui::Stateful<gpui::Div>, text: SharedString, mentions: &[PreviewSpan]) -> gpui::Stateful<gpui::Div> {
    let seg = |a: usize, b: usize| -> AnyElement {
        let hl: Vec<_> = segment_highlights(mentions, a, b).into_iter().map(|(r, k)| (r, span_highlight(k))).collect();
        let t = if a == 0 && b == text.len() { text.clone() } else { SharedString::from(text[a..b].to_string()) };
        if hl.is_empty() { t.into_any_element() } else { gpui::StyledText::new(t).with_highlights(hl).into_any_element() }
    };
    let parts = preview_parts(&text, mentions);
    if parts.is_empty() {
        return d.child(seg(0, text.len()));
    }
    let mut row = d.flex().items_center();
    for part in parts {
        match part {
            PreviewPart::Text(r) => {
                row = row.child(div().flex_none().child(seg(r.start, r.end)));
            }
            PreviewPart::Emoji { range, in_mention } => {
                row = row.child(
                    div()
                        .flex_none()
                        .size(z(18.))
                        .when(in_mention, |e| e.bg(ca(Palette::MENTION_BG)))
                        .child(phoenix_media::emoji::emoji_element(&text[range], 18. * phoenix_theme::zoom())),
                );
            }
        }
    }
    row
}

#[derive(IntoElement)]
pub struct ReplyLine {
    pub msg: u64,
    pub compact: bool,
    pub avatar: Option<AnyElement>,
    pub bot_tag: Option<AnyElement>,
    pub author: AnyElement,
    pub server_tag: Option<AnyElement>,
    pub text: SharedString,
    pub spoken: Option<SharedString>,
    pub mentions: Vec<PreviewSpan>,
    pub italic: bool,
    pub trailing: Option<AnyElement>,
    pub edited: Option<AnyElement>,
    pub on_jump: Callback,
}

impl RenderOnce for ReplyLine {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let compact = self.compact;
        let msg = self.msg;
        let on_jump = self.on_jump;
        div()
            .relative()
            .h(fz(if compact { 20. } else { 18. }))
            .when(!compact, |d| d.mb(z(4.)))
            .when(compact, |d| d.ml(z(-24.)).pl(z(10.)))
            .flex()
            .items_center()
            .gap(z(4.))
            .text_size(fz(14.))
            .line_height(fz(18.))
            .text_color(tk(idx::TEXT_DEFAULT))
            .node("reply", move || format!("message-reply-{msg}"))
            .child(
                div()
                    .absolute()
                    .left(z(if compact { -23. } else { -41. }))
                    .top(z(9.))
                    .w(z(if compact { 29. } else { 37. }))
                    .h(z(if compact { 11. } else { 13. }))
                    .border_l_2()
                    .border_t_2()
                    .rounded_tl(z(6.))
                    .border_color(tk(idx::SPINE_DEFAULT))
                    .hover(|s| s.border_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))),
            )
            .children(self.avatar)
            .children(self.bot_tag)
            .child(self.author)
            .children(self.server_tag)
            .child(preview_text(
                div()
                    .flex_initial()
                    .min_w_0()
                    .text_color(tk(idx::TEXT_DEFAULT))
                    .hover(|s| s.text_color(tk(idx::TEXT_STRONG)))
                    .id(("reply-jump", self.msg))
                    .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Link, || self.spoken.clone().unwrap_or_else(|| self.text.clone())))
                    .node("text", move || format!("message-reply-preview-{msg}"))
                    .cursor_pointer()
                    .on_click(move |_: &ClickEvent, w, cx| on_jump(w, cx))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .when(self.italic, |d| d.italic().pr(z(2.))),
                self.text,
                &self.mentions,
            ))
            .children(self.trailing)
            .children(self.edited)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_splits_unicode_and_custom_emoji_with_mentions() {
        assert!(preview_parts("plain reply", &[]).is_empty());

        let text = "no reply 😢 <:pepe:42> @User🔥";
        let mention_start = text.find("@User🔥").unwrap();
        let mention = PreviewSpan { range: mention_start..text.len(), kind: PreviewKind::Mention };
        let cry = text.find('😢').unwrap()..text.find('😢').unwrap() + '😢'.len_utf8();
        let custom = text.find("<:pepe:42>").unwrap()..text.find("<:pepe:42>").unwrap() + "<:pepe:42>".len();
        let fire = text.find('🔥').unwrap()..text.find('🔥').unwrap() + '🔥'.len_utf8();

        assert_eq!(
            preview_parts(text, std::slice::from_ref(&mention)),
            vec![
                PreviewPart::Text(0..cry.start),
                PreviewPart::Emoji { range: cry.clone(), in_mention: false },
                PreviewPart::Text(cry.end..custom.start),
                PreviewPart::Emoji { range: custom.clone(), in_mention: false },
                PreviewPart::Text(custom.end..fire.start),
                PreviewPart::Emoji { range: fire, in_mention: true },
            ]
        );
    }

    #[test]
    fn preview_links_get_link_color_and_never_mention_emoji() {
        let parsed = phoenix_text::markdown::parse("see https://github.com/RoxasYTB/project-phoenix/releases and [docs](https://example.com) 😢", &phoenix_text::markdown::NoResolve);
        let (text, spans) = phoenix_text::richtext::preview_with_mentions(&parsed);
        let url = text.find("https://github.com").unwrap();
        let label = text.find("docs").unwrap();
        let links: Vec<_> = spans.iter().filter(|s| s.kind == PreviewKind::Link).map(|s| &text[s.range.clone()]).collect();
        assert_eq!(links, vec!["https://github.com/RoxasYTB/project-phoenix/releases", "docs"]);
        assert_eq!(segment_highlights(&spans, url, text.len())[0], (0..links[0].len(), PreviewKind::Link));
        assert_eq!(segment_highlights(&spans, label, label + 4), vec![(0..4, PreviewKind::Link)]);
        assert_eq!(span_highlight(PreviewKind::Link).color, Some(c(tok(idx::TEXT_LINK))));
        assert!(span_highlight(PreviewKind::Link).background_color.is_none());
        assert!(preview_parts(&text, &spans).iter().all(|p| !matches!(p, PreviewPart::Emoji { in_mention: true, .. })));
    }
}
