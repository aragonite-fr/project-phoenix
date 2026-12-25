use std::collections::{HashMap, HashSet};

use gpui::SharedString;
use phoenix_backend::types::{connections::LinkedAccount, home::Membership};
use phoenix_model::Id;
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnboardingOption {
    pub id: String,
    pub title: String,
    pub description: String,
    pub emoji: String,
    pub channel_ids: Vec<String>,
    pub role_ids: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnboardingPrompt {
    pub id: String,
    pub title: String,
    pub single_select: bool,
    pub required: bool,
    pub dropdown: bool,
    pub options: Vec<OnboardingOption>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnboardingConnection {
    pub provider: bool,
    pub application_id: String,
    pub provider_id: String,
    pub description: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnboardingData {
    pub guild_id: String,
    pub enabled: bool,
    pub default_channel_ids: Vec<String>,
    pub prompts: Vec<OnboardingPrompt>,
    pub connections: Vec<OnboardingConnection>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemberVerification {
    pub version: String,
    pub description: String,
    pub rules: Vec<String>,
    pub form_fields: Vec<Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerificationGate {
    None,
    Email,
    Wait5Min,
    Wait10Min,
    Phone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveScreen {
    Onboarding(Id),
    Rules(Id),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Cover,
    Connections,
    Prompt(usize),
    Rules,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextLabel {
    Skip,
    Next,
    Finish,
}

pub const COMPLETED_ONBOARDING: u64 = 1 << 1;
pub const STARTED_ONBOARDING: u64 = 1 << 3;
pub const ARRIVAL_WINDOW: i64 = 600;

pub fn rules_due(features: &[String], member: Option<Membership>) -> bool {
    member.is_some_and(|m| m.pending) && !features.iter().any(|f| f == "MEMBER_VERIFICATION_MANUAL_APPROVAL")
}

pub fn onboarding_due(features: &[String], member: Option<Membership>, now: i64) -> bool {
    features.iter().any(|f| f == "GUILD_ONBOARDING")
        && member.is_some_and(|m| {
            m.flags & COMPLETED_ONBOARDING == 0 && (m.flags & STARTED_ONBOARDING != 0 || m.joined_at.is_some_and(|at| now - at < ARRIVAL_WINDOW))
        })
}

pub fn has_choices(data: &OnboardingData) -> bool {
    data.enabled && (!data.prompts.is_empty() || !data.connections.is_empty())
}

pub const COVER_DELAY: std::time::Duration = std::time::Duration::from_secs(3);

pub fn first_step(prompts: usize, connections: bool) -> Option<Step> {
    if connections {
        return Some(Step::Connections);
    }
    (prompts > 0).then_some(Step::Prompt(0))
}

pub fn next_step(step: Step, prompts: usize, has_rules: bool, connections: bool) -> Option<Step> {
    match step {
        Step::Cover => first_step(prompts, connections),
        Step::Connections if prompts > 0 => Some(Step::Prompt(0)),
        Step::Connections if has_rules => Some(Step::Rules),
        Step::Prompt(i) if i + 1 < prompts => Some(Step::Prompt(i + 1)),
        Step::Prompt(_) if has_rules => Some(Step::Rules),
        _ => None,
    }
}

pub fn prev_step(step: Step, prompts: usize, connections: bool) -> Option<Step> {
    match step {
        Step::Prompt(0) if connections => Some(Step::Connections),
        Step::Prompt(i) if i > 0 => Some(Step::Prompt(i - 1)),
        Step::Rules if prompts > 0 => Some(Step::Prompt(prompts - 1)),
        Step::Rules if connections => Some(Step::Connections),
        _ => None,
    }
}

pub fn parse_connections(v: &Value) -> Vec<OnboardingConnection> {
    let s = |c: &Value, k: &str| c.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    ["connections", "additional_connections"]
        .iter()
        .filter_map(|k| v.get(*k).and_then(Value::as_array))
        .flatten()
        .filter_map(|c| {
            let provider = match c.get("connection_type").and_then(Value::as_u64) {
                Some(0) => false,
                Some(1) => true,
                _ => return None,
            };
            Some(OnboardingConnection { provider, application_id: s(c, "application_id"), provider_id: s(c, "provider_id"), description: s(c, "description") })
        })
        .collect()
}

pub fn connection_description(c: &OnboardingConnection) -> SharedString {
    if !c.description.is_empty() {
        return c.description.clone().into();
    }
    match (c.provider, c.provider_id.as_str()) {
        (true, "twitch") => phoenix_i18n::t!("join_flow.conn_twitch"),
        (true, "youtube") => phoenix_i18n::t!("join_flow.conn_youtube"),
        _ => SharedString::default(),
    }
}

pub fn provider_connected(c: &OnboardingConnection, accounts: &[LinkedAccount]) -> bool {
    c.provider && !c.provider_id.is_empty() && accounts.iter().any(|a| a.kind == c.provider_id)
}

pub fn connections_label(any_connected: bool, last: bool) -> NextLabel {
    if last {
        NextLabel::Finish
    } else if any_connected {
        NextLabel::Next
    } else {
        NextLabel::Skip
    }
}

pub fn next_label(last: bool, none_selected: bool) -> NextLabel {
    if last {
        NextLabel::Finish
    } else if none_selected {
        NextLabel::Skip
    } else {
        NextLabel::Next
    }
}

pub fn toggle_option(set: &mut HashSet<String>, option: &str, single: bool) {
    if set.remove(option) {
        return;
    }
    if single {
        set.clear();
    }
    set.insert(option.to_string());
}

pub fn rules_read(offset: f32, max: f32, last_row: f32) -> bool {
    max <= 0. || -offset + last_row >= max
}

pub fn parse_onboarding(v: &Value) -> OnboardingData {
    let guild_id = v.get("guild_id").and_then(Value::as_str).unwrap_or_default().to_owned();
    let enabled = v.get("enabled").and_then(Value::as_bool).unwrap_or(false);
    let default_channel_ids = v
        .get("default_channel_ids")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    let prompts = v
        .get("prompts")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|p| OnboardingPrompt {
                    id: p.get("id").and_then(Value::as_str).unwrap_or_default().to_owned(),
                    title: p.get("title").and_then(Value::as_str).unwrap_or_default().to_owned(),
                    single_select: p.get("single_select").and_then(Value::as_bool).unwrap_or(false),
                    required: p.get("required").and_then(Value::as_bool).unwrap_or(false),
                    dropdown: p.get("type").and_then(Value::as_u64) == Some(1),
                    options: p
                        .get("options")
                        .and_then(Value::as_array)
                        .map(|opts| {
                            opts.iter()
                                .map(|o| OnboardingOption {
                                    id: o.get("id").and_then(Value::as_str).unwrap_or_default().to_owned(),
                                    title: o.get("title").and_then(Value::as_str).unwrap_or_default().to_owned(),
                                    description: o
                                        .get("description")
                                        .and_then(Value::as_str)
                                        .unwrap_or_default()
                                        .to_owned(),
                                    emoji: o.get("emoji").map(emoji_token).unwrap_or_default(),
                                    channel_ids: o
                                        .get("channel_ids")
                                        .and_then(Value::as_array)
                                        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                                        .unwrap_or_default(),
                                    role_ids: o
                                        .get("role_ids")
                                        .and_then(Value::as_array)
                                        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                                        .unwrap_or_default(),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    OnboardingData { guild_id, enabled, default_channel_ids, prompts, connections: parse_connections(v) }
}

pub fn emoji_token(e: &Value) -> String {
    let name = e.get("name").and_then(Value::as_str).unwrap_or_default();
    match e.get("id").and_then(Value::as_str).filter(|i| !i.is_empty()) {
        Some(id) => {
            let a = if e.get("animated").and_then(Value::as_bool).unwrap_or(false) { "a" } else { "" };
            format!("<{a}:{}:{id}>", if name.is_empty() { "_" } else { name })
        }
        None => name.to_owned(),
    }
}

pub fn option_member_count(role_ids: &[String], counts: &HashMap<String, u64>) -> u64 {
    if role_ids.is_empty() {
        return 0;
    }
    let mut max = 0;
    for r in role_ids {
        match counts.get(r) {
            Some(n) => max = max.max(*n),
            None => return 0,
        }
    }
    max
}

pub fn parse_role_member_counts(v: &Value) -> HashMap<String, u64> {
    v.as_object()
        .map(|o| o.iter().filter_map(|(k, n)| Some((k.clone(), n.as_u64()?))).collect())
        .unwrap_or_default()
}

pub const HL_START: char = '\u{1}';
pub const HL_END: char = '\u{2}';

pub fn hl(s: &str) -> String {
    format!("{HL_START}{s}{HL_END}")
}

fn list_text(prefix: &str, items: &[String], extra_kind: &str) -> String {
    let n = items.len();
    let k = |suffix: &str| format!("join_flow.help_{prefix}_{suffix}");
    match n {
        0 => String::new(),
        1 => phoenix_i18n::t(&k("1"), &[("a", &hl(&items[0]))]).to_string(),
        2 => phoenix_i18n::t(&k("2"), &[("a", &hl(&items[0])), ("b", &hl(&items[1]))]).to_string(),
        _ => {
            let extra = n - 2;
            let form = if extra == 1 { "one" } else { "other" };
            let extra = phoenix_i18n::t(&format!("join_flow.help_extra_{extra_kind}_{form}"), &[("n", &extra.to_string())]).to_string();
            phoenix_i18n::t(&k("n"), &[("a", &hl(&items[0])), ("b", &hl(&items[1])), ("extra", &extra)]).to_string()
        }
    }
}

pub fn help_text(single: bool, roles: &[String], channels: &[String]) -> String {
    let roles: Vec<String> = roles.iter().map(|r| format!("@{r}")).collect();
    if channels.is_empty() && !roles.is_empty() {
        return list_text("roles", &roles, "role");
    }
    if !channels.is_empty() {
        let main = list_text("channels", channels, "channel");
        let extra = list_text("also_roles", &roles, "role");
        return if extra.is_empty() { main } else { format!("{main} {extra}") };
    }
    if single { String::new() } else { phoenix_i18n::t!("join_flow.help_choose_all").to_string() }
}

pub fn help_segments(s: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut on = false;
    for ch in s.chars() {
        if ch == HL_START || ch == HL_END {
            if !cur.is_empty() {
                out.push((std::mem::take(&mut cur), on));
            }
            on = ch == HL_START;
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push((cur, on));
    }
    out
}

pub fn parse_member_verification(v: &Value) -> MemberVerification {
    let version = v.get("version").and_then(Value::as_str).unwrap_or_default().to_owned();
    let description = v.get("description").and_then(Value::as_str).unwrap_or_default().to_owned();
    let form_fields = v.get("form_fields").and_then(Value::as_array).cloned().unwrap_or_default();
    let rules = form_fields
        .iter()
        .find(|f| f.get("field_type").and_then(Value::as_str) == Some("TERMS"))
        .and_then(|terms| terms.get("values").and_then(Value::as_array))
        .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    MemberVerification { version, description, rules, form_fields }
}

pub fn verification_gate(level: u8) -> VerificationGate {
    match level {
        1 => VerificationGate::Email,
        2 => VerificationGate::Wait5Min,
        3 => VerificationGate::Wait10Min,
        4 => VerificationGate::Phone,
        _ => VerificationGate::None,
    }
}

pub fn splash_url(guild: Id, splash: &str, width: f32, scale: f32) -> SharedString {
    let size = ((width * scale).max(1.) as u32).next_power_of_two().clamp(16, 4096);
    format!("https://cdn.discordapp.com/splashes/{}/{splash}.jpg?size={size}", guild.0).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_backend::rest::join_flow::{member_verification_submit_body, onboarding_response_body};
    use serde_json::json;

    fn features(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn rules_open_only_for_pending_members() {
        let pending = Some(Membership { pending: true, ..Default::default() });
        assert!(rules_due(&features(&["MEMBER_VERIFICATION_GATE_ENABLED"]), pending));
        assert!(!rules_due(&features(&[]), Some(Membership::default())));
        assert!(!rules_due(&features(&[]), None));
        assert!(!rules_due(&features(&["MEMBER_VERIFICATION_MANUAL_APPROVAL"]), pending));
    }

    #[test]
    fn onboarding_opens_on_arrival_until_completed() {
        let on = features(&["GUILD_ONBOARDING"]);
        let now = 10_000;
        let member = |flags, joined| Some(Membership { flags, joined_at: Some(joined), ..Default::default() });
        assert!(onboarding_due(&on, member(0, now - 5), now));
        assert!(onboarding_due(&on, member(STARTED_ONBOARDING, 0), now));
        assert!(!onboarding_due(&on, member(0, now - ARRIVAL_WINDOW), now));
        assert!(!onboarding_due(&on, member(STARTED_ONBOARDING | COMPLETED_ONBOARDING, now), now));
        assert!(!onboarding_due(&features(&["COMMUNITY"]), member(0, now), now));
        assert!(!onboarding_due(&on, None, now));
        let empty = OnboardingData { enabled: true, ..Default::default() };
        assert!(!has_choices(&empty));
        let asked = OnboardingData { prompts: vec![OnboardingPrompt::default()], ..empty };
        assert!(has_choices(&asked));
        assert!(!has_choices(&OnboardingData { enabled: false, ..asked }));
    }

    #[test]
    fn parses_onboarding_connections_like_the_client() {
        let raw = json!({
            "prompts": [],
            "connections": [{"connection_type": 1, "provider_id": "twitch"}, {"connection_type": 0, "application_id": "9", "description": "Rank roles"}],
            "additional_connections": [{"connection_type": 1, "provider_id": "youtube", "description": ""}, {"connection_type": 7}]
        });
        let d = parse_onboarding(&raw);
        assert_eq!(d.connections.len(), 3);
        assert!(d.connections[0].provider && d.connections[0].provider_id == "twitch");
        assert!(!d.connections[1].provider && d.connections[1].application_id == "9");
        assert_eq!(connection_description(&d.connections[1]).to_string(), "Rank roles");
        assert!(!connection_description(&d.connections[0]).is_empty());
        assert!(!connection_description(&d.connections[2]).is_empty());
        let linked = vec![LinkedAccount { kind: "twitch".into(), ..Default::default() }];
        assert!(provider_connected(&d.connections[0], &linked));
        assert!(!provider_connected(&d.connections[1], &linked));
        assert!(!provider_connected(&d.connections[2], &linked));
        assert_eq!(connections_label(false, false), NextLabel::Skip);
        assert_eq!(connections_label(true, false), NextLabel::Next);
        assert_eq!(connections_label(false, true), NextLabel::Finish);
    }

    #[test]
    fn parses_onboarding_and_builds_response() {
        let raw = json!({
            "guild_id": "123",
            "enabled": true,
            "default_channel_ids": ["10", "20"],
            "prompts": [{
                "id": "p1",
                "title": "Pick your roles",
                "single_select": false,
                "required": true,
                "options": [{
                    "id": "o1",
                    "title": "Rust",
                    "description": "Rustaceans",
                    "channel_ids": ["30"],
                    "role_ids": ["40"]
                }]
            }]
        });
        let data = parse_onboarding(&raw);
        assert!(data.enabled);
        assert_eq!(data.prompts.len(), 1);
        assert_eq!(data.prompts[0].options[0].role_ids, vec!["40"]);

        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1700000000);
        let body = onboarding_response_body(&["o1".into()], &["p1".into()], at);
        assert_eq!(body["onboarding_responses"], json!(["o1"]));
        assert_eq!(body["onboarding_prompts_seen"]["p1"], json!(1700000000000u64));
        assert_eq!(body["onboarding_responses_seen"]["o1"], json!(1700000000000u64));
    }

    #[test]
    fn parses_member_verification_and_builds_submit() {
        let raw = json!({
            "version": "2026-01-01T00:00:00Z",
            "description": "Welcome!",
            "form_fields": [{
                "field_type": "TERMS",
                "values": ["Be nice", "No spam"]
            }]
        });
        let mv = parse_member_verification(&raw);
        assert_eq!(mv.version, "2026-01-01T00:00:00Z");
        assert_eq!(mv.rules, vec!["Be nice", "No spam"]);

        let body = member_verification_submit_body(&mv.version, &mv.form_fields);
        assert_eq!(body["version"], "2026-01-01T00:00:00Z");
        assert_eq!(body["form_fields"][0]["response"], json!(true));
        assert_eq!(body["form_fields"][0]["values"], json!(["Be nice", "No spam"]));
    }

    #[test]
    fn rules_submit_echoes_the_received_form() {
        let fields = json!([{"field_type": "TERMS", "label": "Lire et accepter les règles", "description": null, "automations": null, "required": true, "values": ["Be nice"]}]);
        let mv = parse_member_verification(&json!({"version": "2026-01-01T00:00:00Z", "form_fields": fields}));
        let body = member_verification_submit_body(&mv.version, &mv.form_fields);
        let mut expected = fields;
        expected[0]["response"] = json!(true);
        assert_eq!(body["form_fields"], expected);
        assert_eq!(member_verification_submit_body("", &mv.form_fields)["version"], Value::Null);
    }

    #[test]
    fn option_emoji_type_and_member_counts() {
        let d = parse_onboarding(&json!({"prompts": [{"id": "1", "type": 1, "options": [
            {"id": "a", "title": "A", "emoji": {"id": "42", "name": "blob", "animated": true}, "role_ids": ["7", "8"]},
            {"id": "b", "title": "B", "emoji": {"id": null, "name": "\u{1F980}"}},
            {"id": "c", "title": "C"}]}]}));
        let p = &d.prompts[0];
        assert!(p.dropdown);
        assert_eq!(p.options[0].emoji, "<a:blob:42>");
        assert_eq!(p.options[1].emoji, "\u{1F980}");
        assert_eq!(p.options[2].emoji, "");
        let counts = parse_role_member_counts(&json!({"7": 12, "8": 40}));
        assert_eq!(option_member_count(&p.options[0].role_ids, &counts), 40);
        assert_eq!(option_member_count(&["7".into(), "9".into()], &counts), 0);
        assert_eq!(option_member_count(&[], &counts), 0);
    }

    #[test]
    fn help_text_follows_roles_then_channels() {
        assert_eq!(help_text(true, &[], &[]), "");
        assert!(!help_text(false, &[], &[]).is_empty());
        let r = help_text(false, &["Rust".into()], &[]);
        assert_eq!(help_segments(&r).iter().filter(|(_, on)| *on).map(|(t, _)| t.as_str()).collect::<Vec<_>>(), ["@Rust"]);
        let c = help_text(false, &["A".into(), "B".into(), "C".into()], &["#x".into(), "#y".into()]);
        let hl: Vec<String> = help_segments(&c).into_iter().filter(|(_, on)| *on).map(|(t, _)| t).collect();
        assert_eq!(hl, ["#x", "#y", "@A", "@B"]);
        assert_eq!(help_segments("a\u{1}b\u{2}c"), vec![("a".into(), false), ("b".into(), true), ("c".into(), false)]);
    }

    #[test]
    fn steps_follow_the_client_order() {
        assert_eq!(next_step(Step::Cover, 2, true, false), Some(Step::Prompt(0)));
        assert_eq!(next_step(Step::Cover, 0, true, false), None);
        assert_eq!(next_step(Step::Prompt(0), 2, false, false), Some(Step::Prompt(1)));
        assert_eq!(next_step(Step::Prompt(1), 2, true, false), Some(Step::Rules));
        assert_eq!(next_step(Step::Prompt(1), 2, false, false), None);
        assert_eq!(next_step(Step::Rules, 2, true, false), None);
        assert_eq!(prev_step(Step::Prompt(1), 2, false), Some(Step::Prompt(0)));
        assert_eq!(prev_step(Step::Prompt(0), 2, false), None);
        assert_eq!(prev_step(Step::Rules, 2, false), Some(Step::Prompt(1)));
        assert_eq!(prev_step(Step::Rules, 0, false), None);
        assert_eq!(next_step(Step::Cover, 2, true, true), Some(Step::Connections));
        assert_eq!(next_step(Step::Cover, 0, false, true), Some(Step::Connections));
        assert_eq!(next_step(Step::Connections, 2, true, true), Some(Step::Prompt(0)));
        assert_eq!(next_step(Step::Connections, 0, true, true), Some(Step::Rules));
        assert_eq!(next_step(Step::Connections, 0, false, true), None);
        assert_eq!(prev_step(Step::Prompt(0), 2, true), Some(Step::Connections));
        assert_eq!(prev_step(Step::Rules, 0, true), Some(Step::Connections));
        assert_eq!(prev_step(Step::Connections, 2, true), None);
    }

    #[test]
    fn next_button_label_and_selection() {
        assert_eq!(next_label(true, true), NextLabel::Finish);
        assert_eq!(next_label(false, true), NextLabel::Skip);
        assert_eq!(next_label(false, false), NextLabel::Next);
        let mut set = HashSet::new();
        toggle_option(&mut set, "a", true);
        toggle_option(&mut set, "b", true);
        assert_eq!(set.len(), 1);
        assert!(set.contains("b"));
        toggle_option(&mut set, "b", true);
        assert!(set.is_empty());
        toggle_option(&mut set, "a", false);
        toggle_option(&mut set, "b", false);
        assert_eq!(set.len(), 2);
    }

    #[test]
    fn splash_tint_runs_from_16_percent_to_opaque() {
        let (top, bottom) = crate::flow::splash_tint_stops([255, 0, 0]);
        let (t, b): (gpui::Rgba, gpui::Rgba) = (top.into(), bottom.into());
        assert!((t.a - 0.16).abs() < 1e-4 && (t.r - 1.).abs() < 1e-3 && t.g.abs() < 1e-3);
        assert!((b.a - 1.).abs() < 1e-4 && (b.r - 1.).abs() < 1e-3);
    }

    #[test]
    fn splash_url_matches_the_client_cdn_path() {
        assert_eq!(super::splash_url(Id(7), "abc", 1920., 1.5).as_ref(), "https://cdn.discordapp.com/splashes/7/abc.jpg?size=4096");
        assert_eq!(super::splash_url(Id(7), "abc", 1000., 1.).as_ref(), "https://cdn.discordapp.com/splashes/7/abc.jpg?size=1024");
    }

    #[test]
    fn rules_count_as_read_once_the_last_row_is_visible() {
        assert!(rules_read(0., 0., 50.));
        assert!(!rules_read(0., 300., 50.));
        assert!(rules_read(-250., 300., 50.));
    }
}
