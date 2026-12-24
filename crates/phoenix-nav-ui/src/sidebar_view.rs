use gpui::{AnyElement, App, Context, Entity, FontWeight, IntoElement, ParentElement, Pixels, Point, SharedString, Styled, Window, div, prelude::*, px};
use phoenix_backend::{backend::Backend, perms::has_perm};
use phoenix_model::Id;
use phoenix_theme::{Palette, c, generated::idx, m, space, z};
use phoenix_ui_kit::{
    a11y, bidi,
    tag::Tag as _,
    icon::{Icon, icon},
    modal,
};

use crate::{
    channel_dnd,
    channel_list::{BoostMenu, DraggedChannel, ROW_RADIUS, boost_goal, boost_goal_max, reorder_line, t},
    rail_host::RailHost,
};

pub trait SidebarHost: RailHost + phoenix_shop_ui::host::QuestHost {
    fn favorites_view(&self) -> bool {
        self.side().favorites_view
    }
    fn open_favorites_add(pos: Point<Pixels>, window: &mut Window);
    fn open_boost_bar_menu(guild: Id, pos: Point<Pixels>, window: &mut Window);
    fn open_boost_layer(guild: Id);
    fn guild_channel_ids(&self, guild: Id) -> Vec<Id>;
    fn favorites_guild() -> Id {
        crate::favorites::GUILD
    }
    fn batch_channel_update(&mut self, guild: Id, body: serde_json::Value, cx: &mut Context<Self>);
    fn is_admin(&self, guild: Id) -> bool;
    fn has_guide(features: &[String]) -> bool;
    fn guide_open(&self, cx: &App) -> bool;
    fn community_open(&self, cx: &App) -> bool;
    fn open_guide(&mut self, guild: Id, cx: &mut Context<Self>);
    fn open_events(&mut self, guild: Id, cx: &mut Context<Self>);
    fn open_community(&mut self, guild: Id, cx: &mut Context<Self>);
    fn quest_probe() -> AnyElement {
        phoenix_shop_ui::quest_bar::host_probe()
    }
    fn quest_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        phoenix_shop_ui::quest_bar::render(self, cx)
    }
    fn quest_overlay(&self, bottom: f32, inset: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        phoenix_shop_ui::quest_bar::overlay(self, bottom, inset, cx)
    }
    fn voice_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn clips_activity(&self, cx: &mut Context<Self>) -> Option<AnyElement>;
}

pub fn favorites_header<H: SidebarHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let menu_open = app.guild_menu_open();
    let fg = t(idx::TEXT_STRONG);
    div()
        .h(px(m::HEADER_H + 1.))
        .flex_none()
        .p(z(10.))
        .flex()
        .items_center()
        .justify_between()
        .gap(z(4.))
        .border_b_1()
        .border_color(t(idx::BORDER_SUBTLE))
        .child(
            div()
                .id("favorites-header")
                .h(z(32.))
                .min_w_0()
                .px(z(10.))
                .flex()
                .items_center()
                .gap(z(2.))
                .rounded(z(8.))
                .cursor_pointer()
                .hover(|s| s.bg(t(idx::BACKGROUND_MOD_NORMAL)))
                .when(menu_open, |d| d.bg(t(idx::BACKGROUND_MOD_NORMAL)))
                .on_click(cx.listener(|a: &mut H, _, _, cx| {
                    a.toggle_guild_menu(cx);
                    cx.notify();
                }))
                .child(
                    div()
                        .min_w_0()
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(fg)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(phoenix_i18n::t!("fav.title")),
                )
                .child(icon(Icon::Chevron, 16. * phoenix_theme::zoom(), fg).when(menu_open, |i| i.with_transformation(gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI))))),
        )
        .child(
            div()
                .id("favorites-add")
                .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("fav.add_title")))
                .size(z(32.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(z(8.))
                .cursor_pointer()
                .hover(|s| s.bg(t(idx::BACKGROUND_MOD_NORMAL)))
                .on_mouse_down(gpui::MouseButton::Left, |ev, w, cx| {
                    cx.stop_propagation();
                    let pos = gpui::point(ev.position.x - z(16.), ev.position.y + z(20.));
                    H::open_favorites_add(pos, w);
                })
                .child(gpui::svg().path(phoenix_theme::icons::path("plus-medium")).size(z(20.)).flex_none().text_color(fg)),
        )
        .into_any_element()
}

pub fn header<H: SidebarHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    if app.favorites_view() {
        return favorites_header(app, cx);
    }
    crate::server_header::render(app, cx)
}

pub fn reorder_slots<H: SidebarHost>(app: &H, g: Id) -> Vec<channel_dnd::Slot> {
    app.guild_channel_ids(g)
        .iter()
        .filter_map(|id| app.channel(*id))
        .map(channel_dnd::display_slot)
        .collect()
}

pub fn reorderable<H: SidebarHost>(app: &H, entity: &Entity<H>, id: Id, el: AnyElement) -> AnyElement {
    let Some(ch) = app.channel(id) else { return el };
    let Some(g) = ch.guild.filter(|g| *g != H::favorites_guild()) else { return el };
    if !has_perm(app.backend().guild_permissions(g), 1 << 4) {
        return el;
    }
    let slots = reorder_slots(app, g);
    let mark = channel_dnd::over().filter(|(_, target)| *target == id).map(|(dragged, _)| {
        reorder_line(match channel_dnd::category_drop(&slots, dragged, id) {
            Some(d) => d.after,
            None => channel_dnd::lands_after(&slots, dragged, id),
        })
    });
    let drop_e = entity.clone();
    div()
        .id(("channel-dnd", id.0))
        .w_full()
        .relative()
        .on_drag(DraggedChannel { id, name: ch.name.clone() }, |d: &DraggedChannel, _, _, cx: &mut App| cx.new(|_| d.clone()))
        .on_drag_move::<DraggedChannel>(move |ev, window, cx| {
            let dragged = ev.drag(cx).id;
            let next = if ev.bounds.contains(&ev.event.position) {
                (channel_dnd::can_drop(&slots, dragged, id) || channel_dnd::category_drop(&slots, dragged, id).is_some())
                    .then_some((dragged, id))
            } else if channel_dnd::over().is_some_and(|(_, t)| t == id) {
                None
            } else {
                return;
            };
            if channel_dnd::set_over(next) {
                window.refresh();
            }
        })
        .on_drop(move |d: &DraggedChannel, _, cx| {
            channel_dnd::set_over(None);
            drop_e.update(cx, |a, cx| drop_channel(a, d.id, id, cx))
        })
        .child(el)
        .children(mark)
        .into_any_element()
}

pub fn drop_channel<H: SidebarHost>(app: &mut H, dragged: Id, target: Id, cx: &mut Context<H>) {
    cx.notify();
    let Some(g) = app.channel(target).and_then(|c| c.guild) else { return };
    let slots = reorder_slots(app, g);
    if let Some(d) = channel_dnd::category_drop(&slots, dragged, target) {
        drop_into_category(app, g, dragged, d, &slots, cx);
        return;
    }
    let Some(body) = channel_dnd::reorder_body(&slots, dragged, target) else { return };
    app.batch_channel_update(g, body, cx);
}

fn drop_into_category<H: SidebarHost>(app: &mut H, g: Id, dragged: Id, d: channel_dnd::CategoryDrop, slots: &[channel_dnd::Slot], cx: &mut Context<H>) {
    let old_parent = app.channel(dragged).and_then(|c| c.parent);
    let moved = old_parent != d.parent;
    if moved && let Some(cat) = d.parent {
        let ok = app.backend().channel_permissions(cat).is_none_or(|p| p & (1 << 10) != 0 && p & (1 << 4) != 0);
        if !ok {
            return;
        }
    }
    let Some(body) = channel_dnd::move_body(slots, dragged, d.reference, d.parent) else { return };
    let category = d.parent.filter(|_| moved);
    let prompt = category.is_some_and(|cat| {
        let roles = |c: Id| app.backend().channel_permissions(c).is_some_and(|p| p & (1 << 28) != 0);
        channel_dnd::wants_sync_prompt(
            roles(dragged) && roles(cat),
            app.backend().overwrites_match(dragged, cat),
            old_parent,
            old_parent.and_then(|p| app.backend().overwrites_match(dragged, p)),
        )
    });
    match category {
        Some(cat) if prompt => {
            SYNC_PROMPT.with(|p| *p.borrow_mut() = Some(SyncPrompt { guild: g, channel: dragged, category: cat, body }));
        }
        _ => app.batch_channel_update(g, body, cx),
    }
}

fn finish_sync_prompt<H: SidebarHost>(app: &mut H, sync: bool, cx: &mut Context<H>) {
    let Some(mut p) = SYNC_PROMPT.with(|s| s.borrow_mut().take()) else { return };
    if sync && let Some(items) = p.body.as_array_mut() {
        let id = serde_json::json!(p.channel.0.to_string());
        if let Some(m) = items.iter_mut().find(|m| m.get("id") == Some(&id)) {
            m["lock_permissions"] = serde_json::json!(true);
        }
    }
    app.batch_channel_update(p.guild, p.body, cx);
    cx.notify();
}

struct SyncPrompt {
    guild: Id,
    channel: Id,
    category: Id,
    body: serde_json::Value,
}

thread_local! {
    static SYNC_PROMPT: std::cell::RefCell<Option<SyncPrompt>> = const { std::cell::RefCell::new(None) };
}

pub fn sync_prompt<H: SidebarHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let (channel, category) = SYNC_PROMPT.with(|p| p.borrow().as_ref().map(|p| (p.channel, p.category)))?;
    let ch = app.channel(channel)?;
    let channel_name = if channel_dnd::class(ch.kind) == channel_dnd::Class::Text {
        format!("#{}", ch.name)
    } else {
        ch.name.to_string()
    };
    let category_name = app.channel(category).map(|c| c.name.to_string()).unwrap_or_default();
    let text = phoenix_i18n::t!("dnd.sync_body", channel = channel_name.as_str(), category = category_name.as_str()).to_string();
    let bold = gpui::HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() };
    let mut ranges = Vec::new();
    if let Some(a) = text.find(channel_name.as_str()) {
        ranges.push((a..a + channel_name.len(), bold));
        if let Some(b) = text[a + channel_name.len()..].find(category_name.as_str()).filter(|_| !category_name.is_empty()) {
            let b = b + a + channel_name.len();
            ranges.push((b..b + category_name.len(), bold));
        }
    }
    let (ok, cancel, close) = (cx.entity(), cx.entity(), cx.entity());
    Some(modal::confirm_labeled(
        modal::Confirm {
            title: phoenix_i18n::t!("dnd.sync_title"),
            body: vec![gpui::StyledText::new(text).with_highlights(ranges).into_any_element()],
            confirm_label: phoenix_i18n::t!("dnd.sync_confirm"),
            danger: false,
            on_confirm: std::rc::Rc::new(move |_, cx| ok.update(cx, |a, cx| finish_sync_prompt(a, true, cx))),
            on_cancel: std::rc::Rc::new(move |_, cx| cancel.update(cx, |a, cx| finish_sync_prompt(a, false, cx))),
        },
        phoenix_i18n::t!("dnd.sync_keep"),
        std::rc::Rc::new(move |_, cx| {
            SYNC_PROMPT.with(|p| *p.borrow_mut() = None);
            close.update(cx, |_, cx| cx.notify());
        }),
    ))
}

pub fn guild_top<H: SidebarHost>(app: &H, entity: Entity<H>, cx: &App) -> impl IntoElement {
    let ev_entity = entity.clone();
    let boost_entity = entity.clone();
    let perms = app.selected_guild().map(|g| app.backend().guild_permissions(g)).unwrap_or(0);
    let mods = has_perm(perms, (1 << 1) | (1 << 2) | (1 << 5));
    let features = app.selected_guild().map(|g| app.guild_features(g)).unwrap_or_default();
    let has = |f: &str| features.iter().any(|x| x == f);
    let browse: Option<SharedString> = if has("GUILD_ONBOARDING") {
        Some(phoenix_i18n::t!("guild.top.channels_roles"))
    } else if has("COMMUNITY") {
        Some(phoenix_i18n::t!("guild.top.browse"))
    } else {
        None
    };
    let guide = has("COMMUNITY") && H::has_guide(&features);
    let member_safety = mods
        && (has("COMMUNITY") || has("ENABLED_MODERATION_EXPERIENCE_FOR_NON_COMMUNITY") || has("MEMBER_VERIFICATION_MANUAL_APPROVAL"));
    let (guide_on, page_on) = (app.guide_open(cx), app.community_open(cx));
    let item = |id: &'static str, glyph: &'static str, label: SharedString, on: bool| {
        div().pl(z(space::xs())).pr(z(8.)).py(z(1.)).child(
            div()
                .id(id)
                .h(z(space::channels_name_lh() + 8.))
                .px(z(space::xs()))
                .rounded(z(ROW_RADIUS))
                .flex()
                .items_center()
                .gap(z(space::xs()))
                .cursor_pointer()
                .text_color(t(if on { idx::INTERACTIVE_TEXT_ACTIVE } else { idx::CHANNELS_DEFAULT }))
                .when(on, |d| d.bg(t(idx::INTERACTIVE_BACKGROUND_SELECTED)))
                .when(!on, |d| d.hover(|s| s.bg(t(idx::INTERACTIVE_BACKGROUND_HOVER)).text_color(t(idx::INTERACTIVE_TEXT_HOVER))))
                .tag(move || id.into())
                .child(gpui::svg().path(phoenix_theme::icons::path(glyph)).size(z(20.)).flex_none().text_color(t(if on { idx::INTERACTIVE_TEXT_ACTIVE } else { idx::CHANNEL_ICON })))
                .child(
                    bidi::align(div(), &label)
                        .flex_1()
                        .min_w_0()
                        .text_size(z(16.))
                        .line_height(z(space::channels_name_lh()))
                        .font_weight(FontWeight::MEDIUM)
                        .text_ellipsis()
                        .child(label),
                ),
        )
    };
    div()
        .w_full()
        .pt(z(12.))
        .flex()
        .flex_col()
        .children(app.selected_guild().and_then(|g| {
            let (n, on) = app.backend().guild_boosts(g)?;
            let menu: Option<BoostMenu> = app.is_admin(g).then(|| {
                Box::new(move |pos: Point<Pixels>, w: &mut Window, _: &mut App| H::open_boost_bar_menu(g, pos, w)) as BoostMenu
            });
            boost_goal(n, on, boost_goal_max(&app.guild_features(g)), Box::new(move |_: &mut Window, _: &mut App| H::open_boost_layer(g)), menu)
        }))
        .when(guide, |d| {
            let ent = entity.clone();
            d.child(
                div()
                    .id("g-guide-open")
                    .on_click(move |_, _, cx| {
                        ent.update(cx, |a, cx| {
                            if let Some(g) = a.selected_guild() {
                                a.open_guide(g, cx);
                            }
                        })
                    })
                    .child(item("g-guide", "signpost", phoenix_i18n::t!("guild.top.guide"), guide_on)),
            )
        })
        .child(
            div()
                .id("g-events-open")
                .on_click(move |_, _, cx| {
                    ev_entity.update(cx, |a, cx| {
                        if let Some(g) = a.selected_guild() {
                            a.open_events(g, cx);
                        }
                    })
                })
                .child(item("g-events", "calendar", phoenix_i18n::t!("guild.top.events"), false)),
        )
        .when_some(browse, |d, label| {
            let ent = entity.clone();
            d.child(
                div()
                    .id("g-browse-open")
                    .on_click(move |_, _, cx| {
                        ent.update(cx, |a, cx| {
                            if let Some(g) = a.selected_guild() {
                                a.open_community(g, cx);
                            }
                        })
                    })
                    .child(item("g-browse", "channel-browse", label, page_on)),
            )
        })
        .when(member_safety, |d| d.child(item("g-members", "members", phoenix_i18n::t!("guild.top.members"), false)))
        .child(
            div()
                .id("g-boosts-open")
                .on_click(move |_, _, cx| {
                    boost_entity.update(cx, |a, cx| {
                        if let Some(g) = a.selected_guild() {
                            H::open_boost_layer(g);
                            cx.notify();
                        }
                    })
                })
                .child(item("g-boosts", "boost", phoenix_i18n::t!("guild.top.boosts"), false)),
        )
        .child(div().mt(z(space::sm() - 1.)).ml(z(space::md())).mr(z(space::md() - 9. + 8.)).h(z(1.)).bg(t(idx::BORDER_SUBTLE)).tag(|| "guild-top-divider".into()))
        .child(div().h(z(12.)))
}

fn frame_bg(fallback: u32) -> gpui::Hsla {
    use phoenix_theme::client_theme::{Level, surface};
    surface(Level::AppFrame, Some(Level::AppFrame), fallback)
}

pub const PANELS_OVERLAP: f32 = m::PANELS_OVERLAP;

pub fn panels_spacing() -> f32 {
    phoenix_theme::space::xs()
}

pub fn panels_frame<S: Styled>(s: S) -> S {
    s.flex_none()
        .w(z(m::SERVER_BAR_W + crate::sidebar_resize::width() - 1. + phoenix_ui_kit::viewport::hairline_css()))
        .mt(z(-panels_spacing() - PANELS_OVERLAP))
        .flex()
        .flex_col()
}

pub fn panels<H: SidebarHost>(app: &H, cx: &mut Context<H>) -> impl IntoElement {
    panels_frame(div()).child(panels_body(app, cx))
}

pub fn panels_body<H: SidebarHost>(app: &H, cx: &mut Context<H>) -> impl IntoElement {
    let spacing = panels_spacing();
    div()
        .w_full()
        .relative()
        .child(div().absolute().top(z(10.)).bottom_0().left_0().w(z(m::server_bar_w())).bg(frame_bg(Palette::BG_TERTIARY)))
        .child(
            div()
                .absolute()
                .top(z(10.))
                .bottom_0()
                .right_0()
                .left(z(m::server_bar_w()))
                .border_l_1()
                .border_color(c(Palette::APP_FRAME_BORDER))
                .bg(frame_bg(Palette::BG_SECONDARY)),
        )
        .child(H::quest_probe())
        .child(panels_card(app, cx))
        .children(app.quest_overlay(spacing + 1. + m::USER_PANEL_H, spacing + 1., cx))
}

fn panels_card<H: SidebarHost>(app: &H, cx: &mut Context<H>) -> impl IntoElement {
    use phoenix_theme::client_theme::{Level, fixed_bg, fixed_layer};
    a11y::named(div().id("user-area"), gpui::Role::Region, || phoenix_i18n::t!("a11y.user_area"))
        .flex_none()
        .m(z(panels_spacing()))
        .rounded(z(8.))
        .border_1()
        .border_color(t(idx::BORDER_MUTED))
        .bg(fixed_bg(phoenix_theme::tok(idx::BACKGROUND_BASE_LOW)))
        .tag(|| "user-panel".into())
        .overflow_hidden()
        .relative()
        .flex()
        .flex_col()
        .children(fixed_layer(Level::Highest, z(7.)))
        .children(app.quest_bar(cx))
        .children(app.voice_panel(cx))
        .children(app.clips_activity(cx))
        .child(crate::user_panel::render(app, cx))
}
