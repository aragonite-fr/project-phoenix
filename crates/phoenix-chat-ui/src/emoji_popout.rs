use std::cell::RefCell;

use gpui::{
    Anchor, AnchoredPositionMode, AnyElement, App, Context, ElementId, Entity, FontWeight, ImageSource, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, anchored, deferred, div, img, point, prelude::FluentBuilder,
};

use phoenix_backend::backend::Backend as _;
use phoenix_model::Id;
use phoenix_text::emoji::CustomEmoji;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button_sm};

use crate::popout_host::PopoutHost;

#[derive(Clone, Debug, PartialEq)]
pub struct SourceGuild {
    pub id: u64,
    pub name: SharedString,
    pub icon: Option<SharedString>,
    pub discoverable: bool,
    pub presence: Option<u64>,
    pub emojis: Vec<CustomEmoji>,
    pub stickers: Vec<phoenix_backend::types::pickers::StickerData>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Guild(SourceGuild),
    Application(SharedString),
    Pack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cta {
    GetPremium,
    JoinGuild,
    Unavailable,
}

#[derive(Clone)]
struct Open {
    key: SharedString,
    token: SharedString,
    name: SharedString,
    custom: Option<CustomEmoji>,
    loading: bool,
    source: Option<Source>,
    joined: bool,
    from_current: bool,
    premium: bool,
    more: bool,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

pub fn is_open(key: &str) -> bool {
    OPEN.with_borrow(|o| o.as_ref().is_some_and(|o| o.key.as_ref() == key))
}

pub fn close() -> bool {
    let sticker = crate::sticker_popout::close();
    OPEN.with_borrow_mut(|o| o.take().is_some()) || sticker
}

pub fn parse_source(v: &serde_json::Value) -> Option<Source> {
    match v.get("type")?.as_str()? {
        "GUILD" => parse_guild(v.get("guild")?).map(Source::Guild),
        "APPLICATION" => Some(Source::Application(v.get("application")?.get("name")?.as_str()?.to_owned().into())),
        "PACK" => Some(Source::Pack),
        _ => None,
    }
}

pub fn parse_guild(g: &serde_json::Value) -> Option<SourceGuild> {
    let id: u64 = g.get("id")?.as_str()?.parse().ok()?;
    let icon = g.get("icon").and_then(|i| i.as_str()).map(|h| SharedString::from(format!("https://cdn.discordapp.com/icons/{id}/{h}.webp?size=64")));
    let discoverable = g.get("features").and_then(|f| f.as_array()).is_some_and(|f| f.iter().any(|x| x.as_str() == Some("DISCOVERABLE")));
    let list = |k: &str| g.get(k).and_then(|e| e.as_array()).cloned().unwrap_or_default();
    let emojis = list("emojis")
        .iter()
        .filter_map(|e| {
            Some(CustomEmoji {
                name: e.get("name")?.as_str()?.to_owned().into(),
                id: e.get("id")?.as_str()?.parse().ok()?,
                animated: e.get("animated").and_then(|x| x.as_bool()).unwrap_or(false),
            })
        })
        .collect();
    let stickers = list("stickers").iter().filter_map(crate::sticker_popout::parse_sticker).collect();
    Some(SourceGuild {
        id,
        name: g.get("name")?.as_str()?.to_owned().into(),
        icon,
        discoverable,
        presence: g.get("approximate_presence_count").and_then(|p| p.as_u64()),
        emojis,
        stickers,
    })
}

pub fn cta(premium: bool, joined: bool, discoverable: bool) -> Cta {
    let joinable = !joined && discoverable;
    if premium && joinable {
        Cta::JoinGuild
    } else if !premium && (joined || joinable) {
        Cta::GetPremium
    } else {
        Cta::Unavailable
    }
}

pub fn description(premium: bool, joined: bool, from_current: bool, discoverable: bool) -> SharedString {
    match (premium, joined) {
        (true, true) if from_current => phoenix_i18n::t!("emoji.popout.desc_current_premium"),
        (true, true) => phoenix_i18n::t!("emoji.popout.desc_joined_premium"),
        (true, false) if discoverable => phoenix_i18n::t!("emoji.popout.desc_join"),
        (true, false) => phoenix_i18n::t!("emoji.popout.desc_private"),
        (false, true) if from_current => phoenix_i18n::t!("emoji.popout.desc_current"),
        (false, true) => phoenix_i18n::t!("emoji.popout.desc_joined"),
        (false, false) if discoverable => phoenix_i18n::t!("emoji.popout.desc_join_nitro"),
        (false, false) => phoenix_i18n::t!("emoji.popout.desc_private"),
    }
}

fn joined_guild<H: PopoutHost>(app: &H, emoji: u64) -> Option<Id> {
    app.guilds().iter().map(|g| g.id).find(|g| app.backend().guild_emojis(*g).iter().any(|e| e.id.0 == emoji))
}

pub fn local_source<H: PopoutHost>(app: &H, gid: Id) -> Option<SourceGuild> {
    let g = app.guilds().iter().find(|g| g.id == gid)?;
    Some(SourceGuild {
        id: gid.0,
        name: g.name.clone(),
        icon: match &g.icon {
            phoenix_model::ImageRef::Url(u) => Some(u.clone()),
            phoenix_model::ImageRef::Default(_) => None,
        },
        discoverable: g.discoverable,
        presence: None,
        emojis: Vec::new(),
        stickers: Vec::new(),
    })
}

pub fn toggle<H: PopoutHost>(app: &mut H, key: SharedString, token: SharedString, cx: &mut Context<H>) {
    if is_open(&key) {
        close();
        cx.notify();
        return;
    }
    let custom = phoenix_text::emoji::parse_custom(&token);
    let name = phoenix_ui_kit::emoji_text::emoji_tip(&token);
    let premium = app.backend().has_premium();
    let current = app.selected_guild();
    let mut st = Open { key: key.clone(), token, name, custom: custom.clone(), loading: false, source: None, joined: false, from_current: false, premium, more: false };
    if let Some(e) = &custom {
        let joined = joined_guild(app, e.id);
        st.joined = joined.is_some();
        st.from_current = joined.is_some() && joined == current;
        let local = joined.and_then(|g| local_source(app, g));
        st.loading = local.is_none();
        st.source = local.map(Source::Guild);
    }
    OPEN.with_borrow_mut(|o| *o = Some(st));
    cx.notify();
    let Some(e) = custom else { return };
    let fut = app.backend().emoji_source(Id(e.id));
    cx.spawn(async move |this, cx| {
        let v = match fut.await {
            Ok(v) => Some(v),
            Err(err) => {
                tracing::debug!(emoji = e.id, error = %err.0, "emoji source failed");
                None
            }
        };
        let _ = this.update(cx, |a, cx| {
            let src = v.as_ref().and_then(parse_source);
            match &src {
                Some(Source::Guild(g)) => tracing::debug!(emoji = e.id, guild = g.id, discoverable = g.discoverable, presence = ?g.presence, emojis = g.emojis.len(), "emoji source"),
                other => tracing::debug!(emoji = e.id, ok = v.is_some(), raw = ?v.as_ref().and_then(|v| v.get("type")), parsed = ?other, "emoji source"),
            }
            let joined_ids: Vec<Id> = a.guilds().iter().map(|g| g.id).collect();
            OPEN.with_borrow_mut(|o| {
                let Some(o) = o.as_mut().filter(|o| o.key == key) else { return };
                o.loading = false;
                if let Some(Source::Guild(g)) = &src
                    && joined_ids.contains(&Id(g.id))
                {
                    o.joined = true;
                    o.from_current = a.selected_guild() == Some(Id(g.id));
                }
                if src.is_some() {
                    o.source = src;
                }
            });
            cx.notify();
        });
    })
    .detach();
}

pub fn text(size: f32, line: f32, weight: FontWeight, color: usize, s: impl Into<SharedString>) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).font_weight(weight).text_color(c(tok(color))).child(s.into())
}

pub fn container(label: &str) -> gpui::Stateful<gpui::Div> {
    let mut bg = c(tok(idx::BACKGROUND_SURFACE_HIGHEST));
    bg.a *= 0.9;
    let mut shadow = phoenix_ui_kit::shadow::shadow_border();
    shadow.extend(phoenix_ui_kit::shadow::low_shadow());
    div()
        .id("emoji-popout")
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Dialog, || phoenix_i18n::t(label, &[])))
        .occlude()
        .min_w(z(288.))
        .max_w(z(360.))
        .flex()
        .flex_col()
        .rounded(z(8.))
        .overflow_hidden()
        .bg(bg)
        .shadow(shadow)
}

pub fn skeleton() -> gpui::Div {
    let bar = |x: f32, y: f32, w: f32, h: f32| div().absolute().left(z(x)).top(z(y)).w(z(w)).h(z(h)).rounded(z(4.)).bg(c(tok(idx::PRIMARY_600)));
    div()
        .relative()
        .m(z(16.))
        .w(z(256.))
        .h(z(78.))
        .child(bar(0., 0., 58., 58.))
        .child(bar(74., 0., 77., 18.))
        .child(bar(74., 30., 182., 18.))
        .child(bar(74., 60., 121., 18.))
}

fn emoji_section(token: &SharedString, name: SharedString, desc: Option<SharedString>, link: Option<AnyElement>, cta: Option<AnyElement>) -> gpui::Div {
    asset_section(phoenix_media::emoji::emoji_element(token, f32::from(z(48.))), name, desc, link, cta)
}

pub fn asset_section(asset: AnyElement, name: SharedString, desc: Option<SharedString>, link: Option<AnyElement>, cta: Option<AnyElement>) -> gpui::Div {
    let row = div()
        .flex()
        .child(div().mt(z(4.)).mr(z(10.)).size(z(48.)).flex_none().child(asset))
        .child(
            div()
                .flex()
                .flex_col()
                .justify_center()
                .flex_1()
                .min_w_0()
                .child(text(16., 20., FontWeight::SEMIBOLD, idx::TEXT_DEFAULT, name))
                .when_some(desc, |d, t| d.child(text(14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT, t)))
                .children(link),
        );
    div().p(z(16.)).child(row).children(cta)
}

fn go_guild<H: PopoutHost>(app: &mut H, g: u64, discoverable: bool, joined: bool, cx: &mut Context<H>) {
    if discoverable {
        close();
        app.lurk_guild(g, cx);
    } else if joined {
        close();
        app.open_guild(Id(g), cx);
    }
    cx.notify();
}

fn join<H: PopoutHost>(app: &mut H, g: u64, cx: &mut Context<H>) {
    close();
    let fut = app.backend().join_guild(Id(g));
    cx.spawn(async move |this, cx| {
        if fut.await.is_ok() {
            let _ = this.update(cx, |a, cx| {
                a.open_guild(Id(g), cx);
                cx.notify();
            });
        }
    })
    .detach();
    cx.notify();
}

pub fn acronym_icon(name: &str) -> gpui::Div {
    div()
        .mt(z(1.))
        .size(z(30.))
        .rounded_full()
        .overflow_hidden()
        .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .text_size(z(10.))
        .line_height(z(30.))
        .font_weight(FontWeight::NORMAL)
        .whitespace_nowrap()
        .flex()
        .justify_center()
        .child(phoenix_model::acronym(name))
}

pub fn guild_row<H: PopoutHost>(entity: &Entity<H>, g: &SourceGuild, joined: bool, join_in_top: bool) -> gpui::Div {
    let clickable = joined || g.discoverable;
    let (gid, disc) = (g.id, g.discoverable);
    let icon = match &g.icon {
        Some(u) => img(ImageSource::from(u.clone())).mt(z(1.)).size(z(30.)).rounded_full().into_any_element(),
        None => acronym_icon(&g.name).into_any_element(),
    };
    let e1 = entity.clone();
    let icon = div()
        .id(ElementId::Name(format!("emoji-pop-gicon-{gid}").into()))
        .size(z(32.))
        .flex_none()
        .when(clickable, |d| {
            phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || g.name.clone()).cursor_pointer().on_click(move |_, _, cx: &mut App| {
                e1.update(cx, |a, cx| go_guild(a, gid, disc, joined, cx));
            })
        })
        .child(icon);
    let e2 = entity.clone();
    let name = div()
        .id(ElementId::Name(format!("emoji-pop-gname-{gid}").into()))
        .min_w_0()
        .truncate()
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(tok(idx::TEXT_STRONG)))
        .child(g.name.clone())
        .when(clickable, |d| {
            phoenix_ui_kit::a11y::named(d, gpui::Role::Link, || g.name.clone()).cursor_pointer().hover(|s| s.underline()).on_click(move |_, _, cx: &mut App| {
                e2.update(cx, |a, cx| go_guild(a, gid, disc, joined, cx));
            })
        });
    let status = match g.presence.filter(|_| g.discoverable) {
        Some(n) => {
            let online = text(12., 16., FontWeight::NORMAL, idx::TEXT_DEFAULT, phoenix_i18n::t!("emoji.popout.online", n = phoenix_home_ui::discovery::group_digits(n)));
            let dot = div().mx(z(8.)).size(z(4.)).flex_none().rounded_full().bg(c(tok(idx::BACKGROUND_MOD_MUTED)));
            let tail = if !join_in_top && !joined {
                let e3 = entity.clone();
                div()
                    .id("emoji-pop-join-link")
                    .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Link, || phoenix_i18n::t!("emoji.popout.join")))
                    .cursor_pointer()
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .text_color(c(tok(idx::TEXT_LINK)))
                    .hover(|s| s.underline())
                    .child(phoenix_i18n::t!("emoji.popout.join"))
                    .on_click(move |_, _, cx: &mut App| {
                        e3.update(cx, |a, cx| go_guild(a, gid, disc, joined, cx));
                    })
                    .into_any_element()
            } else {
                text(12., 16., FontWeight::NORMAL, idx::TEXT_DEFAULT, phoenix_i18n::t!("emoji.popout.discoverable")).into_any_element()
            };
            div().flex().items_center().child(online).child(dot).child(tail)
        }
        None => div().flex().items_center().child(text(12., 16., FontWeight::NORMAL, idx::TEXT_DEFAULT, phoenix_i18n::t!("emoji.popout.invite_only"))),
    };
    div()
        .flex()
        .items_center()
        .child(icon)
        .child(div().ml(z(8.)).flex().flex_col().min_w_0().flex_1().child(div().flex().items_center().min_w_0().child(name)).child(status))
}

pub fn cta_button<H: PopoutHost>(entity: &Entity<H>, kind: Cta, guild: Option<u64>) -> Option<AnyElement> {
    let e = entity.clone();
    let b = match kind {
        Cta::GetPremium => button_sm("emoji-pop-nitro", SharedString::default(), BtnKind::Expressive)
            .gap(z(4.))
            .child(gpui::svg().path(phoenix_theme::icons::path("nitro")).flex_none().size(z(16.)).text_color(c(tok(idx::CONTROL_EXPRESSIVE_TEXT_DEFAULT))))
            .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("emoji.popout.get_nitro")))
            .child(phoenix_i18n::t!("emoji.popout.get_nitro"))
            .on_click(move |_, _, cx: &mut App| {
                e.update(cx, |a, cx| {
                    close();
                    a.open_nitro_upsell(cx);
                });
            }),
        Cta::JoinGuild => {
            let g = guild?;
            button_sm("emoji-pop-join", phoenix_i18n::t!("emoji.popout.join"), BtnKind::Primary).on_click(move |_, _, cx: &mut App| {
                e.update(cx, |a, cx| join(a, g, cx));
            })
        }
        Cta::Unavailable => return None,
    };
    Some(div().mt(z(16.)).w_full().child(b.w_full()).into_any_element())
}

fn learn_more<H: PopoutHost>(entity: &Entity<H>, desc: SharedString) -> AnyElement {
    inline_link(entity, "emoji-pop-learn-more", format!("{desc} "), "")
}

pub fn inline_link<H: PopoutHost>(entity: &Entity<H>, id: &'static str, pre: String, post: &str) -> AnyElement {
    let e = entity.clone();
    let link = phoenix_i18n::t!("emoji.popout.learn_more");
    let start = pre.len();
    let range = start..start + link.len();
    let style = gpui::HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() };
    let styled = gpui::StyledText::new(format!("{pre}{link}{post}")).with_highlights(vec![(range.clone(), style)]);
    let spoken = phoenix_ui_kit::a11y::on().then(|| (entity.clone(), link.clone()));
    div()
        .when_some(spoken, |d, (e, label)| {
            d.child(
                phoenix_ui_kit::a11y::named(div().id((id, 1usize)), gpui::Role::Link, || label)
                    .absolute()
                    .size(z(0.))
                    .on_a11y_action(gpui::AccessibleAction::Click, move |_, _, cx| {
                        e.update(cx, |a, cx| {
                            close();
                            a.open_nitro_upsell(cx);
                        });
                    }),
            )
        })
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .child(gpui::InteractiveText::new(id, styled).on_click(vec![range], move |_, _, cx| {
            e.update(cx, |a, cx| {
                close();
                a.open_nitro_upsell(cx);
            });
        }))
        .into_any_element()
}

fn body<H: PopoutHost>(entity: &Entity<H>, o: &Open) -> AnyElement {
    if o.custom.is_none() {
        return container("picker.emoji").child(emoji_section(&o.token, o.name.clone(), Some(phoenix_i18n::t!("emoji.popout.default")), None, None)).into_any_element();
    }
    if o.loading {
        return container("picker.emoji").child(skeleton()).into_any_element();
    }
    let guild = match &o.source {
        Some(Source::Guild(g)) => Some(g),
        _ => None,
    };
    let discoverable = guild.is_some_and(|g| g.discoverable);
    let (kind, desc) = match &o.source {
        Some(Source::Application(n)) => (Cta::Unavailable, Some(phoenix_i18n::t!("emoji.popout.desc_app", app = n.clone()))),
        Some(Source::Pack) => (Cta::Unavailable, None),
        _ => (cta(o.premium, o.joined, discoverable), Some(description(o.premium, o.joined, o.from_current, discoverable))),
    };
    let inline = !o.premium && !o.joined && !discoverable && !matches!(o.source, Some(Source::Application(_)) | Some(Source::Pack));
    let (desc, link) = match desc {
        Some(d) if inline => (None, Some(learn_more(entity, d))),
        d => (d, None),
    };
    let top = emoji_section(&o.token, o.name.clone(), desc, link, cta_button(entity, kind, guild.map(|g| g.id)));
    let show_guild = discoverable || (o.joined && !o.from_current) || guild.is_some();
    let mut card = container("picker.emoji").child(top);
    if let Some(g) = guild.filter(|_| show_guild) {
        let more = !o.joined && discoverable && g.emojis.len() > 1;
        let title = if o.joined { phoenix_i18n::t!("emoji.popout.from") } else { phoenix_i18n::t!("emoji.popout.get_from") };
        let e = entity.clone();
        let expanded = o.more;
        let others: Vec<CustomEmoji> = g.emojis.iter().take(13).filter(|x| Some(x.id) != o.custom.as_ref().map(|c| c.id)).take(12).cloned().collect();
        card = card.child(
            div()
                .p(z(16.))
                .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
                .child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_SUBTLE, title).mb(z(8.)))
                .child(guild_row(entity, g, o.joined, kind == Cta::JoinGuild))
                .when(more, |d| {
                    d.child(
                        div()
                            .id("emoji-pop-more")
                            .map(|d| phoenix_ui_kit::a11y::expander(d, expanded, || phoenix_i18n::t!("emoji.popout.more")))
                            .mt(z(8.))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .text_size(z(12.))
                            .line_height(z(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                            .hover(|s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE))))
                            .child(phoenix_i18n::t!("emoji.popout.more"))
                            .child(
                                gpui::svg()
                                    .path(phoenix_theme::icons::path("chevron"))
                                    .ml(z(4.))
                                    .size(z(16.))
                                    .flex_none()
                                    .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                                    .with_transformation(gpui::Transformation::rotate(gpui::radians(if expanded { 0. } else { -std::f32::consts::FRAC_PI_2 }))),
                            )
                            .on_click(move |_, _, cx: &mut App| {
                                OPEN.with_borrow_mut(|o| {
                                    if let Some(o) = o.as_mut() {
                                        o.more = !o.more;
                                    }
                                });
                                e.update(cx, |_, cx| cx.notify());
                            }),
                    )
                    .when(expanded, |d| {
                        d.child(div().mt(z(4.)).flex().flex_wrap().items_center().children(others.iter().map(|x| {
                            use phoenix_ui_kit::tooltip::Tipped as _;
                            let tok_s: SharedString = format!("<{}:{}:{}>", if x.animated { "a" } else { "" }, x.name, x.id).into();
                            div()
                                .mx(z(2.))
                                .my(z(4.))
                                .size(z(32.))
                                .flex_none()
                                .child(phoenix_media::emoji::emoji_element(&tok_s, f32::from(z(32.))))
                                .tip_delayed(phoenix_ui_kit::tooltip::Body::Plain(format!(":{}:", x.name).into()), phoenix_ui_kit::tooltip::Side::Top, 300)
                        })))
                    })
                }),
        );
    }
    card.into_any_element()
}

pub fn popout<H: PopoutHost>(entity: &Entity<H>, key: &str) -> Option<AnyElement> {
    let o = OPEN.with_borrow(|o| o.clone()).filter(|o| o.key.as_ref() == key)?;
    Some(anchor_right(body(entity, &o)))
}

pub fn anchor_right(content: AnyElement) -> AnyElement {
    let card = div().id("emoji-popout-wrap").child(content).on_mouse_down_out(move |_, window, _| {
        if close() {
            window.refresh();
        }
    });
    div()
        .absolute()
        .left(gpui::relative(1.))
        .top(gpui::relative(0.5))
        .child(
            deferred(
                anchored()
                    .position_mode(AnchoredPositionMode::Local)
                    .anchor(Anchor::LeftCenter)
                    .position(point(z(8.), z(0.)))
                    .snap_to_window_with_margin(z(8.))
                    .child(card),
            )
            .with_priority(2),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cta_follows_the_client_states() {
        assert_eq!(cta(true, false, true), Cta::JoinGuild);
        assert_eq!(cta(true, true, true), Cta::Unavailable);
        assert_eq!(cta(true, false, false), Cta::Unavailable);
        assert_eq!(cta(false, true, false), Cta::GetPremium);
        assert_eq!(cta(false, false, true), Cta::GetPremium);
        assert_eq!(cta(false, false, false), Cta::Unavailable);
    }

    #[test]
    fn source_payload_is_parsed() {
        let v = serde_json::json!({"type": "GUILD", "guild": {"id": "42", "name": "Club", "icon": "ab", "features": ["DISCOVERABLE"], "approximate_presence_count": 1234, "emojis": [{"id": "7", "name": "wave", "animated": true}]}});
        let Some(Source::Guild(g)) = parse_source(&v) else { panic!() };
        assert_eq!(g.id, 42);
        assert!(g.discoverable);
        assert_eq!(g.presence, Some(1234));
        assert_eq!(g.icon.as_deref(), Some("https://cdn.discordapp.com/icons/42/ab.webp?size=64"));
        assert_eq!(g.emojis, vec![CustomEmoji { name: "wave".into(), id: 7, animated: true }]);
        assert_eq!(parse_source(&serde_json::json!({"type": "PACK", "pack": null})), Some(Source::Pack));
    }
}
