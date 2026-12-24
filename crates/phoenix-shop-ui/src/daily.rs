use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::{Cell, RefCell};

use gpui::{AnimationExt as _, AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, img, prelude::*};
use serde_json::Value;

use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::tag::Tag as _;

use crate::host::ShopHost;
use crate::model::{CARD_SIZE, CollectionSale, CountdownStyle, Home, categories, rfc3339, url};

pub const SEQUENCED_OFFER: &str = "COLLECTION_SEQUENCED_OFFER";
pub const TWELVE_DAYS_EXPERIMENT: &str = "2026-10-shop-twelve-days-promo";
pub const LARGE_SQUARE: &str = "LARGE_SQUARE";
pub const DAY_SECS: i64 = 86_400;
pub const TILE_GAP: f32 = 24.;
pub const TILE_STEP: f32 = CARD_SIZE + TILE_GAP;
pub const SCROLLED_INSET: f32 = 12.;
pub const HEADER_PAD_TOP: f32 = 41.;
pub const HEADER_PAD_START: f32 = 23.;
pub const HEADER_GAP: f32 = 10.;
pub const LOGO_H: f32 = 90.;
pub const CAROUSEL_TOP: f32 = 79.;
pub const OFFER_HEADER_INSET: f32 = 7.;
pub const OFFER_HEADER_GAP: f32 = 8.;
pub const LIST_BLEED: f32 = 4.;
pub const COPY_W: f32 = 292.;
pub const COPY_LINE: f32 = 20.;
pub const DOOR_BUMP: f32 = 14.;
pub const DOOR_SLIDE_MS: u64 = 600;
pub const DOOR_TOP: u32 = 0x295dc9;
pub const DOOR_BOTTOM: u32 = 0x7492cf;
pub const DAY_FILL: u32 = 0x0c4785;
pub const REVEALS_FILE: &str = "collectibles_sequenced_reveals.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileState {
    Locked,
    Openable,
    Hint,
    Revealed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DayOffer {
    pub day: u32,
    pub large: bool,
    pub locked: Option<SharedString>,
    pub hint: Option<SharedString>,
    pub idle: Option<SharedString>,
    pub reveal: Option<SharedString>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Daily {
    pub collection: u64,
    pub starts_at: Option<i64>,
    pub open: Option<u32>,
    pub help_article: Option<SharedString>,
    pub days: Vec<DayOffer>,
    pub products: Vec<u64>,
}

thread_local! {
    static REVEALED: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    static SLIDING: RefCell<Option<(u64, u32, std::time::Instant)>> = const { RefCell::new(None) };
    static COPY_LINES: Cell<u32> = const { Cell::new(2) };
    static COPY_MEASURED: RefCell<Option<SharedString>> = const { RefCell::new(None) };
}

pub fn days_of(v: &Value) -> Vec<DayOffer> {
    let mut days: Vec<DayOffer> = v
        .get("promotions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let day = u32::try_from(p.get("position")?.as_u64()?).ok()?;
            let assets = p.get("assets");
            let asset = |k: &str| assets.and_then(|a| url(a, k));
            Some(DayOffer {
                day,
                large: p.get("card_shape").and_then(Value::as_str) == Some(LARGE_SQUARE),
                locked: asset("locked"),
                hint: asset("hint"),
                idle: asset("idle_animation"),
                reveal: asset("reveal_animation"),
            })
        })
        .collect();
    days.sort_by_key(|d| d.day);
    days
}

pub fn has_sequenced_offer(promos: &Value) -> bool {
    promos.get("promotions").and_then(Value::as_array).into_iter().flatten().any(|p| {
        p.pointer("/tenant_metadata/collectibles/type").and_then(Value::as_str) == Some(SEQUENCED_OFFER)
    })
}

pub fn open_position(promos: &Value, collection: &str, now: i64) -> Option<u32> {
    promos.get("promotions").and_then(Value::as_array).into_iter().flatten().find_map(|p| {
        let meta = p.get("tenant_metadata")?.get("collectibles")?;
        if meta.get("type")?.as_str()? != SEQUENCED_OFFER || meta.get("collection_id")?.as_str()? != collection || !active(p, now) {
            return None;
        }
        u32::try_from(meta.get("position")?.as_u64()?).ok()
    })
}

fn active(p: &Value, now: i64) -> bool {
    rfc3339(p.get("starts_at")).is_none_or(|s| s <= now) && rfc3339(p.get("ends_at")).is_none_or(|e| e > now)
}

pub fn sequenced_sale(promos: &Value, b: &Value, now: i64) -> Option<CollectionSale> {
    let category = b.get("category_sku_id")?.as_str()?;
    promos.get("promotions").and_then(Value::as_array).into_iter().flatten().find_map(|p| {
        let meta = p.get("tenant_metadata")?.get("collectibles")?;
        if meta.get("type")?.as_str()? != SEQUENCED_OFFER || meta.get("collection_id")?.as_str()? != category {
            return None;
        }
        let ends_at = rfc3339(p.get("ends_at"))?;
        if !active(p, now) {
            return None;
        }
        let style = match meta.get("countdown_style").and_then(Value::as_str) {
            Some("LIGHT") => CountdownStyle::Light,
            Some("GRADIENT_V1") => CountdownStyle::GradientV1,
            Some("TRANSPARENT") => CountdownStyle::Transparent,
            _ => CountdownStyle::Dark,
        };
        Some(CollectionSale {
            collection_name: b.get("name").and_then(Value::as_str).unwrap_or_default().to_owned().into(),
            category: category.parse().ok(),
            percent_off: 0,
            ends_at,
            style,
            show_cta: meta.get("show_countdown_cta").and_then(Value::as_bool).unwrap_or(true),
            align_left: meta.get("countdown_position").and_then(Value::as_str) == Some("LEFT"),
            daily: true,
        })
    })
}

pub fn category_products(home: &Value, catalog: &Value, category: &str) -> Option<Vec<u64>> {
    categories(home).chain(categories(catalog)).find(|c| c.get("sku_id").and_then(Value::as_str) == Some(category)).map(|c| {
        c.get("products").and_then(Value::as_array).into_iter().flatten().filter_map(|p| p.get("sku_id")?.as_str()?.parse().ok()).collect()
    })
}

pub fn expired(offers: &Value, has_open: bool, now: i64) -> bool {
    match rfc3339(offers.get("ends_at")) {
        Some(end) => end <= now,
        None => !has_open,
    }
}

pub fn parse_daily(offers: &Value, promos: &Value, home: &Value, catalog: &Value, b: &Value, now: i64) -> Option<Daily> {
    let category = b.get("category_sku_id")?.as_str()?;
    if offers.get("collection_id")?.as_str()? != category {
        return None;
    }
    let days = days_of(offers);
    let open = open_position(promos, category, now);
    if days.is_empty() || expired(offers, open.is_some(), now) {
        return None;
    }
    Some(Daily {
        collection: category.parse().ok()?,
        starts_at: rfc3339(offers.get("starts_at")),
        open,
        help_article: offers.get("help_center_article_id").and_then(|v| v.as_str().map(str::to_owned).or_else(|| v.as_u64().map(|n| n.to_string()))).map(Into::into),
        days,
        products: category_products(home, catalog, category)?,
    })
}

pub fn hint_position(days: &[DayOffer], open: Option<u32>) -> Option<u32> {
    let floor = open.unwrap_or(0);
    days.iter().map(|d| d.day).filter(|&d| d > floor).min()
}

pub fn tile_state(day: u32, open: Option<u32>, hint: Option<u32>, open_revealed: bool) -> TileState {
    if Some(day) == hint {
        return TileState::Hint;
    }
    match open {
        None => TileState::Locked,
        Some(o) if day < o => TileState::Revealed,
        Some(o) if day == o => {
            if open_revealed {
                TileState::Revealed
            } else {
                TileState::Openable
            }
        }
        Some(_) => TileState::Locked,
    }
}

pub fn reveal_key(user: u64, collection: u64, day: u32) -> String {
    format!("{user}:{collection}:{day}")
}

pub fn with_reveal(keys: &[String], user: u64, collection: u64, day: u32) -> Vec<String> {
    let key = reveal_key(user, collection, day);
    if keys.contains(&key) {
        return keys.to_vec();
    }
    let prefix = format!("{user}:{collection}:");
    keys.iter().filter(|k| k.starts_with(&prefix)).cloned().chain(std::iter::once(key)).collect()
}

fn reveals() -> Vec<String> {
    REVEALED.with(|r| {
        r.borrow_mut()
            .get_or_insert_with(|| {
                phoenix_base::paths::config_file(REVEALS_FILE)
                    .and_then(|p| std::fs::read_to_string(p).ok())
                    .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
                    .unwrap_or_default()
            })
            .clone()
    })
}

pub fn is_revealed(user: u64, collection: u64, day: u32) -> bool {
    reveals().contains(&reveal_key(user, collection, day))
}

pub fn reveal(user: u64, collection: u64, day: u32) {
    let next = with_reveal(&reveals(), user, collection, day);
    if let Some(p) = phoenix_base::paths::config_file(REVEALS_FILE)
        && let Ok(s) = serde_json::to_string(&next)
    {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, s);
    }
    REVEALED.with(|r| *r.borrow_mut() = Some(next));
}

pub fn initial_index(days: &[DayOffer], open: Option<u32>) -> usize {
    open.and_then(|o| days.iter().position(|d| d.day == o)).map_or(0, |i| i.saturating_sub(1))
}

pub fn fit(inner: f32) -> usize {
    (((inner + TILE_GAP) / TILE_STEP).floor() as usize).max(1)
}

pub fn row_x(first: usize) -> f32 {
    if first > 0 { SCROLLED_INSET } else { 0. }
}

pub fn copy_lines() -> u32 {
    COPY_LINES.with(Cell::get)
}

pub fn countdown_h(sale: &CollectionSale, lines: u32) -> f32 {
    let pad = match sale.style {
        CountdownStyle::Transparent => 0.,
        _ => 16. + 2.,
    };
    2. * pad + 32. + 10. + COPY_LINE * lines as f32 + if sale.show_cta { 10. + 40. } else { 0. }
}

pub fn header_h(sale: Option<&CollectionSale>, lines: u32) -> f32 {
    let countdown = sale.map_or(0., |s| countdown_h(s, lines));
    match sale {
        Some(s) if s.align_left => HEADER_PAD_TOP + LOGO_H + HEADER_GAP + countdown,
        _ => HEADER_PAD_TOP + LOGO_H.max(countdown),
    }
}

pub fn hero_h(sale: Option<&CollectionSale>, lines: u32) -> f32 {
    header_h(sale, lines) + CAROUSEL_TOP + CARD_SIZE + crate::model::HERO_PAD_BOTTOM
}

pub fn wrap_lines(words: &[f32], space: f32, width: f32) -> u32 {
    let mut lines = 0;
    let mut cur = 0.;
    for &w in words {
        if lines == 0 || cur + space + w > width + 0.5 {
            lines += 1;
            cur = w;
        } else {
            cur += space + w;
        }
    }
    lines.max(1)
}

pub fn measure_copy(window: &Window) {
    let copy = phoenix_i18n::t!("shop.daily_copy");
    if COPY_MEASURED.with(|m| m.borrow().as_ref() == Some(&copy)) {
        return;
    }
    let mut font = phoenix_text::richtext::ui_font();
    font.weight = FontWeight::SEMIBOLD;
    let width = |t: &str| {
        let run = gpui::TextRun { len: t.len(), font: font.clone(), color: gpui::black(), background_color: None, underline: None, strikethrough: None };
        f32::from(window.text_system().layout_line(t, gpui::px(16.), &[run], None).width)
    };
    let words: Vec<f32> = copy.split(' ').filter(|w| !w.is_empty()).map(width).collect();
    COPY_LINES.with(|l| l.set(wrap_lines(&words, width(" "), COPY_W)));
    COPY_MEASURED.with(|m| *m.borrow_mut() = Some(copy));
}

pub fn reveal_date(code: &str, starts_at: Option<i64>, day: u32) -> Option<String> {
    use chrono::Datelike as _;
    let at = starts_at? + i64::from(day.saturating_sub(1)) * DAY_SECS;
    let local = chrono::DateTime::from_timestamp(at, 0)?.with_timezone(&chrono::Local);
    let short = phoenix_i18n::intl::month_name(code, local.month(), true).trim_end_matches('.');
    let long = phoenix_i18n::intl::month_name(code, local.month(), false);
    Some(if code.starts_with("en") {
        let dot = if short == long { "" } else { "." };
        format!("{short}{dot} {}", local.day())
    } else {
        format!("{} {}", local.day(), phoenix_i18n::intl::month_name(code, local.month(), true))
    })
}

fn tk(i: usize) -> gpui::Hsla {
    phoenix_theme::c(phoenix_theme::tok(i))
}

fn day_number(day: u32, dim: bool) -> impl IntoElement {
    div()
        .absolute()
        .left(z(8.))
        .bottom(z(9.5))
        .h(z(85.))
        .min_w(z(72.))
        .pb(z(5.))
        .pl(z(6.16))
        .pr(z(5.5))
        .flex()
        .flex_col()
        .items_center()
        .when(dim, |d| d.opacity(0.5))
        .child(
            div()
                .text_size(z(80.))
                .line_height(z(80.))
                .font_weight(FontWeight::BOLD)
                .font_family(phoenix_text::fonts::display_family(phoenix_text::fonts::NITRO))
                .text_color(gpui::rgb(DAY_FILL))
                .child(day.to_string()),
        )
}

fn door_fill(d: gpui::Div) -> gpui::Div {
    d.bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::rgb(DOOR_TOP), 0.), gpui::linear_color_stop(gpui::rgb(DOOR_BOTTOM), 1.))).shadow(vec![gpui::BoxShadow {
        color: gpui::white().opacity(0.3),
        offset: gpui::point(z(0.), z(0.)),
        blur_radius: z(10.4),
        spread_radius: z(0.),
        inset: true,
    }])
}

fn asset(u: &SharedString) -> AnyElement {
    img(u.to_string()).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover).into_any_element()
}

fn overlay_primary(id: SharedString, label: SharedString) -> gpui::Stateful<gpui::Div> {
    let spoken = label.clone();
    div()
        .id(id)
        .a11y_button(|| spoken)
        .w_full()
        .h(z(40.))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::CONTROL_OVERLAY_PRIMARY_BORDER_DEFAULT))
        .bg(tk(idx::CONTROL_OVERLAY_PRIMARY_BACKGROUND_DEFAULT))
        .hover(|s| s.bg(tk(idx::CONTROL_OVERLAY_PRIMARY_BACKGROUND_HOVER)))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(tk(idx::CONTROL_OVERLAY_PRIMARY_TEXT_DEFAULT))
        .child(label)
}

fn locked_tile(d: &DayOffer, hint: bool, starts_at: Option<i64>, block: usize) -> AnyElement {
    let group: SharedString = format!("shop-day-{block}-{}", d.day).into();
    let label = reveal_date(phoenix_i18n::locale(), starts_at, d.day).map(|date| phoenix_i18n::t!("shop.daily_reveal_on", date = date));
    door_fill(div())
        .id(group.clone())
        .group(group.clone())
        .relative()
        .size_full()
        .rounded(z(8.))
        .overflow_hidden()
        .children(d.locked.as_ref().map(asset))
        .children(d.hint.as_ref().filter(|_| hint).map(asset))
        .child(day_number(d.day, true))
        .when_some(label, |el, l| {
            el.child(
                div()
                    .absolute()
                    .left(z(8.))
                    .right(z(8.))
                    .bottom(z(8.))
                    .min_h(z(40.))
                    .py(z(7.))
                    .px(z(15.))
                    .rounded(z(8.))
                    .border_1()
                    .border_color(tk(idx::CONTROL_OVERLAY_PRIMARY_BORDER_DEFAULT))
                    .bg(tk(idx::CONTROL_OVERLAY_PRIMARY_BACKGROUND_DEFAULT))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_center()
                    .text_size(z(16.))
                    .line_height(z(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tk(idx::CONTROL_OVERLAY_PRIMARY_TEXT_DEFAULT))
                    .opacity(0.)
                    .group_hover(group, |s| s.opacity(0.5))
                    .child(l),
            )
        })
        .into_any_element()
}

fn door(d: &DayOffer, group: Option<SharedString>) -> gpui::Div {
    door_fill(div())
        .relative()
        .flex_1()
        .min_h_0()
        .rounded_t(z(8.))
        .overflow_hidden()
        .when_some(group, |el, g| el.group_hover(g, |s| s.top(z(-DOOR_BUMP))))
        .children(d.locked.as_ref().map(asset))
        .children(d.hint.as_ref().map(asset))
        .when(!d.large, |el| el.child(day_number(d.day, false)))
}

fn openable_tile<H: ShopHost>(d: &DayOffer, collection: u64, user: u64, block: usize, cx: &mut Context<H>) -> AnyElement {
    let group: SharedString = format!("shop-day-{block}-{}", d.day).into();
    let day = d.day;
    let idle = d.idle.is_some();
    let button = overlay_primary(format!("shop-day-reveal-{block}-{day}").into(), phoenix_i18n::t!("shop.daily_reveal")).on_click(cx.listener(move |_, _, _, cx| {
        cx.stop_propagation();
        reveal(user, collection, day);
        if !phoenix_base::prefs::reduced_motion() {
            SLIDING.with(|s| *s.borrow_mut() = Some((collection, day, std::time::Instant::now())));
        }
        cx.notify();
    }));
    div()
        .id(group.clone())
        .group(group.clone())
        .relative()
        .size_full()
        .rounded(z(8.))
        .children(d.idle.as_ref().map(|u| img(u.to_string()).absolute().inset_0().size_full().rounded(z(8.)).object_fit(gpui::ObjectFit::Cover)))
        .child(
            div()
                .relative()
                .size_full()
                .rounded(z(8.))
                .flex()
                .flex_col()
                .child(door(d, Some(group)))
                .child(
                    div()
                        .p(z(12.))
                        .when(!idle && !d.large, |el| el.bg(tk(idx::BACKGROUND_BRAND)))
                        .when(d.large, |el| el.absolute().left_0().right_0().bottom_0().p(z(8.)).flex().flex_col().items_start())
                        .when(d.large, |el| el.child(div().relative().h(z(85.)).mb(z(9.5)).child(day_number(day, false))))
                        .child(button),
                ),
        )
        .child(div().absolute().inset_0().rounded(z(8.)).border_2().border_color(tk(idx::BORDER_SUBTLE)))
        .into_any_element()
}

fn sliding_door(d: &DayOffer, block: usize, started: std::time::Instant) -> Option<AnyElement> {
    let elapsed = started.elapsed().as_millis() as u64;
    if elapsed >= DOOR_SLIDE_MS {
        return None;
    }
    let left = DOOR_SLIDE_MS - elapsed;
    let start = elapsed as f32 / DOOR_SLIDE_MS as f32;
    Some(
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .child(door(d, None))
            .child(div().h(z(64.)))
            .with_animation(
                gpui::ElementId::Name(format!("shop-day-slide-{block}-{}", d.day).into()),
                gpui::Animation::new(std::time::Duration::from_millis(left)),
                move |s, t| {
                    let p = start + (1. - start) * t;
                    let k = p * p * p;
                    s.top(z(-CARD_SIZE * k))
                },
            )
            .into_any_element(),
    )
}

pub fn tile<H: ShopHost>(app: &H, home: &Home, daily: &Daily, d: &DayOffer, hint: Option<u32>, block: usize, cx: &mut Context<H>) -> AnyElement {
    let user = app.me().id.0;
    let state = tile_state(d.day, daily.open, hint, daily.open == Some(d.day) && is_revealed(user, daily.collection, d.day));
    let body = match state {
        TileState::Revealed => {
            let card = daily
                .products
                .get(d.day.saturating_sub(1) as usize)
                .and_then(|sku| home.cards.get(sku))
                .map(|k| crate::page::card(app, k, CARD_SIZE, crate::collection::CAROUSEL_SCOPE + block, cx));
            let slide = SLIDING.with(|s| *s.borrow()).filter(|(c, day, _)| *c == daily.collection && *day == d.day).and_then(|(_, _, at)| sliding_door(d, block, at));
            if slide.is_none() {
                SLIDING.with(|s| {
                    let mut s = s.borrow_mut();
                    if s.is_some_and(|(c, day, _)| c == daily.collection && day == d.day) {
                        *s = None;
                    }
                });
            }
            div().relative().size_full().children(card).children(slide).into_any_element()
        }
        TileState::Openable => openable_tile(d, daily.collection, user, block, cx),
        TileState::Hint => locked_tile(d, true, daily.starts_at, block),
        TileState::Locked => locked_tile(d, false, daily.starts_at, block),
    };
    let day = d.day;
    div()
        .node("card", move || format!("shop-day-{block}-{day}"))
        .flex_none()
        .w(z(CARD_SIZE))
        .h(z(CARD_SIZE))
        .relative()
        .rounded(z(8.))
        .bg(tk(idx::BACKGROUND_BASE_LOW))
        .child(body)
        .into_any_element()
}

fn offer_header<H: ShopHost>(daily: &Daily, cx: &mut Context<H>) -> AnyElement {
    let collection = daily.collection;
    let help = daily.help_article.clone();
    let title = div()
        .flex()
        .items_center()
        .gap(z(4.))
        .child(div().text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_STRONG)).child(phoenix_i18n::t!("shop.daily_deals")))
        .when_some(help, |d, id| {
            let url = format!("https://support.discord.com/hc/{}/articles/{id}", phoenix_i18n::locale().to_lowercase());
            d.child(
                div()
                    .id("shop-daily-help")
                    .flex()
                    .cursor_pointer()
                    .a11y_button(|| phoenix_i18n::t!("a11y.help"))
                    .on_click(move |_, _, cx| cx.open_url(&url))
                    .child(gpui::svg().path(phoenix_theme::icons::path("info")).size(z(18.)).flex_none().text_color(tk(idx::ICON_OVERLAY_LIGHT))),
            )
        });
    let view_all = div()
        .id("shop-daily-view-all")
        .flex_none()
        .h(z(40.))
        .px(z(16.))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::CONTROL_OVERLAY_SECONDARY_BORDER_DEFAULT))
        .bg(tk(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_DEFAULT))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(tk(idx::CONTROL_OVERLAY_SECONDARY_TEXT_DEFAULT))
        .a11y_button(|| phoenix_i18n::t!("shop.daily_view_all"))
        .on_click(cx.listener(move |_, _, _, cx| {
            crate::page::open_collection(collection);
            cx.notify();
        }))
        .child(phoenix_i18n::t!("shop.daily_view_all"));
    div()
        .node("region", || "shop-daily-header".into())
        .absolute()
        .left(z(OFFER_HEADER_INSET))
        .right_0()
        .top(z(-(LIST_BLEED + OFFER_HEADER_GAP + 40.)))
        .h(z(40.))
        .flex()
        .items_end()
        .justify_between()
        .gap(z(8.))
        .child(title)
        .child(view_all)
        .into_any_element()
}

pub fn carousel<H: ShopHost>(app: &H, home: &Home, block: usize, daily: &Daily, inner: f32, cx: &mut Context<H>) -> AnyElement {
    let n = fit(inner);
    let len = daily.days.len();
    let initial = initial_index(&daily.days, daily.open).min(len.saturating_sub(n));
    let first = crate::page::carousel_index(block, initial).min(len.saturating_sub(n));
    let hint = hint_position(&daily.days, daily.open);
    let mut row = div().absolute().top_0().left(z(row_x(first))).flex().gap(z(TILE_GAP));
    for d in daily.days.iter().skip(first).take(n + 1) {
        row = row.child(tile(app, home, daily, d, hint, block, cx));
    }
    div()
        .node("region", move || format!("shop-daily-{block}"))
        .relative()
        .w_full()
        .h(z(CARD_SIZE))
        .mt(z(CAROUSEL_TOP))
        .child(offer_header(daily, cx))
        .child(
            div()
                .absolute()
                .top(z(-LIST_BLEED))
                .bottom(z(-LIST_BLEED))
                .left(z(-LIST_BLEED))
                .right(z(-LIST_BLEED))
                .overflow_hidden()
                .child(div().absolute().top(z(LIST_BLEED)).left(z(LIST_BLEED)).right(z(LIST_BLEED)).h(z(CARD_SIZE)).child(row))
                .when(first > 0, |d| d.child(crate::page::carousel_arrow(format!("shop-prev-{block}").into(), "nav/back", true, block, (len, n, initial), cx)))
                .when(first + n < len, |d| d.child(crate::page::carousel_arrow(format!("shop-next-{block}").into(), "nav/forward", false, block, (len, n, initial), cx))),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn offers() -> Value {
        json!({
            "collection_id": "77",
            "starts_at": "2026-12-01T17:00:00+00:00",
            "ends_at": "2026-12-13T17:00:00+00:00",
            "help_center_article_id": "4242",
            "promotions": (1..=12).rev().map(|p| json!({"position": p, "card_shape": if p == 12 { "LARGE_SQUARE" } else { "SMALL_SQUARE" }, "assets": {"locked": format!("https://cdn/l{p}.png"), "hint": format!("https://cdn/h{p}.png")}})).collect::<Vec<_>>()
        })
    }

    fn promos(position: u64, ends: &str) -> Value {
        json!({"promotions": [{
            "starts_at": "2026-12-08T17:00:00+00:00",
            "ends_at": ends,
            "tenant_metadata": {"collectibles": {"type": "COLLECTION_SEQUENCED_OFFER", "collection_id": "77", "position": position, "countdown_style": "TRANSPARENT", "show_countdown_cta": false, "countdown_position": "LEFT"}}
        }]})
    }

    fn now() -> i64 {
        chrono::DateTime::parse_from_rfc3339("2026-12-09T13:19:00+00:00").unwrap().timestamp()
    }

    #[test]
    fn the_client_tile_states_follow_the_open_day() {
        let days = days_of(&offers());
        assert_eq!(days.iter().map(|d| d.day).collect::<Vec<_>>(), (1..=12).collect::<Vec<_>>());
        assert!(days[11].large && !days[0].large);
        let hint = hint_position(&days, Some(8));
        assert_eq!(hint, Some(9));
        let states: Vec<TileState> = days.iter().map(|d| tile_state(d.day, Some(8), hint, false)).collect();
        assert_eq!(&states[..7], &[TileState::Revealed; 7]);
        assert_eq!(states[7], TileState::Openable);
        assert_eq!(states[8], TileState::Hint);
        assert_eq!(&states[9..], &[TileState::Locked; 3]);
        assert_eq!(tile_state(8, Some(8), hint, true), TileState::Revealed);
        assert_eq!(tile_state(1, None, hint_position(&days, None), false), TileState::Hint);
        assert_eq!(tile_state(2, None, Some(1), false), TileState::Locked);
        assert_eq!(initial_index(&days, Some(8)), 6);
        assert_eq!(initial_index(&days, None), 0);
    }

    #[test]
    fn the_daily_block_needs_the_offers_the_open_day_and_the_category() {
        let b = json!({"type": 0, "category_sku_id": "77", "name": "12 Days"});
        let home = json!({"categories": [{"sku_id": "77", "products": [{"sku_id": "1"}, {"sku_id": "2"}]}]});
        let d = parse_daily(&offers(), &promos(8, "2026-12-09T17:00:00+00:00"), &home, &Value::Null, &b, now()).expect("daily");
        assert_eq!((d.collection, d.open, d.products.clone()), (77, Some(8), vec![1, 2]));
        assert_eq!(d.help_article.as_deref(), Some("4242"));
        assert!(parse_daily(&offers(), &promos(8, "2026-12-09T17:00:00+00:00"), &Value::Null, &Value::Null, &b, now()).is_none());
        let other = json!({"type": 0, "category_sku_id": "78"});
        assert!(parse_daily(&offers(), &Value::Null, &home, &Value::Null, &other, now()).is_none());
        let late = chrono::DateTime::parse_from_rfc3339("2026-12-14T00:00:00+00:00").unwrap().timestamp();
        assert!(parse_daily(&offers(), &Value::Null, &home, &Value::Null, &b, late).is_none());
        let s = sequenced_sale(&promos(8, "2026-12-09T17:00:00+00:00"), &b, now()).expect("countdown");
        assert!(s.daily && s.align_left && !s.show_cta && s.style == CountdownStyle::Transparent);
        assert!(sequenced_sale(&promos(8, "2026-12-09T13:00:00+00:00"), &b, now()).is_none());
    }

    #[test]
    fn the_promotion_hero_is_as_tall_as_the_dump() {
        let s = sequenced_sale(&promos(8, "2026-12-09T17:00:00+00:00"), &json!({"category_sku_id": "77"}), now()).unwrap();
        assert_eq!(header_h(Some(&s), 2), 223.);
        assert_eq!(hero_h(Some(&s), 2), 572.);
        assert_eq!(fit(832.667), 3);
        assert_eq!((row_x(0), row_x(6)), (0., 12.));
        assert_eq!(wrap_lines(&[50., 50., 50.], 4., 104.), 2);
        assert_eq!(wrap_lines(&[], 4., 104.), 1);
    }

    #[test]
    fn a_reveal_keeps_only_the_same_collection() {
        let keys = vec!["1:77:7".to_owned(), "1:66:3".to_owned()];
        assert_eq!(with_reveal(&keys, 1, 77, 8), vec!["1:77:7".to_owned(), "1:77:8".to_owned()]);
        assert_eq!(with_reveal(&keys, 1, 77, 7), keys);
    }
}
