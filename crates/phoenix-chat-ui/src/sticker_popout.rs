use std::cell::RefCell;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};

use crate::emoji_popout::{
    Cta, SourceGuild, anchor_right, asset_section, container, cta_button, guild_row, inline_link,
    local_source, parse_guild, skeleton, text,
};
use phoenix_backend::backend::Backend as _;
use phoenix_backend::types::pickers::StickerData;
use phoenix_media::StickerFormat;
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button_sm};

use crate::popout_host::PopoutHost;

#[derive(Clone, Debug, PartialEq)]
pub struct StickerInfo {
    pub data: StickerData,
    pub pack: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Loading,
    Unknown,
    Pack {
        name: SharedString,
        premium: bool,
        others: Vec<StickerData>,
    },
    Guild {
        guild_loaded: bool,
        joined: bool,
        from_current: bool,
        source: Option<SourceGuild>,
    },
}

#[derive(Clone)]
struct Open {
    key: SharedString,
    sticker: StickerData,
    kind: Kind,
    premium: bool,
    more: bool,
    hovered: Option<u64>,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

pub fn is_open(key: &str) -> bool {
    OPEN.with_borrow(|o| o.as_ref().is_some_and(|o| o.key.as_ref() == key))
}

pub fn close() -> bool {
    OPEN.with_borrow_mut(|o| o.take().is_some())
}

fn format_of(n: u64) -> StickerFormat {
    match n {
        2 => StickerFormat::Apng,
        3 => StickerFormat::Lottie,
        4 => StickerFormat::Gif,
        _ => StickerFormat::Png,
    }
}

pub fn parse_sticker(v: &serde_json::Value) -> Option<StickerData> {
    Some(StickerData {
        id: Id(v.get("id")?.as_str()?.parse().ok()?),
        name: v.get("name")?.as_str()?.to_owned().into(),
        description: v
            .get("description")
            .and_then(|d| d.as_str())
            .unwrap_or_default()
            .to_owned()
            .into(),
        tags: v
            .get("tags")
            .and_then(|d| d.as_str())
            .unwrap_or_default()
            .to_owned()
            .into(),
        format: format_of(v.get("format_type").and_then(|f| f.as_u64()).unwrap_or(1)),
        guild: v
            .get("guild_id")
            .and_then(|g| g.as_str())
            .and_then(|g| g.parse().ok())
            .map(Id),
    })
}

pub fn parse_info(v: &serde_json::Value) -> Option<StickerInfo> {
    let data = parse_sticker(v)?;
    let pack = v
        .get("pack_id")
        .and_then(|p| p.as_str())
        .and_then(|p| p.parse().ok());
    Some(StickerInfo { data, pack })
}

pub fn guild_description(
    premium: bool,
    joined: bool,
    from_current: bool,
    found: bool,
) -> (Option<SharedString>, Cta) {
    match (premium, joined) {
        (true, true) if from_current => (
            Some(phoenix_i18n::t!("sticker.popout.desc_current_premium")),
            Cta::Unavailable,
        ),
        (true, true) => (
            Some(phoenix_i18n::t!("sticker.popout.desc_joined_premium")),
            Cta::Unavailable,
        ),
        (true, false) if found => (Some(phoenix_i18n::t!("sticker.popout.desc_join")), Cta::JoinGuild),
        (true, false) => (
            Some(phoenix_i18n::t!("sticker.popout.desc_private")),
            Cta::Unavailable,
        ),
        (false, true) if from_current => (
            Some(phoenix_i18n::t!("sticker.popout.desc_current")),
            Cta::GetPremium,
        ),
        (false, true) => (
            Some(phoenix_i18n::t!("sticker.popout.desc_joined")),
            Cta::GetPremium,
        ),
        (false, false) if found => (
            Some(phoenix_i18n::t!("sticker.popout.desc_join_nitro")),
            Cta::GetPremium,
        ),
        (false, false) => (None, Cta::Unavailable),
    }
}

pub fn pack_others(pack: &[StickerData], sticker: Id) -> Vec<StickerData> {
    pack.iter()
        .take(4)
        .filter(|s| s.id != sticker)
        .take(3)
        .cloned()
        .collect()
}

fn pack_kind(pack: u64, sticker: Id, cx: &App) -> Option<Kind> {
    let packs = cx
        .try_global::<phoenix_pickers_ui::state::Pickers>()?
        .stickers
        .packs
        .as_ref()?;
    Some(match packs.iter().find(|p| p.id.0 == pack) {
        Some(p) => Kind::Pack {
            name: p.name.clone(),
            premium: true,
            others: pack_others(&p.stickers, sticker),
        },
        None => Kind::Unknown,
    })
}

fn guild_kind<H: PopoutHost>(app: &H, s: &StickerData) -> (Kind, bool) {
    let joined = s.guild.filter(|g| app.guilds().iter().any(|x| x.id == *g));
    let local = joined.and_then(|g| local_source(app, g));
    let fetch = local.as_ref().is_none_or(|g| g.discoverable);
    let kind = Kind::Guild {
        guild_loaded: !fetch,
        joined: joined.is_some(),
        from_current: joined.is_some() && joined == app.selected_guild(),
        source: local,
    };
    (kind, fetch)
}

fn set(key: &SharedString, f: impl FnOnce(&mut Open)) {
    OPEN.with_borrow_mut(|o| {
        if let Some(o) = o.as_mut().filter(|o| &o.key == key) {
            f(o);
        }
    });
}

pub fn toggle<H: PopoutHost>(
    app: &mut H,
    key: SharedString,
    id: u64,
    name: SharedString,
    format: StickerFormat,
    cx: &mut Context<H>,
) {
    if is_open(&key) {
        close();
        cx.notify();
        return;
    }
    crate::emoji_popout::close();
    let sticker = StickerData {
        id: Id(id),
        name,
        description: SharedString::default(),
        tags: SharedString::default(),
        format,
        guild: None,
    };
    let premium = app.backend().has_premium();
    OPEN.with_borrow_mut(|o| {
        *o = Some(Open {
            key: key.clone(),
            sticker,
            kind: Kind::Loading,
            premium,
            more: false,
            hovered: None,
        })
    });
    cx.notify();
    let fut = app.backend().sticker_json(Id(id), false);
    cx.spawn(async move |this, cx| {
        let info = fut.await.ok().as_ref().and_then(parse_info);
        let _ = this.update(cx, |a, cx| {
            let Some(info) = info else {
                set(&key, |o| o.kind = Kind::Unknown);
                cx.notify();
                return;
            };
            if let Some(pack) = info.pack {
                a.load_sticker_packs(cx);
                let kind = pack_kind(pack, info.data.id, cx);
                set(&key, |o| {
                    o.sticker = info.data.clone();
                    if let Some(k) = kind {
                        o.kind = k;
                    }
                });
                cx.notify();
                if OPEN.with_borrow(|o| o.as_ref().is_some_and(|o| o.kind == Kind::Loading)) {
                    wait_packs(key.clone(), pack, info.data.id, cx);
                }
                return;
            }
            let (kind, fetch) = guild_kind(a, &info.data);
            set(&key, |o| {
                o.sticker = info.data.clone();
                o.kind = kind;
            });
            cx.notify();
            if fetch {
                fetch_guild(a, key.clone(), info.data.id, cx);
            }
        });
    })
    .detach();
}

fn wait_packs<H: PopoutHost>(key: SharedString, pack: u64, sticker: Id, cx: &mut Context<H>) {
    cx.spawn(async move |this, cx| {
        for _ in 0..50 {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(100))
                .await;
            let done = this
                .update(cx, |_, cx| {
                    if !is_open(&key) {
                        return true;
                    }
                    let Some(kind) = pack_kind(pack, sticker, cx) else {
                        return false;
                    };
                    set(&key, |o| o.kind = kind);
                    cx.notify();
                    true
                })
                .unwrap_or(true);
            if done {
                return;
            }
        }
    })
    .detach();
}

fn fetch_guild<H: PopoutHost>(app: &mut H, key: SharedString, sticker: Id, cx: &mut Context<H>) {
    let fut = app.backend().sticker_json(sticker, true);
    cx.spawn(async move |this, cx| {
        let g = fut
            .await
            .ok()
            .filter(|v| !v.is_null())
            .as_ref()
            .and_then(parse_guild);
        let _ = this.update(cx, |a, cx| {
            let joined_ids: Vec<Id> = a.guilds().iter().map(|g| g.id).collect();
            let current = a.selected_guild();
            set(&key, |o| {
                if let Kind::Guild {
                    guild_loaded,
                    joined,
                    from_current,
                    source,
                } = &mut o.kind
                {
                    *guild_loaded = true;
                    if let Some(g) = g {
                        if joined_ids.contains(&Id(g.id)) {
                            *joined = true;
                            *from_current = current == Some(Id(g.id));
                        }
                        *source = Some(g);
                    }
                }
            });
            cx.notify();
        });
    })
    .detach();
}

fn graphic(s: &StickerData, size: f32) -> AnyElement {
    phoenix_pickers_ui::parts::sticker_graphic(s, f32::from(z(size)))
}

fn soft_upsell<H: PopoutHost>(entity: &Entity<H>) -> AnyElement {
    inline_link(
        entity,
        "sticker-pop-learn-more",
        phoenix_i18n::t!("sticker.popout.soft_pre").to_string(),
        &phoenix_i18n::t!("sticker.popout.soft_post"),
    )
}

fn bold_name(template: SharedString, name: &SharedString) -> AnyElement {
    let (pre, post) = template
        .split_once("{pack}")
        .unwrap_or((template.as_ref(), ""));
    let range = pre.len()..pre.len() + name.len();
    let style = gpui::HighlightStyle {
        font_weight: Some(FontWeight::BOLD),
        ..Default::default()
    };
    div()
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .child(
            gpui::StyledText::new(format!("{pre}{name}{post}"))
                .with_highlights(vec![(range, style)]),
        )
        .into_any_element()
}

fn pack_body<H: PopoutHost>(
    entity: &Entity<H>,
    o: &Open,
    name: &SharedString,
    premium: bool,
    others: &[StickerData],
) -> AnyElement {
    let desc = if premium {
        phoenix_i18n::t!("sticker.popout.pack")
    } else {
        phoenix_i18n::t!("sticker.popout.pack_gone")
    };
    let e = entity.clone();
    container("picker.stickers")
        .child(
            div()
                .p(z(16.))
                .flex()
                .flex_col()
                .child(text(
                    16.,
                    20.,
                    FontWeight::SEMIBOLD,
                    idx::TEXT_STRONG,
                    o.sticker.name.clone(),
                ))
                .child(bold_name(desc, name))
                .child(
                    div().my(z(8.)).flex().justify_between().children(
                        others
                            .iter()
                            .map(|s| div().size(z(80.)).flex_none().child(graphic(s, 80.))),
                    ),
                )
                .when(premium, |d| {
                    d.child(
                        div().flex().flex_col().gap(z(8.)).child(
                            button_sm(
                                "sticker-pop-view-more",
                                phoenix_i18n::t!("sticker.popout.view_more"),
                                BtnKind::Secondary,
                            )
                            .w_full()
                            .on_click(
                                move |_, window, cx: &mut App| {
                                    e.update(cx, |a, cx| {
                                        close();
                                        a.open_sticker_picker(window, cx);
                                    });
                                },
                            ),
                        ),
                    )
                }),
        )
        .into_any_element()
}

fn more_stickers<H: PopoutHost>(entity: &Entity<H>, o: &Open, g: &SourceGuild) -> gpui::Div {
    let e = entity.clone();
    let expanded = o.more;
    let hovered = o.hovered;
    let others: Vec<StickerData> = g
        .stickers
        .iter()
        .take(13)
        .filter(|x| x.id != o.sticker.id)
        .take(12)
        .cloned()
        .collect();
    div()
        .child(
            div()
                .id("sticker-pop-more")
                .map(|d| phoenix_ui_kit::a11y::expander(d, expanded, || phoenix_i18n::t!("sticker.popout.more")))
                .mt(z(8.))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(z(12.))
                .line_height(z(16.))
                .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                .hover(|s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE))))
                .child(phoenix_i18n::t!("sticker.popout.more"))
                .child(
                    gpui::svg()
                        .path(phoenix_theme::icons::path("chevron"))
                        .ml(z(4.))
                        .size(z(16.))
                        .flex_none()
                        .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                        .with_transformation(gpui::Transformation::rotate(gpui::radians(
                            if expanded {
                                0.
                            } else {
                                -std::f32::consts::FRAC_PI_2
                            },
                        ))),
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
            d.child(
                div()
                    .mt(z(4.))
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .children(others.iter().map(|x| {
                        use phoenix_ui_kit::tooltip::Tipped as _;
                        let (sid, ee) = (x.id.0, entity.clone());
                        let dim = hovered.is_some_and(|h| h != sid);
                        div()
                            .id(ElementId::Name(format!("sticker-pop-other-{sid}").into()))
                            .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Image, || x.name.clone()))
                            .mx(z(2.))
                            .my(z(4.))
                            .size(z(32.))
                            .flex_none()
                            .when(dim, |d| d.opacity(0.5))
                            .on_hover(move |h, _, cx: &mut App| {
                                let h = *h;
                                OPEN.with_borrow_mut(|o| {
                                    if let Some(o) = o.as_mut() {
                                        if h {
                                            o.hovered = Some(sid);
                                        } else if o.hovered == Some(sid) {
                                            o.hovered = None;
                                        }
                                    }
                                });
                                ee.update(cx, |_, cx| cx.notify());
                            })
                            .child(graphic(x, 32.))
                            .tip_delayed(
                                phoenix_ui_kit::tooltip::Body::Plain(x.name.clone()),
                                phoenix_ui_kit::tooltip::Side::Top,
                                300,
                            )
                    })),
            )
        })
}

fn guild_body<H: PopoutHost>(
    entity: &Entity<H>,
    o: &Open,
    joined: bool,
    from_current: bool,
    source: Option<&SourceGuild>,
) -> AnyElement {
    let (desc, kind) = guild_description(o.premium, joined, from_current, source.is_some());
    let link = desc.is_none().then(|| soft_upsell(entity));
    let join_top = kind == Cta::JoinGuild;
    let top = asset_section(
        graphic(&o.sticker, 48.),
        o.sticker.name.clone(),
        desc,
        link,
        cta_button(entity, kind, source.map(|g| g.id)),
    );
    let mut card = container("picker.stickers").child(top);
    if let Some(g) = source {
        let title = if joined {
            phoenix_i18n::t!("sticker.popout.from")
        } else {
            phoenix_i18n::t!("sticker.popout.get_from")
        };
        card = card.child(
            div()
                .p(z(16.))
                .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
                .child(text(14., 18., FontWeight::NORMAL, idx::TEXT_SUBTLE, title).mb(z(8.)))
                .child(guild_row(entity, g, joined, join_top))
                .when(!joined, |d| d.child(more_stickers(entity, o, g))),
        );
    }
    card.into_any_element()
}

fn body<H: PopoutHost>(entity: &Entity<H>, o: &Open) -> AnyElement {
    match &o.kind {
        Kind::Loading
        | Kind::Guild {
            guild_loaded: false,
            ..
        } => container("picker.stickers").child(skeleton()).into_any_element(),
        Kind::Unknown => container("picker.stickers")
            .child(asset_section(
                graphic(&o.sticker, 48.),
                o.sticker.name.clone(),
                None,
                Some(soft_upsell(entity)),
                None,
            ))
            .into_any_element(),
        Kind::Pack {
            name,
            premium,
            others,
        } => pack_body(entity, o, name, *premium, others),
        Kind::Guild {
            joined,
            from_current,
            source,
            ..
        } => guild_body(entity, o, *joined, *from_current, source.as_ref()),
    }
}

pub fn popout<H: PopoutHost>(entity: &Entity<H>, key: &str) -> Option<AnyElement> {
    let o = OPEN
        .with_borrow(|o| o.clone())
        .filter(|o| o.key.as_ref() == key)?;
    Some(anchor_right(body(entity, &o)))
}

pub fn wrap<H: PopoutHost>(
    entity: &Entity<H>,
    key: SharedString,
    id: u64,
    name: SharedString,
    format: StickerFormat,
    el: AnyElement,
) -> AnyElement {
    use phoenix_ui_kit::tooltip::Tipped as _;
    let popped = popout(entity, &key);
    let e = entity.clone();
    let tip_name = name.clone();
    div()
        .id(ElementId::Name(format!("msg-sticker-{key}").into()))
        .relative()
        .cursor_pointer()
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || tip_name.clone()))
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            let (k, n) = (key.clone(), name.clone());
            e.update(cx, |a, cx| toggle(a, k, id, n, format, cx));
        })
        .child(el)
        .map(|d| {
            if popped.is_some() {
                d
            } else {
                d.tip_delayed(
                    phoenix_ui_kit::tooltip::Body::Icon(
                        phoenix_theme::icons::path("chat/sticker-small"),
                        tip_name,
                        phoenix_i18n::t!("sticker.tooltip.learn_more"),
                    ),
                    phoenix_ui_kit::tooltip::Side::Top,
                    300,
                )
            }
        })
        .children(popped)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guild_sticker_states_follow_the_client() {
        assert_eq!(
            guild_description(true, false, false, true).1,
            Cta::JoinGuild
        );
        assert_eq!(
            guild_description(true, true, true, false).1,
            Cta::Unavailable
        );
        assert_eq!(
            guild_description(false, true, false, false).1,
            Cta::GetPremium
        );
        assert_eq!(
            guild_description(false, false, false, true).1,
            Cta::GetPremium
        );
        assert_eq!(
            guild_description(false, false, false, false),
            (None, Cta::Unavailable)
        );
        assert_eq!(
            guild_description(true, false, false, false).1,
            Cta::Unavailable
        );
    }

    #[test]
    fn sticker_payload_is_parsed() {
        let v = serde_json::json!({"id": "9", "name": "Wave", "description": "hi", "tags": "wave", "format_type": 3, "pack_id": "5", "guild_id": null});
        let i = parse_info(&v).unwrap();
        assert_eq!(i.pack, Some(5));
        assert_eq!(i.data.format, StickerFormat::Lottie);
        assert_eq!(i.data.guild, None);
        let g = serde_json::json!({"id": "42", "name": "Club", "features": ["DISCOVERABLE"], "stickers": [{"id": "1", "name": "a", "format_type": 1}]});
        assert_eq!(parse_guild(&g).unwrap().stickers.len(), 1);
    }

    #[test]
    fn pack_preview_skips_the_open_sticker() {
        let mk = |i: u64| StickerData {
            id: Id(i),
            name: "s".into(),
            description: "".into(),
            tags: "".into(),
            format: StickerFormat::Png,
            guild: None,
        };
        let pack: Vec<StickerData> = (1..=6).map(mk).collect();
        assert_eq!(
            pack_others(&pack, Id(2))
                .iter()
                .map(|s| s.id.0)
                .collect::<Vec<_>>(),
            vec![1, 3, 4]
        );
        assert_eq!(pack_others(&pack, Id(9)).len(), 3);
    }
}
