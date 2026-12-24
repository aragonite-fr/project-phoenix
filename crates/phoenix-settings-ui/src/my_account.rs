use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Stateful, Styled, Window, div, prelude::*};
use phoenix_backend::types::account as acct_info;
use phoenix_i18n::t;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{self, BtnKind};

use crate::account_view as acct;
use crate::blocks::query;
use crate::nested::{self, NestedHost};
use crate::state::Nested;
use crate::view::{divider, field_row, filtered};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountEdit {
    Email,
    Phone,
    Username,
    Password,
}

pub trait MyAccountHost: NestedHost {
    fn edit_account(&mut self, edit: AccountEdit, window: &mut Window, cx: &mut Context<Self>);
    fn start_removal(&mut self, delete: bool, window: &mut Window, cx: &mut Context<Self>);
}

fn masked_value<H: MyAccountHost>(shown: bool, v: String, masked: String, id: &'static str, flip: fn(&mut H), cx: &mut Context<H>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(z(4.))
        .child(acct::value(if shown { v } else { masked }))
        .child(acct::reveal_button(id, shown, flip, cx))
        .into_any_element()
}

pub fn removal_rows<H: MyAccountHost>(cx: &mut Context<H>) -> Vec<AnyElement> {
    let disable = controls::button("acct-disable", t!("settings.account.disable_btn"), BtnKind::CriticalSecondary)
        .on_click(cx.listener(|a: &mut H, _, w, cx| a.start_removal(false, w, cx)));
    let delete = controls::button("acct-delete", t!("settings.account.delete_btn"), BtnKind::Critical).on_click(cx.listener(|a: &mut H, _, w, cx| a.start_removal(true, w, cx)));
    vec![
        controls::control_item(t!("settings.account.disable"), Some(t!("settings.account.disable_d")), Some(disable.into_any_element()))
            .into_any_element(),
        controls::control_item(t!("settings.account.close"), Some(t!("settings.account.close_d")), Some(delete.into_any_element()))
            .into_any_element(),
    ]
}

pub fn render<H: MyAccountHost>(app: &H, cx: &mut Context<H>) -> Div {
    let me = app.me();
    let info = acct_info::info();
    let (reveal_em, reveal_ph) = if app.prefs().local.streamer_hides_info() {
        (false, false)
    } else {
        app.settings().map_or((false, false), |s| (s.reveal_email, s.reveal_phone))
    };
    let trailing = |val: AnyElement, btn: Stateful<Div>| div().flex().items_center().gap(z(20.)).child(val).child(btn).into_any_element();
    let edit = |id: &'static str, label: SharedString, kind: AccountEdit| {
        controls::button(id, label, BtnKind::Secondary).on_click(cx.listener(move |a: &mut H, _, w, cx| a.edit_account(kind, w, cx)))
    };
    let edit_em = edit("edit-em", if info.email.is_some() { t!("common.edit") } else { t!("common.add") }, AccountEdit::Email);
    let edit_ph = edit("edit-ph", if info.phone.is_some() { t!("common.edit") } else { t!("common.add") }, AccountEdit::Phone);
    let edit_un = edit("edit-un", t!("common.edit"), AccountEdit::Username);
    let change_pw = edit("change-pw", t!("common.edit"), AccountEdit::Password);
    let email_row = match info.email.clone() {
        Some(e) => {
            let m = acct::mask_email(&e);
            let v = masked_value(reveal_em, e, m, "reveal-email", |a: &mut H| {
                if let Some(s) = a.settings_mut() {
                    s.reveal_email = !s.reveal_email;
                }
            }, cx);
            controls::control_item(t!("settings.account.email"), None, Some(trailing(v, edit_em)))
        }
        None => controls::control_item(t!("settings.account.email"), None, Some(trailing(acct::value(t!("settings.account.no_email")).into_any_element(), edit_em))),
    }
    .into_any_element();
    let phone_row = match info.phone.clone() {
        Some(p) => {
            let m = acct::mask_phone(&p);
            let v = masked_value(reveal_ph, p, m, "reveal-phone", |a: &mut H| {
                if let Some(s) = a.settings_mut() {
                    s.reveal_phone = !s.reveal_phone;
                }
            }, cx);
            controls::control_item(t!("settings.account.phone"), None, Some(trailing(v, edit_ph))).into_any_element()
        }
        None => field_row(t!("settings.account.phone"), t!("settings.account.no_phone"), Some(edit_ph.into_any_element())),
    };
    let link_row = |id: &'static str, title: SharedString, v: Option<SharedString>, to: Nested| {
        controls::control_item(title.clone(), None, Some(acct::value_chevron(v)))
            .id(id)
            .a11y_button(|| title)
            .cursor_pointer()
            .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
            .on_click(cx.listener(move |a: &mut H, _, _, cx| nested::open(a, to, cx)))
            .into_any_element()
    };
    let devices = acct::sessions().map(|n| t!("settings.account.devices_n", n = n));
    let q = query(app, cx);
    let tr = |k: &str| t!(k);
    let info_rows = vec![
        (tr("settings.account.username"), field_row(t!("settings.account.username"), me.name.clone(), Some(edit_un.into_any_element()))),
        (tr("settings.account.email"), email_row),
        (tr("settings.account.phone"), phone_row),
    ];
    let security_rows = vec![
        (
            tr("settings.account.password"),
            controls::control_item(t!("settings.account.password"), None, Some(change_pw.into_any_element())).into_any_element(),
        ),
        (
            tr("settings.account.mfa"),
            link_row(
                "acct-mfa",
                t!("settings.account.mfa"),
                Some(if info.mfa { t!("settings.account.mfa_on") } else { t!("settings.account.mfa_off") }),
                Nested::Mfa,
            ),
        ),
        (tr("settings.account.devices"), link_row("acct-devices", t!("settings.account.devices"), devices, Nested::Devices)),
    ];
    let mut standing_labels = Vec::new();
    if info.adult.is_some() {
        standing_labels.push(tr("settings.account.age_group"));
    }
    standing_labels.push(tr("settings.account.status"));
    let standing_rows = standing_labels.into_iter().zip(acct::standing_rows(&info, cx)).collect();
    let family_rows = vec![(
        tr("settings.account.family_setup"),
        controls::control_item(t!("settings.account.family_setup"), Some(t!("settings.account.family_d")), Some(acct::value_chevron(None)))
            .id("acct-family")
            .a11y_button(|| phoenix_i18n::t!("settings.family.hero_title"))
            .cursor_pointer()
            .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
            .on_click(cx.listener(|a: &mut H, _, _, cx| nested::open(a, Nested::FamilyCenter, cx)))
            .into_any_element(),
    )];
    let removal: Vec<(SharedString, AnyElement)> = [tr("settings.account.disable"), tr("settings.account.close")].into_iter().zip(removal_rows(cx)).collect();
    let sections: Vec<Div> = [
        filtered(&q, Some(t!("settings.account.info")), info_rows),
        filtered(&q, Some(t!("settings.account.security")), security_rows),
        filtered(&q, Some(t!("settings.account.status")), standing_rows),
        filtered(&q, Some(t!("settings.account.family")), family_rows),
        filtered(&q, None, removal),
    ]
    .into_iter()
    .flatten()
    .collect();
    let last = sections.len().saturating_sub(1);
    div().children(sections.into_iter().enumerate().map(|(i, d)| if i < last { d.child(divider()) } else { d }))
}
