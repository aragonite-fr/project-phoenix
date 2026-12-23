use gpui::{div, prelude::*, AnyElement, FontWeight, SharedString};

use phoenix_model::Embed;
use phoenix_theme::{generated::idx, z};

use crate::host::ChatHost;
use crate::tk;

pub const SYSTEM_NOTIFICATION: &str = "safety_system_notification";
pub const POLICY_NOTICE: &str = "safety_policy_notice";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notification {
    pub header: String,
    pub icon: Option<String>,
    pub body: String,
    pub ctas: Vec<String>,
    pub timestamp: f64,
    pub theme: Option<String>,
    pub learn_more_link: Option<String>,
    pub classification_id: Option<String>,
}

fn field<'a>(e: &'a Embed, name: &str) -> Option<&'a str> {
    e.fields.iter().find(|f| f.name.as_ref() == name).map(|f| f.value.as_ref())
}

pub fn notification(e: &Embed) -> Option<Notification> {
    if e.kind.as_deref() != Some(SYSTEM_NOTIFICATION) || e.fields.is_empty() {
        return None;
    }
    Some(Notification {
        header: field(e, "header").unwrap_or_default().to_owned(),
        icon: field(e, "icon_type").map(str::to_owned),
        body: field(e, "body").unwrap_or_default().to_owned(),
        ctas: field(e, "ctas").unwrap_or_default().split(',').filter(|s| !s.is_empty()).map(str::to_owned).collect(),
        timestamp: field(e, "timestamp").and_then(|t| t.parse().ok()).unwrap_or(0.),
        theme: field(e, "theme").map(str::to_owned),
        learn_more_link: field(e, "learn_more_link").map(str::to_owned),
        classification_id: field(e, "classification_id").map(str::to_owned),
    })
}

pub fn policy_incident(e: &Embed) -> Option<f64> {
    if e.kind.as_deref() != Some(POLICY_NOTICE) || e.fields.is_empty() {
        return None;
    }
    field(e, "classification_id")?;
    field(e, "incident_time")?.parse().ok()
}

pub fn days_ago(ts: f64, now: f64) -> i64 {
    ((now - ts) / 86_400.).floor() as i64
}

pub fn age_text(days: i64) -> SharedString {
    match days {
        0 => phoenix_i18n::t!("safety.today"),
        1 => phoenix_i18n::t!("safety.yesterday"),
        n => phoenix_i18n::t!("safety.days_ago", n = n),
    }
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cta {
    Details,
    Learn,
}

pub fn ctas(n: &Notification) -> Vec<Cta> {
    n.ctas
        .iter()
        .filter_map(|c| match c.as_str() {
            "policy_violation_detail" if n.classification_id.is_some() => Some(Cta::Details),
            "learn_more_link" if n.learn_more_link.is_some() => Some(Cta::Learn),
            _ => None,
        })
        .collect()
}

fn content(icon: Option<AnyElement>, header: SharedString, age: SharedString, body: SharedString) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .p(z(12.))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .children(icon.map(|i| div().flex_none().size(z(14.)).mr(z(4.)).flex().items_center().justify_center().child(i)))
                .child(div().flex_1().min_w_0().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_DEFAULT)).child(header)),
        )
        .child(div().mt(z(4.)).text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_MUTED)).child(age))
        .child(div().w_full().mt(z(8.)).text_size(z(16.)).line_height(z(20.)).text_color(tk(idx::TEXT_MUTED)).child(body))
}

fn warning_icon() -> AnyElement {
    gpui::svg().path(phoenix_theme::icons::path("standing/warning")).size(z(14.)).text_color(tk(idx::ICON_FEEDBACK_CRITICAL)).into_any_element()
}

fn icon(kind: Option<&str>) -> Option<AnyElement> {
    match kind? {
        "default" => Some(gpui::svg().path(phoenix_theme::icons::path("megaphone")).size(z(14.)).text_color(tk(idx::TEXT_LINK)).into_any_element()),
        "danger" => Some(warning_icon()),
        _ => None,
    }
}

fn classification(id: Option<&str>) -> Option<u64> {
    id?.parse().ok()
}

pub fn render_notification<H: ChatHost>(n: &Notification, key: u64, entity: &gpui::Entity<H>) -> AnyElement {
    let danger = n.theme.as_deref() == Some("danger");
    let age = age_text(days_ago(n.timestamp, now()));
    let footer = div()
        .id(("safety-footer", key))
        .w_full()
        .flex()
        .rounded_b(z(8.))
        .text_color(gpui::white())
        .when(danger, |d| d.items_start().justify_center().bg(tk(idx::CONTROL_CRITICAL_PRIMARY_BACKGROUND_DEFAULT)))
        .when(!danger, |d| {
            d.items_center().justify_start().bg(tk(idx::BACKGROUND_MOD_NORMAL)).hover(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)))
        })
        .children(ctas(n).into_iter().enumerate().map(|(i, cta)| {
            let link = n.learn_more_link.clone();
            let violation = classification(n.classification_id.as_deref());
            let e = entity.clone();
            let label = match cta {
                Cta::Details => phoenix_i18n::t!("safety.see_details"),
                Cta::Learn => phoenix_i18n::t!("safety.learn_more"),
            };
            phoenix_ui_kit::a11y::named(div().id(("safety-cta", key.wrapping_mul(8).wrapping_add(i as u64))), gpui::Role::Button, || label.clone())
                .mx(z(8.))
                .py(z(8.))
                .text_size(z(16.))
                .line_height(z(20.))
                .cursor_pointer()
                .when(!danger, |d| d.text_color(tk(idx::TEXT_LINK)))
                .hover(|s| s.underline())
                .on_click(move |_, _, cx| match (cta, &link, violation) {
                    (Cta::Learn, Some(l), _) => cx.open_url(l),
                    (Cta::Details, _, Some(id)) => H::open_classification(&e, id, cx),
                    _ => {}
                })
                .child(label)
        }));
    div()
        .w_full()
        .flex()
        .flex_col()
        .rounded(z(8.))
        .bg(tk(idx::CARD_BACKGROUND_DEFAULT))
        .child(content(icon(n.icon.as_deref()), n.header.clone().into(), age, n.body.clone().into()))
        .child(footer)
        .into_any_element()
}

pub fn render_policy<H: ChatHost>(incident: f64, violation: Option<u64>, key: u64, entity: &gpui::Entity<H>) -> AnyElement {
    let age = age_text(days_ago(incident, now()));
    let e = entity.clone();
    phoenix_ui_kit::a11y::named(div().id(("safety-policy", key)), gpui::Role::Button, || phoenix_i18n::t!("safety.policy_title"))
        .w_full()
        .flex()
        .flex_col()
        .rounded(z(8.))
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .cursor_pointer()
        .on_click(move |_, _, cx| {
            if let Some(id) = violation {
                H::open_classification(&e, id, cx);
            }
        })
        .child(content(Some(warning_icon()), phoenix_i18n::t!("safety.policy_title"), age, phoenix_i18n::t!("safety.policy_body")))
        .child(
            div()
                .id(("safety-policy-footer", key))
                .flex()
                .flex_col()
                .items_start()
                .justify_center()
                .px(z(12.))
                .py(z(8.))
                .rounded_b(z(8.))
                .bg(tk(idx::CONTROL_CRITICAL_PRIMARY_BACKGROUND_DEFAULT))
                .hover(|s| s.bg(tk(idx::CONTROL_CRITICAL_PRIMARY_BACKGROUND_HOVER)))
                .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(gpui::white()).child(phoenix_i18n::t!("safety.learn_more_policy"))),
        )
        .into_any_element()
}

pub fn render<H: ChatHost>(e: &Embed, key: u64, entity: &gpui::Entity<H>) -> Option<AnyElement> {
    if let Some(n) = notification(e) {
        return Some(render_notification(&n, key, entity));
    }
    policy_incident(e).map(|t| render_policy(t, classification(field(e, "classification_id")), key, entity))
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_model::EmbedField;

    fn embed(kind: &str, fields: &[(&str, &str)]) -> Embed {
        Embed {
            kind: Some(kind.into()),
            fields: fields.iter().map(|(n, v)| EmbedField { name: (*n).into(), value: (*v).into(), inline: false }).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn reads_the_notification_fields_like_the_client() {
        let e = embed(
            SYSTEM_NOTIFICATION,
            &[
                ("icon_type", "default"),
                ("header", "Nous avons retiré une infraction de ton compte"),
                ("body", "Nous avons examiné"),
                ("timestamp", "1795909985.481306"),
                ("theme", "default"),
                ("ctas", "learn_more_link"),
                ("learn_more_link", "https://support.discord.com/hc/articles/1"),
                ("classification_id", "1576385058879438848"),
            ],
        );
        let n = notification(&e).unwrap();
        assert_eq!(n.icon.as_deref(), Some("default"));
        assert_eq!(n.ctas, vec!["learn_more_link".to_owned()]);
        assert!((n.timestamp - 1795909985.481306).abs() < 1e-3);
        assert_eq!(ctas(&n), vec![Cta::Learn]);
    }

    #[test]
    fn drops_ctas_without_their_target() {
        let n = Notification { ctas: vec!["policy_violation_detail".into(), "learn_more_link".into(), "other".into()], ..Default::default() };
        assert!(ctas(&n).is_empty());
        let n = Notification { classification_id: Some("1".into()), ..n };
        assert_eq!(ctas(&n), vec![Cta::Details]);
    }

    #[test]
    fn policy_notice_needs_a_classification_and_an_incident_time() {
        assert_eq!(policy_incident(&embed(POLICY_NOTICE, &[("classification_id", "1"), ("incident_time", "100.5")])), Some(100.5));
        assert_eq!(policy_incident(&embed(POLICY_NOTICE, &[("incident_time", "100")])), None);
        assert_eq!(policy_incident(&embed("rich", &[("classification_id", "1"), ("incident_time", "100")])), None);
    }

    #[test]
    fn age_counts_whole_days_like_moment() {
        assert_eq!(days_ago(0., 86_399.), 0);
        assert_eq!(days_ago(0., 86_400.), 1);
        assert_eq!(days_ago(0., 40. * 86_400.), 40);
    }
}
