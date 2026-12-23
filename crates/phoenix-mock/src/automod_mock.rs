use crate::{Inner, MockBackend, ME, now};
use phoenix_api::rest::guild_manage::AdminCall;
use phoenix_api::rest::guild_server::{ServerCall, action, parse_rules, trigger};
use phoenix_model::{Embed, EmbedField, Id, Message, MessageKind};
use serde_json::{Value, json};
use std::collections::HashMap;

pub const BLOCKED: &str = "Message blocked by AutoMod (error 200000)";

#[derive(Default)]
pub struct State {
    rules: HashMap<Id, Vec<Value>>,
}

fn rules(i: &mut Inner, guild: Id) -> &mut Vec<Value> {
    i.automod.rules.entry(guild).or_insert_with(|| crate::server_mock::default_rules().as_array().cloned().unwrap_or_default())
}

pub(crate) fn handle(i: &mut Inner, c: &AdminCall) -> Option<Value> {
    let AdminCall::Server(call) = c else { return None };
    Some(match call {
        ServerCall::AutomodRules { guild } => Value::Array(rules(i, Id(guild.0)).clone()),
        ServerCall::CreateAutomodRule { guild, rule } => {
            let id = i.live_id().0.to_string();
            let mut body = rule.body();
            body["id"] = json!(id);
            rules(i, Id(guild.0)).push(body.clone());
            body
        }
        ServerCall::EditAutomodRule { guild, rule } => {
            let id = rule.id?.0.to_string();
            let existing = rules(i, Id(guild.0)).iter_mut().find(|r| r["id"].as_str() == Some(id.as_str()))?;
            for (k, v) in rule.body().as_object()? {
                existing[k] = v.clone();
            }
            existing.clone()
        }
        ServerCall::DeleteAutomodRule { guild, rule } => {
            let id = rule.0.to_string();
            rules(i, Id(guild.0)).retain(|r| r["id"].as_str() != Some(id.as_str()));
            Value::Null
        }
        _ => return None,
    })
}

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn keyword_match(text: &str, keyword: &str) -> Option<String> {
    let keyword = keyword.to_lowercase();
    let core = keyword.trim_matches('*');
    if core.is_empty() {
        return None;
    }
    let (open_start, open_end) = (keyword.starts_with('*'), keyword.ends_with('*'));
    let text = text.to_lowercase();
    let mut from = 0;
    while let Some(at) = text[from..].find(core) {
        let start = from + at;
        let end = start + core.len();
        let before_ok = open_start || !text[..start].chars().next_back().is_some_and(word_char);
        let after_ok = open_end || !text[end..].chars().next().is_some_and(word_char);
        if before_ok && after_ok {
            return Some(core.to_owned());
        }
        from = start + text[start..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

fn simple_pattern(p: &str) -> bool {
    !p.is_empty() && !p.chars().any(|c| "\\^$.|?*+()[]{}".contains(c))
}

fn matched(rule: &phoenix_api::rest::guild_server::AutomodRule, text: &str) -> Option<(String, String)> {
    let meta = &rule.trigger_metadata;
    let allowed = |m: &str| meta.allow_list.iter().any(|a| keyword_match(m, a).is_some() || a.eq_ignore_ascii_case(m));
    for k in &meta.keyword_filter {
        if let Some(m) = keyword_match(text, k)
            && !allowed(&m)
        {
            return Some((k.clone(), m));
        }
    }
    for p in meta.regex_patterns.iter().filter(|p| simple_pattern(p)) {
        if text.to_lowercase().contains(&p.to_lowercase()) {
            return Some((p.clone(), p.clone()));
        }
    }
    None
}

pub(crate) fn evaluate(i: &mut Inner, channel: Id, content: &str) -> Option<Vec<Message>> {
    let guild = i.channels.iter().find(|c| c.id == channel).and_then(|c| c.guild)?;
    let list = Value::Array(rules(i, guild).clone());
    let hit = parse_rules(&list).into_iter().find_map(|rule| {
        let active = rule.enabled
            && rule.event_type == 1
            && rule.trigger_type == trigger::KEYWORD
            && rule.has_action(action::BLOCK_MESSAGE)
            && !rule.exempt_channels.iter().any(|c| c.0 == channel.0);
        let (keyword, found) = if active { matched(&rule, content)? } else { return None };
        Some((rule, keyword, found))
    });
    let (rule, keyword, found) = hit?;
    let mut alerts = Vec::new();
    if let Some(target) = rule.alert_channel().map(|c| Id(c.0)) {
        let embed = Embed {
            kind: Some("auto_moderation_message".into()),
            description: Some(content.to_owned().into()),
            fields: [
                ("rule_name", rule.name.clone()),
                ("channel_id", channel.0.to_string()),
                ("keyword", keyword),
                ("keyword_matched_content", found),
                ("decision_outcome", "blocked".to_owned()),
            ]
            .into_iter()
            .map(|(n, v)| EmbedField { name: n.into(), value: v.into(), inline: false })
            .collect(),
            ..Default::default()
        };
        let alert = Message {
            id: i.live_id(),
            channel: target,
            author: ME,
            timestamp: now(),
            kind: MessageKind::OtherSystem,
            type_id: 24,
            embeds: vec![embed],
            ..Default::default()
        };
        MockBackend::history(i, target);
        i.history.entry(target).or_default().push(alert.clone());
        alerts.push(alert);
    }
    Some(alerts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_api::models::Snowflake;
    use phoenix_api::rest::guild_server::{AutomodAction, AutomodRule, TriggerMetadata};
    use phoenix_backend::backend::Backend;
    use phoenix_backend::types::actions::{ActionReply, ActionRequest};
    use phoenix_model::ChannelKind;

    fn setup() -> (MockBackend, Snowflake, Id, Id) {
        let b = MockBackend::synchronous();
        let (guild, text, alert) = {
            let i = b.inner.lock().unwrap();
            let guild = i.channels.iter().find(|c| c.kind == ChannelKind::Text && c.guild.is_some()).and_then(|c| c.guild).unwrap();
            let mut texts = i.channels.iter().filter(|c| c.kind == ChannelKind::Text && c.guild == Some(guild));
            (guild, texts.next().unwrap().id, texts.next().unwrap().id)
        };
        (b, Snowflake(guild.0), text, alert)
    }

    fn call(b: &MockBackend, call: ServerCall) -> Value {
        match futures::executor::block_on(b.action(ActionRequest::Admin(AdminCall::Server(call)))).unwrap() {
            ActionReply::Json(v) => v,
            _ => panic!("expected json"),
        }
    }

    fn rule(words: &[&str], alert: Option<Id>) -> AutomodRule {
        let mut actions = vec![AutomodAction { kind: action::BLOCK_MESSAGE, metadata: json!({}) }];
        if let Some(a) = alert {
            actions.push(AutomodAction { kind: action::SEND_ALERT, metadata: json!({ "channel_id": a.0.to_string() }) });
        }
        AutomodRule {
            name: "Mots".into(),
            event_type: 1,
            trigger_type: trigger::KEYWORD,
            trigger_metadata: TriggerMetadata { keyword_filter: words.iter().map(|w| (*w).to_owned()).collect(), ..Default::default() },
            actions,
            enabled: true,
            ..Default::default()
        }
    }

    fn send(b: &MockBackend, channel: Id, text: &str) -> Result<Message, phoenix_backend::backend::BackendError> {
        futures::executor::block_on(b.send_message(channel, text.into(), None))
    }

    #[test]
    fn rules_can_be_created_edited_and_deleted() {
        let (b, guild, _, _) = setup();
        let list = |b: &MockBackend| parse_rules(&call(b, ServerCall::AutomodRules { guild }));
        assert_eq!(list(&b).len(), 3);
        let created = call(&b, ServerCall::CreateAutomodRule { guild, rule: rule(&["cafe"], None) });
        let id: Snowflake = created["id"].as_str().unwrap().parse().map(Snowflake).unwrap();
        assert!(!["31", "32", "33"].contains(&created["id"].as_str().unwrap()));
        assert_eq!(list(&b).len(), 4);
        let mut edited = rule(&["cafe"], None);
        edited.id = Some(id);
        edited.enabled = false;
        edited.name = "Renommée".into();
        call(&b, ServerCall::EditAutomodRule { guild, rule: edited });
        let found = list(&b).into_iter().find(|r| r.id == Some(id)).unwrap();
        assert!(!found.enabled);
        assert_eq!(found.name, "Renommée");
        call(&b, ServerCall::DeleteAutomodRule { guild, rule: id });
        assert_eq!(list(&b).len(), 3);
        let seeded = list(&b).into_iter().find(|r| r.id == Some(Snowflake(33))).unwrap();
        call(&b, ServerCall::EditAutomodRule { guild, rule: AutomodRule { enabled: true, ..seeded } });
        assert!(list(&b).into_iter().find(|r| r.id == Some(Snowflake(33))).unwrap().enabled);
    }

    #[test]
    fn keyword_and_wildcard_block_messages() {
        let (b, guild, text, _) = setup();
        call(&b, ServerCall::CreateAutomodRule { guild, rule: rule(&["rouille", "*crab*"], None) });
        let err = send(&b, text, "la Rouille partout").unwrap_err();
        assert!(err.is_rejected() && err.0.contains("AutoMod"));
        assert!(send(&b, text, "un crabby passe").is_err());
        assert!(send(&b, text, "rouillé").is_ok());
        assert!(send(&b, text, "bonjour").is_ok());
        let blocked = b.inner.lock().unwrap().history.get(&text).unwrap().iter().filter(|m| m.content.contains("Rouille")).count();
        assert_eq!(blocked, 0);
    }

    #[test]
    fn disabled_rule_does_not_block() {
        let (b, guild, text, _) = setup();
        let mut r = rule(&["rouille"], None);
        r.enabled = false;
        call(&b, ServerCall::CreateAutomodRule { guild, rule: r });
        assert!(send(&b, text, "rouille").is_ok());
        let seeded = parse_rules(&call(&b, ServerCall::AutomodRules { guild })).into_iter().find(|r| r.id == Some(Snowflake(33))).unwrap();
        assert!(!seeded.enabled);
        assert!(send(&b, text, "un crab").is_ok());
    }

    #[test]
    fn alert_is_posted_in_the_alert_channel() {
        let (b, guild, text, alert) = setup();
        call(&b, ServerCall::CreateAutomodRule { guild, rule: rule(&["rouille"], Some(alert)) });
        assert!(send(&b, text, "rouille").is_err());
        let i = b.inner.lock().unwrap();
        let m = i.history.get(&alert).unwrap().last().unwrap();
        let e = &m.embeds[0];
        assert_eq!(e.kind.as_deref(), Some("auto_moderation_message"));
        assert_eq!(e.description.as_deref(), Some("rouille"));
        let field = |n: &str| e.fields.iter().find(|f| f.name.as_ref() == n).map(|f| f.value.to_string());
        assert_eq!(field("rule_name").as_deref(), Some("Mots"));
        assert_eq!(field("channel_id"), Some(text.0.to_string()));
        assert_eq!(field("decision_outcome").as_deref(), Some("blocked"));
    }
}
