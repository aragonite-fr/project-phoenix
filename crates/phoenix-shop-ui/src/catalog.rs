use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::{Cell, RefCell};

use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder};
use phoenix_backend::backend::Backend as _;
use phoenix_theme::{generated::idx, z};
use serde_json::Value;

use crate::host::ShopHost;
use crate::model::ShopCard;
use crate::page::tk;

pub const DOCKED_MIN_W: f32 = 1400.;
pub const BAR_W: f32 = 260.;
pub const INVENTORY_MAX_W: f32 = 1124.;
pub const GRID_MIN: f32 = 246.;
pub const GRID_GAP: f32 = 24.;

pub const ITEM_TYPES: [(u32, &str); 5] =
    [(0, "shop.cat_decorations"), (2, "shop.cat_nameplates"), (1, "shop.cat_effects"), (3, "shop.cat_frames"), (1000, "shop.cat_bundles")];

pub const COLORS: [[(&str, u32, &str); 5]; 2] = [
    [
        ("COLLECTIBLES_COLOR_PURPLE", 0x9B59B6, "shop.color_purple"),
        ("COLLECTIBLES_COLOR_BLUE", 0x3498DB, "shop.color_blue"),
        ("COLLECTIBLES_COLOR_GREEN", 0x2ECC71, "shop.color_green"),
        ("COLLECTIBLES_COLOR_BROWN", 0xA0522D, "shop.color_brown"),
        ("COLLECTIBLES_COLOR_YELLOW", 0xF1C40F, "shop.color_yellow"),
    ],
    [
        ("COLLECTIBLES_COLOR_ORANGE", 0xE67E22, "shop.color_orange"),
        ("COLLECTIBLES_COLOR_RED", 0xE74C3C, "shop.color_red"),
        ("COLLECTIBLES_COLOR_PINK", 0xEC407A, "shop.color_pink"),
        ("COLLECTIBLES_COLOR_WHITE", 0xFFFFFF, "shop.color_white"),
        ("COLLECTIBLES_COLOR_BLACK", 0x262626, "shop.color_black"),
    ],
];

pub const THEMES: [(&str, &str, &str); 10] = [
    ("COLLECTIBLES_THEME_ANIME", "shop/theme-anime", "shop.theme_anime"),
    ("COLLECTIBLES_THEME_GAMING", "shop/theme-gaming", "shop.theme_gaming"),
    ("COLLECTIBLES_THEME_CUTE_COZY", "shop/theme-cozy", "shop.theme_cozy"),
    ("COLLECTIBLES_THEME_SCI_FI", "shop/theme-scifi", "shop.theme_scifi"),
    ("COLLECTIBLES_THEME_FOOD_DRINKS", "shop/theme-food", "shop.theme_food"),
    ("COLLECTIBLES_THEME_FANTASY", "shop/theme-fantasy", "shop.theme_fantasy"),
    ("COLLECTIBLES_THEME_ANIMALS_PETS", "shop/theme-animals", "shop.theme_animals"),
    ("COLLECTIBLES_THEME_NATURE", "shop/theme-nature", "shop.theme_nature"),
    ("COLLECTIBLES_THEME_MOVIES_TV_SHOWS", "shop/theme-movies", "shop.theme_movies"),
    ("COLLECTIBLES_THEME_DARK_MOODY", "shop/theme-dark", "shop.theme_dark"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Relevance,
    Recent,
    PriceAsc,
    PriceDesc,
    Popular,
}

impl Sort {
    pub const ALL: [Sort; 5] = [Sort::Relevance, Sort::Recent, Sort::PriceAsc, Sort::PriceDesc, Sort::Popular];

    pub fn params(self) -> (&'static str, &'static str) {
        match self {
            Sort::Relevance => ("relevance", "desc"),
            Sort::Recent => ("recency", "desc"),
            Sort::PriceAsc => ("price", "asc"),
            Sort::PriceDesc => ("price", "desc"),
            Sort::Popular => ("popularity", "desc"),
        }
    }

    pub fn label(self) -> SharedString {
        match self {
            Sort::Relevance => phoenix_i18n::t!("shop.sort_relevance"),
            Sort::Recent => phoenix_i18n::t!("shop.sort_recent"),
            Sort::PriceAsc => phoenix_i18n::t!("shop.sort_price_asc"),
            Sort::PriceDesc => phoenix_i18n::t!("shop.sort_price_desc"),
            Sort::Popular => phoenix_i18n::t!("shop.sort_popular"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filters {
    pub types: Vec<u32>,
    pub colors: Vec<&'static str>,
    pub themes: Vec<&'static str>,
    pub orbs: bool,
    pub third_party: bool,
    pub sort: Option<Sort>,
}

pub fn toggle<T: PartialEq>(v: &mut Vec<T>, x: T) {
    match v.iter().position(|y| *y == x) {
        Some(i) => {
            v.remove(i);
        }
        None => v.push(x),
    }
}

impl Filters {
    pub fn has_filters(&self) -> bool {
        !self.types.is_empty() || !self.colors.is_empty() || !self.themes.is_empty() || self.orbs || self.third_party
    }

    pub fn relevance_allowed(&self) -> bool {
        !self.colors.is_empty() || !self.themes.is_empty()
    }

    pub fn effective_sort(&self) -> Sort {
        self.sort.unwrap_or(if self.types.is_empty() { Sort::Recent } else { Sort::Popular })
    }

    pub fn query(&self, limit: usize) -> String {
        let mut q: Vec<String> = Vec::new();
        q.extend(self.types.iter().map(|t| format!("item_types={t}")));
        q.extend(self.colors.iter().map(|c| format!("colors={c}")));
        q.extend(self.themes.iter().map(|t| format!("themes={t}")));
        if self.orbs {
            q.push("orbs_eligible=true".into());
        }
        if self.third_party {
            q.push("is_first_party=false".into());
        }
        let (st, sd) = self.effective_sort().params();
        q.push("offset=0".into());
        q.push(format!("limit={limit}"));
        q.push(format!("sort_type={st}"));
        q.push(format!("sort_direction={sd}"));
        q.push("published_collections_only=true".into());
        q.join("&")
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Results {
    pub skus: Vec<u64>,
    pub total: u64,
}

pub fn parse_results(v: &Value) -> Results {
    let skus = v
        .get("skus")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().and_then(|s| s.parse().ok()).or_else(|| s.as_u64()))
        .collect();
    let total = v.pointer("/pagination/total").and_then(Value::as_u64).unwrap_or(0);
    Results { skus, total }
}

thread_local! {
    pub static FILTERS: RefCell<Filters> = RefCell::new(Filters::default());
    pub static BAR_OPEN: Cell<bool> = const { Cell::new(true) };
}

pub fn docked(window_w: f32) -> bool {
    window_w > DOCKED_MIN_W
}

pub fn overlay(window_w: f32) -> bool {
    window_w < DOCKED_MIN_W
}

pub fn reserved_width(window_w: f32) -> f32 {
    if BAR_OPEN.with(Cell::get) && docked(window_w) { BAR_W + 1. } else { 0. }
}

pub fn grid_columns(width: f32) -> usize {
    (((width + GRID_GAP) / (GRID_MIN + GRID_GAP)).floor() as usize).max(1)
}

pub fn shown_cards(cards: &[ShopCard], skus: &[u64]) -> Vec<ShopCard> {
    skus.iter().filter_map(|s| cards.iter().find(|k| k.sku == *s).cloned()).collect()
}

thread_local! {
    static SORT_OPEN: Cell<bool> = const { Cell::new(false) };
    static ASKED: RefCell<String> = const { RefCell::new(String::new()) };
    static RESULTS: RefCell<Option<(String, Results)>> = const { RefCell::new(None) };
}

pub fn active() -> bool {
    FILTERS.with(|f| f.borrow().has_filters())
}

fn edit<H: ShopHost>(cx: &mut Context<H>, f: impl FnOnce(&mut Filters)) {
    FILTERS.with(|x| f(&mut x.borrow_mut()));
    SORT_OPEN.with(|s| s.set(false));
    cx.notify();
}

fn ensure_results<H: ShopHost>(app: &H, query: &str, cx: &mut Context<H>) {
    if ASKED.with(|a| *a.borrow() == query) {
        return;
    }
    ASKED.with(|a| *a.borrow_mut() = query.to_owned());
    let fut = app.backend().shop_search(query.to_owned());
    let q = query.to_owned();
    cx.spawn(async move |this, cx| {
        let v = fut.await.unwrap_or(Value::Null);
        RESULTS.with(|r| *r.borrow_mut() = Some((q, parse_results(&v))));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn heading(text: SharedString) -> gpui::Div {
    div().mb(z(2.)).text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).child(text)
}

fn section() -> gpui::Div {
    div().flex().flex_col().gap(z(8.))
}

fn filter_bar<H: ShopHost>(f: &Filters, cx: &mut Context<H>) -> gpui::Div {
    let mut types = div().flex().flex_col().gap(z(16.));
    for (t, key) in ITEM_TYPES {
        let on = f.types.contains(&t);
        types = types.child(phoenix_ui_kit::controls::checkbox_option(("shop-ftype", t as usize), phoenix_i18n::t!(key), on).on_click(cx.listener(move |_, _, _, cx| edit(cx, |f| toggle(&mut f.types, t)))));
    }
    let only = div()
        .flex()
        .flex_col()
        .gap(z(16.))
        .child(phoenix_ui_kit::controls::checkbox_option("shop-forbs", phoenix_i18n::t!("shop.f_orbs"), f.orbs).on_click(cx.listener(|_, _, _, cx| edit(cx, |f| f.orbs = !f.orbs))))
        .child(phoenix_ui_kit::controls::checkbox_option("shop-fcollab", phoenix_i18n::t!("shop.f_collabs"), f.third_party).on_click(cx.listener(|_, _, _, cx| edit(cx, |f| f.third_party = !f.third_party))));
    let mut colors = section().child(heading(phoenix_i18n::t!("shop.f_colors")));
    for (r, row) in COLORS.iter().enumerate() {
        let mut line = div().flex().gap(z(8.));
        for (i, (code, rgb, key)) in row.iter().copied().enumerate() {
            let on = f.colors.contains(&code);
            let check = if rgb == 0xFFFFFF { idx::PRIMARY_530 } else { idx::WHITE };
            line = line.child(
                div()
                    .id(("shop-fcolor", r * 5 + i))
                    .relative()
                    .size(z(36.))
                    .flex_none()
                    .rounded_full()
                    .cursor_pointer()
                    .bg(gpui::rgb(rgb))
                    .border_1()
                    .border_color(tk(idx::BORDER_NORMAL))
                    .when(on, |d| d.child(div().absolute().inset(z(-4.)).rounded_full().border_2().border_color(tk(idx::BRAND_500))))
                    .child(div().absolute().inset_0().rounded_full().bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::transparent_black(), 0.), gpui::linear_color_stop(gpui::black().opacity(0.3), 1.))))
                    .when(on, |d| d.child(div().absolute().inset_0().flex().items_center().justify_center().child(gpui::svg().path(phoenix_theme::icons::path("check")).size(z(16.)).text_color(tk(check)))))
                    .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!(key)))
                    .a11y_toggle(gpui::Role::CheckBox, on, || phoenix_i18n::t!(key))
                    .on_click(cx.listener(move |_, _, _, cx| edit(cx, |f| toggle(&mut f.colors, code)))),
            );
        }
        colors = colors.child(line);
    }
    let mut themes = div().flex().flex_wrap().gap(z(8.));
    for (i, (code, icon, key)) in THEMES.iter().copied().enumerate() {
        let on = f.themes.contains(&code);
        let fg = if on { tk(idx::WHITE) } else { tk(idx::INTERACTIVE_TEXT_DEFAULT) };
        let spoken = phoenix_i18n::t!(key);
        themes = themes.child(
            div()
                .id(("shop-ftheme", i))
                .flex()
                .items_center()
                .gap(z(6.))
                .p(z(8.))
                .rounded(z(8.))
                .border_1()
                .border_color(tk(idx::BORDER_NORMAL))
                .whitespace_nowrap()
                .cursor_pointer()
                .when(on, |d| d.bg(tk(idx::BRAND_500)))
                .child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(16.)).flex_none().text_color(fg))
                .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(if on { tk(idx::WHITE) } else { tk(idx::TEXT_DEFAULT) }).child(phoenix_i18n::t!(key)))
                .a11y_toggle(gpui::Role::CheckBox, on, || spoken.clone())
                .on_click(cx.listener(move |_, _, _, cx| edit(cx, |f| toggle(&mut f.themes, code)))),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap(z(24.))
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .child(section().child(heading(phoenix_i18n::t!("shop.f_item_type"))).child(types))
        .child(section().child(heading(phoenix_i18n::t!("shop.f_show_only"))).child(only))
        .child(colors)
        .child(section().child(heading(phoenix_i18n::t!("shop.f_theme"))).child(themes))
        .when(f.has_filters(), |d| {
            d.child(
                phoenix_ui_kit::controls::button("shop-freset", phoenix_i18n::t!("shop.f_clear"), phoenix_ui_kit::controls::BtnKind::Secondary)
                    .w_full()
                    .on_click(cx.listener(|_, _, _, cx| edit(cx, |f| *f = Filters::default()))),
            )
        })
}

fn title(f: &Filters, res: Option<&Results>) -> SharedString {
    if !f.has_filters() {
        return SharedString::default();
    }
    let Some(r) = res else { return phoenix_i18n::t!("common.loading") };
    let n = r.total;
    if !f.third_party && f.types.len() == 1 {
        match f.types[0] {
            0 => return phoenix_i18n::t!("shop.count_decorations", n = n),
            2 => return phoenix_i18n::t!("shop.count_nameplates", n = n),
            1 => return phoenix_i18n::t!("shop.count_effects", n = n),
            3 => return phoenix_i18n::t!("shop.count_frames", n = n),
            1000 => return phoenix_i18n::t!("shop.count_bundles", n = n),
            _ => {}
        }
    }
    if f.types.is_empty() && f.third_party {
        return phoenix_i18n::t!("shop.count_collabs", n = n);
    }
    phoenix_i18n::t!("shop.count_results", n = n)
}

fn sort_select<H: ShopHost>(f: &Filters, cx: &mut Context<H>) -> AnyElement {
    let cur = f.effective_sort();
    let open = SORT_OPEN.with(Cell::get);
    let options: Vec<Sort> = Sort::ALL.into_iter().filter(|s| *s != Sort::Relevance || f.relevance_allowed()).collect();
    let field = div()
        .id("shop-fsort")
        .w(z(200.))
        .h(z(40.))
        .px(z(12.))
        .rounded(z(8.))
        .bg(tk(idx::INPUT_BACKGROUND_DEFAULT))
        .border_1()
        .border_color(tk(idx::INPUT_BORDER_DEFAULT))
        .flex()
        .items_center()
        .justify_between()
        .gap(z(8.))
        .cursor_pointer()
        .text_size(z(16.))
        .line_height(z(20.))
        .text_color(tk(idx::TEXT_STRONG))
        .child(div().min_w_0().truncate().child(cur.label()))
        .child(gpui::svg().path(phoenix_theme::icons::path("chevron")).size(z(18.)).flex_none().text_color(tk(idx::ICON_DEFAULT)))
        .a11y_combo(|| phoenix_ui_kit::a11y::titled(&phoenix_i18n::t!("shop.sort_by"), &cur.label()), || cur.label())
        .on_click(cx.listener(|_, _, _, cx| {
            SORT_OPEN.with(|s| s.set(!s.get()));
            cx.notify();
        }));
    let mut list = div()
        .id("shop-fsort-list")
        .occlude()
        .absolute()
        .top(z(44.))
        .left_0()
        .w(z(200.))
        .p(z(4.))
        .rounded(z(8.))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .shadow_lg()
        .flex()
        .flex_col()
        .on_mouse_down_out(cx.listener(|_, _, _, cx| {
            SORT_OPEN.with(|s| s.set(false));
            cx.notify();
        }));
    for (i, s) in options.into_iter().enumerate() {
        list = list.child(
            div()
                .id(("shop-fsort-opt", i))
                .h(z(40.))
                .px(z(8.))
                .rounded(z(4.))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(z(16.))
                .text_color(tk(if s == cur { idx::TEXT_STRONG } else { idx::TEXT_DEFAULT }))
                .when(s == cur, |d| d.bg(tk(idx::BACKGROUND_MOD_NORMAL)))
                .hover(|d| d.bg(tk(idx::BACKGROUND_MOD_SUBTLE)))
                .child(s.label())
                .a11y_selected(gpui::Role::ListBoxOption, s == cur, || s.label())
                .on_click(cx.listener(move |_, _, _, cx| edit(cx, |f| f.sort = Some(s)))),
        );
    }
    div().relative().child(field).when(open, |d| d.child(gpui::deferred(list).with_priority(30))).into_any_element()
}

pub fn render<H: ShopHost>(app: &mut H, width: f32, window: &mut Window, default_body: AnyElement, cx: &mut Context<H>) -> AnyElement {
    let window_w = f32::from(window.viewport_size().width);
    let window_h = f32::from(window.viewport_size().height);
    let f = FILTERS.with(|f| f.borrow().clone());
    let bar_open = BAR_OPEN.with(Cell::get);
    let dock = bar_open && docked(window_w);
    let float = bar_open && overlay(window_w);
    let inner = (width - if dock { BAR_W + 13. } else { 0. }).min(INVENTORY_MAX_W) - 40.;
    let cols = grid_columns(inner);
    let query = f.query(5 * cols);
    let res = if f.has_filters() {
        ensure_results(app, &query, cx);
        RESULTS.with(|r| r.borrow().as_ref().filter(|(q, _)| *q == query).map(|(_, r)| r.clone()))
    } else {
        None
    };
    let toggle_btn = phoenix_ui_kit::controls::button("shop-fbar", SharedString::default(), phoenix_ui_kit::controls::BtnKind::Secondary)
        .a11y_button(|| phoenix_i18n::t!(if bar_open { "shop.f_hide" } else { "shop.f_show" }))
        .gap(z(4.))
        .child(if bar_open { phoenix_i18n::t!("shop.f_hide") } else { phoenix_i18n::t!("shop.f_show") })
        .child(gpui::svg().path(phoenix_theme::icons::path("inbox/filter")).size(z(20.)).flex_none().text_color(tk(idx::CONTROL_SECONDARY_TEXT_DEFAULT)))
        .on_click(cx.listener(|_, _, _, cx| {
            BAR_OPEN.with(|b| b.set(!b.get()));
            cx.notify();
        }));
    let controls = div()
        .relative()
        .flex()
        .justify_between()
        .gap(z(8.))
        .min_h(z(40.))
        .pt(z(20.))
        .pb(z(24.))
        .child(div().flex().items_center().text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).child(title(&f, res.as_ref())))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(z(12.))
                        .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_DEFAULT)).child(phoenix_i18n::t!("shop.sort_by")))
                        .child(sort_select(&f, cx)),
                )
                .child(toggle_btn),
        )
        .when(float, |d| {
            d.child(gpui::deferred(
                div()
                    .id("shop-filter-overlay")
                    .occlude()
                    .absolute()
                    .top(gpui::relative(1.))
                    .right_0()
                    .w(z(BAR_W))
                    .max_h(z((window_h - 160.).max(120.)))
                    .overflow_y_scroll()
                    .rounded(z(8.))
                    .bg(tk(idx::BACKGROUND_BASE_LOWER))
                    .border_1()
                    .border_color(tk(idx::BORDER_SUBTLE))
                    .shadow_lg()
                    .pt(z(16.))
                    .pb(z(16.))
                    .pl(z(16.))
                    .on_mouse_down_out(cx.listener(|_, _, _, cx| {
                        BAR_OPEN.with(|b| b.set(false));
                        cx.notify();
                    }))
                    .child(filter_bar(&f, cx)),
            )
            .with_priority(20))
        });
    let body: AnyElement = if !f.has_filters() {
        default_body
    } else if let Some(r) = res {
        let cards = crate::page::cards_by_sku(&r.skus);
        let card_w = ((inner - GRID_GAP * (cols as f32 - 1.)) / cols as f32).max(GRID_MIN);
        let mut grid = div().flex().flex_col().gap(z(GRID_GAP)).mb(z(40.));
        for row in cards.chunks(cols) {
            let mut line = div().flex().gap(z(GRID_GAP));
            for k in row {
                line = line.child(crate::page::card(app, k, card_w, 0, cx));
            }
            grid = grid.child(line);
        }
        grid.into_any_element()
    } else {
        div().text_color(tk(idx::TEXT_MUTED)).child(phoenix_i18n::t!("common.loading")).into_any_element()
    };
    let inventory = div().flex_1().min_w_0().flex().justify_center().child(div().w_full().max_w(z(INVENTORY_MAX_W)).px(z(20.)).mb(z(60.)).flex().flex_col().child(controls).child(body));
    div()
        .w_full()
        .flex()
        .items_start()
        .child(inventory)
        .when(dock, |d| {
            d.child(div().flex_none().w(z(BAR_W + 1.)).border_l_1().border_color(tk(idx::BORDER_SUBTLE)).pl(z(12.)).pt(z(15.)).child(filter_bar(&f, cx)))
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_follows_the_client_search_params() {
        let mut f = Filters::default();
        assert!(!f.has_filters());
        toggle(&mut f.types, 2);
        toggle(&mut f.colors, "COLLECTIBLES_COLOR_RED");
        f.third_party = true;
        assert_eq!(
            f.query(20),
            "item_types=2&colors=COLLECTIBLES_COLOR_RED&is_first_party=false&offset=0&limit=20&sort_type=popularity&sort_direction=desc&published_collections_only=true"
        );
        toggle(&mut f.types, 2);
        assert_eq!(f.effective_sort(), Sort::Recent);
        assert!(f.relevance_allowed());
    }

    #[test]
    fn filter_bar_docks_above_1400_and_floats_below() {
        assert!(overlay(940.) && !docked(940.));
        assert!(!overlay(1400.) && !docked(1400.));
        assert!(docked(1920.) && !overlay(1920.));
        assert_eq!(grid_columns(1084.), 4);
        assert_eq!(grid_columns(500.), 1);
    }

    #[test]
    fn results_read_sku_ids_and_total() {
        let v = serde_json::json!({"skus": ["11", "12"], "pagination": {"total": 40, "has_more": true}});
        assert_eq!(parse_results(&v), Results { skus: vec![11, 12], total: 40 });
    }
}
