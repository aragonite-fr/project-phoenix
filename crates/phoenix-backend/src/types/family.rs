use serde_json::Value;

pub const MAX_LINKS: usize = 8;

const ACTIVE: u64 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FamilyLink {
    pub user_id: String,
    pub name: String,
}

pub fn parse(v: &Value) -> Option<Vec<FamilyLink>> {
    let users = v.get("users").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let field = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
    v.get("linked_users")?
        .as_array()?
        .iter()
        .filter(|link| link.get("link_status").and_then(Value::as_u64) == Some(ACTIVE))
        .map(|link| {
            let user_id = field(link, "user_id")?;
            let name = users
                .iter()
                .find(|user| field(user, "id").as_deref() == Some(&user_id))
                .and_then(|user| field(user, "global_name").or_else(|| field(user, "username")))
                .unwrap_or_else(|| user_id.clone());
            Some(FamilyLink { user_id, name })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_accepted_links_are_listed_with_their_names() {
        let body = json!({
            "linked_users": [
                { "user_id": "1", "link_status": 2, "link_type": 2 },
                { "user_id": "2", "link_status": 1, "link_type": 2 },
                { "user_id": "3", "link_status": 2, "link_type": 2 },
                { "user_id": "4", "link_status": 2, "link_type": 2 }
            ],
            "users": [
                { "id": "1", "username": "teen", "global_name": "Teen" },
                { "id": "3", "username": "other", "global_name": null }
            ]
        });
        let names: Vec<_> = parse(&body).unwrap().into_iter().map(|link| link.name).collect();
        assert_eq!(names, ["Teen", "other", "4"]);
    }

    #[test]
    fn an_unexpected_answer_is_not_an_empty_family() {
        assert_eq!(parse(&json!({ "message": "401: Unauthorized" })), None);
        assert_eq!(parse(&json!({ "linked_users": [{ "link_status": 2 }] })), None);
        assert_eq!(parse(&json!({ "linked_users": [], "users": [] })), Some(Vec::new()));
    }
}
