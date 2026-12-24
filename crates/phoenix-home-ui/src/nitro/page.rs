use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, FontWeight, ParentElement, SharedString, Styled, Window, div, img, prelude::*};

use phoenix_ui_kit::tooltip::Tipped as _;

use phoenix_backend::backend::Backend as _;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::{avatar::avatar, icon::{Icon, icon}, tag::Tag as _};

use crate::{host::HomeHost, nitro::model::*};

thread_local! {
    static PAGE_W: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
    static MY_PREMIUM_SINCE: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
    static PREMIUM_SINCE_ASKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn ensure_premium_since<H: HomeHost>(app: &H, cx: &mut Context<H>) {
    if !app.backend().has_premium() || PREMIUM_SINCE_ASKED.with(|a| a.replace(true)) {
        return;
    }
    let fut = app.backend().user_profile(app.me().id, None);
    cx.spawn(async move |this, cx| {
        let Ok(p) = fut.await else { return };
        MY_PREMIUM_SINCE.with(|s| s.set(p.premium_since));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn run<H: HomeHost>(a: &mut H, cta: Cta, cx: &mut Context<H>) {
    a.run_nitro_cta(cta, cx);
}

fn section_title(t: SharedString) -> gpui::Div {
    phoenix_text::fonts::nitro(div(), true)
        .mb(z(24.))
        .text_size(z(24.))
        .line_height(z(26.))
        .text_color(c(tok(idx::TEXT_STRONG)))
        .child(SharedString::from(t.to_uppercase()))
}

fn card<H: HomeHost>(ix: usize, p: &Perk, pill: Option<SharedString>, caption: Option<SharedString>, w: f32, cx: &mut Context<H>) -> AnyElement {
    let group: SharedString = format!("nitro-card-{ix}").into();
    let cta = p.cta;
    let inner = div()
        .id(("nitro-card", ix))
        .group(group.clone())
        .w(z(w))
        .h(z(CARD_H))
        .flex_none()
        .rounded(z(16.))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .overflow_hidden()
        .relative()
        .node_opt("card", phoenix_ui_kit::tag::seq("nitro-card-inner"))
        .p(z(20.))
        .flex()
        .flex_col()
        .children(pill.map(|t| {
            div()
                .absolute()
                .top(z(24.))
                .left(z(24.))
                .px(z(8.))
                .py(z(2.))
                .rounded_full()
                .bg(gpui::white())
                .text_size(z(12.))
                .line_height(z(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui::rgb(0x2f3035))
                .child(SharedString::from(t.to_uppercase()))
        }))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .child(img(p.art).max_h(z(if p.id == TENURE_ID { 230. } else { 180. })).max_w(z(p.art_max_w.unwrap_or(290.))).rounded(z(16.)).object_fit(gpui::ObjectFit::Contain)),
        )
        .child(
            div()
                .flex_none()
                .mx(z(-20.))
                .mb(z(-20.))
                .p(z(20.))
                .flex()
                .flex_col()
                .children(caption.map(|t| div().mb(z(4.)).text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_MUTED))).child(t)))
                .child(div().text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).child(p.title.clone()))
                .child(
                    div()
                        .mt(z(4.))
                        .max_h(z(18.))
                        .overflow_hidden()
                        .group_hover(group.clone(), |s| s.max_h(z(90.)))
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .child(p.description.clone()),
                )
                .when(cta.is_some(), |d| d.child(div().h(z(0.)).group_hover(group.clone(), |s| s.h(z(36.)).mt(z(16.))))),
        )
        .children(cta.map(|cta| {
            div()
                .absolute()
                .left(z(20.))
                .right(z(20.))
                .bottom(z(-60.))
                .opacity(0.)
                .group_hover(group, |s| s.bottom(z(20.)).opacity(1.))
                .child(
                    div()
                        .id(("nitro-card-cta", ix))
                        .w_full()
                        .h(z(40.))
                        .rounded(z(8.))
                        .border_1()
                        .border_color(c(tok(idx::CONTROL_OVERLAY_PRIMARY_BORDER_DEFAULT)))
                        .bg(c(tok(idx::CONTROL_OVERLAY_PRIMARY_BACKGROUND_DEFAULT)))
                        .hover(|s| s.bg(c(tok(idx::CONTROL_OVERLAY_PRIMARY_BACKGROUND_HOVER))).border_color(c(tok(idx::CONTROL_OVERLAY_PRIMARY_BORDER_HOVER))))
                        .active(|s| s.bg(c(tok(idx::CONTROL_OVERLAY_PRIMARY_BACKGROUND_ACTIVE))).border_color(c(tok(idx::CONTROL_OVERLAY_PRIMARY_BORDER_ACTIVE))))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(tok(idx::CONTROL_OVERLAY_PRIMARY_TEXT_DEFAULT)))
                        .a11y_button(|| phoenix_i18n::t!("nitro.take_me_there"))
                        .on_click(cx.listener(move |a, _, _, cx| run(a, cta, cx)))
                        .child(phoenix_i18n::t!("nitro.take_me_there")),
                )
        }));
    div()
        .w(z(w))
        .h(z(CARD_H))
        .flex_none()
        .rounded(z(12.))
        .node_opt("card", phoenix_ui_kit::tag::seq("nitro-card"))
        .child(inner)
        .into_any_element()
}

fn compare_plans<H: HomeHost>(cx: &mut Context<H>) -> gpui::Div {
    let perks = [
        ("nitro.compare_emoji", true, None),
        ("nitro.compare_uploads", true, None),
        ("nitro.compare_reactions", true, None),
        ("nitro.compare_badges", true, None),
        ("nitro.compare_video_backgrounds", true, None),
        ("nitro.c_app_icons", true, Some(Cta::AppIcons)),
        ("nitro.p_profile", false, Some(Cta::Profiles)),
        ("nitro.p_name_styles", false, Some(Cta::Profiles)),
        ("nitro.p_themes", false, Some(Cta::Themes)),
        ("nitro.p_stream", false, Some(Cta::VoiceVideo)),
        ("nitro.compare_soundboard", false, Some(Cta::VoiceVideo)),
        ("nitro.compare_messages", false, None),
        ("nitro.compare_servers", false, None),
        ("nitro.compare_boosts", false, None),
        ("nitro.compare_shop", false, Some(Cta::Shop)),
        ("nitro.compare_quests", false, Some(Cta::Quests)),
    ];
    let col = || div().w(z(108.)).flex_none().text_center();
    let included = |available| {
        if available { phoenix_i18n::t!("nitro.compare_included") } else { SharedString::from("—") }
    };
    let headers = div().flex().items_center().gap(z(8.)).px(z(12.)).py(z(10.)).font_weight(FontWeight::SEMIBOLD)
        .child(div().flex_1().min_w_0().child(phoenix_i18n::t!("nitro.compare_perk")))
        .child(col().child("Nitro Basic"))
        .child(col().child("Nitro"));
    div().flex().flex_col()
        .child(headers)
        .children(perks.into_iter().map(|(key, basic, action)| {
            div().id(key).flex().items_center().gap(z(8.)).px(z(12.)).py(z(8.))
                .border_t_1().border_color(c(tok(idx::BORDER_SUBTLE)))
                .child(div().flex_1().min_w_0().child(phoenix_i18n::t!(key)))
                .child(col().text_sm().child(included(basic)))
                .child(col().text_sm().child(included(true)))
                .when_some(action, |d, action| {
                    d.cursor_pointer()
                        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
                        .a11y_button(|| phoenix_i18n::t!(key))
                        .on_click(cx.listener(move |app, _, _, cx| run(app, action, cx)))
                })
        }))
        .child(div().id("nitro-official-benefits").mt(z(10.)).px(z(12.)).py(z(6.)).text_color(c(tok(idx::TEXT_LINK)))
            .cursor_pointer().child(phoenix_i18n::t!("nitro.compare_details"))
            .a11y_named(gpui::Role::Link, || phoenix_i18n::t!("a11y.learn_more"))
            .on_click(|_, _, cx| cx.open_url("https://support.discord.com/hc/en-us/articles/115000435108")))
}

pub fn render<H: HomeHost>(app: &mut H, _window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    app.ensure_wishlist(cx);
    let me = app.me().clone();
    let overlay_btn = |id: &'static str| {
        div()
            .id(id)
            .h(z(32.))
            .px(z(11.))
            .flex()
            .items_center()
            .gap(z(4.))
            .rounded(z(8.))
            .bg(gpui::hsla(0., 0., 0., 0.56))
            .border_1()
            .border_color(gpui::hsla(240. / 360., 0.03, 0.61, 0.16))
            .cursor_pointer()
            .text_size(z(14.))
            .line_height(z(18.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(gpui::white())
    };
    let nav = div()
        .node("header", || "nitro-nav".into())
        .h(z(49.))
        .flex_none()
        .px(z(16.))
        .flex()
        .items_center()
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(6.))
                .text_color(gpui::white())
                .child(icon(Icon::Nitro, 24., gpui::white()))
                .child(phoenix_text::fonts::nitro(div().text_size(z(18.)), true).child("NITRO")),
        )
        .child(div().flex_1())
        .child(
            div()
                .flex()
                .gap(z(8.))
                .child({
                    let (on, empty) = H::nitro_wish_state();
                    let btn = overlay_btn("nitro-heart")
                        .w(z(32.))
                        .px(z(0.))
                        .justify_center()
                        .node("button", || "nitro-wishlist".into())
                        .a11y_button(|| phoenix_i18n::t!("a11y.wishlist"))
                        .on_click(cx.listener(move |a, _, _, cx| {
                            a.toggle_nitro_wish(cx)
                        }))
                        .child(gpui::svg().path(phoenix_theme::icons::path("heart")).size(z(16.)).text_color(if on { WISHLISTED.into() } else { gpui::white() }));
                    if on {
                        btn.tip_side(phoenix_i18n::t!("wishlist.remove_tip"), phoenix_ui_kit::tooltip::Side::Bottom)
                    } else if empty {
                        btn.tip_rich(phoenix_i18n::t!("nitro.wishlist_tip"), phoenix_i18n::t!("nitro.wishlist_tip_body"), phoenix_ui_kit::tooltip::Side::Bottom)
                    } else {
                        btn.tip_side(phoenix_i18n::t!("wishlist.add_tip"), phoenix_ui_kit::tooltip::Side::Bottom)
                    }
                })
                .child(overlay_btn("nitro-gift").child(icon(Icon::Gift, 16., gpui::white())).child(phoenix_i18n::t!("nitro.gift")).a11y_button(|| phoenix_i18n::t!("nitro.gift")).on_click(cx.listener(|a, _, _, cx| a.open_gift_nitro(None, cx)))),
        );
    let hello = div()
        .flex()
        .flex_col()
        .gap(z(12.))
        .child(phoenix_text::fonts::nitro(div().text_size(z(32.)).line_height(z(34.)), true).text_color(gpui::white()).child(SharedString::from(greeting(chrono::Timelike::hour(&chrono::Local::now())).to_uppercase())))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(16.))
                .child(div().flex_none().size(z(67.)).flex().items_center().justify_center().child(avatar(Some(&me), 56.)))
                .child(phoenix_text::fonts::styled_name(div().text_size(z(40.)).line_height(z(58.)).font_weight(FontWeight::BOLD).text_color(gpui::white()), Some(&me), false).child(me.display_name.clone())),
        );
    app.ensure_quests(cx);
    let (cols, content_w) = grid_columns(PAGE_W.with(std::cell::Cell::get));
    let card_w = content_w.map_or(CARD_W, |w| (w - 24. * (cols - 1) as f32) / cols as f32);
    let mut cards: Vec<AnyElement> = Vec::new();
    ensure_premium_since(app, cx);
    if let Some((perk, caption)) = MY_PREMIUM_SINCE.with(std::cell::Cell::get).and_then(|since| tenure_perk(since, chrono::Utc::now().timestamp())) {
        cards.push(card(usize::MAX, &perk, Some(phoenix_i18n::t!("nitro.tenure_pill")), Some(caption), card_w, cx));
    }
    for (i, p) in perks(H::quest_premium_multiplier()).iter().enumerate() {
        cards.push(card(i, p, None, None, card_w, cx));
    }
    let grid = div().flex().flex_wrap().gap_x(z(24.)).gap_y(z(24.)).node("list", || "nitro-cards".into()).children(cards);
    div()
        .id("nitro-home")
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(gpui::black())
        .child(
            div()
                .id("nitro-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&phoenix_ui_kit::scrollbar::handle("nitro-scroll"))
                .flex()
                .flex_col()
                .relative()
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .h(z(HERO_GRADIENT_H))
                        .bg(gpui::linear_gradient(
                            160.,
                            gpui::linear_color_stop(c(tok(idx::BACKGROUND_BRAND)).opacity(0.55), 0.),
                            gpui::linear_color_stop(gpui::black(), 1.),
                        ))
                        .child(img(PAGE_GRADIENT).size_full().object_fit(gpui::ObjectFit::Fill)),
                )
                .child(
                    gpui::canvas(|b, _, _| PAGE_W.with(|w| w.set(f32::from(b.size.width) / phoenix_theme::zoom() - SCROLL_GUTTER)), |_, _, _, _| {})
                        .w_full()
                        .h(gpui::px(0.)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .pr(z(SCROLL_GUTTER))
                        .child(nav)
                        .child(div().relative().px(z(32.)).child(div().pt(z(80.)).pb(z(64.)).node("region", || "nitro-hero".into()).child(hello)).child(hero_art(cx))),
                )
                .child(
                    div()
                        .px(z(32.))
                        .pb(z(32.))
                        .flex()
                        .flex_col()
                        .child(section_title(phoenix_i18n::t!("nitro.whats_new")))
                        .child(grid),
                )
                .child(div().px(z(32.)).pb(z(32.)).child(section_title(phoenix_i18n::t!("nitro.compare_title"))).child(compare_plans(cx))),
        )
        .children(phoenix_ui_kit::scrollbar::bar_for("nitro-scroll", phoenix_ui_kit::scrollbar::Bar::Auto))
        .into_any_element()
}

fn hero_art<H: HomeHost>(cx: &mut Context<H>) -> AnyElement {
    let plays = !phoenix_base::prefs::reduced_motion();
    let mut art = div().absolute().top(z(80.)).right(z(32.)).w(z(ART_W)).h(z(0.)).child(
        div()
            .absolute()
            .left(z(89.7))
            .top(z(-0.17))
            .size(z(174.56))
            .child(H::gifv("nitro-home-wumpus".into(), WUMPUS.into(), plays, cx)),
    );
    for (url, x, y, w, h) in TRINKETS {
        art = art.child(img(url).absolute().left(z(x)).top(z(y)).w(z(w)).h(z(h)).object_fit(gpui::ObjectFit::Contain));
    }
    art.into_any_element()
}

