use std::sync::Arc;

use phoenix_api::rest::agent_scope::{CHANNELS_ENV, channels};
use phoenix_api::{
    ClientProperties, RestClient,
    models::Snowflake,
    rest::{CreateMessage, FileUpload},
};

fn main() -> anyhow::Result<()> {

    phoenix_shots::isolate_prefs();
    let args: Vec<String> = std::env::args().collect();
    anyhow::ensure!(args.len() >= 3, "usage: upload_probe \"<what is tested>\" <file>[:spoiler][:alt=text] ...");
    let what = args[1].clone();
    let test = channels().ok_or_else(|| anyhow::anyhow!("set {CHANNELS_ENV}"))?;
    let channel = match std::env::var("PROBE_CHANNEL").as_deref() {
        Ok("general") => test.general,
        _ => test.text,
    };
    let chunk = std::env::var("PROBE_CHUNK_KIB")
        .ok()
        .and_then(|c| c.parse::<usize>().ok())
        .map_or(phoenix_api::rest::uploads::UPLOAD_CHUNK, |k| k * 1024);
    anyhow::ensure!(chunk.is_multiple_of(256 * 1024), "chunk must be a multiple of 256 KiB");
    let mut files = Vec::new();
    for spec in &args[2..] {
        let mut parts = spec.split(':');
        let path = parts.next().unwrap_or_default();
        let mut f = FileUpload {
            filename: std::path::Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned(),
            bytes: std::fs::read(path)?,
            ..Default::default()
        };
        for p in parts {
            if p == "spoiler" {
                f.spoiler = true;
            } else if let Some(a) = p.strip_prefix("alt=") {
                f.description = Some(a.to_owned());
            }
        }
        files.push(f);
    }
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    rt.block_on(async move {
        let path = phoenix_shots::token_path().ok_or_else(|| anyhow::anyhow!("set {}", phoenix_shots::TOKEN_ENV))?;
        let token = phoenix_shots::read_token(&path).map_err(anyhow::Error::msg)?;
        let rest = RestClient::new(&token, ClientProperties::linux_desktop());
        let ch = rest.get_channel(Snowflake(channel)).await?;
        anyhow::ensure!(ch.id == Snowflake(channel), "unexpected test channel");
        let content = format!("[Test Phoenix] envoyé depuis le client Rust (Phoenix) — {what}");
        let progress: phoenix_api::rest::uploads::Progress = Arc::new(|a, b| {
            println!("progress {a}/{b}");
            true
        });
        let mut msg = CreateMessage::text(content);
        let t = std::time::Instant::now();
        let m = rest.send_message_with_uploads_chunked(Snowflake(channel), &mut msg, files, Some(progress), chunk).await?;
        println!("sent in {:?}, message {}", t.elapsed(), m.id);
        for a in &m.attachments {
            println!("  {} {} bytes {:?} alt={:?}", a.filename, a.size, a.content_type, a.description);
        }
        anyhow::Ok(())
    })
}
