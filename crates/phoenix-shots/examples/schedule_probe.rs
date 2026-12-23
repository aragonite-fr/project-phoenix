use phoenix_api::rest::agent_scope::{CHANNELS_ENV, channels};
use phoenix_api::{
    ClientProperties, RestClient,
    models::Snowflake,
    rest::{CreateMessage, guild_manage::AdminCall},
};
use phoenix_app::{
    model::Id,
    ui::chat::scheduled,
};

fn main() -> anyhow::Result<()> {

    phoenix_shots::isolate_prefs();
    let what = std::env::args().nth(1).unwrap_or_else(|| "message programmé".into());
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    rt.block_on(async move {
        let channel = channels().ok_or_else(|| anyhow::anyhow!("set {CHANNELS_ENV}"))?.text;
        let path = phoenix_shots::token_path().ok_or_else(|| anyhow::anyhow!("set {}", phoenix_shots::TOKEN_ENV))?;
        let token = phoenix_shots::read_token(&path).map_err(anyhow::Error::msg)?;
        let rest = RestClient::new(&token, ClientProperties::linux_desktop());
        let ch = rest.get_channel(Snowflake(channel)).await?;
        anyhow::ensure!(ch.id == Snowflake(channel), "unexpected test channel");
        let now = chrono::Local::now().timestamp();
        let at = now + 15 * 60;
        let msg = CreateMessage::text(format!("[Test Phoenix] envoyé depuis le client Rust (Phoenix) — {what}"));
        let created = rest.admin(&scheduled::create_call(Id(channel), at, &msg)).await?;
        let keys: Vec<&String> = created.as_object().map(|o| o.keys().collect()).unwrap_or_default();
        println!("created, keys {keys:?}");
        let list = rest.get_scheduled_messages().await?;
        let mine = list.iter().find(|s| s.channel_id() == Snowflake(channel)).ok_or_else(|| anyhow::anyhow!("not listed"))?;
        println!("listed: {} at {} state {}", mine.id, mine.scheduled_timestamp, mine.state);
        anyhow::ensure!(mine.content().starts_with("[Test Phoenix]"), "content mismatch");
        let id = mine.id;
        rest.admin(&AdminCall::EditScheduled { id, at: Some(scheduled::iso(now + 20 * 60)), content: None, flags: None }).await?;
        println!("rescheduled");
        let edited = format!("{} (modifié)", mine.content());
        rest.admin(&scheduled::edit_content_call(Id(id.0), edited.clone(), mine.create_args.flags)).await?;
        let list = rest.get_scheduled_messages().await?;
        let after = list.iter().find(|s| s.id == id).ok_or_else(|| anyhow::anyhow!("edited message not listed"))?;
        anyhow::ensure!(after.content() == edited, "content edit not applied");
        println!("edited: at {} content ok", after.scheduled_timestamp);
        if std::env::var("PROBE_SEND_NOW").as_deref() == Ok("1") {
            rest.admin(&AdminCall::SendScheduledNow { id }).await?;
            println!("sent now");
        } else {
            rest.admin(&AdminCall::DeleteScheduled { id }).await?;
            println!("cancelled");
        }
        anyhow::Ok(())
    })
}
