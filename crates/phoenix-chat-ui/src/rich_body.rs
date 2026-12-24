use gpui::{AnyElement, App, Entity, InteractiveText, IntoElement, ParentElement, SharedString, StyledText, Styled, Window, div, prelude::*};
use phoenix_model::Id;
use phoenix_text::richtext::{ClickTarget, RBlock, RichText};
use phoenix_theme::{fz, generated::idx, z};

use crate::host::ChatHost;
use crate::message_bits::{edited_marker, edited_overlay, time_tooltip};
use crate::row::{edited_gap, with_edited};
use crate::{selection, tk};

pub fn has_code(t: &RichText, mono: &'static str) -> bool {
    let mono = gpui::font(mono).family;
    t.runs.iter().any(|r| r.font.family == mono && r.background_color != Some(r.color))
}

pub fn rich<H: ChatHost>(entity: &Entity<H>, msg: Id, bi: usize, t: &RichText, edited: Option<i64>) -> AnyElement {
    rich_k(entity, msg, bi, t, edited, 1.)
}

pub fn rich_k<H: ChatHost>(entity: &Entity<H>, msg: Id, bi: usize, t: &RichText, edited: Option<i64>, k: f32) -> AnyElement {
    if !t.emoji.is_empty() || t.has_mention() || has_code(t, H::mono_font()) {
        let el = H::rich_with_emoji(entity, msg, bi, t, k);
        if let Some(at) = edited {
            return div()
                .flex()
                .flex_wrap()
                .items_end()
                .child(div().max_w_full().child(el))
                .child(div().ml(z(4.)).mb(z(5.)).child(edited_marker(at)))
                .into_any_element();
        }
        return el;
    }
    if edited.is_none() && t.click_ranges.is_empty() {
        let [styled, probe] = plain_parts::<H>(msg, bi, t);
        return div().line_height(gpui::relative(1.375)).child(styled).child(probe).into_any_element();
    }
    let (text, runs) = if edited.is_some() { with_edited(t) } else { (t.text.clone(), t.runs.clone()) };
    let runs = H::hovered_runs(msg, bi, 0, &t.click_ranges, &t.click_targets, &runs).unwrap_or(runs);
    let runs = H::anchor_runs(msg, bi, 0, &runs).unwrap_or(runs);
    let sel_bi = selection::BODY_BASE + bi;
    selection::note(msg.0, sel_bi, t.text.clone(), &[]);
    let runs = selection::highlight(msg.0, sel_bi, 0, t.text.len(), runs);
    let styled = StyledText::new(text).with_runs(runs);
    let probe = selection::probe(styled.layout().clone(), msg.0, sel_bi, 0, t.text.len());
    let overlay = edited.map(|_| edited_overlay(styled.layout().clone(), t.text.len() + edited_gap()));
    let lh = gpui::relative(1.375);
    let edited_tip = edited.map(|at| {
        let from = t.text.len();
        let tip = std::rc::Rc::new(time_tooltip(at));
        move |ix: usize, w: &mut Window, cx: &mut App| (ix >= from).then(|| tip(w, cx))
    });
    if t.click_ranges.is_empty() {
        return match edited_tip {
            Some(tip) => div()
                .relative()
                .line_height(lh)
                .child(InteractiveText::new(("rt", (msg.0 << 8) | bi as u64), styled).tooltip(tip))
                .child(probe)
                .children(overlay)
                .into_any_element(),
            None => div().line_height(lh).child(styled).child(probe).into_any_element(),
        };
    }
    let targets = t.click_targets.clone();
    let shown: Vec<String> = (0..t.click_ranges.len())
        .map(|k| {
            let r = t.click_ranges[k].clone();
            let r = H::anchor_at(&t.click_ranges, &t.click_targets, r.start).map_or(r, |a| a.0);
            t.text.get(r).unwrap_or_default().to_owned()
        })
        .collect();
    let link_tip = {
        let (hr, ht, text, le) = (t.click_ranges.clone(), t.click_targets.clone(), t.text.clone(), entity.clone());
        move |ix: usize, cx: &gpui::App| H::anchor_at(&hr, &ht, ix).map(|(r, url)| H::link_tip(&le, text.get(r).unwrap_or_default(), &url, cx))
    };
    let e = entity.clone();
    let n = t.text.len();
    div()
        .id(("rt-leave", (msg.0 << 8) | bi as u64))
        .on_hover(move |over, w, _| {
            if !*over {
                H::leave(msg, bi, Some(0), 0..n, w);
            }
        })
        .relative()
        .line_height(lh)
        .on_mouse_down(gpui::MouseButton::Right, {
            let re = entity.clone();
            move |ev, w, cx| H::rich_context_menu(&re, msg, bi, ev.position, w, cx)
        })
        .child(phoenix_ui_kit::a11y::masked(
            ("masked-rt", (msg.0 << 8) | bi as u64),
            phoenix_ui_kit::a11y::spoken_rich(t, 0..t.text.len(), &phoenix_ui_kit::a11y::spoiler_label()),
            InteractiveText::new(("rt", (msg.0 << 8) | bi as u64), styled)
                .on_hover({
                    let (hr, ht, n) = (t.click_ranges.clone(), t.click_targets.clone(), t.text.len());
                    move |ix, _ev, w, _cx| {
                        H::on_hover(msg, bi, 0, &hr, &ht, ix, w);
                        H::set_anchor(msg, bi, 0..n, ix.and_then(|i| H::anchor_at(&hr, &ht, i)).map(|a| a.0), w);
                    }
                })
                .tooltip(move |ix, w, cx| match link_tip(ix, cx) {
                    Some(title) => Some(phoenix_ui_kit::tooltip::tip(title)(w, cx)),
                    None => edited_tip.as_ref().and_then(|tip| tip(ix, w, cx)),
                })
                .on_click(
                t.click_ranges.clone(),
                move |ix, w, cx| match &targets[ix] {
                    ClickTarget::Link(url) => e.update(cx, |a, cx| a.open_link(&shown[ix], url, w, cx)),
                    ClickTarget::Spoiler(sp) => {
                        let sp = *sp;
                        e.update(cx, |a, cx| a.reveal_spoiler(msg, sp, cx));
                    }
                    ClickTarget::Mention(m) => H::mention_click(&e, m, w, cx),
                },
            ),
        ))
        .child(probe)
        .children(overlay)
        .children(link_nodes(entity, msg, bi, t))
        .into_any_element()
}

pub fn link_nodes<H: ChatHost>(entity: &Entity<H>, msg: Id, bi: usize, t: &RichText) -> Vec<AnyElement> {
    if !phoenix_ui_kit::a11y::on() {
        return Vec::new();
    }
    let mut seen = 0;
    let mut out = Vec::new();
    for (r, target) in t.click_ranges.iter().zip(&t.click_targets) {
        let ClickTarget::Link(url) = target else { continue };
        if r.start < seen {
            continue;
        }
        let range = H::anchor_at(&t.click_ranges, &t.click_targets, r.start).map_or_else(|| r.clone(), |a| a.0);
        seen = range.end;
        if phoenix_ui_kit::a11y::spoken_rich(t, range.clone(), "").is_some() {
            continue;
        }
        let shown = t.text.get(range).unwrap_or_default().to_owned();
        let name: SharedString = if shown.trim().is_empty() { url.clone() } else { shown.clone().into() };
        let (e, url) = (entity.clone(), url.clone());
        let open = std::rc::Rc::new(move |w: &mut gpui::Window, cx: &mut gpui::App| e.update(cx, |a, cx| a.open_link(&shown, &url, w, cx)));
        let keyed = open.clone();
        let id = msg.0.wrapping_mul(31).wrapping_add(((bi as u64) << 32) | out.len() as u64);
        out.push(
            phoenix_ui_kit::a11y::named(div().id(("msg-link", id)), gpui::Role::Link, || name)
                .absolute()
                .size(gpui::px(0.))
                .on_click(move |_, w, cx| keyed(w, cx))
                .on_a11y_action(gpui::AccessibleAction::Click, move |_, w, cx| open(w, cx))
                .into_any_element(),
        );
    }
    out
}

pub fn is_plain<H: ChatHost>(t: &RichText) -> bool {
    t.emoji.is_empty() && !t.has_mention() && !has_code(t, H::mono_font()) && t.click_ranges.is_empty()
}

pub fn plain_parts<H: ChatHost>(msg: Id, bi: usize, t: &RichText) -> [AnyElement; 2] {
    let runs = t.runs.clone();
    let runs = H::hovered_runs(msg, bi, 0, &t.click_ranges, &t.click_targets, &runs).unwrap_or(runs);
    let runs = H::anchor_runs(msg, bi, 0, &runs).unwrap_or(runs);
    let sel_bi = selection::BODY_BASE + bi;
    selection::note(msg.0, sel_bi, t.text.clone(), &[]);
    let runs = selection::highlight(msg.0, sel_bi, 0, t.text.len(), runs);
    let styled = StyledText::new(t.text.clone()).with_runs(runs);
    let probe = selection::probe(styled.layout().clone(), msg.0, sel_bi, 0, t.text.len());
    [styled.into_any_element(), probe.into_any_element()]
}

pub fn block<H: ChatHost>(entity: &Entity<H>, msg: Id, bi: usize, b: &RBlock, edited: Option<i64>) -> AnyElement {
    match b {
        RBlock::Text(t) => rich(entity, msg, bi, t, edited),
        RBlock::Quote(t) => div()
            .flex()
            .my(z(4.))
            .max_w(gpui::relative(0.9))
            .child(div().w(z(4.)).rounded(z(4.)).bg(tk(idx::SPINE_DEFAULT)).flex_none())
            .child(div().flex_1().min_w_0().pl(z(12.)).pr(z(8.)).child(rich(entity, msg, bi, t, None)))
            .into_any_element(),
        RBlock::Heading(level, t) => {
            let size = match level {
                1 => 24.,
                2 => 20.,
                _ => 16.,
            };
            let first = if *level <= 2 { 8. } else { 4. };
            div()
                .mt(z(if bi == 0 { first } else { 16. }))
                .mb(z(8.))
                .text_size(fz(size))
                .child(rich_k(entity, msg, bi, t, edited, size / 16.))
                .into_any_element()
        }
        RBlock::Subtext(t) => div()
            .text_size(fz(14.))
            .line_height(fz(19.25))
            .text_color(tk(idx::TEXT_SUBTLE))
            .child(rich_k(entity, msg, bi, t, edited, 14. / 16.))
            .into_any_element(),
        RBlock::ListItem { ordered, depth, text } => {
            let marker: SharedString = match ordered {
                Some(n) => format!("{n}.").into(),
                None if *depth == 0 => "\u{2022}".into(),
                None => "\u{25E6}".into(),
            };
            div()
                .flex()
                .ml(z(16. * (*depth as f32 + 1.) - 16.))
                .mb(z(4.))
                .child(
                    div()
                        .flex_none()
                        .w(z(if ordered.is_some() { 24. } else { 16. }))
                        .pr(z(4.))
                        .flex()
                        .justify_end()
                        .line_height(gpui::relative(1.375))
                        .child(marker),
                )
                .child(div().flex_1().min_w_0().child(rich(entity, msg, bi, text, edited)))
                .into_any_element()
        }
        RBlock::Code { code, runs, .. } => div()
            .mt(z(6.))
            .max_w(gpui::relative(0.9))
            .p(fz(7.))
            .rounded(z(4.))
            .bg(tk(idx::BACKGROUND_BASE_LOWER))
            .border_1()
            .border_color(tk(idx::BORDER_NORMAL))
            .font_family(H::mono_font())
            .text_size(fz(14.))
            .line_height(fz(18.))
            .text_color(tk(idx::TEXT_CODE))
            .relative()
            .group(phoenix_ui_kit::code_copy::GROUP)
            .child(StyledText::new(code.clone()).with_runs(runs.clone()))
            .child(phoenix_ui_kit::code_copy::CodeCopy::new(code.clone()))
            .into_any_element(),
    }
}
