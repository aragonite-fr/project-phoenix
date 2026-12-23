use std::sync::Arc;

use gpui::{AnyElement, Context, Div, Entity, FontWeight, RenderImage, SharedString, Stateful, Window, div, img, prelude::*};

use phoenix_host::AppHost;
use phoenix_model::Id;
use phoenix_theme::profile_theme::{modal_background, modal_inner, overlay, scoped};
use phoenix_theme::{c, generated::idx, icons, tok, z};
use phoenix_ui_kit::tag::Tag as _;

use crate::parts::{ModalBox, popout_shadow, theme_backdrop, theme_backdrop_at};

pub trait CardHost: AppHost + phoenix_host::SharedHost {
    fn close_profile_overlays(&mut self, cx: &mut Context<Self>);
}

pub const TAB_FRIENDS: u8 = 1;
pub const TAB_SERVERS: u8 = 2;
pub const TAB_BOARD: u8 = 3;
pub const TAB_WISHLIST: u8 = 4;
pub const GUTTER: f32 = 32.;
pub const CARD_PAD: f32 = 32.;
pub const BANNER: f32 = 140.;
pub const AV: f32 = 120.;
pub const RING: f32 = 7.;

thread_local! {
    static PANEL_SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
    static TABS_SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
    static MODAL_TAB: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

pub fn set_modal_tab(t: u8) {
    MODAL_TAB.with(|c| c.set(t));
    PANEL_SCROLL.with(|h| h.set_offset(gpui::Point::default()));
}

pub fn modal_tab() -> u8 {
    MODAL_TAB.with(|c| c.get())
}

pub fn open_profile_click<H: CardHost>(e: Entity<H>, uid: Id) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
    move |_, _, cx| e.update(cx, |a, cx| a.open_profile_modal(uid, cx))
}

pub fn popout_message_bar<H: CardHost>(uid: Id, display: SharedString, e: Entity<H>) -> Div {
    div().flex().flex_col().px(z(16.)).pb(z(12.)).child(
        div()
            .id(("profile-message", uid.0))
            .h(z(44.))
            .pl(z(15.))
            .pr(z(12.))
            .rounded(z(8.))
            .flex()
            .items_center()
            .cursor_text()
            .bg(c(scoped(None, || tok(idx::INPUT_BACKGROUND_DEFAULT))))
            .border_1()
            .border_color(c(scoped(None, || tok(idx::INPUT_BORDER_DEFAULT))))
            .node("field", || "profile-message-input".into())
            .on_click(move |_, _, cx| e.update(cx, |a, cx| a.message_user(uid, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .mr(z(11.))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_size(z(14.))
                    .line_height(z(22.))
                    .text_ellipsis()
                    .text_color(c(tok(idx::INPUT_PLACEHOLDER_TEXT_DEFAULT)))
                    .child(phoenix_i18n::t!("profile.message_user", name = display)),
            )
            .child(
                div()
                    .size(z(32.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .child(gpui::svg().path(icons::path("emoji")).size(z(18.)).text_color(c(tok(idx::ICON_SUBTLE)))),
            ),
    )
}

pub fn popout_footer_column(child: impl IntoElement) -> Div {
    div().flex().flex_col().px(z(16.)).pb(z(12.)).child(child)
}

pub fn popout_shell(theme: Option<(u32, u32)>, bg: u32, inner: Div, effect: Option<AnyElement>) -> Div {
    let card = div()
        .group(crate::note::CARD_GROUP)
        .relative()
        .w_full()
        .max_h_full()
        .flex()
        .flex_col()
        .rounded(z(8.))
        .shadow(popout_shadow())
        .overflow_hidden();
    let card = match theme {
        None => card.bg(c(bg)).node("dialog", || "profile-popout".into()).child(inner),
        Some(t) => card.p(z(2.)).node("dialog", || "profile-popout".into()).children(theme_backdrop(t, 0.)).child(inner.relative().rounded(z(6.)).overflow_hidden().bg(overlay(t))),
    };
    card.children(effect.map(|e| {
        let pad = if theme.is_some() { 2. } else { 0. };
        div().absolute().top(z(pad)).left(z(pad)).right(z(pad)).bottom(z(pad)).child(e)
    }))
}

pub fn popout_framed(card: Div, before: Option<AnyElement>, after: Option<AnyElement>) -> Div {
    div().relative().w_full().max_h_full().flex().flex_col().children(before).child(card).children(after)
}

pub fn modal_framed(profile: AnyElement, before: Option<AnyElement>, after: Option<AnyElement>) -> AnyElement {
    div().relative().flex_none().flex().flex_col().children(before).child(profile).children(after).into_any_element()
}

pub fn icon_button(id: (&'static str, u64), icon: &str) -> Stateful<Div> {
    div()
        .id(id)
        .size(z(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::CONTROL_SECONDARY_BORDER_DEFAULT)))
        .bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT)))
        .hover(|s| s.bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_HOVER))))
        .cursor_pointer()
        .child(gpui::svg().path(icons::path(icon)).size(z(16.)).text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT))))
}

pub fn icon_label(icon: &str, fg: usize, label: SharedString) -> Div {
    div().flex().items_center().gap(z(4.)).child(gpui::svg().path(icons::path(icon)).size(z(16.)).text_color(c(tok(fg)))).child(label)
}

pub fn modal_body() -> Div {
    div().flex().flex_col().gap(z(24.)).mt(z(-4.)).pt(z(4.)).pl(z(CARD_PAD)).pr(z(CARD_PAD - 8.)).pb(z(CARD_PAD))
}

pub fn muted_note(t: SharedString) -> Div {
    div().text_size(z(12.)).text_color(c(tok(idx::TEXT_MUTED))).child(t)
}

pub fn heading_group(heading: Div, content: impl IntoElement) -> Div {
    div().flex().flex_col().gap(z(8.)).child(heading).child(content)
}

pub fn date_text(t: SharedString) -> Div {
    div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(t)
}

pub fn modal_profile_shell(pw: f32, theme: Option<(u32, u32)>, card_bg: u32) -> Stateful<Div> {
    div()
        .id("profile-modal-card")
        .relative()
        .w(z(pw + 2.))
        .m(z(-1.))
        .flex_none()
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .when(theme.is_none(), |d| d.bg(c(card_bg)))
        .when_some(theme, |d, t| {
            d.children(theme_backdrop_at(t, BANNER, 0., 16., 0.))
                .child(div().absolute().top_0().left_0().right_0().bottom_0().rounded_t(z(16.)).bg(overlay(t)))
        })
        .rounded_t(z(16.))
        .border_1()
        .border_color(c(tok(idx::BORDER_MUTED)))
        .shadow_md()
}

pub fn modal_avatar_slot(avatar: impl IntoElement) -> Div {
    div().absolute().left(z(CARD_PAD - RING)).top(z(BANNER - AV / 2. - RING)).child(avatar)
}

pub fn modal_status_slot(status: impl IntoElement) -> Div {
    div().absolute().left(z(CARD_PAD + AV + 20.)).top(z(BANNER - 8.)).child(status)
}

pub fn modal_banner_spacer() -> Div {
    div().h(z(220. - BANNER)).flex_none()
}

pub fn modal_with_effect(profile: Stateful<Div>, effect: Option<AnyElement>, pw: f32) -> AnyElement {
    match effect {
        None => profile.into_any_element(),
        Some(e) => div()
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .child(profile.flex_1().min_h_0())
            .child(div().absolute().top_0().left_0().w(z(pw)).bottom_0().rounded_t(z(16.)).overflow_hidden().child(e))
            .into_any_element(),
    }
}

pub fn tab_button(n: u8, t: SharedString, sel: u8, first: u8, new_dot: Option<Div>) -> Stateful<Div> {
    let on = sel == n;
    div()
        .id(("profile-modal-tab", n as u64))
        .group(SharedString::from(format!("profile-modal-tab-{n}")))
        .relative()
        .flex_none()
        .whitespace_nowrap()
        .when(n != first, |d| d.ml(z(30.)))
        .pb(z(16.))
        .mb(z(-1.))
        .cursor_pointer()
        .text_size(z(14.))
        .line_height(z(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(if on { tok(idx::TEXT_STRONG) } else { tok(idx::TEXT_SUBTLE) }))
        .node_opt(if on { "tab-selected" } else { "tab" }, phoenix_ui_kit::tag::id_for(|| format!("profile-tab-{n}")))
        .hover(|s| s.text_color(c(tok(idx::TEXT_STRONG))))
        .on_click(move |_, window, _| {
            set_modal_tab(n);
            window.refresh();
        })
        .child(t)
        .when_some(new_dot, |d, dot| d.flex().items_center().child(dot.ml(z(4.))))
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(z(2.))
                .rounded_t(z(2.))
                .when(on, |d| d.bg(c(tok(idx::INTERACTIVE_TEXT_ACTIVE))))
                .when(!on, |d| d.group_hover(SharedString::from(format!("profile-modal-tab-{n}")), |s| s.bg(c(tok(idx::INTERACTIVE_TEXT_ACTIVE))))),
        )
}

pub fn tab_panel() -> Div {
    div().flex().flex_col().pt(z(20.)).pr(z(8.)).pb(z(16.))
}

pub fn empty_text(t: SharedString) -> Div {
    div().ml(z(12.)).text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_MUTED))).child(t)
}

pub fn activity_section(cards: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(div().text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_DEFAULT))).child(phoenix_i18n::t!("profile.current_activity")))
        .children(cards)
}

pub fn tab_bar(tabs: Vec<AnyElement>) -> Div {
    let th = TABS_SCROLL.with(|h| h.clone());
    let vw = f32::from(th.bounds().size.width);
    let max = f32::from(th.max_offset().x);
    let thumb = (vw > 0. && max > 0.).then(|| {
        let off = (-f32::from(th.offset().x)).clamp(0., max);
        let len = (vw * vw / (vw + max)).max(f32::from(z(40.))).min(vw);
        let left = (vw - len) * off / max;
        div()
            .absolute()
            .bottom(z(2.))
            .h(z(4.))
            .left(gpui::px(left) + z(2.))
            .w(gpui::px(len) - z(4.))
            .rounded(z(4.))
            .group_hover("profile-modal-tabbar", |s| s.bg(c(tok(idx::SCROLLBAR_THIN_THUMB))))
    });
    div()
        .group("profile-modal-tabbar")
        .relative()
        .flex_none()
        .ml(z(GUTTER - 4.))
        .mr(z(-4.))
        .mt(z(-4.))
        .mb(z(-14.))
        .child(
            div()
                .id("profile-modal-tabbar")
                .overflow_x_scroll()
                .track_scroll(&th)
                .pt(z(4.))
                .pl(z(4.))
                .pr(z(20.))
                .pb(z(12.))
                .child(div().flex().min_w_full().border_b_1().border_color(c(tok(idx::BORDER_SUBTLE))).children(tabs)),
        )
        .children(thumb)
}

pub fn tab_scroller(sel: u8, panel: Div) -> Div {
    let h = PANEL_SCROLL.with(|h| h.clone());
    let vh = f32::from(h.bounds().size.height);
    let max = f32::from(h.max_offset().y);
    let thumb = (vh > 0. && max > 0.).then(|| {
        let off = (-f32::from(h.offset().y)).clamp(0., max);
        let len = (vh * vh / (vh + max)).max(f32::from(z(40.))).min(vh);
        let top = (vh - len) * off / max;
        div()
            .absolute()
            .top(gpui::px(top) + z(2.))
            .h(gpui::px(len) - z(4.))
            .right(z(2.))
            .w(z(4.))
            .rounded(z(4.))
            .group_hover("profile-modal-panel", |s| s.bg(c(tok(idx::SCROLLBAR_THIN_THUMB))))
    });
    div()
        .group("profile-modal-panel")
        .relative()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            div()
                .id("profile-modal-panel")
                .flex_1()
                .min_h_0()
                .pl(z(if matches!(sel, 1 | 2) { GUTTER - 12. } else { GUTTER }))
                .pr(z(8.))
                .overflow_y_scroll()
                .track_scroll(&h)
                .child(panel),
        )
        .children(thumb)
}

pub fn tabs_column(bar: Div, scroller: Div) -> Stateful<Div> {
    div().id("profile-modal-tabs").flex_1().min_w_0().flex().flex_col().pt(z(20.)).child(bar).child(scroller)
}

pub fn close_button<H: CardHost>(mb: &ModalBox, e: Entity<H>) -> Stateful<Div> {
    let hair = phoenix_ui_kit::viewport::hairline_css();
    let side = if mb.border_inline { 1. } else { 0. };
    phoenix_ui_kit::a11y::named(div().id("profile-modal-close"), gpui::Role::Button, || phoenix_i18n::t!("common.close"))
        .absolute()
        .top(z(8. + mb.system_bar))
        .right(z(8. - side))
        .size(z(30. + 2. * hair))
        .rounded(z(8.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .border(z(hair))
        .border_color(c(tok(idx::CONTROL_SECONDARY_BORDER_DEFAULT)))
        .bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT)))
        .hover(|s| s.bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_HOVER))))
        .on_click(move |_, _, cx| e.update(cx, |a, cx| a.close_profile_overlays(cx)))
        .node("button", || "profile-modal-close".into())
        .child(gpui::svg().path(icons::path("close")).size(z(16.)).text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT))))
}

pub fn modal_frame(mb: &ModalBox, pad: f32, theme: Option<(u32, u32)>, backdrop: Option<(Arc<RenderImage>, f32)>) -> Div {
    let mw = mb.w;
    let system_bar = mb.system_bar;
    div()
        .relative()
        .size_full()
        .flex()
        .overflow_hidden()
        .rounded(z(mb.radius))
        .when(mb.border_block, |d| d.border_t_1().border_b_1())
        .when(mb.border_inline, |d| d.border_l_1().border_r_1())
        .border_color(c(tok(idx::BORDER_NORMAL)))
        .when(theme.is_none(), |d| d.bg(c(tok(idx::BACKGROUND_BASE_LOWER))))
        .when_some(theme, |d, t| {
            d.bg(modal_background(t))
                .child(div().absolute().top_0().left_0().right_0().h(z(300.)).rounded_t(z((mb.radius - 1.).max(0.))).bg(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(modal_inner(t, 0.8), 0.),
                    gpui::linear_color_stop(modal_inner(t, 0.2), 1.),
                )))
                .child(div().absolute().top(z(300.)).left_0().right_0().bottom_0().rounded_b(z((mb.radius - 1.).max(0.))).bg(modal_inner(t, 0.2)))
        })
        .children(backdrop.map(|(a, h)| img(gpui::ImageSource::Render(a)).absolute().top_0().left_0().w(z(mw)).h(z(h)).rounded_t(z((mb.radius - 1.).max(0.)))))
        .shadow_lg()
        .pt(z(pad + system_bar))
        .pl(z(pad))
        .pr(z(32.))
}
