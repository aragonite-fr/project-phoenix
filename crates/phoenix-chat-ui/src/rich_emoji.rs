use std::ops::Range;

use gpui::{AnyElement, Div, Entity, IntoElement, ParentElement, SharedString, Styled, TextRun, Window, div, prelude::*};
use phoenix_model::Id;
use phoenix_text::richtext::RichText;
use phoenix_theme::{Palette, c, generated::idx, tok, z};
use phoenix_ui_kit::bidi::Pieces;

use crate::favorites::unicode_fav_key;
use crate::host::ChatHost;
use crate::panels::MenuItemTarget;
use crate::popout_host::PopoutHost;
use crate::row::unread_end_cap;
use crate::text_runs::{slice_runs, words};
use crate::{emoji_popout, selection, tk};

pub trait RichEmojiHost: ChatHost + PopoutHost {
    fn hovered_pill(msg: Id, bi: usize) -> Option<usize>;
    fn hover_pill(msg: Id, bi: usize, start: usize, part: u64, hovered: bool, window: &mut Window);
    fn pill_runs(runs: &[TextRun], r: &Range<usize>, role: bool) -> Vec<TextRun>;
}

pub fn new_divider(before_group: bool) -> AnyElement {
    let line = div().ml(z(16.)).mr(z(14.)).h(z(1.)).bg(tk(idx::BACKGROUND_FEEDBACK_NOTIFICATION)).relative().child(unread_end_cap());
    if before_group {
        div().h_0().relative().child(line.absolute().left_0().right_0().top(z(8.))).into_any_element()
    } else {
        line.my(z(4.)).into_any_element()
    }
}

pub fn code_ranges<H: ChatHost>(t: &RichText) -> Vec<std::ops::Range<usize>> {
    let mono = gpui::font(H::mono_font()).family;
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    let mut pos = 0;
    for r in &t.runs {
        let (s, e) = (pos, pos + r.len);
        pos = e;
        if r.font.family != mono || r.background_color == Some(r.color) {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.end == s => last.end = e,
            _ => out.push(s..e),
        }
    }
    out
}

pub fn split_code(code: &[std::ops::Range<usize>], range: std::ops::Range<usize>) -> Vec<(std::ops::Range<usize>, bool)> {
    let mut out = Vec::new();
    let mut at = range.start;
    for c in code {
        let (a, b) = (c.start.max(range.start), c.end.min(range.end));
        if a >= b {
            continue;
        }
        if at < a {
            out.push((at..a, false));
        }
        out.push((a..b, true));
        at = b;
    }
    if at < range.end {
        out.push((at..range.end, false));
    }
    out
}

fn code_box(open: bool, close: bool, k: f32, child: AnyElement) -> Div {
    let fs = 16. * 0.85 * k;
    let pad = 0.2 * fs;
    let b = div()
        .h(z(19.2 * k))
        .flex()
        .items_center()
        .text_size(z(fs))
        .line_height(z(17.6 * k))
        .bg(tk(idx::BACKGROUND_CODE))
        .border_color(tk(idx::BORDER_NORMAL))
        .border_t(z(1.))
        .border_b(z(1.))
        .when(open, |d| d.border_l(z(1.)).rounded_l(z(4.)).pl(z(pad)))
        .when(close, |d| d.border_r(z(1.)).rounded_r(z(4.)).pr(z(pad)))
        .child(child);
    div().flex_none().max_w_full().h(z(22. * k)).flex().items_center().child(b)
}


pub fn rich_with_emoji_scaled<H: RichEmojiHost>(entity: &Entity<H>, msg: Id, bi: usize, t: &RichText, k: f32) -> AnyElement {
    use phoenix_ui_kit::tooltip::Tipped as _;
    let jumbo = phoenix_text::richtext::is_jumbo_text(t);
    let sel_bi = selection::BODY_BASE + bi;
    selection::note(msg.0, sel_bi, t.text.clone(), &t.emoji);
    let k = k * phoenix_theme::font_scale();
    let size = k * if jumbo { 48. } else { 22. };
    let mut row = Pieces::default();
    let mut last = 0;
    let mut seg = 0usize;
    let code = code_ranges::<H>(t);
    let mentions = t.mentions();
    let hovered = H::hovered_pill(msg, bi).and_then(|s| mentions.iter().find(|(r, _)| r.start == s));
    let mut runs = match hovered {
        Some((r, m)) => H::pill_runs(&t.runs, r, matches!(m, phoenix_text::markdown::Mention::Role(_))),
        None => t.runs.clone(),
    };
    let pill_bg: Vec<Option<gpui::Hsla>> = mentions.iter().map(|(r, _)| run_bg_at(&runs, r.start)).collect();
    clear_bg(&mut runs, mentions.iter().map(|(r, _)| r.clone()));
    let runs = &runs;
    let probes = std::cell::RefCell::new(Vec::new());
    let pill = |child: AnyElement, range: &std::ops::Range<usize>, part: u64| -> AnyElement {
        let Some(i) = mentions.iter().position(|(r, _)| r.start <= range.start && range.end <= r.end) else {
            return child;
        };
        let (r, m) = mentions[i].clone();
        let spoken: SharedString = match phoenix_ui_kit::a11y::spoken_rich(t, r.clone(), &phoenix_ui_kit::a11y::spoiler_label()) {
            Some(_) => phoenix_ui_kit::a11y::spoiler_label(),
            None => t.text.get(r.clone()).unwrap_or_default().to_owned().into(),
        };
        let (first, last) = (range.start == r.start, range.end == r.end);
        let e = entity.clone();
        let start = r.start;
        phoenix_ui_kit::a11y::named(div().id(("pill", msg.0.wrapping_mul(31).wrapping_add(((bi as u64) << 32) | part))), gpui::Role::Button, || spoken)
            .flex_none()
            .h(z(22. * k))
            .flex()
            .items_center()
            .cursor_pointer()
            .on_hover(move |h, w, _| H::hover_pill(msg, bi, start, part, *h, w))
            .on_click(move |_, w, cx| H::mention_click(&e, &m, w, cx))
            .child(mention_box(child, pill_bg[i], first, last, k))
            .into_any_element()
    };
    let push_text = |row: Pieces, range: std::ops::Range<usize>, seg: &mut usize, code: Option<(bool, bool)>| -> Pieces {
        if range.is_empty() {
            return row;
        }
        let text: SharedString = t.text[range.clone()].to_owned().into();
        let mut seg_runs = slice_runs(runs, range.clone());
        if code.is_some() {
            let bg = Some(c(tok(idx::BACKGROUND_CODE)));
            for r in seg_runs.iter_mut().filter(|r| r.background_color == bg) {
                r.background_color = None;
            }
        }
        let seg_runs = selection::highlight(msg.0, sel_bi, range.start, range.len(), seg_runs);
        let mut ranges = Vec::new();
        let mut targets = Vec::new();
        for (cr, tg) in t.click_ranges.iter().zip(t.click_targets.iter()) {
            if matches!(tg, phoenix_text::richtext::ClickTarget::Mention(_)) {
                continue;
            }
            if cr.start < range.end && cr.end > range.start {
                ranges.push(cr.start.max(range.start) - range.start..cr.end.min(range.end) - range.start);
                targets.push(tg.clone());
            }
        }
        *seg += 1;
        let part = *seg as u64;
        let cell = |child: AnyElement| match code {
            None => div().flex_none().max_w_full().child(child),
            Some((open, close)) => code_box(open, close, k, child),
        };
        if ranges.is_empty() {
            let st = gpui::StyledText::new(text).with_runs(seg_runs);
            probes.borrow_mut().push((st.layout().clone(), range.start, range.len()));
            let el = cell(st.into_any_element()).into_any_element();
            return row.item(range.clone(), pill(el, &range, part));
        }
        let sd = *seg as u64;
        let seg_runs = H::hovered_runs(msg, bi, sd, &ranges, &targets, &seg_runs).unwrap_or(seg_runs);
        let seg_runs = H::anchor_runs(msg, bi, range.start, &seg_runs).unwrap_or(seg_runs);
        let off = range.start;
        let scope = range.clone();
        let anchor = {
            let (fr, ft) = (t.click_ranges.clone(), t.click_targets.clone());
            move |ix: usize| H::anchor_at(&fr, &ft, ix + off)
        };
        let shown: Vec<String> = ranges
            .iter()
            .map(|r| anchor(r.start).map_or_else(|| text.get(r.clone()).unwrap_or_default().to_owned(), |(a, _)| t.text.get(a).unwrap_or_default().to_owned()))
            .collect();
        let full = t.text.clone();
        let styled = gpui::StyledText::new(text).with_runs(seg_runs);
        probes.borrow_mut().push((styled.layout().clone(), range.start, range.len()));
        let e = entity.clone();
        let te = entity.clone();
        let (hr, ht) = (ranges.clone(), targets.clone());
        let hover_anchor = anchor.clone();
        let rte = msg.0.wrapping_mul(31).wrapping_add(((bi as u64) << 32) | *seg as u64);
        let inner = gpui::InteractiveText::new(("rte", rte), styled)
                .on_hover(move |ix, _ev, w, _cx| {
                    H::on_hover(msg, bi, sd, &hr, &ht, ix, w);
                    H::set_anchor(msg, bi, scope.clone(), ix.and_then(&hover_anchor).map(|a| a.0), w);
                })
                .tooltip(move |ix, w, cx| {
                    let (r, url) = anchor(ix)?;
                    Some(phoenix_ui_kit::tooltip::tip(H::link_tip(&te, full.get(r).unwrap_or_default(), &url, cx))(w, cx))
                })
                .on_click(
                ranges,
                move |ix, w, cx| match &targets[ix] {
                    phoenix_text::richtext::ClickTarget::Link(url) => e.update(cx, |a, cx| a.open_link(&shown[ix], url, w, cx)),
                    phoenix_text::richtext::ClickTarget::Spoiler(sp) => {
                        let sp = *sp;
                        cx.stop_propagation();
                        e.update(cx, |a, cx| a.reveal_spoiler(msg, sp, cx));
                    }
                    phoenix_text::richtext::ClickTarget::Mention(m) => H::mention_click(&e, m, w, cx),
                },
            );
        let spoken = phoenix_ui_kit::a11y::spoken_rich(t, range.clone(), &phoenix_ui_kit::a11y::spoiler_label());
        let inner = phoenix_ui_kit::a11y::masked(("masked-rte", rte), spoken, inner);
        let guarded = H::leave_guard(("rte-leave", rte).into(), msg, bi, Some(sd), range.clone(), inner);
        let el = cell(guarded.into_any_element()).into_any_element();
        row.item(range.clone(), pill(el, &range, part))
    };
    let bounds: Vec<usize> = mentions.iter().flat_map(|(r, _)| [r.start, r.end]).collect();
    let push_lines = |mut row: Pieces, range: std::ops::Range<usize>, seg: &mut usize| -> Pieces {
        let mut start = range.start;
        for (i, piece) in t.text[range.clone()].split('\n').enumerate() {
            let r = start..start + piece.len();
            if i > 0 {
                row = row.brk(div().w_full().h_0());
            }
            if piece.is_empty() && r.end < range.end && (i > 0 || range.start == 0) {
                row = row.brk(div().w_full().h(z(22. * k)));
            }
            for (piece, in_code) in split_code(&code, r.clone()) {
                let ws: Vec<_> = split_at(&bounds, piece.clone()).into_iter().flat_map(|p| words(&t.text, p)).collect();
                let n = ws.len();
                for (wi, w) in ws.into_iter().enumerate() {
                    let edge = in_code.then(|| {
                        let span = code.iter().find(|c| c.start <= piece.start && piece.end <= c.end);
                        let open = wi == 0 && span.is_some_and(|c| c.start == piece.start);
                        let close = wi + 1 == n && span.is_some_and(|c| c.end == piece.end);
                        (open, close)
                    });
                    row = push_text(row, w, seg, edge);
                }
            }
            start = r.end + 1;
        }
        row
    };
    for (r, token) in &t.emoji {
        if r.start < last {
            continue;
        }
        row = push_lines(row, last..r.start, &mut seg);
        if let Some(name) = phoenix_text::richtext::channel_icon_name(token) {
            let icon = div()
                .h(z(22. * k))
                .flex()
                .items_center()
                .pr(z(4.))
                .child(gpui::svg().path(phoenix_theme::icons::path(name)).flex_none().size(z(16. * k)).text_color(runs_fg_at(runs, r.end)));
            seg += 1;
            row = row.item(r.clone(), pill(icon.into_any_element(), r, seg as u64));
            last = r.end;
            continue;
        }
        if let Some(icon) = phoenix_text::richtext::parse_link_token(token) {
            let el = div().h(z(22. * k)).flex().items_center().child(link_icon(&icon, 16. * k, runs_fg_at(runs, r.end)));
            seg += 1;
            row = row.item(r.clone(), pill(el.into_any_element(), r, seg as u64));
            last = r.end;
            continue;
        }
        let target = match phoenix_media::emoji::parse_custom(token) {
            Some(e) => Some(MenuItemTarget { sticker: false, id: e.id, image: Some(e.url(44)), fav: None }),
            None => unicode_fav_key(token).map(|k| MenuItemTarget { sticker: false, id: 0, image: None, fav: Some(k) }),
        };
        let tip = phoenix_ui_kit::tooltip::Body::Asset(token.clone(), phoenix_ui_kit::emoji_text::emoji_tip(token), phoenix_i18n::t!("emoji.click_to_learn"));
        let pop_key: SharedString = format!("{}-{bi}-{}", msg.0, r.start).into();
        let popped = emoji_popout::popout(entity, &pop_key);
        let (pe, pk, pt) = (entity.clone(), pop_key.clone(), token.clone());
        let veiled = phoenix_ui_kit::a11y::spoken_rich(t, r.clone(), "").is_some();
        row = row.item(
            r.clone(),
            phoenix_ui_kit::a11y::named(div().id(gpui::ElementId::Name(format!("msg-emoji-{pop_key}").into())), gpui::Role::Button, || if veiled { phoenix_ui_kit::a11y::spoiler_label() } else { phoenix_ui_kit::a11y::emoji_name(token).into() })
                .relative()
                .cursor_pointer()
                .when(!jumbo, |d| d.mx(z(1.)))
                .when_some(target, |d, t| d.on_mouse_down(gpui::MouseButton::Right, move |_, _, _| H::set_menu_item(t.clone())))
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    pe.update(cx, |a, cx| emoji_popout::toggle(a, pk.clone(), pt.clone(), cx));
                })
                .child(phoenix_media::emoji::emoji_element(token, size))
                .when(selection::covers(msg.0, sel_bi, r), |d| d.child(selection::overlay()))
                .map(|d| if popped.is_some() { d } else { d.tip_delayed(tip, phoenix_ui_kit::tooltip::Side::Top, 300) })
                .children(popped),
        );
        last = r.end;
    }
    row = push_lines(row, last..t.text.len(), &mut seg);
    let neutral: Vec<std::ops::Range<usize>> = t.emoji.iter().map(|(r, _)| r.clone()).collect();
    let base = || div().flex_wrap().items_center();
    let probes = selection::probe_all(msg.0, sel_bi, probes.into_inner());
    row.into_row(&t.text, &neutral, div().flex().flex_wrap().items_center().text_size(z(16. * k)).line_height(z(22. * k)), &base).child(probes).children(crate::rich_body::link_nodes(entity, msg, bi, t)).into_any_element()
}

pub fn mention_box(child: AnyElement, bg: Option<gpui::Hsla>, first: bool, last: bool, k: f32) -> Div {
    div()
        .h(z(MENTION_BOX_EM * 16. * k))
        .flex()
        .items_center()
        .when_some(bg, |d, b| d.bg(b))
        .when(first, |d| d.rounded_l(z(3.)).pl(z(2.)))
        .when(last, |d| d.rounded_r(z(3.)).pr(z(2.)))
        .child(child)
}

const MENTION_BOX_EM: f32 = 1.3;

pub fn link_icon(icon: &phoenix_text::markdown::LinkIcon, em: f32, fg: gpui::Hsla) -> AnyElement {
    use phoenix_text::markdown::LinkIcon;
    match icon {
        LinkIcon::Channel(name) => {
            div().flex_none().mr(z(4.)).child(gpui::svg().path(phoenix_theme::icons::path(name)).size(z(em)).text_color(fg)).into_any_element()
        }
        LinkIcon::Attachment => div()
            .flex_none()
            .mr(z(2.))
            .child(gpui::svg().path(phoenix_theme::icons::path("search/attachment")).size(z(em * 0.75)).text_color(fg))
            .into_any_element(),
        LinkIcon::Chevron => div()
            .flex_none()
            .ml(z(4.))
            .mr(z(2.))
            .child(gpui::svg().path(phoenix_theme::icons::path("chevron-right")).size(z(em * 0.5)).text_color(fg))
            .into_any_element(),
        LinkIcon::Guild(url) => div()
            .flex_none()
            .mr(z(3.))
            .child(gpui::img(SharedString::from(url.clone())).size(z(em)).rounded_full())
            .into_any_element(),
        LinkIcon::GuildText(acronym) => div()
            .flex_none()
            .mr(z(3.))
            .size(z(em * 1.05))
            .rounded_full()
            .bg(c(tok(idx::BACKGROUND_MOD_STRONG)))
            .flex()
            .items_center()
            .justify_center()
            .text_size(z(8.))
            .line_height(z(em * 1.05))
            .child(SharedString::from(acronym.clone()))
            .into_any_element(),
    }
}

fn run_bg_at(runs: &[gpui::TextRun], ix: usize) -> Option<gpui::Hsla> {
    let mut at = 0;
    runs.iter().find(|r| {
        at += r.len;
        at > ix
    })?
    .background_color
}

pub fn runs_fg_at(runs: &[gpui::TextRun], ix: usize) -> gpui::Hsla {
    let mut at = 0;
    runs.iter()
        .find(|r| {
            at += r.len;
            at > ix
        })
        .map_or(c(Palette::MENTION_FG), |r| r.color)
}

fn clear_bg(runs: &mut [gpui::TextRun], ranges: impl Iterator<Item = std::ops::Range<usize>>) {
    let ranges: Vec<_> = ranges.collect();
    let mut at = 0;
    for r in runs {
        let span = at..at + r.len;
        at = span.end;
        if ranges.iter().any(|m| m.start <= span.start && span.end <= m.end) {
            r.background_color = None;
        }
    }
}

pub fn split_at(bounds: &[usize], range: std::ops::Range<usize>) -> Vec<std::ops::Range<usize>> {
    let mut cuts: Vec<usize> = bounds.iter().copied().filter(|&b| range.start < b && b < range.end).collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = Vec::with_capacity(cuts.len() + 1);
    let mut at = range.start;
    for c in cuts {
        out.push(at..c);
        at = c;
    }
    if at < range.end {
        out.push(at..range.end);
    }
    out
}
