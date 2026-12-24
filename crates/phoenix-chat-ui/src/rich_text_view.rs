use gpui::{AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledText, div, prelude::*, px};
use phoenix_model::Id;
use phoenix_text::markdown::{MentionResolver, parse_voice_status};
use phoenix_text::richtext::{self, RBlock};
use phoenix_text::search_highlight::Highlighter;
use phoenix_theme::{Palette, c, fz, generated::idx, tok, z};
use phoenix_ui_kit::emoji_text::tipped;

use crate::message_components::heading_px;
use crate::rich_emoji::{RichEmojiHost, link_icon, rich_with_emoji_scaled, runs_fg_at};
use crate::text_runs::{slice_runs, words};

pub trait RichTextHost: RichEmojiHost + phoenix_backend::state::Slices {
    fn mention_resolver(&self) -> impl MentionResolver + '_;
    fn names(&self) -> impl MentionResolver + '_;
    fn status_revealed(&self, channel: Id, spoiler: usize) -> bool;
    fn message_revealed(&self, msg: Id, spoiler: usize) -> bool;
    fn reveal_status(&mut self, channel: Id, spoiler: usize, cx: &mut Context<Self>);
}


#[derive(Clone)]
enum StatusClick {
    Link(String, String),
    Spoiler(usize),
}

pub fn voice_status<H: RichTextHost>(
    app: &H,
    entity: &Entity<H>,
    channel: Id,
    src: &str,
    font_px: f32,
) -> AnyElement {
    let src = src.replace(['\r', '\n'], " ");
    let inline = parse_voice_status(&src, &app.mention_resolver());
    let always = phoenix_base::prefs::spoilers_always();
    let revealed = |sp: Option<usize>| sp.is_some_and(|i| always || app.status_revealed(channel, i));
    let text = inline.text.as_str();
    let segment = |range: std::ops::Range<usize>, last: bool| -> AnyElement {
        let off = range.start;
        let mut highlights = Vec::new();
        let mut clicks: Vec<(std::ops::Range<usize>, StatusClick)> = Vec::new();
        for s in &inline.spans {
            let (a, b) = (s.range.start.max(range.start), s.range.end.min(range.end));
            if a >= b {
                continue;
            }
            let shown = revealed(s.spoiler);
            highlights.push((a - off..b - off, richtext::highlight_for(s.style, shown)));
            let target = match (s.spoiler, &s.link) {
                (Some(sp), _) if !shown => Some(StatusClick::Spoiler(sp)),
                (_, Some(url)) => Some(StatusClick::Link(String::new(), url.clone())),
                _ => None,
            };
            let Some(target) = target else { continue };
            let merged = match (clicks.last_mut(), &target) {
                (Some((r, StatusClick::Link(_, u))), StatusClick::Link(_, url)) if r.end == a - off && u.as_str() == url.as_str() => {
                    r.end = b - off;
                    true
                }
                (Some((r, StatusClick::Spoiler(p))), StatusClick::Spoiler(sp)) if r.end == a - off && *p == *sp => {
                    r.end = b - off;
                    true
                }
                _ => false,
            };
            if !merged {
                clicks.push((a - off..b - off, target));
            }
        }
        let piece = &text[range.clone()];
        for (r, t) in &mut clicks {
            if let StatusClick::Link(label, _) = t {
                *label = piece[r.clone()].to_owned();
            }
        }
        let styled = gpui::StyledText::new(SharedString::from(piece.to_owned())).with_highlights(highlights);
        let wrap = if last { div().min_w_0().text_ellipsis() } else { div().flex_none() };
        if clicks.is_empty() {
            return wrap.child(styled).into_any_element();
        }
        let hidden = clicks.iter().filter(|(_, t)| matches!(t, StatusClick::Spoiler(_))).map(|(r, _)| r.clone());
        let spoken = phoenix_ui_kit::a11y::spoken_ranges(piece, 0..piece.len(), hidden, &phoenix_ui_kit::a11y::spoiler_label());
        let (ranges, targets): (Vec<_>, Vec<_>) = clicks.into_iter().unzip();
        let e = entity.clone();
        let id = channel.0.wrapping_mul(31).wrapping_add(off as u64);
        wrap.child(phoenix_ui_kit::a11y::masked(("masked-status", id), spoken, gpui::InteractiveText::new(("vc-status-rt", id), styled).on_click(ranges, move |ix, w, cx| {
            cx.stop_propagation();
            match targets[ix].clone() {
                StatusClick::Link(label, url) => e.update(cx, |a, cx| a.open_link(&label, &url, w, cx)),
                StatusClick::Spoiler(sp) => e.update(cx, |a, cx| {
                    a.reveal_status(channel, sp, cx);
                }),
            }
        })))
        .into_any_element()
    };
    let mut row = div().flex().items_center().min_w_0().overflow_hidden().whitespace_nowrap();
    let mut at = 0;
    for (r, tok) in richtext::emoji_ranges(text) {
        if r.start < at {
            continue;
        }
        if r.start > at {
            row = row.child(segment(at..r.start, false));
        }
        let hidden = inline
            .spans
            .iter()
            .find(|s| s.spoiler.is_some() && s.range.start <= r.start && r.end <= s.range.end && !revealed(s.spoiler))
            .and_then(|s| s.spoiler);
        let size = font_px * 1.375;
        row = row.child(match hidden {
            Some(sp) => {
                let e = entity.clone();
                phoenix_ui_kit::a11y::named(div().id(("vc-status-spoiler-emoji", channel.0.wrapping_mul(31).wrapping_add(r.start as u64))), gpui::Role::Button, || phoenix_i18n::t!("tts.spoiler"))
                    .flex_none()
                    .size(px(size))
                    .bg(c(phoenix_theme::tok(idx::SPOILER_HIDDEN_BACKGROUND)))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        e.update(cx, |a, cx| {
                            a.reveal_status(channel, sp, cx);
                        });
                    })
                    .into_any_element()
            }
            None => div().flex_none().child(phoenix_media::emoji::emoji_element(&tok, size)).into_any_element(),
        });
        at = r.end;
    }
    if at < text.len() {
        row = row.child(segment(at..text.len(), true));
    }
    row.into_any_element()
}

pub fn status_wrapped(text: SharedString, tips: bool) -> AnyElement {
    let ranges = richtext::emoji_ranges(&text);
    if ranges.is_empty() {
        return text.into_any_element();
    }
    let zoom = phoenix_theme::zoom();
    let emoji_only = ranges.len() == 1
        && text[..ranges[0].0.start].trim().is_empty()
        && text[ranges[0].0.end..].trim().is_empty();
    if emoji_only {
        let e = div().flex_none().child(phoenix_media::emoji::emoji_element(&ranges[0].1, 32. * zoom));
        return div().flex().items_center().justify_center().child(tipped(e, &ranges[0].1, 300, tips)).into_any_element();
    }
    let mut row = div().flex().flex_wrap().items_center();
    let mut at = 0;
    let words = |row: gpui::Div, r: std::ops::Range<usize>| {
        words(&text, r)
            .into_iter()
            .fold(row, |row, w| row.child(div().flex_none().whitespace_nowrap().child(SharedString::from(text[w].to_string()))))
    };
    for (r, tok) in &ranges {
        row = words(row, at..r.start);
        let e = div().flex_none().mr(gpui::px(4. * zoom)).child(phoenix_media::emoji::emoji_element(tok, 16. * zoom));
        row = row.child(tipped(e, tok, 300, tips));
        at = r.end;
    }
    words(row, at..text.len()).into_any_element()
}

pub fn rich_static(t: &richtext::RichText, font_px: f32, emoji_px: f32) -> AnyElement {
    use gpui::StyledText;
    let zoom = phoenix_theme::zoom();
    let words = |mut row: gpui::Div, range: std::ops::Range<usize>| -> gpui::Div {
        let mut start = range.start;
        for (i, piece) in t.text[range.clone()].split('\n').enumerate() {
            let r = start..start + piece.len();
            if i > 0 {
                row = row.child(div().w_full().h_0());
            }
            for w in words(&t.text, r.clone()) {
                let runs = slice_runs(&t.runs, w.clone());
                let text: SharedString = t.text[w].to_owned().into();
                row = row.child(div().flex_none().max_w_full().child(StyledText::new(text).with_runs(runs)));
            }
            start = r.end + 1;
        }
        row
    };
    let mut row = div().flex().flex_wrap().items_center().min_w_0().text_size(fz(font_px));
    let mut last = 0;
    for (r, token) in &t.emoji {
        if r.start < last || richtext::channel_icon_name(token).is_some() {
            continue;
        }
        if let Some(icon) = richtext::parse_link_token(token) {
            row = words(row, last..r.start);
            let fg = runs_fg_at(&t.runs, r.end);
            row = row.child(div().flex_none().h(fz(font_px * 1.375)).flex().items_center().child(link_icon(&icon, font_px, fg)));
            last = r.end;
            continue;
        }
        row = words(row, last..r.start);
        row = row.child(div().flex_none().mx(gpui::px(zoom)).child(phoenix_media::emoji::emoji_element(token, emoji_px * zoom * phoenix_theme::font_scale())));
        last = r.end;
    }
    words(row, last..t.text.len()).into_any_element()
}

pub fn markdown<H: RichTextHost>(app: &H, text: &str) -> AnyElement {
    markdown_sized(app, text, false, None, None)
}

pub fn markdown_in<H: RichTextHost>(app: &H, text: &str, entity: &Entity<H>, msg: Id) -> AnyElement {
    markdown_sized(app, text, false, Some((entity, msg)), None)
}

pub fn markdown_highlighted<H: RichTextHost>(
    app: &H,
    text: &str,
    entity: &Entity<H>,
    msg: Id,
    hl: &Highlighter,
) -> AnyElement {
    markdown_sized(app, text, false, Some((entity, msg)), Some(hl))
}

pub fn markdown_md<H: RichTextHost>(app: &H, text: &str) -> AnyElement {
    markdown_lines(app, text, false, None, None, Some(20.))
}

pub fn markdown_body_sm<H: RichTextHost>(app: &H, text: &str) -> AnyElement {
    markdown_lines(app, text, true, None, None, Some(18.))
}

pub fn markdown_sized<H: RichTextHost>(
    app: &H,
    text: &str,
    reduced: bool,
    ctx: Option<(&Entity<H>, Id)>,
    hl: Option<&Highlighter>,
) -> AnyElement {
    markdown_lines(app, text, reduced, ctx, hl, None)
}

fn markdown_lines<H: RichTextHost>(
    app: &H,
    text: &str,
    reduced: bool,
    ctx: Option<(&Entity<H>, Id)>,
    hl: Option<&Highlighter>,
    line: Option<f32>,
) -> AnyElement {
    let k = if reduced { 0.875 } else { 1. };
    let revealed = |i: usize| ctx.is_none_or(|(_, msg)| app.message_revealed(msg, i));
    let (parsed, mut blocks, _, _, _) = richtext::build(text, &app.names(), app.my_id(), &revealed);
    if let Some(hl) = hl {
        richtext::apply_highlights(&parsed, &mut blocks, hl);
    }
    let mut col = div()
        .flex()
        .flex_col()
        .min_w_0()
        .text_size(fz(16. * k))
        .line_height(fz(line.unwrap_or(22. * k)))
        .text_color(c(Palette::TEXT_NORMAL));
    let n = blocks.len();
    for (bi, b) in blocks.into_iter().enumerate() {
        col = col.child(match b {
            RBlock::Code { code, .. } => div()
                .my(z(4.))
                .p(z(8.))
                .rounded(z(4.))
                .bg(c(Palette::CODE_BG))
                .border_1()
                .border_color(c(Palette::CODE_BORDER))
                .font_family(H::mono_font())
                .text_size(fz(14.))
                .child(code)
                .into_any_element(),
            RBlock::Quote(t) => div()
                .flex()
                .gap(z(8.))
                .child(div().w(z(4.)).rounded(z(4.)).bg(c(Palette::INTERACTIVE_MUTED)))
                .child(div().flex_1().min_w_0().child(text_el(ctx, bi, t, k)))
                .into_any_element(),
            RBlock::Heading(l, t) => {
                let size = heading_px(l);
                div()
                    .when(bi > 0, |d| d.mt(z(16.)))
                    .when(bi + 1 < n, |d| d.mb(z(8.)))
                    .text_size(fz(size))
                    .line_height(gpui::relative(1.375))
                    .child(text_el(ctx, bi, t, size / 16.))
                    .into_any_element()
            }
            RBlock::Subtext(t) => {
                let size = if reduced { 12. } else { 14. };
                div()
                    .text_size(fz(size))
                    .line_height(fz(size * 1.375))
                    .text_color(c(tok(idx::TEXT_SUBTLE)))
                    .child(text_el(ctx, bi, t, size / 16.))
                    .into_any_element()
            }
            RBlock::ListItem { ordered, depth, text } => div()
                .flex()
                .pl(z(16. * (depth as f32 + 1.)))
                .gap(z(4.))
                .child(match ordered {
                    Some(n) => format!("{n}."),
                    None => "•".into(),
                })
                .child(div().flex_1().min_w_0().child(text_el(ctx, bi, text, k)))
                .into_any_element(),
            RBlock::Text(t) => text_el(ctx, bi, t, k),
        });
    }
    col.into_any_element()
}

fn text_el<H: RichTextHost>(ctx: Option<(&Entity<H>, Id)>, bi: usize, t: richtext::RichText, k: f32) -> AnyElement {
    match ctx {
        Some((e, msg)) if !t.emoji.is_empty() || t.has_mention() || t.click_targets.iter().any(|x| matches!(x, richtext::ClickTarget::Spoiler(_))) => rich_with_emoji_scaled(e, msg, bi, &t, k),
        None if !t.emoji.is_empty() => rich_static(&t, 16. * k, 22. * k),
        _ => div().child(StyledText::new(t.text).with_runs(t.runs)).into_any_element(),
    }
}

pub fn inline_markdown<H: RichTextHost>(app: &H, src: &str, base: gpui::Hsla, weight: gpui::FontWeight, font_px: f32, custom: bool) -> AnyElement {
    let mut t = app.inline_rich(src, base, false, weight);
    if !custom {
        phoenix_ui_kit::emoji_text::drop_custom(&mut t);
    }
    if t.emoji.is_empty() && t.runs.len() <= 1 {
        return div().child(t.text).into_any_element();
    }
    rich_static(&t, font_px, font_px * 1.375)
}
