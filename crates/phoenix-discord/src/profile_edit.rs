use reqwest::Method;
use serde_json::{Map, Value, json};

use super::{DiscordBackend, api_err, convert::sf};
use phoenix_backend::backend::BoxFuture;
use phoenix_model::Id;
use phoenix_backend::types::profile_editor::ProfilePatch;

pub fn bodies(guild: bool, p: &ProfilePatch) -> (Map<String, Value>, Map<String, Value>) {
    let mut acct = Map::new();
    let mut prof = Map::new();
    if let Some(n) = &p.display_name {
        let v = if n.trim().is_empty() { Value::Null } else { json!(n) };
        acct.insert(if guild { "nick" } else { "global_name" }.into(), v);
    }
    if let Some(a) = &p.avatar {
        acct.insert("avatar".into(), json!(a));
    }
    let tgt = if guild { &mut acct } else { &mut prof };
    if let Some(v) = &p.pronouns {
        tgt.insert("pronouns".into(), json!(v));
    }
    if let Some(v) = &p.bio {
        tgt.insert("bio".into(), json!(v));
    }
    if let Some(b) = &p.banner {
        tgt.insert("banner".into(), json!(b));
    }
    if let Some((a, b)) = p.theme_colors {
        tgt.insert("theme_colors".into(), json!([a, b]));
    }
    if let Some(d) = p.decoration {
        acct.insert("avatar_decoration_sku_id".into(), json!(d.map(|s| s.to_string())));
    }
    if let Some(n) = p.nameplate {
        let sku = n.map(|s| s.to_string());
        if guild {
            acct.insert("collectibles".into(), json!({ "nameplate": sku.map(|s| json!({ "sku_id": s })) }));
        } else {
            acct.insert("nameplate_sku_id".into(), json!(sku));
        }
    }
    if let Some(c) = &p.collectibles {
        prof.insert("collectibles_sku_ids".into(), json!(c.iter().map(u64::to_string).collect::<Vec<_>>()));
    }
    (acct, prof)
}

impl DiscordBackend {
    pub(super) fn profile_update_impl(&self, guild: Option<Id>, patch: ProfilePatch) -> BoxFuture<()> {
        self.with_session(move |_, s| async move {
            let (acct, prof) = bodies(guild.is_some(), &patch);
            let acct_path = match guild {
                Some(g) => format!("/guilds/{}/members/@me", sf(g)),
                None => "/users/@me".into(),
            };
            if !acct.is_empty() {
                s.rest.request_json(Method::PATCH, &acct_path, Some(Value::Object(acct))).await.map_err(api_err)?;
            }
            if !prof.is_empty() {
                let prof_path = match guild {
                    Some(g) => format!("/guilds/{}/profile/@me", sf(g)),
                    None => "/users/@me/profile".into(),
                };
                s.rest.request_json(Method::PATCH, &prof_path, Some(Value::Object(prof))).await.map_err(api_err)?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use phoenix_backend::types::profile_editor::ProfilePatch;

    #[test]
    fn collectibles_bodies_carry_only_what_changed() {
        use serde_json::{Value, json};
        let p = ProfilePatch { decoration: Some(Some(11)), nameplate: Some(Some(22)), collectibles: Some(vec![33, 44]), ..Default::default() };
        let (acct, prof) = super::bodies(false, &p);
        assert_eq!(Value::Object(acct), json!({"avatar_decoration_sku_id": "11", "nameplate_sku_id": "22"}));
        assert_eq!(Value::Object(prof), json!({"collectibles_sku_ids": ["33", "44"]}));
        let (acct, prof) = super::bodies(true, &p);
        assert_eq!(Value::Object(acct), json!({"avatar_decoration_sku_id": "11", "collectibles": {"nameplate": {"sku_id": "22"}}}));
        assert_eq!(Value::Object(prof), json!({"collectibles_sku_ids": ["33", "44"]}));
        let off = ProfilePatch { decoration: Some(None), nameplate: Some(None), collectibles: Some(Vec::new()), ..Default::default() };
        let (acct, prof) = super::bodies(false, &off);
        assert_eq!(Value::Object(acct), json!({"avatar_decoration_sku_id": null, "nameplate_sku_id": null}));
        assert_eq!(Value::Object(prof), json!({"collectibles_sku_ids": []}));
        let (acct, _) = super::bodies(true, &off);
        assert_eq!(Value::Object(acct), json!({"avatar_decoration_sku_id": null, "collectibles": {"nameplate": null}}));
    }

    #[test]
    fn guild_patch_goes_to_member_endpoint_body() {
        let p = ProfilePatch { display_name: Some("Nick".into()), bio: Some("b".into()), ..Default::default() };
        let (acct, prof) = super::bodies(true, &p);
        assert_eq!(acct.get("nick").and_then(|v| v.as_str()), Some("Nick"));
        assert_eq!(acct.get("bio").and_then(|v| v.as_str()), Some("b"));
        assert!(prof.is_empty());
        let (acct, prof) = super::bodies(false, &p);
        assert_eq!(acct.get("global_name").and_then(|v| v.as_str()), Some("Nick"));
        assert_eq!(prof.get("bio").and_then(|v| v.as_str()), Some("b"));
    }
}
