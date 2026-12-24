use gpui::{AnyElement, Context, FontWeight, ParentElement, SharedString, Styled, Window, div, prelude::*, px};
use phoenix_api::rest::search::FilterKey;
use phoenix_backend::types::search::{SearchRequest, SortOrder};
use phoenix_host::AppHost;
use phoenix_ui_kit::tag::Tag as _;
use phoenix_ui_kit::tokens::{named, tk};
use phoenix_text::search_highlight::Highlighter;
use phoenix_theme::{generated::idx, z};

use crate::query as sq;

pub type GoPage<H> = std::rc::Rc<dyn Fn(&mut H, u32, &mut Context<H>)>;
pub type OnDmScope<H> = std::rc::Rc<dyn Fn(&mut H, bool, &mut Window, &mut Context<H>)>;
pub type OnSort<H> = std::rc::Rc<dyn Fn(&mut H, SortOrder, &mut Window, &mut Context<H>)>;

pub fn results_width() -> gpui::Pixels {
    px(WIDTH)
}

pub const WIDTH: f32 = 418.;

pub fn quote(v: &str) -> String {
    if v.contains(' ') { format!("\"{v}\"") } else { v.to_owned() }
}

pub fn strip_in(q: &str) -> String {
    let local = sq::token(FilterKey::In);
    let mut out = strip_key(q, "in:");
    if local != "in:" {
        out = strip_key(&out, &local);
    }
    out
}

pub fn strip_key(q: &str, key: &str) -> String {
    let mut out = String::new();
    let mut rest = q;
    let n = key.len();
    while let Some(i) = rest.find(key) {
        let at_word = i == 0 || rest[..i].ends_with(' ');
        if !at_word {
            out.push_str(&rest[..i + n]);
            rest = &rest[i + n..];
            continue;
        }
        out.push_str(&rest[..i]);
        let v = rest[i + n..].trim_start();
        let end = if let Some(stripped) = v.strip_prefix('"') { stripped.find('"').map_or(v.len(), |e| e + 2) } else { v.find(' ').unwrap_or(v.len()) };
        rest = &v[end..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub const INDEX_RETRIES: u32 = 5;

pub fn indexing_text(req: &SearchRequest) -> SharedString {
    if req.all_dms {
        phoenix_i18n::t!("search.indexing_dms")
    } else if req.guild.is_some() {
        phoenix_i18n::t!("search.indexing_guild")
    } else {
        phoenix_i18n::t!("search.indexing_dm")
    }
}

pub fn highlight_plain(text: SharedString, hl: &Highlighter) -> gpui::StyledText {
    let style = gpui::HighlightStyle { background_color: Some(gpui::rgba(phoenix_text::search_highlight::HIGHLIGHT_RGBA).into()), ..Default::default() };
    let ranges = hl.ranges(&text);
    gpui::StyledText::new(text).with_highlights(ranges.into_iter().map(|r| (r, style)))
}

pub fn group_digits(n: u32) -> String {
    let sep = if phoenix_i18n::locale() == "en" { ',' } else { '\u{202f}' };
    let d = n.to_string();
    let mut out = String::new();
    for (i, ch) in d.chars().enumerate() {
        if i > 0 && (d.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(ch);
    }
    out
}

pub fn page_items(cur: u32, last: u32) -> Vec<Option<u32>> {
    let mut want: Vec<u32> = vec![1, last, cur.saturating_sub(1).max(1), cur, (cur + 1).min(last)];
    if cur <= 2 {
        want.push(3.min(last));
    }
    if cur + 1 >= last {
        want.push(last.saturating_sub(2).max(1));
    }
    want.sort_unstable();
    want.dedup();
    let mut out = Vec::new();
    let mut prev = 0;
    for p in want {
        if p > prev + 1 {
            out.push(None);
        }
        out.push(Some(p));
        prev = p;
    }
    out
}

pub fn sm_secondary(id: &'static str, glyph: &str, label: SharedString) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(z(32.))
        .px(z(12.))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
        .hover(|s| s.bg(tk(idx::BACKGROUND_MOD_NORMAL)))
        .flex()
        .items_center()
        .gap(z(4.))
        .cursor_pointer()
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(tk(idx::TEXT_STRONG))
        .node("button", || id.into())
        .child(named(glyph, 16., tk(idx::TEXT_STRONG)))
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || label.clone()))
        .child(label)
}

pub fn header_name(name: SharedString, hl: &Highlighter) -> AnyElement {
    let emoji: Vec<_> = phoenix_text::richtext::emoji_ranges(&name).into_iter().map(|(r, _)| r).filter(|r| !name[r.clone()].starts_with('<')).collect();
    if emoji.is_empty() {
        return highlight_plain(name, hl).into_any_element();
    }
    let size = 22. * phoenix_theme::zoom();
    let mut row = div().flex().items_center().min_w_0().overflow_hidden().whitespace_nowrap();
    let mut at = 0;
    for r in emoji {
        if r.start > at {
            row = row.child(div().flex_none().child(highlight_plain(name[at..r.start].to_string().into(), hl)));
        }
        row = row.child(div().flex_none().mx(px(1.)).child(phoenix_media::emoji::emoji_element(&name[r.clone()], size)));
        at = r.end;
    }
    if at < name.len() {
        row = row.child(div().min_w_0().truncate().child(highlight_plain(name[at..].to_string().into(), hl)));
    }
    row.into_any_element()
}

pub fn empty_state(text: SharedString, error: bool) -> gpui::Div {
    div().min_h(z(600.)).p(z(20.)).flex().items_center().justify_center().child(
        div()
            .w(z(280.))
            .pb(z(40.))
            .flex()
            .flex_col()
            .items_center()
            .gap(z(40.))
            .child(
                div()
                    .size(z(160.))
                    .rounded_full()
                    .border_1()
                    .border_color(tk(idx::BORDER_SUBTLE))
                    .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(named(if error { "warning" } else { "search" }, 72., tk(if error { idx::TEXT_FEEDBACK_CRITICAL } else { idx::TEXT_MUTED }))),
            )
            .child(
                div()
                    .text_center()
                    .text_size(z(16.))
                    .line_height(z(24.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tk(if error { idx::TEXT_FEEDBACK_CRITICAL } else { idx::TEXT_DEFAULT }))
                    .child(text),
            ),
    )
}

pub fn pager_with<H: AppHost>(cur: u32, pages: u32, go: GoPage<H>, cx: &mut Context<H>) -> gpui::Div {
    let caret = |next: bool| {
        let g = named("chevron-right", 16., tk(idx::TEXT_STRONG));
        if next { g } else { g.with_transformation(gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI))) }
    };
    let end = |id: &'static str, label: SharedString, next: bool, enabled: bool| {
        div()
            .id(id)
            .h(z(40.))
            .when(next, |d| d.pl(z(12.)).pr(z(8.)))
            .when(!next, |d| d.pl(z(8.)).pr(z(12.)))
            .rounded(z(8.))
            .flex()
            .items_center()
            .gap(z(4.))
            .text_size(z(16.))
            .line_height(z(18.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(tk(idx::TEXT_STRONG))
            .when(!enabled, |d| d.opacity(0.5))
            .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(tk(idx::BACKGROUND_MOD_SUBTLE))))
            .when(!next, |d| d.child(caret(false)))
            .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || label.clone()))
            .child(label)
            .when(next, |d| d.child(caret(true)))
    };
    let mut nav = div().flex().items_center().gap(z(8.));
    let mut prev = end("search-prev", phoenix_i18n::t!("search.prev_page"), false, cur > 1);
    if cur > 1 {
        let go = go.clone();
        prev = prev.on_click(cx.listener(move |a, _, _, cx| go(a, cur - 1, cx)));
    }
    nav = nav.child(prev);
    for (k, item) in page_items(cur, pages).into_iter().enumerate() {
        nav = nav.child(match item {
            None => div()
                .id(("search-page-gap", k))
                .w(z(28.))
                .flex()
                .justify_center()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tk(idx::TEXT_DEFAULT))
                .child("…"),
            Some(p) => {
                let on = p == cur;
                div()
                    .id(("search-page", p as usize))
                    .h(z(28.))
                    .min_w(z(28.))
                    .px(z(6.))
                    .rounded(z(14.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(z(16.))
                    .line_height(z(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(on, |d| d.bg(tk(idx::BRAND_500)).text_color(tk(idx::WHITE)))
                    .when(!on, |d| {
                        let go = go.clone();
                        d.text_color(tk(idx::TEXT_STRONG)).cursor_pointer().hover(|s| s.bg(tk(idx::BACKGROUND_MOD_SUBTLE))).on_click(cx.listener(move |a, _, _, cx| go(a, p, cx)))
                    })
                    .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("a11y.page_n", n = p)))
                    .when(phoenix_ui_kit::a11y::on(), |d| d.aria_selected(on))
                    .child(p.to_string())
            }
        });
    }
    let mut next = end("search-next", phoenix_i18n::t!("common.next"), true, cur < pages);
    if cur < pages {
        next = next.on_click(cx.listener(move |a, _, _, cx| go(a, cur + 1, cx)));
    }
    nav = nav.child(next);
    div().flex_none().h(z(56.)).px(z(16.)).flex().items_center().justify_center().child(nav)
}

pub fn icon_secondary(id: &'static str, glyph: &str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(z(32.))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
        .hover(|s| s.bg(tk(idx::BACKGROUND_MOD_NORMAL)))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .node("button", || id.into())
        .child(named(glyph, 16., tk(idx::TEXT_STRONG)))
}

pub fn dm_popover<H: AppHost>(all: bool, on_pick: OnDmScope<H>, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let row = |key: &'static str, on: bool, value: bool, cx: &mut Context<H>| {
        let on_pick = on_pick.clone();
        div()
            .id(key)
            .h(z(36.))
            .p(z(8.))
            .rounded(z(2.))
            .flex()
            .items_center()
            .justify_between()
            .cursor_pointer()
            .hover(|s| s.bg(tk(idx::BACKGROUND_MOD_SUBTLE)))
            .on_click(cx.listener(move |a, _, w, cx| on_pick(a, value, w, cx)))
            .map(|d| if phoenix_ui_kit::a11y::on() { phoenix_ui_kit::a11y::check(d, gpui::Role::RadioButton, phoenix_i18n::t!(key), on) } else { d })
            .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_STRONG)).child(phoenix_i18n::t!(key)))
            .child(phoenix_ui_kit::controls::radio_indicator(on))
    };
    div()
        .id("search-dm-menu")
        .absolute()
        .top(z(47.))
        .right(z(16.))
        .w(z(237.))
        .p(z(8.))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGHER))
        .shadow(phoenix_ui_kit::shadow::popout_shadow())
        .occlude()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .h(z(36.))
                .p(z(8.))
                .flex()
                .items_center()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tk(idx::TEXT_MUTED))
                .child(phoenix_i18n::t!("search.dm_default")),
        )
        .child(row("search.dm_this", !all, false, cx))
        .child(row("search.dm_all", all, true, cx))
}

pub fn sort_popover<H: AppHost>(cur: SortOrder, on_pick: OnSort<H>, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let items = [(SortOrder::Newest, "search.newest"), (SortOrder::Oldest, "search.sort_date"), (SortOrder::Relevance, "search.relevance")];
    div()
        .id("search-sort-menu")
        .absolute()
        .top(z(47.))
        .right(z(16.))
        .w(z(144.))
        .py(z(8.))
        .pl(z(8.))
        .pr(z(8.))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGHER))
        .shadow(phoenix_ui_kit::shadow::popout_shadow())
        .occlude()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .children(items.into_iter().map(|(o, key)| {
            div()
                .id(key)
                .h(z(36.))
                .p(z(8.))
                .rounded(z(2.))
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .hover(|s| s.bg(tk(idx::BACKGROUND_MOD_SUBTLE)))
                .on_click({
                    let on_pick = on_pick.clone();
                    cx.listener(move |a, _, w, cx| on_pick(a, o, w, cx))
                })
                .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_STRONG)).child(phoenix_i18n::t!(key)))
                .map(|d| if phoenix_ui_kit::a11y::on() { phoenix_ui_kit::a11y::check(d, gpui::Role::RadioButton, phoenix_i18n::t!(key), o == cur) } else { d })
                .child(phoenix_ui_kit::controls::radio_indicator(o == cur))
        }))
}

#[derive(Debug, PartialEq)]
pub enum HistorySeg {
    Text(String),
    Filter { key: FilterKey, value: String },
}

pub fn history_segments(q: &str) -> Vec<HistorySeg> {
    let keys = sq::keys();
    let mut out: Vec<HistorySeg> = Vec::new();
    for word in q.split_whitespace() {
        let filter = word.split_once(':').filter(|(_, v)| !v.is_empty()).and_then(|(k, v)| keys.key(k).map(|k| (k, v)));
        if let Some((key, value)) = filter {
            out.push(HistorySeg::Filter { key, value: value.to_owned() });
        } else if let Some(HistorySeg::Text(t)) = out.last_mut() {
            t.push(' ');
            t.push_str(word);
        } else {
            out.push(HistorySeg::Text(word.to_owned()));
        }
    }
    out
}

pub fn option_row(id: (&'static str, usize)) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px(z(8.))
        .py(z(4.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
        .node("option", move || format!("{}-{}", id.0, id.1))
}

pub fn group_header(label: SharedString) -> gpui::Div {
    div()
        .px(z(8.))
        .py(z(4.))
        .flex()
        .items_center()
        .text_size(z(12.))
        .line_height(z(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tk(idx::TEXT_SUBTLE))
        .node_opt("heading", phoenix_ui_kit::tag::seq("search-group"))
        .child(div().flex_1().child(label))
}

pub const MIN_SEARCH_DATE: (i32, u32, u32) = (2015, 5, 15);

pub fn row_lead(glyph: &str) -> gpui::Svg {
    named(glyph, 20., tk(idx::TEXT_MUTED)).mr(z(8.))
}

pub fn two_line(label: AnyElement, sub: AnyElement) -> gpui::Div {
    div().flex().flex_col().min_w_0().child(label).child(sub)
}

pub fn text_14(weight: FontWeight, color: usize, s: impl Into<SharedString>) -> gpui::Div {
    div().text_size(z(14.)).line_height(z(18.)).font_weight(weight).text_color(tk(color)).child(s.into())
}

pub fn divider() -> gpui::Div {
    div().my(z(8.)).mx(z(-8.)).h(z(1.)).bg(tk(idx::BORDER_SUBTLE))
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn pager_pages() {
        assert_eq!(page_items(1, 164), vec![Some(1), Some(2), Some(3), None, Some(164)]);
        assert_eq!(page_items(2, 164), vec![Some(1), Some(2), Some(3), None, Some(164)]);
        assert_eq!(page_items(10, 164), vec![Some(1), None, Some(9), Some(10), Some(11), None, Some(164)]);
        assert_eq!(page_items(164, 164), vec![Some(1), None, Some(162), Some(163), Some(164)]);
        assert_eq!(page_items(1, 2), vec![Some(1), Some(2)]);
    }

    #[test]
    fn splits_filters_and_text() {
        assert_eq!(
            history_segments("hello world from:kasiopy has:image"),
            vec![
                HistorySeg::Text("hello world".into()),
                HistorySeg::Filter { key: FilterKey::From, value: "kasiopy".into() },
                HistorySeg::Filter { key: FilterKey::Has, value: "image".into() },
            ]
        );
        assert_eq!(history_segments("from:"), vec![HistorySeg::Text("from:".into())]);
    }

    #[test]
    fn strip_in_drops_channel_filters_only() {
        assert_eq!(strip_in("salut in:staar from:bob"), "salut from:bob");
        assert_eq!(strip_in("in:\"HG Team\" merci"), "merci");
        assert_eq!(strip_in("in: staar"), "");
        assert_eq!(strip_in("main:x"), "main:x");
        assert_eq!(quote("a b"), "\"a b\"");
    }
}

