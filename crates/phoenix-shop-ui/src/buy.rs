use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_api::rest::collectibles::LookSku;
use phoenix_backend::backend::Backend as _;
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button};

use crate::host::ShopHost;
use crate::model::{ORB_CURRENCY, Shown, card_of_look, format_price, shown_price};

pub const WIDTH: f32 = 480.;
pub const REVIEW_WIDTH: f32 = 720.;
pub const FRIENDS_MAX_H: f32 = 220.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Gift,
    Review,
}

pub struct State {
    pub look: LookSku,
    pub gift: bool,
    pub recipient: Option<Id>,
    pub step: Step,
}

pub fn first_step(gift: bool) -> Step {
    if gift { Step::Gift } else { Step::Review }
}

pub fn steps(gift: bool) -> Vec<Step> {
    if gift { vec![Step::Gift, Step::Review] } else { vec![Step::Review] }
}

pub struct Invoice {
    pub subtotal: String,
    pub tax: String,
    pub total: String,
}

pub fn demo_invoice(l: &LookSku, premium: bool, balance: Option<u64>) -> Option<Invoice> {
    let k = card_of_look(l)?;
    Some(match shown_price(&k, premium, balance)? {
        Shown::Fiat { price, .. } => Invoice { subtotal: format_price(price.0, price.1, &price.2), tax: format_price(0, price.1, &price.2), total: format_price(price.0, price.1, &price.2) },
        Shown::Orbs(o) => {
            let v = phoenix_i18n::t!("shop.orbs_amount", n = o).to_string();
            Invoice { subtotal: v.clone(), tax: phoenix_i18n::t!("shop.orbs_amount", n = 0).to_string(), total: v }
        }
    })
}

pub fn charge(l: &LookSku, premium: bool, balance: Option<u64>) -> Option<(i64, String)> {
    let k = card_of_look(l)?;
    match shown_price(&k, premium, balance)? {
        Shown::Fiat { price, .. } => Some((price.0, price.2)),
        Shown::Orbs(o) => Some((o as i64, ORB_CURRENCY.to_owned())),
    }
}

pub fn label(l: &LookSku, premium: bool, balance: Option<u64>) -> Option<String> {
    let k = card_of_look(l)?;
    Some(match shown_price(&k, premium, balance)? {
        Shown::Fiat { price, .. } => format_price(price.0, price.1, &price.2),
        Shown::Orbs(o) => phoenix_i18n::t!("shop.orbs_amount", n = o).to_string(),
    })
}

pub fn can_confirm(s: &State) -> bool {
    !s.gift || s.recipient.is_some()
}

pub fn can_advance(s: &State) -> bool {
    match s.step {
        Step::Gift => s.recipient.is_some(),
        Step::Review => can_confirm(s),
    }
}

fn set_step<H: ShopHost>(step: Step) {
    H::edit_purchase(|st| st.step = step);
}

fn breadcrumbs(s: &State) -> impl IntoElement {
    let all = steps(s.gift);
    let mut row = div().flex().items_center().gap(z(8.)).mb(z(16.));
    for (i, st) in all.iter().enumerate() {
        if i > 0 {
            row = row.child(gpui::svg().path(phoenix_theme::icons::path("chevron-right")).size(z(16.)).text_color(c(tok(idx::ICON_MUTED))));
        }
        let on = *st == s.step;
        let label = match st {
            Step::Gift => phoenix_i18n::t!("shop.step_gift"),
            Step::Review => phoenix_i18n::t!("shop.step_review"),
        };
        row = row.child(
            div()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(c(tok(if on { idx::TEXT_STRONG } else { idx::TEXT_MUTED })))
                .child(label),
        );
    }
    row
}

fn line(label: SharedString, value: String, strong: bool) -> impl IntoElement {
    let col = c(tok(if strong { idx::TEXT_STRONG } else { idx::TEXT_DEFAULT }));
    let w = if strong { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
    div()
        .flex()
        .justify_between()
        .gap(z(8.))
        .text_size(z(if strong { 16. } else { 14. }))
        .line_height(z(if strong { 20. } else { 18. }))
        .font_weight(w)
        .text_color(col)
        .child(div().min_w_0().truncate().child(label))
        .child(div().flex_none().child(SharedString::from(value)))
}

fn heading(t: SharedString) -> impl IntoElement {
    div().mb(z(8.)).text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_MUTED))).child(t.to_uppercase())
}

pub fn render<H: ShopHost>(app: &H, s: &State, cx: &mut Context<H>) -> AnyElement {
    let premium = app.backend().has_premium();
    let balance = crate::page::orbs_balance(app, cx);
    let price = label(&s.look, premium, balance);
    let product = div()
        .mb(z(16.))
        .p(z(12.))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_MOD_MUTED)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .flex()
        .items_center()
        .gap(z(12.))
        .child(div().size(z(48.)).flex_none().flex().items_center().justify_center().child(crate::look::preview(&s.look)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).truncate().child(SharedString::from(s.look.name.clone())))
                .children(crate::look::type_label(s.look.kind).map(|t| div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_MUTED))).child(t))),
        )
        .children(price.clone().map(|p| div().flex_none().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).child(p)));
    let mut body = div().flex().flex_col().pt(z(4.)).child(breadcrumbs(s));
    if s.step == Step::Gift {
        let friends: Vec<Id> = app.shop_friends();
        let mut list = div().id("shop-gift-friends").max_h(z(FRIENDS_MAX_H)).overflow_y_scroll().flex().flex_col().gap(z(2.));
        for (i, uid) in friends.into_iter().enumerate() {
            let u = app.user(uid);
            let selected = s.recipient == Some(uid);
            let name = u.map(|u| u.display_name.clone()).unwrap_or_else(|| SharedString::from(uid.0.to_string()));
            let spoken = name.clone();
            list = list.child(
                div()
                    .id(("shop-gift-friend", i))
                    .h(z(40.))
                    .px(z(8.))
                    .rounded(z(8.))
                    .flex()
                    .items_center()
                    .gap(z(10.))
                    .cursor_pointer()
                    .when(selected, |d| d.bg(c(tok(idx::BACKGROUND_MOD_STRONG))))
                    .hover(|st| st.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
                    .a11y_toggle(gpui::Role::RadioButton, selected, || spoken.clone())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        H::edit_purchase(|st| st.recipient = Some(uid));
                        cx.notify();
                    }))
                    .child(phoenix_ui_kit::avatar::avatar(u, 24.))
                    .child(div().flex_1().min_w_0().truncate().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE))).child(name)),
            );
        }
        body = body.child(product).child(heading(phoenix_i18n::t!("shop.gift_recipient"))).child(list);
    } else {
        let payment = div()
            .flex()
            .flex_col()
            .child(heading(phoenix_i18n::t!("shop.payment_method")))
            .child(
                div()
                    .p(z(12.))
                    .rounded(z(8.))
                    .bg(c(tok(idx::BACKGROUND_MOD_MUTED)))
                    .text_size(z(14.))
                    .line_height(z(18.))
                    .text_color(c(tok(idx::TEXT_DEFAULT)))
                    .child(phoenix_i18n::t!("shop.no_purchase_notice")),
            );
        let left = div().flex_1().min_w_0().flex().flex_col().child(product).child(payment);
        let inv = demo_invoice(&s.look, premium, balance);
        let summary = div()
            .id("shop-invoice-preview")
            .w(z(260.))
            .flex_none()
            .p(z(16.))
            .rounded(z(8.))
            .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
            .border_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .flex()
            .flex_col()
            .gap(z(8.))
            .child(heading(phoenix_i18n::t!("shop.order_summary")))
            .children(inv.map(|v| {
                div()
                    .flex()
                    .flex_col()
                    .gap(z(8.))
                    .child(line(phoenix_i18n::t!("shop.subtotal"), v.subtotal, false))
                    .child(line(phoenix_i18n::t!("shop.estimated_tax"), v.tax, false))
                    .child(div().h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE))))
                    .child(line(phoenix_i18n::t!("shop.total_today"), v.total, true))
            }))
            .child(div().text_size(z(12.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_MUTED))).child(phoenix_i18n::t!("shop.demo_invoice")));
        body = body.child(div().flex().gap(z(16.)).items_start().child(left).child(summary));
    }
    let ok = can_advance(s);
    let close = phoenix_modals_ui::card::close_action(cx);
    let confirm = match (s.step, s.gift, &price) {
        (Step::Gift, _, _) => phoenix_i18n::t!("shop.next"),
        (Step::Review, true, _) => phoenix_i18n::t!("shop.gift_send"),
        (Step::Review, false, Some(p)) => phoenix_i18n::t!("shop.buy_for", price = p.clone()),
        (Step::Review, false, None) => phoenix_i18n::t!("shop.buy"),
    };
    let back = s.gift && s.step == Step::Review;
    let step = s.step;
    let footer = div()
        .flex()
        .gap(z(8.))
        .child(if back {
            button("shop-purchase-back", phoenix_i18n::t!("shop.back"), BtnKind::Secondary)
                .flex_1()
                .on_click(cx.listener(|_, _, _, cx| {
                    set_step::<H>(Step::Gift);
                    cx.notify();
                }))
                .into_any_element()
        } else {
            button("shop-purchase-cancel", phoenix_i18n::t!("common.cancel"), BtnKind::Secondary).flex_1().on_click(move |_, w, cx| close(w, cx)).into_any_element()
        })
        .child(
            button("shop-purchase-confirm", confirm, BtnKind::Primary)
                .flex_1()
                .when(!ok, |d| d.opacity(0.5).cursor_not_allowed())
                .on_click(cx.listener(move |a, _, _, cx| {
                    if step == Step::Gift {
                        if ok {
                            set_step::<H>(Step::Review);
                            cx.notify();
                        }
                    } else {
                        a.confirm_shop_purchase(cx);
                    }
                })),
        )
        .into_any_element();
    let title = if s.gift { phoenix_i18n::t!("shop.gift_item") } else { SharedString::from(s.look.name.clone()) };
    let width = if s.step == Step::Review { REVIEW_WIDTH } else { WIDTH };
    phoenix_modals_ui::card::card(width, title, None, body.into_any_element(), Some(footer), cx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ORB_CURRENCY;
    use serde_json::json;

    fn look(prices: serde_json::Value) -> LookSku {
        LookSku { sku: 5, kind: 0, name: "Bunny".into(), shoppable: true, item: json!({}), summary: String::new(), background: None, prices }
    }

    #[test]
    fn the_charge_follows_the_shown_price() {
        let l = look(json!({
            "0": {"country_prices": {"prices": [{"amount": 599, "currency": "eur", "exponent": 2}, {"amount": 1200, "currency": "discord_orb", "exponent": 0}]}},
            "4": {"country_prices": {"prices": [{"amount": 449, "currency": "eur", "exponent": 2}]}}
        }));
        assert_eq!(charge(&l, false, None), Some((599, "eur".into())));
        assert_eq!(charge(&l, true, Some(10)), Some((449, "eur".into())));
        assert_eq!(charge(&l, false, Some(5000)), Some((1200, ORB_CURRENCY.into())));
        assert_eq!(charge(&look(serde_json::Value::Null), false, None), None);
    }

    #[test]
    fn gifts_need_a_recipient() {
        let mut s = State { look: look(serde_json::Value::Null), gift: true, recipient: None, step: Step::Gift };
        assert!(!can_confirm(&s));
        s.recipient = Some(Id(3));
        assert!(can_confirm(&s));
        s.gift = false;
        s.recipient = None;
        assert!(can_confirm(&s));
    }

    #[test]
    fn gifts_walk_through_the_gift_step_before_review() {
        assert_eq!(steps(true), vec![Step::Gift, Step::Review]);
        assert_eq!(steps(false), vec![Step::Review]);
        assert_eq!(first_step(true), Step::Gift);
        let mut s = State { look: look(serde_json::Value::Null), gift: true, recipient: None, step: Step::Gift };
        assert!(!can_advance(&s));
        s.recipient = Some(Id(3));
        assert!(can_advance(&s));
    }

    #[test]
    fn the_demo_invoice_totals_the_shown_price() {
        let l = look(json!({"0": {"country_prices": {"prices": [{"amount": 599, "currency": "eur", "exponent": 2}]}}}));
        let v = demo_invoice(&l, false, None).unwrap();
        assert_eq!(v.subtotal, v.total);
        assert_ne!(v.tax, v.total);
        assert!(demo_invoice(&look(serde_json::Value::Null), false, None).is_none());
    }
}
