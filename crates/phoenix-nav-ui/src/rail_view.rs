use gpui::{AnyElement, App, Context, ElementId, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, svg};
use phoenix_host::Nav;
use phoenix_model::{Guild, Id, ImageRef};
use phoenix_theme::{Palette, c, generated::idx, m, tok, z};
use phoenix_ui_kit::{
    a11y,
    blob_mask::masked,
    hover,
    icon::{Icon, icon},
    tag::Tag as _,
};

use crate::{
    rail::*,
    rail_dnd::{self, RailDrop, RailNode},
    rail_host::{RailEntry, RailHost, RailMenu},
};

enum Item<'a> {
    Guild(&'a Guild),
    Folder { id: u64, name: SharedString, color: u32, guilds: Vec<&'a Guild>, open: bool },
}

pub fn render<H: RailHost>(app: &H, cx: &mut Context<H>) -> impl IntoElement {
    if !cx.has_active_drag() {
        rail_dnd::set_over(None);
        rail_dnd::set_dragging(None);
    }
    let entity = cx.entity();
    let scroll = RAIL_SCROLL.with(|h| h.clone());
    let mut col = a11y::role(div().id("guild-rail").tag(|| "guilds".into()), gpui::Role::Tree)
        .size_full()
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .pt(z(PAD_TOP))
        .pb(z(pad_bottom()))
        .flex()
        .flex_col()
        .gap(z(gap()))
        .child(home(app, &entity));
    let fav = favorites(app, &entity);
    let fav_n = usize::from(fav.is_some());
    col = col.children(fav);
    let dms = unread_dm_items(app, &entity);
    let dm_n = dms.len();
    let base = 2 + fav_n + dm_n;
    col = col.children(dms).child(separator_tagged("rail-separator-top"));
    let mut slots: Vec<Option<Jump>> = vec![None; 1 + dm_n];
    let cull = !cx.has_active_drag() && !a11y::on();
    let window_y = rail_window(&scroll);
    let entries = app.rail_entries();
    let items: Vec<Item<'_>> = entries
        .iter()
        .filter_map(|e| match e {
            RailEntry::Guild(g) => app.guild(*g).map(Item::Guild),
            RailEntry::Folder { id, name, color, guilds, open } => Some(Item::Folder {
                id: *id,
                name: name.clone(),
                color: *color,
                guilds: guilds.iter().filter_map(|g| app.guild(*g)).collect(),
                open: *open,
            }),
        })
        .collect();
    for (i, item) in items.into_iter().enumerate() {
        let ix = base + i;
        match &item {
            Item::Guild(g) => slots.push((g.mentions > 0).then_some(Jump { ix, y: 0., h: ICON })),
            Item::Folder { guilds, open: false, .. } => {
                slots.push(guilds.iter().any(|g| g.mentions > 0).then_some(Jump { ix, y: 0., h: FOLDER }))
            }
            Item::Folder { guilds, open: true, .. } => {
                slots.push(None);
                for (k, g) in guilds.iter().enumerate() {
                    let y = FOLDER + gap() - FOLDER_PAD + k as f32 * (ICON + gap());
                    slots.push((g.mentions > 0).then_some(Jump { ix, y, h: ICON }));
                }
            }
        }
        if cull {
            let h = match &item {
                Item::Guild(_) => Some(ICON),
                Item::Folder { open: false, .. } => Some(FOLDER),
                Item::Folder { open: true, .. } => None,
            };
            if let Some(h) = h.filter(|_| offscreen(&scroll, ix, window_y)) {
                col = col.child(div().w_full().h(z(h)).flex_none());
                continue;
            }
        }
        col = match item {
            Item::Guild(g) => col.child(guild(app, &entity, g, None, false)),
            Item::Folder { id, name, color, guilds, open } => {
                col.child(folder(app, &entity, id, name, color, &guilds, open))
            }
        };
    }
    let e = entity.clone();
    col = col
        .child(separator_tagged("rail-separator-bottom"))
        .child(
            action(&entity, "add-server", Icon::PlusCircle, phoenix_i18n::t!("rail.add_server"))
                .on_click(move |_, w, cx| e.update(cx, |a, cx| a.open_join_server(w, cx))),
        )
        .child({
            let e = entity.clone();
            action(&entity, "discover", Icon::Compass, phoenix_i18n::t!("rail.discover"))
                .on_click(move |_, _, cx| {
                    e.update(cx, |_, cx| {
                        phoenix_home_ui::discovery_page::open(phoenix_home_ui::discovery::Tab::Servers);
                        cx.notify();
                    })
                })
        });
    slots.extend([None; TRAILING_SLOTS]);
    let (top_bar, bottom_bar) = unread_bars(&scroll, &slots, cx);
    a11y::named(div().id("servers-nav"), gpui::Role::Navigation, || phoenix_i18n::t!("a11y.servers_sidebar"))
        .w(z(m::server_bar_w()))
        .flex_none()
        .h_full()
        .relative()
        .bg(c(Palette::BG_TERTIARY))
        .group(phoenix_ui_kit::scrollbar::THIN_FADE_GROUP)
        .child(col)
        .children(phoenix_ui_kit::scrollbar::thin_fade_scrollbar_div(&scroll))
        .children(top_bar)
        .children(bottom_bar)
}

pub fn track_hover<H: RailHost>(el: gpui::Stateful<gpui::Div>, key: u64, entity: &Entity<H>) -> gpui::Stateful<gpui::Div> {
    let e = entity.clone();
    el.on_hover(move |over, _, cx| {
        let changed = HOVERED.with(|h| {
            let next = if *over { Some(key) } else if h.get() == Some(key) { None } else { h.get() };
            let changed = next != h.get();
            h.set(next);
            changed
        });
        if changed {
            e.update(cx, |_, cx| cx.notify());
        }
    })
}

fn facepile_row<H: RailHost>(app: &H, icon_name: &'static str, users: &[Id], max: usize) -> gpui::Div {
    let (shown, more) = tooltip_avatar_slice_max(users.len(), max);
    let tok = |i| c(tok(i));
    div()
        .mt(z(8.))
        .flex()
        .items_center()
        .child(svg().path(phoenix_theme::icons::path(icon_name)).size(z(20.)).mr(z(8.)).flex_none().text_color(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
        .children(users.iter().take(shown).enumerate().map(|(k, u)| {
            let last = k + 1 == shown && more == 0;
            div()
                .flex_none()
                .relative()
                .size(z(24.))
                .when(!last, |d| d.mr(z(-6.)))
                .when(k > 0, |d| d.child(facepile_cut()))
                .child(phoenix_ui_kit::avatar::avatar(app.user(*u), 24.))
        }))
        .when(more > 0, |d| {
            d.child(
                div().flex_none().relative().when(shown > 0, |d| d.child(facepile_cut())).child(
                    div()
                        .flex_none()
                        .h(z(24.))
                        .min_w(z(24.))
                        .px(z(8.))
                        .rounded(z(12.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(tok(idx::BACKGROUND_BASE_LOWEST))
                        .text_color(tok(idx::TEXT_DEFAULT))
                        .text_size(z(12.))
                        .line_height(z(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("+{more}")),
                ),
            )
        })
}

fn facepile_cut() -> gpui::Div {
    div().absolute().left(z(-2.)).top(z(-1.)).size(z(26.)).rounded_full().bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
}

pub fn activity_row<H: RailHost>(app: &H, icon_name: &'static str, users: &[Id]) -> Option<gpui::Div> {
    (!users.is_empty()).then(|| facepile_row(app, icon_name, users, TOOLTIP_MAX_USERS))
}

pub fn stage_facepile_row<H: RailHost>(app: &H, speakers: &[Id], listeners: usize) -> Option<gpui::Div> {
    if speakers.is_empty() {
        return None;
    }
    let tok = |i| c(tok(i));
    Some(
        facepile_row(app, "stage", speakers, TOOLTIP_MAX_SPEAKERS).child(
            div()
                .flex_none()
                .h(z(24.))
                .ml(z(8.))
                .px(z(8.))
                .rounded(z(12.))
                .flex()
                .items_center()
                .bg(tok(idx::BACKGROUND_BASE_LOWEST))
                .child(svg().path(phoenix_theme::icons::path("headphones")).size(z(16.)).flex_none().text_color(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                .child(
                    div()
                        .ml(z(4.))
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(tok(idx::TEXT_DEFAULT))
                        .child(listeners.to_string()),
                ),
        ),
    )
}

pub fn guild_tooltip_extra<H: RailHost>(app: &H, g: &Guild) -> Option<gpui::Div> {
    tooltip_rows(app, &app.guild_tooltip(g.id))
}

pub fn tooltip_rows<H: RailHost>(app: &H, state: &GuildTooltipState) -> Option<gpui::Div> {
    if state.is_empty() {
        return None;
    }
    let after_rows = !state.voice.is_empty() || !state.stream.is_empty();
    Some(
        div()
            .flex()
            .flex_col()
            .children(stage_facepile_row(app, &state.stage, state.listeners))
            .children(activity_row(app, "speaker", &state.voice))
            .children(activity_row(app, "voice/screen", &state.stream))
            .children(activity_row(app, "apps", &state.activity))
            .when(state.muted, |d| {
                d.child(
                    div()
                        .when(after_rows, |d| d.mt(z(8.)))
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(tok(idx::TEXT_MUTED)))
                        .child(state.muted_until.and_then(phoenix_i18n::stamps::muted_until).unwrap_or_else(|| phoenix_i18n::t!("rail.muted"))),
                )
            }),
    )
}

pub fn guild_tooltip_name<H: RailHost>(app: &H, g: &Guild) -> AnyElement {
    let mut features = app.guild_features(g.id);
    if g.discoverable {
        features.push("DISCOVERABLE".into());
    }
    let kind = crate::guild_badge::kind(&features);
    let badge = match kind {
        crate::guild_badge::Kind::Staff => None,
        crate::guild_badge::Kind::Discoverable => Some(crate::guild_badge::discovery(18.)),
        _ => crate::guild_badge::element(kind, crate::guild_badge::premium(g.boosts, g.boost_tier), 18.),
    };
    div()
        .flex()
        .items_start()
        .children(badge.map(|b| div().flex_none().h(z(24.667)).pt(z(2.)).mr(z(8.)).child(b)))
        .child(div().min_w_0().line_clamp(2).text_ellipsis().child(g.name.clone()))
        .into_any_element()
}

pub fn row<H: RailHost>(id: impl Into<ElementId>, key: u64, entity: &Entity<H>) -> gpui::Stateful<gpui::Div> {
    let e = entity.clone();
    let row = track_hover(
        div()
            .id(id)
            .w_full()
            .h(z(ICON))
            .flex_none()
            .flex()
            .justify_center()
            .relative()
            .cursor_pointer()
            .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| e.update(cx, |a, cx| a.press_rail_row(Id(key), cx))),
        key,
        entity,
    );
    phoenix_ui_kit::focus_ring::ring_inset(row, hover::key(("rail-row", key)), ICON_RADIUS, (m::server_bar_w() - ICON) / 2., 0.)
}

pub fn unread_dm_items<H: RailHost>(app: &H, entity: &Entity<H>) -> Vec<AnyElement> {
    app.rail_dms()
        .into_iter()
        .filter_map(|d| app.channel(d))
        .map(|ch| {
            let id = ch.id;
            let key = id.0;
            let hover = hovered(key);
            let extra = app.nav().extras.get(&id);
            let is_group = extra.is_some_and(|e| e.is_group_dm());
            let u = (!is_group).then(|| ch.voice_users.first().and_then(|u| app.user(*u))).flatten();
            let name = u.map(|u| u.display_name.clone()).unwrap_or_else(|| ch.name.clone());
            let kind = if is_group { phoenix_ui_kit::a11y::Kind::GroupDm } else { phoenix_ui_kit::a11y::Kind::Dm };
            let members = extra.map_or(0, |e| (e.recipients + 1) as u32);
            let icon_el: AnyElement = if is_group {
                match extra.and_then(|e| e.group_icon.clone()) {
                    Some(ImageRef::Url(url)) => gpui::img(url).size(z(ICON)).rounded_full().flex_none().into_any_element(),
                    _ => div()
                        .size(z(ICON))
                        .flex_none()
                        .rounded_full()
                        .bg(c(phoenix_theme::DEFAULT_AVATAR[(id.0 % 5) as usize]))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(Icon::Members, 22., gpui::white()))
                        .into_any_element(),
                }
            } else {
                phoenix_ui_kit::avatar::avatar(u, ICON)
            };
            let e = entity.clone();
            a11y::named(row(("rail-dm", id.0), key, entity).tag(move || format!("guildsnav___{}", id.0)), gpui::Role::TreeItem, || {
                phoenix_ui_kit::a11y::channel(kind, &name, &phoenix_ui_kit::a11y::ChannelInfo { mentions: ch.mentions, unread: ch.unread, members, ..Default::default() })
            })
                .on_click(move |_, _, cx| {
                    e.update(cx, |a, cx| {
                        a.navigate(Nav::Home, cx);
                        a.navigate(Nav::Channel(id), cx);
                    })
                })
                .child(pill(key, app.selected_guild().is_none() && app.selected_channel() == Some(id), hover, ch.mentions > 0))
                .child(masked(ICON, false, icon_el, voice_badge(app.dm_media(id)), count(ch.mentions)))
                .when(hover, |d| d.child(right_tooltip(name, ICON)))
                .into_any_element()
        })
        .collect()
}

pub fn home<H: RailHost>(app: &H, entity: &Entity<H>) -> AnyElement {
    let selected = app.selected_guild().is_none() && !app.side().favorites_view && !phoenix_home_ui::discovery_page::current().is_some();
    let hover = hovered(HOME_KEY);
    let pending = app.home_pending();
    let e = entity.clone();
    a11y::named(row("home", HOME_KEY, entity).tag(|| "guildsnav___home".into()), gpui::Role::TreeItem, || phoenix_i18n::t!("a11y.direct_messages"))
        .when(a11y::on(), |d| d.aria_selected(selected))
        .on_click(move |_, _, cx| e.update(cx, |a, cx| a.home_click(cx)))
        .child(pill(HOME_KEY, selected, hover, false))
        .child(masked(
            ICON,
            false,
            div()
                .size(z(ICON))
                .flex()
                .items_center()
                .justify_center()
                .rounded(z(ICON_RADIUS))
                .node("button", || "rail-home-icon".into())
                .relative()
                .child(hover::fade_to(
                    hover::key(("rail-tile", HOME_KEY)),
                    selected || hover,
                    c(Palette::GUILD_ICON_BG),
                    c(Palette::BLURPLE),
                    150,
                    hover::EASE_OUT,
                    ICON_RADIUS,
                ))
                .child(hover::eased_fade(hover::key(("rail-tile", HOME_KEY)), 150, hover::EASE_OUT, svg().path(phoenix_theme::icons::path("discord-logo")).size(z(24.)).flex_none(), |s, t| s.text_color(hover::mix(c(Palette::TEXT_NORMAL), gpui::white(), t)))),
            None,
            count(pending),
        ))
        .when(hover, |d| d.child(right_tooltip(app.home_label(), ICON)))
        .into_any_element()
}

pub fn favorites<H: RailHost>(app: &H, entity: &Entity<H>) -> Option<AnyElement> {
    if !app.favorites_enabled() {
        return None;
    }
    let selected = app.side().favorites_view;
    let hover = hovered(FAVORITES_KEY);
    let (unread, mentions) = app.favorites_badge();
    let e = entity.clone();
    Some(
        row("favorites", FAVORITES_KEY, entity)
            .tag(|| "guildsnav___favorites".into())
            .on_click(move |_, _, cx| e.update(cx, |a, cx| a.open_favorites(cx)))
            .on_mouse_down(gpui::MouseButton::Right, |ev, w, _| H::open_rail_menu(RailMenu::Favorites, ev.position, w))
            .child(pill(FAVORITES_KEY, selected, hover, unread))
            .child(masked(
                ICON,
                false,
                div()
                    .size(z(ICON))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(z(ICON_RADIUS))
                    .node("button", || "rail-favorites-icon".into())
                    .relative()
                    .child(hover::fade_to(
                        hover::key(("rail-tile", FAVORITES_KEY)),
                        selected || hover,
                        c(Palette::GUILD_ICON_BG),
                        c(Palette::BLURPLE),
                        150,
                        hover::EASE_OUT,
                        ICON_RADIUS,
                    ))
                    .child(hover::eased_fade(hover::key(("rail-tile", FAVORITES_KEY)), 150, hover::EASE_OUT, svg().path(phoenix_theme::icons::path("star")).size(z(20.)).flex_none(), |s, t| s.text_color(hover::mix(c(Palette::TEXT_NORMAL), gpui::white(), t)))),
                None,
                count(mentions),
            ))
            .when(hover, |d| d.child(right_tooltip_with(phoenix_i18n::t!("fav.title"), tooltip_rows(app, &app.favorites_tooltip()), ICON)))
            .into_any_element(),
    )
}

pub fn drop_target<H: RailHost>(el: gpui::Stateful<gpui::Div>, node: RailNode, folder: Option<u64>, last: bool, entity: &Entity<H>) -> gpui::Stateful<gpui::Div> {
    let drop_e = entity.clone();
    el.on_drag_move::<DraggedGuild>(move |ev, window, cx| {
        let inside = ev.bounds.contains(&ev.event.position);
        let next = if inside {
            let y = f32::from(ev.event.position.y - ev.bounds.origin.y);
            rail_dnd::zone(ev.drag(cx).node, node, folder, last, y, f32::from(ev.bounds.size.height))
        } else if rail_dnd::over().is_some_and(|d| d.target() == node || (last && matches!(d, RailDrop::FolderEnd(f) if Some(f) == folder))) {
            None
        } else {
            return;
        };
        if rail_dnd::set_over(next) {
            window.refresh();
        }
    })
    .on_drop(move |d: &DraggedGuild, _, cx| {
        let at = rail_dnd::take_over();
        rail_dnd::set_dragging(None);
        drop_e.update(cx, |a, cx| a.drop_on_rail(d.node, at, cx))
    })
    .children(drop_marks(node, folder, last, ICON))
}

pub fn guild<H: RailHost>(app: &H, entity: &Entity<H>, g: &Guild, folder: Option<u64>, last: bool) -> AnyElement {
    let id = g.id;
    let selected = app.selected_guild() == Some(id) && !app.side().favorites_view;
    let hover = hovered(id.0);
    let has_icon = matches!(g.icon, ImageRef::Url(_));
    let active = selected || hover;
    let e = entity.clone();
    let drag = DraggedGuild { node: RailNode::Guild(id), icon: g.icon.clone(), acronym: g.acronym.clone(), folder: None };
    let icon_box = div()
        .size(z(ICON))
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .rounded(z(ICON_RADIUS))
        .when(!has_icon, |d| d.bg(c(if active { Palette::BLURPLE } else { Palette::GUILD_ICON_BG })))
        .text_color(if active && !has_icon { gpui::white() } else { c(Palette::TEXT_NORMAL) })
        .node("button", move || format!("rail-guild-icon-{}", id.0))
        .child(guild_inner(g, ICON, [ICON_RADIUS; 4], hover));
    drop_target(row(("guild", id.0), id.0, entity).tag(move || format!("guildsnav___{}", id.0)), RailNode::Guild(id), folder, last, entity)
        .map(|d| a11y::named(d, gpui::Role::TreeItem, || crate::a11y::guild(&g.name, g.mentions, g.unread, app.guild_media(g.id))))
        .when(a11y::on(), |d| d.aria_selected(selected).aria_level(if folder.is_some() { 2 } else { 1 }))
        .on_click(move |_, _, cx| e.update(cx, |app, cx| app.navigate(Nav::Guild(id), cx)))
        .on_mouse_down(gpui::MouseButton::Right, move |ev, w, _| {
            H::open_rail_menu(RailMenu::Guild(id), ev.position, w)
        })
        .on_drag(drag, |d: &DraggedGuild, _, _, cx: &mut App| start_drag(d, cx))
        .map(|d| {
            if rail_dnd::dragging() == Some(RailNode::Guild(id)) {
                return d.child(drag_placeholder(false));
            }
            d.child(pill(id.0, selected, hover, g.unread))
                .child(masked(ICON, false, icon_box, voice_badge(app.guild_media(g.id)), count(g.mentions)))
                .when(hover, |d| d.child(right_tooltip_el(guild_tooltip_name(app, g), guild_tooltip_extra(app, g), ICON)))
        })
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
pub fn folder<H: RailHost>(
    app: &H,
    entity: &Entity<H>,
    id: u64,
    name: SharedString,
    color: u32,
    guilds: &[&Guild],
    open: bool,
) -> AnyElement {
    let key = id | (1 << 63);
    let hover = hovered(key);
    let unread = guilds.iter().any(|g| g.unread);
    let mentions: u32 = guilds.iter().map(|g| g.mentions).sum();
    let has_selected = !app.side().favorites_view && guilds.iter().any(|g| Some(g.id) == app.selected_guild());
    let e = entity.clone();
    let head_inner: AnyElement = if open {
        div()
            .size(z(FOLDER))
            .p(z(FOLDER_PAD))
            .child(
                div()
                    .size(z(ICON))
                    .rounded(z(ICON_RADIUS))
                    .node("button", move || format!("rail-folder-icon-{id}"))
                    .flex()
                    .items_center()
                    .justify_center()
                    .relative()
                    .child(hover::fade_to(
                        hover::key(("rail-folder-icon", id)),
                        hover,
                        gpui::transparent_black(),
                        c(tok(idx::BACKGROUND_MOD_SUBTLE)),
                        150,
                        hover::EASE_OUT,
                        ICON_RADIUS,
                    ))
                    .child(
                        div()
                            .w(z(15.))
                            .h(z(15.))
                            .relative()
                            .child(div().absolute().top_0().left_0().w(z(7.5)).h(z(4.)).rounded_tl(z(2.25)).rounded_tr(z(1.5)).bg(c(color)))
                            .child(div().absolute().top(z(2.25)).left_0().w(z(15.)).h(z(12.75)).rounded(z(2.25)).bg(c(color))),
                    ),
            )
            .into_any_element()
    } else {
        let inner = FOLDER - PREVIEW_PAD * 2.;
        let cell = (inner - PREVIEW_GAP) / 2.;
        let mut grid = div().size(z(inner)).flex().flex_wrap().gap(z(PREVIEW_GAP));
        for (i, g) in guilds.iter().take(4).enumerate() {
            let r = preview_radii(i);
            grid = grid.child(
                corners(div().size(z(cell)), r)
                    .overflow_hidden()
                    .when(!matches!(g.icon, ImageRef::Url(_)), |d| d.bg(c(Palette::BG_PRIMARY)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(c(Palette::TEXT_NORMAL))
                    .child(guild_inner(g, cell, r, false)),
            );
        }
        div()
            .size(z(FOLDER))
            .rounded(z(FOLDER_RADIUS))
            .p(z(PREVIEW_PAD))
            .bg(c(color).opacity(0.4))
            .node("button", move || format!("rail-folder-icon-{id}"))
            .child(grid)
            .into_any_element()
    };
    let drag = DraggedGuild { node: RailNode::Folder(id), icon: ImageRef::Default(0), acronym: SharedString::default(), folder: Some(color) };
    let header = drop_target(row(("folder", id), key, entity).tag(move || format!("guildsnav___folder-{id}")), RailNode::Folder(id), None, false, entity)
        .on_drag(drag, |d: &DraggedGuild, _, _, cx: &mut App| start_drag(d, cx))
        .map(|d| a11y::named(d, gpui::Role::TreeItem, || crate::a11y::folder(&name, mentions)))
        .when(a11y::on(), |d| d.aria_expanded(open).aria_level(1))
        .h(z(FOLDER))
        .on_click(move |_, _, cx| e.update(cx, |a, cx| a.toggle_folder(id, cx)))
        .on_mouse_down(gpui::MouseButton::Right, move |ev, w, _| {
            H::open_rail_menu(RailMenu::Folder(id), ev.position, w)
        })
        .map(|d| {
            if rail_dnd::dragging() == Some(RailNode::Folder(id)) {
                return d.child(drag_placeholder(true));
            }
            d.child(pill(key, !open && has_selected, hover, !open && unread))
                .child(masked(
                    FOLDER,
                    true,
                    head_inner,
                    if open { None } else { voice_badge(app.folder_media(&guilds.iter().map(|g| g.id).collect::<Vec<_>>())) },
                    count(mentions).filter(|_| !open),
                ))
                .when(hover, |d| d.child(right_tooltip(name.clone(), FOLDER)))
        });
    if !open {
        return header.into_any_element();
    }
    let mut body =
        div().w_full().mt(z(gap() - FOLDER_PAD)).flex().flex_col().gap(z(gap())).pb(z(FOLDER_PAD));
    let n = guilds.len();
    for (i, g) in guilds.iter().enumerate() {
        body = body.child(guild(app, entity, g, Some(id), i + 1 == n));
    }
    div()
        .w_full()
        .relative()
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(z((m::server_bar_w() - FOLDER) / 2.))
                .w(z(FOLDER))
                .rounded(z(FOLDER_RADIUS))
                .border_1()
                .border_color(c(Palette::BORDER_MUTED))
                .bg(c(color).opacity(0.15)),
        )
        .child(div().flex().flex_col().child(header).child(body))
        .into_any_element()
}

pub fn action<H: RailHost>(entity: &Entity<H>, id: &'static str, i: Icon, label: SharedString) -> gpui::Stateful<gpui::Div> {
    let key = if id == "add-server" { ADD_KEY } else { DISCOVER_KEY };
    let hover = hovered(key);
    let selected = key == DISCOVER_KEY && phoenix_home_ui::discovery_page::current().is_some();
    a11y::named(row(id, key, entity).tag(move || format!("guildsnav___{}", if id == "add-server" { "create-join-button" } else { "guild-discover-button" })), gpui::Role::Button, || label.clone())
        .child(pill(key, selected, hover, false))
        .child(
            div()
                .size(z(ICON))
                .rounded(z(ICON_RADIUS))
                .node("button", move || format!("rail-{id}-icon"))
                .relative()
                .child(hover::fade_to(
                    hover::key(("rail-tile", key)),
                    hover || selected,
                    c(Palette::GUILD_ICON_BG),
                    c(Palette::BLURPLE),
                    150,
                    hover::EASE_OUT,
                    ICON_RADIUS,
                ))
                .flex()
                .items_center()
                .justify_center()
                .child(hover::eased_fade(hover::key(("rail-tile", key)), 150, hover::EASE_OUT, icon(i, 20. * phoenix_theme::zoom(), c(Palette::TEXT_NORMAL)), |s, t| s.text_color(hover::mix(c(Palette::TEXT_NORMAL), gpui::white(), t)))),
        )
        .when(hover, |d| d.child(right_tooltip(label, ICON)))
}
