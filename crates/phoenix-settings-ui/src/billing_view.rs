use phoenix_ui_kit::a11y::A11yExt as _;
use std::marker::PhantomData;

use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::{controls::{self, BtnKind}, tag::Tag as _};

use crate::blocks::{B, desc_text, eid, tr};
use crate::host::SettingsHost;

pub struct Billing<H>(PhantomData<H>);

impl<H: SettingsHost> Billing<H> {
    pub const PAGE: &'static [B<H>] = &[
        B::Custom("sp.bl.t1", sources::<H>),
        B::Divider,
        B::Title("sp.bl.t2"),
        B::Custom("sp.bl.t2", history::<H>),
    ];
}

fn sources<H: SettingsHost>(_: &H, _: &mut Context<H>) -> AnyElement {
    let line = || div().h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE)));
    let data = crate::billing::get().unwrap_or_default();
    let has_sources = !data.sources.is_empty();
    let source_rows = data.sources.iter().enumerate().map(|(i, src)| {
        let logo = div().w(z(32.)).h(z(22.)).flex_none().rounded(z(3.)).flex().items_center().justify_center();
        let logo = if src.brand == "PayPal" {
            logo.bg(gpui::white()).child(gpui::img(crate::art::paypal()).size(z(18.)).object_fit(gpui::ObjectFit::Contain))
        } else {
            logo.bg(c(tok(idx::BACKGROUND_MOD_STRONG))).text_size(z(8.)).font_weight(FontWeight::BOLD)
                .text_color(c(tok(idx::TEXT_STRONG))).child(src.brand.clone())
        };
        div()
            .mt(z(if i == 0 { 52. } else { 16. }))
            .h(z(42.))
            .flex()
            .items_center()
            .gap(z(14.))
            .child(logo)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(z(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(z(8.))
                            .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_DEFAULT))).child(src.brand.clone()))
                            .when(src.default, |d| {
                                d.child(
                                    div().h(z(14.)).px(z(4.)).rounded(z(3.)).flex().items_center().bg(c(tok(idx::PRIMARY_500))).text_size(z(12.)).line_height(z(14.)).font_weight(FontWeight::SEMIBOLD)
                                        .text_color(gpui::white()).child(tr("sp.bl.default").to_uppercase()),
                                )
                            }),
                    )
                    .child(desc_text(src.sub.clone().into())),
            )
            .child(controls::button_sm(eid(format!("billing-edit-{i}")), tr("common.edit"), BtnKind::Secondary)
                .on_click(|_, _, cx| cx.open_url(crate::subscriptions::DISCORD_BILLING)))
            .into_any_element()
    });
    let title = tr("sp.bl.t1");
    let heading_id = phoenix_ui_kit::tag::id_for(|| format!("heading-{}", phoenix_ui_kit::tag::slug(&title)));
    let heading = div()
        .node_opt("heading", heading_id)
        .text_size(z(24.))
        .line_height(z(32.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::TEXT_STRONG)))
        .child(title);
    let country = data.country.as_deref().map(|cc| {
        let key = format!("country.{cc}");
        let name = tr(&key);
        let name = if *name == *key { cc.to_owned().into() } else { name };
        div().mt(z(4.)).h(z(18.67)).flex().items_center().child(desc_text(phoenix_i18n::t!("sp.bl.country", name = name)))
    });
    div()
        .flex()
        .flex_col()
        .child(heading)
        .children(country)
        .children(source_rows)
        .when(has_sources, |d| d.child(line().mt(z(16.))))
        .child(
            div()
                .mt(z(if has_sources { 16. } else { 50. }))
                .h(z(32.))
                .flex()
                .items_center()
                .child(
                    div().size(z(32.)).flex_none().flex().items_center().child(
                        div().w(z(32.)).h(z(22.)).rounded(z(2.)).bg(c(tok(idx::BRAND_500))).flex().items_center().justify_center()
                            .child(gpui::svg().path(phoenix_theme::icons::path("discord-logo")).size(z(16.)).text_color(gpui::white())),
                    ),
                )
                .child(div().ml(z(14.)).flex_1().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_DEFAULT))).child(tr("sp.bl.gift")))
                .child(controls::button_sm(eid("billing-redeem"), tr("sp.bl.redeem"), BtnKind::Secondary)
                    .on_click(|_, _, cx| cx.open_url(crate::subscriptions::DISCORD_BILLING))),
        )
        .child(line().mt(z(16.)))
        .child(
            div().mt(z(20.)).flex().justify_end().child(controls::button(eid("billing-add"), tr("sp.bl.add"), BtnKind::Primary)
                .on_click(|_, _, cx| cx.open_url(crate::subscriptions::DISCORD_BILLING))),
        )
        .into_any_element()
}

fn support() -> String {
    format!("https://support.discord.com/hc/{}/requests/new?ticket_form_id=360000118612", phoenix_i18n::locale().to_lowercase())
}

fn icon(p: &crate::billing::Payment) -> AnyElement {
    use crate::billing::ReceiptIcon as I;
    match p.icon {
        I::Nitro => div().mr(z(10.)).size(z(24.)).flex_none().rounded_full().flex().items_center().justify_center()
            .bg(gpui::linear_gradient(135., gpui::linear_color_stop(c(tok(idx::PREMIUM_TIER_2_PURPLE_FOR_GRADIENTS)), 0.), gpui::linear_color_stop(c(tok(idx::PREMIUM_TIER_2_PINK_FOR_GRADIENTS)), 1.)))
            .child(gpui::svg().path(phoenix_theme::icons::path("nitro")).size(z(16.)).text_color(gpui::white())).into_any_element(),
        I::NitroBasic => div().mr(z(10.)).size(z(24.)).flex_none().rounded(z(4.5)).overflow_hidden().flex().items_center().justify_center().bg(c(tok(idx::BACKGROUND_MOD_NORMAL)))
            .child(gpui::svg().path(phoenix_theme::icons::path("nitro")).size(z(16.)).text_color(c(tok(idx::ICON_DEFAULT)))).into_any_element(),
        I::Shop | I::Application => gpui::svg().path(phoenix_theme::icons::path("shop")).mr(z(10.)).size(z(20.)).flex_none().text_color(c(tok(idx::TEXT_STRONG))).into_any_element(),
    }
}

fn amount(p: &crate::billing::Payment, s: String) -> Div {
    div().flex().items_center().gap(z(4.)).whitespace_nowrap()
        .when(p.orbs, |d| d.child(gpui::svg().path(phoenix_theme::icons::path("orbs")).size(z(16.)).text_color(c(tok(idx::TEXT_STRONG)))))
        .child(s)
}

fn detail(label: SharedString, value: impl IntoElement, first: bool) -> Div {
    div().mt(z(if first { 20. } else { 12. })).flex().justify_between().text_size(z(14.)).line_height(z(19.6)).text_color(c(tok(idx::TEXT_DEFAULT)))
        .child(label).child(value)
}

fn refund(r: &crate::billing::Refund) -> Div {
    use crate::billing::{POLICY_GIFT, POLICY_IN_GAME};
    let link = |t: SharedString| {
        div().id(eid(format!("billing-help-{t}"))).a11y_named(gpui::Role::Link, { let t = t.clone(); move || t }).text_color(c(tok(idx::TEXT_LINK))).cursor_pointer().child(t)
            .on_click(|_, _, cx| cx.open_url(&support()))
    };
    let body = match (r.window, r.policy) {
        (None, POLICY_IN_GAME) => div().flex().flex_wrap().child(tr("sp.bl.in_game")).child(link(tr("sp.bl.in_game_link"))),
        (None, _) => div().child(tr("sp.bl.no_refund")),
        (Some((days, _)), policy) => {
            let gift = policy == POLICY_GIFT;
            if r.eligible {
                let k = if gift { "sp.bl.refund_gift_ok" } else { "sp.bl.refund_ok" };
                div().flex().flex_wrap().child(phoenix_i18n::t!(k, n = days)).child(link(tr("sp.bl.refund_help")))
            } else {
                div().child(phoenix_i18n::t!(if gift { "sp.bl.refund_gift_no" } else { "sp.bl.refund_no" }, n = days))
            }
        }
    };
    let mut col = div().flex().flex_col().text_size(z(14.)).line_height(z(19.6)).text_color(c(tok(idx::TEXT_DEFAULT))).child(body);
    if r.policy != POLICY_IN_GAME {
        let criteria = r.window.map(|(_, since)| {
            let ago = match since {
                0 => tr("sp.bl.today"),
                1 => phoenix_i18n::t!("sp.bl.day_ago", n = since),
                _ => phoenix_i18n::t!("sp.bl.days_ago", n = since),
            };
            div().mr(z(16.)).flex().flex_col()
                .child(div().mt(z(20.)).mb(z(8.)).text_size(z(14.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(tr("sp.bl.purchase_date")))
                .child(div().flex().items_center()
                    .child(gpui::svg().path(phoenix_theme::icons::path(if r.eligible { "check" } else { "close-small" })).mr(z(8.)).size(z(16.)).text_color(c(tok(idx::TEXT_DEFAULT))))
                    .child(ago))
        });
        col = col.child(
            div().flex().items_end().justify_between()
                .child(div().flex().children(criteria))
                .child(div().id("billing-report").a11y_named(gpui::Role::Link, || tr("sp.bl.report")).text_color(c(tok(idx::TEXT_LINK))).cursor_pointer().child(tr("sp.bl.report"))
                    .on_click(|_, _, cx| cx.open_url(&support()))),
        );
    }
    div().flex().flex_col()
        .child(div().mt(z(20.)).pt(z(20.)).mb(z(8.)).border_t_1().border_color(c(tok(idx::PRIMARY_500))).text_size(z(16.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).child(tr("sp.bl.issues")))
        .child(col)
}

fn expanded(p: &crate::billing::Payment) -> gpui::Stateful<Div> {
    let id = p.id.clone();
    let copied = COPIED.read().as_deref() == Some(id.as_str());
    let copy = div().id(eid(format!("billing-copy-{id}"))).a11y_button(|| phoenix_i18n::t!("common.copy")).cursor_pointer().child(id.clone())
        .tooltip(phoenix_ui_kit::tooltip::tip(tr(if copied { "sp.bl.copied" } else { "sp.bl.copy" })))
        .on_click(move |_, w, cx| {
            cx.stop_propagation();
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(id.clone()));
            *COPIED.write() = Some(id.clone());
            w.refresh();
        });
    let mut list = div().flex().flex_col();
    let mut first = true;
    if let Some(sub) = &p.subtotal {
        list = list.child(detail(p.description.clone().into(), amount(p, sub.clone()), first))
            .child(detail(tr("sp.bl.tax"), amount(p, p.tax.clone()), false));
        first = false;
    }
    list = list.child(detail(tr("sp.bl.total"), amount(p, p.total.clone()), first));
    if let Some(r) = &p.refunded {
        list = list.child(detail(tr("sp.bl.refunded"), amount(p, r.clone()), false))
            .child(detail(tr("sp.bl.net"), amount(p, p.amount.clone()), false));
    }
    list = list.child(detail(tr("sp.bl.payment_id"), copy, false));
    div()
        .id(eid(format!("billing-exp-{}", p.id)))
        .a11y_named(gpui::Role::Group, || phoenix_i18n::t!("a11y.payment_details"))
        .p(z(16.))
        .flex()
        .flex_col()
        .cursor_default()
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(div().mb(z(8.)).text_size(z(16.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).child(tr("sp.bl.details")))
        .child(div().flex().flex_col().text_size(z(14.)).line_height(z(19.6)).text_color(c(tok(idx::TEXT_DEFAULT)))
            .children(p.source.clone())
            .child(list))
        .children(p.refund.as_ref().map(refund))
}

static COPIED: parking_lot::RwLock<Option<String>> = parking_lot::RwLock::new(None);

fn pager<H: SettingsHost>(page: usize, pages: usize, cx: &mut Context<H>) -> Div {
    let hair = phoenix_ui_kit::viewport::hairline_css();
    let arrow = |id: &'static str, icon: &'static str, label: &'static str, enabled: bool, to: usize, cx: &mut Context<H>| {
        div().id(id).a11y_button(|| tr(label)).size(z(38. + hair * 2.)).flex_none().rounded(z(8.)).border(z(hair)).border_color(gpui::transparent_black()).flex().items_center().justify_center()
            .tooltip(phoenix_ui_kit::tooltip::tip(tr(label)))
            .child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(20.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))))
            .when(!enabled, |d| d.opacity(0.5).cursor_not_allowed())
            .when(enabled, |d| d.cursor_pointer().hover(|h| h.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
                .on_click(cx.listener(move |a, _, _, cx| crate::billing::go_to(to, a, cx))))
    };
    div().node("pager", || "billing-pager".into()).w_full().py(z(20.)).flex().justify_center().child(
        div().p(z(4.)).flex().items_center().gap(z(8.)).rounded(z(12.)).border(z(hair)).border_color(c(tok(idx::BORDER_SUBTLE)))
            .child(arrow("billing-prev", "chevron-small-left", "sp.bl.prev", page > 0, page.saturating_sub(1), cx))
            .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_DEFAULT))).whitespace_nowrap()
                .child(phoenix_i18n::t!("sp.bl.page", n = page + 1)))
            .child(arrow("billing-next", "chevron-small-right", "sp.bl.next", page + 1 < pages, page + 1, cx)),
    )
}

fn history<H: SettingsHost>(_: &H, cx: &mut Context<H>) -> AnyElement {
    let Some(data) = crate::billing::get() else {
        return div().into_any_element();
    };
    let pays = data.payments;
    if pays.is_empty() {
        let t = if data.failed { "sp.bl.failed" } else { "sp.bl.empty" };
        return div().mt(z(-1.)).child(desc_text(tr(t))).into_any_element();
    }
    let pages = crate::billing::num_pages(pays.len());
    let page = crate::billing::current_page().min(pages - 1);
    let shown = crate::billing::page(&pays, page);
    let hair = phoenix_ui_kit::viewport::hairline_css();
    let col = |t: &str| div().text_size(z(12.)).line_height(z(12.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_DEFAULT))).child(tr(t));
    div()
        .mt(z(-1.))
        .flex()
        .flex_col()
        .child(
            div()
                .node("history", || "billing-history".into())
                .mt(z(3.))
                .border(z(hair))
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .rounded(z(8.))
                .overflow_hidden()
                .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
                .flex()
                .flex_col()
                .child(div()
                .node("head", || "billing-history-head".into())
                .h(z(52. + hair))
                .flex()
                .items_center()
                .border_b(z(hair))
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .child(div().ml(z(21.)).w(z(130.)).flex_none().child(col("sp.bl.date")))
                .child(div().flex_1().child(col("sp.bl.desc")))
                .child(div().mr(z(64.)).child(col("sp.bl.amount"))))
                .child(div().pr(z(8.)).flex().flex_col().border_b(z(hair)).border_color(c(tok(idx::BORDER_SUBTLE))).children(shown.iter().enumerate().map(|(i, p)| {
                    let open = crate::billing::is_open(&p.id);
                    let id = p.id.clone();
                    let summary = div()
                        .id(eid(format!("billing-row-{}", p.id)))
                        .a11y_button(|| phoenix_i18n::t!("a11y.payment_details"))
                        .h(z(56.))
                        .px(z(16.))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .when(open, |d| d.bg(c(tok(idx::BACKGROUND_MOD_MUTED))))
                        .when(!open, |d| d.hover(|h| h.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))))
                        .on_click(move |_, w, _| {
                            crate::billing::toggle(&id);
                            w.refresh();
                        })
                        .child(div().w(z(131.)).flex_none().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(p.date.clone()))
                        .child(
                            div().flex_1().min_w_0().mr(z(8.)).flex().items_center()
                                .child(icon(p))
                                .child(div().text_size(z(16.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_STRONG))).truncate().child(p.description.clone()))
                                .when(p.gift, |d| d.child(
                                    div().id(eid(format!("billing-gift-{}", p.id))).ml(z(10.)).tooltip(phoenix_ui_kit::tooltip::tip(tr("sp.bl.was_gift")))
                                        .child(gpui::svg().path(phoenix_theme::icons::path("gift")).size(z(16.)).text_color(c(tok(idx::TEXT_DEFAULT)))),
                                )),
                        )
                        .child(amount(p, p.amount.clone()).text_size(z(16.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_STRONG))))
                        .child(gpui::svg().path(phoenix_theme::icons::path(if open { "chevron-up" } else { "chevron" })).ml(z(20.)).size(z(24.)).flex_none().text_color(c(tok(idx::TEXT_STRONG))));
                    div()
                        .node("receipt", move || format!("billing-receipt-{i}"))
                        .flex()
                        .flex_col()
                        .when(open, |d| d.bg(c(tok(idx::BACKGROUND_MOD_MUTED))))
                        .border_b(z(hair))
                        .border_color(c(tok(idx::BORDER_SUBTLE)))
                        .child(summary)
                        .when(open, |d| d.child(expanded(p)))
                })))
                .when(pages > 1 || data.cursor.is_some(), |d| d.child(pager(page, pages, cx))),
        )
        .into_any_element()
}
