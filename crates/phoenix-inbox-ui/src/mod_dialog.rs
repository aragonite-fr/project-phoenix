use gpui::{AnyElement, App, Context, FontWeight, ParentElement, SharedString, Styled, Window, div, prelude::*};
use phoenix_backend::backend::Backend as _;
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};

use crate::{
    host::InboxHost,
    moderation::{BAN_HISTORY, BAN_REASONS, TIMEOUTS, countdown_label, reason_area_key},
    state::{ModDialog, ModKind},
};

fn mod_heading(s: impl Into<SharedString>, required: bool) -> gpui::Div {
    div()
        .flex()
        .gap(z(4.))
        .text_size(z(12.))
        .line_height(z(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(tok(idx::TEXT_STRONG)))
        .child(s.into())
        .when(required, |d| d.child(div().text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL))).child("*")))
}

fn mod_reason_area<H: InboxHost>(guild: Id, kind: ModKind, rows: usize, placeholder: Option<SharedString>, cx: &mut Context<H>) -> AnyElement {
    let key = reason_area_key(kind);
    let empty = H::reason_area_value(guild, key, cx).is_none_or(|v| v.is_empty());
    let h = rows as f32 * 20. + 22.;
    let field = H::reason_area_field(guild, key, rows, h, cx);
    match placeholder.filter(|_| empty) {
        Some(p) => div()
            .relative()
            .child(field)
            .child(div().absolute().top(z(11.)).left(z(11.)).right(z(11.)).text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_MUTED))).child(p))
            .into_any_element(),
        None => field.into_any_element(),
    }
}

#[allow(clippy::too_many_arguments)]
fn mod_dropdown<H: InboxHost>(
    id: &'static str,
    title: SharedString,
    slot: u8,
    d: ModDialog,
    options: Vec<SharedString>,
    selected: usize,
    pick: impl Fn(&mut ModDialog, usize) + 'static,
    cx: &mut Context<H>,
) -> AnyElement {
    let (e1, e2) = (cx.entity(), cx.entity());
    let toggle: std::rc::Rc<dyn Fn(&mut App)> = std::rc::Rc::new(move |cx: &mut App| {
        let e1 = e1.clone();
        cx.defer(move |cx| {
            e1.update(cx, |a, cx| {
                if let Some(m) = a.moderation_mut() {
                    m.open_select = if m.open_select == Some(slot) { None } else { Some(slot) };
                }
                cx.notify();
            })
        });
    });
    let pick = std::rc::Rc::new(pick);
    let pick: crate::host::OnPick = std::rc::Rc::new(move |i: usize, _: &mut Window, cx: &mut App| {
        let (e2, pick) = (e2.clone(), pick.clone());
        cx.defer(move |cx| {
            e2.update(cx, |a, cx| {
                if let Some(m) = a.moderation_mut() {
                    pick(m, i);
                    m.open_select = None;
                }
                cx.notify();
            })
        });
    });
    H::dropdown(id, title, options, selected, d.open_select == Some(slot), toggle, pick, cx)
}

fn duration_buttons<H: InboxHost>(d: ModDialog, secs: u64, cx: &mut Context<H>) -> gpui::Div {
    let mut row = div().flex().w_full();
    let last = TIMEOUTS.len() - 1;
    for (i, (label, s)) in TIMEOUTS.iter().enumerate() {
        let on = secs == *s;
        let value = *s;
        row = row.child(
            div()
                .id(("timeout-opt", i as u64))
                .flex_auto()
                .min_w(z(36.))
                .py(z(6.))
                .border_t_1()
                .border_b_1()
                .border_r_1()
                .when(i == 0, |b| b.border_l_1().rounded_l(z(8.)))
                .when(i == last, |b| b.rounded_r(z(8.)))
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .cursor_pointer()
                .when(on, |b| b.bg(c(tok(idx::BRAND_500))))
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(if on { idx::WHITE } else { idx::TEXT_DEFAULT })))
                .child(div().truncate().child(phoenix_i18n::t!(label)))
                .on_click(cx.listener(move |a, _, _, cx| {
                    if let Some(m) = a.moderation_mut()
                        && m.guild == d.guild
                    {
                        m.kind = ModKind::Timeout(value);
                    }
                    cx.notify();
                })),
        );
    }
    row
}

pub fn moderation_dialog<H: InboxHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let d = app.moderation()?;
    let user = app.user(d.user);
    let username = user.map(|u| u.name.to_string()).unwrap_or_else(|| phoenix_i18n::t!("common.this_user").to_string());
    let shown = user.map(|u| if u.display_name.is_empty() { u.name.to_string() } else { u.display_name.to_string() }).unwrap_or_else(|| username.clone());
    let text_el = |s: String| div().text_color(c(tok(idx::TEXT_DEFAULT))).child(s).into_any_element();
    let (title, confirm, danger, body): (String, SharedString, bool, Vec<AnyElement>) = match d.kind {
        ModKind::Timeout(0) => {
            let units = [phoenix_i18n::t!("mod2.unit_d"), phoenix_i18n::t!("mod2.unit_h"), phoenix_i18n::t!("mod2.unit_m"), phoenix_i18n::t!("mod2.unit_s")];
            let left = app
                .backend()
                .member_timeout_until(d.guild, d.user)
                .and_then(|u| chrono::DateTime::parse_from_rfc3339(&u).ok())
                .map(|u| countdown_label(u.timestamp() - chrono::Utc::now().timestamp(), units.each_ref().map(|u| u.as_ref())))
                .unwrap_or_default();
            phoenix_ui_kit::ticker::keep_ticking(cx);
            let marker = "\u{1}";
            let full = phoenix_i18n::t!("mod2.remove_left", name = username, left = marker).to_string();
            let at = full.find(marker).unwrap_or(full.len());
            let full = full.replacen(marker, &left, 1);
            let hl = gpui::HighlightStyle { color: Some(c(tok(idx::TEXT_STRONG))), font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() };
            let line = div().text_color(c(tok(idx::TEXT_DEFAULT))).child(gpui::StyledText::new(full).with_highlights([(at..at + left.len(), hl)])).into_any_element();
            (
                phoenix_i18n::t!("mod2.remove_title").to_string(),
                phoenix_i18n::t!("mod2.remove_confirm"),
                true,
                vec![
                    line,
                    text_el(phoenix_i18n::t!("mod2.remove_body").to_string()),
                ],
            )
        }
        ModKind::Timeout(secs) => (
            phoenix_i18n::t!("mod.timeout_user", name = shown).to_string(),
            phoenix_i18n::t!("mod2.timeout"),
            false,
            vec![
                text_el(phoenix_i18n::t!("mod2.timeout_sub").to_string()),
                div()
                    .flex()
                    .flex_col()
                    .gap(z(16.))
                    .child(div().flex().flex_col().gap(z(8.)).child(mod_heading(phoenix_i18n::t!("mod2.duration"), false)).child(duration_buttons(d, secs, cx)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(z(8.))
                            .child(mod_heading(phoenix_i18n::t!("mod2.reason"), false))
                            .child(mod_reason_area(d.guild, d.kind, 4, Some(phoenix_i18n::t!("mod2.reason_ph")), cx)),
                    )
                    .into_any_element(),
            ],
        ),
        ModKind::Kick => (
            phoenix_i18n::t!("mod2.kick_title", name = username).to_string(),
            phoenix_i18n::t!("mod2.kick"),
            true,
            vec![
                text_el(phoenix_i18n::t!("mod2.kick_sub", name = format!("@{shown}")).to_string()),
                div()
                    .flex()
                    .flex_col()
                    .gap(z(8.))
                    .child(mod_heading(phoenix_i18n::t!("mod2.kick_reason"), false))
                    .child(mod_reason_area(d.guild, d.kind, 2, None, cx))
                    .into_any_element(),
            ],
        ),
        ModKind::Ban(del) => {
            let reasons: Vec<SharedString> = BAN_REASONS.iter().map(|k| phoenix_i18n::t!(k)).collect();
            let history: Vec<SharedString> = BAN_HISTORY.iter().map(|(k, _)| phoenix_i18n::t!(k)).collect();
            let at = BAN_HISTORY.iter().position(|(_, s)| *s == del).unwrap_or(1);
            let mut reason = div()
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(mod_heading(phoenix_i18n::t!("mod2.ban_reason"), true))
                .child(mod_dropdown("mod-ban-reason", phoenix_i18n::t!("mod2.ban_reason"), 0, d, reasons, d.ban_reason.unwrap_or(usize::MAX), |m, i| m.ban_reason = Some(i), cx));
            if d.ban_reason == Some(3) {
                reason = reason.child(mod_reason_area(d.guild, d.kind, 5, None, cx));
            }
            (
                phoenix_i18n::t!("mod2.ban_title", name = format!("@{shown}")).to_string(),
                phoenix_i18n::t!("mod2.ban"),
                true,
                vec![
                    div().into_any_element(),
                    div()
                        .flex()
                        .flex_col()
                        .gap(z(24.))
                        .child(reason)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(z(8.))
                                .child(mod_heading(phoenix_i18n::t!("mod2.delete_history"), false))
                                .child(mod_dropdown("mod-ban-history", phoenix_i18n::t!("mod2.delete_history"), 1, d, history, at, |m, i| m.kind = ModKind::Ban(BAN_HISTORY[i.min(BAN_HISTORY.len() - 1)].1), cx)),
                        )
                        .into_any_element(),
                ],
            )
        }
    };
    let (e1, e2) = (cx.entity(), cx.entity());
    Some(phoenix_ui_kit::modal::confirm_labeled(
        phoenix_ui_kit::modal::Confirm {
            title: title.into(),
            body,
            confirm_label: confirm,
            danger,
            on_confirm: std::rc::Rc::new(move |_, cx| e1.update(cx, |a, cx| a.confirm_moderation(cx))),
            on_cancel: std::rc::Rc::new(move |_, cx| e2.update(cx, |a, cx| a.close_moderation(cx))),
        },
        phoenix_i18n::t!("mod2.cancel"),
        {
            let e3 = cx.entity();
            std::rc::Rc::new(move |_, cx| e3.update(cx, |a, cx| a.close_moderation(cx)))
        },
    ))
}

