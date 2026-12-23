use gpui::{AnyElement, App, IntoElement, ParentElement, SharedString, Styled, div, img, prelude::*};
use phoenix_api::rest::frecency::NewFavoriteGif;
use phoenix_media as media;
use phoenix_model::{Attachment, AttachmentKind};
use phoenix_theme::{ca, z};
use phoenix_ui_kit::a11y::scoped;

use crate::row::{Obscure, SPOILER_BLUR, attachment_favorite, obscure_label, spoiler_blur};
use crate::{attach, tk, video_player};

pub trait MosaicHost: 'static {
    fn alt_description(a: &Attachment, hidden_spoiler: bool) -> Option<SharedString>;
    fn alt_badge(key: SharedString, text: SharedString) -> AnyElement;
    fn alt_video_badge(key: SharedString, text: SharedString, controls_group: SharedString) -> AnyElement;
    fn favorite_in_media(id: SharedString, gif: NewFavoriteGif, group: SharedString, cx: &App) -> AnyElement;
    fn media_bar(a: &Attachment, group: SharedString, width: f32, visual: bool, single: bool) -> Option<AnyElement>;
}

const MAX_W: f32 = 550.;
const GAP: f32 = 4.;
const OUTER_R: f32 = 8.;
const INNER_R: f32 = 2.;

pub fn is_visual(a: &Attachment) -> bool {
    matches!(a.kind, AttachmentKind::Image | AttachmentKind::Video) && attach::loadable(&a.url)
}

#[derive(Clone, Copy, Default)]
struct Corners {
    tl: bool,
    tr: bool,
    bl: bool,
    br: bool,
}

fn radius(outer: bool) -> gpui::Pixels {
    z(if outer { OUTER_R } else { INNER_R })
}

fn request_size(a: &Attachment, (bw, bh): (f32, f32)) -> (u32, u32) {
    if a.width == 0 || a.height == 0 {
        let k = media::device_scale();
        return ((bw * k).ceil() as u32, (bh * k).ceil() as u32);
    }
    let (w, h) = (a.width as f32, a.height as f32);
    let s = ((bw / w).max(bh / h) * media::device_scale()).min(1.);
    (((w * s).round() as u32).max(1), ((h * s).round() as u32).max(1))
}

fn cell<H: MosaicHost>(a: &Attachment, frame: (f32, f32), k: Corners, single: bool, n: usize, cx: &App) -> gpui::Div {
    let key = a.url.clone();
    let spoiler = a.obscured() && !media::is_revealed(&key, cx);
    let harm = Obscure::of(a.harm_obscured(), a.scan_pending());
    let (rw, rh) = request_size(a, frame);
    let src = if a.kind == AttachmentKind::Video { media::video_poster(&a.url, rw, rh) } else { media::resized(&a.url, rw, rh) };
    let viewer = media::ViewerImage {
        url: { let (vw, vh) = media::viewer_size(a.width, a.height); media::resized(&a.url, vw, vh) },
        original: if a.original.is_empty() { a.url.clone() } else { a.original.clone() },
        filename: a.filename.clone(),
        width: a.width,
        height: a.height,
        author: media::current_author(),
        video: None,
    };
    let video = a.kind == AttachmentKind::Video;
    let original_src = viewer.original.clone();
    let player_viewer = viewer.clone();
    let player = video && video_player::supported() && attach::loadable(&original_src);
    let alt = H::alt_description(a, spoiler);
    let group = attach::video_group(&a.url);
    let alt_key = a.url.clone();
    let original = viewer.original.clone();
    let mut im = img(src.clone());
    if let Some(cache) = media::lru::chat() {
        im = im.image_cache(&cache);
    }
    let im = im.id("frames");
    let fav = (!spoiler).then(|| attachment_favorite(a)).flatten();
    let fav_group: SharedString = format!("gif-fav-cell-{}-{}", a.id.0, a.url).into();
    let fav_id: SharedString = format!("cell-{}-{}", a.id.0, a.url).into();
    let hover: SharedString = if spoiler {
        format!("mosaic-spoiler-{}", a.url).into()
    } else if video {
        group.clone()
    } else if fav.is_some() {
        fav_group.clone()
    } else {
        format!("mhover-{}", a.url).into()
    };
    let actions = H::media_bar(a, hover.clone(), frame.0, true, single);
    div()
        .relative()
        .group(hover)
        .overflow_hidden()
        .rounded_tl(radius(k.tl))
        .rounded_tr(radius(k.tr))
        .rounded_bl(radius(k.bl))
        .rounded_br(radius(k.br))
        .bg(tk(phoenix_theme::generated::idx::BACKGROUND_MOD_NORMAL))
        .child(scoped(
            ("cell", n),
            phoenix_ui_kit::a11y::named(div().id(gpui::ElementId::Name(format!("mosaic-{src}").into())), gpui::Role::Button, || if spoiler { phoenix_i18n::t!("tts.spoiler") } else { phoenix_ui_kit::a11y::attachment(a) })
                .size_full()
                .cursor_pointer()
                .child(
                    im.size_full()
                        .rounded_tl(radius(k.tl))
                        .rounded_tr(radius(k.tr))
                        .rounded_bl(radius(k.bl))
                        .rounded_br(radius(k.br))
                        .object_fit(gpui::ObjectFit::Cover),
                )
                .on_click(move |_, _, cx| {
                    if spoiler {
                        media::reveal(key.clone(), cx);
                    } else if video {
                        if !player {
                            cx.open_url(&original);
                        }
                    } else {
                        media::open_viewer(viewer.clone(), cx);
                    }
                }),
        ))
        .when(spoiler, |d| {
            let group: SharedString = format!("mosaic-spoiler-{}", a.url).into();
            d.group(group.clone())
                .bg(tk(phoenix_theme::generated::idx::SPOILER_BACKGROUND_COLOR_HIDDEN))
                .child(img(spoiler_blur(&a.url, video, (550., 350.))).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover).filter_blur(z(SPOILER_BLUR)))
                .child(div().absolute().inset_0().flex().items_center().justify_center().child(obscure_label(group, harm, false)))
        })
        .children(alt.map(|t| {
            scoped(("cell-alt", n), if video { H::alt_video_badge(alt_key, t, group.clone()) } else { H::alt_badge(alt_key, t) })
        }))
        .when_some(fav, |d, g| d.child(scoped(("cell-fav", n), H::favorite_in_media(fav_id, g, fav_group, cx))))
        .when(video && !spoiler && player, |d| {
            d.child(
                div().absolute().inset_0().child(scoped(("cell-video", n), video_player::attachment(
                    video_player::Spec {
                        key: a.url.clone(),
                        src: original_src.clone(),
                        poster: src.clone(),
                        layout: video_player::Layout::Tile,
                        portrait: a.height > a.width,
                        width: MAX_W / 2.,
                        radius: 0.,
                        viewer: Some(player_viewer.clone()),
                    },
                    cx,
                ))),
            )
        })
        .children(actions.into_iter().map(|a| scoped(("cell-actions", n), a)))
        .when(video && !spoiler && !player, |d| {
            d.child(
                div().absolute().inset_0().flex().items_center().justify_center().child(
                    div()
                        .size(z(48.))
                        .rounded_full()
                        .bg(ca(0x000000B3))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(gpui::white())
                        .text_size(z(20.))
                        .child("\u{25B6}"),
                ),
            )
        })
}

fn ratio_box(ar: f32, max_h: f32) -> gpui::Div {
    div().relative().w_full().max_h(z(max_h)).overflow_hidden().child(div().w_full().pt(gpui::relative(1. / ar.max(0.01))))
}

fn content_h((w, h): (u32, u32), max_w: f32, max_h: f32, cell_w: f32) -> f32 {
    if w == 0 || h == 0 {
        return cell_w.min(max_h);
    }
    let (wf, hf) = (w as f32, h as f32);
    let r = if w == h { 1. } else { (max_w / wf).max(max_h / hf).min(1.) };
    let g = (wf * r).round().min(max_w).max(1.);
    let t = (hf * r).round().min(max_h);
    cell_w * t / g
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Geom {
    content: f32,
    cap: f32,
}

#[cfg(test)]
impl Geom {
    fn height(self) -> f32 {
        self.content.min(self.cap)
    }
}

fn half(max_w: f32) -> f32 {
    ((max_w - GAP) / 2.).round()
}

fn two_thirds(max_w: f32) -> f32 {
    (2. * (max_w - GAP) / 3.).round()
}

fn third(max_w: f32) -> f32 {
    (max_w - 2. * GAP) / 3.
}

fn geom(r: Row, d: &[(u32, u32)], max_w: f32) -> Geom {
    match r {
        Row::One => Geom { content: content_h(d[0], max_w, 350., max_w), cap: 280. },
        Row::Two => {
            let s = half(max_w);
            Geom { content: d.iter().map(|x| content_h(*x, s, s, s)).fold(0., f32::max), cap: 280. }
        }
        Row::Three => {
            let s = two_thirds(max_w);
            let duo = s / 2.;
            let solo = content_h(d[0], s, 350., s);
            let col = content_h(d[1], duo, 173., duo) + GAP + content_h(d[2], duo, 173., duo);
            Geom { content: solo.max(col), cap: 350. }
        }
        Row::Four => {
            let s = half(max_w);
            Geom { content: d.iter().map(|x| content_h(*x, s, 173., s)).fold(0., f32::max), cap: (350. - GAP) / 2. }
        }
        Row::Grid(_) => Geom { content: third(max_w), cap: f32::INFINITY },
    }
}

fn rows(n: usize) -> Vec<Row> {
    use Row::*;
    match n {
        0 | 1 => vec![One],
        2 => vec![Two],
        3 => vec![Three],
        4 => vec![Four],
        5 => vec![Two, Grid(3)],
        6 => vec![Grid(6)],
        7 => vec![One, Grid(6)],
        8 => vec![Two, Grid(6)],
        9 => vec![Grid(9)],
        _ => vec![One, Grid(9)],
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Row {
    One,
    Two,
    Three,
    Four,
    Grid(usize),
}

impl Row {
    fn len(self) -> usize {
        match self {
            Row::One => 1,
            Row::Two => 2,
            Row::Three => 3,
            Row::Four => 4,
            Row::Grid(n) => n,
        }
    }
}

pub fn render<H: MosaicHost>(items: &[&Attachment], cx: &App) -> AnyElement {
    grid::<H>(items, MAX_W, cx).mt(z(4.)).into_any_element()
}

pub fn grid<H: MosaicHost>(items: &[&Attachment], max_w: f32, cx: &App) -> gpui::Div {
    let items = &items[..items.len().min(10)];
    let shape = rows(items.len());
    let last_row = shape.len() - 1;
    let mut col = div().w_full().max_w(z(max_w)).flex().flex_col().gap(z(GAP));
    let mut at = 0;
    for (ri, r) in shape.iter().copied().enumerate() {
        let its = &items[at..at + r.len()];
        let first = at;
        at += r.len();
        let (top, bottom) = (ri == 0, ri == last_row);
        let d: Vec<(u32, u32)> = its.iter().map(|a| (a.width, a.height)).collect();
        let g = geom(r, &d, max_w);
        let el: AnyElement = match r {
            Row::One => {
                let k = Corners { tl: top, tr: top, bl: bottom, br: bottom };
                ratio_box(max_w / g.content, g.cap).child(cell::<H>(its[0], (max_w, g.content.min(g.cap)), k, true, first, cx).absolute().inset_0()).into_any_element()
            }
            Row::Two => {
                ratio_box(max_w / g.content, g.cap)
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .flex_row()
                            .gap(z(GAP))
                            .child(cell::<H>(its[0], (half(max_w), g.content.min(g.cap)), Corners { tl: top, bl: bottom, ..Default::default() }, false, first, cx).flex_1().min_w_0().h_full())
                            .child(cell::<H>(its[1], (half(max_w), g.content.min(g.cap)), Corners { tr: top, br: bottom, ..Default::default() }, false, first + 1, cx).flex_1().min_w_0().h_full()),
                    )
                    .into_any_element()
            }
            Row::Three => ratio_box(max_w / g.content, g.cap)
                .child(div().absolute().inset_0().flex().flex_row().gap(z(GAP)).child({
                    let mut solo = cell::<H>(its[0], (two_thirds(max_w), g.content.min(g.cap)), Corners { tl: true, bl: true, ..Default::default() }, false, first, cx).flex_basis(gpui::relative(0.)).min_w_0().h_full();
                    solo.style().flex_grow = Some(2.);
                    solo
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .flex_col()
                        .gap(z(GAP))
                        .child(cell::<H>(its[1], (two_thirds(max_w) / 2., (g.content.min(g.cap) - GAP) / 2.), Corners { tr: true, ..Default::default() }, false, first + 1, cx).w_full().flex_1().min_h_0())
                        .child(cell::<H>(its[2], (two_thirds(max_w) / 2., (g.content.min(g.cap) - GAP) / 2.), Corners { br: true, ..Default::default() }, false, first + 2, cx).w_full().flex_1().min_h_0()),
                ))
                .into_any_element(),
            Row::Four => div()
                .w_full()
                .grid()
                .grid_cols(2)
                .gap(z(GAP))
                .children(its.iter().enumerate().map(|(i, a)| {
                    let k = Corners { tl: i == 0, tr: i == 1, bl: i == 2, br: i == 3 };
                    cell::<H>(a, (half(max_w), g.content.min(g.cap)), k, false, first + i, cx).w_full().aspect_ratio(half(max_w) / g.content).max_h(z(g.cap))
                }))
                .into_any_element(),
            Row::Grid(n) => {
                let rows_n = n.div_ceil(3);
                div()
                    .w_full()
                    .grid()
                    .grid_cols(3)
                    .gap(z(GAP))
                    .children(its.iter().enumerate().map(|(i, a)| {
                        let (r, cc) = (i / 3, i % 3);
                        let k = Corners {
                            tl: top && r == 0 && cc == 0,
                            tr: top && r == 0 && cc == 2,
                            bl: bottom && r + 1 == rows_n && cc == 0,
                            br: bottom && r + 1 == rows_n && cc == 2,
                        };
                        cell::<H>(a, (third(max_w), third(max_w)), k, false, first + i, cx).w_full().aspect_ratio(1.)
                    }))
                    .into_any_element()
            }
        };
        col = col.child(el);
    }
    col
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_ask_for_twice_their_cover_size_without_upscaling() {
        let a = Attachment { width: 1000, height: 500, ..Default::default() };
        assert_eq!(request_size(&a, (166., 128.)), (512, 256));
        let small = Attachment { width: 240, height: 140, ..Default::default() };
        assert_eq!(request_size(&small, (166., 128.)), (240, 140));
    }

    #[test]
    fn row_shapes_cover_every_item() {
        for n in 2..=10 {
            assert_eq!(rows(n).iter().map(|r| r.len()).sum::<usize>(), n, "{n} items");
        }
    }

    fn total(n: usize, d: (u32, u32), max_w: f32) -> f32 {
        let shape = rows(n);
        let mut h = 0.;
        let mut at = 0;
        for (i, r) in shape.iter().copied().enumerate() {
            let its = vec![d; r.len()];
            at += r.len();
            let g = geom(r, &its, max_w);
            let row = match r {
                Row::Four => 2. * g.height() + GAP,
                Row::Grid(k) => k.div_ceil(3) as f32 * g.height() + (k.div_ceil(3) - 1) as f32 * GAP,
                _ => g.height(),
            };
            h += row + if i > 0 { GAP } else { 0. };
        }
        assert_eq!(at, n);
        h
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.05
    }

    #[test]
    fn three_images_split_364_and_182_at_350_high() {
        assert_eq!(two_thirds(MAX_W), 364.);
        assert_eq!(two_thirds(MAX_W) / 2., 182.);
        assert_eq!(MAX_W - two_thirds(MAX_W) - GAP, 182.);
        for d in [(1920, 1080), (1080, 1920), (800, 800), (4000, 3000)] {
            assert_eq!(geom(Row::Three, &[d, d, d], MAX_W).height(), 350., "{d:?}");
        }
    }

    #[test]
    fn mosaic_heights_follow_the_client_layout() {
        let hd = (1920, 1080);
        let expected = [(2, 273.), (3, 350.), (4, 350.), (5, 273. + 4. + 542. / 3.), (6, 2. * 542. / 3. + 4.), (7, 280. + 4. + 2. * 542. / 3. + 4.), (8, 273. + 4. + 2. * 542. / 3. + 4.), (9, 550.), (10, 280. + 4. + 550.)];
        for (n, h) in expected {
            assert!(close(total(n, hd, MAX_W), h), "{n} images: {} vs {h}", total(n, hd, MAX_W));
        }
    }

    #[test]
    fn small_and_wide_images_stay_under_the_caps() {
        assert!(close(geom(Row::Two, &[(300, 100), (300, 100)], MAX_W).height(), 100.));
        assert!(close(geom(Row::Two, &[(300, 100), (100, 300)], MAX_W).height(), 280.));
        assert_eq!(geom(Row::One, &[(4000, 500)], MAX_W).height(), 280.);
        assert!(close(geom(Row::Four, &[(200, 100); 4], MAX_W).height(), 136.5));
        assert_eq!(geom(Row::Four, &[(64, 64); 4], MAX_W).height(), 173.);
        assert!(close(third(600.), 592. / 3.));
        assert_eq!(half(600.), 298.);
    }
}
