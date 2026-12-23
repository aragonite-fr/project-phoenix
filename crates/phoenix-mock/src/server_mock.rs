use phoenix_api::rest::guild_server::{AnalyticsKind, ServerCall};
use serde_json::{Value, json};

static ONBOARDING_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_onboarding_enabled(on: bool) {
    ONBOARDING_ON.store(on, std::sync::atomic::Ordering::Relaxed);
}

fn onboarding_enabled() -> bool {
    ONBOARDING_ON.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn default_rules() -> Value {
    json!([
        { "id": "31", "name": "Block Words in Member Profile Names", "event_type": 2, "trigger_type": 6, "enabled": true,
          "actions": [{ "type": 4, "metadata": {} }], "trigger_metadata": { "keyword_filter": ["spam"] }, "exempt_roles": [], "exempt_channels": [] },
        { "id": "32", "name": "Block Mention Spam", "event_type": 1, "trigger_type": 5, "enabled": true,
          "actions": [{ "type": 1, "metadata": {} }], "trigger_metadata": { "mention_total_limit": 20 }, "exempt_roles": [], "exempt_channels": [] },
        { "id": "33", "name": "Mots personnalisés", "event_type": 1, "trigger_type": 1, "enabled": false,
          "actions": [{ "type": 1, "metadata": {} }, { "type": 2, "metadata": { "channel_id": "10" } }, { "type": 3, "metadata": { "duration_seconds": 300 } }],
          "trigger_metadata": { "keyword_filter": ["*crab*", "rouille"], "regex_patterns": ["fe+r+is"], "allow_list": [] }, "exempt_roles": [], "exempt_channels": ["10"] }
    ])
}

pub fn reply(c: &ServerCall) -> Value {
    use ServerCall as S;
    match c {
        S::Guild { guild } => json!({
            "id": guild, "name": "Phoenix Demo", "verification_level": 1, "explicit_content_filter": 2, "mfa_level": 1,
            "features": ["COMMUNITY", "NEWS"], "premium_tier": 2, "premium_subscription_count": 9, "premium_progress_bar_enabled": true,
            "rules_channel_id": "1004", "public_updates_channel_id": "1003", "safety_alerts_channel_id": "1006", "preferred_locale": "fr",
            "description": "Un serveur de démonstration pour Phoenix.", "banner": null, "splash": null, "discovery_splash": null,
            "roles": [{ "id": guild, "permissions": "1024" }]
        }),
        S::AutomodRules { .. } => default_rules(),
        S::Integrations { .. } => json!([
            { "id": "1450000000000000000", "type": "discord", "name": "Phoenix Bot", "scopes": ["applications.commands", "bot"], "user": { "username": "ferris" },
              "application": { "id": "40", "name": "Phoenix Bot", "icon": null, "description": "Un bot de démonstration.", "is_verified": true, "bot": { "id": "40", "avatar": null } } }
        ]),
        S::Webhooks { .. } => json!([
            { "id": "1440000000000000000", "type": 1, "name": "Captain Hook", "channel_id": "10", "application_id": "40", "avatar": null, "user": { "username": "ferris" } }
        ]),
        S::AppCommands { .. } => json!({ "application_commands": [{ "name": "ping", "type": 1 }, { "name": "help", "type": 1 }] }),
        S::VanityUrl { .. } => json!({ "code": "phoenix", "uses": 12 }),
        S::AdminServerEligibility { .. } => json!({ "eligible_for_admin_server": true }),
        S::Templates { .. } => json!([]),
        S::Onboarding { guild } => json!({ "guild_id": guild, "enabled": onboarding_enabled(), "mode": 1,
            "default_channel_ids": ["1002", "1003", "1004", "1006", "1008", "1009", "1010", "1012"],
            "prompts": [{ "id": "1", "title": "Que veux-tu faire ?", "single_select": false, "required": false, "in_onboarding": true, "type": 0,
              "options": [{ "id": "2", "title": "Discuter", "channel_ids": ["1009"], "role_ids": [] }, { "id": "3", "title": "Coder", "channel_ids": ["1007", "1008"], "role_ids": [] }] }] }),
        S::Channels { guild } => {
            let ch = |id: &str, kind: u64, name: &str, pos: u64, parent: Option<&str>| json!({ "id": id, "type": kind, "name": name, "position": pos, "parent_id": parent, "permission_overwrites": [] });
            let mut v = vec![
                ch("1001", 4, "Information", 0, None),
                ch("1002", 0, "welcome", 0, Some("1001")),
                ch("1003", 5, "announcements", 1, Some("1001")),
                ch("1004", 0, "rules", 2, Some("1001")),
                ch("1005", 4, "Text Channels", 1, None),
                ch("1006", 0, "general", 0, Some("1005")),
                ch("1007", 15, "help", 1, Some("1005")),
                ch("1008", 0, "showcase", 2, Some("1005")),
                ch("1009", 0, "off-topic", 3, Some("1005")),
                ch("1010", 0, "memes", 4, Some("1005")),
                ch("1011", 4, "Voice Channels", 2, None),
                ch("1012", 2, "Lounge", 0, Some("1011")),
                ch("1013", 2, "Pair Programming", 1, Some("1011")),
                ch("1014", 13, "Stage", 2, Some("1011")),
                ch("1015", 2, "AFK", 3, Some("1011")),
            ];
            for i in [2, 3] {
                v[i]["permission_overwrites"] = json!([{ "id": guild.0.to_string(), "type": 0, "allow": "0", "deny": "2048" }]);
            }
            json!(v)
        }
        S::NewMemberWelcome { .. } => json!({ "enabled": false, "welcome_message": { "author_ids": ["2"], "message": "Bienvenue sur le serveur de démo !" },
            "new_member_actions": [{ "channel_id": "1006", "action_type": 0, "title": "Dis bonjour", "description": "Présente-toi", "emoji": null, "icon": null }],
            "resource_channels": [{ "channel_id": "1004", "title": "Règles", "description": "", "emoji": null, "icon": null }] }),
        S::Analytics { kind, .. } => match kind {
            AnalyticsKind::Engagement => json!([{ "visitors": 120, "communicators": 30 }, { "visitors": 100, "communicators": 30 }]),
            AnalyticsKind::Growth => json!([{ "new_members": 8 }, { "new_members": 10 }]),
            AnalyticsKind::Retention => json!([{ "pct_retained": 25.0 }, { "pct_retained": 20.0 }]),
        },
        S::DiscoveryMetadata { .. } => json!({ "primary_category_id": 49, "category_ids": [14], "reasons_to_join": [{ "reason": "Rust", "emoji_name": "🦀" }],
            "about": "Phoenix est un client natif.", "social_links": ["https://github.com/phoenix"] }),
        S::DiscoveryCategories { .. } => json!([
            { "id": 49, "name": "Bots", "is_primary": true },
            { "id": 14, "name": "Discussion générale", "is_primary": true },
            { "id": 13, "name": "Autre", "is_primary": true },
            { "id": 3, "name": "Anime et manga", "is_primary": false }
        ]),
        S::DiscoverableContent { .. } => json!({ "channel_summaries": { "enabled": true, "channels": [{ "channel_id": "10", "included": true }] },
            "channel_messages": { "enabled": false, "channels": [] } }),
        S::ServerIndex { .. } => json!({ "seo": { "canonical_url": "https://discord.com/servers/phoenix-demo-1" } }),
        S::Profile { .. } => json!({ "tag": "PHX", "badge": 8, "badge_color_primary": "#ff9b00", "badge_color_secondary": "#008dff", "badge_hash": "" }),
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_api::models::Snowflake;

    #[test]
    fn mock_rules_parse() {
        let rules = phoenix_api::rest::guild_server::parse_rules(&reply(&ServerCall::AutomodRules { guild: Snowflake(1) }));
        assert_eq!(rules.len(), 3);
        assert!(reply(&ServerCall::DeleteGuild { guild: Snowflake(1) }).is_null());
    }
}
