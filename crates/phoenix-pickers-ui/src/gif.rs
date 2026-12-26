use std::{rc::Rc, time::Duration};

use gpui::{App, AnyElement, Context, FontWeight, ObjectFit, ParentElement, SharedString, Styled, StyledImage, Window, div, img, prelude::*, px};
use phoenix_backend::{backend::Backend, types::pickers::{GifHome, GifItem}};
use phoenix_host::AppHost;
use phoenix_theme::{c, generated::idx, tok};
use phoenix_ui_kit::{scrollbar::{self, Bar}, tag::Tag as _};

use crate::parts::empty_state;

#[derive(Default)]
pub struct GifState {
    pub home: Option<GifHome>,
    pub home_loading: bool,
    pub shown: Option<String>,
    pub results: Vec<GifItem>,
    pub loading: bool,
    pub error: Option<SharedString>,
    pub seq: u64,
}

impl gpui::Global for GifState {}

const GAP: f32 = 12.;
const COL_GAP: f32 = 11.;
const PAD: f32 = 12.;
const TILE_H: f32 = 110.;

pub fn load_home<H: AppHost>(app: &mut H, cx: &mut Context<H>) {
    let g = &mut cx.global_mut::<GifState>();
    if g.home.is_some() || g.home_loading {
        return;
    }
    g.home_loading = true;
    let fut = app.backend().gif_trending();
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |_, cx| {
            let g = &mut cx.global_mut::<GifState>();
            g.home_loading = false;
            match res {
                Ok(h) => g.home = Some(h),
                Err(e) => g.error = Some(e.0.into()),
            }
            cx.notify();
        });
    })
    .detach();
}

pub fn search_debounced<H: AppHost>(_app: &mut H, q: String, cx: &mut Context<H>) {
    let g = &mut cx.global_mut::<GifState>();
    g.seq += 1;
    let seq = g.seq;
    if q.trim().is_empty() {
        g.shown = None;
        g.results.clear();
        g.loading = false;
        return;
    }
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(Duration::from_millis(350)).await;
        let _ = this.update(cx, move |app, cx| {
            if cx.global::<GifState>().seq == seq {
                run(app, q, cx);
            }
        });
    })
    .detach();
}

pub fn run<H: AppHost>(app: &mut H, q: String, cx: &mut Context<H>) {
    let g = &mut cx.global_mut::<GifState>();
    g.seq += 1;
    let seq = g.seq;
    g.loading = true;
    g.error = None;
    let fut = if q.is_empty() { app.backend().gif_trending_gifs() } else { app.backend().gif_search(q.clone()) };
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |_, cx| {
            let g = &mut cx.global_mut::<GifState>();
            if g.seq != seq {
                return;
            }
            g.loading = false;
            g.shown = Some(q);
            match res {
                Ok(v) => g.results = v,
                Err(e) => {
                    g.results.clear();
                    g.error = Some(e.0.into());
                }
            }
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

pub fn col_width(picker_w: f32) -> f32 {
    (picker_w - 2. - 2. * PAD - COL_GAP) / 2.
}

pub fn show_favorites(favs: Vec<GifItem>, cx: &mut App) {
    let g = cx.global_mut::<GifState>();
    g.seq += 1;
    g.loading = false;
    g.error = None;
    g.shown = Some(phoenix_i18n::t!("picker.favorites").to_string());
    g.results = favs;
}

#[derive(Clone)]
pub enum GifEvent {
    Favorites,
    Trending,
    Category(SharedString),
    Pick(GifItem),
}

pub type OnGifEvent = Rc<dyn Fn(GifEvent, &mut Window, &mut App)>;
pub type FavoriteButton = Box<dyn Fn(usize, &GifItem, SharedString, &App) -> AnyElement>;

pub struct GifBody {
    pub typed: bool,
    pub favs: Vec<GifItem>,
    pub picker: Option<gpui::EntityId>,
    pub col_w: f32,
    pub on_event: OnGifEvent,
    pub favorite: FavoriteButton,
}

pub fn render_body(props: GifBody, cx: &App) -> AnyElement {
    let g = cx.global::<GifState>();
    let GifBody { typed, favs, picker, col_w, on_event, favorite } = props;
    let content: AnyElement = if g.shown.is_none() && !typed {
        let Some(home) = g.home.clone() else {
            return empty_state(if g.home_loading { phoenix_i18n::t!("picker.loading_gifs") } else { phoenix_i18n::t!("picker.gifs_unavailable") });
        };
        let (fe, te) = (on_event.clone(), on_event.clone());
        let mut tiles: Vec<AnyElement> = vec![
            tile(("gif-favorites", 0), phoenix_i18n::t!("picker.favorites"), favorite_tile_preview(&favs, picker), col_w, true, None)
                .on_click(move |_, w, cx| fe(GifEvent::Favorites, w, cx))
                .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("picker.favorites")))
                .into_any_element(),
            tile(("gif-trending", 0), phoenix_i18n::t!("picker.trending"), home.trending_preview.clone(), col_w, false, Some("picker/trending"))
                .on_click(move |_, w, cx| te(GifEvent::Trending, w, cx))
                .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("picker.trending")))
                .into_any_element(),
        ];
        for (i, cat) in home.categories.iter().enumerate() {
            let name = cat.name.clone();
            let e = on_event.clone();
            tiles.push(
                tile(("gif-cat", i), cat.name.clone(), Some(cat.preview.clone()), col_w, false, None)
                    .on_click(move |_, w, cx| e(GifEvent::Category(name.clone()), w, cx))
                    .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || cat.name.clone()))
                    .into_any_element(),
            );
        }
        div().flex().flex_wrap().gap_x(px(COL_GAP)).gap_y(px(GAP)).children(tiles).into_any_element()
    } else if g.loading && g.results.is_empty() {
        return empty_state(phoenix_i18n::t!("picker.loading_gifs"));
    } else if g.results.is_empty() {
        return empty_state(if g.error.is_some() { phoenix_i18n::t!("picker.gifs_unavailable") } else { phoenix_i18n::t!("picker.no_gifs") });
    } else {
        let mut cols: [(f32, Vec<AnyElement>); 2] = [(0., Vec::new()), (0., Vec::new())];
        for (i, gif) in g.results.iter().enumerate() {
            let h = if gif.width > 0 { col_w * gif.height as f32 / gif.width as f32 } else { col_w * 0.75 };
            let h = h.clamp(60., 400.);
            let k = if cols[0].0 <= cols[1].0 { 0 } else { 1 };
            cols[k].0 += h + GAP;
            let item = gif.clone();
            let fav_group: SharedString = format!("gif-fav-pick-{i}").into();
            let e = on_event.clone();
            cols[k].1.push(
                div()
                    .id(("gif", i))
                    .relative()
                    .group(fav_group.clone())
                    .w(px(col_w))
                    .h(px(h))
                    .rounded(px(5.))
                    .overflow_hidden()
                    .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                    .when(phoenix_theme::high_contrast(), hc_outline)
                    .cursor_pointer()
                    .hover(|s| s.border_2().border_color(c(tok(idx::BORDER_FOCUS))))
                    .on_click(move |_, w, cx| e(GifEvent::Pick(item.clone()), w, cx))
                    .child({
                        let mut im = img(gif.preview.clone());
                        if let Some(cache) = phoenix_media::lru::chat() {
                            im = im.image_cache(&cache);
                        }
                        im.id(phoenix_media::anim_id(&gif.preview)).size_full().rounded(px(5.)).object_fit(ObjectFit::Cover)
                    })
                    .child(favorite(i, gif, fav_group, cx))
                    .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || gif_label(i, &gif.url)))
                    .into_any_element(),
            );
        }
        let [(_, a), (_, b)] = cols;
        div()
            .flex()
            .gap(px(COL_GAP))
            .child(div().flex().flex_col().gap(px(GAP)).children(a))
            .child(div().flex().flex_col().gap(px(GAP)).children(b))
            .into_any_element()
    };
    scrollbar::host(Bar::ThinFade)
        .size_full()
        .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
        .tag(|| "gif-grid".into())
        .child(div().id("gif-scroll").size_full().overflow_y_scroll().track_scroll(&scrollbar::handle("gif-scroll")).p(px(PAD)).child(content))
        .children(scrollbar::bar_for("gif-scroll", Bar::ThinFade))
        .into_any_element()
}

const GIF_HOSTS: [&str; 5] = ["klipy.com", "tenor.com", "giphy.com", "media.tenor.com", "static.klipy.com"];

pub fn picked_gif_content(gif: &GifItem) -> String {
    gif.url.trim().to_string()
}

pub fn is_picked_gif(content: &str) -> bool {
    let c = content.trim();
    let Some(rest) = c.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?']).next().unwrap_or_default().to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    !c.contains(char::is_whitespace) && (GIF_HOSTS.contains(&host) || c.ends_with(".gif"))
}

fn gif_label(i: usize, url: &str) -> SharedString {
    let slug = url.split(['?', '#']).next().unwrap_or_default().trim_end_matches('/').rsplit('/').next().unwrap_or_default();
    phoenix_i18n::t!("a11y.gif_n", n = i + 1, name = slug.replace('-', " "))
}

fn hc_outline<E: Styled>(d: E) -> E {
    d.border_1().border_color(c(tok(idx::BORDER_STRONG)))
}

fn tile(id: (&'static str, usize), name: SharedString, preview: Option<SharedString>, w: f32, blurple: bool, icon: Option<&'static str>) -> gpui::Stateful<gpui::Div> {
    let fade = if blurple { c(tok(idx::BACKGROUND_BRAND)).opacity(0.8) } else { c(tok(idx::BACKGROUND_SCRIM)) };
    div()
        .id(id)
        .relative()
        .w(px(w))
        .h(px(TILE_H))
        .flex_none()
        .rounded(px(5.))
        .overflow_hidden()
        .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
        .when(phoenix_theme::high_contrast(), hc_outline)
        .cursor_pointer()
        .when_some(preview, |d, u| {
            let mut im = img(u.clone());
            if let Some(cache) = phoenix_media::lru::chat() {
                im = im.image_cache(&cache);
            }
            d.child(im.id(phoenix_media::anim_id(&u)).absolute().inset_0().size_full().rounded(px(5.)).object_fit(ObjectFit::Cover))
        })
        .child(div().absolute().inset_0().rounded(px(4.)).bg(fade).hover(|s| s.bg(fade.opacity(0.5))))
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(16.))
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui::white())
                .when_some(icon, |d, i| d.child(gpui::svg().path(phoenix_theme::icons::path(i)).size(px(20.)).mr(px(4.)).text_color(gpui::white())))
                .child(name),
        )
}

thread_local! {
    static FAVORITE_TILE: std::cell::RefCell<(Option<gpui::EntityId>, usize)> = const { std::cell::RefCell::new((None, 0)) };
    static PINNED_FAVORITE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

pub fn pin_favorite_tile(url_part: Option<String>) {
    PINNED_FAVORITE.with(|p| *p.borrow_mut() = url_part);
}

fn favorite_tile_preview(favs: &[GifItem], picker: Option<gpui::EntityId>) -> Option<SharedString> {
    if favs.is_empty() {
        return None;
    }
    if let Some(key) = PINNED_FAVORITE.with(|p| p.borrow().clone()) {
        let stem = key.rsplit('/').next().unwrap_or(key.as_str());
        let hit = |part: &str| favs.iter().find(|g| g.url.contains(part) || g.preview.contains(part));
        if let Some(g) = hit(key.as_str()).or_else(|| hit(stem)) {
            return Some(g.preview.clone());
        }
    }
    let ix = FAVORITE_TILE.with(|t| {
        let mut t = t.borrow_mut();
        if t.0 != picker {
            use std::hash::BuildHasher;
            *t = (picker, std::collections::hash_map::RandomState::new().hash_one(picker) as usize);
        }
        t.1
    });
    favs.get(ix % favs.len()).map(|g| g.preview.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_api::rest::{CreateMessage, agent_scope};
    use reqwest::Method;

    #[test]
    fn picked_gif_message_is_built_and_kept_inside_the_test_channels() {
        const FIX: agent_scope::TestChannels = agent_scope::TestChannels { text: 9000000000000000001, general: 9000000000000000002, voice: 9000000000000000003, voice2: Some(9000000000000000004), activity: None };
        assert!(agent_scope::install(FIX));
        let gif = GifItem { url: "https://klipy.com/gifs/scuba-scuba-cat".into(), preview: "https://static.klipy.com/ii/k/4f/0f/x.gif".into(), width: 498, height: 280 };
        let content = picked_gif_content(&gif);
        assert_eq!(content, "https://klipy.com/gifs/scuba-scuba-cat");
        assert!(is_picked_gif(&content));
        assert!(is_picked_gif("https://tenor.com/view/x-123"));
        assert!(!is_picked_gif("https://example.com/a b"));
        assert!(!is_picked_gif("https://klipy.com.evil.example/x"));
        let body = serde_json::to_value(CreateMessage::text(format!("[Test Phoenix] envoyé depuis le client Rust (Phoenix) — GIF du sélecteur\n{content}"))).unwrap();
        assert!(body["content"].as_str().is_some_and(|c| c.starts_with("[Test Phoenix]") && c.ends_with(&content)));
        let path = |c: u64| format!("/channels/{c}/messages");
        assert!(agent_scope::allows(&Method::POST, &path(FIX.text), Some(&body)));
        assert!(agent_scope::allows(&Method::POST, &path(FIX.general), Some(&body)));
        assert!(!agent_scope::allows(&Method::POST, &path(1507838362562859119), Some(&body)));
        assert!(!agent_scope::allows(&Method::POST, &path(FIX.voice), Some(&body)));
        assert!(phoenix_api::trap::refusal(&Method::POST, &path(1507838362562859119), Some(&body)).is_some());
    }
}
