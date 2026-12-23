use gpui::{
    AnyElement, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, svg,
};
use phoenix_model::{Id, Message};
use phoenix_text::richtext::RenderedMessage;
use phoenix_theme::{generated::idx, z};

use crate::tk;

pub const AVATAR_PNG: &str = "https://discord.com/assets/32336875baac6ac1.png";
pub const AVATAR_GIF: &str = "https://discord.com/assets/d9bd8932f55dc4ba.gif";

pub const CONTENT_BLOCK: usize = 0xA0;
pub const CHANNEL_BLOCK: usize = 0xA1;

pub const ACTION_SET_COMPLETED: u8 = 1;
pub const ACTION_DELETE_USER_MESSAGE: u8 = 3;
pub const ACTION_SUBMIT_FEEDBACK: u8 = 4;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Data {
    pub notification: bool,
    pub fields: Vec<(String, String)>,
    pub content: String,
}

impl Data {
    pub fn get(&self, k: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.as_str())
    }
}

pub fn data(msg: &Message) -> Option<Data> {
    let e = msg.embeds.first()?;
    let notification = match e.kind.as_deref() {
        Some("auto_moderation_message") => false,
        Some("auto_moderation_notification") => true,
        _ => return None,
    };
    Some(Data {
        notification,
        fields: e
            .fields
            .iter()
            .map(|f| (f.name.to_string(), f.value.to_string()))
            .collect(),
        content: e.description.as_deref().unwrap_or_default().to_string(),
    })
}

#[derive(Clone, Debug, PartialEq)]
pub enum Header {
    Plain(&'static str),
    Channel(&'static str),
    AppModal(&'static str),
    AppMessage(&'static str),
}

pub fn header(d: &Data, interaction_user_known: bool) -> Header {
    if d.get("quarantine_user").is_some() {
        let key = match d.get("quarantine_user_action") {
            Some("block_profile_update") => match d.get("block_profile_update_type") {
                Some("nickname_update") => Some("sys.am_nick_update"),
                Some("nickname_reset") => Some("sys.am_nick_reset"),
                _ => None,
            },
            Some("quarantine_user") => match d.get("quarantine_event") {
                Some("message_send") => Some("sys.am_q_message"),
                Some("guild_join") => Some("sys.am_q_join"),
                Some("username_update") => Some("sys.am_q_username"),
                Some("clan_tag_update") => Some("sys.am_q_tag"),
                _ => None,
            },
            Some("block_guest_join") => Some("sys.am_guest_join"),
            _ => None,
        };
        if let Some(k) = key {
            return Header::Plain(k);
        }
    }
    if let Some(o) = d.get("voice_channel_status_outcome") {
        return Header::Channel(if o == "blocked" {
            "sys.am_vc_blocked"
        } else {
            "sys.am_vc_flagged"
        });
    }
    if let Some(o) = d.get("guild_room_note_outcome") {
        return Header::Channel(if o == "blocked" {
            "sys.am_note_blocked"
        } else {
            "sys.am_note_flagged"
        });
    }
    let blocked = d.get("decision_outcome") == Some("blocked");
    if d.get("application_name").is_some() {
        if d.get("interaction_callback_type") == Some("MODAL") && interaction_user_known {
            return Header::AppModal(if blocked {
                "sys.am_appmsg_modal_blocked"
            } else {
                "sys.am_appmsg_modal_flagged"
            });
        }
        return Header::AppMessage(if blocked {
            "sys.am_appmsg_blocked"
        } else {
            "sys.am_appmsg_flagged"
        });
    }
    Header::Channel(if blocked {
        "sys.am_blocked"
    } else {
        "sys.am_flagged"
    })
}

pub fn interaction_user(d: &Data) -> Option<Id> {
    d.get("interaction_user_id")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(Id)
}

pub fn timeout_text(code: &str, raw: Option<&str>) -> Option<String> {
    let secs: f64 = raw?.trim().parse().ok()?;
    let t = |k: &str, n: &str| phoenix_i18n::t_in(code, k, &[("n", n)]).to_string();
    match secs as i64 {
        _ if secs.fract() != 0. => None,
        60 => Some(t("sys.am_dur_60s", "60")),
        300 => Some(t("sys.am_dur_mins", "5")),
        600 => Some(t("sys.am_dur_mins", "10")),
        3600 => Some(t("sys.am_dur_1h", "1")),
        86_400 => Some(t("sys.am_dur_1d", "1")),
        604_800 => Some(t("sys.am_dur_1w", "1")),
        _ => None,
    }
}

pub fn quarantine_field(code: &str, v: &str) -> String {
    let key = match v {
        "nickname" => "sys.am_field_nickname",
        "display_name" => "sys.am_field_display",
        "clan_tag" => "sys.am_field_tag",
        _ => "sys.am_field_username",
    };
    capitalize(&phoenix_i18n::t_in(code, key, &[]))
}

pub fn capitalize(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            let mut ch = w.chars();
            match ch.next() {
                Some(f) => f.to_uppercase().collect::<String>() + ch.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Clone, Debug, PartialEq)]
pub enum Foot {
    Text(String),
    Dot,
}

pub fn footer(code: &str, d: &Data) -> Vec<Foot> {
    let t = |k: &str, var: &str, v: &str| phoenix_i18n::t_in(code, k, &[(var, v)]).to_string();
    let mut out = Vec::new();
    if let Some(k) = d.get("keyword") {
        out.push(Foot::Text(t("sys.am_keyword", "k", k)));
        out.push(Foot::Dot);
    }
    if let Some(r) = d.get("rule_name") {
        out.push(Foot::Text(t("sys.am_rule", "r", r)));
    }
    if let Some(dur) = timeout_text(code, d.get("timeout_duration")) {
        out.push(Foot::Dot);
        out.push(Foot::Text(t("sys.am_timeout", "d", &dur)));
    }
    if let Some(q) = d.get("quarantine_user") {
        out.push(Foot::Dot);
        out.push(Foot::Text(t(
            "sys.am_reason",
            "r",
            &quarantine_field(code, q),
        )));
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertAction {
    pub action_type: u8,
    pub actor: Option<String>,
    pub ts: Option<String>,
}

pub fn alert_actions(d: &Data) -> Option<Vec<AlertAction>> {
    let v: serde_json::Value = serde_json::from_str(d.get("alert_actions_execution")?).ok()?;
    let obj = v.get("actions")?.as_object()?;
    let mut out: Vec<AlertAction> = obj
        .iter()
        .filter_map(|(k, a)| {
            Some(AlertAction {
                action_type: k.parse().ok()?,
                actor: a.get("actor").and_then(|x| x.as_str()).map(str::to_string),
                ts: a.get("ts").and_then(|x| x.as_str()).map(str::to_string),
            })
        })
        .collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.action_type.to_string()));
    Some(out)
}

pub fn deleted_already(d: &Data) -> bool {
    alert_actions(d).is_some_and(|v| {
        v.iter()
            .any(|a| a.action_type == ACTION_DELETE_USER_MESSAGE)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buttons {
    pub jump: bool,
    pub delete: bool,
}

pub fn buttons(d: &Data, manage_messages: bool) -> Buttons {
    let flagged = d.get("flagged_message_id").is_some();
    Buttons {
        jump: d.get("channel_id").is_some(),
        delete: manage_messages && flagged && !deleted_already(d),
    }
}

pub fn highlight(content: &str, word: Option<&str>) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    match word.filter(|w| !w.is_empty()) {
        Some(w) => split_highlight(content, w, 0, &mut out),
        None => out.push((content.to_string(), false)),
    }
    out.retain(|(t, _)| !t.is_empty());
    out
}

pub fn split_highlight(s: &str, w: &str, depth: u8, out: &mut Vec<(String, bool)>) {
    let edge_ok = |i: usize| i == 0 || s[..i].chars().next_back().is_some_and(char::is_whitespace);
    let tail_ok = |i: usize| {
        i + w.len() == s.len()
            || s[i + w.len()..]
                .chars()
                .next()
                .is_some_and(char::is_whitespace)
    };
    let mut from = 0;
    let found = loop {
        let Some(p) = (depth <= 10)
            .then(|| s.get(from..).and_then(|r| r.find(w)))
            .flatten()
        else {
            break None;
        };
        let at = from + p;
        if edge_ok(at) && tail_ok(at) {
            break Some(at);
        }
        from = at + s[at..].chars().next().map_or(1, char::len_utf8);
    };
    match found {
        Some(at) => {
            split_highlight(&s[..at], w, depth + 1, out);
            out.push((w.to_string(), true));
            split_highlight(&s[at + w.len()..], w, depth + 1, out);
        }
        None => out.push((s.to_string(), false)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Raid,
    MentionRaid,
    AlertsEnabled,
    InteractionBlocked,
    Unsupported,
}

pub fn notice(d: &Data) -> Notice {
    match d.get("notification_type") {
        None | Some("raid") => Notice::Raid,
        Some("mention_raid") => Notice::MentionRaid,
        Some("activity_alerts_enabled") => Notice::AlertsEnabled,
        Some("interaction_blocked") => Notice::InteractionBlocked,
        Some(_) => Notice::Unsupported,
    }
}

pub fn resolved_key(reason: Option<&str>) -> &'static str {
    match reason {
        None => "sys.am_resolve",
        Some("LEGITIMATE_ACTIVITY") => "sys.am_resolved_none",
        Some("DM_SPAM") => "sys.am_resolved_dm",
        Some("JOIN_RAID") => "sys.am_resolved_join",
        Some(_) => "sys.am_resolved_other",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RaidCard {
    pub dm: bool,
    pub subheader: Vec<String>,
    pub began: Option<chrono::DateTime<chrono::FixedOffset>>,
    pub resolve: &'static str,
}

pub fn raid_card(code: &str, d: &Data) -> RaidCard {
    let dm = d.get("raid_type") == Some("DM_RAID");
    let mut sub = Vec::new();
    if let Some(n) = d
        .get("join_attempts")
        .and_then(|v| v.trim().parse::<i64>().ok())
    {
        sub.push(phoenix_i18n::t_in(code, "sys.am_joins", &[("n", &n.to_string())]).to_string());
    }
    if let Some(n) = d.get("dms_sent").and_then(|v| v.trim().parse::<i64>().ok()) {
        sub.push(phoenix_i18n::t_in(code, "sys.am_dms", &[("n", &n.to_string())]).to_string());
    }
    let began = d
        .get("raid_datetime")
        .and_then(|v| chrono::DateTime::parse_from_rfc3339(v.trim()).ok());
    RaidCard {
        dm,
        subheader: sub,
        began,
        resolve: resolved_key(d.get("resolved_reason")),
    }
}

pub fn dot() -> gpui::Div {
    div()
        .flex_none()
        .size(z(4.))
        .rounded_full()
        .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
}

pub fn small(text: impl Into<SharedString>, color: usize) -> gpui::Div {
    div()
        .text_size(z(12.))
        .line_height(z(16.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(tk(color))
        .child(text.into())
}

pub fn text_button(
    id: (&'static str, u64),
    label: SharedString,
    medium: bool,
) -> gpui::Stateful<gpui::Div> {
    let group: SharedString = format!("{}-{}", id.0, id.1).into();
    phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Button, || label.clone())
        .group(group.clone())
        .flex_none()
        .cursor_pointer()
        .child(
            div()
                .text_size(z(12.))
                .line_height(z(16.))
                .font_weight(if medium {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(tk(idx::TEXT_BRAND))
                .group_hover(group, |s| s.underline())
                .child(label),
        )
}

pub fn footer_action(child: impl IntoElement) -> gpui::Div {
    div().flex().items_center().p(z(8.)).child(child)
}

pub fn shield_action(
    id: (&'static str, u64),
    on: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    medium: bool,
) -> gpui::Div {
    footer_action(
        div()
            .flex()
            .items_center()
            .child(
                svg()
                    .path(phoenix_theme::icons::path("shield"))
                    .flex_none()
                    .size(z(16.))
                    .mr(z(4.))
                    .text_color(tk(idx::BRAND_500)),
            )
            .child(text_button(id, phoenix_i18n::t!("sys.am_actions"), medium).on_click(on)),
    )
}

pub fn avatar(group: SharedString) -> AnyElement {
    div()
        .relative()
        .size(z(40.))
        .rounded_full()
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_BASE_LOWEST))
        .child(
            div()
                .size(z(40.))
                .group_hover(group.clone(), |s| s.opacity(0.))
                .child(gpui::img(SharedString::new_static(AVATAR_PNG)).size(z(40.))),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .opacity(0.)
                .group_hover(group, |s| s.opacity(1.))
                .child(gpui::img(SharedString::new_static(AVATAR_GIF)).size(z(40.))),
        )
        .into_any_element()
}

pub fn frame(
    msg: &Message,
    r: &RenderedMessage,
    group: SharedString,
    body: Vec<AnyElement>,
) -> AnyElement {
    div()
        .id(("automod", msg.id.0))
        .group(group.clone())
        .relative()
        .pl(z(80.))
        .pr(z(48.))
        .py(z(2.))
        .mt(z(if r.group_start { 19. } else { 2. }))
        .mb(z(2.))
        .min_h(z(44.))
        .flex()
        .flex_col()
        .text_size(z(16.))
        .line_height(z(24.))
        .text_color(tk(idx::TEXT_DEFAULT))
        .child(
            div()
                .absolute()
                .left(z(8.))
                .top(z(2.))
                .w(z(72.))
                .h(z(40.))
                .flex()
                .items_center()
                .justify_center()
                .child(avatar(group)),
        )
        .children(body)
        .into_any_element()
}

pub fn action_icon(a: &AlertAction) -> Option<AnyElement> {
    let (icon, color) = match a.action_type {
        ACTION_DELETE_USER_MESSAGE => ("chat/trash", idx::TEXT_MUTED),
        ACTION_SET_COMPLETED => ("check", idx::TEXT_FEEDBACK_POSITIVE),
        ACTION_SUBMIT_FEEDBACK => ("flag", idx::TEXT_MUTED),
        _ => return None,
    };
    Some(
        div()
            .pl(z(6.))
            .child(
                svg()
                    .path(phoenix_theme::icons::path(icon))
                    .flex_none()
                    .size(z(16.))
                    .text_color(tk(color)),
            )
            .into_any_element(),
    )
}

pub fn card(
    header: AnyElement,
    subheader: Option<AnyElement>,
    content: Option<AnyElement>,
    footer: Option<AnyElement>,
) -> AnyElement {
    div()
        .mt(z(4.))
        .mb(z(12.))
        .rounded(z(8.))
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(z(8.))
                .p(z(12.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(z(2.))
                        .child(header)
                        .children(
                            subheader.map(|s| div().flex().items_center().gap(z(8.)).child(s)),
                        ),
                )
                .children(content),
        )
        .children(footer.map(|f| {
            div()
                .flex()
                .items_center()
                .p(z(4.))
                .rounded_b(z(8.))
                .bg(tk(idx::BACKGROUND_MOD_NORMAL))
                .child(f)
        }))
        .into_any_element()
}

pub fn card_header(icon: &'static str, color: usize, text: SharedString) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(z(4.))
        .child(
            svg()
                .path(phoenix_theme::icons::path(icon))
                .flex_none()
                .size(z(16.))
                .text_color(tk(color)),
        )
        .child(
            div()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tk(color))
                .child(text),
        )
        .into_any_element()
}

pub fn muted_body(text: SharedString) -> AnyElement {
    div()
        .text_size(z(16.))
        .line_height(z(20.))
        .text_color(tk(idx::TEXT_MUTED))
        .child(text)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::{Seg, parse_template};

    fn d(fields: &[(&str, &str)], content: &str) -> Data {
        Data {
            notification: false,
            fields: fields
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
            content: content.into(),
        }
    }

    #[test]
    fn blocked_message() {
        let x = d(
            &[
                ("rule_name", "Gros mots"),
                ("channel_id", "5"),
                ("keyword", "nul*"),
                ("keyword_matched_content", "nul"),
                ("decision_outcome", "blocked"),
            ],
            "c'est nul ici",
        );
        assert_eq!(header(&x, false), Header::Channel("sys.am_blocked"));
        assert_eq!(
            phoenix_i18n::t_in("fr", "sys.am_blocked", &[]),
            "a bloqué un message dans [{ch}]"
        );
        assert_eq!(
            footer("fr", &x),
            vec![
                Foot::Text("Mot-clé\u{a0}: nul*".into()),
                Foot::Dot,
                Foot::Text("Règle\u{a0}: Gros mots".into())
            ]
        );
        assert_eq!(
            buttons(&x, true),
            Buttons {
                jump: true,
                delete: false
            }
        );
        assert_eq!(
            highlight(&x.content, x.get("keyword_matched_content")),
            vec![
                ("c'est ".into(), false),
                ("nul".into(), true),
                (" ici".into(), false)
            ]
        );
    }

    #[test]
    fn flagged_message_with_delete_button() {
        let x = d(
            &[
                ("rule_name", "Liens"),
                ("channel_id", "5"),
                ("flagged_message_id", "9"),
                ("decision_outcome", "flagged"),
            ],
            "https://x",
        );
        assert_eq!(header(&x, false), Header::Channel("sys.am_flagged"));
        assert_eq!(
            header(&d(&[], ""), false),
            Header::Channel("sys.am_flagged")
        );
        assert_eq!(
            buttons(&x, true),
            Buttons {
                jump: true,
                delete: true
            }
        );
        assert!(!buttons(&x, false).delete);
        let done = d(
            &[
                ("flagged_message_id", "9"),
                (
                    "alert_actions_execution",
                    r#"{"actions":{"3":{"actor":"1","ts":"2026-11-25T10:00:00Z"},"1":{"actor":"1","ts":"2026-11-25T10:01:00Z"}}}"#,
                ),
            ],
            "",
        );
        assert!(deleted_already(&done));
        assert!(!buttons(&done, true).delete);
        assert_eq!(
            alert_actions(&done)
                .unwrap()
                .iter()
                .map(|a| a.action_type)
                .collect::<Vec<_>>(),
            vec![3, 1]
        );
        assert_eq!(footer("en", &x), vec![Foot::Text("Rule: Liens".into())]);
    }

    #[test]
    fn member_timed_out() {
        let x = d(
            &[
                ("rule_name", "Spam"),
                ("keyword", "free nitro"),
                ("timeout_duration", "600"),
                ("decision_outcome", "blocked"),
            ],
            "free nitro",
        );
        let f = footer("fr", &x);
        assert_eq!(
            f.last(),
            Some(&Foot::Text(
                "Exclusion temporaire\u{a0}: 10\u{a0}min".into()
            ))
        );
        assert_eq!(f[f.len() - 2], Foot::Dot);
        assert_eq!(timeout_text("en", Some("60")).as_deref(), Some("60 secs"));
        assert_eq!(
            timeout_text("fr", Some("3600")).as_deref(),
            Some("1\u{a0}heure")
        );
        assert_eq!(
            timeout_text("en", Some("604800")).as_deref(),
            Some("1 week")
        );
        assert_eq!(timeout_text("en", Some("1234")), None);
        assert_eq!(timeout_text("en", None), None);
    }

    #[test]
    fn name_or_profile_flagged() {
        let x = d(
            &[
                ("quarantine_user", "nickname"),
                ("quarantine_user_action", "quarantine_user"),
                ("quarantine_event", "username_update"),
                ("rule_name", "Pseudos"),
            ],
            "",
        );
        assert_eq!(header(&x, false), Header::Plain("sys.am_q_username"));
        assert_eq!(
            footer("fr", &x).last(),
            Some(&Foot::Text("Raison\u{a0}: Pseudo".into()))
        );
        let nick = d(
            &[
                ("quarantine_user", "username"),
                ("quarantine_user_action", "block_profile_update"),
                ("block_profile_update_type", "nickname_update"),
            ],
            "",
        );
        assert_eq!(header(&nick, false), Header::Plain("sys.am_nick_update"));
        assert_eq!(
            footer("en", &nick),
            vec![Foot::Dot, Foot::Text("Reason: Username".into())]
        );
        assert_eq!(quarantine_field("en", "display_name"), "Display Name");
        let unknown = d(
            &[
                ("quarantine_user", "bio"),
                ("quarantine_user_action", "quarantine_user"),
                ("quarantine_event", "other"),
            ],
            "",
        );
        assert_eq!(header(&unknown, false), Header::Channel("sys.am_flagged"));
        assert_eq!(
            header(
                &d(
                    &[
                        ("quarantine_user", "bio"),
                        ("quarantine_user_action", "block_guest_join")
                    ],
                    ""
                ),
                false
            ),
            Header::Plain("sys.am_guest_join")
        );
        assert_eq!(
            header(
                &d(&[("voice_channel_status_outcome", "blocked")], ""),
                false
            ),
            Header::Channel("sys.am_vc_blocked")
        );
    }

    #[test]
    fn application_variants() {
        let modal = d(
            &[
                ("application_name", "Bot"),
                ("interaction_callback_type", "MODAL"),
                ("interaction_user_id", "77"),
                ("decision_outcome", "flagged"),
            ],
            "",
        );
        assert_eq!(interaction_user(&modal), Some(Id(77)));
        assert_eq!(
            header(&modal, true),
            Header::AppModal("sys.am_appmsg_modal_flagged")
        );
        assert_eq!(
            header(&modal, false),
            Header::AppMessage("sys.am_appmsg_flagged")
        );
        let blocked = d(
            &[
                ("application_name", "Bot"),
                ("interaction_callback_type", "MODAL"),
                ("interaction_user_id", "77"),
                ("decision_outcome", "blocked"),
            ],
            "",
        );
        assert_eq!(
            header(&blocked, true),
            Header::AppModal("sys.am_appmsg_modal_blocked")
        );
        let msg = d(
            &[
                ("application_name", "Bot"),
                ("interaction_callback_type", "CHANNEL_MESSAGE_WITH_SOURCE"),
                ("decision_outcome", "blocked"),
            ],
            "",
        );
        assert_eq!(
            header(&msg, true),
            Header::AppMessage("sys.am_appmsg_blocked")
        );
        let vc = d(
            &[
                ("application_name", "Bot"),
                ("voice_channel_status_outcome", "flagged"),
            ],
            "",
        );
        assert_eq!(header(&vc, true), Header::Channel("sys.am_vc_flagged"));
        let segs = parse_template(
            &phoenix_i18n::t_in("en", "sys.am_appmsg_modal_blocked", &[]),
            &[("ch", String::new()), ("app", "Bot".into())],
        );
        assert_eq!(
            segs,
            vec![
                Seg::Text("has blocked ".into()),
                Seg::Strong("Bot".into()),
                Seg::Text("'s modal from being shown to ".into()),
                Seg::Name("iu".into()),
                Seg::Text(". The interaction with ".into()),
                Seg::Strong("Bot".into()),
                Seg::Text(" was started by ".into()),
                Seg::Name("owner".into()),
                Seg::Text(".".into()),
            ]
        );
        let fr = parse_template(
            &phoenix_i18n::t_in("fr", "sys.am_appmsg_flagged", &[]),
            &[("ch", String::new()), ("app", "Bot".into())],
        );
        assert_eq!(
            fr,
            vec![
                Seg::Text("a signalé le message de ".into()),
                Seg::Strong("Bot".into()),
                Seg::Text(" dans ".into()),
                Seg::Link(0, String::new()),
                Seg::Text(", envoyé par ".into()),
                Seg::Name("owner".into())
            ]
        );
    }

    #[test]
    fn raid_alert() {
        let mut x = d(
            &[
                ("notification_type", "raid"),
                ("join_attempts", "42"),
                ("raid_datetime", "2026-11-25T10:00:00+00:00"),
                ("raid_type", "JOIN_RAID"),
            ],
            "",
        );
        x.notification = true;
        assert_eq!(notice(&x), Notice::Raid);
        let rc = raid_card("fr", &x);
        assert!(!rc.dm);
        assert_eq!(
            rc.subheader,
            vec!["~42\u{a0}adhésions traitées".to_string()]
        );
        assert!(rc.began.is_some());
        assert_eq!(rc.resolve, "sys.am_resolve");
        let dm = d(
            &[
                ("raid_type", "DM_RAID"),
                ("dms_sent", "7"),
                ("resolved_reason", "DM_SPAM"),
            ],
            "",
        );
        let rc = raid_card("en", &dm);
        assert!(rc.dm && rc.subheader == vec!["~7 DMs Detected".to_string()]);
        assert_eq!(rc.resolve, "sys.am_resolved_dm");
        assert_eq!(notice(&d(&[], "")), Notice::Raid);
        assert_eq!(
            notice(&d(&[("notification_type", "mention_raid")], "")),
            Notice::MentionRaid
        );
        assert_eq!(
            notice(&d(&[("notification_type", "activity_alerts_enabled")], "")),
            Notice::AlertsEnabled
        );
        assert_eq!(
            notice(&d(&[("notification_type", "interaction_blocked")], "")),
            Notice::InteractionBlocked
        );
        assert_eq!(
            notice(&d(&[("notification_type", "new_thing")], "")),
            Notice::Unsupported
        );
    }

    #[test]
    fn highlight_needs_word_edges() {
        assert_eq!(
            highlight("nullement nul", Some("nul")),
            vec![("nullement ".into(), false), ("nul".into(), true)]
        );
        assert_eq!(
            highlight("annuler", Some("nul")),
            vec![("annuler".into(), false)]
        );
        assert_eq!(highlight("x", None), vec![("x".into(), false)]);
        assert_eq!(
            highlight("nul, nul et nul", Some("nul")),
            vec![
                ("nul, ".into(), false),
                ("nul".into(), true),
                (" et ".into(), false),
                ("nul".into(), true)
            ]
        );
        assert_eq!(
            highlight("nul nul", Some("nul")),
            vec![
                ("nul".into(), true),
                (" ".into(), false),
                ("nul".into(), true)
            ]
        );
        let many = vec!["x"; 14].join(" ");
        assert_eq!(
            highlight(&many, Some("x"))
                .iter()
                .filter(|(_, h)| *h)
                .count(),
            11
        );
    }

    #[test]
    fn only_automod_embeds_are_cards() {
        let mut m = Message::default();
        assert!(data(&m).is_none());
        m.embeds.push(phoenix_model::Embed {
            kind: Some("rich".into()),
            ..Default::default()
        });
        assert!(data(&m).is_none());
        m.embeds[0].kind = Some("auto_moderation_notification".into());
        m.embeds[0].description = Some("hello".into());
        let x = data(&m).unwrap();
        assert!(x.notification && x.content == "hello");
    }
}
