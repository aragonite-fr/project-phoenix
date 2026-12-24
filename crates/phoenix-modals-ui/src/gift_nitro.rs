use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, FontWeight, ParentElement, SharedString, Styled, div, prelude::*};

use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::{
    avatar::avatar,
    controls::{BtnKind, button},
    icon::{Icon, icon},
};

use crate::{
    card::{card, close_action},
    host::ModalsHost,
    slot,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GiftPlan {
    NitroYearly,
    NitroMonthly,
    BasicYearly,
    BasicMonthly,
}

impl GiftPlan {
    pub const ALL: [Self; 4] = [Self::NitroYearly, Self::NitroMonthly, Self::BasicYearly, Self::BasicMonthly];

    pub fn title(self) -> SharedString {
        match self {
            Self::NitroYearly => phoenix_i18n::t!("gift.plan.nitro_yearly"),
            Self::NitroMonthly => phoenix_i18n::t!("gift.plan.nitro_monthly"),
            Self::BasicYearly => phoenix_i18n::t!("gift.plan.basic_yearly"),
            Self::BasicMonthly => phoenix_i18n::t!("gift.plan.basic_monthly"),
        }
    }

    pub fn price(self) -> SharedString {
        match self {
            Self::NitroYearly => phoenix_i18n::t!("gift.price.nitro_yearly"),
            Self::NitroMonthly => phoenix_i18n::t!("gift.price.nitro_monthly"),
            Self::BasicYearly => phoenix_i18n::t!("gift.price.basic_yearly"),
            Self::BasicMonthly => phoenix_i18n::t!("gift.price.basic_monthly"),
        }
    }

    pub fn has_discount(self) -> bool {
        matches!(self, Self::NitroYearly | Self::BasicYearly)
    }

    pub fn is_nitro(self) -> bool {
        matches!(self, Self::NitroYearly | Self::NitroMonthly)
    }
}

pub struct State {
    pub recipient: Option<Id>,
    pub plan: GiftPlan,
    pub notice: bool,
}

impl State {
    pub fn new(recipient: Option<Id>) -> Self {
        Self { recipient, plan: GiftPlan::NitroYearly, notice: false }
    }

    pub fn select(&mut self, plan: GiftPlan) {
        self.plan = plan;
        self.notice = false;
    }
}

pub fn render<H: ModalsHost>(app: &H, s: &State, cx: &mut Context<H>) -> AnyElement {
    let close = close_action(cx);
    let mut body = div().flex().flex_col().pt(z(4.));

    if let Some(uid) = s.recipient {
        let u = app.user(uid);
        let name = u.map(|u| u.display_name.clone()).unwrap_or_else(|| SharedString::from(uid.0.to_string()));
        let handle = u.map(|u| u.name.clone()).unwrap_or_default();
        body = body.child(
            div()
                .mb(z(12.))
                .p(z(12.))
                .rounded(z(8.))
                .bg(c(tok(idx::BACKGROUND_MOD_MUTED)))
                .border_1()
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .flex()
                .items_center()
                .gap(z(8.))
                .child(avatar(u, 24.))
                .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).child(name))
                .when(!handle.is_empty(), |d| {
                    d.child(div().text_size(z(13.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_MUTED))).child(handle))
                }),
        );
    }

    body = body.child(
        div()
            .mb(z(8.))
            .text_size(z(16.))
            .line_height(z(20.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE)))
            .child(phoenix_i18n::t!("gift.choose_plan")),
    );

    for (i, plan) in GiftPlan::ALL.into_iter().enumerate() {
        let selected = s.plan == plan;
        let label = plan.title();
        let price = plan.price();
        let spoken: SharedString = format!("{label}, {price}").into();
        let row = div()
            .id(("gift-plan", i))
            .mb(z(12.))
            .p(z(12.))
            .rounded(z(12.))
            .cursor_pointer()
            .when(selected, |d| d.bg(c(tok(idx::BACKGROUND_SURFACE_HIGH))).border_2().border_color(c(tok(idx::BRAND_500))))
            .when(!selected, |d| d.border_1().border_color(c(tok(idx::BORDER_NORMAL))))
            .hover(|st| st.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
            .a11y_toggle(gpui::Role::RadioButton, selected, || spoken.clone())
            .on_click(cx.listener(move |_, _, _, cx| {
                slot::with(|st: &mut State| st.select(plan));
                cx.notify();
            }))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(z(10.))
                    .child(
                        div()
                            .size(z(20.))
                            .rounded_full()
                            .border_2()
                            .border_color(if selected { c(tok(idx::BRAND_500)) } else { c(tok(idx::INTERACTIVE_TEXT_DEFAULT)) })
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(selected, |d| d.child(div().size(z(10.)).rounded_full().bg(c(tok(idx::BRAND_500))))),
                    )
                    .child(icon(
                        if plan.is_nitro() { Icon::Nitro } else { Icon::Gift },
                        18.,
                        if selected { c(tok(idx::INTERACTIVE_TEXT_ACTIVE)) } else { c(tok(idx::INTERACTIVE_TEXT_DEFAULT)) },
                    ))
                    .child(
                        div()
                            .text_size(z(15.))
                            .line_height(z(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if selected { c(tok(idx::INTERACTIVE_TEXT_ACTIVE)) } else { c(tok(idx::INTERACTIVE_TEXT_DEFAULT)) })
                            .child(label),
                    )
                    .when(plan.has_discount(), |d| {
                        d.child(
                            div()
                                .px(z(8.))
                                .py(z(2.))
                                .rounded(z(16.))
                                .bg(c(tok(idx::GREEN_360)))
                                .text_size(z(11.))
                                .line_height(z(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui::white())
                                .child(phoenix_i18n::t!("gift.discount")),
                        )
                    }),
            )
            .child(
                div()
                    .text_size(z(15.))
                    .line_height(z(20.))
                    .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                    .text_color(if selected { c(tok(idx::INTERACTIVE_TEXT_ACTIVE)) } else { c(tok(idx::INTERACTIVE_TEXT_DEFAULT)) })
                    .child(price),
            );
        body = body.child(row);
    }

    if s.notice {
        body = body.child(
            div()
                .mt(z(4.))
                .p(z(12.))
                .rounded(z(8.))
                .bg(c(tok(idx::BACKGROUND_MOD_MUTED)))
                .border_1()
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .text_size(z(13.))
                .line_height(z(18.))
                .text_color(c(tok(idx::TEXT_SUBTLE)))
                .child(phoenix_i18n::t!("gift.no_purchase_notice")),
        );
    }

    let footer = div()
        .w_full()
        .flex()
        .gap(z(8.))
        .child(button("gift-cancel", phoenix_i18n::t!("common.cancel"), BtnKind::Secondary).flex_1().on_click(move |_, w, cx| close(w, cx)))
        .child(
            button("gift-next", phoenix_i18n::t!("gift.next"), BtnKind::Primary).flex_1().on_click(cx.listener(|_, _, _, cx| {
                slot::with(|st: &mut State| st.notice = true);
                cx.notify();
            })),
        )
        .into_any_element();

    card(480., phoenix_i18n::t!("nitro.gift"), Some(phoenix_i18n::t!("gift.subtitle")), body.into_any_element(), Some(footer), cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_nitro_yearly_without_notice() {
        let st = State::new(Some(Id(42)));
        assert_eq!(st.recipient, Some(Id(42)));
        assert_eq!(st.plan, GiftPlan::NitroYearly);
        assert!(!st.notice);
    }

    #[test]
    fn selecting_plan_resets_notice() {
        let mut st = State::new(None);
        st.notice = true;
        st.select(GiftPlan::BasicMonthly);
        assert_eq!(st.plan, GiftPlan::BasicMonthly);
        assert!(!st.notice);
    }

    #[test]
    fn annual_plans_carry_discount_badge() {
        assert!(GiftPlan::NitroYearly.has_discount());
        assert!(GiftPlan::BasicYearly.has_discount());
        assert!(!GiftPlan::NitroMonthly.has_discount());
        assert!(!GiftPlan::BasicMonthly.has_discount());
    }
}
