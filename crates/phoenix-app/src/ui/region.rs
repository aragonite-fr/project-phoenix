use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};

use gpui::{AnyElement, App, AppContext, Context, Entity, EntityId, IntoElement, ParentElement, Render, StyleRefinement, Styled, Subscription, WeakEntity, Window, div};

use crate::app::PhoenixApp;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Rail,
    Sidebar,
    Pane,
    Messages,
    Picker,
    Members,
    Header,
    Composer,
    Panels,
    Title,
}

pub struct Region {
    app: WeakEntity<PhoenixApp>,
    kind: Kind,
    _watch: Subscription,
}

pub struct Regions {
    rail: Entity<Region>,
    sidebar: Entity<Region>,
    pane: Entity<Region>,
    messages: Entity<Region>,
    picker: Entity<Region>,
    members: Entity<Region>,
    header: Entity<Region>,
    composer: Entity<Region>,
    panels: Entity<Region>,
    title: Entity<Region>,
}

thread_local! {
    static USED: RefCell<Vec<EntityId>> = const { RefCell::new(Vec::new()) };
    static RENDERED: RefCell<Vec<EntityId>> = const { RefCell::new(Vec::new()) };
    static KEPT: RefCell<Vec<EntityId>> = const { RefCell::new(Vec::new()) };
    static PARENT: Cell<Option<EntityId>> = const { Cell::new(None) };
    static CHILDREN: RefCell<HashMap<Option<EntityId>, Vec<EntityId>>> = RefCell::new(HashMap::new());
}

fn region(app: &Entity<PhoenixApp>, kind: Kind, cx: &mut Context<PhoenixApp>) -> Entity<Region> {
    let weak = app.downgrade();
    let app = app.clone();
    cx.new(move |cx| Region { app: weak, kind, _watch: cx.observe(&app, |_, _, cx| cx.notify()) })
}

impl Regions {
    pub fn new(cx: &mut Context<PhoenixApp>) -> Self {
        let app = cx.entity();
        Self {
            rail: region(&app, Kind::Rail, cx),
            sidebar: region(&app, Kind::Sidebar, cx),
            pane: region(&app, Kind::Pane, cx),
            messages: region(&app, Kind::Messages, cx),
            picker: region(&app, Kind::Picker, cx),
            members: region(&app, Kind::Members, cx),
            header: region(&app, Kind::Header, cx),
            composer: region(&app, Kind::Composer, cx),
            panels: region(&app, Kind::Panels, cx),
            title: region(&app, Kind::Title, cx),
        }
    }

    pub fn placed(&self) -> u32 {
        let views = [
            (Kind::Rail, &self.rail),
            (Kind::Sidebar, &self.sidebar),
            (Kind::Pane, &self.pane),
            (Kind::Messages, &self.messages),
            (Kind::Picker, &self.picker),
            (Kind::Members, &self.members),
            (Kind::Header, &self.header),
            (Kind::Composer, &self.composer),
            (Kind::Panels, &self.panels),
            (Kind::Title, &self.title),
        ];
        let placed = placed_views();
        views.iter().filter(|(_, view)| placed.contains(&view.entity_id())).fold(0, |mask, (kind, _)| mask | 1 << slot(*kind))
    }

    pub fn rail(&self) -> AnyElement {
        let w = crate::theme::m::server_bar_w();
        place(&self.rail, StyleRefinement::default().w(crate::theme::z(w)).flex_none().h_full())
    }

    pub fn sidebar(&self) -> AnyElement {
        let w = crate::ui::sidebar_resize::width() + crate::theme::m::sidebar_extra_w();
        place(&self.sidebar, StyleRefinement::default().w(crate::theme::z(w)).flex_none().h_full())
    }

    pub fn pane(&self) -> AnyElement {
        place(&self.pane, StyleRefinement::default().flex_1().min_w_0().h_full())
    }

    pub fn messages(&self) -> AnyElement {
        place(&self.messages, StyleRefinement::default().size_full())
    }

    pub fn members(&self) -> AnyElement {
        let w = crate::theme::z(crate::theme::m::member_list_w() + phoenix_ui_kit::viewport::hairline_css());
        place(&self.members, StyleRefinement::default().w(w).flex_none().h_full())
    }

    pub fn header(&self) -> AnyElement {
        place(&self.header, StyleRefinement::default().w_full().h(crate::theme::z(crate::theme::m::HEADER_H + 1.)).flex_none())
    }

    pub fn composer(&self) -> AnyElement {
        place_with(&self.composer, fit_style(StyleRefinement::default()), Entity::cached_fit)
    }

    pub fn title(&self) -> AnyElement {
        place(&self.title, StyleRefinement::default().w_full().h(crate::theme::z(crate::theme::m::TITLE_BAR_H)).flex_none())
    }

    pub fn panels(&self) -> AnyElement {
        place_with(&self.panels, crate::ui::sidebar::panels_frame(StyleRefinement::default()), Entity::cached_fit)
    }

    pub fn picker(&self) -> AnyElement {
        place(&self.picker, StyleRefinement::default().absolute().inset_0())
    }
}

fn slot(kind: Kind) -> usize {
    kind as usize + 1
}

fn placed_views() -> Vec<EntityId> {
    CHILDREN.with_borrow(|children| {
        let mut placed = children.get(&None).cloned().unwrap_or_default();
        let mut next = 0;
        while let Some(id) = placed.get(next).copied() {
            for child in children.get(&Some(id)).into_iter().flatten() {
                if !placed.contains(child) {
                    placed.push(*child);
                }
            }
            next += 1;
        }
        placed
    })
}

fn fit_style<S: Styled>(s: S) -> S {
    s.w_full().flex_none().flex().flex_col()
}

fn place(view: &Entity<Region>, style: StyleRefinement) -> AnyElement {
    place_with(view, style, Entity::cached)
}

fn a11y_on() -> bool {
    #[cfg(test)]
    if tests::FORCE_A11Y.get() {
        return true;
    }
    crate::ui::a11y::on()
}

fn place_with<V: Render, E: IntoElement>(
    view: &Entity<V>,
    style: StyleRefinement,
    cached: impl FnOnce(Entity<V>, StyleRefinement) -> E,
) -> AnyElement {
    USED.with_borrow_mut(|u| u.push(view.entity_id()));
    CHILDREN.with_borrow_mut(|c| c.entry(PARENT.get()).or_default().push(view.entity_id()));
    if a11y_on() {
        let mut frame = div();
        *frame.style() = style;
        frame.child(view.clone()).into_any_element()
    } else {
        cached(view.clone(), style).into_any_element()
    }
}

pub fn begin_frame() -> bool {
    let full = USED.with_borrow(|u| RENDERED.with_borrow(|r| u.iter().all(|id| r.contains(id))));
    USED.with_borrow_mut(|u| KEPT.with_borrow_mut(|k| std::mem::swap(u, k)));
    USED.with_borrow_mut(|u| u.clear());
    RENDERED.with_borrow_mut(|r| r.clear());
    CHILDREN.with_borrow_mut(|c| c.remove(&None));
    full
}

pub fn notify_pane(app: &Entity<PhoenixApp>, cx: &mut App) {
    let views = app.read(cx).regions.as_ref().map(|r| (r.pane.clone(), r.messages.clone(), r.header.clone(), r.composer.clone()));
    match views {
        Some((pane, messages, header, composer)) => {
            messages.update(cx, |_, cx| cx.notify());
            header.update(cx, |_, cx| cx.notify());
            composer.update(cx, |_, cx| cx.notify());
            pane.update(cx, |_, cx| cx.notify());
        }
        None => app.update(cx, |_, cx| cx.notify()),
    }
}

pub fn notify_members(app: &Entity<PhoenixApp>, cx: &mut App) {
    let members = app.read(cx).regions.as_ref().map(|r| r.members.clone());
    match members {
        Some(members) => members.update(cx, |_, cx| cx.notify()),
        None => app.update(cx, |_, cx| cx.notify()),
    }
}

pub fn notify_picker(app: &PhoenixApp, cx: &mut App) -> bool {
    let Some(picker) = app.regions.as_ref().map(|r| r.picker.clone()) else { return false };
    picker.update(cx, |_, cx| cx.notify());
    true
}

pub fn kept(view: EntityId) -> bool {
    KEPT.with_borrow(|k| k.contains(&view))
}

fn panels_content(body: AnyElement) -> AnyElement {
    match (a11y_on(), crate::media::lru::chat()) {
        (true, Some(cache)) => fit_style(gpui::image_cache(cache)).child(body).into_any_element(),
        (true, None) => body,
        (false, Some(cache)) => crate::ui::sidebar::panels_frame(gpui::image_cache(cache)).child(body).into_any_element(),
        (false, None) => crate::ui::sidebar::panels_frame(div()).child(body).into_any_element(),
    }
}

impl Render for Region {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        RENDERED.with_borrow_mut(|r| r.push(id));
        crate::ui::chat::selection::begin_view(id);
        crate::ui::context_menu::begin_view(id);
        let Some(app) = self.app.upgrade() else { return div().into_any_element() };
        let kind = self.kind;
        CHILDREN.with_borrow_mut(|c| c.remove(&Some(id)));
        let outer = PARENT.replace(Some(id));
        let el = app.update(cx, |app, cx| match kind {
            Kind::Rail => crate::ui::server_bar::render(app, cx).into_any_element(),
            Kind::Sidebar => crate::ui::sidebar::render(app, cx),
            Kind::Pane => div().size_full().flex().child(crate::ui::home::main_pane(app, window, cx)).into_any_element(),
            Kind::Messages => crate::ui::chat::message_list(app, cx),
            Kind::Members => crate::ui::members::render(app, cx).into_any_element(),
            Kind::Header => phoenix_chat_ui::header::header(app, cx, false).into_any_element(),
            Kind::Composer => fit_style(div()).child(crate::ui::chat::composer::render(app, window, cx)).into_any_element(),
            Kind::Picker => div().size_full().children(crate::ui::pickers::cached_picker(app, window, cx)).into_any_element(),
            Kind::Panels => crate::ui::sidebar::panels_body(app, cx).into_any_element(),
            Kind::Title => crate::ui::title_bar::render(app, window, cx).into_any_element(),
        });
        PARENT.set(outer);
        let el = match kind {
            Kind::Composer => match crate::media::lru::chat() {
                Some(cache) => fit_style(gpui::image_cache(cache)).child(el).into_any_element(),
                None => el,
            },
            Kind::Panels => panels_content(el),
            _ => crate::media::lru::scope(el),
        };
        crate::media::lru::tracked(slot(kind), el).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{InteractiveElement, px};
    use std::cell::Cell;

    thread_local! {
        pub(super) static FORCE_A11Y: Cell<bool> = const { Cell::new(false) };
    }

    impl Render for Regions {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            begin_frame();
            div().size_full().flex()
                .child(self.rail())
                .child(self.sidebar())
                .child(div().flex_1().flex().flex_col().child(self.composer()).child(self.panels()))
        }
    }

    struct MarginPanel;

    impl Render for MarginPanel {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let background = div().absolute().inset_0().debug_selector(|| "background".into());
            let card = div().m(px(8.)).h(px(48.)).debug_selector(|| "card".into());
            panels_content(div().relative().w_full().child(background).child(card).into_any_element())
        }
    }

    struct PanelsLayout(Entity<MarginPanel>);

    impl Render for PanelsLayout {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let frame = crate::ui::sidebar::panels_frame(StyleRefinement::default());
            div().size_full().flex().flex_col().justify_end().child(place_with(&self.0, frame, Entity::cached_fit))
        }
    }

    #[gpui::test]
    fn panels_keep_the_card_and_background_bounds_with_a_screen_reader(cx: &mut gpui::TestAppContext) {
        cx.update(crate::media::lru::init);
        let [cached, accessible] = [false, true].map(|active| {
            FORCE_A11Y.set(active);
            let (_, window) = cx.add_window_view(|_, cx| PanelsLayout(cx.new(|_| MarginPanel)));
            (window.debug_bounds("card").unwrap(), window.debug_bounds("background").unwrap())
        });
        FORCE_A11Y.set(false);
        assert_eq!(accessible, cached);
    }

    #[gpui::test]
    fn notifying_one_region_repaints_its_siblings_only_with_a_screen_reader(cx: &mut gpui::TestAppContext) {
        for active in [false, true] {
            FORCE_A11Y.set(active);
            let window = cx.add_window(|_, cx| {
                let mut region = |kind| cx.new(|_| Region {
                    app: WeakEntity::new_invalid(),
                    kind,
                    _watch: Subscription::new(|| {}),
                });
                Regions {
                    rail: region(Kind::Rail),
                    sidebar: region(Kind::Sidebar),
                    pane: region(Kind::Pane),
                    messages: region(Kind::Messages),
                    picker: region(Kind::Picker),
                    members: region(Kind::Members),
                    header: region(Kind::Header),
                    composer: region(Kind::Composer),
                    panels: region(Kind::Panels),
                    title: region(Kind::Title),
                }
            });
            cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx)).unwrap();
            begin_frame();
            let ids = window.update(cx, |root, _, cx| {
                root.rail.update(cx, |_, cx| cx.notify());
                [root.rail.entity_id(), root.sidebar.entity_id(), root.composer.entity_id(), root.panels.entity_id()]
            }).unwrap();
            USED.with_borrow(|used| assert_eq!(used, &ids));
            RENDERED.with_borrow(|rendered| {
                assert!(rendered.contains(&ids[0]));
                for id in &ids[1..] {
                    assert_eq!(rendered.contains(id), active);
                }
            });
        }
        FORCE_A11Y.set(false);
    }
}
