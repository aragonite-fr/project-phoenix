use gpui::{AnyElement, Context, Div, Entity, IntoElement, ParentElement, Pixels, Point, SharedString, Stateful, Styled, Window, div, prelude::*};

use phoenix_backend::backend::Backend as _;
use phoenix_backend::types::home::RelationshipKind;
use phoenix_backend::types::presence::{Activity, Profile};
use phoenix_backend::types::profile_activity::RecentGame;
use phoenix_i18n::t;
use phoenix_model::{Id, Presence, User};
use phoenix_theme::{c, generated::idx, profile_theme, tok, z};
use phoenix_ui_kit::{controls, scrollbar, tag::Tag as _, tooltip::tip};

use crate::card::{self, TAB_BOARD, TAB_FRIENDS, TAB_SERVERS, TAB_WISHLIST};
use crate::header::{HeaderHost, avatar_block, banner, bio_block, ensure_avatar_colour, info, mod_view_allowed, mutual_guilds_in_rail_order, mutuals_row, name_block_clickable};
use crate::parts::{Info, ModalActions, activity_block, banner_button, mana_button, modal_actions, modal_box, modal_profile_w, mutual_tab_label, section_heading};
use crate::roles::{RolesHost, roles_block};
use crate::sections::{SectionsHost, connections_section, member_since_row, mutual_row, wishlist_panel};
use crate::toolbar::{self, Layout, ToolbarHost};
use crate::voice::{self, VoiceCardHost};
use crate::{board, fx, games, note, profile_bg, widgets};

pub trait ProfileViewHost: HeaderHost + SectionsHost + RolesHost + ToolbarHost + VoiceCardHost + phoenix_home_ui::slices::UiSlices {
    fn fx_clock(&self) -> &fx::PlaybackClock;
    fn relationship(&self, user: Id) -> Option<(RelationshipKind, Option<i64>)> {
        self.nav().relationship(user).map(|r| (r.kind, r.since))
    }
    fn can_dm(&self, user: Id, guild: Option<Id>) -> bool;
    fn relationship_button(&self, user: Id, cx: &mut Context<Self>) -> Option<Stateful<Div>>;
    fn edit_profile_button(user: Id, guild: Option<Id>, cx: &mut Context<Self>) -> Stateful<Div>;
    fn open_profile_overflow(user: Id, guild: Option<Id>, pos: Point<Pixels>, window: &mut Window);
    fn open_friend_actions(user: Id, pos: Point<Pixels>, window: &mut Window);
    fn open_shop_look_menu(user: Id, pos: Point<Pixels>, window: &mut Window);
    fn shop_look_shown(&self, user: Id, cx: &mut Context<Self>) -> bool;
    fn open_mod_view(&mut self, guild: Id, user: Id, cx: &mut Context<Self>);
    fn stream_activity_card(&self, user: Id, entity: Entity<Self>, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn activity_card(&self, a: &Activity, n: usize, bot: bool, user: Id, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn in_guild_voice(&self, user: Id, guild: Id) -> bool;
    fn profile_failed(&self, user: Id) -> bool;
    fn retry_profile(&mut self, user: Id, cx: &mut Context<Self>);
    fn open_mutual_profile(&mut self, user: Id, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>);
}

pub fn voice_activity_card<H: VoiceCardHost>(app: &H, user: Id, entity: Entity<H>) -> Option<AnyElement> {
    let themed = profile_theme::active_scheme().is_some();
    let card = voice::card(app, user, voice::Colors::popout(themed), entity)?;
    Some(div().id(("profile-voice-card", user.0)).pb(z(8.)).child(card).into_any_element())
}

fn note_section<H: ProfileViewHost>(p: &Profile, uid: Id, cx: &mut Context<H>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(section_heading(t!("profile.note_title")))
        .child(note::modal_note(p.note.clone(), uid, note::NoteLook::Modal, cx))
}

pub fn roles_section<H: HeaderHost + RolesHost>(app: &H, guild: Option<Id>, uid: Id, cx: &mut Context<H>) -> Option<Div> {
    let roles = info(app, uid, guild).roles;
    (guild.is_some() && !roles.is_empty()).then(|| {
        div()
            .flex()
            .flex_col()
            .gap(z(4.))
            .node("region", || "profile-roles-section".into())
            .child(section_heading(if roles.len() == 1 { t!("profile.role") } else { t!("profile.roles") }))
            .child(roles_block(app, guild, uid, roles, true, cx))
    })
}

pub fn banner_buttons<H: ProfileViewHost>(app: &H, uid: Id, guild: Option<Id>, end: f32, cx: &mut Context<H>) -> Div {
    let friend_btn = app.relationship_button(uid, cx);
    let more = (uid != app.me().id).then(|| {
        phoenix_ui_kit::a11y::named(banner_button(("profile-more", uid.0), "chat/more"), gpui::Role::Button, || t!("profile.more")).tooltip(tip(t!("profile.more"))).on_click(cx.listener(move |_, ev: &gpui::ClickEvent, w, cx| {
            H::open_profile_overflow(uid, guild, ev.position(), w);
            cx.notify();
        }))
    });
    let mod_view = (uid != app.me().id && mod_view_allowed(app, guild)).then(|| {
        phoenix_ui_kit::a11y::named(banner_button(("profile-mod-view", uid.0), "moderation"), gpui::Role::Button, || t!("profile.open_mod_view")).tooltip(tip(t!("profile.open_mod_view"))).on_click(cx.listener(move |a: &mut H, _, _, cx| {
            if let Some(g) = guild {
                ProfileViewHost::open_mod_view(a, g, uid, cx);
            }
        }))
    });
    div().absolute().right(z(end)).top(z(8.)).flex().gap(z(8.)).children(mod_view).children(friend_btn).children(more)
}

fn widget_colors(more: bool) -> widgets::WidgetColors {
    widgets::WidgetColors {
        strong: c(tok(idx::TEXT_STRONG)),
        muted: c(tok(idx::TEXT_MUTED)),
        card: c(tok(idx::USER_PROFILE_OVERLAY_BACKGROUND)),
        more,
    }
}

pub fn popout_card<H: ProfileViewHost>(app: &H, uid: Id, guild: Option<Id>, cx: &mut Context<H>) -> Div {
    let theme = app.profile(uid).and_then(|p| p.theme);
    profile_theme::scoped(theme, || popout_card_inner(app, uid, guild, cx))
}

fn popout_card_inner<H: ProfileViewHost>(app: &H, uid: Id, guild: Option<Id>, cx: &mut Context<H>) -> Div {
    ensure_avatar_colour(app, uid, cx);
    let me = uid == app.me().id;
    let i = info(app, uid, guild);
    let bot = i.user.as_deref().is_some_and(|u| u.bot);
    let theme = i.prof.and_then(|p| p.theme);
    let bg = theme.map(|t| profile_theme::composite(t, t.0)).unwrap_or(tok(idx::BACKGROUND_SURFACE_HIGH));
    let e = cx.entity();
    let header = div()
        .relative()
        .flex_none()
        .min_h(z(105. + if theme.is_some() { 33. } else { 35. }))
        .child(banner::<H>(&i, 105., if theme.is_some() { 6. } else { 8. }))
        .child(
            div()
                .id(("profile-avatar", uid.0))
                .absolute()
                .left(z(if theme.is_some() { 8. } else { 10. }))
                .top(z(if theme.is_some() { 53. } else { 55. }))
                .cursor_pointer()
                .on_click(card::open_profile_click(e.clone(), uid))
                .child(avatar_block::<H>(&i, 80., 6., bg)),
        )
        .children(toolbar::status(app, uid, guild, Layout::Popout, theme.is_some(), i.custom.clone(), cx).map(|s| div().absolute().left(z(105.)).top(z(98.)).child(s)));

    let hides = app.streamer_hides_info();
    let mut body = div()
        .id(("profile-body", uid.0))
        .flex()
        .flex_col()
        .gap(z(12.))
        .pt(z(4.))
        .pl(z(16.))
        .pr(z(16.))
        .pb(z(8.))
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&scrollbar::handle("profile-popout-body"))
        .child(
            div().id(("profile-name", uid.0)).cursor_pointer().on_click(card::open_profile_click(e.clone(), uid)).child(name_block_clickable::<H>(
                &i,
                false,
                (!me && !hides).then(|| note::note_button(uid, i.prof.map(|p| p.note.clone()), cx)),
                true,
                Some(cx.entity()),
            )),
        );
    if me {
        body = body.child(card::muted_note(crate::status_picker::status_label(i.presence)));
    }
    if note::shown(note::Surface::Popout, me, note::editing(uid).is_some(), hides) {
        body = body.children(note::note_section(i.prof.map(|p| p.note.clone()), uid, cx));
    }
    match i.prof {
        None => {
            body = body.child(card::muted_note(t!("profile.loading")));
        }
        Some(p) => {
            if !me {
                body = body.children(mutuals_row(p, uid, app, &cx.entity()));
            }
            if !p.bio.is_empty() {
                body = body.child(bio_block::<H>(p.bio.clone(), true, Some((uid, e.clone()))));
            }
        }
    }
    let board = board::get(app, uid, cx);
    if !me && let Some(row) = board::new_wishlist_row(board.new_wishlist_items()) {
        let e_wish = e.clone();
        body = body.child(row.on_click(move |_, _, cx| e_wish.update(cx, |a, cx| a.open_profile_modal_at(uid, TAB_WISHLIST, cx))));
    }
    if board.widgets.is_empty()
        && let Some(crumb) = games::breadcrumb(&board.games, theme.is_some())
    {
        let e_crumb = e.clone();
        body = body.child(crumb.on_click(move |_, _, cx| e_crumb.update(cx, |a, cx| phoenix_host::SharedHost::open_profile_modal(a, uid, cx))));
    }
    if let Some(w) = board.widgets.first() {
        body = body.child(widgets::render_compact(w, &widget_colors(false)));
    }
    let offline = matches!(i.presence, Presence::Offline);
    let voice_here = guild.is_none_or(|g| app.in_guild_voice(uid, g));
    let mut cards: Vec<AnyElement> = Vec::new();
    if !offline {
        let live = voice_here.then(|| app.stream_activity_card(uid, cx.entity(), cx)).flatten();
        let streaming = live.is_some();
        cards.extend(live);
        let acts = crate::dm_panel::live_activities(i.acts);
        let voice_activity = acts.iter().any(|a| a.is_embedded());
        for (n, a) in acts.into_iter().enumerate() {
            cards.extend(app.activity_card(a, n, bot, uid, cx));
        }
        if voice_here && !streaming && !voice_activity {
            cards.extend(voice_activity_card(app, uid, cx.entity()));
        }
    }
    if let Some(s) = crate::dm_panel::stack(cards, uid, cx.entity()) {
        body = body.child(div().pb(z(8.)).child(s));
    }
    if guild.is_some_and(|g| !i.roles.is_empty() || app.can_manage_roles(g)) {
        body = body.child(roles_block(app, guild, uid, i.roles.clone(), false, cx));
    }

    let footer = if me { Some(card::popout_footer_column(H::edit_profile_button(uid, guild, cx).node("button", || "profile-edit-btn".into()))) } else { None };
    let footer = footer.or_else(|| app.can_dm(uid, guild).then(|| card::popout_message_bar(uid, i.display.clone(), e.clone())));

    let (fx_sku, frame_sku) = i.prof.map(|p| (p.effect_sku, p.frame_sku)).unwrap_or_default();
    let effect = fx_sku.and_then(|s| fx::product(app, s, cx)).and_then(|c| fx::effect(app.fx_clock(), &c, 300., cx));
    let frame = frame_sku.and_then(|s| fx::product(app, s, cx)).and_then(|c| c.frame);
    let body = scrollbar::host(scrollbar::Bar::ThinFade).min_h_0().child(body).children(scrollbar::bar_for("profile-popout-body", scrollbar::Bar::ThinFade));
    let inner = div().flex().flex_col().gap(z(8.)).pb(z(4.)).min_h_0().child(header).child(body).children(footer);
    let card = card::popout_shell(theme, bg, inner, effect)
        .children((!me).then(|| banner_buttons(app, uid, guild, 12., cx)))
        .children(toolbar::scrim(uid, Layout::Popout))
        .children(toolbar::toast(uid, 105.));
    let frame_w = if theme.is_some() { 304. } else { 300. };
    match frame {
        None => card,
        Some(f) => card::popout_framed(card, fx::frame(&f, frame_w, false, cx), fx::frame(&f, frame_w, true, cx)),
    }
}

thread_local! {
    static RECENT: std::cell::RefCell<std::collections::HashMap<Id, Vec<RecentGame>>> = Default::default();
    static RECENT_REQUESTS: std::cell::RefCell<std::collections::HashSet<Id>> = Default::default();
}

fn recent_games<H: ProfileViewHost>(app: &H, uid: Id, cx: &mut Context<H>) -> Vec<RecentGame> {
    if let Some(r) = RECENT.with(|m| m.borrow().get(&uid).cloned()) {
        return r;
    }
    if RECENT_REQUESTS.with(|r| r.borrow_mut().insert(uid)) {
        let fut = app.backend().recent_activity(uid);
        cx.spawn(async move |this, cx| {
            let games = fut.await.unwrap_or_default();
            RECENT.with(|m| m.borrow_mut().insert(uid, games));
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
    Vec::new()
}

fn panel_is_empty_activity<H: ProfileViewHost>(i: &Info, offline: bool, app: &H, uid: Id) -> bool {
    (offline || i.acts.is_empty()) && app.voice_channel_of(uid).is_none()
}

pub fn modal_card<H: ProfileViewHost>(app: &H, uid: Id, guild: Option<Id>, vp: gpui::Size<Pixels>, cx: &mut Context<H>) -> Div {
    let theme = app.profile(uid).and_then(|p| p.theme);
    profile_theme::scoped(theme, || modal_card_inner(app, uid, guild, vp, cx))
}

fn modal_card_inner<H: ProfileViewHost>(app: &H, uid: Id, guild: Option<Id>, vp: gpui::Size<Pixels>, cx: &mut Context<H>) -> Div {
    let vw = vp.width;
    let i = info(app, uid, guild);
    let e = cx.entity();
    let theme = i.prof.and_then(|p| p.theme);
    let card_bg = theme.map(|t| profile_theme::composite(t, t.0)).unwrap_or(tok(idx::BACKGROUND_SURFACE_HIGH));
    let mb = modal_box(f32::from(vw), f32::from(vp.height), false);
    let pw = modal_profile_w(f32::from(vw), false);
    let pad = if f32::from(vw) >= 1025. { 48. } else { 32. };
    use card::BANNER;

    let e2 = e.clone();
    let icon_btn = card::icon_button;
    let rel_info = app.relationship(uid);
    let rel = rel_info.map(|r| r.0).unwrap_or(RelationshipKind::None);
    let bot = app.user(uid).is_some_and(|u| u.bot);
    let me = uid == app.me().id;
    let shop_look = (!me && rel != RelationshipKind::Blocked && app.shop_look_shown(uid, cx)).then(|| {
        let es = e.clone();
        icon_btn(("profile-modal-shop-look", uid.0), "shop-sparkle").tooltip(tip(t!("shop_look.title"))).on_click(move |ev, w, cx| {
            H::open_shop_look_menu(uid, ev.position(), w);
            es.update(cx, |_, cx| cx.notify());
        })
    });
    let actions = modal_actions(me, rel);
    let buttons = (actions != ModalActions::Hidden).then(|| {
        use RelationshipKind as R;
        let send = |primary: bool| {
            let e2 = e2.clone();
            let fg = if primary { idx::CONTROL_PRIMARY_TEXT_DEFAULT } else { idx::CONTROL_SECONDARY_TEXT_DEFAULT };
            mana_button(("profile-modal-message", uid.0), "", primary, false)
                .when(me, |d| d.opacity(0.5).cursor_default())
                .when(!me, |d| d.on_click(move |_, _, cx| e2.update(cx, |a, cx| a.message_user(uid, cx))))
                .child(card::icon_label("chat", fg, t!("pe.send_message")))
        };
        let e_more = e.clone();
        let more = icon_btn(("profile-modal-more", uid.0), "chat/more").tooltip(tip(t!("profile.more"))).on_click(move |ev, w, cx| {
            H::open_profile_overflow(uid, guild, ev.position(), w);
            e_more.update(cx, |_, cx| cx.notify());
        });
        let row = div().flex().items_center().gap(z(8.));
        if me {
            return row.child(send(true)).child(icon_btn(("profile-modal-shop", uid.0), "shop").tooltip(tip(t!("ptb.shop")))).child(more);
        }
        if bot || rel == R::Incoming {
            return row.child(send(true)).children(shop_look).child(more);
        }
        if matches!(rel, R::Friend | R::Outgoing) {
            let (id, icon, tip_key) = if rel == R::Friend { ("profile-modal-friend", "user-check", "ptb.friend") } else { ("profile-modal-pending", "user-clock", "ptb.outgoing") };
            let friend = icon_btn((id, uid.0), icon).tooltip(tip(t!(tip_key)));
            let friend = if rel == R::Friend {
                friend.on_click(move |ev, w, _| H::open_friend_actions(uid, ev.position(), w))
            } else {
                friend.opacity(0.5).cursor_default()
            };
            return row.child(send(true)).child(friend).children(shop_look).child(more);
        }
        let e_add = e.clone();
        let add = mana_button(("profile-modal-add-friend", uid.0), "", true, false)
            .on_click(move |_, _, cx| e_add.update(cx, |a, cx| a.relationship_action(uid, phoenix_backend::types::home::RelAction::Accept, cx)))
            .child(card::icon_label("invite", idx::CONTROL_PRIMARY_TEXT_DEFAULT, t!("ptb.add_friend")));
        let e3 = e2.clone();
        let msg_icon = icon_btn(("profile-modal-message-icon", uid.0), "chat").tooltip(tip(t!("ptb.message"))).on_click(move |_, _, cx| e3.update(cx, |a, cx| a.message_user(uid, cx)));
        row.child(add).child(msg_icon).children(shop_look).child(more)
    });

    let mut pbody = card::modal_body().child(name_block_clickable::<H>(&i, true, None, false, Some(cx.entity()))).children(buttons);
    match i.prof {
        None => {
            pbody = pbody.child(card::muted_note(t!("profile.loading")));
        }
        Some(p) => {
            if !p.bio.is_empty() {
                pbody = pbody.child(bio_block::<H>(p.bio.clone(), false, None));
            }
            let since = member_since_row(app, p, guild);
            pbody = pbody.child(card::heading_group(section_heading(t!("profile.member_since")).node("heading", || "profile-heading-member-since".into()), since));
            if let Some(t) = rel_info.filter(|r| r.0 == RelationshipKind::Friend).and_then(|r| r.1) {
                pbody = pbody.child(card::heading_group(section_heading(t!("profile.friends_since")), card::date_text(H::format_date(t))));
            }
        }
    }
    pbody = pbody.children(roles_section(app, guild, uid, cx));
    if let Some(p) = i.prof {
        pbody = pbody.children(connections_section::<H>(&p.connections));
        if note::shown(note::Surface::FullProfile, me, false, app.streamer_hides_info()) {
            pbody = pbody.child(note_section(p, uid, cx));
        }
    }

    let profile = card::modal_profile_shell(pw, theme, card_bg)
        .child(banner::<H>(&i, BANNER, 16.))
        .child(card::modal_avatar_slot(match crate::header::view_avatar(&i) {
            Some(open) => div()
                .id(("profile-modal-avatar", uid.0))
                .cursor_pointer()
                .tooltip(tip(t!("profile.view_avatar")))
                .on_click(open)
                .child(avatar_block::<H>(&i, card::AV, card::RING, card_bg)),
            None => div().id(("profile-modal-avatar", uid.0)).child(avatar_block::<H>(&i, card::AV, card::RING, card_bg)),
        }))
        .children(toolbar::status(app, uid, guild, Layout::Modal, theme.is_some(), i.custom.clone(), cx).map(card::modal_status_slot))
        .children(toolbar::toast(uid, BANNER))
        .child(card::modal_banner_spacer())
        .child(pbody);
    let effect = i.prof.and_then(|p| p.effect_sku).and_then(|s| fx::product(app, s, cx)).and_then(|c| fx::effect(app.fx_clock(), &c, pw, cx));
    let profile = card::modal_with_effect(profile, effect, pw);

    let mutual_f = i.prof.map(|p| p.mutual_friends_count).unwrap_or(0);
    let shared_servers = i.prof.map(|p| mutual_guilds_in_rail_order(p, app)).unwrap_or_default();
    let mutual_s = shared_servers.len();
    let board = board::get(app, uid, cx);
    let has_board = !board.is_empty();
    let sel = card::modal_tab();
    let has_wishlist = me || !board.wishlist.is_empty();
    let new_wish = if me { 0 } else { board.new_wishlist_items() };
    let sel = match sel {
        TAB_BOARD if !has_board => 0,
        TAB_WISHLIST if !has_wishlist => 0,
        TAB_FRIENDS | TAB_SERVERS if me => 0,
        s => s,
    };
    let first = if has_board { TAB_BOARD } else { 0 };
    let tab = |n: u8, t: SharedString| card::tab_button(n, t, sel, first, (n == TAB_WISHLIST && new_wish > 0).then(board::new_content_dot));
    let mut panel = card::tab_panel();
    let empty = card::empty_text;
    let failed = app.profile_failed(uid);
    let mutual_status = |cx: &mut Context<H>| {
        if failed {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(z(8.))
                .child(empty(t!("profile.mutual_load_failed")))
                .child(controls::button_sm("retry-mutuals", t!("common.retry"), controls::BtnKind::Secondary).on_click(cx.listener(move |a: &mut H, _, _, cx| a.retry_profile(uid, cx))))
                .into_any_element()
        } else {
            empty(t!("profile.loading")).into_any_element()
        }
    };
    match sel {
        TAB_BOARD => {
            panel = panel.gap(z(12.));
            let wcol = widget_colors(true);
            let gcol = board::Colors {
                strong: c(tok(idx::TEXT_STRONG)),
                card: c(tok(idx::USER_PROFILE_OVERLAY_BACKGROUND)),
                cover: c(tok(idx::BACKGROUND_MOD_SUBTLE)),
            };
            panel = panel.children(board::ordered(&board, |w| widgets::render(w, &wcol), |w| board::card(w, &gcol)));
        }
        TAB_WISHLIST => {
            board::ack_wishlist(app, uid, cx);
            panel = panel.child(wishlist_panel(app, uid, &board.wishlist, cx));
        }
        TAB_FRIENDS => {
            panel = panel.gap(z(12.));
            let mut friends: Vec<User> = i.prof.map(|p| p.mutual_friends.clone()).unwrap_or_default();
            phoenix_home_ui::friends::active_now::sort_by_affinity(&mut friends);
            if i.prof.is_none() {
                panel = panel.child(mutual_status(cx));
            } else if friends.is_empty() {
                panel = panel.child(empty(if mutual_f == 0 { t!("profile.no_mutual_friends") } else { t!("profile.mutual_list_unavailable") }));
            }
            for u in &friends {
                let fid = u.id;
                let e3 = e.clone();
                let icon = phoenix_ui_kit::avatar::avatar_with_status(Some(u), 40., app.presence_of(u.id), c(tok(idx::BACKGROUND_BASE_LOWER))).into_any_element();
                panel = panel.child(
                    mutual_row::<H>(
                        ("mutual-friend", u.id.0),
                        icon,
                        u.display_name.clone(),
                        u.tag.as_ref().map(|t| phoenix_members_ui::parts::server_tag(t).ml(z(4.)).into_any_element()),
                        info(app, fid, None).custom,
                    )
                    .on_click(move |ev, window, cx| {
                        let at = ev.position();
                        e3.update(cx, |a, cx| a.open_mutual_profile(fid, at, window, cx))
                    }),
                );
            }
        }
        TAB_SERVERS => {
            panel = panel.gap(z(12.));
            if i.prof.is_none() {
                panel = panel.child(mutual_status(cx));
            } else if shared_servers.is_empty() {
                panel = panel.child(empty(t!("profile.no_mutual_servers")));
            }
            for g in shared_servers {
                let gid = g.id;
                let e3 = e.clone();
                let icon = phoenix_ui_kit::guild_icon::guild_icon(Some(&g.icon), &g.name, 40.);
                panel = panel.child(mutual_row::<H>(("mutual-guild", gid.0), icon, g.name.clone(), None, None).on_click(move |_, _, cx| {
                    e3.update(cx, |a, cx| {
                        a.close_profile_overlays(cx);
                        a.select_guild(Some(gid), cx);
                    })
                }));
            }
        }
        _ => {
            panel = panel.gap(z(24.));
            let offline = matches!(i.presence, Presence::Offline);
            let mut cards: Vec<AnyElement> = if offline { Vec::new() } else { i.acts.iter().filter_map(|a| activity_block(a, true, bot)).collect() };
            if !offline {
                match app.stream_activity_card(uid, e.clone(), cx) {
                    Some(card) => cards.push(card),
                    None => cards.extend(voice::card(app, uid, voice::Colors::modal(theme.is_some()), e.clone())),
                }
            }
            let recent = recent_games(app, uid, cx);
            if !cards.is_empty() {
                panel = panel.child(card::activity_section(cards));
            }
            if !recent.is_empty() {
                let col = phoenix_settings_ui::profile_activity::Colors {
                    strong: c(tok(idx::TEXT_STRONG)),
                    muted: c(tok(idx::TEXT_DEFAULT)),
                    card: c(tok(idx::USER_PROFILE_OVERLAY_BACKGROUND)),
                    link: c(tok(idx::TEXT_LINK)),
                };
                panel = panel.child(phoenix_settings_ui::profile_activity::render(&recent, me, &col));
            } else if panel_is_empty_activity(&i, offline, app, uid) {
                panel = panel.child(empty(t!("profile.idle_activity", name = i.display)));
            }
        }
    }
    let tabs: Vec<AnyElement> = [
        has_board.then(|| tab(TAB_BOARD, t!("pe.tab.board"))),
        Some(tab(0, t!("profile.activity"))),
        has_wishlist.then(|| tab(TAB_WISHLIST, t!("pe.tab.wishlist"))),
        (!me).then(|| tab(TAB_FRIENDS, if i.prof.is_some() { mutual_tab_label(mutual_f, "profile.tab_no_mutual_friends", "profile.mutual_friends") } else { t!("profile.shared_friends") })),
        (!me).then(|| tab(TAB_SERVERS, if i.prof.is_some() { mutual_tab_label(mutual_s, "profile.tab_no_mutual_servers", "profile.mutual_servers") } else { t!("profile.shared_servers") })),
    ]
    .into_iter()
    .flatten()
    .map(IntoElement::into_any_element)
    .collect();
    let right = card::tabs_column(card::tab_bar(tabs), card::tab_scroller(sel, panel));

    let backdrop = i.prof.and_then(|p| p.banner.clone()).and_then(|b| profile_bg::get(&b, mb.w, cx));
    let close = card::close_button(&mb, e.clone());

    card::modal_frame(&mb, pad, theme, backdrop)
        .child({
            let frame = i.prof.and_then(|p| p.frame_sku).and_then(|s| fx::product(app, s, cx)).and_then(|c| c.frame);
            match frame {
                None => profile,
                Some(f) => card::modal_framed(profile, fx::frame(&f, pw, false, cx), fx::frame(&f, pw, true, cx)),
            }
        })
        .child(right)
        .child(close)
}
