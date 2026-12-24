use gpui::{AnyElement, App, Entity, FontWeight, InteractiveText, IntoElement, ParentElement, SharedString, StyledText, Styled, div, img, prelude::*};
use phoenix_media as media;
use phoenix_model::{Attachment, AttachmentKind, Embed, Id};
use phoenix_text::richtext::{ClickTarget, RBlock, RichText};
use phoenix_theme::{Palette, c, fz, generated::idx, z};
use phoenix_ui_kit::icon::{Icon, icon};
use phoenix_ui_kit::tag::Tag as _;

use crate::host::ChatHost;
use crate::message_bits::embed_player;
use crate::row::{EMBED_EMOJI, Obscure, direct_video, embed_emoji_px, embed_favorite, embed_key, media_image, media_image_with, spoiler_cover, spoiler_pill, still_sticker, sticker_name};
use crate::{embed_rules, safety_notice, selection, tk, video_player};

pub const EMBED_STREAM_GROUP: &str = "embed-stream";

pub fn message_attachment<H: ChatHost>(a: &Attachment, entity: &Entity<H>, msg: phoenix_model::Id, i: usize, cx: &App) -> AnyElement {
    let node_id = phoenix_ui_kit::tag::id_for(|| format!("message-attachment-{}-{i}", msg.0));
    match (&a.kind, crate::panels::sticker_id(&a.url)) {
        (AttachmentKind::Sticker(fmt), Some(id)) => {
            let key: SharedString = format!("{}-{i}", msg.0).into();
            div().self_start().node_opt("sticker", node_id).child(H::sticker_wrap(entity, key, id, a.filename.clone(), *fmt, attachment::<H>(a, cx))).into_any_element()
        }
        _ => attachment_tagged::<H>(a, node_id, cx),
    }
}

pub fn attachment<H: ChatHost>(a: &Attachment, cx: &App) -> AnyElement {
    attachment_tagged::<H>(a, None, cx)
}

fn attachment_tagged<H: ChatHost>(a: &Attachment, node_id: Option<String>, cx: &App) -> AnyElement {
    let el = attachment_inner::<H>(a, node_id, cx);
    match (&a.kind, crate::panels::sticker_id(&a.url)) {
        (AttachmentKind::Sticker(_), Some(id)) => {
            let t = crate::panels::MenuItemTarget { sticker: true, id, image: Some(a.url.clone()), fav: None };
            div().on_mouse_down(gpui::MouseButton::Right, move |_, _, _| H::set_menu_item(t.clone())).child(el).into_any_element()
        }
        _ => el,
    }
}

fn attachment_inner<H: ChatHost>(a: &Attachment, node_id: Option<String>, cx: &App) -> AnyElement {
    let remote = crate::files::loadable(&a.url);
    let spoiler = a.obscured();
    let inline = H::inline_attachments();
    match a.kind {
        AttachmentKind::Sticker(media::StickerFormat::Lottie) if !a.url.is_empty() => {
            let name = a.filename.clone();
            let im = media::lottie::image(a.url.clone(), 200, !media::sticker_plays(&a.url))
                .id(gpui::ElementId::Name(a.url.clone()))
                .mt(z(4.))
                .size(z(160.))
                .object_fit(gpui::ObjectFit::Contain)
                .with_fallback(move || sticker_name(name.clone()));
            return media::sticker_hover(a.url.clone(), im).into_any_element();
        }
        AttachmentKind::Sticker(fmt) => {
            let name = a.filename.clone();
            let animated = matches!(fmt, media::StickerFormat::Apng | media::StickerFormat::Gif);
            return match media::sticker_url(0, fmt).and(Some(a.url.clone())).filter(|u| !u.is_empty()) {
                Some(u) => {
                    let im = img(still_sticker(u.clone(), fmt))
                        .id(media::anim_id(&u))
                        .mt(z(4.))
                        .size(z(160.))
                        .object_fit(gpui::ObjectFit::Contain)
                        .with_fallback(move || sticker_name(name.clone()));
                    if animated { media::sticker_hover(u, im).into_any_element() } else { im.into_any_element() }
                }
                None => div().mt(z(4.)).child(sticker_name(name)).into_any_element(),
            };
        }
        AttachmentKind::Image | AttachmentKind::Video if remote && inline => {
            let size = media::fit(a.width, a.height, media::MAX_W, media::MAX_H);
            if spoiler && let Some(cover) = spoiler_cover(a.url.clone(), &a.url, a.kind == AttachmentKind::Video, size, Obscure::of(a.harm_obscured(), a.scan_pending()), cx) {
                return div().mt(z(4.)).node_opt(if a.kind == AttachmentKind::Video { "video" } else { "image" }, node_id).child(cover).into_any_element();
            }
            if a.kind == AttachmentKind::Video {
                let alt = H::alt_description(a, false);
                let hover: SharedString = format!("mhover-{}", a.url).into();
                return div()
                    .mt(z(4.))
                    .w(z(size.0))
                    .max_w_full()
                    .relative()
                    .group(hover.clone())
                    .node_opt("video", node_id)
                    .child(crate::attach::video_card::<H>(a, size, cx))
                    .children(H::media_bar(a, hover, size.0, true, true))
                    .children(alt.map(|t| H::alt_video_badge(a.url.clone(), t, crate::attach::video_group(&a.url))))
                    .into_any_element();
            }
            let link = if a.original.is_empty() { a.url.clone() } else { a.original.clone() };
            let alt = H::alt_description(a, false);
            let hover: SharedString = format!("mhover-{}-{}", a.id.0, a.url).into();
            let fav = crate::row::attachment_favorite(a);
            let fav_id: SharedString = match node_id.as_deref() {
                Some(id) => format!("att-{id}").into(),
                None => format!("att-{}-{}", a.id.0, a.url).into(),
            };
            return div()
                .mt(z(4.))
                .w(z(size.0))
                .max_w_full()
                .relative()
                .group(hover.clone())
                .node_opt("image", node_id)
                .on_mouse_down(gpui::MouseButton::Right, move |_, _, _| H::set_menu_media(link.clone()))
                .child({
                    let gif = media::is_animated(&a.filename) || media::is_animated(&a.url) || media::is_animated(&a.original);
                    let still = gif && !media::gif_plays(&a.url);
                    let im = media_image_with(&a.url, a.original.clone(), a.filename.clone(), (a.width, a.height), size, still);
                    if gif {
                        let (w, h) = (media::device_px(size.0), media::device_px(size.1));
                        let source = |play: bool| media::gif_image_sources(&a.url, &a.original, w, h, play).into_iter().next();
                        let poster = if still { None } else { source(true).filter(|s| !media::lru::ready(s)).and_then(|_| source(false)) };
                        match poster {
                            Some(p) => {
                                let under = media::lru::cached(img(p)).absolute().top_0().left_0().size_full().rounded(z(8.)).object_fit(gpui::ObjectFit::Cover);
                                let im = im.with_loading(|| div().size_full().into_any_element());
                                media::gif_hover(a.url.clone(), div().relative().w(z(size.0)).max_w_full().child(under).child(phoenix_ui_kit::a11y::pressable(im, || crate::row::image_label(&a.filename)))).into_any_element()
                            }
                            None => media::gif_hover(a.url.clone(), phoenix_ui_kit::a11y::pressable(im, || crate::row::image_label(&a.filename))).into_any_element(),
                        }
                    } else {
                        phoenix_ui_kit::a11y::pressable(im, || crate::row::image_label(&a.filename)).into_any_element()
                    }
                })
                .children(alt.map(|t| H::alt_badge(a.url.clone(), t)))
                .when_some(fav, |d, g| d.child(H::gif_favorite(fav_id, g, hover.clone(), cx)))
                .children(H::media_bar(a, hover, size.0, true, true))
                .into_any_element();
        }
        AttachmentKind::Audio => {
            if let Some(meta) = a.voice.as_ref() {
                return crate::voice_message::player(&a.url, meta, cx);
            }
            let hover: SharedString = format!("mhover-{}", a.url).into();
            return div()
                .mt(z(4.))
                .w(z(432.))
                .max_w_full()
                .relative()
                .group(hover.clone())
                .node_opt("audio", node_id)
                .child(crate::attach::audio_card(a, cx))
                .children(H::media_bar(a, hover, 432., false, false))
                .into_any_element();
        }
        AttachmentKind::File if a.url.starts_with("https://") && inline && H::text_previewable(&a.filename) => {
            if let Some(el) = H::text_preview(a, cx) {
                return el;
            }
        }
        _ => {}
    }
    if a.is_image && inline {
        let (w, h) = media::fit(a.width, a.height, media::MAX_W, media::MAX_H);
        return div()
            .mt(z(4.))
            .w(z(w))
            .max_w_full()
            .aspect_ratio(w / h.max(1.))
            .rounded(z(8.))
            .bg(c(Palette::BG_SECONDARY))
            .node_opt("image", node_id)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(z(4.))
            .child(icon(Icon::Image, 48., c(Palette::INTERACTIVE_MUTED)))
            .child(div().text_size(z(12.)).text_color(c(Palette::TEXT_MUTED)).child(a.filename.clone()))
            .into_any_element();
    }
    div().mt(z(4.)).child(crate::attach::file_card_tagged::<H>(a, node_id)).into_any_element()
}

fn embed_blocks<H: ChatHost>(app: &H, src: &str) -> std::rc::Rc<[RBlock]> {
    use std::{cell::RefCell, collections::HashMap, rc::Rc};
    type EmbedCache = (u32, HashMap<SharedString, Rc<[RBlock]>>);
    thread_local! {
        static CACHE: RefCell<EmbedCache> = RefCell::default();
    }
    CACHE.with_borrow_mut(|(generation, map)| {
        let g = phoenix_theme::style_generation();
        if *generation != g || map.len() >= 512 {
            *generation = g;
            map.clear();
        }
        if let Some(b) = map.get(src) {
            return b.clone();
        }
        let blocks: Rc<[RBlock]> = app.parse_embed_blocks(src).into();
        map.insert(SharedString::from(src.to_owned()), blocks.clone());
        blocks
    })
}

fn embed_markdown<H: ChatHost>(app: &H, entity: &Entity<H>, src: &str, size: f32, sel: Option<(u64, usize)>) -> AnyElement {
    let blocks = embed_blocks(app, src);
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        src.hash(&mut h);
        Id(h.finish() | (1 << 63))
    };
    let mut d = div().flex().flex_col().text_size(fz(size)).line_height(z(18.)).min_w_0();
    for (bi, b) in blocks.iter().enumerate() {
        let block_sel = sel.map(|(m, base)| (m, base + bi));
        d = d.child(match b {
            RBlock::Code { code, runs, .. } => {
                let mut runs = runs.clone();
                if let Some((m, sb)) = block_sel {
                    selection::note(m, sb, code.clone(), &[]);
                    runs = selection::highlight(m, sb, 0, code.len(), runs);
                }
                let st = StyledText::new(code.clone()).with_runs(runs);
                let probe = block_sel.map(|(m, sb)| selection::probe(st.layout().clone(), m, sb, 0, code.len()));
                div()
                    .relative()
                    .my(z(4.))
                    .p(z(8.))
                    .rounded(z(4.))
                    .bg(c(Palette::BG_TERTIARY))
                    .font_family(H::mono_font())
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .child(st)
                    .children(probe)
                    .into_any_element()
            }
            RBlock::Quote(t) => div()
                .flex()
                .child(div().w(z(4.)).rounded(z(4.)).bg(c(Palette::INTERACTIVE_MUTED)).flex_none())
                .child(div().pl(z(12.)).child(embed_text(entity, key, bi, t, EMBED_EMOJI, block_sel)))
                .into_any_element(),
            b => {
                let empty = RichText {
                    text: "".into(),
                    runs: vec![],
                    click_ranges: vec![],
                    click_targets: vec![],
                    emoji: vec![],
                };
                let t = b.text().unwrap_or(&empty);
                let emoji_px = embed_emoji_px(matches!(b, RBlock::Heading(..)), size);
                let el = embed_text(entity, key, bi, t, emoji_px, block_sel);
                match b {
                    RBlock::Heading(..) => el.font_weight(FontWeight::BOLD).text_size(z(size + 2.)),
                    RBlock::Subtext(_) => el.text_size(z(12.)).text_color(c(Palette::TEXT_MUTED)),
                    RBlock::ListItem { ordered, depth, .. } => {
                        let marker = ordered.map_or_else(|| "•".into(), |n| format!("{n}."));
                        div().flex().pl(z(16. * f32::from(*depth)))
                            .child(div().flex_none().pr(z(6.)).child(marker))
                            .child(el.flex_1().min_w_0())
                    }
                    _ => el,
                }
                .into_any_element()
            }
        });
    }
    d.into_any_element()
}

fn embed_link_text<H: ChatHost>(entity: &Entity<H>, key: Id, bi: usize, t: &RichText, range: std::ops::Range<usize>, sel: Option<(u64, usize)>) -> AnyElement {
    let mut runs = crate::text_runs::slice_runs(&t.runs, range.clone());
    if let Some((m, sb)) = sel {
        runs = selection::highlight(m, sb, range.start, range.len(), runs);
    }
    let text: SharedString = t.text[range.clone()].to_owned().into();
    let off = range.start;
    let mut ranges = Vec::new();
    let mut urls = Vec::new();
    for (cr, tg) in t.click_ranges.iter().zip(&t.click_targets) {
        if let ClickTarget::Link(url) = tg
            && cr.start < range.end
            && range.start < cr.end
        {
            ranges.push(cr.start.max(range.start) - off..cr.end.min(range.end) - off);
            urls.push(url.clone());
        }
    }
    if ranges.is_empty() {
        let st = StyledText::new(text).with_runs(runs);
        let probe = sel.map(|(m, sb)| selection::probe(st.layout().clone(), m, sb, range.start, range.len()));
        return div().relative().child(st).children(probe).into_any_element();
    }
    let runs = H::anchor_runs(key, bi, off, &runs).unwrap_or(runs);
    let anchor = {
        let (fr, ft) = (t.click_ranges.clone(), t.click_targets.clone());
        move |ix: usize| H::anchor_at(&fr, &ft, ix + off)
    };
    let full = t.text.clone();
    let shown: Vec<String> = ranges.iter().map(|r| anchor(r.start).map(|(a, _)| full.get(a).unwrap_or_default().to_owned()).unwrap_or_default()).collect();
    let hover = anchor.clone();
    let tip_full = full.clone();
    let te = entity.clone();
    let e = entity.clone();
    let id = key.0.wrapping_mul(31).wrapping_add(((bi as u64) << 32) | off as u64);
    let scope = range.clone();
    let styled = StyledText::new(text).with_runs(runs);
    let probe = sel.map(|(m, sb)| selection::probe(styled.layout().clone(), m, sb, range.start, range.len()));
    let text_el = InteractiveText::new(("embed-rt", id), styled)
        .on_hover(move |ix, _ev, w, _cx| H::set_anchor(key, bi, range.clone(), ix.and_then(&hover).map(|a| a.0), w))
        .tooltip(move |ix, w, cx| {
            let (r, url) = anchor(ix)?;
            Some(phoenix_ui_kit::tooltip::tip(H::link_tip(&te, tip_full.get(r).unwrap_or_default(), &url, cx))(w, cx))
        })
        .on_click(ranges, move |ix, w, cx| {
            let url = urls[ix].clone();
            e.update(cx, |a, cx| a.open_link(&shown[ix], &url, w, cx));
        });
    div().relative().child(H::leave_guard(("embed-rt-leave", id).into(), key, bi, None, scope, text_el.into_any_element())).children(probe).into_any_element()
}

pub fn embed_title_rich<H: ChatHost>(app: &H, src: &str, links: bool, base: gpui::Hsla) -> RichText {
    app.inline_rich(src, base, links, FontWeight::SEMIBOLD)
}

fn embed_title_el<H: ChatHost>(entity: &Entity<H>, t: RichText, salt: u64, sel: Option<(u64, usize)>) -> AnyElement {
    if sel.is_none() && t.emoji.is_empty() && t.runs.len() <= 1 && t.click_ranges.is_empty() {
        return div().child(t.text).into_any_element();
    }
    embed_text(entity, embed_key(&t.text, salt), 0, &t, EMBED_EMOJI, sel).into_any_element()
}

fn embed_text<H: ChatHost>(entity: &Entity<H>, key: Id, bi: usize, t: &RichText, emoji_px: f32, sel: Option<(u64, usize)>) -> gpui::Div {
    if let Some((m, sb)) = sel {
        selection::note(m, sb, t.text.clone(), &t.emoji);
    }
    if t.emoji.is_empty() {
        return div().child(embed_link_text(entity, key, bi, t, 0..t.text.len(), sel));
    }
    let mut row = div().min_w_0().max_w_full().flex().flex_wrap().items_center();
    let push = |mut row: gpui::Div, range: std::ops::Range<usize>| -> gpui::Div {
        let mut start = range.start;
        for (i, piece) in t.text[range.clone()].split('\n').enumerate() {
            let r = start..start + piece.len();
            if i > 0 {
                row = row.child(div().w_full().h_0());
            }
            for w in crate::text_runs::words(&t.text, r.clone()) {
                row = row.child(div().flex_none().max_w_full().child(embed_link_text(entity, key, bi, t, w, sel)));
            }
            start = r.end + 1;
        }
        row
    };
    let mut last = 0;
    for (r, token) in &t.emoji {
        if r.start < last {
            continue;
        }
        row = push(row, last..r.start);
        row = row.child(
            div()
                .relative()
                .mx(z(1.))
                .child(phoenix_media::emoji::emoji_element(token, emoji_px))
                .when(sel.is_some_and(|(m, sb)| selection::covers(m, sb, r)), |d| d.child(selection::overlay())),
        );
        last = r.end;
    }
    push(row, last..t.text.len())
}

fn plain_sel(text: SharedString, px: f32, sel: Option<(u64, usize)>) -> AnyElement {
    let Some((m, sb)) = sel else {
        return phoenix_ui_kit::emoji_text::label(text, px);
    };
    let clean: SharedString = if text.contains(['\n', '\r']) { text.replace(['\r', '\n'], " ").into() } else { text };
    selection::note(m, sb, clean.clone(), &[]);
    if phoenix_text::richtext::emoji_ranges(&clean).is_empty() {
        return selection::inherited(m, sb, 0, clean);
    }
    div()
        .relative()
        .child(selection::ghost(m, sb, clean.clone()))
        .child(phoenix_ui_kit::emoji_text::label(clean, px))
        .into_any_element()
}

fn with_gif_favorite<H: ChatHost>(fav: Option<phoenix_api::rest::frecency::NewFavoriteGif>, salt: u64, width: f32, child: impl IntoElement, cx: &App) -> AnyElement {
    let Some(g) = fav else { return child.into_any_element() };
    let group: SharedString = format!("gif-fav-embed-{salt}-{}", g.url).into();
    let id: SharedString = format!("embed-{salt}-{}", g.url).into();
    div().relative().w(z(width)).max_w_full().group(group.clone()).child(child).child(H::gif_favorite(id, g, group, cx)).into_any_element()
}

pub fn embed<H: ChatHost>(app: &H, entity: &Entity<H>, e: &Embed, cx: &App) -> AnyElement {
    embed_for_msg(app, entity, e, None, None, cx)
}

pub fn embed_for_msg<H: ChatHost>(app: &H, entity: &Entity<H>, e: &Embed, sel: Option<(u64, usize)>, spoiler: Option<SharedString>, cx: &App) -> AnyElement {
    if let Some(card) = safety_notice::render(e, sel.map_or(0, |(m, i)| m.wrapping_mul(16).wrapping_add(i as u64)), entity) {
        return card;
    }
    let embed_id = sel.and_then(|(m, b)| {
        phoenix_ui_kit::tag::id_for(|| format!("message-embed-{m}-{}", b.saturating_sub(selection::EMBED_BASE) / selection::EMBED_STRIDE))
    });
    let spoiler = spoiler.filter(|k| !media::is_revealed(k, cx));
    let obscure = Obscure::of(e.harm_obscured(), e.scan_pending());
    let flagged = obscure != Obscure::Spoiler;
    let cover = |url: &SharedString, size: (f32, f32)| {
        if !flagged {
            return None;
        }
        spoiler_cover(SharedString::from(format!("embed-media-{url}")), url, false, size, obscure, cx)
    };
    let fav_salt = sel.map_or(0, |(m, b)| m.wrapping_mul(31).wrapping_add(b as u64));
    let has_text = e.title.is_some() || e.description.is_some() || e.author.is_some() || !e.fields.is_empty();
    let media_only = e.kind.as_deref() == Some("gifv") || (e.kind.as_deref() == Some("image") && !has_text);
    if media_only && let Some(m) = e.thumbnail.as_ref().or(e.image.as_ref()) {
        let max_h = if e.kind.as_deref() == Some("gifv") { 300. } else { media::MAX_H };
        let size = media::fit(m.width, m.height, media::MAX_W, max_h);
        let original = e.url.clone().unwrap_or_else(|| m.url.clone());
        let gifv = e.kind.as_deref() == Some("gifv");
        let fav = embed_favorite(e);
        if let Some(cover) = cover(&m.url, size) {
            return div().mt(z(4.)).node_opt("embed", embed_id).child(cover).into_any_element();
        }
        if let Some(key) = spoiler.clone()
            && let Some(cover) = spoiler_cover(key, &m.url, false, size, Obscure::Spoiler, cx)
        {
            return div().mt(z(4.)).node_opt("embed", embed_id).child(cover).into_any_element();
        }
        if gifv
            && video_player::supported()
            && let Some(v) = e.video.as_ref().filter(|v| v.url.starts_with("https://"))
        {
            let poster = media::video_poster(&m.url, media::device_px(size.0), media::device_px(size.1));
            let plays = media::gif_plays(&original);
            return div()
                .mt(z(4.))
                .node_opt("embed", embed_id)
                .child(with_gif_favorite::<H>(
                    fav,
                    fav_salt,
                    size.0,
                    media::gif_hover(
                        original,
                        div()
                            .w(z(size.0))
                            .max_w_full()
                            .aspect_ratio(size.0 / size.1.max(1.))
                            .rounded(z(8.))
                            .overflow_hidden()
                            .child(video_player::gifv(v.url.clone(), v.url.clone(), poster, plays, cx)),
                    ),
                    cx,
                ))
                .into_any_element();
        }
        let animated = (gifv && media::gif_plays(&original))
            .then(|| e.video.iter().chain(e.thumbnail.iter()).find_map(|v| media::gifv_animated(&v.url, size.0)))
            .flatten();
        let Some(src) = animated else {
            let still = media_image_with(&m.url, original.clone(), "".into(), (m.width, m.height), size, !media::gif_plays(&original));
            return div().mt(z(4.)).node_opt("embed", embed_id).child(with_gif_favorite::<H>(fav, fav_salt, size.0, media::gif_hover(original, still), cx)).into_any_element();
        };
        let still = media::video_poster(&m.url, media::device_px(size.0), media::device_px(size.1));
        let key = original.clone();
        let hovered = media::gif_hover(key, media_image(&src, original, "".into(), (m.width, m.height), size).with_loading(move || {
                let mut im = img(still.clone());
                if let Some(cache) = media::lru::chat() {
                    im = im.image_cache(&cache);
                }
                im.size_full()
                    .rounded(z(8.))
                    .object_fit(gpui::ObjectFit::Cover)
                    .with_loading(|| div().size_full().rounded(z(8.)).bg(c(Palette::BG_SECONDARY)).into_any_element())
                    .into_any_element()
            }));
        return div()
            .mt(z(4.))
            .node_opt("embed", embed_id)
            .child(with_gif_favorite::<H>(fav, fav_salt, size.0, hovered, cx))
            .into_any_element();
    }
    let side_thumb = e.image.is_none() && !matches!(e.kind.as_deref(), Some("video" | "article"));
    let thumb = e.thumbnail.clone().filter(|_| side_thumb);
    let has_thumb = thumb.is_some();
    let big = e.image.clone().or_else(|| e.thumbnail.clone().filter(|_| !side_thumb));
    let gallery: Vec<phoenix_model::Attachment> = e
        .images
        .iter()
        .map(|m| phoenix_model::Attachment {
            filename: "image.png".into(),
            url: m.url.clone(),
            width: m.width,
            height: m.height,
            is_image: true,
            kind: phoenix_model::AttachmentKind::Image,
            harm: e.harm,
            unscanned: e.unscanned,
            ..Default::default()
        })
        .collect();
    let big = big.filter(|_| gallery.len() < 2);

    let per_row = if thumb.is_some() { 2 } else { 3 };
    let mut rows: Vec<Vec<&phoenix_model::EmbedField>> = Vec::new();
    for f in &e.fields {
        match rows.last_mut() {
            Some(r) if f.inline && r.len() < per_row && r.iter().all(|x| x.inline) => r.push(f),
            _ => rows.push(vec![f]),
        }
    }
    let fields = (!rows.is_empty()).then(|| {
        let mut grid = div().flex().flex_col().gap(z(8.));
        let mut fi = 0usize;
        for r in rows {
            let mut row = div().flex().gap(z(8.));
            for f in r {
                let name_sel = sel.map(|(m, b)| (m, b + selection::EMBED_FIELDS + fi * 20));
                let val_sel = sel.map(|(m, b)| (m, b + selection::EMBED_FIELDS + fi * 20 + 1));
                fi += 1;
                row = row.child(phoenix_ui_kit::a11y::scoped(
                    ("embed-field", fi),
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .mb(z(2.))
                                .text_size(z(14.))
                                .line_height(z(18.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(tk(idx::TEXT_STRONG))
                                .child(embed_title_el(entity, embed_title_rich(app, &f.name, e.url.is_none(), tk(idx::TEXT_STRONG)), 1, name_sel)),
                        )
                        .child(embed_markdown(app, entity, &f.value, 14., val_sel)),
                ));
            }
            grid = grid.child(row);
        }
        grid
    });

    let footer = (e.footer.is_some() || e.timestamp.is_some()).then(|| {
        let mut parts: Vec<String> = Vec::new();
        if let Some(f) = &e.footer
            && !f.text.is_empty()
        {
            parts.push(f.text.to_string());
        }
        if let Some(ts) = e.timestamp {
            parts.push(H::format_time_full(ts).to_string());
        }
        div()
            .flex()
            .items_center()
            .gap(z(8.))
            .when_some(e.footer.as_ref().and_then(|f| f.icon.clone()), |d, u| {
                d.child(img(media::resized(&u, 40, 40)).size(z(20.)).rounded_full().flex_none())
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tk(idx::TEXT_DEFAULT))
                    .children(parts.into_iter().enumerate().flat_map(|(i, p)| {
                        let at = sel.map(|(m, b)| (m, b + selection::EMBED_FOOTER + i * 2));
                        let sep = (i > 0).then(|| {
                            let dot = SharedString::from("\u{2022}");
                            let el = match at {
                                Some((m, sb)) => {
                                    selection::note_inline(m, sb - 1, dot.clone());
                                    selection::inherited(m, sb - 1, 0, dot)
                                }
                                None => dot.into_any_element(),
                            };
                            div().mx(z(4.)).child(el).into_any_element()
                        });
                        let text = SharedString::from(p);
                        let el = match at {
                            Some((m, sb)) if i > 0 => {
                                selection::note_inline(m, sb, text.clone());
                                selection::inherited(m, sb, 0, text)
                            }
                            _ => plain_sel(text, 12., at),
                        };
                        sep.into_iter().chain(std::iter::once(div().child(el).into_any_element()))
                    })),
            )
    });

    let author_sel = sel.map(|(m, b)| (m, b + selection::EMBED_AUTHOR));
    let author = e.author.clone().map(|a| {
        let url = a.url.clone();
        div()
            .id(gpui::ElementId::Name(format!("embed-author-{}", a.name).into()))
            .flex()
            .items_center()
            .gap(z(8.))
            .when_some(a.icon.clone(), |d, u| {
                d.child(img(media::resized(&u, 48, 48)).size(z(24.)).rounded_full().flex_none())
            })
            .child(
                div()
                    .text_size(z(14.))
                    .line_height(z(22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tk(idx::TEXT_STRONG))
                    .when(url.is_some(), |d| d.hover(|s| s.underline()))
                    .child(plain_sel(a.name.clone(), 14., author_sel)),
            )
            .when_some(url, |d, u| {
                phoenix_ui_kit::a11y::named(d, gpui::Role::Link, || a.name.clone()).cursor_pointer().on_click(move |_, _, cx| {
                    if !selection::has_selection() {
                        cx.open_url(&u);
                    }
                })
            })
    });

    let title = e.title.clone().map(|t| {
        let url = e.url.clone();
        let rich = embed_title_rich(app, &t, url.is_none(), if url.is_some() { tk(idx::TEXT_LINK) } else { tk(idx::TEXT_STRONG) });
        div()
            .id(gpui::ElementId::Name(format!("embed-title-{t}").into()))
            .text_size(z(16.))
            .line_height(z(22.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if url.is_some() { tk(idx::TEXT_LINK) } else { tk(idx::TEXT_STRONG) })
            .when(url.is_some(), |d| d.hover(|s| s.underline()))
            .child(embed_title_el(entity, rich, 0, sel.map(|(m, b)| (m, b + selection::EMBED_TITLE))))
            .when_some(url, |d, u| {
                phoenix_ui_kit::a11y::named(d, gpui::Role::Link, || phoenix_ui_kit::a11y::spoken_source(&t, &phoenix_ui_kit::a11y::spoiler_label())).cursor_pointer().on_click(move |_, _, cx| {
                    if !selection::has_selection() {
                        cx.open_url(&u);
                    }
                })
            })
    });

    let hidden = spoiler.is_some();
    let (footer_in, footer_out) = if has_thumb { (None, footer) } else { (footer, None) };
    div()
        .mt(z(4.))
        .max_w(z(embed_rules::max_width(e).map_or(521., |w| w.min(521.))))
        .relative()
        .flex()
        .rounded(z(4.))
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .when(!hidden, |d| d.border_l(z(4.)).border_color(embed_rules::border_color(e).map(c).unwrap_or_else(|| tk(idx::BORDER_NORMAL))))
        .node_opt("embed", embed_id)
        .child(phoenix_ui_kit::a11y::veiled(
            "embed-content",
            hidden,
            div()
                .rounded_r(z(4.))
                .when(hidden, |d| d.rounded_l(z(4.)))
                .border_t_1()
                .border_r_1()
                .border_b_1()
                .border_color(tk(idx::BORDER_SUBTLE))
                .flex_1()
                .min_w_0()
                .pt(z(2.))
                .pr(z(16.))
                .pb(z(16.))
                .pl(z(12.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .gap(z(16.))
                        .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(z(8.))
                        .pt(z(8.))
                        .when_some(e.provider.clone(), |d, p| {
                            let url = e.provider_url.clone();
                            d.child(
                                div()
                                    .id(gpui::ElementId::Name(format!("embed-provider-{p}").into()))
                                    .text_size(z(12.))
                                    .line_height(z(16.))
                                    .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
                                    .when_some(url, |d, u| {
                                        phoenix_ui_kit::a11y::named(d, gpui::Role::Link, || p.clone())
                                            .cursor_pointer()
                                            .hover(|s| s.underline().text_color(tk(idx::INTERACTIVE_TEXT_HOVER)))
                                            .on_click(move |_, _, cx| {
                                                if !selection::has_selection() {
                                                    cx.open_url(&u);
                                                }
                                            })
                                    })
                                    .child(plain_sel(p, 12., sel.map(|(m, b)| (m, b + selection::EMBED_PROVIDER)))),
                            )
                        })
                        .children(author)
                        .children(title)
                        .when_some(e.description.clone().filter(|_| !matches!(e.kind.as_deref(), Some("image" | "video" | "gifv"))), |d, t| {
                            d.child(phoenix_ui_kit::a11y::scoped("embed-description", embed_markdown(app, entity, &t, 14., sel.map(|(m, b)| (m, b + selection::EMBED_DESCRIPTION)))))
                        })
                        .children(fields)
                        .when_some(big, |d, m| {
                            let (mw, mh) = embed_rules::media_max(e);
                            let (sw, sh) = match e.video.as_ref().filter(|v| e.kind.as_deref() == Some("video") && v.width > 0 && v.height > 0) {
                                Some(v) => (v.width, v.height),
                                None => (m.width, m.height),
                            };
                            let size = media::fit(sw, sh, mw, mh);
                            if let Some(c) = cover(&m.url, size) {
                                return d.child(div().mt(z(8.)).child(c));
                            }
                            let original = m.url.clone();
                            if let Some(v) = direct_video(e) {
                                let poster = media::video_poster(&m.url, media::device_px(size.0), media::device_px(size.1));
                                return d.child(embed_player(&v, poster, size, cx));
                            }
                            let video = (e.kind.as_deref() == Some("video")).then(|| e.url.clone().unwrap_or_else(|| m.url.clone()));
                            let stream = video
                                .as_ref()
                                .filter(|u| phoenix_media::ytdlp::is_youtube(u) && video_player::supported() && phoenix_media::ytdlp::available())
                                .map(|u| SharedString::from(phoenix_media::ytdlp::key(u)));
                            if let Some(key) = stream.clone().filter(|k| video_player::has_player(cx, k)) {
                                let page = video.clone().unwrap_or_default();
                                let poster = media::resized(&m.url, media::device_px(size.0), media::device_px(size.1));
                                return d.child(
                                    div()
                                        .mt(z(8.))
                                        .relative()
                                        .group(EMBED_STREAM_GROUP)
                                        .w(z(size.0))
                                        .max_w_full()
                                        .aspect_ratio(size.0 / size.1.max(1.))
                                        .rounded(z(4.))
                                        .overflow_hidden()
                                        .child(video_player::attachment(
                                            video_player::Spec {
                                                key: key.clone(),
                                                src: key,
                                                poster,
                                                layout: video_player::Layout::Single,
                                                portrait: sh > sw,
                                                width: size.0,
                                                radius: 4.,
                                                viewer: None,
                                            },
                                            cx,
                                        ))
                                        .child(crate::attach::stream_open_button(page)),
                                );
                            }
                            let fav = (e.kind.as_deref() != Some("video")).then(|| embed_favorite(e)).flatten();
                            let media_box = div()
                                .relative()
                                .w(z(size.0))
                                .max_w_full()
                                .aspect_ratio(size.0 / size.1.max(1.))
                                .child(phoenix_ui_kit::a11y::pressable(media_image(&m.url, original, "".into(), (m.width, m.height), size).size_full().rounded(z(4.)), || phoenix_i18n::t!("a11y.image")))
                                .children(video.map(|u| crate::attach::video_embed_actions(u, stream)));
                            d.child(div().mt(z(8.)).child(with_gif_favorite::<H>(fav, fav_salt, size.0, media_box, cx)))
                        })
                        .when_some(direct_video(e).filter(|_| e.image.is_none() && e.thumbnail.is_none()), |d, v| {
                            let (mw, mh) = embed_rules::media_max(e);
                            let size = media::fit(v.width, v.height, mw, mh);
                            d.child(embed_player(&v, media::video_poster(&v.url, media::device_px(size.0), media::device_px(size.1)), size, cx))
                        })
                        .when(gallery.len() >= 2 && !has_thumb, |d| {
                            let refs: Vec<&phoenix_model::Attachment> = gallery.iter().collect();
                            d.child(div().mt(z(4.)).child(H::mosaic(&refs, cx)))
                        })
                        .children(footer_in),
                        )
                        .when_some(thumb, |d, m| {
                            let size = media::fit(m.width, m.height, 80., 80.);
                            let original = m.url.clone();
                            let el = match cover(&m.url, size) {
                                Some(c) => c,
                                None => phoenix_ui_kit::a11y::pressable(media_image(&m.url, original, "".into(), (m.width, m.height), size).rounded(z(4.)), || phoenix_i18n::t!("a11y.image")).into_any_element(),
                            };
                            d.child(div().flex_none().pt(z(8.)).child(el))
                        }),
                )
                .when(gallery.len() >= 2 && has_thumb, |d| {
                    let refs: Vec<&phoenix_model::Attachment> = gallery.iter().collect();
                    d.child(div().mt(z(16.)).child(H::mosaic(&refs, cx)))
                })
                .children(footer_out.map(|f| f.mt(z(8.)))),
        ))
        .when_some(spoiler, |d, key| {
            let group: SharedString = format!("embed-spoiler-{key}").into();
            d.child(
                phoenix_ui_kit::a11y::named(div().id(gpui::ElementId::Name(group.clone())), gpui::Role::Button, || phoenix_i18n::t!("tts.spoiler"))
                    .absolute()
                    .inset_0()
                    .rounded(z(4.))
                    .cursor_pointer()
                    .bg(tk(idx::SPOILER_BACKGROUND_COLOR_HIDDEN))
                    .group(group.clone())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(spoiler_pill(group))
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        media::reveal(key.clone(), cx)
                    }),
            )
        })
        .into_any_element()
}

