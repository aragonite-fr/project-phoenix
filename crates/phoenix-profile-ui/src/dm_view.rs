use std::cell::Cell;

use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, img, prelude::*, svg};

use phoenix_backend::backend::Backend as _;
use phoenix_backend::state::Slices;
use phoenix_backend::types::home::{RelAction, RelationshipKind};
use phoenix_backend::types::presence::{Activity, ActivityKind};
use phoenix_i18n::t;
use phoenix_model::{Id, Presence, User};
use phoenix_theme::{Palette, c, generated::idx, icons, profile_theme, tok, z};
use phoenix_ui_kit::{hover, tooltip::tip};
use phoenix_voice_ui::voice_row::VoiceRowHost;

use crate::dm_panel::*;
use crate::header::{HeaderHost, avatar_block, banner_gated, ensure_avatar_colour, info, mutuals_row, name_block_clickable};
use crate::parts::{Info, activity_header, mana_button, mana_button_icon, section_title, theme_backdrop};
use crate::toolbar::{self, ToolbarHost};
use crate::voice::{self, VoiceCardHost};
use crate::{board, fx, games, note, widgets};

pub trait DmProfileHost: DmPanelHost + HeaderHost + ToolbarHost + VoiceCardHost + VoiceRowHost + Slices {
    fn ensure_profile(&self, user: Id, cx: &mut Context<Self>);
    fn profile_load_failed(&self, user: Id) -> bool;
    fn relationship_kind(&self, user: Id) -> Option<RelationshipKind>;
    fn is_blocked(&self, user: Id) -> bool;
    fn user_ignored(&self, user: Id) -> bool;
    fn game_requests_from(&self, user: Id) -> Vec<Id>;
    fn answer_game_request(&mut self, user: Id, app: Id, accept: bool, cx: &mut Context<Self>);
    fn panel_fx_clock(&self) -> &fx::PlaybackClock;
    fn dm_banner_buttons(&self, user: Id, cx: &mut Context<Self>) -> Div;
    fn open_activity_link(&mut self, label: SharedString, url: String, window: &mut gpui::Window, cx: &mut Context<Self>);
    fn popular_commands(&self, user: Id, cx: &mut Context<Self>) -> Vec<(SharedString, SharedString, SharedString)>;
    fn pick_popular_command(&mut self, id: SharedString, window: &mut gpui::Window, cx: &mut Context<Self>);
    fn open_wishlist_item(&mut self, owner: Id, sku: SharedString, cx: &mut Context<Self>);
}

const HIDDEN_PREVIEW: &str = "https://discord.com/assets/5682f76b7c3741bd.svg";

thread_local! {
    static REVEALED: Cell<Option<Id>> = const { Cell::new(None) };
    static PANEL_SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
}
fn bio_lines(bio: &str) -> gpui::Div {
    crate::bio::bio(bio, true, c(tok(idx::TEXT_STRONG)))
}

fn bio_overflows(bio: &str, cx: &gpui::App) -> bool {
    let ts = cx.text_system();
    let id = ts.resolve_font(&phoenix_text::richtext::ui_font());
    let size = gpui::px(14.);
    let width = |s: &str| s.chars().map(|ch| ts.advance(id, size, ch).map(|a| f32::from(a.width)).unwrap_or(0.)).sum::<f32>();
    wrapped_lines(bio, 268., width) > 3
}

pub fn render<H: DmProfileHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    if !phoenix_shell_ui::title_bar::dm_profile_fits(phoenix_ui_kit::viewport::viewport_w_css()) {
        return None;
    }
    let uid = peer(app)?;
    if !app.view().show_members && !app.user(uid).is_some_and(User::is_system) {
        return None;
    }
    app.ensure_profile(uid, cx);
    ensure_avatar_colour(app, uid, cx);
    let theme = app.profile(uid).and_then(|p| p.theme);
    Some(profile_theme::scoped_app_scheme(theme, || panel(app, uid, cx)))
}


fn steam_button(uid: Id, n: usize, url: SharedString) -> gpui::Stateful<Div> {
    mana_button_icon(("profile-activity-steam", uid.0.wrapping_mul(16).wrapping_add(n as u64)), t!("activity.get_on_steam"), Some("steam"), false, false)
        .w_full()
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            cx.open_url(&url);
        })
}

pub fn activity_card<H: DmProfileHost>(app: &H, a: &Activity, n: usize, bot: bool, uid: Id, sidebar: bool, cx: &mut Context<H>) -> Option<AnyElement> {
    let e = cx.entity();
    let title = activity_header(a)?;
    let app_id = a.application_id.as_ref().and_then(|s| s.parse::<u64>().ok());
    if let Some(id) = app_id {
        phoenix_voice_ui::activity_view::ensure(app, id, cx);
    }
    let app_info = app_id.map(phoenix_voice_ui::activity_view::info).unwrap_or_default();
    let (header_px, header_fg) = if sidebar { (14., idx::TEXT_STRONG) } else { (12., idx::TEXT_DEFAULT) };
    let spotify = a.is_spotify();
    let heading = if spotify || a.kind == ActivityKind::Streaming { a.details.clone().or_else(|| Some(a.name.clone())) } else { Some(a.name.clone()) };
    let mut lines: Vec<SharedString> = Vec::new();
    let mut party = None;
    if spotify {
        lines.extend(a.state.as_ref().map(|s| SharedString::from(s.split("; ").collect::<Vec<_>>().join(", "))));
    } else {
        lines.extend(a.details.clone().filter(|_| a.kind != ActivityKind::Streaming));
        party = party_text(a);
        if party.is_none() {
            lines.extend(a.state.clone());
        }
    }
    let key = uid.0.wrapping_mul(16).wrapping_add(n as u64);
    let others = !bot && uid != app.me().id;
    let state_row = party.map(|p| {
        let line = |t: SharedString| div().text_size(z(12.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_DEFAULT))).whitespace_nowrap().child(t);
        div().flex().gap(z(4.)).min_w_0().overflow_hidden().children(a.state.clone().map(|st| line(st).min_w_0().text_ellipsis())).child(line(p).flex_none())
    });
    let progress_bar = progress(a, chrono::Utc::now().timestamp_millis()).map(|(elapsed, duration, frac)| {
        phoenix_ui_kit::ticker::keep_ticking(cx);
        let label = |secs: i64| div().text_size(z(12.)).line_height(z(16.)).font_family(phoenix_text::fonts::mono_family()).text_color(c(tok(idx::TEXT_DEFAULT))).flex_none().child(timer_text(secs));
        div()
            .flex()
            .items_center()
            .gap(z(8.))
            .w_full()
            .child(label(elapsed))
            .child(
                div()
                    .flex_1()
                    .h(z(2.))
                    .rounded(z(2.))
                    .bg(c(tok(idx::BACKGROUND_MOD_NORMAL)))
                    .child(div().h_full().rounded(z(2.)).min_w(z(4.)).w(gpui::relative(frac)).bg(c(tok(idx::INTERACTIVE_TEXT_ACTIVE)))),
            )
            .child(label(duration))
    });
    let mut buttons: Vec<gpui::Stateful<Div>> = Vec::new();
    if others {
        if spotify {
            if let Some(url) = spotify_track_url(a).filter(|_| spotify_can_play(a)) {
                buttons.push(mana_button(("profile-activity-spotify", key), t!("activity.play_on_spotify"), false, false).w_full().on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    cx.open_url(&url);
                }));
            }
        } else if !a.buttons.is_empty() {
            for (bi, label) in a.buttons.iter().enumerate() {
                let path = button_metadata_path(uid, a);
                let e = cx.entity();
                let shown = label.clone();
                buttons.push(mana_button(("profile-activity-button", key.wrapping_mul(4).wrapping_add(bi as u64)), label.clone(), false, false).w_full().on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    let Some(path) = path.clone() else { return };
                    let shown = shown.clone();
                    let e = e.clone();
                    let req = e.read(cx).backend().directory_get(path);
                    let handle = window.window_handle();
                    cx.spawn(async move |cx| {
                        let Ok(meta) = req.await else { return };
                        let Some(url) = button_url(&meta, bi) else { return };
                        let _ = handle.update(cx, |_, window, cx| e.update(cx, |a, cx| a.open_activity_link(shown, url, window, cx)));
                    })
                    .detach();
                }));
            }
        } else if let Some(url) = watch_url(a) {
            buttons.push(mana_button(("profile-activity-watch", key), t!("call.watch_short"), false, false).w_full().on_click(move |_, _, cx| {
                cx.stop_propagation();
                cx.open_url(&url);
            }));
        }
    }
    let timer = a.start.filter(|_| !bot && !spotify && a.kind != ActivityKind::Streaming).map(|start| {
        phoenix_ui_kit::ticker::keep_ticking(cx);
        let secs = (chrono::Utc::now().timestamp_millis() - start) / 1000;
        let green = c(tok(idx::TEXT_FEEDBACK_POSITIVE));
        div()
            .flex()
            .items_center()
            .gap(z(4.))
            .flex_none()
            .max_w_full()
            .overflow_hidden()
            .child(svg().path(icons::path(timer_icon(a))).size(z(12.)).flex_none().text_color(green))
            .child(
                div()
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .font_features(gpui::FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
                    .text_color(green)
                    .whitespace_nowrap()
                    .child(timer_text(secs)),
            )
    });
    let art: Option<AnyElement> = (!bot).then(|| match a.image.as_ref().or(app_info.art.as_ref()) {
        Some(u) => img(u.clone()).size(z(60.)).rounded(z(8.)).flex_none().into_any_element(),
        None => div().size(z(60.)).rounded(z(8.)).flex_none().bg(c(tok(idx::BACKGROUND_MOD_NORMAL))).into_any_element(),
    });
    let spoken: SharedString = match &heading {
        Some(h) => format!("{title}, {h}").into(),
        None => title.clone(),
    };
    let text_default = c(tok(idx::TEXT_DEFAULT));
    let details = div()
        .self_center()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(z(4.))
        .child(
            div()
                .flex()
                .flex_col()
                .when_some(heading, |d, h| {
                    d.child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::SEMIBOLD).text_color(text_default).text_ellipsis().whitespace_nowrap().child(h))
                })
                .children(lines.into_iter().map(|l| div().text_size(z(12.)).line_height(z(16.)).text_color(text_default).text_ellipsis().whitespace_nowrap().child(l)))
                .children(state_row),
        )
        .children(timer.map(|t| div().flex().flex_wrap().items_center().gap_x(z(8.)).child(t)))
        .children(progress_bar);
    let card = phoenix_ui_kit::a11y::named(overlay_card(("dm-panel-activity", key)), gpui::Role::Button, || spoken)
        .gap(z(8.))
        .p(z(8.))
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::USER_PROFILE_OVERLAY_BACKGROUND_HOVER))))
        .on_click(move |_, _, cx| e.update(cx, |a, cx| a.open_profile_modal_at(uid, ACTIVITY_TAB, cx)))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(z(4.))
                .overflow_hidden()
                .text_size(z(header_px))
                .line_height(z(header_px + 4.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(header_fg)))
                .child(div().min_w_0().text_ellipsis().whitespace_nowrap().child(title))
                .child(
                    phoenix_ui_kit::a11y::named(div().id(("profile-activity-more", key)), gpui::Role::Button, || t!("profile.more"))
                        .flex()
                        .flex_none()
                        .mr(z(4.))
                        .cursor_pointer()
                        .tooltip(tip(t!("profile.more")))
                        .on_click(move |ev: &gpui::ClickEvent, window, cx| {
                            cx.stop_propagation();
                            phoenix_voice_ui::voice_row::open_activity_menu(ev.position(), uid, window);
                        })
                        .child(svg().path(icons::path("more-horizontal")).size(z(16.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))),
                ),
        )
        .child(div().flex().gap(z(8.)).children(art).child(details))
        .when(!buttons.is_empty(), |d| d.child(div().flex().flex_col().gap(z(8.)).children(buttons)))
        .children(app_info.steam.filter(|_| others).map(|url| steam_button(uid, n, url)));
    Some(card.into_any_element())
}

fn activity_cards<H: DmProfileHost>(app: &H, i: &Info, uid: Id, cx: &mut Context<H>) -> Option<Div> {
    if matches!(i.presence, Presence::Offline) {
        return None;
    }
    let bot = i.user.as_deref().is_some_and(|u| u.bot);
    let e = cx.entity();
    let mut cards: Vec<AnyElement> = Vec::new();
    let stream = phoenix_voice_ui::voice_row::stream_card_with_header(app, uid, e.clone(), true, cx);
    let streaming = stream.is_some();
    cards.extend(stream);
    let live = live_activities(i.acts);
    let voice_activity = live.iter().any(|a| a.is_embedded());
    for (n, a) in live.into_iter().enumerate() {
        cards.extend(activity_card(app, a, n, bot, uid, true, cx));
    }
    if !streaming && !voice_activity {
        let themed = profile_theme::active_scheme().is_some();
        cards.extend(voice::card(app, uid, voice::Colors::sidebar(themed), e.clone()));
    }
    stack(cards, uid, e)
}

fn commands_card<H: DmProfileHost>(app: &H, i: &Info, uid: Id, cx: &mut Context<H>) -> Option<AnyElement> {
    if !i.user.as_deref().is_some_and(|u| u.bot) {
        return None;
    }
    let list = app.popular_commands(uid, cx);
    if list.is_empty() {
        return None;
    }
    let e = cx.entity();
    let rows = list.into_iter().enumerate().map(|(n, (id, name, desc))| {
        let e = e.clone();
        phoenix_ui_kit::a11y::named(div().id(("dm-panel-command", uid.0.wrapping_mul(64).wrapping_add(n as u64))), gpui::Role::Button, || format!("/{name}").into())
            .flex()
            .flex_col()
            .px(z(8.))
            .py(z(4.))
            .rounded(z(8.))
            .cursor_pointer()
            .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
            .on_click(move |_, window, cx| e.update(cx, |a, cx| a.pick_popular_command(id.clone(), window, cx)))
            .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).text_ellipsis().whitespace_nowrap().child(SharedString::from(format!("/{name}"))))
            .when(!desc.is_empty(), |d| d.child(div().text_size(z(12.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_MUTED))).text_ellipsis().whitespace_nowrap().child(desc)))
    });
    Some(div().flex().flex_col().gap(z(8.)).child(section_title(t!("launcher.commands")).mb(z(0.))).child(div().flex().flex_col().children(rows)).into_any_element())
}

fn wishlist_card<H: DmProfileHost>(app: &H, i: &Info, uid: Id, cx: &mut Context<H>) -> Option<AnyElement> {
    if i.user.as_deref().is_some_and(|u| u.bot) {
        return None;
    }
    let board = board::get(app, uid, cx);
    if board.wishlist.is_empty() {
        return None;
    }
    let fresh = if uid == app.me().id { 0 } else { board.new_wishlist_items() };
    let e = cx.entity();
    let open = move |_: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut gpui::App| e.update(cx, |a, cx| a.open_profile_modal_at(uid, crate::card::TAB_WISHLIST, cx));
    let badge = (fresh > 0).then(|| {
        let label = if fresh == 1 { t!("wishlist.new_one", n = fresh) } else { t!("wishlist.new_other", n = fresh) };
        div()
            .px(z(6.))
            .rounded(z(8.))
            .bg(c(tok(idx::BADGE_PRIMARY_BACKGROUND)))
            .text_size(z(12.))
            .line_height(z(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c(tok(idx::WHITE)))
            .child(label)
    });
    let view_all = (board.wishlist.len() > 3 || fresh > 0).then(|| {
        phoenix_ui_kit::a11y::named(div().id(("dm-panel-wishlist-all", uid.0)), gpui::Role::Button, || t!("wishlist.view_all"))
            .px(z(8.))
            .h(z(24.))
            .flex()
            .items_center()
            .rounded(z(8.))
            .cursor_pointer()
            .bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT)))
            .hover(|s| s.bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_HOVER))))
            .text_size(z(12.))
            .line_height(z(16.))
            .text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT)))
            .on_click(open)
            .child(t!("wishlist.view_all"))
    });
    let tiles = board.wishlist.iter().take(3).enumerate().map(|(n, it)| {
        let e = cx.entity();
        let sku = it.sku.clone();
        phoenix_ui_kit::a11y::named(div().id(("dm-panel-wishlist-item", uid.0.wrapping_mul(4).wrapping_add(n as u64))), gpui::Role::Button, || it.name.clone())
            .size(z(78.))
            .flex_none()
            .rounded(z(8.))
            .overflow_hidden()
            .cursor_pointer()
            .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
            .on_click(move |_, _, cx| e.update(cx, |a, cx| a.open_wishlist_item(uid, sku.clone(), cx)))
            .tooltip(tip(it.name.clone()))
            .children(it.image.clone().map(|u| img(u).size_full().object_fit(gpui::ObjectFit::Contain)))
    });
    Some(
        overlay_card(("dm-panel-wishlist", uid.0))
            .p(z(12.))
            .gap(z(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(z(8.))
                    .child(div().flex().items_center().gap(z(8.)).child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_DEFAULT))).child(t!("pe.tab.wishlist"))).children(badge))
                    .children(view_all),
            )
            .child(div().flex().gap(z(8.)).children(tiles))
            .into_any_element(),
    )
}

fn widget_card<H: DmProfileHost>(app: &H, uid: Id, themed: bool, cx: &mut Context<H>) -> Option<AnyElement> {
    let board = board::get(app, uid, cx);
    if let Some(w) = board.widgets.first() {
        let col = widgets::WidgetColors {
            strong: c(tok(idx::TEXT_STRONG)),
            muted: c(tok(idx::TEXT_MUTED)),
            card: c(tok(idx::USER_PROFILE_OVERLAY_BACKGROUND)),
            more: false,
        };
        return Some(widgets::render_compact(w, &col).into_any_element());
    }
    let e = cx.entity();
    games::breadcrumb(&board.games, themed)
        .map(|b| phoenix_ui_kit::a11y::named(b, gpui::Role::Button, || t!("board.game_collection")).on_click(move |_, _, cx| e.update(cx, |a, cx| a.open_profile_modal(uid, cx))).into_any_element())
}

fn load_failed_notice<H: DmProfileHost>(app: &H, uid: Id) -> Option<Div> {
    let failed = app.profile_load_failed(uid);
    let related = app.relationship_kind(uid).is_some_and(|r| matches!(r, RelationshipKind::Friend | RelationshipKind::Incoming));
    if !failed || related {
        return None;
    }
    Some(
        div()
            .flex()
            .items_start()
            .gap(z(8.))
            .p(z(12.))
            .rounded(z(8.))
            .bg(c(tok(idx::BACKGROUND_FEEDBACK_MOD_WARNING)))
            .border_1()
            .border_color(c(tok(idx::INLINENOTICE_BORDER_WARNING)))
            .child(div().h(z(18.)).flex().flex_none().items_center().child(svg().path(icons::path("warning")).size(z(16.)).text_color(c(tok(idx::ICON_FEEDBACK_WARNING)))))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(z(14.))
                    .line_height(z(18.))
                    .text_color(c(tok(idx::TEXT_DEFAULT)))
                    .child(t!("dm_panel.load_failed")),
            ),
    )
}

fn incoming_request_card<H: DmProfileHost>(app: &H, uid: Id, i: &Info, cx: &mut Context<H>) -> Option<gpui::Stateful<Div>> {
    if app.relationship_kind(uid) != Some(RelationshipKind::Incoming) {
        return None;
    }
    let body = t!("dm_panel.incoming_request", name = i.display.clone());
    let bold = phoenix_modals_ui::channel_perms::bold_range(&body, &i.display);
    let text = gpui::StyledText::new(body).with_highlights(bold.map(|r| (r, gpui::HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() })));
    let act = |action: RelAction| {
        cx.listener(move |a: &mut H, _: &gpui::ClickEvent, _, cx| {
            cx.stop_propagation();
            match &action {
                RelAction::Accept => a.accept_friend_request(uid, cx),
                _ => a.relationship_action(uid, action.clone(), cx),
            }
        })
    };
    let primary = mana_button(("dm-panel-accept", uid.0), t!("friends.accept"), true, false).line_height(z(18.)).on_click(act(RelAction::Accept));
    let secondary = mana_button(("dm-panel-ignore-request", uid.0), t!("friends.ignore"), false, false).line_height(z(18.)).on_click(act(RelAction::Remove));
    Some(
        overlay_card(("dm-panel-incoming", uid.0))
            .gap(z(8.))
            .px(z(12.))
            .py(z(10.))
            .child(div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(text))
            .child(div().flex().items_center().gap(z(8.)).child(primary).child(secondary)),
    )
}


thread_local! {
    static GAME_APPS: std::cell::RefCell<std::collections::HashMap<u64, Option<games::Game>>> = Default::default();
}

fn game_app<H: DmProfileHost>(app: &H, id: u64, cx: &mut Context<H>) -> Option<games::Game> {
    if id == 0 {
        return None;
    }
    if let Some(g) = GAME_APPS.with(|m| m.borrow().get(&id).cloned()) {
        return g;
    }
    GAME_APPS.with(|m| m.borrow_mut().insert(id, None));
    let fut = app.backend().games(vec![id]);
    cx.spawn(async move |this, cx| {
        let game = fut.await.ok().and_then(|v| v.into_iter().find(|g| g.id == id));
        if game.is_some() {
            GAME_APPS.with(|m| m.borrow_mut().insert(id, game));
            let _ = this.update(cx, |_, cx| cx.notify());
        }
    })
    .detach();
    None
}

fn game_request_cards<H: DmProfileHost>(app: &H, uid: Id, i: &Info, cx: &mut Context<H>) -> Vec<gpui::Stateful<Div>> {
    let apps: Vec<Id> = app.game_requests_from(uid);
    let mut out = Vec::new();
    for a in apps {
        let Some(game) = game_app(app, a.0, cx) else { continue };
        let (body, bold) = game_request_text(&i.display, &game.name);
        let icon_at = body.find(game.name.as_ref()).unwrap_or(usize::MAX);
        let mut text = div().flex().flex_wrap().items_end().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT)));
        for (start, word, strong, spaced) in sentence_words(&body, &bold) {
            if start == icon_at
                && let Some(u) = game.icon.clone()
            {
                text = text.child(img(u).size(z(16.)).mb(z(1.)).mr(z(4.)).rounded(z(4.)).flex_none());
            }
            text = text.child(div().when(spaced, |d| d.mr(z(4.))).when(strong, |d| d.font_weight(FontWeight::BOLD)).child(word));
        }
        let write = |accept: bool| {
            let (uid, a) = (uid, a);
            cx.listener(move |p: &mut H, _: &gpui::ClickEvent, _, cx| {
                cx.stop_propagation();
                p.answer_game_request(uid, a, accept, cx);
            })
        };
        let key = (uid.0 << 8) ^ a.0;
        let primary = mana_button(("dm-panel-game-accept", key), t!("friends.accept"), true, false).line_height(z(18.)).on_click(write(true));
        let secondary = mana_button(("dm-panel-game-ignore", key), t!("friends.ignore"), false, false).line_height(z(18.)).on_click(write(false));
        out.push(
            overlay_card(("dm-panel-game-request", key))
                .gap(z(8.))
                .px(z(12.))
                .py(z(10.))
                .child(text)
                .child(div().flex().items_center().gap(z(8.)).child(primary).child(secondary)),
        );
    }
    out
}

fn private_notice(i: &Info, uid: Id) -> Option<gpui::Stateful<Div>> {
    if !i.prof.is_some_and(|p| p.private) {
        return None;
    }
    Some(
        overlay_card(("dm-panel-private", uid.0))
            .p(z(12.))
            .child(div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(t!("dm_panel.private", name = i.display.clone()))),
    )
}

fn provisional_notice<H: DmProfileHost>(app: &H, i: &Info, uid: Id, cx: &mut Context<H>) -> Option<gpui::Stateful<Div>> {
    if !i.user.as_deref().is_some_and(|u| u.is_provisional()) {
        return None;
    }
    let strong = c(tok(idx::TEXT_STRONG));
    let game = app.game_requests_from(uid).first().and_then(|a| game_app(app, a.0, cx));
    let body = match &game {
        Some(g) => t!("dm_panel.provisional_body_app", app = g.name.clone()),
        None => t!("dm_panel.provisional_body"),
    };
    let more = t!("dm_panel.provisional_learn_more");
    let link = body.len()..body.len() + more.len();
    let mut highlights = vec![(link.clone(), gpui::HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() })];
    if let Some(r) = game.as_ref().and_then(|g| phoenix_modals_ui::channel_perms::bold_range(&body, &g.name)) {
        highlights.insert(0, (r, gpui::HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() }));
    }
    let text = SharedString::from(format!("{body}{more}"));
    Some(
        overlay_card(("dm-panel-provisional", uid.0))
            .gap(z(12.))
            .p(z(8.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(z(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(z(4.))
                            .text_color(strong)
                            .child(div().text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::SEMIBOLD).child(t!("dm_panel.provisional_title")))
                            .child(svg().path(icons::path("settings/circle-error")).size(z(12.)).flex_none().text_color(strong)),
                    )
                    .child(
                        div()
                            .text_size(z(12.))
                            .line_height(z(16.))
                            .text_color(c(tok(idx::TEXT_DEFAULT)))
                            .child(
                                gpui::InteractiveText::new(("dm-panel-provisional-text", uid.0), gpui::StyledText::new(text).with_highlights(highlights))
                                    .on_click(vec![link], |_, _, cx| cx.open_url(&provisional_article_url())),
                            ),
                    ),
            ),
    )
}

fn blocked_notice<H: DmProfileHost>(app: &H, uid: Id, blocked: bool, ignored: bool, cx: &mut Context<H>) -> Option<gpui::Stateful<Div>> {
    let incoming = app.relationship_kind(uid) == Some(RelationshipKind::Incoming);
    let shown = blocked || (ignored && !incoming);
    if !shown {
        return None;
    }
    let text = |t: SharedString| div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_DEFAULT))).child(t);
    let e = cx.entity();
    Some(
        overlay_card(("dm-panel-hidden-notice", uid.0))
            .flex_row()
            .items_center()
            .gap(z(8.))
            .p(z(16.))
            .when(blocked, |d| d.child(text(t!("dm_panel.you_blocked"))))
            .when(ignored, |d| {
                d.child(text(t!("dm_panel.you_ignored"))).child(text("\u{2022}".into())).child(
                    phoenix_ui_kit::a11y::named(div().id(("dm-panel-unignore", uid.0)), gpui::Role::Button, || t!("menu.unignore"))
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(tok(idx::TEXT_LINK)))
                        .cursor_pointer()
                        .hover(|s| s.underline())
                        .on_click(move |_, _, cx| e.update(cx, |a, cx| a.toggle_ignore(uid, cx)))
                        .child(t!("menu.unignore")),
                )
            }),
    )
}

fn hidden_panel<H: DmProfileHost>(app: &H, uid: Id, i: &Info, blocked: bool, cx: &mut Context<H>) -> Div {
    let channel = app.sel().channel;
    let e = cx.entity();
    let body = t!(if blocked { "dm_panel.hidden_blocked" } else { "dm_panel.hidden_ignored" }, name = i.display.clone());
    let bold = phoenix_modals_ui::channel_perms::bold_range(&body, &i.display);
    let badge = div()
        .absolute()
        .bottom(z(-8.))
        .right(z(-8.))
        .p(z(4.))
        .rounded_full()
        .overflow_hidden()
        .bg(c(tok(idx::BACKGROUND_MOD_NORMAL)))
        .flex()
        .items_center()
        .justify_center()
        .child(svg().path(icons::path(if blocked { "deny" } else { "eye-slash" })).size(z(24.)).text_color(c(tok(idx::INTERACTIVE_ICON_DEFAULT))));
    let reveal = mana_button(("dm-panel-reveal", uid.0), t!("dm_panel.reveal"), true, false).line_height(z(18.)).on_click(move |_, _, cx| {
        REVEALED.with(|r| r.set(channel));
        e.update(cx, |_, cx| cx.notify());
    });
    let e2 = cx.entity();
    let dismiss = (!blocked).then(|| {
        phoenix_ui_kit::a11y::named(div().id(("dm-panel-hide-again", uid.0)), gpui::Role::Button, || t!("dm_panel.dont_show_again"))
            .text_size(z(14.))
            .line_height(z(18.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(c(tok(idx::TEXT_BRAND)))
            .cursor_pointer()
            .hover(|s| s.underline())
            .on_click(move |_, _, cx| {
                REVEALED.with(|r| r.set(channel));
                e2.update(cx, |_, cx| cx.notify());
            })
            .child(t!("dm_panel.dont_show_again"))
    });
    div()
        .relative()
        .size_full()
        .child(img(HIDDEN_PREVIEW).size_full().object_fit(gpui::ObjectFit::Contain).opacity(0.3))
        .child(
            div().absolute().inset_0().flex().items_center().justify_center().child(
                div()
                    .w(gpui::relative(0.8))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(z(16.))
                    .text_center()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(z(8.))
                            .child(div().relative().child(phoenix_ui_kit::avatar::avatar(i.user.as_deref(), 56.)).child(badge))
                            .child(div().text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).child(t!("dm_panel.hidden_title")))
                            .child(
                                div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_DEFAULT))).child(
                                    gpui::StyledText::new(body.clone())
                                        .with_highlights(bold.map(|r| (r, gpui::HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() }))),
                                ),
                            ),
                    )
                    .child(div().flex().flex_col().items_center().gap(z(8.)).child(reveal).children(dismiss)),
            ),
        )
}

fn panel<H: DmProfileHost>(app: &H, uid: Id, cx: &mut Context<H>) -> AnyElement {
    let i = info(app, uid, None);
    let theme = i.prof.and_then(|p| p.theme);
    let bot = i.user.as_deref().is_some_and(|u| u.bot);
    let card_bg = tok(idx::CHAT_BACKGROUND_DEFAULT);
    let ring_bg = theme.map(|t| profile_theme::composite(t, t.0)).unwrap_or(card_bg);
    let blocked = app.is_blocked(uid);
    let ignored = !blocked && app.user_ignored(uid);
    let revealed = REVEALED.with(|r| r.get()).is_some_and(|ch| Some(ch) == app.sel().channel);
    if !revealed {
        REVEALED.with(|r| r.set(None));
    }
    let hidden = hides_profile(blocked, ignored, revealed);
    let (effect, frame) = if hidden {
        (None, None)
    } else {
        let (fx_sku, frame_sku) = i.prof.map(|p| (p.effect_sku, p.frame_sku)).unwrap_or_default();
        (
            fx_sku.and_then(|s| fx::product(app, s, cx)).and_then(|c| fx::effect(app.panel_fx_clock(), &c, 300., cx)),
            frame_sku.and_then(|s| fx::product(app, s, cx)).and_then(|c| c.frame),
        )
    };
    let e = cx.entity();
    let panel_hover = hover::key(("dm-profile-panel", uid.0));
    let content: Vec<AnyElement> = if hidden {
        vec![hidden_panel(app, uid, &i, blocked, cx).into_any_element()]
    } else {
        let bio = i.prof.map(|p| p.bio.clone()).filter(|b| !b.is_empty());
        let created = i.prof.map(|p| p.created);
        let (avatar_x, avatar_y) = if theme.is_some() { (8., 49.) } else { (10., 51.) };
        let header = div()
            .relative()
            .h(z(144.))
            .mb(z(8.))
            .child(banner_gated::<H>(&i, 105., 6., !hover::hovered(panel_hover)))
            .child(div().absolute().left(z(avatar_x)).top(z(avatar_y)).child(avatar_block::<H>(&i, 80., 6., ring_bg)))
            .children(
                toolbar::status(app, uid, None, toolbar::Layout::Sidebar, theme.is_some(), i.custom.clone(), cx)
                    .map(|s| div().absolute().left(z(109.)).top(z(98.)).child(s)),
            );
        let hide_notes = app.streamer_hides_info();
        let mut body = div()
            .group(note::CARD_GROUP)
            .mx(z(16.))
            .flex()
            .flex_col()
            .gap(z(20.))
            .children(load_failed_notice(app, uid))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(z(8.))
                    .child(name_block_clickable::<H>(
                        &i, false,
                        (!hide_notes).then(|| note::note_button(uid, i.prof.map(|p| p.note.clone()), cx)),
                        false, Some(e.clone()),
                    ))
                    .children(
                        if note::shown(note::Surface::Sidebar, uid == app.me().id, note::editing(uid).is_some(), hide_notes) {
                            note::note_section(i.prof.map(|p| p.note.clone()), uid, cx)
                        } else {
                            None
                        },
                    )
                    .children(i.prof.and_then(|p| mutuals_row(p, uid, app, &cx.entity()))),
            )
            .children(incoming_request_card(app, uid, &i, cx))
            .children(game_request_cards(app, uid, &i, cx))
            .children(blocked_notice(app, uid, blocked, ignored, cx))
            .children(private_notice(&i, uid))
            .children(provisional_notice(app, &i, uid, cx));
        if let Some(b) = bio {
            let e2 = e.clone();
            let more = bio_overflows(&b, cx);
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .child(bio_lines(&b))
                    .when(more, |d| d.child(
                        phoenix_ui_kit::a11y::named(div().id("dm-panel-full-bio"), gpui::Role::Button, || t!("profile.view_full_bio"))
                            .mt(z(8.))
                            .text_size(z(12.))
                            .line_height(z(16.))
                            .text_color(c(tok(idx::TEXT_STRONG)))
                            .cursor_pointer()
                            .hover(|s| s.underline())
                            .on_click(move |_, _, cx| e2.update(cx, |a, cx| a.open_profile_modal(uid, cx)))
                            .child(t!("profile.view_full_bio")),
                    )),
            );
        }
        if let Some(t) = created {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(z(8.))
                    .child(section_title(if bot { t!("profile.created_on") } else { t!("profile.member_since") }).mb(z(0.)))
                    .child(div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(H::format_date(t))),
            );
        }
        let cards: Vec<AnyElement> = widget_card(app, uid, theme.is_some(), cx)
            .into_iter()
            .chain(activity_cards(app, &i, uid, cx).map(IntoElement::into_any_element))
            .chain(commands_card(app, &i, uid, cx))
            .chain(wishlist_card(app, &i, uid, cx))
            .collect();
        if !cards.is_empty() {
            body = body.child(div().flex().flex_col().gap(z(8.)).children(cards));
        }
        let e3 = e.clone();
        let system = i.user.as_deref().is_some_and(User::is_system);
        let footer = div().flex_none().when(!system, |d| d.p(z(16.))).when(!system, |d| d.child(
            phoenix_ui_kit::a11y::named(div().id("dm-panel-view-full"), gpui::Role::Button, || t!("profile.view_full"))
                .w_full()
                .h(z(39.))
                .rounded(z(8.))
                .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                .border_1()
                .border_color(c(Palette::DIVIDER))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(c(Palette::BG_MOD_SELECTED)))
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(Palette::TEXT_HEADER))
                .on_click(move |_, _, cx| e3.update(cx, |a, cx| a.open_profile_modal(uid, cx)))
                .child(t!("profile.view_full")),
        ));
        vec![
            div().id("dm-panel-scroll").flex_1().min_h_0().overflow_y_scroll().track_scroll(&PANEL_SCROLL.with(|h| h.clone())).child(header).child(body).into_any_element(),
            footer.into_any_element(),
        ]
    };
    let card = hover::track(div().id(("dm-profile-panel", uid.0)), panel_hover)
        .relative()
        .size_full()
        .p(z(2.))
        .rounded(z(8.))
        .overflow_hidden()
        .when(frame.is_none(), |d| d.shadow(phoenix_ui_kit::shadow::shadow_border()))
        .when(theme.is_none(), |d| d.bg(c(card_bg)))
        .when_some(theme, |d, t| d.children(theme_backdrop(t, 72.)))
        .child(
            div()
                .relative()
                .size_full()
                .rounded(z(6.))
                .overflow_hidden()
                .when_some(theme, |d, t| d.bg(profile_theme::overlay(t)))
                .flex()
                .flex_col()
                .children(content)
                .children(effect)
                .children((!hidden).then(|| {
                    let dy = PANEL_SCROLL.with(|h| h.offset().y);
                    div().absolute().top(dy).left_0().right_0().child(app.dm_banner_buttons(uid, cx))
                }))
                .children(if hidden { None } else { toolbar::scrim(uid, toolbar::Layout::Sidebar) })
                .children(if hidden { None } else { toolbar::toast(uid, 105.) }),
        );
    let card = match frame {
        None => card.into_any_element(),
        Some(f) => div()
            .relative()
            .flex_1()
            .min_h_0()
            .mt(z(f.overflow_top * 304. / f.inner_width))
            .mb(z(f.overflow_bottom * 304. / f.inner_width))
            .children(fx::frame(&f, 304., false, cx))
            .child(card)
            .children(fx::frame(&f, 304., true, cx))
            .into_any_element(),
    };
    div().w(z(320.)).flex_none().h_full().p(z(8.)).flex().flex_col().bg(c(Palette::BG_PRIMARY)).child(card).into_any_element()
}
