use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

use gpui::{
    AnyElement, App, Bounds, Context, FontWeight, ListOffset, ParentElement, Pixels, SharedString,
    Styled, Window, div, img, list, prelude::*, px,
};
use gpui_component::input::{InputEvent, InputState};
use phoenix_i18n::t;
use phoenix_model::{Guild, Id, ImageRef, SoundboardSound};
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::{hover as states, hover_icon, tag::Tag as _, tooltip::Tipped as _};

use phoenix_backend::backend::Backend as _;
use crate::host::{PickersHost, with_host};
use crate::parts::{empty_state, search_box, tk};
use crate::sound::*;
use crate::state::{Kind, Pickers, Row, Section, SoundboardState};

thread_local! {
    static ANCHOR: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
    static PANEL_ANCHOR: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
    static FROM_PANEL: Cell<bool> = const { Cell::new(false) };
    static FAVORITES: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
}

pub fn anchor_probe() -> impl IntoElement {
    gpui::canvas(|b, _, _| ANCHOR.set(Some(b)), |_, _, _, _| {}).absolute().top_0().left_0().size_full()
}

pub fn panel_anchor_probe() -> impl IntoElement {
    gpui::canvas(|b, _, _| PANEL_ANCHOR.set(Some(b)), |_, _, _, _| {}).absolute().top_0().left_0().size_full()
}

fn current_anchor() -> Option<Bounds<Pixels>> {
    if FROM_PANEL.get() { PANEL_ANCHOR.get().or(ANCHOR.get()) } else { ANCHOR.get().or(PANEL_ANCHOR.get()) }
}

pub fn toggle_from_panel<H: PickersHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    FROM_PANEL.set(true);
    toggle(app, window, cx);
}

pub fn toggle_from_call<H: PickersHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    FROM_PANEL.set(false);
    toggle(app, window, cx);
}

pub fn toggle<H: PickersHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    if is_open(cx) {
        close(cx);
        cx.notify();
        return;
    }
    if !app.vc().voice_channel.is_some() || app.sb_disabled_reason().is_some() {
        return;
    }
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(t!("soundboard.search")));
    let sub = cx.subscribe_in(&input, window, |app: &mut H, _, ev: &InputEvent, _, cx| {
        if matches!(ev, InputEvent::Change) {
            rebuild(app, cx);
            cx.notify();
        }
    });
    input.update(cx, |s, cx| s.focus(window, cx));
    {
        let st = &mut cx.global_mut::<Pickers>().soundboard;
        st.open = true;
        st.input = Some(input);
        st.sub = Some(sub);
        st.query.clear();
    }
    app.sb_ensure_loaded(cx);
    rebuild(app, cx);
    cx.notify();
}

pub fn on_sounds<H: PickersHost>(app: &H, guild: Id, sounds: Vec<SoundboardSound>, cx: &mut Context<H>) {
    cx.global_mut::<Pickers>().soundboard.guild_sounds.insert(guild, sounds);
    refresh(app, cx);
    cx.notify();
}

pub fn on_sound_upsert<H: PickersHost>(app: &H, guild: Id, sound: SoundboardSound, cx: &mut Context<H>) {
    upsert_sound(cx.global_mut::<Pickers>().soundboard.guild_sounds.entry(guild).or_default(), sound);
    refresh(app, cx);
    cx.notify();
}

pub fn on_sound_delete<H: PickersHost>(app: &H, guild: Id, sound: Id, cx: &mut Context<H>) {
    if let Some(list) = cx.global_mut::<Pickers>().soundboard.guild_sounds.get_mut(&guild) {
        list.retain(|s| s.id != sound);
    }
    refresh(app, cx);
    cx.notify();
}

pub fn refresh<H: PickersHost>(app: &H, cx: &mut Context<H>) {
    if is_open(cx) {
        rebuild(app, cx);
    }
}

pub fn build_sections(guilds: &[Guild], vg: Option<Id>, i: &Inputs) -> Vec<Section> {
    let Inputs { guild_sounds, defaults, top, favorites, played, nitro, query } = *i;

    let mut known: HashMap<Id, SoundboardSound> = HashMap::new();
    for g in guilds {
        for s in guild_sounds.get(&g.id).into_iter().flatten() {
            known.insert(s.id, s.clone());
        }
    }
    for s in defaults {
        known.entry(s.id).or_insert_with(|| s.clone());
    }
    let q = query.trim().to_lowercase();
    if !q.is_empty() {
        let mut hits: Vec<SoundboardSound> = Vec::new();
        let mut seen = HashSet::new();
        let order = guilds.iter().flat_map(|g| guild_sounds.get(&g.id).into_iter().flatten()).chain(defaults.iter());
        for s in order {
            if s.name.as_ref().is_some_and(|n| n.to_lowercase().contains(&q)) && seen.insert(s.id) {
                hits.push(s.clone());
            }
        }
        return vec![Section { kind: Kind::Search, key: "search".into(), sounds: hits, locked: false }];
    }
    let mut out = Vec::new();
    if let Some(g) = vg {
        let mine = guild_sounds.get(&g).cloned().unwrap_or_default();
        let picks: Vec<SoundboardSound> = top.iter().take(3).filter_map(|id| mine.iter().find(|s| s.id == *id).cloned()).collect();
        if !picks.is_empty() {
            let name = guilds.iter().find(|x| x.id == g).map(|x| x.name.clone()).unwrap_or_default();
            out.push(Section { kind: Kind::Top(name), key: "top".into(), sounds: picks, locked: false });
        }
    }
    let favs: Vec<SoundboardSound> = favorites.iter().filter_map(|id| known.get(&Id(*id)).cloned()).collect();
    if !favs.is_empty() {
        out.push(Section { kind: Kind::Favorites, key: "favorites".into(), sounds: favs, locked: false });
    }
    let fav_set: HashSet<u64> = favorites.iter().copied().collect();
    let freq: Vec<SoundboardSound> =
        played.iter().filter(|id| !fav_set.contains(id)).take(3).filter_map(|id| known.get(&Id(*id)).cloned()).collect();
    if !freq.is_empty() {
        out.push(Section { kind: Kind::Frequent, key: "frequent".into(), sounds: freq, locked: false });
    }
    if let Some(g) = vg
        && let Some(list) = guild_sounds.get(&g).filter(|l| !l.is_empty())
    {
        out.push(Section { kind: Kind::Guild(g), key: g.0.to_string(), sounds: list.clone(), locked: false });
    }
    let default_section = (!defaults.is_empty()).then(|| Section { kind: Kind::Defaults, key: "0".into(), sounds: defaults.to_vec(), locked: false });
    if !nitro && let Some(d) = default_section.clone() {
        out.push(d);
    }
    for g in guilds {
        if Some(g.id) == vg {
            continue;
        }
        if let Some(list) = guild_sounds.get(&g.id).filter(|l| !l.is_empty()) {
            out.push(Section { kind: Kind::Guild(g.id), key: g.id.0.to_string(), sounds: list.clone(), locked: !nitro });
        }
    }
    if nitro && let Some(d) = default_section {
        out.push(d);
    }
    if !nitro {
        for s in &mut out {
            if matches!(s.kind, Kind::Favorites | Kind::Frequent) {
                s.locked = s.sounds.iter().any(|x| x.guild.is_some_and(|g| g.0 != 0 && Some(g) != vg));
            }
        }
    }
    out
}

pub fn rebuild<H: PickersHost>(app: &H, cx: &mut Context<H>) {
    let nitro = app.sb_nitro();
    let (favorites, played) = cx
        .global::<Pickers>()
        .frecency
        .as_ref()
        .map(|f| (f.favorite_sounds.clone(), f.played_sounds.clone()))
        .unwrap_or_default();
    let query = cx.global::<Pickers>().soundboard.input.as_ref().map(|i| i.read(cx).value().to_string()).unwrap_or_default();
    let st = &cx.global::<Pickers>().soundboard;
    let top = app.sb_voice_guild().and_then(|g| st.top.get(&g).cloned()).unwrap_or_default();
    let defaults = st.defaults.clone().unwrap_or_default();
    let sections = build_sections(
        app.guilds(),
        app.sb_voice_guild(),
        &Inputs { guild_sounds: &st.guild_sounds, defaults: &defaults, top: &top, favorites: &favorites, played: &played, nitro, query: &query },
    );
    let rows = build_rows(&sections, &st.collapsed);
    let st = &mut cx.global_mut::<Pickers>().soundboard;
    let changed_query = st.query != query;
    st.query = query;
    st.sections = sections;
    if st.rows != rows || changed_query {
        st.rows = rows;
        st.list.reset(st.rows.len());
    }
}

fn guild_of<H: PickersHost>(app: &H, g: Id) -> Option<&Guild> {
    app.guilds().iter().find(|x| x.id == g)
}

fn guild_icon<H: PickersHost>(app: &H, g: Id, size: f32) -> AnyElement {
    match guild_of(app, g) {
        Some(guild) => match &guild.icon {
            ImageRef::Url(u) => img(u.clone()).size(px(size)).rounded(px(size / 4.)).into_any_element(),
            _ => div()
                .size(px(size))
                .rounded(px(size / 4.))
                .bg(tk(idx::BACKGROUND_BASE_LOW))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(size * 0.375))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tk(idx::TEXT_DEFAULT))
                .child(guild.acronym.clone())
                .into_any_element(),
        },
        None => div().size(px(size)).into_any_element(),
    }
}

fn section_title<H: PickersHost>(app: &H, kind: &Kind) -> SharedString {
    match kind {
        Kind::Top(name) => t!("soundboard.top", guild = name),
        Kind::Favorites => t!("soundboard.favorites"),
        Kind::Frequent => t!("soundboard.frequent"),
        Kind::Guild(g) => guild_of(app, *g).map(|g| g.name.clone()).unwrap_or_default(),
        Kind::Defaults => t!("soundboard.defaults"),
        Kind::Search => t!("soundboard.results"),
    }
}

fn section_icon<H: PickersHost>(app: &H, kind: &Kind, size: f32, color: gpui::Hsla) -> AnyElement {
    match kind {
        Kind::Top(_) => named("picker/trophy", size, color),
        Kind::Favorites => named("picker/star", size, color),
        Kind::Frequent => named("picker/clock", size, color),
        Kind::Guild(g) => guild_icon(app, *g, size),
        Kind::Defaults | Kind::Search => named("discord", size, color),
    }
}

fn header_row<H: PickersHost>(app: &H, si: usize, s: &Section, collapsed: bool) -> AnyElement {
    let fg = tk(idx::INTERACTIVE_TEXT_DEFAULT);
    let key = s.key.clone();
    div()
        .id(("sb-header", si))
        .h(px(32.))
        .flex_none()
        .pl(px(8.))
        .pr(px(4.))
        .bg(tk(idx::BACKGROUND_BASE_LOW))
        .flex()
        .items_center()
        .child(
            div()
                .id(("sb-header-click", si))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_color(fg)
                .hover(|d| d.text_color(tk(idx::INTERACTIVE_TEXT_ACTIVE)))
                .child(section_icon(app, &s.kind, 16., fg))
                .child(
                    div()
                        .mx(px(4.))
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(14.))
                        .line_height(px(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(section_title(app, &s.kind)),
                )
                .child(named(if collapsed { "chevron-right" } else { "chevron" }, 16., fg))
                .map(|d| phoenix_ui_kit::a11y::expander(d, !collapsed, || section_title(app, &s.kind)))
                .on_click(move |_, w, cx| {
                    let key = key.clone();
                    with_host::<H>(cx, w, move |app, _, cx| {
                        let st = &mut cx.global_mut::<Pickers>().soundboard;
                        if !st.collapsed.remove(&key) {
                            st.collapsed.insert(key);
                        }
                        rebuild(app, cx);
                        cx.notify();
                    });
                }),
        )
        .into_any_element()
}

const OVERLAY_FADE_MS: u64 = 200;

pub fn sound_button<H: PickersHost>(app: &H, s: &SoundboardSound, locked: bool, key: (usize, usize)) -> AnyElement {
    let playing = H::sb_is_playing(s.id);
    let label = s.name.clone().unwrap_or_default();
    let emoji = emoji_of(s);
    let has_emoji = emoji.is_some();
    let sound = s.clone();
    let (sid, sguild) = (s.id, s.guild);
    let preview = s.clone();
    let can = !locked && app.sb_can_play(s);
    let info = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .p(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .overflow_hidden()
        .children(emoji)
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .line_clamp(2)
                .text_size(px(12.))
                .line_height(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tk(idx::TEXT_STRONG))
                .when(!has_emoji, |d| d.text_center())
                .child(label.clone()),
        );
    let overlay_bg = || div().absolute().inset_0().bg(tk(idx::BACKGROUND_SURFACE_HIGHEST)).opacity(0.8);
    let secondary = |id: &'static str, icon: &str, tip: SharedString| {
        div()
            .id(SharedString::from(format!("{id}-{}-{}", key.0, key.1)))
            .flex()
            .cursor_pointer()
            .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
            .hover(|d| d.text_color(tk(idx::INTERACTIVE_TEXT_HOVER)))
            .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || tip.clone()))
            .tip(tip)
            .child(named(icon, 16., tk(idx::INTERACTIVE_TEXT_DEFAULT)))
    };
    let preview_btn = secondary("sb-preview", "speaker", t!("soundboard.preview", name = label))
        .on_click(move |_, w, cx| {
            cx.stop_propagation();
            let p = preview.clone();
            with_host::<H>(cx, w, move |app, _, cx| app.sb_preview(&p, cx));
        });
    let fav = cx_favorite(s.id);
    let fav_btn = div()
        .id(SharedString::from(format!("sb-fav-{}-{}", key.0, key.1)))
        .flex()
        .cursor_pointer()
        .on_click(move |_, w, cx| {
            cx.stop_propagation();
            with_host::<H>(cx, w, move |app, _, cx| toggle_favorite(app, sid, cx));
        })
        .map(|d| {
            phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || {
                if fav { t!("soundboard.unfavorite", name = label) } else { t!("soundboard.favorite", name = label) }
            })
        })
        .tip(if fav {
            t!("soundboard.unfavorite", name = label)
        } else {
            t!("soundboard.favorite", name = label)
        })
        .child(if fav {
            named("star", 16., tk(idx::TEXT_FEEDBACK_WARNING))
        } else {
            named("star-outline", 16., tk(idx::INTERACTIVE_TEXT_DEFAULT))
        });
    let actions = div()
        .absolute()
        .inset_0()
        .px(px(8.))
        .flex()
        .items_center()
        .justify_between()
        .child(preview_btn)
        .when(!locked, |d| d.child(div().flex_1().flex().justify_center().child(named("play", 20., tk(idx::INTERACTIVE_TEXT_ACTIVE)))))
        .child(fav_btn);
    let hk = states::key(("sb-sound", s.id.0, key));
    let hover_layer = div()
        .absolute()
        .inset_0()
        .when(!locked, |d| d.child(overlay_bg()))
        .child(actions);
    let hover_layer = match states::state(hk) {
        Some((true, at)) if at.elapsed() < std::time::Duration::from_millis(OVERLAY_FADE_MS) => {
            use gpui::AnimationExt as _;
            hover_layer
                .with_animation(
                    gpui::ElementId::Name(format!("sb-overlay-{hk}-{at:?}").into()),
                    gpui::Animation::new(std::time::Duration::from_millis(OVERLAY_FADE_MS)).with_easing(states::cubic_bezier(0.25, 0.1, 0.25, 1.)),
                    |d, t| d.opacity(t),
                )
                .into_any_element()
        }
        Some((true, _)) => hover_layer.into_any_element(),
        _ => hover_layer.invisible().into_any_element(),
    };
    let button = states::track(div().id(SharedString::from(format!("sb-sound-{}-{}", key.0, key.1))), hk)
        .node("sound", || format!("sb-sound-{}-{}", key.0, key.1))
        .relative()
        .w(px(BUTTON_W))
        .h(px(BUTTON_H))
        .flex_none()
        .rounded(px(8.))
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
        .border_1()
        .border_color(if playing {
            tk(idx::BRAND_500)
        } else if phoenix_theme::high_contrast() {
            tk(idx::BORDER_MUTED)
        } else {
            gpui::transparent_black()
        })
        .when(!playing, |d| d.hover(|d| d.border_color(tk(idx::BORDER_SUBTLE))))
        .when(can, |d| d.cursor_pointer())
        .flex()
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_ui_kit::a11y::locked(label.clone(), locked)))
        .child(info)
        .when(locked, |d| {
            d.child(overlay_bg())
                .child(div().absolute().inset_0().flex().items_center().justify_center().child(named("lock", 20., tk(idx::INTERACTIVE_TEXT_ACTIVE))))
        })
        .child(hover_layer)
        .on_mouse_down(gpui::MouseButton::Right, move |ev, w, cx| {
            cx.stop_propagation();
            H::sb_sound_menu(sid, sguild, ev.position, w);
        })
        .on_click(move |_, w, cx| {
            let s = sound.clone();
            with_host::<H>(cx, w, move |app, _, cx| {
                app.sb_play(s, cx);
                cx.notify();
            });
        });
    div().w(px(BUTTON_W)).h(px(BUTTON_H)).flex_none().rounded(px(8.)).bg(tk(idx::BACKGROUND_BASE_LOWER)).child(button).into_any_element()
}

pub fn toggle_favorite<H: PickersHost>(app: &mut H, id: Id, cx: &mut Context<H>) {
    use phoenix_api::rest::frecency::FAVORITE_SOUNDS_MAX;
    let favs = cx.global::<Pickers>().frecency.as_ref().map(|f| f.favorite_sounds.clone()).unwrap_or_default();
    let on = !favs.contains(&id.0);
    if on && favs.len() >= FAVORITE_SOUNDS_MAX {
        app.sb_toast(t!("fav.limit", count = FAVORITE_SOUNDS_MAX), cx);
        return;
    }
    FAVORITES.with(|f| {
        let mut f = f.borrow_mut();
        if on {
            f.insert(id.0);
        } else {
            f.remove(&id.0);
        }
    });
    app.sb_set_favorite(id, on, cx);
    rebuild(app, cx);
}

fn cx_favorite(id: Id) -> bool {
    FAVORITES.with(|f| f.borrow().contains(&id.0))
}

fn render_row<H: PickersHost>(ix: usize, cx: &mut App) -> AnyElement {
    let Some(app) = cx.try_global::<Pickers>().and_then(|p| p.app.upgrade()).and_then(|a| a.downcast::<H>().ok()) else { return div().into_any_element() };
    let p = cx.global::<Pickers>();
    let st = &p.soundboard;
    let Some(row) = st.rows.get(ix).copied() else { return div().into_any_element() };
    let app = app.read(cx);
    match row {
        Row::Header(si) => {
            let s = &st.sections[si];
            header_row(app, si, s, st.collapsed.contains(&s.key))
        }
        Row::Sounds { section, start } => {
            let s = &st.sections[section];
            let end = (start + PER_ROW).min(s.sounds.len());
            div()
                .flex()
                .gap(px(8.))
                .pl(px(8.))
                .pb(px(8.))
                .children(s.sounds[start..end].iter().enumerate().map(|(i, x)| sound_button(app, x, s.locked || !x.available, (section, start + i))))
                .into_any_element()
        }
    }
}

fn rail<H: PickersHost>(app: &H, st: &SoundboardState) -> AnyElement {
    let active = active_section(st);
    let mut col = div().id("sb-rail").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().items_center().pt(px(8.));
    for (si, s) in st.sections.iter().enumerate() {
        if matches!(s.kind, Kind::Search) {
            continue;
        }
        let is_active = si == active;
        let guild = matches!(s.kind, Kind::Guild(_));
        let first = st.rows.iter().position(|r| *r == Row::Header(si)).unwrap_or(0);
        let ls = st.list.clone();
        let color = tk(if is_active { idx::INTERACTIVE_TEXT_ACTIVE } else { idx::INTERACTIVE_TEXT_DEFAULT });
        let content = match &s.kind {
            Kind::Guild(g) => guild_icon(app, *g, 32.),
            k => section_icon(app, k, 24., color),
        };
        col = col.child(
            crate::grid::rail_item(("sb-rail", si), guild, is_active, 8.)
                .tip(section_title(app, &s.kind))
                .child(content)
                .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || section_title(app, &s.kind)))
                .on_click(move |_, w, cx| {
                    ls.scroll_to(ListOffset { item_ix: first, offset_in_item: px(0.) });
                    with_host::<H>(cx, w, |_, _, cx| cx.notify());
                }),
        );
    }
    div()
        .w(px(RAIL_W))
        .flex_none()
        .h_full()
        .rounded_bl(px(8.))
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .when(phoenix_theme::high_contrast(), |d| d.border_r_1().border_color(tk(idx::BORDER_SUBTLE)))
        .flex()
        .flex_col()
        .child(col)
        .into_any_element()
}

pub fn render<H: PickersHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    if !is_open(cx) {
        return None;
    }
    if !app.vc().voice_channel.is_some() {
        close(cx);
        return None;
    }
    if let Some(f) = cx.global::<Pickers>().frecency.as_ref() {
        let set: HashSet<u64> = f.favorite_sounds.iter().copied().collect();
        FAVORITES.with(|x| *x.borrow_mut() = set);
    }
    let vp = window.viewport_size();
    let (left, top, h) = geometry(f32::from(vp.width), f32::from(vp.height), current_anchor());
    let st = &cx.global::<Pickers>().soundboard;
    let input = st.input.clone()?;
    let rail_el = rail(app, st);
    let empty = st.rows.is_empty();
    let loading = st.loading;
    let list_el: AnyElement = if empty {
        empty_state(if loading { t!("soundboard.loading") } else { t!("soundboard.empty") })
    } else {
        div()
            .relative()
            .size_full()
            .child(list(st.list.clone(), |ix, _w, cx| render_row::<H>(ix, cx)).size_full())
            .children(phoenix_ui_kit::scrollbar::thin_list_scrollbar("soundboard", &st.list))
            .into_any_element()
    };
    let volume_guild = app.sb_voice_guild();
    let header = div()
        .h(px(HEADER_H))
        .flex_none()
        .p(px(12.))
        .flex()
        .items_center()
        .shadow(vec![
            gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.2), offset: gpui::point(px(0.), px(1.)), blur_radius: px(0.), spread_radius: px(0.), inset: false },
            gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.04), offset: gpui::point(px(0.), px(1.5)), blur_radius: px(0.), spread_radius: px(0.), inset: false },
            gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.04), offset: gpui::point(px(0.), px(2.)), blur_radius: px(0.), spread_radius: px(0.), inset: false },
        ])
        .child(search_box(&input, t!("soundboard.search")))
        .child(
            div()
                .id("sb-volume")
                .ml(px(12.))
                .flex()
                .cursor_pointer()
                .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
                .tip(t!("soundboard.volume"))
                .map(|d| phoenix_ui_kit::a11y::pressed(phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || t!("soundboard.volume"))))
                .on_mouse_down(gpui::MouseButton::Left, move |ev, w, cx| {
                    cx.stop_propagation();
                    H::sb_volume_menu(volume_guild, ev.position, w);
                })
                .child(named("speaker", 24., tk(idx::INTERACTIVE_TEXT_DEFAULT))),
        );
    let panel = div()
        .id("soundboard-picker")
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Dialog, || t!("voice.soundboard")))
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(W))
        .h(px(h))
        .rounded(px(8.))
        .bg(tk(idx::BACKGROUND_BASE_LOW))
        .shadow(phoenix_ui_kit::shadow::popout_shadow())
        .overflow_hidden()
        .flex()
        .flex_col()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(header)
        .child(div().flex_1().min_h_0().flex().child(rail_el).child(div().flex_1().min_w_0().h_full().child(list_el)));
    Some(
        div()
            .id("soundboard-layer")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|_: &mut H, _, _, cx| {
                    close(cx);
                    cx.notify();
                }),
            )
            .child(panel)
            .into_any_element(),
    )
}

pub fn call_button<H: PickersHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let off = app.sb_disabled_reason().is_some();
    let open = is_open(cx);
    let hover = tk(idx::BACKGROUND_MOD_MUTED);
    let hk = states::key("call-soundboard");
    states::track(div().id("call-soundboard"), hk)
        .relative()
        .size(z(40.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(z(8.))
        .when(open && !off, |d| d.bg(hover))
        .when(!off, |d| d.hover(move |s| s.bg(hover)).cursor_pointer())
        .when(off, |d| d.opacity(0.5).cursor_not_allowed())
        .tip(app.sb_disabled_reason().unwrap_or_else(|| t!("voice.soundboard")))
        .child(hover_icon::icon(hk, phoenix_theme::icons::lottie_icons::Lottie::Soundboard, false, 20. * phoenix_theme::zoom(), (tk(idx::WHITE), tk(idx::WHITE)), || {
            gpui::svg().path("icons/voice/soundboard.svg").size(z(20.)).flex_none().text_color(tk(idx::WHITE)).into_any_element()
        }))
        .child(anchor_probe())
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || t!("voice.soundboard")))
        .on_click(cx.listener(move |app, _, window, cx| {
            if !off {
                hover_icon::clicked(hk);
                toggle_from_call(app, window, cx);
            }
        }))
        .into_any_element()
}

pub fn panel_button<H: PickersHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let off = app.sb_disabled_reason().is_some();
    let hk = states::key("voice-soundboard");
    let fg = tk(idx::CONTROL_SECONDARY_TEXT_DEFAULT);
    let dot = !off && app.sb_has_new_sounds(cx);
    let cut = tk(if states::hovered(hk) { idx::CONTROL_SECONDARY_BACKGROUND_HOVER } else { idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT });
    states::track(div().id("voice-soundboard"), hk)
        .node("button", || "voice-soundboard".into())
        .relative()
        .flex_1()
        .min_w_0()
        .h(z(32.))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::BORDER_MUTED))
        .bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
        .when(!off, |d| d.hover(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER))).cursor_pointer())
        .when(off, |d| d.opacity(0.3).cursor_not_allowed())
        .flex()
        .items_center()
        .justify_center()
        .tip(app.sb_disabled_reason().unwrap_or_else(|| t!("voice.soundboard")))
        .child(
            div()
                .relative()
                .flex_none()
                .size(z(20.))
                .child(hover_icon::icon(hk, phoenix_theme::icons::lottie_icons::Lottie::Soundboard, false, 20. * phoenix_theme::zoom(), (fg, fg), || {
                    gpui::svg().path("icons/voice/soundboard.svg").size(z(20.)).flex_none().text_color(fg).into_any_element()
                }))
                .when(dot, |d| {
                    d.child(div().absolute().left(z(12.)).top(z(12.)).size(z(10.)).rounded_full().bg(cut))
                        .child(div().absolute().right_0().bottom_0().size(z(6.)).rounded_full().bg(tk(idx::BLURPLE_50)))
                }),
        )
        .child(panel_anchor_probe())
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || t!("voice.soundboard")))
        .on_click(cx.listener(move |app, _, window, cx| {
            if !off {
                hover_icon::clicked(hk);
                toggle_from_panel(app, window, cx);
            }
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: u64, g: u64) -> SoundboardSound {
        SoundboardSound { id: Id(id), guild: Some(Id(g)), name: Some(format!("s{id}").into()), volume: 1., available: true, ..Default::default() }
    }

    #[test]
    fn new_sounds_follow_the_seen_threshold() {
        let me = Id(7);
        let mut a = s(50, 1);
        assert!(is_new_sound(&a, 40, me));
        assert!(!is_new_sound(&a, 50, me));
        a.user = Some(me);
        assert!(!is_new_sound(&a, 40, me));
        let b = SoundboardSound { available: false, ..s(60, 1) };
        assert!(!is_new_sound(&b, 40, me));
    }

    #[test]
    fn rows_group_by_three_and_collapse() {
        let sections = vec![
            Section { kind: Kind::Favorites, key: "favorites".into(), sounds: vec![s(1, 1)], locked: false },
            Section { kind: Kind::Defaults, key: "0".into(), sounds: (0..7).map(|i| s(10 + i, 0)).collect(), locked: false },
        ];
        let rows = build_rows(&sections, &HashSet::new());
        assert_eq!(rows.len(), 1 + 1 + 1 + 3);
        assert_eq!(rows[3], Row::Sounds { section: 1, start: 0 });
        assert_eq!(rows[5], Row::Sounds { section: 1, start: 6 });
        let collapsed: HashSet<String> = ["0".to_string()].into_iter().collect();
        assert_eq!(build_rows(&sections, &collapsed).len(), 3);
    }

    #[test]
    fn popout_sits_above_the_button() {
        let b = Bounds { origin: gpui::point(px(1017.3), px(775.2)), size: gpui::size(px(40.), px(40.)) };
        let (left, top, h) = geometry(1536., 840., Some(b));
        assert!((left - 771.8).abs() < 0.5, "{left}");
        assert!((top - 239.2).abs() < 0.5, "{top}");
        assert_eq!(h, H);
    }
}

thread_local! {
    static BADGE_EXP: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static BADGE_FETCHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static BADGE_REQUESTED: std::cell::RefCell<std::collections::HashSet<Id>> = std::cell::RefCell::new(std::collections::HashSet::new());
}

pub fn set_badge_experiment(list: &[(u32, i64)]) {
    let on = phoenix_api::rest::experiments::bucket(list, phoenix_api::rest::experiments::SOUNDBOARD_NEW_SOUNDS_BADGE) == 1;
    BADGE_EXP.with(|e| e.set(Some(on)));
}

fn badge_experiment<H: PickersHost + phoenix_host::AppHost>(app: &H, cx: &mut Context<H>) -> bool {
    if let Some(on) = BADGE_EXP.with(std::cell::Cell::get) {
        return on;
    }
    if !BADGE_FETCHING.with(|f| f.replace(true)) {
        let fut = app.backend().user_experiments();
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |_, cx| {
                match res {
                    Ok(list) => set_badge_experiment(&list),
                    Err(_) => BADGE_EXP.with(|e| e.set(Some(false))),
                }
                cx.notify();
            });
        })
        .detach();
    }
    false
}

pub fn has_new_sounds<H: PickersHost + phoenix_host::AppHost>(app: &H, cx: &mut Context<H>) -> bool {
    let Some(g) = app.sb_voice_guild() else { return false };
    if !badge_experiment(app, cx) {
        return false;
    }
    let Some(seen) = app.sb_sounds_seen(g) else { return false };
    let me = app.me().id;
    match cx.global::<Pickers>().soundboard.guild_sounds.get(&g) {
        Some(sounds) => sounds.iter().any(|s| crate::sound::is_new_sound(s, seen, me)),
        None => {
            if BADGE_REQUESTED.with(|r| r.borrow_mut().insert(g)) {
                app.backend().request_soundboard_sounds(vec![g]);
            }
            false
        }
    }
}

pub fn ensure_loaded<H: PickersHost + phoenix_host::AppHost>(app: &H, cx: &mut Context<H>) {
    let vg = app.sb_voice_guild();
    let (need_defaults, need_guilds, need_top) = {
        let st = &mut cx.global_mut::<Pickers>().soundboard;
        let nd = st.defaults.is_none() && !st.loading;
        if nd {
            st.loading = true;
        }
        let ng = !st.requested_guilds;
        st.requested_guilds = true;
        let nt = vg.filter(|g| st.top_requested.insert(*g));
        (nd, ng, nt)
    };
    if need_defaults {
        let fut = app.backend().soundboard_default_sounds();
        cx.spawn(async move |this, cx| {
            let res = fut.await.unwrap_or_default();
            let _ = this.update(cx, |app: &mut H, cx| {
                let st = &mut cx.global_mut::<Pickers>().soundboard;
                st.defaults = Some(res);
                st.loading = false;
                refresh(app, cx);
                cx.notify();
            });
        })
        .detach();
    }
    if need_guilds {
        let guild_ids: Vec<Id> = app.guilds().iter().map(|g| g.id).collect();
        if !guild_ids.is_empty() {
            app.backend().request_soundboard_sounds(guild_ids);
        }
    }
    if let Some(g) = need_top {
        let fut = app.backend().top_soundboard_sounds(g);
        cx.spawn(async move |this, cx| {
            let res = fut.await.unwrap_or_default();
            let _ = this.update(cx, |app: &mut H, cx| {
                cx.global_mut::<Pickers>().soundboard.top.insert(g, res);
                refresh(app, cx);
                cx.notify();
            });
        })
        .detach();
    }
}
