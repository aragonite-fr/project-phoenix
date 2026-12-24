use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use futures::AsyncReadExt;
use gpui::{AnyElement, App, Context, FontWeight, ImageSource, IntoElement, ParentElement, RenderImage, Rgba, SharedString, Styled, Window, div, prelude::*};

use crate::subscriptions::Subs;
use phoenix_host::AppHost;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{self, BtnKind};

const ART: &str = "https://cdn.discordapp.com/assets/content/7308e937fbd3074b9de0ebba1fa3571fa7b10a2b88f384b382f711bae99f40e6.png";
const ART_FOOTER: &str = "https://cdn.discordapp.com/assets/content/1858990b1e56c7d51e887008753104d4663d06c0e0e296d8fe0ea85c7e3e8341.png";
const LOGO: &str = "https://cdn.discordapp.com/assets/content/c5fab2b5d1155c4c9bc088b07f8563b6db8d2d08666357486efc5aea6e97fbea.png";
const BLUR: f32 = 27.;
const FADE: f32 = 0.7;
const OVERLAY: [(f32, [f32; 3]); 3] = [(0., [5., 75., 22.]), (0.5, [16., 51., 26.]), (1., [26., 26., 30.])];
const OVERLAY_ALPHA: f32 = 0.4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    Claim,
    Upsell,
}

pub fn offer(subs: Option<&Subs>) -> Option<Offer> {
    let subs = subs?;
    let personal = subs.personal.as_ref()?;
    Some(match personal.first() {
        None if subs.squad.is_some() => Offer::Claim,
        None => Offer::Upsell,
        Some(s) if s.tier == 2 => Offer::Claim,
        Some(_) => Offer::Upsell,
    })
}

pub fn mask_at(x: f32) -> f32 {
    ((x - 0.05) / 0.25).clamp(0., 1.)
}

pub fn ellipse_radii(w: f32, h: f32) -> (f32, f32) {
    let (cx, cy) = (0.8 * w, 0.68 * h);
    let (rx, ry) = (cx.min(w - cx).max(1e-3), cy.min(h - cy).max(1e-3));
    let (dx, dy) = (cx.max(w - cx), cy.max(h - cy));
    let k = ((dx / rx).powi(2) + (dy / ry).powi(2)).sqrt();
    (rx * k, ry * k)
}

pub fn overlay_at(t: f32) -> [f32; 3] {
    let t = t.clamp(0., 1.);
    for w in OVERLAY.windows(2) {
        let ((t0, a), (t1, b)) = (w[0], w[1]);
        if t <= t1 {
            let f = (t - t0) / (t1 - t0);
            return [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f];
        }
    }
    OVERLAY[2].1
}

#[derive(Clone, PartialEq)]
struct Key {
    url: &'static str,
    w: u32,
    h: u32,
    bg: [u8; 3],
    sigma: u32,
}

#[derive(Default)]
struct State {
    bytes: HashMap<&'static str, Option<Arc<Vec<u8>>>>,
    baked: Option<(Key, Arc<RenderImage>)>,
    baking: Option<Key>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn rgb(h: gpui::Hsla) -> [u8; 3] {
    let r = Rgba::from(h);
    [(r.r * 255.).round() as u8, (r.g * 255.).round() as u8, (r.b * 255.).round() as u8]
}

fn bake(bytes: &[u8], key: &Key) -> Option<RenderImage> {
    let art = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (w, h) = (key.w.max(1), key.h.max(1));
    if art.height() == 0 {
        return None;
    }
    let aw = ((art.width() as f32 * h as f32 / art.height() as f32).round() as u32).max(1);
    let art = image::imageops::resize(&art, aw, h, image::imageops::FilterType::Triangle);
    let mut base = image::RgbImage::from_pixel(w, h, image::Rgb(key.bg));
    for (x, y, p) in art.enumerate_pixels() {
        if x >= w {
            continue;
        }
        let a = p.0[3] as f32 / 255.;
        let d = base.get_pixel_mut(x, y);
        for (dv, &sv) in d.0.iter_mut().zip(&p.0[..3]) {
            *dv = (sv as f32 * a + *dv as f32 * (1. - a)).round() as u8;
        }
    }
    let step = 4u32;
    let small = image::imageops::resize(&base, (w / step).max(1), (h / step).max(1), image::imageops::FilterType::Triangle);
    let small = image::imageops::fast_blur(&small, key.sigma as f32 / 100. / step as f32);
    let blurred = image::imageops::resize(&small, w, h, image::imageops::FilterType::Triangle);
    let (rx, ry) = ellipse_radii(w as f32, h as f32);
    let (cx, cy) = (0.8 * w as f32, 0.68 * h as f32);
    let mut out = image::RgbaImage::new(w, h);
    for (x, y, p) in out.enumerate_pixels_mut() {
        let m = mask_at((x as f32 + 0.5) / w as f32);
        let (s, b) = (base.get_pixel(x, y).0, blurred.get_pixel(x, y).0);
        let t = (((x as f32 + 0.5 - cx) / rx).powi(2) + ((y as f32 + 0.5 - cy) / ry).powi(2)).sqrt();
        let o = overlay_at(t);
        let px: [u8; 3] = std::array::from_fn(|i| {
            let v = (s[i] as f32 * (1. - m) + b[i] as f32 * m) * (1. - FADE);
            (v * (1. - OVERLAY_ALPHA) + o[i] * OVERLAY_ALPHA).round().clamp(0., 255.) as u8
        });
        *p = image::Rgba([px[2], px[1], px[0], 255]);
    }
    Some(RenderImage::new(vec![image::Frame::new(out)]))
}

fn request(key: Key, cx: &mut App) {
    let (have, bytes, busy) = STATE.with(|s| {
        let s = s.borrow();
        (s.baked.as_ref().is_some_and(|(k, _)| *k == key), s.bytes.get(key.url).cloned(), s.baking.as_ref() == Some(&key))
    });
    if have || busy {
        return;
    }
    match bytes {
        None => {
            STATE.with(|s| s.borrow_mut().bytes.insert(key.url, None));
            let http = cx.http_client();
            let url = key.url;
            cx.spawn(async move |cx| {
                let Ok(mut resp) = http.get(url, Default::default(), true).await else { return };
                let mut buf = Vec::new();
                if resp.body_mut().read_to_end(&mut buf).await.is_err() {
                    return;
                }
                cx.update(|cx| {
                    STATE.with(|s| s.borrow_mut().bytes.insert(url, Some(Arc::new(buf))));
                    cx.refresh_windows();
                });
            })
            .detach();
        }
        Some(None) => {}
        Some(Some(bytes)) => {
            STATE.with(|s| s.borrow_mut().baking = Some(key.clone()));
            cx.spawn(async move |cx| {
                let k = key.clone();
                let img = cx.background_executor().spawn(async move { bake(&bytes, &k) }).await;
                cx.update(|cx| {
                    STATE.with(|s| {
                        let mut s = s.borrow_mut();
                        if s.baking.as_ref() == Some(&key) {
                            s.baking = None;
                        }
                        if let Some(img) = img {
                            s.baked = Some((key, Arc::new(img)));
                        }
                    });
                    cx.refresh_windows();
                });
            })
            .detach();
        }
    }
}

fn background(url: &'static str) -> impl IntoElement {
    let bg = rgb(c(card_tok(idx::BACKGROUND_BASE_LOWEST)));
    let sigma = f32::from(z(BLUR));
    let img = STATE.with(|s| s.borrow().baked.as_ref().filter(|(k, _)| k.url == url && k.bg == bg).map(|(_, i)| i.clone()));
    div()
        .absolute()
        .inset_0()
        .rounded(z(8.))
        .overflow_hidden()
        .children(img.map(|i| gpui::img(ImageSource::Render(i)).size_full()))
        .child(
            gpui::canvas(
                move |bounds, window: &mut Window, cx: &mut App| {
                    let sf = window.scale_factor();
                    let key = Key {
                        url,
                        w: (f32::from(bounds.size.width) * sf).round() as u32,
                        h: (f32::from(bounds.size.height) * sf).round() as u32,
                        bg,
                        sigma: (sigma * sf * 100.).round() as u32,
                    };
                    if key.w > 0 && key.h > 0 {
                        request(key, cx);
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
}

fn card_tok(i: usize) -> u32 {
    if phoenix_theme::active() == phoenix_theme::AppTheme::Light { phoenix_theme::generated::THEMES[0][i] } else { tok(i) }
}

pub fn render<H: AppHost>(has_xbox: bool, cx: &mut Context<H>) -> Option<AnyElement> {
    let offer = offer(crate::subscriptions::get().as_ref())?;
    let footer = offer == Offer::Upsell && !has_xbox;
    let narrow = narrow(phoenix_ui_kit::viewport::viewport_w_css());
    let (title, cta): (SharedString, _) = match offer {
        Offer::Claim => (
            phoenix_i18n::t!("sp.cn.xbox_claim"),
            controls::button_sm("rewards-xbox-cta", phoenix_i18n::t!("sp.cn.xbox_go"), BtnKind::OverlayPrimary).on_click(cx.listener(|app, _, _, cx| app.open_nitro_home(cx))),
        ),
        Offer::Upsell => (
            phoenix_i18n::t!("sp.cn.xbox_upsell"),
            controls::button_sm("rewards-xbox-cta", phoenix_i18n::t!("sp.cn.get_nitro"), BtnKind::OverlayPrimary)
                .on_click(cx.listener(|app, _, _, cx| app.open_nitro_settings(cx))),
        ),
    };
    let header = div()
        .flex()
        .items_center()
        .gap(z(6.))
        .mb(z(24.))
        .child(
            div()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(phoenix_i18n::t!("sp.cn.rewards")),
        )
        .child(gpui::svg().path(phoenix_theme::icons::path("nitro")).size(z(16.)).text_color(c(tok(idx::ICON_DEFAULT))));
    let top = div()
        .relative()
        .flex()
        .map(|d| if narrow { d.flex_col().items_stretch().gap(z(12.)).p(z(16.)) } else { d.min_h(z(100.)).px(z(24.)).py(z(16.)).items_center().gap(z(16.)) })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(z(16.))
                .child(gpui::img(SharedString::from(LOGO)).flex_none().w(z(110.)).h(z(88.)).object_fit(gpui::ObjectFit::Contain))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(z(20.))
                        .line_height(z(24.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(card_tok(idx::TEXT_STRONG)))
                        .child(title),
                ),
        )
        .child(div().flex_none().child(cta.when(narrow, |b| b.w_full())));
    let bottom = footer.then(|| {
        div()
            .relative()
            .flex()
            .flex_col()
            .child(div().h(z(1.)).w_full().bg(c(card_tok(if narrow { idx::BORDER_STRONG } else { idx::BORDER_SUBTLE }))))
            .child(
                div()
                    .flex()
                    .items_center()
                    .map(|d| if narrow { d.gap(z(12.)).pt(z(12.)).px(z(16.)).pb(z(16.)) } else { d.gap(z(8.)).px(z(24.)).py(z(12.)) })
                    .child(gpui::svg().path(phoenix_theme::icons::path("gift")).flex_none().size(z(16.)).text_color(c(card_tok(idx::ICON_STRONG))))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .text_size(z(14.))
                            .line_height(z(18.))
                            .text_color(c(card_tok(idx::TEXT_DEFAULT)))
                            .child(phoenix_i18n::t!("sp.cn.xbox_member"))
                            .child(
                                div()
                                    .id("rewards-xbox-link")
                                    .a11y_button(|| phoenix_i18n::t!("a11y.connect", name = "Xbox"))
                                    .text_color(c(card_tok(idx::TEXT_LINK)))
                                    .cursor_pointer()
                                    .hover(|d| d.underline())
                                    .on_click(cx.listener(|app, _, _, cx| app.connect_account("xbox", cx)))
                                    .child(phoenix_i18n::t!("sp.cn.xbox_link")),
                            ),
                    ),
            )
    });
    let card = div()
        .relative()
        .w_full()
        .mb(z(48.))
        .flex()
        .flex_col()
        .rounded(z(8.))
        .border_1()
        .border_color(c(card_tok(idx::BORDER_SUBTLE)))
        .bg(c(card_tok(idx::BACKGROUND_BASE_LOWEST)))
        .child(background(if footer { ART_FOOTER } else { ART }))
        .child(top)
        .children(bottom);
    Some(div().flex().flex_col().child(header).child(card).into_any_element())
}

pub fn narrow(viewport_css: f32) -> bool {
    viewport_css > 0. && viewport_css <= NARROW_MAX
}

pub const NARROW_MAX: f32 = 485.;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subscriptions::{Squad, Subscription};

    fn sub(tier: u8) -> Subscription {
        Subscription { plan: "p", tier, period_end: None, canceled: false }
    }

    #[test]
    fn the_card_stacks_under_the_client_breakpoint() {
        assert!(narrow(485.));
        assert!(narrow(400.));
        assert!(!narrow(486.));
        assert!(!narrow(0.));
    }

    #[test]
    fn offer_follows_the_client_eligibility() {
        assert_eq!(offer(None), None);
        assert_eq!(offer(Some(&Subs::default())), None);
        let none = Subs { personal: Some(vec![]), ..Default::default() };
        assert_eq!(offer(Some(&none)), Some(Offer::Upsell));
        let squad = Subs { personal: Some(vec![]), squad: Some(Squad::default()), ..Default::default() };
        assert_eq!(offer(Some(&squad)), Some(Offer::Claim));
        let basic = Subs { personal: Some(vec![sub(0)]), ..Default::default() };
        assert_eq!(offer(Some(&basic)), Some(Offer::Upsell));
        let nitro = Subs { personal: Some(vec![sub(2)]), ..Default::default() };
        assert_eq!(offer(Some(&nitro)), Some(Offer::Claim));
    }

    #[test]
    fn background_layers_match_the_css() {
        assert_eq!(mask_at(0.), 0.);
        assert_eq!(mask_at(0.05), 0.);
        assert!((mask_at(0.175) - 0.5).abs() < 1e-6);
        assert_eq!(mask_at(0.3), 1.);
        let (rx, ry) = ellipse_radii(695., 120.);
        let far = ((0.8f32 * 695.) / rx).powi(2) + ((0.68f32 * 120.) / ry).powi(2);
        assert!((far - 1.).abs() < 1e-4);
        assert!((rx / ry - (0.2 * 695.) / (0.32 * 120.)).abs() < 1e-3);
        assert_eq!(overlay_at(0.), [5., 75., 22.]);
        assert_eq!(overlay_at(0.5), [16., 51., 26.]);
        assert_eq!(overlay_at(2.), [26., 26., 30.]);
    }
}
