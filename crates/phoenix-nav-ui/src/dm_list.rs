use gpui::{App, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_home_ui::state::HomeView;
use phoenix_theme::{Palette, c, generated::idx, space, z};
use phoenix_ui_kit::{
    hover,
    icon::{Icon, icon},
    tag::Tag as _,
    tooltip::Tipped as _,
};

use crate::{
    channel_list::{badge, t, text_badge},
    rail_host::RailHost,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuestHero {
    pub image: Option<SharedString>,
    pub tooltip: Option<(SharedString, SharedString)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuestRow {
    pub onboarding: bool,
    pub hero_badge: bool,
    pub hero: Option<QuestHero>,
}

pub fn top<H: RailHost>(entity: &Entity<H>, cx: &App) -> impl IntoElement {
    let app = entity.read(cx);
    let home = app.home_view();
    let requests = app.message_request_count();
    let pending = app.pending_friend_requests();
    let nitro_tier2 = app.premium_tier2();
    let entry = app.quest_row();
    let dm_more_open = H::dm_more_open();
    let nav = |id: &'static str, i: Icon, label: SharedString, view: Option<HomeView>, count: u32| {
        let selected = view.is_some_and(|v| v == home);
        let e = entity.clone();
        let stub = label.clone();
        let quest = if id == "quests" { entry.clone() } else { Default::default() };
        let strong = quest.onboarding;
        let hero = quest.hero.clone();
        let spoken: SharedString = match count {
            0 => label.clone(),
            1 => format!("{label}, {}", phoenix_i18n::t!("a11y.mentions_one", n = count)).into(),
            _ => format!("{label}, {}", phoenix_i18n::t!("a11y.mentions_other", n = count)).into(),
        };
        div().w_full().pl(z(8.)).pr(z(8.)).py(z(1.)).child(
            phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Link, || spoken)
                .when(selected && phoenix_ui_kit::a11y::on(), |d| d.aria_selected(true))
                .when(id == "quests", |d| d.group("quests-row"))
                .when(id == "quests" && hero.is_some(), |d| {
                    hover::track(d, hover::key("quests-hero-hover"))
                })
                .relative()
                .when(strong || hero.is_some(), |d| d.overflow_hidden())
                .when(strong, |d| {
                    d.child(
                        div()
                            .absolute()
                            .top(z(1.))
                            .bottom(z(1.))
                            .left_0()
                            .right_0()
                            .rounded(z(8.))
                            .bg(gpui::linear_gradient(
                                90.,
                                gpui::linear_color_stop(gpui::rgb(0x394aff), 0.),
                                gpui::linear_color_stop(gpui::rgb(0xe901d9), 1.),
                            ))
                            .opacity(0.16)
                            .group_hover("quests-row", |s| s.opacity(0.2)),
                    )
                })
                .when_some(hero.as_ref().and_then(|h| h.image.clone()), |d, src| {
                    d.child(
                        div().absolute().top_0().bottom_0().right_0().child(hover::opacity_fade(
                            hover::key("quests-hero-hover"),
                            125,
                            div().h_full().flex().justify_end().child(gpui::img(src).h_full().object_fit(gpui::ObjectFit::Contain)),
                        )),
                    )
                })
                .h(z(38.))
                .pl(z(10.))
                .pr(z(16.))
                .rounded(z(8.))
                .flex()
                .items_center()
                .gap(z(12.))
                .cursor_pointer()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t(if selected { idx::TEXT_DEFAULT } else if strong { idx::TEXT_STRONG } else { idx::TEXT_MUTED }))
                .when(selected, |d| d.bg(t(idx::INTERACTIVE_BACKGROUND_SELECTED)))
                .node("tab", move || format!("dm-nav-{id}"))
                .when(!selected, |d| {
                    let hover_fg = if id == "quests" { idx::TEXT_STRONG } else { idx::INTERACTIVE_TEXT_HOVER };
                    d.hover(move |s| s.bg(t(idx::INTERACTIVE_BACKGROUND_HOVER)).text_color(t(hover_fg)))
                        .active(|s| s.bg(t(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                })
                .on_click(move |_, _, cx| {
                    if id == "quests" {
                        H::mark_quest_hero_seen();
                    }
                    e.update(cx, |a, cx| match view {
                        Some(v) => a.open_home_view(v, cx),
                        None => a.stub(&stub, cx),
                    })
                })
                .child({
                    let base = if selected || strong { idx::ICON_STRONG } else { idx::ICON_MUTED };
                    let hover = hero.is_some() && !selected;
                    icon(i, 20. * phoenix_theme::zoom(), t(base)).when(hover, |s| s.group_hover("quests-row", |s| s.text_color(t(idx::ICON_STRONG))))
                })
                .child(phoenix_ui_kit::bidi::align(div().flex_1().min_w_0().text_ellipsis(), &label).child(label))
                .when(quest.onboarding, |d| d.child(text_badge(phoenix_i18n::t!("dm.quests_new"), idx::BADGE_PRIMARY_BACKGROUND, idx::BADGE_PRIMARY_TEXT)))
                .when(quest.hero_badge, |d| d.child(text_badge(phoenix_i18n::t!("dm.quests_new"), idx::BADGE_EXPRESSIVE_BACKGROUND, idx::BADGE_EXPRESSIVE_TEXT)))
                .when(count > 0, |d| d.child(badge(count).bg(c(Palette::NOTIFICATION))))
                .when_some(hero.as_ref().and_then(|h| h.tooltip.clone()), |d, (title, note)| d.tip_rich(title, note, phoenix_ui_kit::tooltip::Side::Top)),
        )
    };
    let e = entity.clone();
    div()
        .pt(z(8.))
        .w_full()
        .flex()
        .flex_col()
        .child(nav("friends", Icon::Friends, phoenix_i18n::t!("friends.title"), Some(HomeView::Friends), pending))
        .when(requests > 0, |d| {
            d.child(nav("msg-requests", Icon::Envelope, phoenix_i18n::t!("friends.message_requests"), Some(HomeView::MessageRequests), requests))
        })
        .child(nav("nitro", Icon::Nitro, if nitro_tier2 { phoenix_i18n::t!("dm.nitro") } else { phoenix_i18n::t!("dm.nitro_tab") }, Some(HomeView::Nitro), 0))
        .child(nav("shop", Icon::Shop, phoenix_i18n::t!("dm.shop"), Some(HomeView::Shop), 0))
        .child(nav("quests", Icon::Quests, phoenix_i18n::t!("dm.quests"), Some(HomeView::Quests), 0))
        .child(div().mx(z(8.)).my(z(12.)).h(z(1.)).bg(t(idx::BORDER_SUBTLE)))
        .child(
            div()
                .id("dm-header")
                .group("dm-header")
                .h(z(24.))
                .mr(z(8.))
                .pl(z(space::md()))
                .pr(z(space::xs() - 4.))
                .pb(z(4.))
                .flex()
                .justify_between()
                .items_center()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t(idx::CHANNELS_DEFAULT))
                .node("header", || "dm-header".into())
                .hover(|s| s.text_color(t(idx::INTERACTIVE_TEXT_HOVER)))
                .child({
                    let h = phoenix_i18n::t!("dm.header");
                    phoenix_ui_kit::bidi::align(div().flex_1().min_w_0().mr(z(space::xs())).text_ellipsis(), &h).child(h)
                })
                .child({
                    let btn = |id: &'static str, glyph: gpui::Svg| {
                        div()
                            .id(id)
                            .group(id)
                            .size(z(24.))
                            .p(z(4.))
                            .flex()
                            .cursor_pointer()
                            .child(glyph.size(z(16.)).text_color(t(idx::ICON_MUTED)).group_hover(id, |s| s.text_color(t(idx::ICON_SUBTLE))))
                    };
                    let e2 = e.clone();
                    div()
                        .flex()
                        .gap(z(4.))
                        .child(
                            phoenix_ui_kit::a11y::named(btn("dm-more", gpui::svg().path(phoenix_theme::icons::path("more-horizontal"))), gpui::Role::Button, || phoenix_i18n::t!("header.more"))
                                .when(!dm_more_open, |d| d.opacity(0.))
                                .group_hover("dm-header", |s| s.opacity(1.))
                                .tip(phoenix_i18n::t!("header.more"))
                                .on_click(move |ev, w, cx| {
                                    let p = ev.position();
                                    H::open_dm_more(gpui::point(p.x - gpui::px(12.), p.y + gpui::px(20.)), w);
                                    e2.update(cx, |_, cx| cx.notify());
                                }),
                        )
                        .child(
                            phoenix_ui_kit::a11y::named(btn("new-dm", gpui::svg().path(phoenix_theme::icons::path("plus-medium"))), gpui::Role::Button, || phoenix_i18n::t!("groupdm.create"))
                                .node("button", || "dm-new".into())
                                .tip(phoenix_i18n::t!("groupdm.create"))
                                .on_click(move |_, _, cx| e.update(cx, |a, cx| a.open_group_dm_picker(cx))),
                        )
                }),
        )
}
