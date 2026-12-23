use gpui::{AnyElement, App, FontWeight, IntoElement, SharedString, div, img, prelude::*};
use phoenix_model::{Embed, Id};
use phoenix_text::richtext::RichText;
use phoenix_theme::{Palette, c, fz, z, generated::idx};
use phoenix_ui_kit::tooltip::Tipped as _;

use crate::tk;

pub const THREAD_SIDEBAR_RESERVED_W: f32 = 315.;

pub static NOTICE_CLOSED: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());

pub static NOTICES_HIDDEN: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var_os("PHX_MOCK_NOTICE_CLOSED").is_some());

pub static LABEL_CX: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn discovery_label_probe() -> impl IntoElement {
    gpui::canvas(
        |b, _, _| {
            let cx = f32::from(b.origin.x) + f32::from(b.size.width) / 2.;
            LABEL_CX.store(cx.to_bits(), std::sync::atomic::Ordering::Relaxed);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

pub fn discovery_arrow() -> impl IntoElement {
    gpui::canvas(
        |_, _, _| {},
        |b, _, window, _| {
            let lcx = f32::from_bits(LABEL_CX.load(std::sync::atomic::Ordering::Relaxed));
            if lcx <= 0. {
                return;
            }
            let k = phoenix_theme::zoom();
            let (x0, y0) = (lcx - 8. * k, f32::from(b.origin.y) - 9. * k);
            let p = |x: f32, y: f32| gpui::point(gpui::px(x0 + x * k), gpui::px(y0 + y * k));
            let shape = |mut pb: gpui::PathBuilder, close: bool| {
                pb.move_to(p(0., 10.));
                pb.line_to(p(6., 2.9));
                pb.curve_to(p(10., 2.9), p(8., 0.7));
                pb.line_to(p(16., 10.));
                if close {
                    pb.close();
                }
                pb.build().ok()
            };
            for col in [tk(idx::BACKGROUND_BASE_LOWER), tk(idx::BACKGROUND_FEEDBACK_MOD_INFO)] {
                if let Some(path) = shape(gpui::PathBuilder::fill(), true) {
                    window.paint_path(path, col);
                }
            }
            if let Some(path) = shape(gpui::PathBuilder::stroke(gpui::px(k)), false) {
                window.paint_path(path, tk(idx::INLINENOTICE_BORDER_INFO));
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

pub const HDR_ICON: f32 = 20.;

pub fn msg_left() -> f32 {
    if phoenix_theme::font_scaled_down() { 72. * phoenix_theme::font_scale() } else { phoenix_theme::m::AVATAR + 2. * phoenix_theme::space::md() }
}

pub fn thread_spine(top: f32) -> gpui::Div {
    let mh = phoenix_theme::space::md();
    let av = msg_avatar_size();
    div()
        .absolute()
        .left(z(mh + av / 2. - 1.))
        .top(fz(top))
        .bottom(z(29.))
        .w(z(msg_left() - mh - av / 2. - 4.))
        .border_l_2()
        .border_b_2()
        .rounded_bl(z(8.))
        .border_color(tk(idx::SPINE_DEFAULT))
}

pub fn msg_avatar_size() -> f32 {
    msg_avatar()
}

pub fn msg_avatar() -> f32 {
    if phoenix_theme::font_scaled_down() { 40. * phoenix_theme::font_scale() } else { phoenix_theme::m::AVATAR }
}

thread_local! {
    pub static HEADER_W: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
}

pub fn width_probe(cell: &'static std::thread::LocalKey<std::cell::Cell<f32>>) -> impl IntoElement {
    gpui::canvas(
        move |b, w, _| {
            let nw = f32::from(b.size.width);
            if (cell.with(|c| c.replace(nw)) - nw).abs() > 0.5 {
                w.on_next_frame(|w, _| w.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

pub fn header_search_w(pad_start: f32) -> f32 {
    let w = HEADER_W.with(std::cell::Cell::get);
    if w <= 0. { 244. } else { (w - pad_start - 8. - 320.).clamp(64., 244.) }
}

pub fn day_divider(label: SharedString) -> gpui::Div {
    dated_divider(label, false)
}

pub fn dated_divider(label: SharedString, unread: bool) -> gpui::Div {
    let line = if unread { idx::BACKGROUND_FEEDBACK_NOTIFICATION } else { idx::BORDER_SUBTLE };
    div()
        .ml(z(16.))
        .mr(z(14.))
        .mt(z(24.))
        .mb(z(8.))
        .h(z(1.))
        .bg(tk(line))
        .relative()
        .flex()
        .justify_center()
        .items_center()
        .when(unread, |d| d.child(unread_end_cap()))
        .child(
            div()
                .bg(tk(idx::BACKGROUND_BASE_LOWER))
                .rounded(z(8.))
                .mt(z(-1.))
                .px(z(4.))
                .py(z(2.))
                .text_size(z(12.))
                .line_height(z(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tk(if unread { idx::BACKGROUND_FEEDBACK_NOTIFICATION } else { idx::TEXT_MUTED }))
                .child(label),
        )
}

pub fn server_tag_chip(tag: &(SharedString, Option<SharedString>), in_reply: bool) -> gpui::Div {
    div()
        .flex_none()
        .ml(z(if in_reply { 2. } else { 6. }))
        .when(in_reply, |d| d.mr(z(4.)))
        .h(z(15.))
        .px(z(4.))
        .rounded(z(4.))
        .bg(tk(idx::BACKGROUND_MOD_STRONG))
        .flex()
        .items_center()
        .gap(z(2.))
        .text_size(fz(11.52))
        .line_height(z(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tk(idx::TEXT_DEFAULT))
        .when_some(tag.1.clone(), |d, u| d.child(img(u).size(z(if in_reply { 12. } else { 14. })).flex_none()))
        .child(tag.0.clone())
}

pub fn role_icon((url, name): (SharedString, SharedString)) -> gpui::Div {
    div().flex_none().size(z(20.)).ml(z(4.)).child(img(url).size_full().object_fit(gpui::ObjectFit::Contain)).tip(name)
}

pub fn new_member_badge(id: Id) -> gpui::Stateful<gpui::Div> {
    div()
        .id(("new-member", id.0))
        .flex_none()
        .size(z(20.))
        .ml(z(4.))
        .mt(z(1.))
        .cursor_pointer()
        .child(gpui::svg().path(phoenix_theme::icons::path("new-user")).size_full().text_color(tk(idx::TEXT_FEEDBACK_POSITIVE)))
        .tip(phoenix_i18n::t!("chat.new_member"))
}

pub fn silent_badge(id: Id) -> gpui::Stateful<gpui::Div> {
    div()
        .id(("silent-message", id.0))
        .flex_none()
        .size(z(16.))
        .ml(z(4.))
        .child(gpui::svg().path(phoenix_theme::icons::path("bell-z")).size_full().text_color(tk(idx::TEXT_MUTED)))
        .tip(phoenix_i18n::t!("chat.silent_message"))
}

pub fn row_wrapper() -> gpui::Div {
    div().w_full().flex().flex_col()
}

pub fn text_width(cx: &App, font: &gpui::Font, size: gpui::Pixels, s: &str) -> f32 {
    let ts = cx.text_system();
    let id = ts.resolve_font(font);
    s.chars().map(|ch| ts.advance(id, size, ch).map(|a| f32::from(a.width)).unwrap_or(0.)).sum()
}

thread_local! {
    pub static COMPACT_HEADER_W: std::cell::RefCell<std::collections::HashMap<u64, f32>> = std::cell::RefCell::new(Default::default());
}

pub fn compact_header_probe(id: Id) -> impl IntoElement {
    gpui::canvas(
        move |b, w, _| {
            let nw = f32::from(b.size.width);
            let old = COMPACT_HEADER_W.with_borrow_mut(|m| m.insert(id.0, nw));
            if old.is_none_or(|o| (o - nw).abs() > 0.5) {
                w.on_next_frame(|w, _| w.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

pub fn compact_header_measured(id: Id, left: f32) -> Option<f32> {
    let w = COMPACT_HEADER_W.with_borrow(|m| m.get(&id.0).copied())?;
    Some((f32::from(z(left)) + w + f32::from(z(4.)) - f32::from(fz(80.))).max(0.))
}

pub fn compact_header_overflow(time: &str, name: &str, compact_avatars: bool, bot: bool, tag: Option<&str>, left: f32, cx: &App) -> f32 {
    let mut name_font = phoenix_text::richtext::ui_font();
    name_font.weight = FontWeight::MEDIUM;
    let mut w = text_width(cx, &phoenix_text::richtext::ui_font(), fz(11.), time) + f32::from(fz(4.));
    if compact_avatars {
        w += f32::from(fz(16. + 1.6 + 4.));
    }
    w += text_width(cx, &name_font, fz(16.), name);
    if bot {
        let mut f = name_font.clone();
        f.weight = FontWeight::SEMIBOLD;
        w += text_width(cx, &f, z(12.8), "APP") + f32::from(z(12.8));
    }
    if let Some(tg) = tag {
        let mut f = name_font.clone();
        f.weight = FontWeight::SEMIBOLD;
        w += text_width(cx, &f, fz(11.52), tg) + f32::from(z(14.));
    }
    w += f32::from(z(4.));
    (f32::from(z(left)) + w - f32::from(fz(80.))).max(0.)
}

type IndentKey = (u64, usize, u32, u32);

struct Indent {
    source: SharedString,
    text: SharedString,
    lead: Vec<gpui::TextRun>,
    shift: usize,
}

thread_local! {
    static INDENTS: std::cell::RefCell<std::collections::HashMap<IndentKey, Indent>> = std::cell::RefCell::new(Default::default());
}

const INDENTS_CAP: usize = 4_096;

pub fn indent_rich_cached(msg: Id, block: usize, t: &RichText, width: f32, cx: &App) -> RichText {
    if width <= 0. {
        return t.clone();
    }
    let key = (msg.0, block, width.to_bits(), phoenix_theme::style_generation());
    let hit = INDENTS.with_borrow(|c| c.get(&key).filter(|i| i.source == t.text).map(|i| apply_indent(t, i.text.clone(), i.lead.clone(), i.shift)));
    if let Some(out) = hit {
        return out;
    }
    let Some(built) = build_indent(t, width, cx) else { return t.clone() };
    let out = apply_indent(t, built.text.clone(), built.lead.clone(), built.shift);
    INDENTS.with_borrow_mut(|c| {
        if c.len() >= INDENTS_CAP {
            c.clear();
        }
        c.insert(key, built);
    });
    out
}

fn build_indent(t: &RichText, width: f32, cx: &App) -> Option<Indent> {
    const SP: char = '\u{a0}';
    let font = phoenix_text::richtext::ui_font();
    let mut wide = font.clone();
    wide.style = gpui::FontStyle::Italic;
    let a = text_width(cx, &font, fz(16.), "\u{a0}");
    let b = text_width(cx, &wide, fz(16.), "\u{a0}");
    if a <= 0. {
        return None;
    }
    let (regular, italic) = indent_split(width, a, b);
    let prefix: String = std::iter::repeat_n(SP, regular + italic).collect();
    let shift = prefix.len();
    let cut = regular * SP.len_utf8();
    let run = |len: usize, font: gpui::Font| gpui::TextRun { len, font, color: gpui::transparent_black(), background_color: None, underline: None, strikethrough: None };
    let mut lead = Vec::with_capacity(2);
    if regular > 0 {
        lead.push(run(cut, font));
    }
    if italic > 0 {
        lead.push(run(shift - cut, wide));
    }
    Some(Indent { source: t.text.clone(), text: format!("{prefix}{}", t.text).into(), lead, shift })
}

fn apply_indent(t: &RichText, text: SharedString, mut lead: Vec<gpui::TextRun>, shift: usize) -> RichText {
    lead.extend(t.runs.iter().cloned());
    let move_by = |r: &std::ops::Range<usize>| r.start + shift..r.end + shift;
    RichText {
        text,
        runs: lead,
        click_ranges: t.click_ranges.iter().map(move_by).collect(),
        click_targets: t.click_targets.clone(),
        emoji: t.emoji.iter().map(|(r, e)| (move_by(r), e.clone())).collect(),
    }
}

pub fn indent_split(width: f32, a: f32, b: f32) -> (usize, usize) {
    let n = (width / a).floor().max(0.);
    let rem = width - n * a;
    let d = b - a;
    let k = if d > 0.01 { (rem / d).round().min(n) } else { 0. };
    let err = (rem - k * d).abs();
    if err > (a - rem).abs() {
        return ((n as usize) + 1, 0);
    }
    ((n - k) as usize, k as usize)
}

pub fn with_edited(t: &RichText) -> (SharedString, Vec<gpui::TextRun>) {
    let mut text = t.text.to_string();
    text.push_str(&phoenix_i18n::t!("chat.edited_suffix"));
    let mut runs = t.runs.clone();
    runs.push(gpui::TextRun {
        len: phoenix_i18n::t!("chat.edited_suffix").len(),
        font: edited_font(),
        color: gpui::transparent_black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    });
    (text.into(), runs)
}

pub fn edited_font() -> gpui::Font {
    let mut f = phoenix_text::richtext::ui_font();
    f.weight = FontWeight::NORMAL;
    f
}

pub fn edited_gap() -> usize {
    let s = phoenix_i18n::t!("chat.edited_suffix");
    s.len() - s.trim_start().len()
}

pub fn image_label(filename: &SharedString) -> SharedString {
    if filename.is_empty() { phoenix_i18n::t!("a11y.image") } else { filename.clone() }
}

pub fn media_image(url: &str, original: SharedString, filename: SharedString, size_o: (u32, u32), size: (f32, f32)) -> gpui::Stateful<gpui::Img> {
    media_image_with(url, original, filename, size_o, size, false)
}

pub fn media_image_with(
    url: &str,
    original: SharedString,
    filename: SharedString,
    (ow, oh): (u32, u32),
    (w, h): (f32, f32),
    still: bool,
) -> gpui::Stateful<gpui::Img> {
    let animated = phoenix_media::is_animated(url) || phoenix_media::is_animated(&filename) || phoenix_media::is_animated(&original);
    let (width, height) = (phoenix_media::device_px(w), phoenix_media::device_px(h));
    let (src, fallbacks) = if animated {
        let mut sources = phoenix_media::gif_image_sources(url, &original, width, height, !still).into_iter();
        (sources.next().expect("GIF preview source"), sources.collect())
    } else {
        (phoenix_media::resized(url, width, height), Vec::new())
    };
    let viewer = phoenix_media::ViewerImage {
        url: { let (vw, vh) = phoenix_media::viewer_size(ow, oh); if animated { phoenix_media::gif_preview(url, vw, vh, true) } else { phoenix_media::resized(url, vw, vh) } },
        original: if original.is_empty() { url.to_owned().into() } else { original },
        filename,
        width: ow,
        height: oh,
        author: phoenix_media::current_author(),
        video: None,
    };
    let mut im = img(src.clone());
    if let Some(cache) = phoenix_media::lru::chat() {
        im = im.image_cache(&cache);
    }
    im.id(gpui::ElementId::Name(src))
        .w(z(w))
        .max_w_full()
        .aspect_ratio(w / h.max(1.))
        .rounded(z(8.))
        .object_fit(if ow == 0 || oh == 0 { gpui::ObjectFit::Contain } else { gpui::ObjectFit::Cover })
        .cursor_pointer()
        .with_loading(|| div().size_full().rounded(z(8.)).bg(tk(idx::BACKGROUND_MOD_NORMAL)).into_any_element())
        .with_fallback(move || gif_image_fallback(&fallbacks, animated))
        .on_click(move |_, _, cx| phoenix_media::open_viewer(viewer.clone(), cx))
}

pub fn gif_image_fallback(sources: &[SharedString], animated: bool) -> AnyElement {
    let Some((src, remaining)) = sources.split_first() else {
        return div()
            .size_full()
            .rounded(z(8.))
            .bg(tk(idx::BACKGROUND_MOD_NORMAL))
            .when(animated, |d| d.flex().items_center().justify_center().text_size(z(13.)).text_color(tk(idx::TEXT_MUTED)).child(phoenix_i18n::t!("picker.gifs_unavailable")))
            .into_any_element();
    };
    let mut image = img(src.clone());
    if let Some(cache) = phoenix_media::lru::chat() {
        image = image.image_cache(&cache);
    }
    let remaining = remaining.to_vec();
    image.id(phoenix_media::anim_id(src))
        .size_full()
        .rounded(z(8.))
        .with_fallback(move || gif_image_fallback(&remaining, animated))
        .into_any_element()
}

pub fn spoiler_pill(group: SharedString) -> gpui::Div {
    div()
        .px(z(12.))
        .py(z(8.))
        .rounded(z(20.))
        .bg(tk(idx::SPOILER_WARNING_BACKGROUND_COLOR))
        .text_size(z(15.))
        .line_height(z(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tk(idx::SPOILER_WARNING_TEXT_COLOR))
        .group_hover(group, |s| s.bg(tk(idx::SPOILER_WARNING_BACKGROUND_COLOR_HOVER)).text_color(tk(idx::SPOILER_WARNING_TEXT_COLOR_HOVER)))
        .child(letter_spaced(&phoenix_i18n::t!("chat.spoiler").to_uppercase(), 0.5))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obscure {
    Spoiler,
    Harm,
    Pending,
}

impl Obscure {
    pub fn of(harm: bool, pending: bool) -> Self {
        if harm {
            Obscure::Harm
        } else if pending {
            Obscure::Pending
        } else {
            Obscure::Spoiler
        }
    }
}

pub fn obscure_label(group: SharedString, kind: Obscure, single: bool) -> AnyElement {
    match kind {
        Obscure::Spoiler => return spoiler_pill(group).into_any_element(),
        Obscure::Pending => return div().into_any_element(),
        Obscure::Harm => {}
    }
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(z(8.))
        .child(gpui::svg().path(phoenix_theme::icons::path("media-nsfw")).size(z(24.)).flex_none().text_color(gpui::white()))
        .when(single, |d| d.child(div().text_size(z(14.)).line_height(z(18.)).text_color(tk(idx::TEXT_OVERLAY_LIGHT)).child(phoenix_i18n::t!("chat.sensitive_content"))))
        .into_any_element()
}

pub fn letter_spaced(text: &str, spacing: f32) -> gpui::Div {
    div().flex_none().letter_spacing(z(spacing)).child(SharedString::from(text.to_owned()))
}

pub const SPOILER_BLUR: f32 = 44.;

pub fn spoiler_blur(url: &str, video: bool, (w, h): (f32, f32)) -> SharedString {
    let (tw, th) = (((w / 24.) as u32).max(2), ((h / 24.) as u32).max(2));
    if video { phoenix_media::video_poster(url, tw, th) } else { phoenix_media::resized(url, tw, th) }
}

pub fn spoiler_cover(key: SharedString, url: &str, video: bool, (w, h): (f32, f32), kind: Obscure, cx: &App) -> Option<AnyElement> {
    if phoenix_media::is_revealed(&key, cx) {
        return None;
    }
    let tiny = spoiler_blur(url, video, (w, h));
    Some(
        phoenix_ui_kit::a11y::named(div().id(gpui::ElementId::Name(format!("spoiler-{key}").into())), gpui::Role::Button, || match kind { Obscure::Spoiler => phoenix_i18n::t!("tts.spoiler"), Obscure::Harm | Obscure::Pending => phoenix_i18n::t!("chat.sensitive_content") })
            .relative()
            .w(z(w))
            .h(z(h))
            .rounded(z(8.))
            .overflow_hidden()
            .cursor_pointer()
            .bg(tk(idx::SPOILER_BACKGROUND_COLOR_HIDDEN))
            .group("spoiler-cover")
            .child(img(tiny).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover).filter_blur(z(SPOILER_BLUR)))
            .child(div().absolute().inset_0().flex().items_center().justify_center().child(obscure_label("spoiler-cover".into(), kind, true)))
            .on_click(move |_, _, cx| phoenix_media::reveal(key.clone(), cx))
            .into_any_element(),
    )
}

pub fn still_sticker(u: SharedString, fmt: phoenix_media::StickerFormat) -> SharedString {
    let animated = matches!(fmt, phoenix_media::StickerFormat::Apng | phoenix_media::StickerFormat::Gif);
    if !animated || phoenix_media::sticker_plays(&u) || !u.contains("media.discordapp.net") {
        return u;
    }
    if u.contains("&animated=true") {
        return u.replace("&animated=true", "").into();
    }
    let sep = if u.contains('?') { '&' } else { '?' };
    format!("{u}{sep}passthrough=false").into()
}

pub fn sticker_name(name: SharedString) -> AnyElement {
    div()
        .px(z(8.))
        .py(z(4.))
        .rounded(z(4.))
        .bg(c(Palette::BG_SECONDARY))
        .text_size(z(14.))
        .text_color(c(Palette::TEXT_MUTED))
        .child(phoenix_i18n::t!("chat.sticker", name = name))
        .into_any_element()
}

pub const EMBED_EMOJI: f32 = 18.;

pub fn embed_emoji_px(heading: bool, size: f32) -> f32 {
    if heading { (size + 2.) * 1.375 } else { EMBED_EMOJI }
}

pub fn embed_key(src: &str, salt: u64) -> Id {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    src.hash(&mut h);
    salt.hash(&mut h);
    Id(h.finish() | (1 << 63))
}

pub fn is_direct_video(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    url.starts_with("https://") && [".mp4", ".webm", ".mov", ".m4v"].iter().any(|x| path.ends_with(x))
}

pub fn direct_video(e: &Embed) -> Option<phoenix_model::EmbedMedia> {
    e.video.clone().filter(|v| e.kind.as_deref() == Some("video") && is_direct_video(&v.url) && crate::video_player::supported())
}

pub fn attachment_favorite(a: &phoenix_model::Attachment) -> Option<phoenix_api::rest::frecency::NewFavoriteGif> {
    if a.kind != phoenix_model::AttachmentKind::Image || a.width == 0 || a.height == 0 {
        return None;
    }
    let animated = animated_attachment(&a.url) || animated_attachment(&a.original) || animated_attachment(&a.filename);
    if !animated {
        return None;
    }
    Some(phoenix_api::rest::frecency::NewFavoriteGif {
        url: if a.original.is_empty() { a.url.to_string() } else { a.original.to_string() },
        src: a.url.to_string(),
        gif_src: None,
        width: a.width,
        height: a.height,
        format: phoenix_api::rest::frecency::GIF_FORMAT_IMAGE,
    })
}

pub fn embed_favorite(e: &Embed) -> Option<phoenix_api::rest::frecency::NewFavoriteGif> {
    let gifv = e.kind.as_deref() == Some("gifv");
    let (m, is_video) = if gifv {
        match e.video.as_ref() {
            Some(v) => (v, true),
            None => (e.image.as_ref().or(e.thumbnail.as_ref())?, false),
        }
    } else if let Some(img) = e.image.as_ref() {
        (img, false)
    } else if let Some(th) = e.thumbnail.as_ref() {
        (th, false)
    } else {
        (e.video.as_ref()?, true)
    };
    let animated = gifv || animated_attachment(&m.url) || e.url.as_deref().is_some_and(animated_attachment);
    let (width, height) = [(m.width, m.height)]
        .into_iter()
        .chain(e.thumbnail.as_ref().map(|t| (t.width, t.height)))
        .chain(e.image.as_ref().map(|i| (i.width, i.height)))
        .find(|&(w, h)| w > 0 && h > 0)?;
    if !animated {
        return None;
    }
    let gif_src = e.thumbnail.as_ref().filter(|_| e.provider.as_deref() == Some("Klipy")).map(|t| t.url.to_string());
    Some(phoenix_api::rest::frecency::NewFavoriteGif {
        url: e.url.as_ref().filter(|u| !u.is_empty()).unwrap_or(&m.url).to_string(),
        src: m.url.to_string(),
        gif_src,
        width,
        height,
        format: if is_video { phoenix_api::rest::frecency::GIF_FORMAT_VIDEO } else { phoenix_api::rest::frecency::GIF_FORMAT_IMAGE },
    })
}

pub fn flash_overlay(id: Id) -> AnyElement {
    use gpui::AnimationExt;
    const IN: f32 = 600.;
    const OUT_AT: f32 = 2000.;
    const TOTAL: f32 = 2600.;
    let ease = phoenix_ui_kit::hover::cubic_bezier(0.25, 0.1, 0.25, 1.0);
    div()
        .absolute()
        .inset_0()
        .bg(tk(idx::MESSAGE_HIGHLIGHT_BACKGROUND_DEFAULT))
        .child(div().absolute().left_0().top_0().bottom_0().w(z(2.)).bg(tk(idx::TEXT_BRAND)))
        .with_animation(
            ("msg-flash", id.0),
            gpui::Animation::new(std::time::Duration::from_millis(TOTAL as u64)),
            move |d, t| {
                let ms = t * TOTAL;
                let o = if ms < IN {
                    let p = ms / IN;
                    let k = ((p % 0.4) / 0.2).min(2.);
                    let x = if k <= 1. { 1. - k } else { k - 1. };
                    let eio = phoenix_ui_kit::hover::cubic_bezier(0.42, 0., 0.58, 1.);
                    if p >= 0.8 { 1. } else { eio(x) }
                } else if ms < OUT_AT {
                    1.
                } else {
                    1. - ease((ms - OUT_AT) / (TOTAL - OUT_AT))
                };
                d.opacity(o)
            },
        )
        .into_any_element()
}

pub fn unread_end_cap() -> gpui::Div {
    let red = tk(idx::BACKGROUND_FEEDBACK_NOTIFICATION);
    div()
        .absolute()
        .right_0()
        .top(z(-7.))
        .h(z(13.))
        .pl(z(1.))
        .pr(z(4.))
        .rounded_r(z(4.))
        .bg(red)
        .text_size(z(10.))
        .line_height(z(9.))
        .font_weight(FontWeight::BOLD)
        .text_color(tk(idx::WHITE))
        .flex()
        .items_center()
        .justify_center()
        .child(gpui::svg().path(phoenix_theme::icons::path("chat/unread-cap")).absolute().left(z(-8.)).top_0().w(z(8.)).h(z(13.)).text_color(red))
        .child(phoenix_i18n::t!("chat.new").to_uppercase())
}

pub fn animated_attachment(url: &str) -> bool {
    let p = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    p.ends_with(".gif") || (url.contains("animated=true") && (p.ends_with(".webp") || p.ends_with(".avif")))
}

#[cfg(test)]
mod tests {
    use phoenix_api::rest::frecency::{GIF_FORMAT_IMAGE, GIF_FORMAT_VIDEO};
    use phoenix_model::{Attachment, AttachmentKind, Embed, EmbedMedia};

    use super::{attachment_favorite, embed_emoji_px, embed_favorite, indent_split};

    #[test]
    fn embed_emoji_are_18px_except_in_headings() {
        assert_eq!(embed_emoji_px(false, 14.), 18.);
        assert_eq!(embed_emoji_px(true, 14.), 16. * 1.375);
    }

    #[test]
    fn compact_indent_mixes_regular_and_italic_spaces_to_hit_the_width() {
        let (a, b) = (3.52, 3.84);
        for w in [0.5, 2., 10., 40., 57.3, 121.9] {
            let (r, i) = indent_split(w, a, b);
            let got = r as f32 * a + i as f32 * b;
            let bound = if w >= 40. { (b - a) / 2. + 1e-3 } else { a / 2. + 1e-3 };
            assert!((got - w).abs() <= bound, "{w}: {r}+{i} gives {got}");
        }
        assert_eq!(indent_split(0., a, b), (0, 0));
    }

    #[test]
    fn attachment_favorite_matches_single_gifs_and_animated_webp() {
        let gif = Attachment {
            kind: AttachmentKind::Image,
            filename: "cat.gif".into(),
            url: "https://media.discordapp.net/attachments/1/2/cat.gif?ex=1".into(),
            original: "https://cdn.discordapp.com/attachments/1/2/cat.gif?ex=1".into(),
            width: 320,
            height: 240,
            ..Default::default()
        };
        let fav = attachment_favorite(&gif).unwrap();
        assert_eq!(fav.url, "https://cdn.discordapp.com/attachments/1/2/cat.gif?ex=1");
        assert_eq!(fav.src, "https://media.discordapp.net/attachments/1/2/cat.gif?ex=1");
        assert_eq!(fav.format, GIF_FORMAT_IMAGE);

        let webp = Attachment {
            kind: AttachmentKind::Image,
            filename: "anim.webp".into(),
            url: "https://media.discordapp.net/attachments/1/2/anim.webp?animated=true".into(),
            width: 200,
            height: 200,
            ..Default::default()
        };
        assert!(attachment_favorite(&webp).is_some());

        let static_png = Attachment {
            kind: AttachmentKind::Image,
            filename: "pic.png".into(),
            url: "https://media.discordapp.net/attachments/1/2/pic.png".into(),
            width: 200,
            height: 200,
            ..Default::default()
        };
        assert!(attachment_favorite(&static_png).is_none());

        let video = Attachment { kind: AttachmentKind::Video, ..gif };
        assert!(attachment_favorite(&video).is_none());
    }

    #[test]
    fn embed_favorite_covers_thumbnail_image_embeds_and_gifv_fallbacks() {
        let direct_gif = Embed {
            kind: Some("image".into()),
            url: Some("https://i.imgur.com/cat.gif".into()),
            thumbnail: Some(EmbedMedia {
                url: "https://images-ext-1.discordapp.net/external/x/https/i.imgur.com/cat.gif".into(),
                width: 400,
                height: 300,
            }),
            ..Default::default()
        };
        let fav = embed_favorite(&direct_gif).unwrap();
        assert_eq!(fav.url, "https://i.imgur.com/cat.gif");
        assert_eq!(fav.format, GIF_FORMAT_IMAGE);
        assert_eq!((fav.width, fav.height), (400, 300));

        let gifv_zero_video = Embed {
            kind: Some("gifv".into()),
            url: Some("https://tenor.com/view/cat-1".into()),
            video: Some(EmbedMedia { url: "https://media.tenor.com/abcdeAAAPo/cat.mp4".into(), width: 0, height: 0 }),
            thumbnail: Some(EmbedMedia { url: "https://media.tenor.com/abcdeAAAAe/cat.png".into(), width: 498, height: 280 }),
            ..Default::default()
        };
        let fav = embed_favorite(&gifv_zero_video).unwrap();
        assert_eq!(fav.format, GIF_FORMAT_VIDEO);
        assert_eq!((fav.width, fav.height), (498, 280));

        let static_image = Embed {
            kind: Some("image".into()),
            url: Some("https://example.com/pic.png".into()),
            thumbnail: Some(EmbedMedia { url: "https://images-ext-1.discordapp.net/external/x/https/example.com/pic.png".into(), width: 400, height: 300 }),
            ..Default::default()
        };
        assert!(embed_favorite(&static_image).is_none());
    }
}
