use phoenix_api::rest::agent_scope::{CHANNELS_ENV, channels};
use phoenix_api::{ClientProperties, RestClient, models::Snowflake};

fn main() -> anyhow::Result<()> {

    phoenix_shots::isolate_prefs();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    rt.block_on(async move {
        let channel = channels().ok_or_else(|| anyhow::anyhow!("set {CHANNELS_ENV}"))?.text;
        let path = phoenix_shots::token_path().ok_or_else(|| anyhow::anyhow!("set {}", phoenix_shots::TOKEN_ENV))?;
        let token = phoenix_shots::read_token(&path).map_err(anyhow::Error::msg)?;
        let rest = RestClient::new(&token, ClientProperties::linux_desktop());
        let ch = rest.get_channel(Snowflake(channel)).await?;
        anyhow::ensure!(ch.id == Snowflake(channel), "unexpected test channel");
        let question = "[Test Phoenix] envoyé depuis le client Rust (Phoenix) — création de sondage";
        let answers = vec![("Oui".to_string(), Some((None, "👍".to_string()))), ("Non".to_string(), Some((None, "👎".to_string()))), ("Sans avis".to_string(), None)];
        let (mut body, headers) = phoenix_api::rest::forum::poll_send(question, &answers, 1, true);
        if let Ok(extra) = std::env::var("PROBE_EXTRA") {
            for (k, v) in serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&extra)? {
                body[k] = v;
            }
        }
        println!("body keys {:?}", body.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()));
        let sent = rest.request_json_with(reqwest::Method::POST, &format!("/channels/{channel}/messages"), Some(body), &headers).await?;
        let id = sent["id"].as_str().unwrap_or_default().to_string();
        let raw = rest.request_json(reqwest::Method::GET, &format!("/channels/{channel}/messages/{id}"), None).await?;
        let poll = &raw["poll"];
        println!("message {id} poll question {:?}", poll["question"]["text"]);
        println!("allow_multiselect {} layout {} expiry {}", poll["allow_multiselect"], poll["layout_type"], poll["expiry"]);
        for a in poll["answers"].as_array().into_iter().flatten() {
            println!("answer {} {} {}", a["answer_id"], a["poll_media"]["text"], a["poll_media"]["emoji"]);
        }
        anyhow::ensure!(poll["question"]["text"] == question && poll["answers"].as_array().map_or(0, |a| a.len()) == 3, "poll mismatch");
        anyhow::Ok(())
    })
}
