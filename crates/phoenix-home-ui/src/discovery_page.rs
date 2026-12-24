use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::{Cell, RefCell};

use gpui::{AnyElement, Context, FontWeight, Hsla, IntoElement, ParentElement, SharedString, Styled, Window, div, img, prelude::*};
use serde_json::Value;

use phoenix_theme::{generated::idx, z};

use crate::discovery::*;
use crate::discovery_view::*;
use crate::host::DiscoveryHost;
use phoenix_backend::backend::Backend as _;
use phoenix_ui_kit::tag::Tag as _;

#[derive(Default)]
struct Search {
    query: String,
    category: Option<i64>,
    results: SearchResults,
    loading: bool,
    done: bool,
    generation: u64,
}

#[derive(Default)]
struct State {
    category: Option<Category>,
    lists: std::collections::HashMap<Category, Option<Vec<DiscoverableGuild>>>,
    names: Option<std::collections::HashMap<i64, SharedString>>,
    names_requested: bool,
    search: Option<Search>,
    language: Option<&'static str>,
    language_open: bool,
}

thread_local! {
    static OPEN: Cell<Option<Tab>> = const { Cell::new(None) };
    static STATE: RefCell<State> = RefCell::new(State::default());
    static SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
    static INPUT: RefCell<Option<gpui::Entity<gpui_component::input::InputState>>> = const { RefCell::new(None) };
}

pub fn open(tab: Tab) {
    OPEN.with(|o| o.set(Some(tab)));
}

pub fn close() {
    OPEN.with(|o| o.set(None));
}

pub fn current() -> Option<Tab> {
    OPEN.with(|o| o.get())
}

pub fn category() -> Category {
    STATE.with(|s| s.borrow().category.unwrap_or(Category::Home))
}

pub fn set_category(c: Category) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.category = Some(c);
        s.search = None;
    });
    SCROLL.with(|h| h.set_offset(gpui::point(gpui::px(0.), gpui::px(0.))));
}

pub fn search_query() -> Option<String> {
    STATE.with(|s| s.borrow().search.as_ref().map(|x| x.query.clone()))
}

fn ensure_loaded<H: DiscoveryHost>(app: &H, cat: Category, cx: &mut Context<H>) {
    let go = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.lists.contains_key(&cat) {
            return false;
        }
        s.lists.insert(cat, None);
        true
    });
    if go && cat != Category::Hubs {
        let fut = app.backend().discoverable_guilds(match cat {
            Category::Id(c) => Some(c),
            _ => None,
        }, 0);
        cx.spawn(async move |this, cx| {
            let v = fut.await.unwrap_or(Value::Null);
            STATE.with(|s| s.borrow_mut().lists.insert(cat, Some(parse_guilds(&v))));
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
    let names = STATE.with(|s| !std::mem::replace(&mut s.borrow_mut().names_requested, true));
    if names {
        let fut = app.backend().discovery_categories(phoenix_i18n::locale().to_string());
        cx.spawn(async move |this, cx| {
            let v = fut.await.unwrap_or(Value::Null);
            let map = parse_category_names(&v, phoenix_i18n::locale());
            STATE.with(|s| s.borrow_mut().names = Some(map));
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
}

pub fn start_search<H: DiscoveryHost>(app: &H, query: String, category: Option<i64>, with_counts: bool, cx: &mut Context<H>) {
    let query = query.trim().to_owned();
    if query.is_empty() {
        STATE.with(|s| s.borrow_mut().search = None);
        cx.notify();
        return;
    }
    let generation = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let generation = s.search.as_ref().map_or(0, |x| x.generation) + 1;
        let counts = s.search.as_ref().filter(|x| x.query == query).map(|x| x.results.counts.clone()).unwrap_or_default();
        let total = s.search.as_ref().filter(|x| x.query == query).map_or(0, |x| x.results.total);
        s.search = Some(Search { query: query.clone(), category, results: SearchResults { guilds: Vec::new(), total, counts }, loading: true, done: false, generation });
        generation
    });
    SCROLL.with(|h| h.set_offset(gpui::point(gpui::px(0.), gpui::px(0.))));
    fetch_search_page(app, query, category, 0, generation, with_counts, cx);
}

fn fetch_search_page<H: DiscoveryHost>(app: &H, query: String, category: Option<i64>, offset: u32, generation: u64, with_counts: bool, cx: &mut Context<H>) {
    let language = STATE.with(|s| s.borrow().language);
    let fut = app.backend().directory_get(search_path(&query, offset, category, language, with_counts));
    cx.spawn(async move |this, cx| {
        let v = fut.await.unwrap_or(Value::Null);
        let page = parse_search(&v);
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let Some(st) = s.search.as_mut().filter(|x| x.generation == generation) else { return };
            st.loading = false;
            st.done = page.guilds.len() < SEARCH_LIMIT as usize;
            st.results.guilds.extend(page.guilds);
            if offset == 0 {
                st.results.total = page.total;
                if with_counts {
                    st.results.counts = page.counts;
                }
            }
        });
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn maybe_load_more<H: DiscoveryHost>(app: &H, cx: &mut Context<H>) {
    let near = SCROLL.with(|h| h.max_offset().y + h.offset().y < gpui::px(600.));
    if !near {
        return;
    }
    let next = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.search.as_mut()?;
        if st.loading || st.done {
            return None;
        }
        st.loading = true;
        Some((st.query.clone(), st.category, st.results.guilds.len() as u32, st.generation))
    });
    if let Some((q, c, off, g)) = next {
        fetch_search_page(app, q, c, off, g, false, cx);
    }
}

pub fn lurk<H: DiscoveryHost>(app: &mut H, id: u64, cx: &mut Context<H>) {
    let guild = phoenix_model::Id(id);
    if app.guilds().iter().any(|g| g.id == guild) {
        close();
        app.select_guild_from_discovery(Some(guild), cx);
        cx.notify();
        return;
    }
    let fut = app.backend().lurk_guild(guild);
    cx.spawn(async move |this, cx| {
        if fut.await.is_err() {
            return;
        }
        for _ in 0..40 {
            let found = this.update(cx, |a, cx| {
                if a.guilds().iter().any(|g| g.id == guild) {
                    close();
                    H::mark_lurking(guild);
                    a.select_guild_from_discovery(Some(guild), cx);
                    cx.notify();
                    true
                } else {
                    false
                }
            });
            if !matches!(found, Ok(false)) {
                break;
            }
            cx.background_executor().timer(std::time::Duration::from_millis(250)).await;
        }
    })
    .detach();
}

pub fn sidebar<H: DiscoveryHost>(cx: &mut Context<H>) -> AnyElement {
    let sel = current();
    let mut nav = div().p(z(8.)).flex_1().flex().flex_col().gap(z(2.));
    for t in TABS {
        let on = sel == Some(t);
        let col = if on { tk(idx::INTERACTIVE_TEXT_ACTIVE) } else { tk(idx::INTERACTIVE_TEXT_DEFAULT) };
        nav = nav.child(
            div()
                .id(("discovery-tab", t as usize))
                .h(z(56.))
                .px(z(10.))
                .rounded(z(8.))
                .flex()
                .items_center()
                .gap(z(12.))
                .cursor_pointer()
                .text_color(col)
                .when(on, |d| d.bg(tk(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                .when(!on, |d| d.hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)).text_color(tk(idx::INTERACTIVE_TEXT_HOVER))))
                .a11y_selected(gpui::Role::Tab, on, || crate::discovery_view::tab_label(t))
                .on_click(cx.listener(move |_, _, _, cx| {
                    open(t);
                    cx.notify();
                }))
                .child(gpui::svg().path(phoenix_theme::icons::path(tab_icon(t))).flex_none().size(z(24.)).text_color(col))
                .child(text(16., 20., FontWeight::MEDIUM, col, tab_label(t))),
        );
    }
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(tk(idx::BACKGROUND_BASE_LOWEST))
        .child(
            div()
                .flex_none()
                .h(z(HEADER_H))
                .p(z(16.))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(tk(idx::BORDER_SUBTLE))
                .child(text(18., 22., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), phoenix_i18n::t!("discovery.title"))),
        )
        .child(nav)
        .into_any_element()
}

fn card<H: DiscoveryHost>(g: &DiscoverableGuild, cx: &mut Context<H>) -> AnyElement {
    let group: SharedString = format!("discovery-card-{}", g.id).into();
    let banner = div().absolute().top_0().left_0().w_full().h(z(BANNER_H)).overflow_hidden().bg(tk(idx::BACKGROUND_SURFACE_HIGH)).children(g.banner.clone().map(|b| img(b).size_full().object_fit(gpui::ObjectFit::Cover)));
    let maximize = div()
        .absolute()
        .top(z(8.))
        .right(z(8.))
        .size(z(32.))
        .rounded(z(4.))
        .bg(gpui::hsla(0., 0., 0., 0.72))
        .flex()
        .items_center()
        .justify_center()
        .opacity(0.)
        .group_hover(group.clone(), |s| s.opacity(1.))
        .id(("discovery-card-max", g.id))
        .cursor_pointer()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .a11y_button(|| phoenix_i18n::t!("a11y.expand"))
        .on_click({
            let gid = phoenix_model::Id(g.id);
            cx.listener(move |a, ev: &gpui::ClickEvent, w, cx| {
                cx.stop_propagation();
                let at = ev.position();
                a.open_discovery_popout(gid, at, w, cx);
            })
        })
        .child(gpui::svg().path(phoenix_theme::icons::path("maximize")).size(z(16.)).text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT)));
    let icon = div()
        .absolute()
        .left(z(12.))
        .top(z(BANNER_H - 32.))
        .size(z(56.))
        .p(z(4.))
        .child(phoenix_ui_kit::squircle::shape().absolute().top_0().left_0().size_full().text_color(tk(idx::BACKGROUND_BASE_LOW)).group_hover(group.clone(), |s| s.text_color(tk(idx::BACKGROUND_SURFACE_HIGH))))
        .child(match g.icon.clone() {
            Some(u) => phoenix_ui_kit::squircle::image(u, 48.).size_full().into_any_element(),
            None => div()
                .relative()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(phoenix_ui_kit::squircle::shape().absolute().top_0().left_0().size_full().text_color(tk(idx::BACKGROUND_SURFACE_HIGH)))
                .child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_DEFAULT), phoenix_model::acronym(&g.name)))
                .into_any_element(),
        });
    let dot = |col: Hsla| div().size(z(8.)).rounded_full().flex_none().bg(col);
    let count = |col: Hsla, label: SharedString| div().min_w_0().flex().items_center().gap(z(4.)).child(dot(col)).child(text(12., 16., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), label).overflow_hidden().text_ellipsis().whitespace_nowrap());
    let details = div()
        .flex_1()
        .min_h_0()
        .mt(z(BANNER_H))
        .pt(z(28.))
        .px(z(16.))
        .pb(z(16.))
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .when(g.verified || g.partnered, |d| d.child(div().ml(z(-2.)).child(verified_badge(g.partnered && !g.verified))))
                .child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), g.name.clone()).min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap()),
        )
        .child(text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), g.description.clone()).mt(z(4.)).mb(z(16.)).max_h(z(54.)).overflow_hidden())
        .child(
            div()
                .flex_1()
                .flex()
                .items_end()
                .gap(z(16.))
                .child(count(tk(idx::GREEN_360), phoenix_i18n::t!("discovery.online", n = group_digits(g.online))))
                .child(count(tk(idx::PRIMARY_300), phoenix_i18n::t!("discovery.members", n = group_digits(g.members)))),
        );
    let id = g.id;
    div()
        .id(("discovery-card", g.id))
        .group(group)
        .relative()
        .h(z(CARD_H))
        .min_w_0()
        .flex()
        .flex_col()
        .rounded(z(8.))
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_BASE_LOW))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .cursor_pointer()
        .hover(|s| s.bg(tk(idx::BACKGROUND_SURFACE_HIGH)).border_color(tk(idx::BORDER_STRONG)).shadow_sm())
        .a11y_button(|| g.name.clone())
        .on_click(cx.listener(move |a, _, _, cx| lurk(a, id, cx)))
        .child(banner)
        .child(maximize)
        .child(details)
        .child(icon)
        .node_opt("card", phoenix_ui_kit::tag::seq("discovery-card"))
        .into_any_element()
}

fn tab_strip<H: DiscoveryHost>(items: Vec<TabItem>, cx: &mut Context<H>) -> gpui::Div {
    let mut tabs = div().h_full().flex().items_center().gap(z(24.));
    for (n, (id, label, on, target)) in items.into_iter().enumerate() {
        let spoken = label.clone();
        let mut t = div()
            .id(id)
            .h_full()
            .relative()
            .flex()
            .items_center()
            .cursor_pointer()
            .text_size(z(14.))
            .line_height(z(18.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if on { tk(idx::TEXT_STRONG) } else { tk(idx::TEXT_SUBTLE) })
            .hover(|s| s.text_color(tk(idx::TEXT_STRONG)))
            .child(label)
            .when(on, |d| d.child(div().absolute().left_0().right_0().bottom_0().h(z(2.)).bg(tk(idx::BRAND_500))))
            .node("tab", move || format!("discovery-tab-{n}"));
        t = t.a11y_selected(gpui::Role::Tab, on, || spoken.clone());
        if let Some(c) = target {
            t = t.on_click(cx.listener(move |_, _, _, cx| {
                set_category(c);
                cx.notify();
            }));
        }
        tabs = tabs.child(t);
    }
    tabs
}

fn search_field<H: DiscoveryHost>(cx: &mut Context<H>) -> gpui::Div {
    let Some(input) = INPUT.with(|i| i.borrow().clone()) else { return static_search() };
    let filled = !input.read(cx).value().is_empty();
    search_shell()
        .when(filled, |d| d.border_color(tk(idx::INPUT_BORDER_ACTIVE)))
        .child(div().flex_1().min_w_0().text_size(z(14.)).child(gpui_component::input::Input::new(&input).appearance(false).bordered(false)))
        .when(filled, |d| {
            d.child(
                div()
                    .id("discovery-search-clear")
                    .flex_none()
                    .size(z(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .a11y_button(|| phoenix_i18n::t!("settings.search_clear"))
                    .on_click(cx.listener(|_, _, w, cx| {
                        clear_search(w, cx);
                    }))
                    .child(gpui::svg().path(phoenix_theme::icons::path("settings/circle-x")).size(z(16.)).text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))),
            )
        })
}

fn clear_search<H: DiscoveryHost>(window: &mut Window, cx: &mut Context<H>) {
    if let Some(i) = INPUT.with(|i| i.borrow().clone()) {
        i.update(cx, |s, cx| s.set_value("", window, cx));
    }
    STATE.with(|s| s.borrow_mut().search = None);
    cx.notify();
}

fn header_bar<H: DiscoveryHost>(icon: &'static str, cats: &[&'static str], vw: f32, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    let items = cats.iter().enumerate().map(|(n, k)| (gpui::ElementId::from(("discovery-cat", n)), phoenix_i18n::t!(*k), n == 0, None)).collect();
    tab_header(Tab::Apps, icon, items, vw, window, cx)
}

thread_local! {
    static SEARCH_BARS: Cell<[SearchBar; 2]> = const { Cell::new([SearchBar::Default; 2]) };
    static MORE_OPEN: Cell<Option<Tab>> = const { Cell::new(None) };
    static MORE_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
}

fn bar_slot(t: Tab) -> usize {
    match t {
        Tab::Apps => 0,
        Tab::Servers => 1,
    }
}

pub fn search_bar(t: Tab) -> SearchBar {
    SEARCH_BARS.with(|b| b.get()[bar_slot(t)])
}

pub fn set_search_bar(t: Tab, s: SearchBar) {
    SEARCH_BARS.with(|b| {
        let mut v = b.get();
        v[bar_slot(t)] = s;
        b.set(v);
    });
}

fn search_empty<H: DiscoveryHost>(kind: Tab, cx: &Context<H>) -> bool {
    match kind {
        Tab::Servers => INPUT.with(|i| i.borrow().as_ref().is_none_or(|i| i.read(cx).value().trim().is_empty())),
        Tab::Apps => APP_INPUT.with(|i| i.borrow().as_ref().is_none_or(|i| i.read(cx).value().trim().is_empty())),
    }
}

type TabItem = (gpui::ElementId, SharedString, bool, Option<Category>);

fn tab_header<H: DiscoveryHost>(kind: Tab, icon: &'static str, mut items: Vec<TabItem>, vw: f32, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    let widths: Vec<f32> = items.iter().map(|i| label_w(window, &i.1, 16., FontWeight::MEDIUM)).collect();
    let more_label = phoenix_i18n::t!("discovery.more");
    let overflow_w = label_w(window, &more_label, 14., FontWeight::SEMIBOLD) + 4. + 16.;
    let live = match kind {
        Tab::Servers => INPUT.with(|i| i.borrow().is_some()),
        Tab::Apps => APP_INPUT.with(|i| i.borrow().is_some()),
    };
    let empty = !live || search_empty(kind, cx);
    let state = settle_search_bar(search_bar(kind), vw, &widths, empty);
    set_search_bar(kind, state);
    let last = last_visible(&widths, tabs_container_width(vw, state), overflow_w);
    let hidden: Vec<TabItem> = if last + 1 < items.len() { items.split_off(last + 1) } else { Vec::new() };
    let hidden_selected = hidden.iter().any(|i| i.2);
    let mut tabs = tab_strip(items, cx);
    if !hidden.is_empty() {
        let menu: Vec<(SharedString, bool, Option<Category>)> = hidden.iter().map(|i| (i.1.clone(), i.2, i.3)).collect();
        tabs = tabs.child(more_tab(kind, more_label, hidden_selected, menu, cx));
    }
    let left = div()
        .w_full()
        .min_w_0()
        .h_full()
        .flex()
        .items_center()
        .gap(z(20.))
        .child(gpui::svg().path(phoenix_theme::icons::path(icon)).flex_none().size(z(24.)).text_color(tk(idx::INTERACTIVE_TEXT_ACTIVE)))
        .child(div().flex_1().min_w_0().h_full().overflow_hidden().child(tabs));
    let field = (state != SearchBar::Collapsed).then(|| {
        if !live {
            static_search()
        } else if kind == Tab::Servers {
            search_field(cx)
        } else {
            app_search_field(cx)
        }
    });
    let el = match state {
        SearchBar::Default => bar(left.into_any_element(), field, false),
        SearchBar::Collapsed => bar(left.into_any_element(), Some(collapsed_search(kind, cx)), false),
        SearchBar::Floating => {
            let floating = div().absolute().top_0().bottom_0().right(z(16.)).flex().items_center().children(field);
            div().absolute().top_0().left_0().right_0().h(z(HEADER_H)).child(bar(left.into_any_element(), None, false)).child(floating).into_any_element()
        }
    };
    let menu = (MORE_OPEN.with(|m| m.get()) == Some(kind)).then(more_menu);
    div().absolute().top_0().left_0().right_0().h(z(HEADER_H)).child(el).children(menu.flatten()).into_any_element()
}

fn collapsed_search<H: DiscoveryHost>(kind: Tab, cx: &mut Context<H>) -> gpui::Div {
    div().flex_none().w(z(SEARCH_ICON_W)).flex().justify_end().child(
        div()
            .id("discovery-search-collapsed")
            .size(z(24.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .a11y_button(|| phoenix_i18n::t!("search.placeholder"))
            .on_click(cx.listener(move |_, _, w, cx| {
                set_search_bar(kind, SearchBar::Floating);
                let input = match kind {
                    Tab::Servers => INPUT.with(|i| i.borrow().clone()),
                    Tab::Apps => APP_INPUT.with(|i| i.borrow().clone()),
                };
                if let Some(i) = input {
                    i.update(cx, |s, cx| s.focus(w, cx));
                }
                cx.notify();
            }))
            .child(gpui::svg().path(phoenix_theme::icons::path("search")).size(z(18.)).text_color(tk(idx::ICON_STRONG))),
    )
}

thread_local! {
    static MORE_ITEMS: RefCell<Vec<(SharedString, bool, Option<Category>)>> = const { RefCell::new(Vec::new()) };
}

fn more_tab<H: DiscoveryHost>(kind: Tab, label: SharedString, selected: bool, menu: Vec<(SharedString, bool, Option<Category>)>, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let open = MORE_OPEN.with(|m| m.get()) == Some(kind);
    MORE_ITEMS.with(|m| *m.borrow_mut() = menu);
    let color = |hover: bool, icon: bool| {
        if hover {
            tk(idx::TEXT_STRONG)
        } else if selected {
            tk(idx::TEXT_BRAND)
        } else if icon {
            tk(idx::INTERACTIVE_TEXT_DEFAULT)
        } else {
            tk(idx::TEXT_DEFAULT)
        }
    };
    let chevron = if open { "chevron-up" } else { "chevron" };
    let spoken_more = label.clone();
    div()
        .id("discovery-cat-more")
        .group("discovery-cat-more")
        .h_full()
        .relative()
        .flex()
        .items_center()
        .gap(z(4.))
        .cursor_pointer()
        .child(gpui::canvas(|b, _, _| MORE_BOUNDS.with(|m| m.set(Some(b))), |_, _, _, _| {}).absolute().size_full())
        .child(
            div()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(false, false))
                .group_hover("discovery-cat-more", |s| s.text_color(color(true, false)))
                .child(label),
        )
        .child(
            gpui::svg()
                .path(phoenix_theme::icons::path(chevron))
                .size(z(16.))
                .text_color(color(false, true))
                .group_hover("discovery-cat-more", |s| s.text_color(color(true, true))),
        )
        .a11y_button(|| spoken_more.clone())
        .on_click(cx.listener(move |_, _, _, cx| {
            MORE_OPEN.with(|m| m.set(if m.get() == Some(kind) { None } else { Some(kind) }));
            cx.notify();
        }))
}

fn more_menu() -> Option<AnyElement> {
    use phoenix_ui_kit::context_menu::{Dismiss, Handler, MenuItem};
    let b = MORE_BOUNDS.with(|m| m.get())?;
    let items: Vec<MenuItem> = MORE_ITEMS.with(|m| m.borrow().clone())
        .into_iter()
        .map(|(label, on, target)| {
            let on_click: Handler = std::rc::Rc::new(move |_: &gpui::ClickEvent, w: &mut Window, _: &mut gpui::App| {
                if let Some(c) = target {
                    set_category(c);
                }
                MORE_OPEN.with(|m| m.set(None));
                w.refresh();
            });
            MenuItem::Action { label, icon: on.then_some(SharedString::new_static("circle-check")), subtext: None, danger: false, trailing: None, on_click }
        })
        .collect();
    let dismiss: Dismiss = std::rc::Rc::new(|w: &mut Window, _: &mut gpui::App| {
        MORE_OPEN.with(|m| m.set(None));
        w.refresh();
    });
    Some(phoenix_ui_kit::context_menu::render_anchored(gpui::point(b.left(), b.bottom() + z(8.)), gpui::Anchor::TopLeft, items, dismiss))
}

fn ensure_input<H: DiscoveryHost>(app: &H, window: &mut Window, cx: &mut Context<H>) {
    if INPUT.with(|i| i.borrow().is_some()) {
        return;
    }
    let _ = app;
    let q = search_query().unwrap_or_default();
    let input = cx.new(|cx| gpui_component::input::InputState::new(window, cx).placeholder(phoenix_i18n::t!("discovery.search")).default_value(q));
    cx.subscribe(&input, |a: &mut H, i, ev: &gpui_component::input::InputEvent, cx| match ev {
        gpui_component::input::InputEvent::PressEnter { .. } => {
            let q = i.read(cx).value().to_string();
            let cat = STATE.with(|s| s.borrow().search.as_ref().and_then(|x| x.category));
            start_search(a, q, cat, true, cx);
        }
        gpui_component::input::InputEvent::Change => cx.notify(),
        gpui_component::input::InputEvent::Blur if search_bar(Tab::Servers) == SearchBar::Floating && i.read(cx).value().trim().is_empty() => {
            set_search_bar(Tab::Servers, SearchBar::Collapsed);
            cx.notify();
        }
        _ => {}
    })
    .detach();
    INPUT.with(|i| *i.borrow_mut() = Some(input));
}

fn guild_grid<H: DiscoveryHost>(list: Option<&Vec<DiscoverableGuild>>, cols: usize, pad: (f32, f32, f32), gap: f32, cx: &mut Context<H>) -> gpui::Div {
    let mut grid = div().pl(z(pad.0)).pr(z(pad.1)).py(z(pad.2)).grid().grid_cols(cols as u16).gap(z(gap));
    match list {
        Some(list) => {
            for g in list.iter() {
                grid = grid.child(card(g, cx));
            }
        }
        None => {
            for _ in 0..6 {
                grid = grid.child(div().h(z(CARD_H)).rounded(z(8.)).bg(tk(idx::BACKGROUND_BASE_LOWEST)));
            }
        }
    }
    grid
}

pub fn page<H: DiscoveryHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    if current() == Some(Tab::Apps) {
        if let Some(id) = H::app_profile_current() {
            return app.app_profile_page(id, window, cx);
        }
        ensure_app_input(window, cx);
        if let Some(i) = APP_INPUT.with(|i| i.borrow().clone()) {
            H::keep_placeholder(&i, "discovery.search", window, cx);
        }
        if APP_SEARCH.with(|s| s.borrow().is_some()) {
            maybe_load_more_apps(app, cx);
            return app_search_page(window, cx);
        }
        return apps_page(app, window, cx);
    }
    ensure_input(app, window, cx);
    if let Some(i) = INPUT.with(|i| i.borrow().clone()) {
        H::keep_placeholder(&i, "discovery.search", window, cx);
    }
    let cat = category();
    ensure_loaded(app, cat, cx);
    let vw = f32::from(window.viewport_size().width) / phoenix_theme::zoom() - H::sidebar_width() - 72.;
    if STATE.with(|s| s.borrow().search.is_some()) {
        maybe_load_more(app, cx);
        return search_page(vw, cx);
    }
    let guilds = STATE.with(|s| s.borrow().lists.get(&cat).cloned().flatten());
    let cols = columns(vw);
    let texts = category_text(cat);
    let mut body = div().id("discovery-scroll").size_full().overflow_y_scroll().pr(z(8.));
    body = SCROLL.with(|s| body.track_scroll(s));
    body = body.child(hero(&[phoenix_i18n::t!(texts.title)], phoenix_i18n::t!(texts.desc)));
    if let Some(sec) = texts.section {
        body = body
            .child(div().pt(z(24.)).pl(z(32.)).h(z(48.)).child(text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), phoenix_i18n::t!(sec))).node("heading", || "discovery-section-title".into()))
            .child(guild_grid(guilds.as_ref(), cols, (GRID_PAD_X, GRID_PAD_X, 20.), GRID_GAP, cx));
    }
    let items = CATEGORIES.iter().enumerate().map(|(n, c)| (gpui::ElementId::from(("discovery-cat", n)), phoenix_i18n::t!(category_text(*c).tab), *c == cat, Some(*c))).collect();
    let header = tab_header(Tab::Servers, "server/server", items, vw, window, cx);
    div().size_full().relative().bg(tk(idx::BACKGROUND_BASE_LOWEST)).child(body).child(header).into_any_element()
}

fn language_select<H: DiscoveryHost>(query: String, category: Option<i64>, cx: &mut Context<H>) -> AnyElement {
    let (chosen, open) = STATE.with(|s| {
        let s = s.borrow();
        (s.language, s.language_open)
    });
    let current = chosen.unwrap_or_else(|| default_search_language(phoenix_i18n::locale()));
    let list = search_languages();
    let selected = list.iter().position(|l| l.code == current).unwrap_or(0);
    let options: Vec<SharedString> = list.iter().map(|l| language_name(l.code)).collect();
    let toggle: std::rc::Rc<dyn Fn(&mut gpui::App)> = std::rc::Rc::new(|_| STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.language_open = !s.language_open;
    }));
    let e = cx.entity();
    let pick: phoenix_modals_ui::settings_form::OnPick = std::rc::Rc::new(move |k, _, cx| {
        let Some(code) = search_languages().get(k).map(|l| l.code) else { return };
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.language = Some(code);
            s.language_open = false;
        });
        let q = query.clone();
        e.update(cx, |a, cx| start_search(a, q, category, false, cx));
    });
    phoenix_modals_ui::settings_form::dropdown("discovery-search-lang", phoenix_i18n::t!("a11y.language"), options, selected, open, toggle, pick, cx)
}
fn search_page<H: DiscoveryHost>(vw: f32, cx: &mut Context<H>) -> AnyElement {
    let (query, cat, res, loading) = STATE.with(|s| {
        let s = s.borrow();
        let st = s.search.as_ref().expect("search");
        (st.query.clone(), st.category, st.results.clone(), st.loading)
    });
    let names = STATE.with(|s| s.borrow().names.clone()).unwrap_or_default();
    let cols = search_columns(vw);
    let grid = guild_grid(if res.guilds.is_empty() && loading { None } else { Some(&res.guilds) }, cols, (32., 16., 32.), 16., cx).pr(z(SEARCH_SIDEBAR_W + 16.));
    let mut cats = div().flex().flex_col().gap(z(2.));
    for (n, (id, count)) in res.counts.iter().take(SEARCH_SIDEBAR_ROWS).enumerate() {
        let id = *id;
        let on = cat.unwrap_or(-1) == id;
        let label: SharedString = if id < 0 { phoenix_i18n::t!("discovery.search_all") } else { names.get(&id).cloned().unwrap_or_default() };
        let q = query.clone();
        let spoken = label.clone();
        cats = cats.child(
            div()
                .id(("discovery-search-cat", n))
                .p(z(8.))
                .rounded(z(4.))
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .when(on, |d| d.bg(tk(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                .when(!on, |d| d.hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER))))
                .a11y_button(|| spoken.clone())
                .on_click(cx.listener(move |a, _, _, cx| start_search(a, q.clone(), (id >= 0).then_some(id), false, cx)))
                .child(text(14., 18., FontWeight::MEDIUM, tk(idx::TEXT_STRONG), label).flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap())
                .child(text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_MUTED), group_digits(*count)).ml(z(8.))),
        );
    }
    let lang = div()
        .h(z(50.))
        .mb(z(18.))
        .flex()
        .items_center()
        .justify_end()
        .child(div().w_full().child(language_select(query.clone(), cat, cx)));
    let sidebar = div().absolute().top_0().right_0().w(z(SEARCH_SIDEBAR_W)).pr(z(8.)).child(lang).child(cats);
    let mut body = div().id("discovery-scroll").size_full().overflow_y_scroll().pt(z(HEADER_H));
    body = SCROLL.with(|s| body.track_scroll(s));
    body = body.child(div().relative().w_full().child(grid).child(sidebar));
    let back = div()
        .id("discovery-search-back")
        .flex_none()
        .size(z(32.))
        .rounded(z(4.))
        .bg(gpui::hsla(240. / 360., 0.04, 0.61, 0.12))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .a11y_button(|| phoenix_i18n::t!("common.back"))
        .on_click(cx.listener(|_, _, w, cx| clear_search(w, cx)))
        .child(gpui::svg().path(phoenix_theme::icons::path("nav/back")).size(z(18.)).text_color(tk(idx::INTERACTIVE_TEXT_ACTIVE)));
    let left = div()
        .h_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(z(20.))
        .child(back)
        .child(text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), phoenix_i18n::t!("discovery.search_results", query = query)).min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap());
    div().size_full().relative().bg(tk(idx::BACKGROUND_BASE_LOW)).child(body).child(bar(left.into_any_element(), Some(search_field(cx)), true)).into_any_element()
}

thread_local! {
    static APPS: RefCell<(bool, Option<Vec<Collection>>)> = const { RefCell::new((false, None)) };
}

fn ensure_apps<H: DiscoveryHost>(app: &H, cx: &mut Context<H>) {
    if APPS.with(|a| std::mem::replace(&mut a.borrow_mut().0, true)) {
        return;
    }
    let fut = app.backend().app_directory_collections(phoenix_i18n::locale().to_string());
    cx.spawn(async move |this, cx| {
        let v = fut.await.unwrap_or(Value::Null);
        APPS.with(|a| a.borrow_mut().1 = Some(parse_collections(&v)));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn app_card<H: DiscoveryHost>(a: &DirectoryApp, cx: &mut Context<H>) -> AnyElement {
    let banner = div()
        .relative()
        .w_full()
        .h(z(140.))
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .children(a.banner.clone().map(|b| img(b).size_full().object_fit(gpui::ObjectFit::Cover)));
    let icon = div()
        .absolute()
        .left(z(12.))
        .top(z(140. - 28.))
        .size(z(56.))
        .p(z(4.))
        .rounded(z(12.))
        .bg(tk(idx::BACKGROUND_BASE_LOW))
        .child(match a.icon.clone() {
            Some(u) => img(u).size_full().rounded(z(8.)).into_any_element(),
            None => div().size_full().rounded(z(8.)).bg(tk(idx::BACKGROUND_BASE_LOWEST)).into_any_element(),
        });
    let mut info = div().mt(z(4.)).flex().gap(z(4.));
    let has_info = a.category.is_some() || a.promoted;
    if let Some(c) = a.category.clone() {
        info = info.child(text(12., 16., FontWeight::MEDIUM, tk(idx::TEXT_DEFAULT), c));
    }
    if a.category.is_some() && a.promoted {
        info = info.child(text(12., 16., FontWeight::MEDIUM, tk(idx::TEXT_SUBTLE), "\u{2022}"));
    }
    if a.promoted {
        info = info.child(text(12., 16., FontWeight::MEDIUM, tk(idx::TEXT_SUBTLE), phoenix_i18n::t!("discovery.promoted")));
    }
    let id = a.id;
    div()
        .id(("discovery-app", a.id))
        .a11y_button(|| a.name.clone())
        .on_click(cx.listener(move |_, _, _, cx| {
            H::open_app_profile(id);
            cx.notify();
        }))
        .relative()
        .min_w_0()
        .h(z(275.))
        .flex()
        .flex_col()
        .rounded(z(8.))
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_BASE_LOW))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .cursor_pointer()
        .hover(|s| s.bg(tk(idx::BACKGROUND_SURFACE_HIGH)).border_color(tk(idx::BORDER_STRONG)).shadow_sm())
        .child(banner)
        .child(div().h(z(28.)))
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .pt(z(4.))
                .px(z(16.))
                .pb(z(16.))
                .flex()
                .flex_col()
                .child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), a.name.clone()).overflow_hidden().text_ellipsis().whitespace_nowrap())
                .when(has_info, |d| d.child(info))
                .child(text(14., 18., FontWeight::MEDIUM, tk(idx::TEXT_DEFAULT), a.description.clone()).mt(z(8.)).max_h(z(36.)).overflow_hidden()),
        )
        .node_opt("card", phoenix_ui_kit::tag::seq("discovery-app"))
        .into_any_element()
}

fn apps_page<H: DiscoveryHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    ensure_apps(app, cx);
    let cols = app_columns(f32::from(window.viewport_size().width) / phoenix_theme::zoom());
    let vw = f32::from(window.viewport_size().width) / phoenix_theme::zoom() - H::sidebar_width() - 72.;
    let colls = APPS.with(|a| a.borrow().1.clone());
    let mut body = div().flex().flex_col().pb(z(16.));
    for (n, c) in colls.unwrap_or_default().iter().enumerate() {
        body = body.child(div().pt(z(if n == 0 { 24. } else { 16. })).pl(z(32.)).child(text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), c.title.clone())));
        let mut grid = div().px(z(32.)).py(z(16.)).grid().grid_cols(cols as u16).gap(z(16.));
        for a in &c.apps {
            grid = grid.child(app_card(a, cx));
        }
        body = body.child(grid.id(("discovery-collection", n)));
    }
    let scroll = APP_SCROLL.with(|s| {
        div()
            .id("discovery-apps-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(s)
            .pr(z(8.))
            .child(hero(&[phoenix_i18n::t!("discovery.apps_title1"), phoenix_i18n::t!("discovery.apps_title2")], phoenix_i18n::t!("discovery.apps_desc")))
            .child(body)
    });
    let cats = ["discovery.apps_cat.featured", "discovery.apps_cat.games", "discovery.apps_cat.entertainment", "discovery.apps_cat.moderation", "discovery.apps_cat.social", "discovery.apps_cat.utilities"];
    div().size_full().relative().bg(tk(idx::BACKGROUND_BASE_LOWEST)).child(scroll).child(header_bar("apps", &cats, vw, window, cx)).into_any_element()
}

thread_local! {
    static APP_SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
}

#[derive(Default)]
struct AppSearch {
    query: String,
    apps: Vec<DirectoryApp>,
    page: u32,
    num_pages: u32,
    loading: bool,
    done: bool,
    generation: u64,
}

thread_local! {
    static APP_SEARCH: RefCell<Option<AppSearch>> = const { RefCell::new(None) };
    static APP_INPUT: RefCell<Option<gpui::Entity<gpui_component::input::InputState>>> = const { RefCell::new(None) };
}

pub fn app_search_query() -> Option<String> {
    APP_SEARCH.with(|s| s.borrow().as_ref().map(|x| x.query.clone()))
}

pub fn start_app_search<H: DiscoveryHost>(app: &H, query: String, cx: &mut Context<H>) {
    let query = query.trim().to_owned();
    if query.is_empty() {
        APP_SEARCH.with(|s| *s.borrow_mut() = None);
        cx.notify();
        return;
    }
    let generation = APP_SEARCH.with(|s| {
        let mut s = s.borrow_mut();
        let generation = s.as_ref().map_or(0, |x| x.generation) + 1;
        *s = Some(AppSearch { query: query.clone(), generation, loading: true, ..AppSearch::default() });
        generation
    });
    APP_SCROLL.with(|h| h.set_offset(gpui::point(gpui::px(0.), gpui::px(0.))));
    fetch_app_search_page(app, query, 1, generation, cx);
}

fn fetch_app_search_page<H: DiscoveryHost>(app: &H, query: String, page: u32, generation: u64, cx: &mut Context<H>) {
    let fut = app.backend().directory_get(app_search_path(&query, page, phoenix_i18n::locale()));
    cx.spawn(async move |this, cx| {
        let v = fut.await.unwrap_or(Value::Null);
        let res = parse_app_search(&v);
        APP_SEARCH.with(|s| {
            let mut s = s.borrow_mut();
            let Some(st) = s.as_mut().filter(|x| x.generation == generation) else { return };
            st.loading = false;
            st.num_pages = res.num_pages;
            st.done = page >= res.num_pages || res.apps.len() < APP_SEARCH_PAGE_SIZE as usize;
            st.apps.extend(res.apps);
            st.page = page;
        });
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn maybe_load_more_apps<H: DiscoveryHost>(app: &H, cx: &mut Context<H>) {
    let near = APP_SCROLL.with(|h| h.max_offset().y + h.offset().y < gpui::px(600.));
    if !near {
        return;
    }
    let next = APP_SEARCH.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.as_mut()?;
        if st.loading || st.done {
            return None;
        }
        st.loading = true;
        Some((st.query.clone(), st.page + 1, st.generation))
    });
    if let Some((q, p, g)) = next {
        fetch_app_search_page(app, q, p, g, cx);
    }
}

fn ensure_app_input<H: DiscoveryHost>(window: &mut Window, cx: &mut Context<H>) {
    if APP_INPUT.with(|i| i.borrow().is_some()) {
        return;
    }
    let q = app_search_query().unwrap_or_default();
    let input = cx.new(|cx| gpui_component::input::InputState::new(window, cx).placeholder(phoenix_i18n::t!("discovery.search")).default_value(q));
    cx.subscribe(&input, |a: &mut H, i, ev: &gpui_component::input::InputEvent, cx| match ev {
        gpui_component::input::InputEvent::PressEnter { .. } => {
            let q = i.read(cx).value().to_string();
            start_app_search(a, q, cx);
        }
        gpui_component::input::InputEvent::Change => cx.notify(),
        _ => {}
    })
    .detach();
    APP_INPUT.with(|i| *i.borrow_mut() = Some(input));
}

fn app_search_field<H: DiscoveryHost>(cx: &mut Context<H>) -> gpui::Div {
    let Some(input) = APP_INPUT.with(|i| i.borrow().clone()) else { return static_search() };
    let filled = !input.read(cx).value().is_empty();
    search_shell()
        .when(filled, |d| d.border_color(tk(idx::INPUT_BORDER_ACTIVE)))
        .child(div().flex_1().min_w_0().text_size(z(14.)).child(gpui_component::input::Input::new(&input).appearance(false).bordered(false)))
        .when(filled, |d| {
            d.child(
                div()
                    .id("discovery-app-search-clear")
                    .flex_none()
                    .size(z(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .a11y_button(|| phoenix_i18n::t!("settings.search_clear"))
                    .on_click(cx.listener(|_, _, w, cx| {
                        clear_app_search(w, cx);
                    }))
                    .child(gpui::svg().path(phoenix_theme::icons::path("settings/circle-x")).size(z(16.)).text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))),
            )
        })
}

fn clear_app_search<H: DiscoveryHost>(window: &mut Window, cx: &mut Context<H>) {
    if let Some(i) = APP_INPUT.with(|i| i.borrow().clone()) {
        i.update(cx, |s, cx| s.set_value("", window, cx));
    }
    APP_SEARCH.with(|s| *s.borrow_mut() = None);
    APP_SCROLL.with(|h| h.set_offset(gpui::point(gpui::px(0.), gpui::px(0.))));
    cx.notify();
}

fn app_search_page<H: DiscoveryHost>(window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    let (query, apps, loading) = APP_SEARCH.with(|s| {
        let s = s.borrow();
        let st = s.as_ref().expect("app search");
        (st.query.clone(), st.apps.clone(), st.loading)
    });
    let cols = app_columns(f32::from(window.viewport_size().width) / phoenix_theme::zoom());
    let mut grid = div().px(z(32.)).py(z(24.)).grid().grid_cols(cols as u16).gap(z(16.));
    if loading && apps.is_empty() {
        for _ in 0..cols * 2 {
            grid = grid.child(div().h(z(275.)).rounded(z(8.)).bg(tk(idx::BACKGROUND_BASE_LOW)).border_1().border_color(tk(idx::BORDER_SUBTLE)));
        }
    } else {
        for a in &apps {
            grid = grid.child(app_card(a, cx));
        }
    }
    let content = if apps.is_empty() && !loading {
        div().pt(z(96.)).flex().justify_center().child(text(16., 20., FontWeight::MEDIUM, tk(idx::TEXT_MUTED), phoenix_i18n::t!("search.no_results")))
    } else {
        grid
    };
    let mut body = div().id("discovery-apps-scroll").size_full().overflow_y_scroll().pt(z(HEADER_H));
    body = APP_SCROLL.with(|s| body.track_scroll(s));
    body = body.child(content);
    let back = div()
        .id("discovery-app-search-back")
        .flex_none()
        .size(z(32.))
        .rounded(z(4.))
        .bg(gpui::hsla(240. / 360., 0.04, 0.61, 0.12))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .a11y_button(|| phoenix_i18n::t!("common.back"))
        .on_click(cx.listener(|_, _, w, cx| {
            clear_app_search(w, cx);
        }))
        .child(gpui::svg().path(phoenix_theme::icons::path("nav/back")).size(z(18.)).text_color(tk(idx::INTERACTIVE_TEXT_ACTIVE)));
    let left = div()
        .h_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(z(20.))
        .child(back)
        .child(text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), phoenix_i18n::t!("discovery.search_results", query = query)).min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap());
    div().size_full().relative().bg(tk(idx::BACKGROUND_BASE_LOWEST)).child(body).child(bar(left.into_any_element(), Some(app_search_field(cx)), true)).into_any_element()
}
