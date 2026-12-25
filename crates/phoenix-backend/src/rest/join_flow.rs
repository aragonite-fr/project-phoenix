use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};


pub fn onboarding_response_body(option_ids: &[String], prompt_ids: &[String], at: SystemTime) -> Value {
    let now_ms = at.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let mut responses_seen = serde_json::Map::new();
    for id in option_ids {
        responses_seen.insert(id.clone(), json!(now_ms));
    }
    let mut prompts_seen = serde_json::Map::new();
    for id in prompt_ids {
        prompts_seen.insert(id.clone(), json!(now_ms));
    }
    json!({
        "onboarding_responses": option_ids,
        "onboarding_prompts_seen": prompts_seen,
        "onboarding_responses_seen": responses_seen,
    })
}

pub fn member_verification_submit_body(version: &str, form_fields: &[Value]) -> Value {
    let fields: Vec<Value> = form_fields
        .iter()
        .map(|f| {
            let mut f = f.clone();
            if f.get("field_type").and_then(Value::as_str) == Some("TERMS")
                && let Some(o) = f.as_object_mut()
            {
                o.insert("response".into(), json!(true));
            }
            f
        })
        .collect();
    json!({
        "version": Some(version).filter(|v| !v.is_empty()),
        "form_fields": fields,
    })
}
