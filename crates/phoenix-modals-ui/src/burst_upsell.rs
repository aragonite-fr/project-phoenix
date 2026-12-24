use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::RefCell;
use std::sync::Arc;

use gpui::{AnyElement, Context, FontWeight, InteractiveText, IntoElement, ParentElement, RenderImage, Styled, StyledText, div, img, prelude::*};

use phoenix_host::AppHost;
use phoenix_i18n::t;
use phoenix_theme::{c, generated::idx, icons, tok, z};
use phoenix_ui_kit::{
    controls::{BtnKind, button, button_icon},
    modal::frame,
};

use crate::card::close_action;

pub trait BurstUpsellHost: AppHost {
    fn open_burst_nitro(&mut self, cx: &mut Context<Self>);
}

pub const ART: &str = "https://discord.com/assets/ac8ab79ce1412299.gif";
const WIDTH: f32 = 480.;
const PAD: f32 = 32.;
const ART_W: f32 = 288.;
const ART_PX: u32 = 432;

enum Art {
    Loading,
    Ready(Arc<RenderImage>),
    Failed,
}

thread_local! {
    static ART_IMG: RefCell<Option<Art>> = const { RefCell::new(None) };
}

pub fn holds_art() -> bool {
    ART_IMG.with(|a| a.borrow().is_some())
}

pub fn release_art(open: bool) {
    if !open {
        ART_IMG.with(|a| {
            if matches!(*a.borrow(), Some(Art::Ready(_)) | Some(Art::Failed)) {
                *a.borrow_mut() = None;
            }
        });
    }
}

fn decode(bytes: &[u8]) -> Option<RenderImage> {
    use image::AnimationDecoder;
    let dec = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    let mut frames = Vec::new();
    for f in dec.into_frames() {
        let f = f.ok()?;
        let delay = f.delay();
        let buf = f.into_buffer();
        let h = ((buf.height() as u64 * ART_PX as u64) / buf.width().max(1) as u64).max(1) as u32;
        let mut buf = image::imageops::resize(&buf, ART_PX, h, image::imageops::FilterType::Triangle);
        for p in buf.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
        frames.push(image::Frame::from_parts(buf, 0, 0, delay));
    }
    (!frames.is_empty()).then(|| RenderImage::new(frames))
}

fn art<H: BurstUpsellHost>(cx: &mut Context<H>) -> Option<Arc<RenderImage>> {
    let state = ART_IMG.with(|a| match &*a.borrow() {
        Some(Art::Ready(i)) => Some(Some(i.clone())),
        Some(_) => Some(None),
        None => None,
    });
    if let Some(s) = state {
        return s;
    }
    ART_IMG.with(|a| *a.borrow_mut() = Some(Art::Loading));
    let http = cx.http_client();
    cx.spawn(async move |this, cx| {
        use futures::AsyncReadExt;
        let mut bytes = Vec::new();
        let ok = match http.get(ART, Default::default(), true).await {
            Ok(mut r) => r.body_mut().read_to_end(&mut bytes).await.is_ok(),
            Err(_) => false,
        };
        let img = if ok { cx.background_spawn(async move { decode(&bytes) }).await } else { None };
        ART_IMG.with(|a| *a.borrow_mut() = Some(img.map_or(Art::Failed, |i| Art::Ready(Arc::new(i)))));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
    None
}

fn wash() -> AnyElement {
    phoenix_ui_kit::header_wash::wash(c(tok(idx::EXPRESSIVE_GRADIENT_NITRO_PINK_START)), c(tok(idx::EXPRESSIVE_GRADIENT_NITRO_PINK_END)))
}

fn subtitle<H: BurstUpsellHost>(e: gpui::Entity<H>) -> AnyElement {
    let before = t!("burst.upsell_sub");
    let link = t!("burst.upsell_link");
    let after = t!("burst.upsell_end");
    let start = before.len();
    let full = format!("{before}{link}{after}");
    let range = start..start + link.len();
    let style = gpui::HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() };
    let styled = StyledText::new(full).with_highlights(vec![(range.clone(), style)]);
    InteractiveText::new("burst-upsell-sub", styled)
        .on_click(vec![range], move |_, _, cx| {
            e.update(cx, |a, cx| {
                a.close_modal(cx);
                a.open_burst_nitro(cx);
            })
        })
        .into_any_element()
}

pub fn render<H: BurstUpsellHost>(cx: &mut Context<H>) -> AnyElement {
    let close = close_action(cx);
    let (e_get, e_sub) = (cx.entity(), cx.entity());
    let close_x = close.clone();
    let close_no = close.clone();
    let art_h = ART_W * 720. / 1280.;
    let graphic = div().w_full().flex().justify_center().pt(z(20.)).pb(z(16.)).child(
        div().w_full().max_w(z(ART_W)).h(z(art_h)).flex_none().map(|d| match art(cx) {
            Some(i) => d.child(img(i).id("burst-upsell-art").size_full()),
            None => d,
        }),
    );
    let header = div()
        .relative()
        .px(z(PAD))
        .pt(z(16.))
        .pb(z(16.))
        .flex()
        .flex_col()
        .items_center()
        .gap(z(8.))
        .child(graphic)
        .child(
            div()
                .w_full()
                .text_center()
                .text_size(z(24.))
                .line_height(z(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(t!("burst.upsell_title")),
        )
        .child(
            div()
                .w_full()
                .text_center()
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_SUBTLE)))
                .child(subtitle(e_sub)),
        );
    let actions = div()
        .px(z(PAD))
        .pt(z(16.))
        .pb(z(32.))
        .flex()
        .gap(z(8.))
        .child(
            div().flex_1().flex().child(
                button("burst-upsell-no", t!("burst.no_thanks"), BtnKind::Secondary)
                    .flex_1()
                    .on_click(move |_, w, cx| close_no(w, cx)),
            ),
        )
        .child(
            div().flex_1().flex().child(
                button_icon("burst-upsell-get", "nitro", t!("burst.get_nitro"), BtnKind::Expressive)
                    .flex_1()
                    .on_click(move |_, _, cx| {
                        e_get.update(cx, |a, cx| {
                            a.close_modal(cx);
                            a.open_burst_nitro(cx);
                        })
                    }),
            ),
        );
    let card = div()
        .id("burst-upsell")
        .relative()
        .w(z(WIDTH))
        .max_w_full()
        .rounded(z(12.))
        .overflow_hidden()
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow(vec![gpui::BoxShadow {
            color: gpui::hsla(0., 0., 0., 0.24),
            offset: gpui::point(z(0.), z(12.)),
            blur_radius: z(24.),
            spread_radius: z(0.),
            inset: false,
        }])
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .relative()
                .pt(z(8.))
                .child(wash())
                .child(header),
        )
        .child(actions)
        .child(
            div()
                .id("burst-upsell-close")
                .absolute()
                .top(z(8.))
                .right(z(8.))
                .size(z(40.))
                .rounded(z(8.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(c(tok(idx::CONTROL_ICON_ONLY_BACKGROUND_HOVER))))
                .a11y_button(|| phoenix_i18n::t!("common.close"))
                .on_click(move |_, w, cx| close_x(w, cx))
                .child(gpui::svg().path(icons::path("close")).size(z(20.)).text_color(c(tok(idx::CONTROL_ICON_ONLY_ICON_DEFAULT)))),
        );
    frame("burst-upsell-backdrop", close, card)
}
