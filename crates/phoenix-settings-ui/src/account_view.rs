use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_backend::types::account::AccountInfo;
use phoenix_theme::{c, generated::idx, tok, z};

use crate::host::SettingsHost;
use crate::nested::NestedHost;
use crate::widgets::linked_desc;

pub fn mask_email(e: &str) -> String {
    match e.split_once('@') {
        Some((local, domain)) => format!("{}@{domain}", "*".repeat(local.chars().count())),
        None => "*".repeat(e.chars().count()),
    }
}

pub fn mask_phone(p: &str) -> String {
    let n = p.chars().count();
    p.chars().enumerate().map(|(i, ch)| if i + 4 < n { '*' } else { ch }).collect()
}

pub fn value(t: impl Into<SharedString>) -> Div {
    div()
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .whitespace_nowrap()
        .child(t.into())
}

pub fn value_chevron(v: Option<SharedString>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(z(16.))
        .children(v.map(value))
        .child(gpui::svg().path(phoenix_theme::icons::path("mod/chevron-large-right")).size(z(24.)).text_color(c(tok(idx::INTERACTIVE_ICON_DEFAULT))))
        .into_any_element()
}

pub fn reveal_button<H: SettingsHost>(id: &'static str, shown: bool, on: impl Fn(&mut H) + 'static, cx: &mut Context<H>) -> AnyElement {
    div()
        .id(id)
        .a11y_button(|| if shown { phoenix_i18n::t!("common.hide") } else { phoenix_i18n::t!("common.reveal") })
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::TEXT_BRAND)))
        .cursor_pointer()
        .on_click(cx.listener(move |a, _, _, cx| {
            on(a);
            cx.notify();
        }))
        .child(if shown { phoenix_i18n::t!("common.hide") } else { phoenix_i18n::t!("common.reveal") })
        .into_any_element()
}

fn leading_item(icon: &'static str, bg: gpui::Hsla, title: SharedString, desc: SharedString, trailing: AnyElement) -> AnyElement {
    div()
        .flex()
        .gap(z(12.))
        .mx(z(-12.))
        .p(z(12.))
        .min_h(z(48.))
        .rounded(z(16.))
        .child(
            div().w(z(48.)).flex_none().flex().items_center().child(
                div()
                    .size(z(48.))
                    .rounded(z(8.))
                    .bg(bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(24.)).text_color(c(tok(idx::TEXT_DEFAULT)))),
            ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .justify_center()
                .gap(z(4.))
                .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(title))
                .child(linked_desc(desc)),
        )
        .child(div().flex_none().flex().items_center().child(trailing))
        .into_any_element()
}

pub fn standing_rows<H: NestedHost>(info: &AccountInfo, cx: &mut Context<H>) -> Vec<AnyElement> {
    let mut rows = Vec::new();
    if let Some(adult) = info.adult {
        rows.push(leading_item(
            "user-circle",
            c(tok(idx::BACKGROUND_MOD_MUTED)),
            phoenix_i18n::t!("settings.account.age_group"),
            if adult { phoenix_i18n::t!("settings.account.age_adult_d") } else { phoenix_i18n::t!("settings.account.age_teen_d") },
            value(if adult { phoenix_i18n::t!("settings.account.age_adult") } else { phoenix_i18n::t!("settings.account.age_teen") }).into_any_element(),
        ));
    }
    let mut ok = c(tok(idx::STATUS_POSITIVE));
    ok.a = 0.078;
    let state = crate::nested::account_standing();
    rows.push(
        div()
            .id("acct-standing")
            .a11y_button(|| phoenix_i18n::t!("settings.account.status"))
            .cursor_pointer()
            .on_click(cx.listener(|a, _, _, cx| crate::nested::open(a, crate::nested::Nested::Standing, cx)))
            .child(leading_item("check", ok, phoenix_i18n::t!("settings.account.status"), state.description(), value_chevron(Some(state.label()))))
            .into_any_element(),
    );
    rows
}

pub fn owns_team(teams: &serde_json::Value, me: u64) -> bool {
    teams.as_array().is_some_and(|a| a.iter().any(|t| t.get("owner_user_id").and_then(serde_json::Value::as_str).and_then(|s| s.parse::<u64>().ok()) == Some(me)))
}

pub fn sessions() -> Option<usize> {
    crate::sessions::list().map(|l| l.len())
}

#[cfg(test)]
mod tests {
    #[test]
    fn owns_team_reads_the_owner() {
        let teams = serde_json::json!([{ "id": "1", "owner_user_id": "7" }, { "id": "2", "owner_user_id": "8" }]);
        assert!(super::owns_team(&teams, 8));
        assert!(!super::owns_team(&teams, 9));
        assert!(!super::owns_team(&serde_json::Value::Null, 7));
    }

    #[test]
    fn masks_like_the_client() {
        assert_eq!(super::mask_email("abc@gmail.com"), "***@gmail.com");
        assert_eq!(super::mask_phone("+33612344599"), "********4599");
        assert_eq!(super::mask_phone("12"), "12");
    }
}
