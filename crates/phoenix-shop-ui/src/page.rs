use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::{Cell, RefCell};

use phoenix_ui_kit::tooltip::Tipped as _;
use gpui::{AnimationExt as _, AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, img, prelude::*};
use serde_json::Value;

use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::tag::Tag as _;

use crate::host::ShopHost;
use phoenix_backend::backend::Backend as _;
use crate::model::*;
pub use phoenix_backend::rest::shop::game_shop_ids;

thread_local! {
    static CARDS: RefCell<Option<Vec<ShopCard>>> = const { RefCell::new(None) };
    static HOME: RefCell<Option<std::rc::Rc<Home>>> = const { RefCell::new(None) };
    static CAROUSEL: RefCell<std::collections::HashMap<usize, usize>> = RefCell::new(std::collections::HashMap::new());
    static REQUESTED: Cell<bool> = const { Cell::new(false) };
    static WISH_REQUESTED: Cell<bool> = const { Cell::new(false) };
    static PROMO_TAB: RefCell<Option<(SharedString, u64)>> = const { RefCell::new(None) };
    static TAB: Cell<usize> = const { Cell::new(0) };
    static GAME_SHOPS: RefCell<Vec<GameShop>> = const { RefCell::new(Vec::new()) };
    static HEAD_MENU: Cell<Option<HeadMenu>> = const { Cell::new(None) };
    static HEAD_BOUNDS: Cell<[Option<gpui::Bounds<gpui::Pixels>>; 2]> = const { Cell::new([None; 2]) };
    static ORBS_HOME: RefCell<Option<std::rc::Rc<Home>>> = const { RefCell::new(None) };
    static ORBS_REQUESTED: Cell<bool> = const { Cell::new(false) };
    static CATEGORIES: RefCell<std::rc::Rc<Vec<crate::collection::Category>>> = RefCell::new(std::rc::Rc::new(Vec::new()));
    static COLLECTION: Cell<Option<u64>> = const { Cell::new(None) };
    static ORBS: Cell<Option<u64>> = const { Cell::new(None) };
    static BALANCE_ASKED: Cell<bool> = const { Cell::new(false) };
    static SEARCH_OPEN: Cell<bool> = const { Cell::new(false) };
    static SEARCH: RefCell<Option<gpui::Entity<gpui_component::input::InputState>>> = const { RefCell::new(None) };
    static WISHED: RefCell<Vec<phoenix_backend::types::wishlist::WishItem>> = const { RefCell::new(Vec::new()) };
    static WISH_HOVER: RefCell<Option<SharedString>> = const { RefCell::new(None) };
    static WISH_CLICK: RefCell<Option<(SharedString, u32)>> = const { RefCell::new(None) };
}

fn wish_heart(id: &SharedString, on: bool) -> AnyElement {
    let motion = !phoenix_base::prefs::reduced_motion();
    let hovered = WISH_HOVER.with(|h| h.borrow().as_ref() == Some(id));
    let click = WISH_CLICK.with(|c| c.borrow().as_ref().filter(|(i, _)| i == id).map(|(_, n)| *n)).filter(|_| motion);
    let pink: gpui::Hsla = gpui::rgb(WISH_PINK).into();
    let icon = if on || click.is_some() { glyph("heart", 20., pink) } else { glyph("heart-outline", 20., tk(idx::ICON_STRONG)) };
    let icon = if hovered && motion && !on && click.is_none() {
        icon.with_animation(
            gpui::ElementId::Name(format!("{id}-pulse").into()),
            gpui::Animation::new(std::time::Duration::from_millis(WISH_PULSE_MS)).repeat(),
            |s, t| {
                let k = wish_pulse_scale(t);
                s.with_transformation(gpui::Transformation::scale(gpui::size(k, k)))
            },
        )
        .into_any_element()
    } else {
        icon.into_any_element()
    };
    div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .child(icon)
        .children(click.map(|n| {
            div().absolute().inset_0().flex().items_center().justify_center().child(glyph("heart", 20., gpui::white()).with_animation(
                gpui::ElementId::Name(format!("{id}-click-{n}").into()),
                gpui::Animation::new(std::time::Duration::from_millis(WISH_CLICK_MS)),
                move |s, t| {
                    let k = wish_click_scale(t);
                    s.with_transformation(gpui::Transformation::scale(gpui::size(k, k))).text_color(gpui::white().blend(pink.opacity(wish_click_pink(t))))
                },
            ))
        }))
        .into_any_element()
}

fn start_wish_click<H: ShopHost>(id: SharedString, cx: &mut Context<H>) {
    if phoenix_base::prefs::reduced_motion() {
        return;
    }
    let n = WISH_CLICK.with(|c| {
        let n = c.borrow().as_ref().map_or(0, |(_, n)| n.wrapping_add(1));
        *c.borrow_mut() = Some((id, n));
        n
    });
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(std::time::Duration::from_millis(WISH_CLICK_MS)).await;
        WISH_CLICK.with(|c| {
            if c.borrow().as_ref().is_some_and(|(_, m)| *m == n) {
                *c.borrow_mut() = None;
            }
        });
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

pub fn ensure_wishlist<H: ShopHost>(app: &H, cx: &mut Context<H>) {
    if WISH_REQUESTED.with(|r| r.replace(true)) {
        return;
    }
    let wishlist = app.backend().wishlist(app.me().id);
    cx.spawn(async move |this, cx| {
        let items = wishlist.await.unwrap_or_default();
        WISHED.with(|w| *w.borrow_mut() = items);
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

pub fn wishlist_empty() -> bool {
    WISHED.with(|w| w.borrow().is_empty())
}

pub fn wished(sku: u64) -> Option<phoenix_backend::types::wishlist::WishItem> {
    let sku = sku.to_string();
    WISHED.with(|w| w.borrow().iter().find(|it| it.sku.as_ref() == sku).cloned())
}

pub fn orbs_balance<H: ShopHost>(app: &H, cx: &mut Context<H>) -> Option<u64> {
    if !BALANCE_ASKED.with(|r| r.replace(true)) {
        let orbs = app.backend().orbs_balance();
        cx.spawn(async move |this, cx| {
            if let Ok(Some(b)) = orbs.await {
                ORBS.with(|o| o.set(Some(b)));
                let _ = this.update(cx, |_, cx| cx.notify());
            }
        })
        .detach();
    }
    ORBS.with(Cell::get)
}

fn text_w(window: &Window, text: &str, size: f32, weight: FontWeight) -> f32 {
    let mut font = phoenix_text::richtext::ui_font();
    font.weight = weight;
    let run = gpui::TextRun { len: text.len(), font, color: gpui::black(), background_color: None, underline: None, strikethrough: None };
    f32::from(window.text_system().layout_line(text, gpui::px(size), &[run], None).width)
}

fn ensure_loaded<H: ShopHost>(app: &H, cx: &mut Context<H>) {
    if REQUESTED.with(|r| r.replace(true)) {
        return;
    }
    ensure_wishlist(app, cx);
    let shops = app.backend().game_shops();
    cx.spawn(async move |this, cx| {
        if let Ok(v) = shops.await {
            GAME_SHOPS.with(|g| *g.borrow_mut() = parse_game_shops(&v));
            let _ = this.update(cx, |_, cx| cx.notify());
        }
    })
    .detach();
    let orbs = app.backend().orbs_balance();
    cx.spawn(async move |this, cx| {
        if let Ok(b) = orbs.await {
            ORBS.with(|o| o.set(b));
            let _ = this.update(cx, |_, cx| cx.notify());
        }
    })
    .detach();
    let fut = app.backend().shop_storefront();
    let home = app.backend().shop_home();
    let promos = app.backend().storefront_promotions();
    cx.spawn(async move |this, cx| {
        let v = fut.await.unwrap_or(Value::Null);
        let h = home.await.unwrap_or(Value::Null);
        let p = promos.await.unwrap_or(Value::Null);
        PROMO_TAB.with(|t| *t.borrow_mut() = promotion_tab(&p));
        let o = if crate::daily::has_sequenced_offer(&p) {
            let Ok((offers, exps)) = this.update(cx, |a, _| (a.backend().sequenced_offers(), a.backend().user_experiments())) else { return };
            let on = exps.await.is_ok_and(|l| phoenix_api::rest::experiments::bucket(&l, crate::daily::TWELVE_DAYS_EXPERIMENT) == 1);
            if on { offers.await.unwrap_or(Value::Null) } else { Value::Null }
        } else {
            Value::Null
        };
        let now = chrono::Utc::now().timestamp();
        let built = cx.background_executor().spawn(async move { (parse(&v), parse_home_full(&h, &v, &p, &o, now), crate::collection::parse_categories(&v)) }).await;
        let ticking = built.1.blocks.iter().any(|b| matches!(b, Block::Hero { sale: Some(_), .. }));
        let skus = home_skus(&built.1);
        CARDS.with(|c| *c.borrow_mut() = Some(built.0));
        HOME.with(|c| *c.borrow_mut() = Some(std::rc::Rc::new(built.1)));
        CATEGORIES.with(|c| *c.borrow_mut() = std::rc::Rc::new(built.2));
        let _ = this.update(cx, |_, cx| cx.notify());
        if ticking {
            tick_countdown(this.clone(), cx);
        }
        for chunk in skus.chunks(PRICING_CHUNK) {
            let Ok(fut) = this.update(cx, |a, _| a.backend().storefront_pricing(chunk.to_vec())) else { return };
            let Ok(v) = fut.await else { continue };
            let sales = phoenix_api::rest::collectibles::sale_prices(&v);
            if sales.is_empty() {
                continue;
            }
            SALES.with(|m| m.borrow_mut().extend(sales));
            let _ = this.update(cx, |_, cx| cx.notify());
        }
    })
    .detach();
}

fn tick_countdown<H: ShopHost>(this: gpui::WeakEntity<H>, cx: &gpui::AsyncApp) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
            let now = chrono::Utc::now().timestamp();
            let live = HOME.with(|h| h.borrow().as_ref().is_some_and(|h| h.blocks.iter().any(|b| matches!(b, Block::Hero { sale: Some(s), .. } if s.ends_at > now - 1))));
            let alive = this.update(cx, |a, cx| {
                if a.shop_visible() && TAB.with(Cell::get) == 0 && COLLECTION.with(Cell::get).is_none() {
                    cx.notify();
                }
            });
            if alive.is_err() || !live {
                break;
            }
        }
    })
    .detach();
}

fn ensure_orbs<H: ShopHost>(app: &H, cx: &mut Context<H>) {
    if ORBS_REQUESTED.with(|r| r.replace(true)) {
        return;
    }
    let fut = app.backend().shop_tab("orbs");
    cx.spawn(async move |this, cx| {
        let v = match fut.await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("shop orbs feed: {}", e.0);
                Value::Null
            }
        };
        let mut h = cx.background_executor().spawn(async move { parse_home(&v, &Value::Null) }).await;
        let _ = this.update(cx, |_, cx| {
            if let Some(base) = HOME.with(|x| x.borrow().clone()) {
                for (sku, k) in &base.cards {
                    h.cards.entry(*sku).or_insert_with(|| k.clone());
                }
            }
            if h.blocks.is_empty() {
                let mut skus: Vec<u64> = h.cards.keys().copied().collect();
                skus.sort_unstable();
                h.blocks.push(Block::Picks(skus));
            }
            orbs_only(&mut h);
            ORBS_HOME.with(|x| *x.borrow_mut() = Some(std::rc::Rc::new(h)));
            cx.notify();
        });
    })
    .detach();
}

pub fn tk(i: usize) -> gpui::Hsla {
    c(tok(i))
}

fn glyph(name: &str, size: f32, color: gpui::Hsla) -> gpui::Svg {
    gpui::svg().path(phoenix_theme::icons::path(name)).size(z(size)).flex_none().text_color(color)
}

fn search_input<H: ShopHost>(window: &mut Window, cx: &mut Context<H>) -> gpui::Entity<gpui_component::input::InputState> {
    if let Some(i) = SEARCH.with(|s| s.borrow().clone()) {
        H::keep_placeholder(&i, SEARCH_PLACEHOLDER, window, cx);
        return i;
    }
    let i = cx.new(|cx| gpui_component::input::InputState::new(window, cx).placeholder(phoenix_i18n::t!(SEARCH_PLACEHOLDER)));
    H::keep_placeholder(&i, SEARCH_PLACEHOLDER, window, cx);
    cx.subscribe_in(&i, window, |_: &mut H, _, ev: &gpui_component::input::InputEvent, _, cx| {
        match ev {
            gpui_component::input::InputEvent::Change => cx.notify(),
            gpui_component::input::InputEvent::Blur => {
                SEARCH_OPEN.with(|o| o.set(false));
                cx.notify();
            }
            _ => {}
        }
    })
    .detach();
    SEARCH.with(|s| *s.borrow_mut() = Some(i.clone()));
    i
}

pub fn select_tab(i: usize) {
    TAB.with(|t| t.set(i));
    COLLECTION.with(|c| c.set(None));
}

pub fn open_collection(sku: u64) {
    COLLECTION.with(|c| c.set(Some(sku)));
    phoenix_ui_kit::scrollbar::handle("shop-scroll").set_offset(gpui::point(gpui::px(0.), gpui::px(0.)));
}

pub fn collection() -> Option<u64> {
    COLLECTION.with(Cell::get)
}

pub fn categories_loaded() -> std::rc::Rc<Vec<crate::collection::Category>> {
    CATEGORIES.with(|c| c.borrow().clone())
}

pub fn cards_by_sku(skus: &[u64]) -> Vec<ShopCard> {
    CARDS.with(|c| c.borrow().as_ref().map(|v| crate::catalog::shown_cards(v, skus)).unwrap_or_default())
}

pub fn home_loaded() -> Option<std::rc::Rc<Home>> {
    HOME.with(|h| h.borrow().clone())
}

fn header<H: ShopHost>(width: f32, window: &mut Window, cx: &mut Context<H>) -> impl IntoElement {
    let search = search_input(window, cx);
    let sel = TAB.with(Cell::get);
    let pad_l = phoenix_theme::space::md();
    let tool_gap = phoenix_theme::space::xs();
    let pad_r = tool_gap + 4.;
    let collapsed = search_collapsed(width, SEARCH_OPEN.with(Cell::get), &search.read(cx).value());
    let search_focus = search.clone();
    let promo = PROMO_TAB.with(|t| t.borrow().clone());
    let on_promo = promo.as_ref().is_some_and(|(_, id)| collection() == Some(*id));
    let sel = if on_promo { usize::MAX } else { sel };
    let shops = GAME_SHOPS.with(|g| g.borrow().clone());
    let tabs = head_tabs(!shops.is_empty(), promo);
    let gap = HEAD_TAB_GAP;
    let label = |t: &HeadTab| -> SharedString {
        match t {
            HeadTab::Page(0) => phoenix_i18n::t!("shop.tab_now"),
            HeadTab::Page(_) => phoenix_i18n::t!("shop.tab_orbs"),
            HeadTab::Browse => phoenix_i18n::t!("shop.tab_browse"),
            HeadTab::GameShops => phoenix_i18n::t!("shop.tab_game_shops"),
            HeadTab::Promo(t, _) => t.clone(),
        }
    };
    let tab_w = |t: &HeadTab| -> f32 {
        let w = text_w(window, &label(t), 16., FontWeight::MEDIUM);
        match t {
            HeadTab::Browse | HeadTab::GameShops | HeadTab::Promo(..) => w + 22.,
            HeadTab::Page(_) => w,
        }
    };
    let widths: Vec<f32> = tabs.iter().map(tab_w).collect();
    let more_label = phoenix_i18n::t!("shop.tab_more");
    let more_w = text_w(window, &more_label, 16., FontWeight::MEDIUM) + 22.;
    let orbs_w = 24. + 20. + 2. + ORBS.with(Cell::get).map_or(0., |b| text_w(window, &b.to_string(), 16., FontWeight::SEMIBOLD));
    let right_w = tool_gap + if collapsed { 32. } else { 256. } + 2. * tool_gap + 32. + orbs_w;
    let left_w = pad_l + 24. + 44. + pad_r;
    let last = last_visible_tab(&widths, width - left_w - right_w, more_w, gap);
    let (shown, hidden) = tabs.split_at((last + 1).min(tabs.len()));
    let hidden: Vec<HeadTab> = hidden.to_vec();
    let menu_open = HEAD_MENU.with(Cell::get);
    let tab_el = |id: gpui::ElementId, text: SharedString, selected: bool, icon: Option<&'static str>, caret: Option<bool>| {
        let spoken = text.clone();
        div()
            .id(id)
            .a11y_selected(gpui::Role::Tab, selected, || spoken)
            .flex_none()
            .h(z(48.))
            .pt(z(2.))
            .border_b_2()
            .border_color(if selected { tk(idx::TEXT_STRONG) } else { gpui::transparent_black() })
            .flex()
            .items_center()
            .gap(z(4.))
            .whitespace_nowrap()
            .cursor_pointer()
            .text_size(z(16.))
            .line_height(z(20.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(tk(idx::TEXT_DEFAULT))
            .hover(|s| s.text_color(tk(idx::TEXT_STRONG)))
            .when_some(icon, |d, i| d.child(glyph(i, 18., tk(idx::TEXT_DEFAULT))))
            .child(text)
            .when_some(caret, |d, open| d.child(glyph(if open { "chevron-up" } else { "chevron" }, 18., tk(idx::TEXT_DEFAULT))))
    };
    let mut nav = div().min_w_0().overflow_hidden().flex().items_center().gap(z(gap)).ml(z(44.));
    for t in shown {
        let tag = match t {
            HeadTab::Page(n) => format!("shop-tab-{n}"),
            HeadTab::Browse => "shop-tab-browse".to_string(),
            HeadTab::GameShops => "shop-tab-games".to_string(),
            HeadTab::Promo(..) => "shop-tab-promo".to_string(),
        };
        let el = match t.clone() {
            HeadTab::Page(n) => tab_el(("shop-tab", n).into(), label(t), n == sel, None, None).on_click(cx.listener(move |_, _, _, cx| {
                select_tab(n);
                cx.notify();
            })),
            HeadTab::Browse => tab_el(("shop-tab", 1usize).into(), label(t), sel == 1, None, Some(false)).on_click(cx.listener(|_, _, _, cx| {
                select_tab(1);
                cx.notify();
            })),
            HeadTab::GameShops => tab_el("shop-tab-games".into(), label(t), false, None, Some(menu_open == Some(HeadMenu::GameShops)))
                .child(gpui::canvas(|b, _, _| HEAD_BOUNDS.with(|m| m.set([Some(b), m.get()[1]])), |_, _, _, _| {}).absolute().size_full())
                .relative()
                .on_click(cx.listener(|_, _, _, cx| {
                    HEAD_MENU.with(|m| m.set(if m.get() == Some(HeadMenu::GameShops) { None } else { Some(HeadMenu::GameShops) }));
                    cx.notify();
                })),
            HeadTab::Promo(_, id) => tab_el("shop-tab-promo".into(), label(t), on_promo, Some("tag"), None).on_click(cx.listener(move |_, _, _, cx| {
                open_collection(id);
                cx.notify();
            })),
        };
        nav = nav.child(el.node("tab", move || tag));
    }
    if !hidden.is_empty() {
        let hidden_sel = hidden.iter().any(|t| matches!(t, HeadTab::Page(n) if *n == sel) || matches!(t, HeadTab::Browse if sel == 1) || matches!(t, HeadTab::Promo(..) if on_promo));
        nav = nav.child(
            tab_el("shop-tab-more".into(), more_label, hidden_sel, None, Some(menu_open == Some(HeadMenu::More)))
                .node("tab", || "shop-tab-more".into())
                .relative()
                .child(gpui::canvas(|b, _, _| HEAD_BOUNDS.with(|m| m.set([m.get()[0], Some(b)])), |_, _, _, _| {}).absolute().size_full())
                .on_click(cx.listener(|_, _, _, cx| {
                    HEAD_MENU.with(|m| m.set(if m.get() == Some(HeadMenu::More) { None } else { Some(HeadMenu::More) }));
                    cx.notify();
                })),
        );
    }
    let menu = menu_open.and_then(|m| head_menu(m, &hidden, &shops, label));
    let pill = |id: &'static str| {
        div()
            .id(id)
            .flex_none()
            .h(z(32.))
            .rounded(z(8.))
            .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
            .hover(|s| s.bg(tk(idx::BACKGROUND_MOD_NORMAL)))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
    };
    div()
        .node("header", || "shop-header".into())
        .flex_none()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .h(z(49.))
        .pl(z(pad_l))
        .pr(z(pad_r))
        .border_b_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_BASE_LOWEST))
        .flex()
        .items_center()
        .child(glyph("shop", 24., tk(idx::TEXT_DEFAULT)))
        .child(nav)
        .child(
            div()
                .flex_none()
                .ml_auto()
                .pl(z(tool_gap))
                .flex()
                .items_center()
                .justify_end()
                .gap(z(tool_gap))
                .child(if collapsed {
                    pill("shop-search-icon")
                        .w(z(32.))
                        .border_1()
                        .border_color(tk(idx::BORDER_MUTED))
                        .a11y_button(|| phoenix_i18n::t!("search.placeholder"))
                        .on_click(cx.listener(move |_, _, window, cx| {
                            SEARCH_OPEN.with(|o| o.set(true));
                            search_focus.update(cx, |s, cx| s.focus(window, cx));
                            cx.notify();
                        }))
                        .child(glyph("search", 16., tk(idx::INTERACTIVE_TEXT_DEFAULT)))
                        .into_any_element()
                } else {
                    div()
                        .w(z(256.))
                        .min_w(z(120.))
                        .h(z(32.))
                        .pl(z(4.))
                        .rounded(z(8.))
                        .bg(tk(idx::INPUT_BACKGROUND_DEFAULT))
                        .border_1()
                        .border_color(tk(idx::INPUT_BORDER_DEFAULT))
                        .flex()
                        .items_center()
                        .gap(z(4.))
                        .text_size(z(14.))
                        .text_color(tk(idx::INPUT_PLACEHOLDER_TEXT_DEFAULT))
                        .child(div().flex_none().size(z(22.)).flex().items_center().justify_center().child(glyph("search", 16., tk(idx::ICON_MUTED))))
                        .child(
                            div().flex_1().min_w_0().child(
                                gpui_component::input::Input::new(&search).appearance(false).bordered(false).pl(z(0.)).text_size(z(14.)),
                            ),
                        )
                        .into_any_element()
                })
                .child(pill("shop-wishlist").w(z(32.)).border_1().border_color(tk(idx::BORDER_MUTED)).node("button", || "shop-wishlist".into()).child(glyph("heart", 16., tk(idx::INTERACTIVE_TEXT_DEFAULT))))
                .child(
                    pill("shop-orbs")
                        .node("button", || "shop-balance".into())
                        .px(z(12.))
                        .gap(z(2.))
                        .whitespace_nowrap()
                        .child(glyph("orbs", 20., tk(idx::INTERACTIVE_TEXT_DEFAULT)))
                        .children(ORBS.with(Cell::get).map(|b| {
                            div()
                                .text_size(z(16.))
                                .line_height(z(20.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(tk(idx::TEXT_STRONG))
                                .child(b.to_string())
                        })),
                ),
        )
        .children(menu)
}

fn head_menu(which: HeadMenu, hidden: &[HeadTab], shops: &[GameShop], label: impl Fn(&HeadTab) -> SharedString) -> Option<AnyElement> {
    use phoenix_ui_kit::context_menu::{Dismiss, Handler, MenuItem};
    let bounds = HEAD_BOUNDS.with(Cell::get)[match which {
        HeadMenu::GameShops => 0,
        HeadMenu::More => 1,
    }]?;
    let close = || HEAD_MENU.with(|m| m.set(None));
    let game_items = || -> Vec<MenuItem> {
        shops
            .iter()
            .map(|g| {
                let id = g.id;
                let on_click: Handler = std::rc::Rc::new(move |_: &gpui::ClickEvent, w: &mut Window, _: &mut gpui::App| {
                    crate::game_shop::open_game_shop(id);
                    HEAD_MENU.with(|m| m.set(None));
                    w.refresh();
                });
                let leading = match &g.icon {
                    Some(u) => img(u.clone()).size(z(20.)).rounded(z(4.)).flex_none().into_any_element(),
                    None => div().size(z(20.)).flex_none().into_any_element(),
                };
                MenuItem::Leading { label: g.name.clone(), leading, subtext: None, on_click: Some(on_click) }
            })
            .collect()
    };
    let items: Vec<MenuItem> = match which {
        HeadMenu::GameShops => game_items(),
        HeadMenu::More => hidden
            .iter()
            .map(|t| {
                let target = t.clone();
                let on_click: Handler = std::rc::Rc::new(move |_: &gpui::ClickEvent, w: &mut Window, _: &mut gpui::App| {
                    match &target {
                        HeadTab::Page(n) => select_tab(*n),
                        HeadTab::Browse => select_tab(1),
                        HeadTab::Promo(_, id) => open_collection(*id),
                        HeadTab::GameShops => {}
                    }
                    HEAD_MENU.with(|m| m.set(None));
                    w.refresh();
                });
                match t {
                    HeadTab::GameShops => MenuItem::Submenu { label: label(t), items: game_items(), icon: None, subtext: None, danger: false, on_click: None },
                    _ => MenuItem::Action { label: label(t), icon: None, subtext: None, danger: false, trailing: None, on_click },
                }
            })
            .collect(),
    };
    if items.is_empty() {
        close();
        return None;
    }
    let dismiss: Dismiss = std::rc::Rc::new(|w: &mut Window, _: &mut gpui::App| {
        HEAD_MENU.with(|m| m.set(None));
        w.refresh();
    });
    Some(phoenix_ui_kit::context_menu::render_anchored(gpui::point(bounds.left(), bounds.bottom() + z(4.)), gpui::Anchor::TopLeft, items, dismiss))
}

fn price_label(shown: &Shown) -> AnyElement {
    let fmt = |p: &(i64, u32, String)| format_price(p.0, p.1, &p.2);
    match shown {
        Shown::Orbs(o) => div()
            .flex()
            .items_center()
            .gap(z(4.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(tk(idx::TEXT_STRONG))
            .child(glyph("orbs", 18., tk(idx::TEXT_STRONG)))
            .child(o.to_string())
            .into_any_element(),
        Shown::Fiat { price, former, nitro } => div()
            .flex()
            .items_center()
            .gap(z(8.))
            .children(former.as_ref().map(|b| div().font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_DEFAULT)).line_through().child(fmt(b))))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(z(4.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tk(idx::TEXT_STRONG))
                    .when(*nitro, |d| d.child(glyph("nitro", 18., tk(idx::TEXT_STRONG))))
                    .child(fmt(price)),
            )
            .into_any_element(),
    }
}

pub fn card<H: ShopHost>(app: &H, k: &ShopCard, width: f32, scope: usize, cx: &mut Context<H>) -> AnyElement {
    card_sized(app, k, width, CARD_SIZE, scope, cx)
}

pub fn card_sized<H: ShopHost>(app: &H, k: &ShopCard, width: f32, height: f32, scope: usize, cx: &mut Context<H>) -> AnyElement {
    let premium = app.backend().has_premium();
    let shown = shown_price(k, premium, ORBS.with(Cell::get));
    let off = match &shown {
        Some(Shown::Fiat { price, former: Some(f), .. }) => discount(f.0, price.0),
        _ => None,
    };
    let group: SharedString = format!("shop-card-{scope}-{}", k.sku).into();
    let name = k.name.clone();
    let (open, buy_card, gift_card) = (k.clone(), k.clone(), k.clone());
    let buy = match &shown {
        Some(Shown::Fiat { price, .. }) => phoenix_i18n::t!("shop.buy_for", price = format_price(price.0, price.1, &price.2)),
        _ => phoenix_i18n::t!("shop.buy"),
    };
    let buy_id: SharedString = format!("shop-buy-{scope}-{}", k.sku).into();
    let gift_id: SharedString = format!("shop-gift-{scope}-{}", k.sku).into();
    let wish_id: SharedString = format!("shop-wish-{scope}-{}", k.sku).into();
    let wish = wished(k.sku);
    let sku = k.sku;
    let card_key = phoenix_ui_kit::hover::key(("shop-card", group.as_ref()));
    let deco = is_decoration(&k.product);
    phoenix_ui_kit::hover::track(div().id(group.clone()), card_key)
        .group(group.clone())
        .w(z(width))
        .h(z(height))
        .flex_none()
        .relative()
        .overflow_hidden()
        .rounded(z(8.))
        .border_2()
        .border_color(tk(idx::BORDER_MUTED))
        .node_opt("card", phoenix_ui_kit::tag::seq("shop-card"))
        .bg(tk(idx::BACKGROUND_BASE_LOW))
        .cursor_pointer()
        .a11y_button(|| k.name.clone())
        .on_click(cx.listener(move |a, _, _, cx| a.open_shop_product(look_of(&open), cx)))
        .when_some(k.bundle_art.clone(), |d, (bg, fg)| {
            d.bg(gpui::black())
                .child(img(bg.to_string()).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover))
                .child(img(fg.to_string()).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover))
                .child(div().absolute().left_0().right_0().bottom_0().h(z(100.)).bg(gpui::linear_gradient(
                    0.,
                    gpui::linear_color_stop(gpui::black().opacity(0.92), 0.),
                    gpui::linear_color_stop(gpui::black().opacity(0.), 0.74),
                )))
        })
        .when(k.bundle_art.is_none(), |d| {
            d.children(k.preview.clone().map(|u| {
                let lift = div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .px(z(8.))
                    .pb(z(56.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(if deco {
                        div()
                            .relative()
                            .size(z(144.))
                            .flex_none()
                            .child(img(CARD_AVATAR).absolute().top(z(12.)).left(z(12.)).size(z(120.)).rounded_full())
                            .child(img(u.to_string()).absolute().inset_0().size(z(144.)))
                            .into_any_element()
                    } else {
                        img(u.to_string()).size(z(150.)).object_fit(gpui::ObjectFit::Contain).into_any_element()
                    });
                phoenix_ui_kit::hover::eased_fade(card_key, 250, phoenix_ui_kit::hover::EASE, lift, |d, t| d.top(z(-6. * t)).bottom(z(6. * t)))
            }))
            .child(div().absolute().left_0().right_0().bottom_0().h(z(146.)).bg(gpui::linear_gradient(
                0.,
                gpui::linear_color_stop(tk(idx::BACKGROUND_BASE_LOWEST), 0.),
                gpui::linear_color_stop(tk(idx::BACKGROUND_BASE_LOWEST).opacity(0.), 1.),
            )))
        })
        .child({
            let on = wish.is_some();
            let tip = if on { phoenix_i18n::t!("wishlist.remove_tip") } else { phoenix_i18n::t!("wishlist.add_tip") };
            div()
                .absolute()
                .top(z(12.))
                .right(z(12.))
                .when(!on, |d| d.opacity(0.).group_hover(group.clone(), |s| s.opacity(1.)))
                .child(
                    div()
                        .id(wish_id.clone())
                        .size(z(40.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(z(8.))
                        .border_1()
                        .border_color(tk(idx::BORDER_MUTED))
                        .bg(tk(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_DEFAULT))
                        .hover(|s| s.bg(tk(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_HOVER)))
                        .active(|s| s.bg(tk(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_ACTIVE)))
                        .cursor_pointer()
                        .on_hover({
                            let id = wish_id.clone();
                            cx.listener(move |_, h: &bool, _, cx| {
                                let changed = WISH_HOVER.with(|w| {
                                    let mut w = w.borrow_mut();
                                    if *h {
                                        w.replace(id.clone()).as_ref() != Some(&id)
                                    } else if w.as_ref() == Some(&id) {
                                        *w = None;
                                        true
                                    } else {
                                        false
                                    }
                                });
                                if changed {
                                    cx.notify();
                                }
                            })
                        })
                        .a11y_button(|| if on { phoenix_i18n::t!("wishlist.remove_tip") } else { phoenix_i18n::t!("wishlist.add_tip") })
                        .on_click({
                            let id = wish_id.clone();
                            cx.listener(move |a, _, _, cx| {
                                cx.stop_propagation();
                                let current = wished(sku);
                                if current.is_none() {
                                    start_wish_click(id.clone(), cx);
                                }
                                a.write_wish(sku, current.as_ref(), cx);
                            })
                        })
                        .child(wish_heart(&wish_id, on))
                        .tip(tip),
                )
        })
        .children(off.map(|p| {
            div().absolute().top(z(12.)).left(z(12.)).child(
                div()
                    .h(z(16.))
                    .px(z(8.))
                    .rounded_full()
                    .bg(gpui::white())
                    .flex()
                    .items_center()
                    .gap(z(4.))
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::black())
                    .child(glyph("tag", 12., gpui::black()))
                    .child(phoenix_i18n::t!("shop.discount", n = p).to_uppercase()),
            )
        }))
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .p(z(12.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(z(20.))
                        .flex()
                        .items_center()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(tk(idx::TEXT_STRONG))
                        .child(div().min_w_0().overflow_hidden().text_ellipsis().child(bundle_title(k.items, &name))),
                )
                .child({
                    let fade = |el: gpui::Div, f: fn(gpui::Div, f32) -> gpui::Div| phoenix_ui_kit::hover::eased_fade(card_key, 250, phoenix_ui_kit::hover::EASE, el, f);
                    let price = div().absolute().top(z(4.)).text_size(z(16.)).line_height(z(20.)).children(shown.as_ref().map(price_label));
                    let buttons = div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .flex()
                        .gap(z(8.))
                        .child(
                            phoenix_ui_kit::controls::button(buy_id, buy, phoenix_ui_kit::controls::BtnKind::Primary)
                                .flex_1()
                                .h(z(40.))
                                .on_click(cx.listener(move |a, _, _, cx| {
                                    cx.stop_propagation();
                                    a.open_shop_purchase(look_of(&buy_card), false, cx);
                                })),
                        )
                        .child(
                            phoenix_ui_kit::controls::button(gift_id, SharedString::default(), phoenix_ui_kit::controls::BtnKind::Primary)
                                .a11y_button(|| phoenix_i18n::t!("nitro.gift"))
                                .size(z(40.))
                                .child(glyph("gift", 20., gpui::white()))
                                .on_click(cx.listener(move |a, _, _, cx| {
                                    cx.stop_propagation();
                                    a.open_shop_purchase(look_of(&gift_card), true, cx);
                                })),
                        );
                    let row = div()
                        .relative()
                        .w_full()
                        .child(fade(price, |d, t| d.opacity(1. - t)))
                        .child(fade(buttons, |d, t| d.top(z(6. + 8. * (1. - t))).opacity(t)));
                    fade(row, |d, t| d.h(z(24. + 22. * t)))
                }),
        )
        .child(phoenix_ui_kit::hover::eased_fade(
            card_key,
            200,
            phoenix_ui_kit::hover::EASE,
            div().absolute().top(z(-2.)).left(z(-2.)).right(z(-2.)).bottom(z(-2.)).rounded(z(8.)).border_2().border_color(tk(idx::BORDER_SUBTLE)),
            |d, t| d.opacity(t),
        ))
        .into_any_element()
}

pub fn carousel_index(block: usize, initial: usize) -> usize {
    CAROUSEL.with(|c| c.borrow().get(&block).copied().unwrap_or(initial))
}

pub fn carousel_arrow<H: ShopHost>(id: SharedString, icon: &'static str, left: bool, block: usize, (len, fit, initial): (usize, usize, usize), cx: &mut Context<H>) -> impl IntoElement {
    let step = if left { -1 } else { 1 };
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .when(left, |d| d.left(z(12.)))
        .when(!left, |d| d.right(z(12.)))
        .flex()
        .items_center()
        .child(
            div()
                .id(id)
                .size(z(40.))
                .rounded(z(8.))
                .border_1()
                .border_color(gpui::rgba(0x97979f29))
                .bg(gpui::black().opacity(0.56))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(glyph(icon, 20., gpui::white()))
                .a11y_button(|| phoenix_i18n::t!(if left { "common.back" } else { "common.next" }))
                .on_click(cx.listener(move |_, _, _, cx| {
                    CAROUSEL.with(|c| {
                        let mut c = c.borrow_mut();
                        let cur = c.get(&block).copied().unwrap_or(initial);
                        c.insert(block, carousel_start(cur, len, fit, step));
                    });
                    cx.notify();
                })),
        )
}

pub fn carousel<H: ShopHost>(app: &H, home: &Home, block: usize, skus: &[u64], inner: f32, cx: &mut Context<H>) -> AnyElement {
    let n = fit(inner);
    let len = skus.len();
    let first = CAROUSEL.with(|c| c.borrow().get(&block).copied().unwrap_or(0)).min(len.saturating_sub(n));
    let mut row = div().absolute().top_0().left_0().flex().gap(z(CARD_GAP));
    for sku in skus.iter().skip(first).take(n + 1) {
        if let Some(k) = home.cards.get(sku) {
            row = row.child(card(app, k, CARD_SIZE, block + 1, cx));
        }
    }
    div()
        .relative()
        .w_full()
        .h(z(CARD_SIZE))
        .overflow_hidden()
        .child(row)
        .when(first > 0, |d| d.child(carousel_arrow(format!("shop-prev-{block}").into(), "nav/back", true, block, (len, n, 0), cx)))
        .when(first + n < len, |d| d.child(carousel_arrow(format!("shop-next-{block}").into(), "nav/forward", false, block, (len, n, 0), cx)))
        .into_any_element()
}

pub fn heading(text: SharedString) -> impl IntoElement {
    div().text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).child(text)
}

fn section_head(left: AnyElement, right: Option<AnyElement>) -> impl IntoElement {
    div().h(z(40.)).mb(z(24.)).flex().items_center().justify_between().gap(z(12.)).child(left).children(right)
}

pub fn secondary(id: SharedString, label: SharedString) -> gpui::Stateful<gpui::Div> {
    phoenix_ui_kit::controls::button(id, label, phoenix_ui_kit::controls::BtnKind::Secondary).h(z(40.)).px(z(16.))
}

fn countdown_banner<H: ShopHost>(sale: &CollectionSale, now_secs: i64, cx: &mut Context<H>) -> AnyElement {
    let rem = (sale.ends_at - now_secs).max(0) as u64;
    let parts = countdown_parts(rem);
    let (bg, border, tile_bg, num_fg, colon_fg, copy_fg, cta_bg, cta_fg, pad) = match sale.style {
        CountdownStyle::Light => (
            gpui::white().opacity(0.5),
            Some(gpui::black().opacity(0.08)),
            gpui::rgb(0x111214).into(),
            gpui::white(),
            gpui::rgb(0x111214).into(),
            gpui::rgb(0x111214).into(),
            gpui::rgb(0x111214).into(),
            gpui::white(),
            16.,
        ),
        CountdownStyle::Transparent => (
            gpui::transparent_black(),
            None,
            gpui::white(),
            gpui::black(),
            gpui::white(),
            gpui::white(),
            gpui::white(),
            gpui::black(),
            0.,
        ),
        CountdownStyle::Dark | CountdownStyle::GradientV1 => (
            gpui::black().opacity(0.5),
            Some(tk(idx::BORDER_SUBTLE)),
            gpui::white(),
            gpui::black(),
            gpui::white(),
            gpui::white(),
            gpui::white(),
            gpui::black(),
            16.,
        ),
    };
    let mut timer = div().flex().items_center().gap(z(6.));
    for (i, (hi, lo)) in parts.into_iter().enumerate() {
        if i > 0 {
            timer = timer.child(
                div()
                    .w(z(6.))
                    .h(z(16.))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .child(div().size(z(6.)).rounded_full().bg(colon_fg))
                    .child(div().size(z(6.)).rounded_full().bg(colon_fg)),
            );
        }
        let tile = |d: u8| {
            div()
                .w(z(22.))
                .h(z(32.))
                .rounded(z(6.))
                .bg(tile_bg)
                .flex()
                .items_center()
                .justify_center()
                .text_size(z(24.))
                .line_height(z(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(num_fg)
                .child(d.to_string())
        };
        timer = timer.child(div().flex().gap(z(2.)).child(tile(hi)).child(tile(lo)));
    }
    let category = sale.category;
    let copy = if sale.daily { phoenix_i18n::t!("shop.daily_copy") } else { phoenix_i18n::t!("shop.sale_off", percent = sale.percent_off, collection = sale.collection_name) };
    let cta = if sale.daily { phoenix_i18n::t!("shop.daily_cta") } else { phoenix_i18n::t!("shop.sale_cta") };
    div()
        .flex_none()
        .w(z(292.))
        .p(z(pad))
        .rounded(z(16.))
        .bg(bg)
        .when_some(border, |d, b| d.border_2().border_color(b))
        .flex()
        .flex_col()
        .gap(z(10.))
        .child(div().flex().when(sale.align_left, |d| d.justify_start()).when(!sale.align_left, |d| d.justify_center()).child(timer))
        .child(
            div()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(copy_fg)
                .when(!sale.align_left, |d| d.text_center())
                .child(copy),
        )
        .when(sale.show_cta, |d| {
            d.child(
                div()
                    .id("shop-sale-cta")
                    .w_full()
                    .h(z(40.))
                    .rounded(z(8.))
                    .bg(cta_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_size(z(16.))
                    .line_height(z(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cta_fg)
                    .a11y_button(|| phoenix_i18n::t!("shop.take_me_there"))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if let Some(c) = category {
                            open_collection(c);
                            cx.notify();
                        }
                    }))
                    .child(cta),
            )
        })
        .into_any_element()
}

pub fn hero<H: ShopHost>(app: &H, home: &Home, block: usize, b: &Block, inner: f32, cx: &mut Context<H>) -> AnyElement {
    let Block::Hero { banner, logo, backdrop, skus, sale, daily } = b else { return div().into_any_element() };
    let (top, bottom) = backdrop.map_or((gpui::black(), gpui::black()), |(a, b)| (gpui::rgb(a).into(), gpui::rgb(b).into()));
    let now = chrono::Utc::now().timestamp();
    let active_sale = sale.as_ref().filter(|s| s.ends_at > now);
    let height = block_height(b, inner);
    let content = match daily {
        Some(d) => {
            let lines = crate::daily::copy_lines();
            let countdown = active_sale.map(|s| countdown_banner(s, now, cx));
            let left = active_sale.is_some_and(|s| s.align_left);
            let logo_el = logo.clone().map(|u| img(u.to_string()).h(z(crate::daily::LOGO_H)).max_w(z(540.)).object_fit(gpui::ObjectFit::Contain));
            let header = if left {
                div().flex().flex_col().items_start().gap(z(crate::daily::HEADER_GAP)).children(logo_el).children(countdown)
            } else {
                div().flex().justify_between().items_start().gap(z(16.)).child(div().flex().flex_col().children(logo_el)).children(countdown)
            };
            div()
                .node("region", move || format!("shop-hero-{block}"))
                .relative()
                .w_full()
                .h(z(height))
                .pb(z(HERO_PAD_BOTTOM))
                .flex()
                .flex_col()
                .child(div().h(z(crate::daily::header_h(active_sale, lines))).pt(z(crate::daily::HEADER_PAD_TOP)).pl(z(crate::daily::HEADER_PAD_START)).child(header))
                .child(crate::daily::carousel(app, home, block, d, inner, cx))
                .into_any_element()
        }
        None => div()
            .node("region", move || format!("shop-hero-{block}"))
            .relative()
            .w_full()
            .h(z(HERO_H))
            .flex()
            .flex_col()
            .child(
                div()
                    .h(z(HERO_HEADER))
                    .pt(z(19.))
                    .pb(z(16.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(z(16.))
                    .children(logo.clone().map(|u| img(u.to_string()).w(z(200.)).h(z(90.)).mb(z(12.)).object_fit(gpui::ObjectFit::Contain)))
                    .children(active_sale.map(|s| countdown_banner(s, now, cx))),
            )
            .child(carousel(app, home, block, skus, inner, cx))
            .into_any_element(),
    };
    div()
        .relative()
        .w_full()
        .h(z(height))
        .px(z(FEED_PAD_X))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(z(BANNER_H))
                .overflow_hidden()
                .bg(gpui::linear_gradient(180., gpui::linear_color_stop(top, 0.), gpui::linear_color_stop(bottom, 1.)))
                .children(banner.clone().map(|u| img(u.to_string()).size_full().object_fit(gpui::ObjectFit::Cover))),
        )
        .child(content)
        .into_any_element()
}

fn marketing<H: ShopHost>(block: usize, tiles: &[Tile], cx: &mut Context<H>) -> AnyElement {
    let mut row = div().flex().gap(z(24.));
    for (i, t) in tiles.iter().enumerate() {
        row = row.child(
            div()
                .id(SharedString::from(format!("shop-tile-{block}-{i}-{}", t.category)))
                .flex_1()
                .min_w_0()
                .h(z(MARKETING_H))
                .relative()
                .rounded(z(16.))
                .overflow_hidden()
                .child(img(t.asset.to_string()).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover))
                .child(
                    div()
                        .relative()
                        .size_full()
                        .pt(z(32.))
                        .px(z(24.))
                        .pb(z(24.))
                        .flex()
                        .flex_col()
                        .items_start()
                        .child(div().h(z(16.)))
                        .child(div().h(z(110.4)))
                        .child({
                            let category = t.category;
                            div()
                                .id(SharedString::from(format!("shop-tile-go-{block}-{i}")))
                                .h(z(40.))
                                .px(z(16.))
                                .rounded(z(8.))
                                .border_1()
                                .border_color(gpui::rgba(0x97979f33))
                                .bg(gpui::white())
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .text_size(z(16.))
                                .line_height(z(20.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(gpui::black())
                                .hover(|s| s.bg(gpui::rgb(0xe8e8ea)))
                                .a11y_button(|| phoenix_i18n::t!("shop.take_me_there"))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    open_collection(category);
                                    cx.notify();
                                }))
                                .child(phoenix_i18n::t!("shop.take_me_there"))
                        }),
                ),
        );
    }
    div().w_full().px(z(FEED_PAD_X)).py(z(BLOCK_PAD)).child(row.node("region", || format!("shop-marketing-{block}"))).into_any_element()
}

fn wide(b: &Block, inner: f32, orbs: bool) -> AnyElement {
    let Block::Wide { title, body, banner, logo } = b else { return div().into_any_element() };
    let radius = if orbs { 32. } else { 16. };
    let text = div()
        .flex()
        .flex_col()
        .gap(z(4.))
        .max_w(z(400.))
        .child(
            div()
                .when(orbs, |d| d.pb(z(8.)).text_size(z(28.)).line_height(z(34.)))
                .when(!orbs, |d| d.text_size(z(24.)).line_height(z(30.)))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tk(idx::TEXT_STRONG))
                .child(title.clone()),
        )
        .child(
            div()
                .when(orbs, |d| d.text_size(z(16.)).line_height(z(20.)))
                .when(!orbs, |d| d.text_size(z(14.)).line_height(z(18.)))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tk(idx::TEXT_MUTED))
                .line_clamp(2)
                .child(if orbs { phoenix_i18n::t!("shop.orbs_wide_body") } else { body.clone() }),
        )
        .children(logo.clone().filter(|_| !orbs).map(|u| div().mt(z(12.)).child(img(u.to_string()).h(z(36.)).opacity(0.9).object_fit(gpui::ObjectFit::Contain))));
    div()
        .w_full()
        .px(z(FEED_PAD_X))
        .py(z(BLOCK_PAD))
        .flex()
        .justify_center()
        .child(
            div()
                .id("shop-wide-banner")
                .relative()
                .w_full()
                .max_w(z(WIDE_MAX_W))
                .h(z(wide_height(inner)))
                .rounded(z(radius))
                .border_1()
                .border_color(tk(idx::BORDER_MUTED))
                .overflow_hidden()
                .bg(tk(idx::BACKGROUND_BASE_LOWEST))
                .child(img(banner.to_string()).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover))
                .child(div().absolute().top_0().bottom_0().left_0().pl(z(24.)).flex().items_center().child(text)),
        )
        .into_any_element()
}

fn shelf<H: ShopHost>(app: &H, home: &Home, block: usize, b: &Block, inner: f32, cx: &mut Context<H>) -> AnyElement {
    let Block::Shelf { name, skus, button, category } = b else { return div().into_any_element() };
    let category = *category;
    div()
        .node("region", || format!("shop-shelf-{block}"))
        .w_full()
        .px(z(FEED_PAD_X))
        .py(z(BLOCK_PAD))
        .child(section_head(
            heading(name.clone()).into_any_element(),
            button.clone().map(|t| {
                secondary(format!("shop-shelf-all-{block}").into(), t)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if let Some(c) = category {
                            open_collection(c);
                            cx.notify();
                        }
                    }))
                    .into_any_element()
            }),
        ))
        .child(carousel(app, home, block, skus, inner, cx))
        .into_any_element()
}

fn picks_head(block: usize, orbs: bool) -> impl IntoElement {
    let title = if orbs { phoenix_i18n::t!("shop.orbs_picks") } else { phoenix_i18n::t!("shop.find_style") };
    let left = div().flex().items_center().gap(z(4.)).child(heading(title)).child(glyph("info", 18., tk(idx::ICON_MUTED)));
    let right = div()
        .flex()
        .items_center()
        .gap(z(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(12.))
                .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_DEFAULT)).child(phoenix_i18n::t!("shop.sort_by")))
                .child(
                    div()
                        .w(z(280.))
                        .h(z(40.))
                        .px(z(12.))
                        .rounded(z(8.))
                        .bg(tk(idx::INPUT_BACKGROUND_DEFAULT))
                        .border_1()
                        .border_color(tk(idx::INPUT_BORDER_DEFAULT))
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .text_color(tk(idx::TEXT_STRONG))
                        .child(phoenix_i18n::t!("shop.for_you"))
                        .child(glyph("chevron", 18., tk(idx::ICON_MUTED))),
                ),
        )
        .child(secondary(format!("shop-shuffle-{block}").into(), phoenix_i18n::t!("shop.shuffle")));
    section_head(left.into_any_element(), Some(right.into_any_element()))
}

#[derive(Clone, Copy)]
struct Frame {
    inner: f32,
    offset: f32,
    view_h: f32,
    orbs: bool,
}

fn picks<H: ShopHost>(app: &H, home: &Home, block: usize, skus: &[u64], top: f32, f: Frame, cx: &mut Context<H>) -> AnyElement {
    let cols = fit(f.inner);
    let w = pick_width(f.inner, cols);
    let rows = skus.len().div_ceil(cols);
    let (first, last) = rows_in_view(rows, top + BLOCK_PAD + SECTION_HEAD, f.offset, f.view_h);
    let mut grid = div().flex().flex_col().gap(z(CARD_GAP));
    if first > 0 {
        grid = grid.child(div().flex_none().h(z(first as f32 * ROW_H - CARD_GAP)));
    }
    for r in first..last {
        let mut row = div().flex().gap(z(CARD_GAP));
        for sku in skus.iter().skip(r * cols).take(cols) {
            if let Some(k) = home.cards.get(sku) {
                row = row.child(card(app, k, w, block + 1, cx));
            }
        }
        grid = grid.child(row);
    }
    if last < rows {
        grid = grid.child(div().flex_none().h(z((rows - last) as f32 * ROW_H - CARD_GAP)));
    }
    div().node("region", || format!("shop-picks-{block}")).w_full().px(z(FEED_PAD_X)).py(z(BLOCK_PAD)).child(picks_head(block, f.orbs)).child(grid).into_any_element()
}

fn feed<H: ShopHost>(app: &H, home: &Home, f: Frame, cx: &mut Context<H>) -> AnyElement {
    let Frame { inner, offset, view_h, .. } = f;
    let mut col = div().w_full().min_w_0().overflow_hidden().pr(z(FEED_GUTTER)).flex().flex_col();
    let mut top = 0.;
    for (i, b) in home.blocks.iter().enumerate() {
        let h = block_height(b, inner);
        let el = if top + h < offset - view_h || top > offset + 2. * view_h {
            div().flex_none().w_full().h(z(h)).into_any_element()
        } else {
            match b {
                Block::Hero { .. } => hero(app, home, i, b, inner, cx),
                Block::Marketing(t) => marketing(i, t, cx),
                Block::Wide { .. } => wide(b, inner, f.orbs),
                Block::Shelf { .. } => shelf(app, home, i, b, inner, cx),
                Block::Picks(s) => picks(app, home, i, s, top, f, cx),
            }
        };
        col = col.child(el);
        top += h;
    }
    col.into_any_element()
}

pub fn render<H: ShopHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    ensure_loaded(app, cx);
    if crate::game_shop::open().is_some() {
        let shops = GAME_SHOPS.with(|g| g.borrow().clone());
        if let Some(el) = crate::game_shop::render(app, &shops, ORBS.with(Cell::get), window, cx) {
            return el;
        }
    }
    let zoom = phoenix_theme::zoom();
    let width = f32::from(window.viewport_size().width) / zoom - H::sidebar_width() - 72.;
    crate::daily::measure_copy(window);
    let head = header(width, window, cx).into_any_element();
    let q = SEARCH.with(|s| s.borrow().clone()).map(|i| i.read(cx).value().to_lowercase()).unwrap_or_default();
    let cards = CARDS.with(|c| c.borrow().clone());
    let tab = TAB.with(Cell::get);
    let coll = COLLECTION.with(Cell::get).filter(|_| q.trim().is_empty());
    if tab == ORBS_TAB {
        ensure_orbs(app, cx);
    }
    let home = match tab {
        0 => HOME.with(|h| h.borrow().clone()),
        ORBS_TAB => ORBS_HOME.with(|h| h.borrow().clone()),
        _ => None,
    }
    .filter(|h| !h.blocks.is_empty() && q.trim().is_empty() && coll.is_none());
    let handle = phoenix_ui_kit::scrollbar::handle("shop-scroll");
    let offset = (-f32::from(handle.offset().y) / zoom).max(0.);
    let view_h = Some(f32::from(handle.bounds().size.height) / zoom).filter(|h| *h > 0.).unwrap_or(f32::from(window.viewport_size().height) / zoom);
    let body: AnyElement = match (coll, home, cards) {
        (Some(sku), _, _) => crate::collection::render(app, sku, width - FEED_GUTTER, cx),
        (None, Some(h), _) => feed(app, &h, Frame { inner: width - FEED_GUTTER - 2. * FEED_PAD_X, offset, view_h, orbs: tab == ORBS_TAB }, cx),
        (None, None, _) if tab == ORBS_TAB && q.trim().is_empty() => div().p(z(32.)).text_color(tk(idx::TEXT_MUTED)).child(phoenix_i18n::t!("common.loading")).into_any_element(),
        (None, None, None) => div().p(z(32.)).text_color(tk(idx::TEXT_MUTED)).child(phoenix_i18n::t!("common.loading")).into_any_element(),
        (None, None, Some(v)) => {
            let shown: Vec<&ShopCard> = v.iter().filter(|k| q.is_empty() || k.name.to_lowercase().contains(q.trim())).collect();
            let reserved = if tab == 1 { crate::catalog::reserved_width(f32::from(window.viewport_size().width)) } else { 0. };
            let cols = grid_columns(width - reserved);
            let rows = shown.len().div_ceil(cols);
            let (first, last) = visible_rows(rows, offset, view_h);
            let mut grid = div().p(z(GRID_PAD)).flex().flex_col().gap(z(CARD_GAP));
            if first > 0 {
                grid = grid.child(div().flex_none().h(z(first as f32 * ROW_H - CARD_GAP)));
            }
            for r in first..last {
                let mut row = div().flex().gap(z(CARD_GAP));
                for k in shown.iter().skip(r * cols).take(cols) {
                    row = row.child(card(app, k, CARD_SIZE, 0, cx));
                }
                grid = grid.child(row);
            }
            if last < rows {
                grid = grid.child(div().flex_none().h(z((rows - last) as f32 * ROW_H - CARD_GAP)));
            }
            let grid = grid.into_any_element();
            if tab == 1 && q.trim().is_empty() { crate::catalog::render(app, width - FEED_GUTTER, window, grid, cx) } else { grid }
        }
    };
    div()
        .size_full()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .bg(tk(idx::BACKGROUND_BASE_LOWEST))
        .child(head)
        .child(
            phoenix_ui_kit::scrollbar::host(phoenix_ui_kit::scrollbar::Bar::Thin)
                .flex_1()
                .min_h_0()
                .child(div().id("shop-scroll").flex_1().min_h_0().min_w_0().overflow_y_scroll().track_scroll(&phoenix_ui_kit::scrollbar::handle("shop-scroll")).child(body))
                .children(phoenix_ui_kit::scrollbar::bar_for("shop-scroll", phoenix_ui_kit::scrollbar::Bar::Thin)),
        )
        .into_any_element()
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_shops_follow_the_storefront_config() {
        let cfg = serde_json::json!({"storefronts": [
            {"application_id": "3", "collectibles_shop_navigation_enabled": true},
            {"application_id": "4", "collectibles_shop_navigation_enabled": false},
            {"application_id": "5", "collectibles_shop_navigation_enabled": true}]});
        assert_eq!(game_shop_ids(&cfg), vec![3, 5]);
        let v = serde_json::json!({"ids": ["3", "5"], "apps": [{"id": "5", "name": "B", "icon": "h"}, {"id": "3", "name": "A"}]});
        let g = parse_game_shops(&v);
        assert_eq!(g.iter().map(|g| g.name.as_ref()).collect::<Vec<_>>(), ["A", "B"]);
        assert_eq!(g[1].icon.as_deref(), Some("https://cdn.discordapp.com/app-icons/5/h.webp?size=32"));
        assert!(parse_game_shops(&Value::Null).is_empty());
    }

    #[test]
    fn header_tabs_overflow_into_more() {
        assert_eq!(head_tabs(true, None), vec![HeadTab::Page(0), HeadTab::Browse, HeadTab::Page(ORBS_TAB), HeadTab::GameShops]);
        let w = [80., 90., 40., 140.];
        assert_eq!(last_visible_tab(&w, 1000., 50., 32.), 3);
        assert_eq!(last_visible_tab(&w, 80. + 32. + 90. + 32. + 40. + 32. + 50., 50., 32.), 2);
        assert_eq!(last_visible_tab(&w, 300., 50., 32.), 1);
        assert_eq!(last_visible_tab(&w, 10., 50., 32.), 0);
    }

    use super::{discount, parse, search_collapsed, wish_click_pink, wish_click_scale, wish_pulse_scale};

    #[test]
    fn shop_search_folds_into_an_icon_below_800px() {
        assert!(search_collapsed(628., false, ""));
        assert!(search_collapsed(799., false, ""));
        assert!(!search_collapsed(800., false, ""));
        assert!(!search_collapsed(628., true, ""));
        assert!(!search_collapsed(628., false, "deco"));
    }

    #[test]
    fn wishlist_heart_follows_the_client_keyframes() {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        assert!(near(wish_pulse_scale(0.), 1.) && near(wish_pulse_scale(0.2), 1.1) && near(wish_pulse_scale(0.6), 0.9) && near(wish_pulse_scale(0.9), 1.));
        assert!(near(wish_click_scale(0.), 0.) && near(wish_click_scale(0.625), 1.35) && near(wish_click_scale(1.), 1.));
        assert!(near(wish_click_pink(0.1), 0.) && near(wish_click_pink(0.7), 1.) && near(wish_click_pink(1.), 1.));
    }

    #[test]
    fn bundle_names_lead_with_the_bold_count() {
        let (t, b) = super::bundle_label(0, "Lune");
        assert_eq!((t.as_str(), b), ("Lune", 0));
        let (t, b) = super::bundle_label(4, "Pack Lune");
        assert!(t.ends_with(" Pack Lune") && t[..b].contains('4') && !t[..b].ends_with(' '));
    }

    #[test]
    fn only_the_visible_rows_are_built() {
        use super::{grid_columns, visible_rows};
        assert_eq!(grid_columns(1138.), 4);
        assert_eq!(grid_columns(1137.), 3);
        assert_eq!(grid_columns(100.), 1);
        assert_eq!(visible_rows(200, 0., 800.), (0, 4));
        assert_eq!(visible_rows(200, 2760., 800.), (8, 14));
        assert_eq!(visible_rows(3, 0., 800.), (0, 3));
        assert_eq!(visible_rows(0, 500., 800.), (0, 0));
    }

    #[test]
    fn nitro_price_is_tier_four_and_orbs_win_when_affordable() {
        let p = serde_json::json!({"sku_id": "7", "name": "Pack Lune", "type": 1000, "items": [{}, {}, {}],
            "preview_assets": {"bg_static": "https://cdn/bg", "fg_static": "https://cdn/fg"},
            "prices": {
                "0": {"country_prices": {"prices": [{"amount": 1599, "currency": "eur", "exponent": 2}, {"amount": 11000, "currency": "discord_orb", "exponent": 0}]}},
                "4": {"country_prices": {"prices": [{"amount": 1299, "currency": "eur", "exponent": 2}]}}
            }});
        let k = super::card_of(&p).expect("card");
        assert_eq!(k.base, Some((1599, 2, "eur".into())));
        assert_eq!(k.nitro, Some((1299, 2, "eur".into())));
        assert_eq!(k.orbs, Some(11000));
        assert_eq!(k.items, 3);
        assert_eq!(k.bundle_art.as_ref().map(|a| a.0.as_ref()), Some("https://cdn/bg"));
        use super::{Shown, shown_price};
        assert_eq!(shown_price(&k, true, Some(15440)), Some(Shown::Orbs(11000)));
        assert_eq!(shown_price(&k, true, Some(100)), Some(Shown::Fiat { price: (1299, 2, "eur".into()), former: None, nitro: true }));
        assert_eq!(shown_price(&k, false, None), Some(Shown::Fiat { price: (1599, 2, "eur".into()), former: None, nitro: false }));
        let mut sale = k.clone();
        sale.orbs = None;
        sale.sale = Some((974, 2, "eur".into()));
        assert_eq!(shown_price(&sale, true, None), Some(Shown::Fiat { price: (974, 2, "eur".into()), former: Some((1299, 2, "eur".into())), nitro: true }));
        assert_eq!(discount(1299, 974), Some(25));
    }

    #[test]
    fn shop_home_blocks_follow_the_client_feed() {
        use super::{Block, parse_home};
        let prod = |id: &str| serde_json::json!({"sku_id": id, "name": id, "prices": {"0": {"country_prices": {"prices": [{"amount": 599, "currency": "eur", "exponent": 2}]}}}});
        let home = serde_json::json!({"shop_blocks": [
            {"type": 0, "ranked_sku_ids": ["1", "9", "2"], "hero_banner_url": "b", "hero_logo_url": "l",
             "banner_display_config": {"background_style": "linear-gradient(180deg, #000000 0%, #616161 100%)"}},
            {"type": 1, "subblocks": [{"category_sku_id": "50", "asset_url": "a"}, {"category_sku_id": "51", "asset_url": "c"}]},
            {"type": 4, "name": "Pale Reverie", "ranked_sku_ids": ["3"], "show_button": true, "button_text": "Tout voir", "category_sku_id": "60"},
            {"type": 2, "ranked_sku_ids": ["2"], "sorted_sku_ids": {"recommended": ["3", "1"]}},
            {"type": 99}
        ], "categories": [{"products": [prod("1"), prod("2")]}]});
        let catalog = serde_json::json!({"categories": [{"products": [prod("3")]}]});
        let h = parse_home(&home, &catalog);
        assert_eq!(h.blocks.len(), 4);
        assert_eq!(h.blocks[0], Block::Hero { banner: Some("b".into()), logo: Some("l".into()), backdrop: Some((0, 0x616161)), skus: vec![1, 2], sale: None, daily: None });
        assert!(matches!(&h.blocks[1], Block::Marketing(t) if t.len() == 2 && t[1].category == 51));
        assert!(matches!(&h.blocks[2], Block::Shelf { skus, button: Some(b), category: Some(60), .. } if skus == &vec![3] && b.as_ref() == "Tout voir"));
        assert_eq!(h.blocks[3], Block::Picks(vec![3, 1]));
    }

    #[test]
    fn the_promotion_adds_its_navigation_tab() {
        let promos = serde_json::json!({"promotions": [{"tenant_metadata": {"collectibles": {"type": "COLLECTION_SALE", "collection_id": "1569495262420799619", "navigation": {"tab": {"title": "Black Friday", "icon": "TAG"}}}}}]});
        assert_eq!(super::promotion_tab(&promos), Some(("Black Friday".into(), 1569495262420799619)));
        assert_eq!(super::promotion_tab(&serde_json::json!({"promotions": []})), None);
    }

    #[test]
    fn decoration_cards_get_the_avatar_preview() {
        assert!(super::is_decoration(&serde_json::json!({"items": [{"type": 0}]})));
        assert!(!super::is_decoration(&serde_json::json!({"items": [{"type": 2}]})));
        assert!(!super::is_decoration(&serde_json::json!({"items": [{"type": 0}, {"type": 1}]})));
    }

    #[test]
    fn countdown_splits_days_hours_minutes_seconds() {
        assert_eq!(super::countdown_parts(0), [(0, 0), (0, 0), (0, 0)]);
        assert_eq!(super::countdown_parts(6 * 3_600 + 59 * 60), [(0, 6), (5, 9), (0, 0)]);
        assert_eq!(super::countdown_parts(2 * 86_400 + 13 * 3_600 + 45 * 60 + 9), [(0, 2), (1, 3), (4, 5), (0, 9)]);
        assert_eq!(super::countdown_parts(120 * 86_400), [(9, 9), (0, 0), (0, 0), (0, 0)]);
    }

    #[test]
    fn the_hero_sale_comes_from_the_storefront_promotions() {
        let promos = serde_json::json!({"promotions": [{
            "id": "1569497511247347803",
            "application_id": "1096190356233670716",
            "reward_config": {"discount": {"type": 2, "amount": 25, "fiat_enabled": true}},
            "starts_at": "2026-11-23T16:45:00+00:00",
            "ends_at": "2026-12-01T07:59:00+00:00",
            "tenant_metadata": {"collectibles": {"type": "COLLECTION_SALE", "collection_id": "42", "countdown_style": "LIGHT", "show_countdown_cta": true, "countdown_position": "RIGHT"}}
        }]});
        let b = serde_json::json!({"type": 0, "name": "Dark Mode Friday", "category_sku_id": "42"});
        let now = chrono::DateTime::parse_from_rfc3339("2026-11-30T01:00:00+00:00").unwrap().timestamp();
        let s = super::promotion_sale(&promos, &b, now).expect("sale");
        assert_eq!(s.collection_name.as_ref(), "Dark Mode Friday");
        assert_eq!(s.category, Some(42));
        assert_eq!(s.percent_off, 25);
        assert_eq!(s.style, super::CountdownStyle::Light);
        assert!(s.show_cta && !s.align_left);
        assert_eq!(s.ends_at - now, 86_400 + 6 * 3600 + 59 * 60);
        let other = serde_json::json!({"type": 0, "name": "x", "category_sku_id": "7"});
        assert!(super::promotion_sale(&promos, &other, now).is_none());
        let after = chrono::DateTime::parse_from_rfc3339("2026-12-01T08:00:00+00:00").unwrap().timestamp();
        assert!(super::promotion_sale(&promos, &b, after).is_none());
        let before = chrono::DateTime::parse_from_rfc3339("2026-11-20T00:00:00+00:00").unwrap().timestamp();
        assert!(super::promotion_sale(&promos, &b, before).is_none());
    }

    #[test]
    fn feed_geometry_matches_the_dump() {
        use super::{Block, HERO_H, block_height, carousel_start, fit, pick_width};
        assert_eq!(HERO_H, 528.);
        assert_eq!(fit(1047.4), 3);
        assert_eq!(fit(1074.), 4);
        assert!((pick_width(1047.4, 3) - 329.13).abs() < 0.01);
        assert_eq!(block_height(&Block::Marketing(Vec::new()), 1047.4), 296.);
        assert_eq!(block_height(&Block::Shelf { name: "".into(), skus: vec![], button: None, category: None }, 1047.4), 370.);
        assert_eq!(block_height(&Block::Picks((0..12).collect()), 1047.4), 2. * 30. + 64. + 1074.);
        assert_eq!(carousel_start(0, 11, 3, 1), 3);
        assert_eq!(carousel_start(6, 11, 3, 1), 8);
        assert_eq!(carousel_start(8, 11, 3, -1), 5);
        assert_eq!(carousel_start(2, 11, 3, -1), 0);
        assert_eq!(super::rows_in_view(20, 900., 0., 700.), (0, 1));
        assert_eq!(super::rows_in_view(20, 900., 900., 700.), (0, 4));
    }

    #[test]
    fn search_placeholder_follows_the_locale() {
        use phoenix_i18n::t_in;
        assert_eq!(t_in("fr", super::SEARCH_PLACEHOLDER, &[]).as_ref(), "Rechercher dans la Boutique");
        assert_eq!(t_in("en-US", super::SEARCH_PLACEHOLDER, &[]).as_ref(), "Search the Shop");
        assert_eq!(phoenix_i18n::messages::mappings()[super::SEARCH_PLACEHOLDER].hash, "arz34K");
    }

    #[test]
    fn bundle_summaries_fill_the_joined_items() {
        let p = serde_json::json!({"summary": "{joinedItems}", "items": [{"type": 0}, {"type": 2}], "bundled_products": [{"name": "A"}, {"name": "B"}]});
        let s = super::summary_of(&p);
        assert!(s.contains('A') && s.contains('B') && !s.contains("joinedItems"));
        assert_eq!(super::summary_of(&serde_json::json!({"summary": " Lune "})), "Lune");
    }

    #[test]
    fn discount_rounds() {
        assert_eq!(discount(1299, 974), Some(25));
        assert_eq!(discount(499, 499), None);
        assert_eq!(discount(0, 0), None);
    }

    #[test]
    fn parses_products_with_prices() {
        let v = serde_json::json!({"categories": [{"products": [
            {"sku_id": "1", "name": "A", "type": 1000, "items": [{}, {}],
             "prices": {"0": {"country_prices": {"prices": [{"amount": 1299, "currency": "eur", "exponent": 2}]}}}},
            {"sku_id": "1", "name": "dup"}
        ]}]});
        let c = parse(&v);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].items, 2);
        assert_eq!(c[0].base, Some((1299, 2, "eur".into())));
    }
}
