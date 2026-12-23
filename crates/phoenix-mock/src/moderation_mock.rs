use crate::{Inner, ME, now};
use phoenix_api::rest::guild_manage::AdminCall;
use phoenix_backend::types::commands::ModAction;
use phoenix_model::Id;
use serde_json::{Value, json};
use std::collections::HashMap;

const KICK: u32 = 20;
const BAN: u32 = 22;
const UNBAN: u32 = 23;
const MEMBER_UPDATE: u32 = 24;

#[derive(Default)]
pub struct State {
    timeouts: HashMap<(Id, Id), i64>,
    audit: Vec<(Id, Id, Value)>,
}

fn iso(t: i64) -> String {
    chrono::DateTime::from_timestamp(t, 0).map(|d| d.format("%Y-%m-%dT%H:%M:%S+00:00").to_string()).unwrap_or_default()
}

fn user_json(i: &Inner, id: Id) -> Value {
    let name = i.users.iter().find(|u| u.id == id).map_or_else(|| id.0.to_string(), |u| u.display_name.to_string());
    json!({ "id": id.0.to_string(), "username": name, "global_name": name, "avatar": null })
}

pub(crate) fn apply(i: &mut Inner, guild: Id, user: Id, action: &ModAction, reason: Option<String>) -> Option<Vec<phoenix_model::Member>> {
    let (kind, changes) = match action {
        ModAction::Kick => (KICK, Vec::new()),
        ModAction::Ban(_) => (BAN, Vec::new()),
        ModAction::Unban => (UNBAN, Vec::new()),
        ModAction::Timeout(secs) => {
            let old = i.moderation.timeouts.get(&(guild, user)).copied().filter(|t| *t > now());
            let new = (*secs > 0).then(|| now() + *secs as i64);
            match new {
                Some(t) => i.moderation.timeouts.insert((guild, user), t),
                None => i.moderation.timeouts.remove(&(guild, user)),
            };
            let mut change = json!({ "key": "communication_disabled_until" });
            if let Some(t) = old {
                change["old_value"] = json!(iso(t));
            }
            if let Some(t) = new {
                change["new_value"] = json!(iso(t));
            }
            (MEMBER_UPDATE, vec![change])
        }
    };
    let id = i.live_id();
    let mut entry = json!({ "id": id.0.to_string(), "user_id": ME.0.to_string(), "target_id": user.0.to_string(), "action_type": kind, "changes": changes });
    if let Some(r) = reason.filter(|r| !r.is_empty()) {
        entry["reason"] = json!(r);
    }
    i.moderation.audit.push((guild, user, entry));
    if matches!(action, ModAction::Kick | ModAction::Ban(_)) {
        i.moderation.timeouts.remove(&(guild, user));
        let list = i.members.get_mut(&guild)?;
        list.retain(|m| m.user != user);
        return Some(list.clone());
    }
    None
}

pub(crate) fn timeout_until(i: &Inner, guild: Id, user: Id) -> Option<i64> {
    i.moderation.timeouts.get(&(guild, user)).copied().filter(|t| *t > now())
}

pub(crate) fn reply(i: &Inner, c: &AdminCall) -> Option<Value> {
    Some(match c {
        AdminCall::Member { guild, user } => {
            let (guild, user) = (Id(guild.0), Id(user.0));
            let m = i.members.get(&guild)?.iter().find(|m| m.user == user)?;
            let mut v = json!({
                "user": user_json(i, user),
                "nick": m.nick.as_ref().map(|n| n.to_string()),
                "roles": m.roles.iter().map(|r| r.0.to_string()).collect::<Vec<_>>(),
                "joined_at": iso(m.joined_at.unwrap_or(1_700_000_000)),
                "flags": 0,
                "pending": false,
            });
            if let Some(t) = timeout_until(i, guild, user) {
                v["communication_disabled_until"] = json!(iso(t));
            }
            v
        }
        AdminCall::Roles { guild } => {
            let guild = Id(guild.0);
            let (_, roles) = i.roles.iter().find(|(g, r)| *g == guild && !r.is_empty())?;
            let mut out = vec![
                json!({ "id": guild.0.to_string(), "name": "@everyone", "permissions": "104324673", "position": 0, "color": 0, "hoist": false, "mentionable": false }),
                json!({ "id": "40", "name": "Crabs", "permissions": "8", "position": 2, "color": 15_158_332, "colors": { "primary_color": 15_158_332, "secondary_color": 3_447_003, "tertiary_color": null }, "hoist": true, "mentionable": false }),
                json!({ "id": "41", "name": "Ferrises", "permissions": "0", "position": 1, "color": 3_066_993, "hoist": false, "mentionable": true }),
            ];
            out.extend(roles.iter().filter(|r| !matches!(r.id.0, 40 | 41)).map(|r| json!({ "id": r.id.0.to_string(), "name": r.name.to_string(), "permissions": "0", "position": r.position, "color": r.color.unwrap_or(0), "hoist": r.hoist, "mentionable": false })));
            Value::Array(out)
        }
        AdminCall::MemberSupplemental { guild, users } => {
            let guild = Id(guild.0);
            let known = |u: &&phoenix_api::models::Snowflake| i.members.get(&guild).is_some_and(|l| l.iter().any(|m| m.user.0 == u.0));
            Value::Array(users.iter().filter(known).map(|u| json!({ "user_id": u.0.to_string(), "join_source_type": 1, "source_invite_code": "phoenix", "inviter_id": ME.0.to_string() })).collect())
        }
        AdminCall::AuditLogTarget { guild, target, limit } => {
            let (guild, target) = (Id(guild.0), Id(target.0));
            let entries: Vec<Value> = i.moderation.audit.iter().rev().filter(|(g, t, _)| *g == guild && *t == target).take(*limit as usize).map(|(_, _, e)| e.clone()).collect();
            let users = if entries.is_empty() { Vec::new() } else { vec![user_json(i, ME), user_json(i, target)] };
            json!({ "audit_log_entries": entries, "users": users })
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use crate::MockBackend;
    use phoenix_api::models::Snowflake;
    use phoenix_api::rest::guild_manage::AdminCall;
    use phoenix_backend::backend::Backend;
    use phoenix_backend::types::actions::{ActionReply, ActionRequest};
    use phoenix_backend::types::commands::{ModAction, ParityRequest};
    use phoenix_model::Id;
    use serde_json::Value;

    const GUILD: Id = Id(101);
    const TARGET: Id = Id(2);

    fn backend() -> MockBackend {
        MockBackend::synchronous()
    }

    fn admin(b: &MockBackend, c: AdminCall) -> Value {
        match futures::executor::block_on(b.action(ActionRequest::Admin(c))) {
            Ok(ActionReply::Json(v)) => v,
            _ => panic!("expected json"),
        }
    }

    fn moderate(b: &MockBackend, user: Id, action: ModAction, reason: Option<&str>) {
        let req = ParityRequest::Moderate { guild: GUILD, user, action, reason: reason.map(str::to_owned) };
        futures::executor::block_on(b.parity(req)).unwrap();
    }

    fn audit(b: &MockBackend, user: Id) -> Vec<Value> {
        let v = admin(b, AdminCall::AuditLogTarget { guild: Snowflake(GUILD.0), target: Snowflake(user.0), limit: 50 });
        v["audit_log_entries"].as_array().cloned().unwrap_or_default()
    }

    fn member_ids(b: &MockBackend) -> Vec<Id> {
        b.inner.lock().unwrap().members[&GUILD].iter().map(|m| m.user).collect()
    }

    #[test]
    fn the_owner_has_every_right_on_an_owned_server_only() {
        let b = backend();
        assert_ne!(b.guild_permissions(GUILD) & 8, 0);
        assert_eq!(b.guild_permissions(Id(102)) & 8, 0);
    }

    #[test]
    fn the_mod_view_calls_get_coherent_answers() {
        let b = backend();
        let m = admin(&b, AdminCall::Member { guild: Snowflake(GUILD.0), user: Snowflake(TARGET.0) });
        assert_eq!(m["user"]["id"], "2");
        assert!(m["joined_at"].is_string() && m.get("communication_disabled_until").is_none());
        let roles = admin(&b, AdminCall::Roles { guild: Snowflake(GUILD.0) });
        let ids: Vec<&str> = roles.as_array().unwrap().iter().filter_map(|r| r["id"].as_str()).collect();
        for r in m["roles"].as_array().unwrap() {
            assert!(ids.contains(&r.as_str().unwrap()));
        }
        let s = admin(&b, AdminCall::MemberSupplemental { guild: Snowflake(GUILD.0), users: vec![Snowflake(TARGET.0)] });
        assert_eq!(s[0]["user_id"], "2");
        assert!(audit(&b, TARGET).is_empty());
    }

    #[test]
    fn a_timeout_is_set_logged_and_removed() {
        let b = backend();
        moderate(&b, TARGET, ModAction::Timeout(3600), Some("spam"));
        let m = admin(&b, AdminCall::Member { guild: Snowflake(GUILD.0), user: Snowflake(TARGET.0) });
        assert!(m["communication_disabled_until"].is_string());
        let log = audit(&b, TARGET);
        assert_eq!((log.len(), log[0]["action_type"].as_u64(), log[0]["reason"].as_str()), (1, Some(24), Some("spam")));
        assert_eq!(log[0]["changes"][0]["key"], "communication_disabled_until");
        moderate(&b, TARGET, ModAction::Timeout(0), None);
        let m = admin(&b, AdminCall::Member { guild: Snowflake(GUILD.0), user: Snowflake(TARGET.0) });
        assert!(m.get("communication_disabled_until").is_none());
        assert_eq!(audit(&b, TARGET).len(), 2);
    }

    #[test]
    fn a_kick_removes_the_member_and_is_logged() {
        let b = backend();
        assert!(member_ids(&b).contains(&TARGET));
        moderate(&b, TARGET, ModAction::Kick, None);
        assert!(!member_ids(&b).contains(&TARGET));
        let log = audit(&b, TARGET);
        assert_eq!((log.len(), log[0]["action_type"].as_u64()), (1, Some(20)));
    }

    #[test]
    fn a_ban_removes_the_member_and_an_unban_is_logged() {
        let b = backend();
        moderate(&b, TARGET, ModAction::Ban(0), Some("raid"));
        assert!(!member_ids(&b).contains(&TARGET));
        moderate(&b, TARGET, ModAction::Unban, None);
        let kinds: Vec<_> = audit(&b, TARGET).iter().map(|e| e["action_type"].as_u64().unwrap()).collect();
        assert_eq!(kinds, vec![23, 22]);
    }

    #[test]
    fn moderation_sends_the_remaining_members_like_the_gateway() {
        let b = backend();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = seen.clone();
        b.inner.lock().unwrap().sink = Some(std::sync::Arc::new(move |ev| {
            if let phoenix_backend::backend::AppEvent::GuildMembers { guild, members } = ev {
                sink.lock().unwrap().push((guild, members.iter().any(|m| m.user == TARGET)));
            }
        }));
        moderate(&b, TARGET, ModAction::Kick, None);
        assert_eq!(*seen.lock().unwrap(), vec![(GUILD, false)]);
    }
}
