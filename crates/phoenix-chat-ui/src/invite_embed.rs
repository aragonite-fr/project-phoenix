use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
    time::Instant,
};

use gpui::{
    AnyElement, App, Context, Entity, FontWeight, ImageSource, ParentElement, RenderImage, SharedString,
    Styled, div, img, prelude::*,
};
use phoenix_backend::types::{
    guide::ProfileGame,
    home::{InviteKind, InvitePreview, NavReply, NavRequest},
};
use phoenix_backend::backend::Backend as _;
use phoenix_model::{Id, ImageRef};
use phoenix_theme::{generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button_sm};

use crate::invite_kit::*;

pub trait InviteHost: crate::host::ChatHost {
    fn refresh_invite(&self, needle: &str);
    fn invite_accept(&mut self, code: String, guild: Option<Id>, channel: Option<Id>, cx: &mut Context<Self>);
    fn invite_goto(&mut self, guild: Id, channel: Option<Id>, cx: &mut Context<Self>);
    fn invite_open_dm(&mut self, user: Id, cx: &mut Context<Self>);
    fn invite_is_friend(&self, user: Id) -> bool;
    fn invite_group_members(&self, channel: Id) -> Option<Vec<Id>>;
    fn invite_select_channel(&mut self, channel: Id, cx: &mut Context<Self>);
    fn invite_voice_user_row(&self, entity: &Entity<Self>, user: Id) -> AnyElement;
    fn invite_rsvped(event: Id) -> bool;
    fn invite_toggle_rsvp(&mut self, guild: Id, event: Id, cx: &mut Context<Self>);
}

#[derive(Clone)]
enum State {
    Resolving,
    Ready(Rc<InvitePreview>),
    Invalid,
    Failed(Instant, u32),
}

const COLLAPSE_AT: f32 = 292.;

thread_local! {
    static MEASURED: RefCell<HashMap<String, f32>> = RefCell::new(HashMap::new());
    static EXPANDED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    static CACHE: RefCell<HashMap<InviteLink, State>> = RefCell::new(HashMap::new());
    static BANNERS: RefCell<HashMap<u32, Arc<RenderImage>>> = RefCell::new(HashMap::new());
}

fn ensure<H: InviteHost>(app: &H, entity: &Entity<H>, link: &InviteLink, cx: &App) -> State {
    let current = CACHE.with(|c| c.borrow().get(link).cloned());
    let attempt = match &current {
        Some(State::Failed(t, n)) if t.elapsed() >= retry_delay(*n) => n + 1,
        Some(s) => return s.clone(),
        None => 0,
    };
    CACHE.with(|c| c.borrow_mut().insert(link.clone(), State::Resolving));
    let req = match link.event {
        Some(e) => NavRequest::FetchInviteEvent(link.code.clone(), e),
        None => NavRequest::FetchInvite(link.code.clone()),
    };
    let fut = app.backend().nav(req);
    let key = link.clone();
    let code = link.code.clone();
    let entity = entity.clone();
    cx.spawn(async move |cx| {
        let st = match fut.await {
            Ok(NavReply::Invite(p)) => State::Ready(Rc::new(*p)),
            Ok(_) => State::Invalid,
            Err(e) if e.0.starts_with("HTTP 4") && !e.0.starts_with("HTTP 429") => State::Invalid,
            Err(_) => State::Failed(Instant::now(), attempt),
        };
        let retry = matches!(st, State::Failed(..)).then(|| retry_delay(attempt));
        cx.update(|cx| {
            if let State::Ready(p) = &st
                && let Some(ImageRef::Url(u)) = &p.guild_icon
            {
                let e = entity.clone();
                let code = code.clone();
                crate::avatar_color::ensure_with(u, cx, move |cx| {
                    e.update(cx, |a, cx| {
                        a.refresh_invite(&code);
                        cx.notify();
                    })
                });
            }
            CACHE.with(|c| c.borrow_mut().insert(key, st));
            entity.update(cx, |a, cx| {
                a.refresh_invite(&code);
                cx.notify();
            });
        });
        if let Some(d) = retry {
            cx.background_executor().timer(d).await;
            cx.update(|cx| {
                entity.update(cx, |a, cx| {
                    a.refresh_invite(&code);
                    cx.notify();
                })
            });
        }
    })
    .detach();
    State::Resolving
}

pub fn render<H: InviteHost>(
    app: &H,
    entity: &Entity<H>,
    author: Id,
    content: &str,
    cx: &App,
) -> Vec<AnyElement> {
    if !content.contains("discord") {
        return Vec::new();
    }
    links(content)
        .into_iter()
        .enumerate()
        .map(|(i, l)| {
            let own = author == app.me().id;
            let el = match ensure(app, entity, &l, cx) {
                State::Resolving | State::Failed(..) => resolving(),
                State::Invalid => invalid(own),
                State::Ready(p) => card(app, entity, &p, own),
            };
            if i == 0 { el } else { div().mt(z(2.)).child(el).into_any_element() }
        })
        .collect()
}

fn card<H: InviteHost>(
    app: &H,
    entity: &Entity<H>,
    p: &Rc<InvitePreview>,
    own: bool,
) -> AnyElement {
    match p.kind {
        InviteKind::GroupDm => group_card(app, entity, p, own),
        InviteKind::Friend => friend_card(app, entity, p, own),
        InviteKind::Guild if p.guild.is_none() => invalid(own),
        InviteKind::Guild if p.target_type == Some(1) && p.target_user.is_some() => {
            match crate::invite_cards::visible_voice_channel(app, p) {
                Some(ch) => crate::invite_cards::voice_list_card(app, entity, ch),
                None => crate::invite_cards::stream_card(app, entity, p),
            }
        }
        InviteKind::Guild if p.event.as_ref().is_some_and(|e| e.status < 3) => match &p.event {
            Some(e) => crate::invite_cards::event_card(app, entity, p, e),
            None => invalid(own),
        },
        InviteKind::Guild if crate::invite_cards::visible_voice_channel(app, p).is_some() => {
            match crate::invite_cards::visible_voice_channel(app, p) {
                Some(ch) => crate::invite_cards::voice_list_card(app, entity, ch),
                None => invalid(own),
            }
        }
        InviteKind::Guild
            if p.features.iter().any(|f| f == "HUB") || is_voice_or_thread(p.channel_type) =>
        {
            legacy_guild_card(app, entity, p, own)
        }
        InviteKind::Guild => profile_card(app, entity, p),
    }
}

pub fn accept_click<H: InviteHost>(
    entity: &Entity<H>,
    code: SharedString,
    guild: Option<Id>,
    channel: Option<Id>,
) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut App) + 'static {
    let entity = entity.clone();
    move |_, _, cx| {
        let code = code.to_string();
        entity.update(cx, |a, cx| a.invite_accept(code, guild, channel, cx));
    }
}

fn goto_click<H: InviteHost>(
    entity: &Entity<H>,
    guild: Id,
    channel: Option<Id>,
) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut App) + 'static {
    let entity = entity.clone();
    move |_, _, cx| entity.update(cx, |a, cx| a.invite_goto(guild, channel, cx))
}

fn banner_color(p: &InvitePreview, profile_brand: Option<u32>) -> u32 {
    if let Some(b) = profile_brand {
        return b;
    }
    let default = phoenix_theme::resolve(tok(idx::GUILD_PROFILE_BANNER_BACKGROUND_DEFAULT)) >> 8;
    match &p.guild_icon {
        Some(ImageRef::Url(u)) => crate::avatar_color::get(u).unwrap_or(default),
        _ => default,
    }
}

fn baked_banner(base: u32) -> Arc<RenderImage> {
    if let Some(b) = BANNERS.with(|m| m.borrow().get(&base).cloned()) {
        return b;
    }
    let light = phoenix_ui_kit::color::lab_shift(base, 18. * 1.75);
    let (w, h) = (300u32 * 2, 72u32 * 2);
    let mut out = image::RgbaImage::new(w, h);
    for (x, y, px) in out.enumerate_pixels_mut() {
        let [r, g, b] = radial_banner_pixel(
            base,
            light,
            (x as f32 + 0.5) / w as f32,
            (y as f32 + 0.5) / h as f32,
        );
        *px = image::Rgba([b, g, r, 255]);
    }
    let arc = Arc::new(RenderImage::new(vec![image::Frame::new(out)]));
    BANNERS.with(|m| m.borrow_mut().insert(base, arc.clone()));
    arc
}

fn game_icon(guild: u64, g: &ProfileGame, tip: bool) -> gpui::Stateful<gpui::Div> {
    use phoenix_ui_kit::tooltip::Tipped as _;
    let el = div()
        .id(SharedString::from(format!("invite-game-{guild}-{}", g.id)))
        .relative()
        .size(z(26.))
        .flex_none()
        .child(
            div()
                .size_full()
                .rounded(z(4.))
                .border_1()
                .border_color(tk(idx::BORDER_MUTED))
                .overflow_hidden()
                .when_some(g.icon.clone(), |d, u| {
                    d.child(img(ImageSource::from(SharedString::from(u))).size_full().object_fit(gpui::ObjectFit::Contain))
                }),
        )
        .when(g.high, |d| {
            d.child(
                div()
                    .absolute()
                    .top(z(-4.))
                    .right(z(-4.))
                    .size(z(14.))
                    .rounded_full()
                    .bg(tk(idx::BACKGROUND_SURFACE_HIGHEST))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(gpui::svg().path(phoenix_theme::icons::path("picker/fire")).size(z(10.)).text_color(tk(idx::ORANGE_330))),
            )
        });
    if tip { el.tip(SharedString::from(g.name.clone())) } else { el }
}

fn games_row(guild: u64, games: &[ProfileGame]) -> Option<AnyElement> {
    let first = games.first()?;
    let row = div().w_full().flex().gap(z(4.));
    if games.len() == 1 {
        return Some(
            row.child(
                div()
                    .flex()
                    .items_center()
                    .gap(z(8.))
                    .child(game_icon(guild, first, false))
                    .child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_DEFAULT).child(SharedString::from(first.name.clone()))),
            )
            .into_any_element(),
        );
    }
    let (shown, extra) = games_layout(games.len());
    let row = row.children(games[..shown].iter().map(|g| game_icon(guild, g, true)));
    let row = match (extra, games.get(5)) {
        (Some(n), Some(last)) => {
            use phoenix_ui_kit::tooltip::Tipped as _;
            let names: Vec<String> = games[5..].iter().map(|g| g.name.clone()).collect();
            row.child(
                game_icon(guild, last, false)
                    .child(div().absolute().inset_0().rounded(z(4.)).bg(tk(idx::BACKGROUND_SCRIM)))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(text(12., 16., FontWeight::NORMAL, idx::TEXT_OVERLAY_LIGHT).child(format!("+{n}"))),
                    )
                    .tip(SharedString::from(names.join("\n"))),
            )
        }
        _ => row,
    };
    Some(row.into_any_element())
}

fn profile_card<H: InviteHost>(
    app: &H,
    entity: &Entity<H>,
    p: &Rc<InvitePreview>,
) -> AnyElement {
    let Some(gid) = p.guild else {
        return invalid(false);
    };
    let prof = p.profile.clone().unwrap_or_default();
    let (online, members) = if p.profile.is_some() {
        (prof.online_count, prof.member_count)
    } else {
        (u64::from(p.online), u64::from(p.members))
    };
    let features: &[String] = if p.profile.is_some() {
        &prof.features
    } else {
        &p.features
    };
    let discoverable = features.iter().any(|f| f == "DISCOVERABLE");
    let custom_banner = prof.custom_banner_hash.clone().filter(|_| discoverable);
    let banner: AnyElement = match custom_banner {
        Some(h) => img(ImageSource::from(SharedString::from(format!(
            "https://cdn.discordapp.com/discovery-splashes/{}/{h}.jpg?size=512",
            gid.0
        ))))
        .size_full()
        .rounded_t(z(15.))
        .object_fit(gpui::ObjectFit::Cover)
        .into_any_element(),
        None => img(ImageSource::Render(baked_banner(banner_color(
            p,
            prof.brand_color_primary.as_deref().and_then(parse_hex),
        ))))
        .size_full()
        .rounded_t(z(15.))
        .into_any_element(),
    };
    let tag = prof.tag.clone().map(|tag| {
        div()
            .flex_none()
            .h(z(16.))
            .px(z(4.))
            .rounded(z(4.))
            .bg(tk(idx::BACKGROUND_MOD_STRONG))
            .flex()
            .items_center()
            .gap(z(2.))
            .when_some(prof.badge_hash.clone(), |d, h| {
                d.child(
                    img(SharedString::from(format!(
                        "https://cdn.discordapp.com/guild-tag-badges/{}/{h}.png?size=16",
                        gid.0
                    )))
                    .size(z(14.)),
                )
            })
            .child(text(12., 16., FontWeight::SEMIBOLD, idx::TEXT_DEFAULT).child(tag))
    });
    let subtle = |s: SharedString| text(14., 18., FontWeight::NORMAL, idx::TEXT_SUBTLE).child(s);
    let count = |on: bool, s: SharedString| {
        div()
            .flex()
            .items_center()
            .gap(z(4.))
            .child(dot(on))
            .child(text(14., 18., FontWeight::NORMAL, idx::TEXT_SUBTLE).child(phoenix_ui_kit::bidi::words(s)))
    };
    let member = app.guilds().iter().any(|g| g.id == gid);
    let gated = features
        .iter()
        .any(|f| f == "MEMBER_VERIFICATION_GATE_ENABLED")
        && features
            .iter()
            .any(|f| f == "MEMBER_VERIFICATION_MANUAL_APPROVAL");
    let cta = if member {
        button_sm(
            ("invite-goto", gid.0),
            phoenix_i18n::t!("invite.card.go_to_server"),
            BtnKind::Active,
        )
        .on_click(goto_click(entity, gid, p.channel_id))
    } else {
        let label = if gated {
            phoenix_i18n::t!("invite.card.apply")
        } else {
            phoenix_i18n::t!("invite.card.join")
        };
        button_sm(("invite-join", gid.0), label, BtnKind::Active).on_click(accept_click(
            entity,
            p.code.clone(),
            Some(gid),
            p.channel_id,
        ))
    };
    let has_body = !prof.description.is_empty() || !prof.traits.is_empty() || !prof.games.is_empty();
    let games = games_row(gid.0, &prof.games);
    let mut traits = div().flex().flex_wrap().items_center().gap(z(4.));
    for tr in &prof.traits {
        traits = traits.child(
            div()
                .max_w(z(266.))
                .py(z(4.))
                .px(z(8.))
                .rounded(z(16.))
                .border_1()
                .border_color(tk(idx::BORDER_SUBTLE))
                .flex()
                .items_center()
                .gap(z(4.))
                .when_some(tr.emoji.token(), |d, t| {
                    d.child(phoenix_media::emoji::emoji_element(&t, 16.))
                })
                .child(
                    text(14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT)
                        .min_w_0()
                        .text_ellipsis()
                        .child(SharedString::from(tr.label.clone())),
                ),
        );
    }
    let name = p.guild_name.clone();
    let key = p.code.to_string();
    let measured = MEASURED.with(|m| m.borrow().get(&key).copied());
    let collapsible = measured.is_some_and(|h| h > COLLAPSE_AT);
    let expanded = EXPANDED.with(|e| e.borrow().contains(&key));
    let probe_key = key.clone();
    let probe_entity = entity.clone();
    let probe = gpui::canvas(
        move |bounds, _, cx| {
            let h = (f32::from(bounds.size.height) / phoenix_theme::zoom()).round();
            let changed = MEASURED.with(|m| m.borrow_mut().insert(probe_key.clone(), h)) != Some(h);
            if changed {
                let e = probe_entity.clone();
                let k = probe_key.clone();
                cx.defer(move |cx| {
                    e.update(cx, |a, cx| {
                        a.refresh_invite(&k);
                        cx.notify();
                    })
                });
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full();
    let content = div()
        .relative()
        .w_full()
        .flex_none()
        .flex()
        .flex_col()
        .child(probe)
        .child(
            div()
                .h(z(72.))
                .w_full()
                .flex_none()
                .rounded_t(z(15.))
                .overflow_hidden()
                .child(banner),
        )
        .child(
            div().mt(z(-34.)).px(z(16.)).child(
                div()
                    .size(z(70.))
                    .rounded(z(70. * 0.3))
                    .bg(tk(idx::BACKGROUND_SURFACE_HIGHEST))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(guild_icon(p, 64., 64. * 0.3, 14.)),
            ),
        )
        .child(
            div()
                .my(z(8.))
                .px(z(16.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(z(4.))
                        .child(
                            text(16., 20., FontWeight::SEMIBOLD, idx::TEXT_STRONG)
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(phoenix_ui_kit::emoji_text::label(name, 16.)),
                        )
                        .when(features.iter().any(|f| f == "VERIFIED"), |d| d.child(verified_badge()))
                        .children(tag),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_x(z(8.))
                        .child(count(
                            true,
                            phoenix_i18n::t!("invite.card.online", n = grouped(online)),
                        ))
                        .child(count(false, members_label(members))),
                )
                .child(subtle(established(gid))),
        )
        .map(|d| {
            if has_body {
                d.child(
                    div()
                        .mb(z(16.))
                        .px(z(16.))
                        .flex()
                        .flex_col()
                        .gap(z(16.))
                        .when(!prof.description.is_empty(), |d| {
                            d.child(subtle(prof.description.clone().into()))
                        })
                        .children(games)
                        .when(!prof.traits.is_empty(), |d| d.child(traits)),
                )
            } else {
                d.child(div().h(z(8.)))
            }
        });
    let button_row = div()
        .w_full()
        .px(z(16.))
        .pb(z(16.))
        .flex()
        .child(cta.flex_1().min_w(z(60.)));
    let card = div()
        .id(("invite-profile", gid.0))
        .mt(z(2.))
        .w(z(302.))
        .flex_none()
        .relative()
        .rounded(z(16.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(content);
    let Some(h) = measured.filter(|_| collapsible) else {
        return card.child(button_row).into_any_element();
    };
    let footer = div()
        .absolute()
        .bottom_0()
        .left_0()
        .right_0()
        .when(!expanded, |d| {
            d.child(div().h(z(48.)).w_full().bg(gpui::linear_gradient(
                0.,
                gpui::linear_color_stop(tk(idx::BACKGROUND_SURFACE_HIGH), 0.),
                gpui::linear_color_stop(tk(idx::BACKGROUND_SURFACE_HIGH).opacity(0.), 1.),
            )))
        })
        .child(
            div()
                .rounded_b(z(15.))
                .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
                .when(!expanded, |d| d.pt(z(8.)))
                .child(button_row),
        );
    let toggle_key = key.clone();
    let toggle = entity.clone();
    if expanded {
        card.h(z(h + 36. + 48.))
            .child(
                div().mx(z(16.)).child(
                    button_sm(("invite-hide", gid.0), phoenix_i18n::t!("invite.card.hide_details"), BtnKind::Secondary)
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .on_click(move |_, _, cx| {
                            EXPANDED.with(|e| e.borrow_mut().remove(&toggle_key));
                            toggle.update(cx, |a, cx| {
                                a.refresh_invite(&toggle_key);
                                cx.notify();
                            });
                        }),
                ),
            )
            .child(footer)
            .into_any_element()
    } else {
        phoenix_ui_kit::a11y::named(card, gpui::Role::Button, || p.guild_name.clone())
            .h(z(COLLAPSE_AT))
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                EXPANDED.with(|e| e.borrow_mut().insert(toggle_key.clone()));
                toggle.update(cx, |a, cx| {
                    a.refresh_invite(&toggle_key);
                    cx.notify();
                });
            })
            .child(footer)
            .into_any_element()
    }
}

fn legacy_guild_card<H: InviteHost>(
    app: &H,
    entity: &Entity<H>,
    p: &Rc<InvitePreview>,
    own: bool,
) -> AnyElement {
    let Some(gid) = p.guild else {
        return invalid(own);
    };
    let voice = is_voice_or_thread(p.channel_type);
    let stage = p.channel_type == Some(13);
    let hub = p.features.iter().any(|f| f == "HUB");
    let head = match (voice, hub, own, stage) {
        (true, _, true, true) => phoenix_i18n::t!("invite.card.sent_stage"),
        (true, _, true, false) => phoenix_i18n::t!("invite.card.sent_voice"),
        (true, _, false, true) => phoenix_i18n::t!("invite.card.invited_stage"),
        (true, _, false, false) => phoenix_i18n::t!("invite.card.invited_voice"),
        (false, true, true, _) => phoenix_i18n::t!("invite.card.sent_hub"),
        (false, true, false, _) => phoenix_i18n::t!("invite.card.invited_hub"),
        (false, false, true, _) => phoenix_i18n::t!("invite.card.sent_server"),
        (false, false, false, _) => phoenix_i18n::t!("invite.card.invited_server"),
    };
    let member = app.guilds().iter().any(|g| g.id == gid);
    let detail_text = |s: SharedString| {
        text(14., 16., FontWeight::NORMAL, idx::INTERACTIVE_TEXT_DEFAULT)
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(s)
    };
    let channel_line = |icon: &'static str| {
        div()
            .flex()
            .items_center()
            .child(
                gpui::svg()
                    .path(phoenix_theme::icons::path(icon))
                    .size(z(16.))
                    .flex_none()
                    .text_color(tk(idx::TEXT_MUTED)),
            )
            .child(
                detail_text(p.channel_name.clone().unwrap_or_default())
                    .ml(z(4.))
                    .flex_1()
                    .min_w_0(),
            )
            .into_any_element()
    };
    let detail: Option<AnyElement> = if voice {
        Some(channel_line(if stage { "stage" } else { "speaker" }))
    } else if p.members >= 5 || p.online > 0 {
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(z(12.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(dot(true).mr(z(4.)))
                        .child(detail_text(phoenix_i18n::t!(
                            "invite.card.online",
                            n = grouped(u64::from(p.online))
                        ))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(dot(false).mr(z(4.)))
                        .child(detail_text(members_label(u64::from(p.members)))),
                )
                .into_any_element(),
        )
    } else {
        p.channel_name.as_ref().map(|_| channel_line("hash"))
    };
    let label = if voice {
        if stage {
            phoenix_i18n::t!("invite.card.join_stage")
        } else {
            phoenix_i18n::t!("invite.card.join_voice")
        }
    } else if member {
        phoenix_i18n::t!("invite.card.joined")
    } else {
        phoenix_i18n::t!("invite.card.join")
    };
    let btn = button_sm(("invite-legacy", gid.0), label, BtnKind::Active).map(|b| {
        if member {
            b.on_click(goto_click(entity, gid, p.channel_id))
        } else {
            b.on_click(accept_click(
                entity,
                p.code.clone(),
                Some(gid),
                p.channel_id,
            ))
        }
    });
    wrapper()
        .when_some(p.splash.clone(), |d, s| {
            d.child(
                div()
                    .h(z(64.))
                    .mt(z(-16.))
                    .mx(z(-16.))
                    .mb(z(16.))
                    .rounded_t(z(7.))
                    .overflow_hidden()
                    .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
                    .child(
                        img(ImageSource::from(s))
                            .size_full()
                            .rounded_t(z(7.))
                            .object_fit(gpui::ObjectFit::Cover),
                    ),
            )
        })
        .child(title(head))
        .child(
            body()
                .child(header_line(
                    Some(guild_icon(p, 48., 12., 16.)),
                    info(
                        phoenix_ui_kit::emoji_text::label(p.guild_name.clone(), 16.),
                        detail,
                        idx::TEXT_STRONG,
                        FontWeight::SEMIBOLD,
                        2.,
                    ),
                ))
                .child(if voice {
                    div().w_full().flex().child(btn.flex_1())
                } else {
                    div().flex_none().child(btn)
                }),
        )
        .into_any_element()
}

fn group_card<H: InviteHost>(
    app: &H,
    entity: &Entity<H>,
    p: &Rc<InvitePreview>,
    own: bool,
) -> AnyElement {
    let known = p
        .channel_id
        .is_some_and(|ch| app.channel(ch).is_some());
    let head = if own {
        phoenix_i18n::t!("invite.card.sent_to")
    } else {
        phoenix_i18n::t!("invite.card.invited_to")
    };
    let name = group_name(p.channel_name.as_deref(), &p.recipients);
    let btn = if known {
        button_sm(
            ("invite-gdm", p.channel_id.map_or(0, |c| c.0)),
            phoenix_i18n::t!("invite.card.joined"),
            BtnKind::Secondary,
        )
        .opacity(0.5)
        .cursor_default()
    } else {
        button_sm(
            ("invite-gdm", p.channel_id.map_or(0, |c| c.0)),
            phoenix_i18n::t!("invite.card.join_group"),
            BtnKind::Active,
        )
        .on_click(accept_click(entity, p.code.clone(), None, p.channel_id))
    };
    let people: Vec<(Option<Id>, ImageRef, SharedString)> = match p
        .channel_id
        .filter(|_| known)
        .and_then(|ch| app.invite_group_members(ch))
    {
        Some(members) => members
            .into_iter()
            .chain(std::iter::once(app.me().id))
            .map(|u| {
                let user = app.user(u);
                (
                    Some(u),
                    user.map_or(ImageRef::Default(((u.0 >> 22) % 6) as u8), |x| x.avatar.clone()),
                    user.map(|x| x.display_name.clone()).unwrap_or_default(),
                )
            })
            .collect(),
        None => p
            .recipient_users
            .iter()
            .map(|r| {
                (
                    r.id,
                    r.avatar.clone().unwrap_or(ImageRef::Default(r.id.map_or(0, |u| ((u.0 >> 22) % 6) as u8))),
                    r.name.clone(),
                )
            })
            .collect(),
    };
    let count = if people.is_empty() { p.recipients.len() } else { people.len() };
    let detail = div()
        .flex()
        .items_center()
        .gap(z(8.))
        .child(
            text(14., 18., FontWeight::MEDIUM, idx::TEXT_MUTED)
                .when(!people.is_empty(), |d| d.cursor_pointer().hover(|s| s.underline()))
                .child(members_label(count as u64)),
        )
        .into_any_element();
    let avatars = summary_avatars(&people, 3, 32.);
    wrapper()
        .child(title(head))
        .child(
            body()
                .child(
                    header_line(
                        round_icon(p.channel_icon.as_ref(), 48.),
                        info(
                            name.into_any_element(),
                            Some(detail),
                            idx::TEXT_STRONG,
                            FontWeight::MEDIUM,
                            4.,
                        ),
                    )
                    .gap(z(12.))
                    .w_full()
                    .children(avatars),
                )
                .child(div().w_full().flex().child(btn.flex_1())),
        )
        .into_any_element()
}

pub fn summary_avatars(people: &[(Option<Id>, ImageRef, SharedString)], max: usize, size: f32) -> Option<AnyElement> {
    if people.is_empty() {
        return None;
    }
    let overflow = people.len() > max;
    let shown = if overflow { max - 1 } else { people.len().min(max) };
    let ring = size / 24.;
    let mut row = div().ml(z(4.)).flex_none().flex().items_center();
    for (k, (_, img_ref, _)) in people.iter().take(shown).enumerate() {
        let av = phoenix_ui_kit::avatar::avatar_ref(img_ref.clone(), size * phoenix_theme::zoom());
        row = row.child(if k == 0 {
            div().flex_none().size(z(size)).child(av)
        } else {
            div()
                .flex_none()
                .ml(z(-size / 4. - ring))
                .size(z(size + 2. * ring))
                .rounded_full()
                .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
                .flex()
                .items_center()
                .justify_center()
                .child(av)
        });
    }
    if overflow {
        let more = people.len() - max + 1;
        row = row.child(
            div()
                .flex_none()
                .ml(z(-size / 4. - ring))
                .p(z(ring))
                .rounded_full()
                .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
                .child(
                    div()
                        .h(z(size))
                        .min_w(z(size))
                        .px(z(10.))
                        .rounded(z(16.))
                        .bg(tk(idx::BACKGROUND_BASE_LOWEST))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            text(14., 18., FontWeight::MEDIUM, idx::INTERACTIVE_TEXT_DEFAULT)
                                .child(if more > 99 { ">99".to_owned() } else { format!("+{more}") }),
                        ),
                ),
        );
    }
    Some(row.into_any_element())
}

fn friend_card<H: InviteHost>(
    app: &H,
    entity: &Entity<H>,
    p: &Rc<InvitePreview>,
    own: bool,
) -> AnyElement {
    let Some(user) = p.inviter_id else {
        return div().into_any_element();
    };
    let friend = app.invite_is_friend(user);
    let head = if own {
        phoenix_i18n::t!("invite.card.sent_friend")
    } else {
        phoenix_i18n::t!("invite.card.got_friend")
    };
    let username = p.inviter_username.clone().unwrap_or_default();
    let btn = if friend {
        let e = entity.clone();
        button_sm(
            ("invite-friend", user.0),
            phoenix_i18n::t!("invite.card.send_message"),
            BtnKind::Secondary,
        )
        .on_click(move |_, _, cx| e.update(cx, |a, cx| a.invite_open_dm(user, cx)))
    } else if own {
        button_sm(
            ("invite-friend", user.0),
            phoenix_i18n::t!("invite.card.add_friend"),
            BtnKind::Secondary,
        )
        .opacity(0.5)
        .cursor_default()
    } else {
        button_sm(
            ("invite-friend", user.0),
            phoenix_i18n::t!("invite.card.add_friend"),
            BtnKind::Active,
        )
        .on_click(accept_click(entity, p.code.clone(), None, None))
    };
    let avatar = Some(phoenix_ui_kit::avatar::avatar_ref(
        p.inviter_avatar
            .clone()
            .unwrap_or(ImageRef::Default(((user.0 >> 22) % 6) as u8)),
        48. * phoenix_theme::zoom(),
    ));
    wrapper()
        .child(title(head))
        .child(
            body()
                .child(header_line(
                    avatar,
                    info(
                        username.clone().into_any_element(),
                        Some(
                            text(14., 16., FontWeight::NORMAL, idx::INTERACTIVE_TEXT_DEFAULT)
                                .child(username)
                                .into_any_element(),
                        ),
                        idx::TEXT_STRONG,
                        FontWeight::SEMIBOLD,
                        2.,
                    ),
                ))
                .child(div().flex_none().child(btn)),
        )
        .into_any_element()
}
