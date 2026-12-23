use gpui::{AnyElement, FontWeight, SharedString, Window, div, img, prelude::*};
use phoenix_backend::types::commands::{ForumPost, ForumTag};
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};

pub const LOADING_OPACITY: [f32; 3] = [0.33, 1., 0.66];

thread_local! {
    pub static MORE_TAGS_ANCHOR: std::cell::Cell<gpui::Point<gpui::Pixels>> = const { std::cell::Cell::new(gpui::point(gpui::px(500.), gpui::px(300.))) };
}

pub fn tag_row_step(probe: (f32, f32, f32, bool), top: f32, right: f32, height: f32) -> (f32, f32, f32, bool) {
    let (left, row_top, max_right, overflow) = probe;
    if top - row_top > height {
        (left, row_top, max_right, true)
    } else {
        (left, row_top, max_right.max(right - left), overflow)
    }
}

pub fn probe(f: impl Fn(gpui::Bounds<gpui::Pixels>, &mut Window) + 'static) -> gpui::Canvas<()> {
    gpui::canvas(move |b, w, _| f(b, w), |_, _, _, _| {})
}

pub fn menu_group_label(t: SharedString) -> AnyElement {
    div().px(z(8.)).pt(z(6.)).pb(z(2.)).text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_MUTED))).child(t).into_any_element()
}

pub fn post_matches(p: &ForumPost, tags: &[ForumTag], q: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    let has = |s: &str| s.to_lowercase().contains(q);
    has(&p.title)
        || p.first_message.as_ref().is_some_and(|m| has(&m.content))
        || p.tags.iter().filter_map(|t| tags.iter().find(|x| x.id == *t)).any(|t| has(&t.name))
}

pub fn toggle_tag(applied: &[Id], tag: Id) -> Vec<Id> {
    if applied.contains(&tag) {
        return applied.iter().copied().filter(|t| *t != tag).collect();
    }
    let mut v = applied.to_vec();
    if v.len() < 5 {
        v.push(tag);
    }
    v
}

pub fn op_tag() -> gpui::Div {
    div()
        .flex_none()
        .ml(z(4.))
        .mt(z(2.5))
        .px(z(4.4))
        .h(z(15.))
        .rounded(z(4.))
        .bg(c(tok(idx::BRAND_260)))
        .flex()
        .items_center()
        .text_size(z(12.8))
        .line_height(z(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(tok(idx::BRAND_560)))
        .child(phoenix_i18n::t!("forum.op"))
}

pub fn snowflake_time(id: Id) -> i64 {
    (((id.0 >> 22) + 1_420_070_400_000) / 1000) as i64
}

pub fn ago(now: i64, ts: i64) -> String {
    phoenix_i18n::ago_short(now - ts).to_string()
}

pub fn counter_tip(remaining: i64) -> SharedString {
    match remaining {
        0 => phoenix_i18n::t!("forum.max_length"),
        r if r > 0 => phoenix_i18n::t!("forum.chars_left", count = r),
        _ => phoenix_i18n::t!("forum.too_long"),
    }
}

pub fn more_tags_button(id: &'static str) -> gpui::Stateful<gpui::Div> {
    phoenix_ui_kit::controls::button_sm(id, phoenix_i18n::t!("forum.more_tags"), phoenix_ui_kit::controls::BtnKind::Secondary)
        .flex_none()
        .px_0()
        .justify_start()
        .child(gpui::svg().path(phoenix_theme::icons::path("chevron")).size(z(16.)).flex_none().ml(z(4.)).text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT))))
        .child(probe(|b, _| MORE_TAGS_ANCHOR.with(|a| a.set(gpui::point(b.center().x, b.bottom())))).absolute().top_0().left_0().size_full())
}

pub fn fuzzy_match(query: &str, text: &str) -> bool {
    let mut chars = text.chars();
    query.chars().all(|q| chars.by_ref().any(|t| t == q))
}

pub fn icon_button(id: &'static str, icon: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(z(32.))
        .flex_none()
        .rounded(z(8.))
        .bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT)))
        .border_1()
        .border_color(c(tok(idx::CONTROL_SECONDARY_BORDER_DEFAULT)))
        .hover(|s| s.bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_HOVER))).border_color(c(tok(idx::CONTROL_SECONDARY_BORDER_HOVER))))
        .active(|s| s.bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_ACTIVE))).border_color(c(tok(idx::CONTROL_SECONDARY_BORDER_ACTIVE))))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(16.)).flex_none().text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT))))
}

pub fn tag_pill(t: &ForumTag, on: bool) -> gpui::Div {
    tag_pill_sized(t, on, false)
}

pub fn tag_pill_sized(t: &ForumTag, on: bool, small: bool) -> gpui::Div {
    div()
        .h(z(if small { 24. } else { 32. }))
        .px(z(if small { 8. } else { 12. }))
        .rounded(z(20.))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .flex()
        .flex_none()
        .items_center()
        .overflow_hidden()
        .text_size(z(if small { 12. } else { 14. }))
        .line_height(z(if small { 16. } else { 18. }))
        .font_weight(FontWeight::SEMIBOLD)
        .when(on, |d| d.border_color(c(tok(idx::BRAND_500))))
        .bg(c(tok(match (on, phoenix_theme::is_light()) {
            (true, true) => idx::BRAND_160,
            (true, false) => idx::BRAND_15A,
            _ => idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT,
        })))
        .text_color(c(tok(if on { idx::REACTION_TEXT_REACTED_DEFAULT } else { idx::CONTROL_SECONDARY_TEXT_DEFAULT })))
        .when_some(t.emoji.clone(), |d, e| d.child(div().mr(z(6.)).flex_none().child(phoenix_media::emoji::emoji_element(&e, if small { 12. } else { 14. }))))
        .child(div().whitespace_nowrap().child(t.name.clone()))
}

pub fn pill_states(d: gpui::Stateful<gpui::Div>, on: bool) -> gpui::Stateful<gpui::Div> {
    if on {
        return d.hover(|s| s.bg(c(tok(idx::OPACITY_BLURPLE_32)))).active(|s| s.bg(c(tok(idx::OPACITY_BLURPLE_12))));
    }
    d.hover(|s| s.bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_HOVER))))
        .active(|s| s.bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_ACTIVE))))
}

pub fn secondary_pill(d: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
    d.h(z(32.))
        .flex_none()
        .bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .hover(|s| s.bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_HOVER))))
        .active(|s| s.bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_ACTIVE))))
        .cursor_pointer()
        .flex()
        .items_center()
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
}

pub fn count_badge(n: usize) -> gpui::Div {
    div()
        .min_w(z(16.))
        .p(z(2.))
        .rounded_full()
        .bg(c(tok(idx::BRAND_500)))
        .flex()
        .items_center()
        .justify_center()
        .text_size(z(12.))
        .line_height(z(16.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(gpui::white())
        .child(n.to_string())
}

pub fn primary_sm(id: &'static str, label: SharedString, enabled: bool) -> gpui::Stateful<gpui::Div> {
    use idx::*;
    phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Button, || label.clone())
        .h(z(32.))
        .px(z(12.))
        .flex_none()
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(CONTROL_PRIMARY_BORDER_DEFAULT)))
        .bg(c(tok(CONTROL_PRIMARY_BACKGROUND_DEFAULT)))
        .flex()
        .items_center()
        .gap(z(4.))
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(CONTROL_PRIMARY_TEXT_DEFAULT)))
        .when(enabled, |d| {
            d.cursor_pointer()
                .hover(|s| s.bg(c(tok(CONTROL_PRIMARY_BACKGROUND_HOVER))).border_color(c(tok(CONTROL_PRIMARY_BORDER_HOVER))).text_color(c(tok(CONTROL_PRIMARY_TEXT_HOVER))))
                .active(|s| s.bg(c(tok(CONTROL_PRIMARY_BACKGROUND_ACTIVE))).border_color(c(tok(CONTROL_PRIMARY_BORDER_ACTIVE))).text_color(c(tok(CONTROL_PRIMARY_TEXT_ACTIVE))))
        })
        .when(!enabled, |d| d.opacity(0.5))
        .child(gpui::svg().path(phoenix_theme::icons::path("chat")).size(z(16.)).flex_none().text_color(c(tok(CONTROL_PRIMARY_TEXT_DEFAULT))))
        .child(label)
}

pub fn card_tag(t: &ForumTag) -> gpui::Div {
    div()
        .h(z(24.))
        .px(z(8.))
        .rounded(z(12.))
        .flex()
        .flex_none()
        .items_center()
        .gap(z(4.))
        .bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT)))
        .text_size(z(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT)))
        .when_some(t.emoji.clone(), |d, e| d.child(phoenix_media::emoji::emoji_element(&e, 14.)))
        .child(t.name.clone())
}

pub fn preview_text(s: &str) -> String {
    s.lines()
        .map(|l| {
            let l = l.trim_start();
            ["-# ", "### ", "## ", "# ", ">>> ", "> ", "- ", "* "].iter().find_map(|p| l.strip_prefix(p)).unwrap_or(l)
        })
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn new_messages(n: String) -> gpui::Div {
    div()
        .ml(z(4.))
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(tok(idx::TEXT_BRAND)))
        .child(format!("({})", phoenix_i18n::t!("forum.new_count", n = n)))
}

pub fn footer_time(now: i64, p: &ForumPost) -> String {
    if p.pinned {
        let ts = snowflake_time(p.thread);
        return chrono::DateTime::from_timestamp(ts, 0)
            .map(|d| phoenix_i18n::long_date(d.with_timezone(&chrono::Local).date_naive()))
            .unwrap_or_default();
    }
    let ts = snowflake_time(p.last_message.unwrap_or(p.thread));
    if now - ts > 30 * 86_400 { phoenix_i18n::t!("forum.over_30d").to_string() } else { ago(now, ts) }
}

pub fn default_emoji_token(id: Option<Id>, name: &str) -> String {
    match id {
        Some(id) => format!("<:{}:{}>", if name.is_empty() { "_" } else { name }, id.0),
        None => name.to_string(),
    }
}

pub fn grid_columns(width: f32) -> (usize, f32) {
    let n = if width <= 320. {
        1
    } else {
        let t = width / 450.;
        ((t + (width / 320. - t) / 2.).floor() as usize).max(1)
    };
    (n, ((width - 48. - 16. * (n as f32 - 1.)) / n as f32).max(0.))
}

pub fn grid_media_size(card: f32, ratio: f32) -> (f32, f32) {
    let w = card - 26.;
    (w, (w * ratio).ceil())
}

pub fn mosaic(n: usize, w: f32, h: f32) -> Vec<(f32, f32, f32, f32)> {
    let hw = ((w - 4.) / 2.).ceil();
    let hh = ((h - 4.) / 2.).ceil();
    match n {
        0 => Vec::new(),
        1 => vec![(0., 0., w, h)],
        2 => vec![(0., 0., hw, h), (hw + 4., 0., hw, h)],
        3 => vec![(0., 0., hw, h), (hw + 4., 0., hw, hh), (hw + 4., hh + 4., hw, hh)],
        _ => vec![(0., 0., hw, hh), (0., hh + 4., hw, hh), (hw + 4., 0., hw, hh), (hw + 4., hh + 4., hw, hh)],
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct MediaBadges {
    pub video: bool,
    pub gif: bool,
}

pub fn media_badge(path: &'static str, size: f32) -> gpui::Div {
    div()
        .flex()
        .rounded(z(4.))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
        .shadow(phoenix_ui_kit::shadow::low_shadow())
        .child(gpui::svg().path(phoenix_theme::icons::path(path)).size(z(size)).flex_none().text_color(c(tok(idx::TEXT_STRONG))))
}

pub fn media_mosaic(urls: &[SharedString], total: usize, w: f32, h: f32, keep_ratio: bool, badges: MediaBadges) -> gpui::Div {
    let frames = mosaic(urls.len().min(4), w, h);
    div()
        .relative()
        .ml(z(12.))
        .w(z(w))
        .h(z(h))
        .rounded(z(8.))
        .border_1()
        .border_color(gpui::transparent_black())
        .overflow_hidden()
        .children(urls.iter().zip(frames).map(|(u, (l, t, fw, fh))| {
            div()
                .absolute()
                .left(z(l))
                .top(z(t))
                .w(z(fw))
                .h(z(fh))
                .rounded(z(2.))
                .overflow_hidden()
                .when(keep_ratio, |d| {
                    d.child(img(u.clone()).absolute().left(z(-fw / 4.)).top(z(-fh / 4.)).w(z(fw * 1.5)).h(z(fh * 1.5)).object_fit(gpui::ObjectFit::Cover))
                        .child(crate::backdrop::blur(z(0.), z(4.)))
                        .child(div().absolute().inset_0().bg(gpui::rgba(0x1c1b25e6)))
                })
                .child(img(u.clone()).size_full().object_fit(if keep_ratio { gpui::ObjectFit::Contain } else { gpui::ObjectFit::Cover }))
        }))
        .when(badges.video || badges.gif, |d| {
            d.child(
                div()
                    .absolute()
                    .top(z(6.))
                    .left(z(6.))
                    .flex()
                    .flex_row_reverse()
                    .gap(z(8.))
                    .when(badges.video, |r| r.child(media_badge("play", 22.)))
                    .when(badges.gif, |r| r.child(media_badge("gif", 29.))),
            )
        })
        .when(total > 4, |d| {
            d.child(
                div()
                    .absolute()
                    .bottom(z(6.))
                    .right(z(6.))
                    .h(z(24.))
                    .px(z(4.))
                    .flex()
                    .items_center()
                    .gap(z(4.))
                    .rounded(z(4.))
                    .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
                    .shadow(phoenix_ui_kit::shadow::low_shadow())
                    .child(gpui::svg().path(phoenix_theme::icons::path("image")).size(z(16.)).flex_none().text_color(c(tok(idx::TEXT_DEFAULT))))
                    .child(
                        div()
                            .text_size(z(12.))
                            .line_height(z(16.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c(tok(idx::TEXT_DEFAULT)))
                            .child(format!("+{}", total - 4)),
                    ),
            )
        })
}

pub fn loading_rows(view_h: f32) -> usize {
    ((view_h - 200.) / 118.).round().max(0.) as usize
}

pub fn loading_card(row: usize) -> AnyElement {
    div()
        .flex_none()
        .h(z(102.))
        .mb(z(8.))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
        .opacity(LOADING_OPACITY[row % 3])
        .into_any_element()
}

pub fn follow_button(on_click: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static) -> gpui::Stateful<gpui::Div> {
    phoenix_ui_kit::a11y::named(div().id("announcement-follow"), gpui::Role::Button, || phoenix_i18n::t!("forum.follow")).flex_none().py(z(4.)).px(z(8.)).mr(z(8.)).on_click(move |_, w, cx| on_click(w, cx)).child(
        div()
            .h(z(32.))
            .px(z(12.))
            .rounded(z(8.))
            .bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT)))
            .border_1()
            .border_color(c(tok(idx::CONTROL_SECONDARY_BORDER_DEFAULT)))
            .hover(|s| s.bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_HOVER))))
            .cursor_pointer()
            .flex()
            .items_center()
            .text_size(z(14.))
            .line_height(z(18.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT)))
            .child(phoenix_i18n::t!("forum.follow")),
    )
}
