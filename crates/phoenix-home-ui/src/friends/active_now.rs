use std::collections::HashMap;

use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_backend::{backend::Backend as _, types::home::RelationshipKind};
use phoenix_model::Id;
use phoenix_theme::{Palette, c, generated::idx, tok, z};
use phoenix_ui_kit::avatar::avatar;
use phoenix_ui_kit::tag::Tag as _;

use super::{model::*, parts::*};
use crate::host::FriendsHost;

thread_local! {
    static ACTIVE_NOW_SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
}

pub fn active_now<H: FriendsHost>(app: &H, cx: &mut Context<H>) -> impl IntoElement {
    let scroll = ACTIVE_NOW_SCROLL.with(|h| h.clone());
    div()
        .relative()
        .flex_none()
        .h_full()
        .node("complementary", || "friends-active-now".into())
        .child(active_now_column(app, cx).track_scroll(&scroll))
        .children(phoenix_ui_kit::scrollbar::thin_scrollbar_div(&scroll))
}

thread_local! {
    static AFFINITIES: std::cell::RefCell<AffinityState> = std::cell::RefCell::new(AffinityState::default());
}

pub fn communication_probability(user: Id) -> Option<f64> {
    AFFINITIES.with(|a| a.borrow().list.iter().find(|x| x.user == user).map(|x| x.communication_probability))
}

pub fn sort_by_affinity(users: &mut [phoenix_model::User]) {
    users.sort_by(|a, b| {
        let p = |u: &phoenix_model::User| communication_probability(u.id).unwrap_or(-1.);
        p(b).total_cmp(&p(a))
    });
}

fn load_affinities<H: FriendsHost>(app: &H, cx: &mut Context<H>) {
    let (fetch, fetch_sort) = AFFINITIES.with(|a| {
        let mut a = a.borrow_mut();
        let fetch = !a.fetching && a.fetched.is_none_or(|t| t.elapsed() > AFFINITY_TTL);
        let fetch_sort = a.sort.is_none() && !a.sort_fetching;
        a.fetching |= fetch;
        a.sort_fetching |= fetch_sort;
        (fetch, fetch_sort)
    });
    if fetch {
        let fut = app.backend().user_affinities();
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |_, cx| {
                AFFINITIES.with(|a| {
                    let mut a = a.borrow_mut();
                    a.fetching = false;
                    a.fetched = Some(std::time::Instant::now());
                    if let Ok(list) = res {
                        a.list = list;
                    }
                });
                cx.notify();
            });
        })
        .detach();
    }
    if fetch_sort {
        let fut = app.backend().user_experiments();
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |_, cx| {
                let sort = res.ok().and_then(|l| affinity_sort(phoenix_api::rest::experiments::bucket(&l, VOICE_AFFINITY_EXPERIMENT)));
                AFFINITIES.with(|a| {
                    let mut a = a.borrow_mut();
                    a.sort = Some(sort);
                    a.sort_fetching = false;
                });
                cx.notify();
            });
        })
        .detach();
    }
}

fn first_game<H: FriendsHost>(app: &H, u: Id) -> Option<&phoenix_backend::types::presence::Activity> {
    app.activities(u).and_then(|v| v.iter().find(|a| a.kind != phoenix_backend::types::presence::ActivityKind::Custom))
}

fn now_friends<H: FriendsHost>(app: &H) -> Vec<NowFriend> {
    let voice_of = |u: Id| app.voice_channel_of(u);
    let friends: Vec<Id> = app.nav().relationships.iter().filter(|r| r.kind == RelationshipKind::Friend).map(|r| r.user).collect();
    let ids = AFFINITIES.with(|a| now_playing_ids(&a.borrow().list, &friends));
    ids.into_iter()
        .filter(|u| *u != app.me().id)
        .filter_map(|id| {
            let u = app.known_user(id)?;
            if u.bot {
                return None;
            }
            let game = first_game(app, id).map(|a| NowGame {
                key: game_key(a),
                name: a.name.clone(),
                kind: a.kind,
                party: a.party.clone(),
                start: a.start,
                spotify: a.is_spotify(),
                xbox: a.is_xbox(),
            });
            Some(NowFriend { user: id, name: u.name.clone(), voice: voice_of(id), game, stream: phoenix_backend::voice_flags::flags(id).stream })
        })
        .collect()
}

fn cards_for<H: FriendsHost>(app: &H) -> Vec<NowCard> {
    let friends = now_friends(app);
    let (sort, weights) = AFFINITIES.with(|a| {
        let a = a.borrow();
        (a.sort.flatten(), a.list.iter().map(|x| (x.user, (x.vc_probability, x.communication_probability))).collect::<HashMap<_, _>>())
    });
    let voice_members = |v: Id| app.channel(v).map(|c| c.voice_users.clone()).unwrap_or_default();
    let party_members = |p: &str| {
        let mut out: Vec<Id> = app
            .all_activities()
            .filter(|(_, acts)| acts.iter().any(|a| a.party.as_deref() == Some(p)))
            .map(|(u, _)| u)
            .filter(|u| app.known_user(*u).is_some())
            .collect();
        out.sort_by_key(|u| u.0);
        out
    };
    let is_friend = |u: Id| app.nav().relationships.iter().any(|r| r.user == u && r.kind == RelationshipKind::Friend);
    let blocked = |u: Id| app.nav().is_blocked(u) || app.nav().relationships.iter().any(|r| r.user == u && r.ignored);
    let weight = |u: Id| {
        let (vc, comm) = weights.get(&u).copied().unwrap_or_default();
        if sort == Some(AffinitySort::Voice) { vc } else { comm }
    };
    let undiscoverable = |u: Id| phoenix_backend::voice_flags::flags(u).undiscoverable;
    let ctx = NowCtx {
        voice_members: &voice_members,
        party_members: &party_members,
        is_friend: &is_friend,
        blocked: &blocked,
        undiscoverable: &undiscoverable,
        weight: sort.map(|_| &weight as &dyn Fn(Id) -> f64),
    };
    now_cards(&friends, &ctx)
}

fn active_now_column<H: FriendsHost>(app: &H, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    load_affinities(app, cx);
    let cards = cards_for(app);
    let mut col = div()
        .id("active-now")
        .w(z(H::active_now_width()))
        .flex_none()
        .h_full()
        .border_l_1()
        .border_color(c(Palette::DIVIDER))
        .pt(z(14.))
        .pl(z(17.))
        .pr(z(16.))
        .pb(z(16.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(z(20.))
                .line_height(z(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(Palette::TEXT_HEADER))
                .child(phoenix_i18n::t!("friends.active_now_title")),
        );
    if cards.is_empty() {
        return col.child(
            div()
                .mt(z(12.))
                .p(z(16.))
                .rounded(z(8.))
                .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .mb(z(4.))
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(tok(idx::TEXT_STRONG)))
                        .child(phoenix_i18n::t!("friends.quiet")),
                )
                .child(
                    div()
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                        .text_center()
                        .child(phoenix_i18n::t!("friends.quiet_sub")),
                ),
        );
    }
    for card_info in cards {
        col = col.child(now_card(app, card_info, cx));
    }
    col
}

fn activity_of<'a, H: FriendsHost>(app: &'a H, g: &CardGame) -> Option<&'a phoenix_backend::types::presence::Activity> {
    app.activities(g.user).and_then(|v| v.iter().find(|a| a.kind != phoenix_backend::types::presence::ActivityKind::Custom && game_key(a) == g.game.key))
}

fn now_card<H: FriendsHost>(app: &H, card_info: NowCard, cx: &mut Context<H>) -> AnyElement {
    let user = card_info.priority[0];
    let u = app.known_user(user);
    let now = H::now();
    let first = card_info.games.first();
    let first_act = first.and_then(|g| activity_of(app, g));
    let line = header_line(&card_info);
    let timer = || match (first, first_act.and_then(|a| a.start)) {
        (Some(g), Some(st)) => format!("{} - {}", g.game.name, H::since_short(st, now)).into(),
        (Some(g), None) => g.game.name.clone(),
        _ => SharedString::default(),
    };
    let game_name = first.map(|g| g.game.name.to_string()).unwrap_or_default();
    let sub: Option<SharedString> = match line {
        HeaderLine::Timer => Some(timer()),
        HeaderLine::Xbox => Some(phoenix_i18n::t!("friends.now_xbox")),
        HeaderLine::Twitch => Some(phoenix_i18n::t!("friends.now_twitch")),
        HeaderLine::Listening => Some(phoenix_i18n::t!("friends.now_listening", name = game_name)),
        HeaderLine::Watching => Some(phoenix_i18n::t!("friends.now_watching", name = game_name)),
        HeaderLine::InVoice => Some(phoenix_i18n::t!("friends.now_in_voice")),
        HeaderLine::Multiple => Some(phoenix_i18n::t!("friends.now_multiple")),
        HeaderLine::Nothing => None,
    };
    let icon: Option<AnyElement> = match line {
        HeaderLine::Multiple => Some(multiple_icon()),
        HeaderLine::Xbox => platform_icon::<H>("xbox", 24.),
        HeaderLine::Listening if first.is_some_and(|g| g.game.spotify) => platform_icon::<H>("spotify", 24.),
        HeaderLine::Timer if first.is_some_and(|g| g.game.xbox) => platform_icon::<H>("xbox", 24.),
        HeaderLine::Timer | HeaderLine::Twitch | HeaderLine::Listening | HeaderLine::Watching => {
            first_act.and_then(|a| a.image.clone()).map(|i| game_thumb(Some(i), 24.).into_any_element())
        }
        _ => None,
    };
    let names: Vec<SharedString> =
        card_info.partied.iter().map(|id| app.known_user(*id).map(|u| u.display_name.clone()).unwrap_or_default()).collect();
    let title: SharedString = card_title(&names).into();
    let mut sections: Vec<AnyElement> = Vec::new();
    if let Some(v) = card_info.voice {
        sections.push(voice_section(app, v, cx));
    }
    for owner in &card_info.streams {
        sections.push(go_live_section(app, *owner, cx));
    }
    for g in &card_info.games {
        if let Some(s) = game_section(app, g, card_info.games.len(), card_info.partied.len() == 1, card_info.voice, cx) {
            sections.push(s);
        }
    }
    let spoken: SharedString = match &sub {
        Some(sub) => format!("{title}, {sub}").into(),
        None => title.clone(),
    };
    phoenix_ui_kit::a11y::named(div().id(("active", user.0)), gpui::Role::Button, || spoken)
        .flex_none()
        .mt(z(12.))
        .rounded(z(16.))
        .border_1()
        .border_color(c(Palette::DIVIDER))
        .shadow(phoenix_ui_kit::shadow::low_shadow())
        .overflow_hidden()
        .bg(c(Palette::BG_PRIMARY))
        .cursor_pointer()
        .on_click(cx.listener(move |a, _, _, cx| a.open_dm_with(user, cx)))
        .tag(move || format!("active-now-card-{}", user.0))
        .child(
            div()
                .h(z(68.))
                .px(z(16.))
                .pt(z(16.))
                .group("active-card-head")
                .bg(c(Palette::BG_MSG_HOVER))
                .hover(|s| s.bg(c(Palette::BG_MOD_HOVER)))
                .tag(move || format!("active-now-head-{}", user.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(z(12.))
                        .child(phoenix_ui_kit::avatar::avatar_with_status_deco(
                            u,
                            32.,
                            app.presence_of(user),
                            c(Palette::BG_PRIMARY),
                            |d| d.bg(c(Palette::BG_MSG_HOVER)).group_hover("active-card-head", |s| s.bg(c(Palette::BG_MOD_HOVER))),
                            H::deco_source(u),
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(z(16.))
                                        .line_height(z(20.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c(Palette::TEXT_NORMAL))
                                        .text_ellipsis()
                                        .child(title),
                                )
                                .when_some(sub, |d, sub| {
                                    d.child(
                                        div().text_size(z(14.)).line_height(z(18.)).text_color(c(Palette::TEXT_MUTED)).text_ellipsis().child(sub),
                                    )
                                }),
                        )
                        .children(icon),
                ),
        )
        .children(sections.into_iter().enumerate().map(|(i, s)| {
            div().when(i > 0, |d| d.border_t_1().border_color(c(tok(idx::BORDER_SUBTLE)))).child(phoenix_ui_kit::a11y::scoped(("active-section", i), s)).into_any_element()
        }))
        .into_any_element()
}

fn party_pile<H: FriendsHost>(app: &H, members: &[Id]) -> gpui::Div {
    let (shown, plus) = facepile(members.len());
    let mut pile = div().flex().items_center().flex_none();
    for (i, m) in members.iter().take(shown).enumerate() {
        pile = pile.child(div().when(i > 0, |d| d.ml(z(-2.))).child(avatar(app.known_user(*m), 24.)));
    }
    if let Some(n) = plus {
        pile = pile.child(
            div()
                .ml(z(-2.))
                .h(z(24.))
                .min_w(z(24.))
                .px(z(4.))
                .rounded(z(12.))
                .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
                .flex()
                .items_center()
                .justify_center()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .child(format!("+{n}")),
        );
    }
    pile
}

fn platform_icon<H: FriendsHost>(kind: &str, size: f32) -> Option<AnyElement> {
    let (url, _) = H::connection_icon(kind)?;
    Some(gpui::img(SharedString::from(url)).size(z(size)).flex_none().object_fit(gpui::ObjectFit::Contain).into_any_element())
}

fn game_section<H: FriendsHost>(app: &H, g: &CardGame, games: usize, solo: bool, voice: Option<Id>, cx: &mut Context<H>) -> Option<AnyElement> {
    use phoenix_backend::types::presence::ActivityKind as K;
    let a = activity_of(app, g)?;
    let lead = app.known_user(g.user);
    let rich = a.details.is_some() || a.state.is_some();
    if a.kind == K::Streaming {
        return Some(twitch_section(app, g.user, a));
    }
    if a.kind == K::Listening && a.is_spotify() {
        return Some(spotify_section(app, g, a, solo));
    }
    if a.kind == K::Playing
        && a.is_embedded()
        && !(games > 1 && !rich)
        && let Some(v) = voice
    {
        return Some(embedded_section(app, g, a, v, cx));
    }
    if a.kind == K::Playing && (!rich || games > 1) {
        let people = if g.playing.len() == 1 {
            phoenix_i18n::t!("friends.now_people_one", count = g.playing.len())
        } else {
            phoenix_i18n::t!("friends.now_people", count = g.playing.len())
        };
        return Some(
            div()
                .p(z(16.))
                .flex()
                .items_center()
                .gap(z(12.))
                .child(game_thumb(a.image.clone(), 32.))
                .child(div().flex_1().min_w_0().child(section_text(a.name.clone(), true)).child(section_text(people, false)))
                .child(party_pile(app, &g.playing))
                .into_any_element(),
        );
    }
    if !rich && a.image.is_none() {
        return None;
    }
    let title = a.details.clone().filter(|d| !d.is_empty()).unwrap_or_else(|| a.name.clone());
    Some(
        div()
            .p(z(16.))
            .flex()
            .items_center()
            .gap(z(12.))
            .child(game_thumb(a.image.clone(), 32.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(section_text(title, true))
                    .when_some(a.state.clone(), |d, t| d.child(section_text(t, false))),
            )
            .child(avatar(lead, 24.))
            .into_any_element(),
    )
}

fn spotify_section<H: FriendsHost>(app: &H, g: &CardGame, a: &phoenix_backend::types::presence::Activity, solo: bool) -> AnyElement {
    let art = div()
        .relative()
        .size(z(32.))
        .flex_none()
        .when_some(a.image.clone(), |d, url| d.child(gpui::img(url).size_full().object_fit(gpui::ObjectFit::Cover)))
        .when(!solo, |d| d.children(platform_icon::<H>("spotify", 16.).map(|i| div().absolute().right(z(-4.)).bottom(z(-4.)).size(z(16.)).rounded_full().child(i))));
    div()
        .p(z(16.))
        .flex()
        .items_start()
        .gap(z(12.))
        .child(art)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .when_some(a.details.clone(), |d, t| d.child(section_text(t, true)))
                .when_some(a.state.clone(), |d, t| d.child(section_text(spotify_artists(&t).into(), false))),
        )
        .child(party_pile(app, &g.playing))
        .into_any_element()
}

fn embedded_section<H: FriendsHost>(app: &H, g: &CardGame, a: &phoenix_backend::types::presence::Activity, voice: Id, cx: &mut Context<H>) -> AnyElement {
    let now = H::now();
    let others: Vec<Id> = g.playing.iter().copied().filter(|u| *u != app.me().id).collect();
    div()
        .p(z(16.))
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .mb(z(8.))
                .child(div().mr(z(8.)).child(game_thumb(a.image.clone(), 24.)))
                .child(div().flex_1().min_w_0().child(section_text(a.name.clone(), true)))
                .when_some(a.start, |d, st| {
                    d.child(
                        div()
                            .flex_none()
                            .text_size(z(14.))
                            .line_height(z(18.))
                            .text_color(c(Palette::TEXT_MUTED))
                            .child(H::elapsed(st, now)),
                    )
                }),
        )
        .child(
            div()
                .relative()
                .w_full()
                .h(z(165.))
                .rounded(z(12.))
                .bg(c(tok(idx::BLACK)))
                .overflow_hidden()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(z(12.))
                        .bg(c(tok(idx::OPACITY_BLACK_60)))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .child(party_pile(app, &others))
                        .child(
                            div().mt(z(8.)).child(
                                H::mana_button(("now-embedded-join", voice.0), phoenix_i18n::t!("profile.voice_join"), true, false).on_click(
                                    cx.listener(move |a, _, _, cx| {
                                        cx.stop_propagation();
                                        a.select_channel(voice, cx);
                                    }),
                                ),
                            ),
                        ),
                ),
        )
        .into_any_element()
}

fn twitch_section<H: FriendsHost>(app: &H, user: Id, s: &phoenix_backend::types::presence::Activity) -> AnyElement {
    let u = app.known_user(user);
    div()
        .p(z(16.))
        .flex()
        .flex_col()
        .gap(z(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(12.))
                .child(avatar(u, 32.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(section_text(u.map(|u| u.display_name.clone()).unwrap_or_default(), true))
                        .child(section_text(s.details.clone().unwrap_or(s.name.clone()), false)),
                )
                .child(
                    div()
                        .h(z(16.))
                        .px(z(8.))
                        .rounded_full()
                        .bg(c(tok(idx::STATUS_DANGER)))
                        .flex()
                        .items_center()
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::white())
                        .child(phoenix_i18n::t!("voice.live")),
                ),
        )
        .child(
            div()
                .w_full()
                .h(z(165.))
                .rounded(z(8.))
                .overflow_hidden()
                .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
                .flex()
                .items_center()
                .justify_center()
                .when_some(s.image.clone(), |d, url| d.child(gpui::img(url).size_full().object_fit(gpui::ObjectFit::Cover))),
        )
        .into_any_element()
}

fn voice_section<H: FriendsHost>(app: &H, voice: Id, cx: &mut Context<H>) -> AnyElement {
    let ch = app.channel(voice);
    let guild = ch.and_then(|c| c.guild).and_then(|g| app.guild(g));
    let guild_id = guild.map(|g| g.id);
    let mut members: Vec<Id> = ch.map(|c| c.voice_users.clone()).unwrap_or_default();
    members.sort_by_key(|u| !app.nav().relationships.iter().any(|r| r.user == *u && r.kind == RelationshipKind::Friend));
    let icon_box = match guild.map(|g| &g.icon) {
        Some(phoenix_model::ImageRef::Url(url)) => gpui::img(url.clone()).size(z(32.)).rounded_full().into_any_element(),
        _ => {
            let acr = guild.map(|g| g.acronym.clone()).unwrap_or_default();
            let size = [14., 14., 12., 12., 10., 8., 6.].get(acr.chars().count()).copied().unwrap_or(6.);
            div()
                .size(z(32.))
                .rounded_full()
                .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .text_size(z(size))
                .text_color(gpui::white())
                .child(acr)
                .into_any_element()
        }
    };
    let assets = phoenix_ui_kit::a11y::named(div().id(("active-voice-guild", voice.0)), gpui::Role::Button, || guild.map(|g| g.name.clone()).unwrap_or_default())
        .size(z(32.))
        .flex_none()
        .relative()
        .cursor_pointer()
        .on_click(cx.listener(move |a, _, _, cx| {
            cx.stop_propagation();
            a.select_guild(guild_id, cx);
        }))
        .child(icon_box)
        .child(
            div()
                .absolute()
                .bottom(z(-2.))
                .right(z(-2.))
                .size(z(16.))
                .rounded_full()
                .bg(c(Palette::BG_TERTIARY))
                .flex()
                .items_center()
                .justify_center()
                .child(gpui::svg().path(phoenix_theme::icons::path("speaker")).size(z(10.)).text_color(c(tok(idx::TEXT_DEFAULT)))),
        );
    let group: SharedString = format!("active-voice-{}", voice.0).into();
    div()
        .p(z(16.))
        .flex()
        .items_center()
        .gap(z(12.))
        .child(assets)
        .child(
            phoenix_ui_kit::a11y::named(div().id(("active-voice-join", voice.0)), gpui::Role::Button, || format!("{}, {}", guild.map(|g| g.name.as_ref()).unwrap_or_default(), ch.map(|c| c.name.as_ref()).unwrap_or_default()).into())
                .group(group.clone())
                .flex_1()
                .min_w_0()
                .cursor_pointer()
                .on_click(cx.listener(move |a, _, _, cx| {
                    cx.stop_propagation();
                    a.select_channel(voice, cx);
                }))
                .child(section_text(guild.map(|g| g.name.clone()).unwrap_or_default(), true).group_hover(group.clone(), |s| s.underline()))
                .child(section_text(ch.map(|c| c.name.clone()).unwrap_or_default(), false).group_hover(group, |s| s.underline())),
        )
        .child(party_pile(app, &members))
        .into_any_element()
}

fn hover_text_fade(el: gpui::Div, key: u64) -> AnyElement {
    use gpui::PresentTransitionExt;
    let state = phoenix_ui_kit::hover::state(key);
    let on = state.is_some_and(|s| s.0);
    let (from, to) = if on { (0., 1.) } else { (1., 0.) };
    let ms = phoenix_base::prefs::motion(HOVER_TEXT_MS);
    let t = state
        .filter(|(_, at)| at.elapsed() < ms)
        .map(|(_, at)| gpui::Transition::ease(ms, gpui::CubicBezier(0.25, 0.1, 0.25, 1.)).start(at).opacity(from, to));
    el.opacity(to).present_transition(gpui::ElementId::NamedInteger("active-stream-hover-pt".into(), key), t).into_any_element()
}

fn go_live_section<H: FriendsHost>(app: &H, owner: Id, cx: &mut Context<H>) -> AnyElement {
    let u = app.known_user(owner);
    let key = app.stream_key_in(owner);
    if let Some(k) = key.clone() {
        app.fetch_stream_preview(k, cx);
    }
    let url = key.as_deref().and_then(H::stream_preview_url);
    let loading = key.as_deref().is_some_and(H::stream_preview_loading);
    let own = owner == app.me().id;
    let watching = key.as_deref().is_some_and(H::watching_stream);
    let action: SharedString = phoenix_i18n::t!(stream_action(own, watching));
    let allowed = key.as_deref().is_some_and(|k| app.stream_preview_allowed(k));
    let hover_key = phoenix_ui_kit::hover::key(("active-stream-hover", owner.0));
    let empty = if loading {
        div().absolute().inset_0().flex().items_center().justify_center().child(phoenix_ui_kit::spinner::spinner()).into_any_element()
    } else {
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(z(10.))
            .child(
                div()
                    .w(gpui::relative(0.8))
                    .h(gpui::relative(0.6))
                    .flex()
                    .justify_center()
                    .child(gpui::img(H::stream_empty_preview(phoenix_theme::is_light())).h_full().object_fit(gpui::ObjectFit::Contain)),
            )
            .child(
                div()
                    .text_size(z(14.))
                    .line_height(z(18.))
                    .text_color(c(tok(idx::TEXT_DEFAULT)))
                    .text_center()
                    .child(if allowed { phoenix_i18n::t!("friends.now_stream_started") } else { phoenix_i18n::t!("friends.now_no_permission") }),
            )
            .into_any_element()
    };
    let watch_key = key.clone();
    div()
        .p(z(16.))
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(12.))
                .child(avatar(u, 32.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(section_text(u.map(|u| u.display_name.clone()).unwrap_or_default(), true))
                        .child(section_text(phoenix_i18n::t!("friends.now_sharing_screen"), false)),
                )
                .child(
                    div()
                        .h(z(16.))
                        .px(z(8.))
                        .rounded_full()
                        .bg(c(tok(idx::BACKGROUND_FEEDBACK_NOTIFICATION)))
                        .flex()
                        .items_center()
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::white())
                        .child(phoenix_i18n::t!("voice.live")),
                ),
        )
        .child(
            phoenix_ui_kit::a11y::named(phoenix_ui_kit::hover::track(div().id(("active-stream-preview", owner.0)), hover_key), gpui::Role::Button, || action.clone())
                .relative()
                .mt(z(12.))
                .w_full()
                .h(z(165.))
                .rounded(z(8.))
                .overflow_hidden()
                .bg(c(tok(idx::BACKGROUND_MOD_NORMAL)))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_click(cx.listener(move |a, _, _, cx| {
                    cx.stop_propagation();
                    if !own && let Some(k) = watch_key.clone() {
                        a.watch_stream_from_sidebar(k, cx);
                    }
                }))
                .child(match url {
                    Some(url) => gpui::img(url).size_full().object_fit(gpui::ObjectFit::Contain).into_any_element(),
                    None => empty,
                })
                .child(
                    div()
                        .absolute()
                        .px(z(16.))
                        .py(z(7.))
                        .rounded(z(24.))
                        .bg(c(tok(idx::OPACITY_BLACK_60)))
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(tok(idx::TEXT_OVERLAY_LIGHT)))
                        .child(action)
                        .map(|d| hover_text_fade(d, hover_key)),
                ),
        )
        .into_any_element()
}
