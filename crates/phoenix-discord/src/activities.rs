use std::sync::LazyLock;
use std::time::Duration;

use phoenix_api::Error as ApiError;
use phoenix_api::rest::RestClient;
use phoenix_backend::backend::{ActivityInstance, BackendError};
use phoenix_model::Id;
use phoenix_model::guild_live::activity_entry;
use reqwest::Method;
use serde_json::{Value, json};
use tokio::sync::broadcast::{self, error::RecvError};

pub(crate) const LAUNCH_WAIT: Duration = Duration::from_secs(10);
const MAX_CODE: usize = 2048;

static UPDATES: LazyLock<broadcast::Sender<Value>> = LazyLock::new(|| broadcast::channel(64).0);

pub(crate) fn updates() -> broadcast::Receiver<Value> {
    UPDATES.subscribe()
}

pub(crate) fn publish(data: &Value) {
    let _ = UPDATES.send(data.clone());
}

fn segment(s: &str) -> Result<&str, BackendError> {
    let safe = !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    safe.then_some(s).ok_or_else(|| BackendError("invalid activity identifier".into()))
}

fn session_body(session: &str) -> Result<Value, BackendError> {
    if session.is_empty() {
        return Err(BackendError("no gateway session".into()));
    }
    Ok(json!({ "session_id": session }))
}

async fn post(rest: &RestClient, path: &str, body: Value) -> Result<Value, BackendError> {
    rest.request_json(Method::POST, path, Some(body)).await.map_err(super::api_err)
}

fn launched(data: &Value, session: &str, channel: Id, application: Id) -> Option<ActivityInstance> {
    let ours = data.get("participants")?.as_array()?.iter().any(|p| p.get("session_id").and_then(Value::as_str) == Some(session));
    let ((location, app), activity) = activity_entry(data)?;
    (ours && app == application.0 && activity.channel == Some(channel.0)).then_some(ActivityInstance { location, application, activity })
}

pub(crate) async fn launch(
    rest: &RestClient,
    mut updates: broadcast::Receiver<Value>,
    session: &str,
    guild: Option<Id>,
    channel: Id,
    application: Id,
    wait: Duration,
) -> Result<ActivityInstance, BackendError> {
    let mut body = session_body(session)?;
    if let Some(g) = guild {
        body["guild_id"] = g.0.to_string().into();
    }
    post(rest, &format!("/activities/{}/{}", channel.0, application.0), body).await?;
    let event = async {
        loop {
            match updates.recv().await {
                Ok(data) => {
                    if let Some(instance) = launched(&data, session, channel, application) {
                        return Some(instance);
                    }
                }
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return None,
            }
        }
    };
    tokio::time::timeout(wait, event).await.ok().flatten().ok_or_else(|| BackendError("the activity did not start in time".into()))
}

pub(crate) async fn join(rest: &RestClient, session: &str, application: Id, instance: &str) -> Result<(), BackendError> {
    let path = format!("/activities/applications/{}/activity-instances/{}/join", application.0, segment(instance)?);
    post(rest, &path, session_body(session)?).await.map(|_| ())
}

pub(crate) async fn leave(rest: &RestClient, session: &str, application: Id, location: &str, instance: &str) -> Result<(), BackendError> {
    let path = format!("/applications/{}/activities/{}/instances/{}/leave", application.0, segment(location)?, segment(instance)?);
    post(rest, &path, session_body(session)?).await.map(|_| ())
}

pub(crate) async fn proxy_ticket(rest: &RestClient, application: Id) -> Result<Option<String>, ApiError> {
    let path = format!("/applications/{}/proxy-tickets", application.0);
    match rest.request_json(Method::POST, &path, Some(json!({}))).await {
        Ok(reply) => Ok(reply.get("ticket").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_owned)),
        Err(e @ ApiError::CaptchaRequired { .. }) => Err(e),
        Err(e) if e.is_unauthorized() => Err(e),
        Err(e) => {
            let (status, code) = match &e {
                ApiError::Api { status, body, .. } => (Some(*status), Some(body.code)),
                _ => (None, None),
            };
            tracing::warn!(application = application.0, ?status, ?code, "activity proxy ticket unavailable");
            Ok(None)
        }
    }
}

fn redirect_code(location: &str) -> Option<String> {
    let url = reqwest::Url::parse(location).ok()?;
    let code = url.query_pairs().find(|(key, _)| key == "code")?.1.into_owned();
    (!code.is_empty() && code.len() <= MAX_CODE).then_some(code)
}

pub(crate) async fn authorize(rest: &RestClient, path: &str, body: Value) -> Result<String, BackendError> {
    if !path.starts_with("/oauth2/authorize?client_id=") {
        return Err(BackendError("invalid authorization request".into()));
    }
    let reply = post(rest, path, body).await?;
    reply.get("location").and_then(Value::as_str).and_then(redirect_code).ok_or_else(|| BackendError("the authorization returned no code".into()))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use parking_lot::Mutex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    type Seen = Arc<Mutex<Vec<String>>>;

    async fn server(status: &'static str, reply: &'static str, updates: broadcast::Sender<Value>, events: Vec<Value>) -> (RestClient, Seen) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen = Seen::default();
        let log = seen.clone();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                loop {
                    let n = sock.read(&mut chunk).await.unwrap_or(0);
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf).into_owned();
                    let complete = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                        let length = head.to_ascii_lowercase().lines().find_map(|l| l.strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()));
                        body.len() >= length.unwrap_or(0)
                    });
                    if n == 0 || complete {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&buf).into_owned();
                let (head, body) = text.split_once("\r\n\r\n").unwrap_or_default();
                log.lock().push(format!("{} {body}", head.lines().next().unwrap_or_default().trim_end_matches(" HTTP/1.1")));
                for event in &events {
                    let _ = updates.send(event.clone());
                }
                let response = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{reply}", reply.len());
                let _ = sock.write_all(response.as_bytes()).await;
            }
        });
        (RestClient::with_base(Some("test-token".into()), phoenix_api::ClientProperties::linux_desktop(), base), seen)
    }

    fn event(session: &str, app: &str, channel: &str) -> Value {
        json!({
            "application_id": app,
            "launch_id": "7",
            "composite_instance_id": format!("i-7-gc-5-{channel}"),
            "location": { "id": format!("gc-5-{channel}"), "channel_id": channel },
            "participants": [{ "user_id": "1", "session_id": session }],
        })
    }

    #[tokio::test]
    async fn launch_waits_for_the_update_of_our_session() {
        let (tx, rx) = broadcast::channel(8);
        let events = vec![event("other", "42", "3"), event("s", "43", "3"), event("s", "42", "4"), event("s", "42", "3")];
        let (rest, seen) = server("204 No Content", "", tx.clone(), events).await;
        let got = launch(&rest, rx, "s", Some(Id(5)), Id(3), Id(42), LAUNCH_WAIT).await.unwrap();
        assert_eq!(got.location, "gc-5-3");
        assert_eq!(got.activity.launch_id.as_deref(), Some("7"));
        assert_eq!(got.activity.composite_instance_id.as_deref(), Some("i-7-gc-5-3"));
        assert_eq!(*seen.lock(), [r#"POST /activities/3/42 {"session_id":"s","guild_id":"5"}"#]);
    }

    #[tokio::test]
    async fn launch_fails_without_our_update() {
        let (tx, rx) = broadcast::channel(8);
        let (rest, _) = server("204 No Content", "", tx.clone(), vec![event("other", "42", "3")]).await;
        assert!(launch(&rest, rx, "s", Some(Id(5)), Id(3), Id(42), Duration::from_millis(100)).await.is_err());
    }

    #[tokio::test]
    async fn launch_reports_a_refused_request() {
        let (tx, rx) = broadcast::channel(8);
        let (rest, _) = server("403 Forbidden", r#"{"message":"Missing Permissions","code":50013}"#, tx.clone(), vec![event("s", "42", "3")]).await;
        assert!(launch(&rest, rx, "s", None, Id(3), Id(42), LAUNCH_WAIT).await.is_err());
    }

    #[tokio::test]
    async fn authorization_returns_only_the_code_of_the_redirect() {
        let (tx, _rx) = broadcast::channel(8);
        let (rest, seen) = server("200 OK", r#"{"location":"https://app.example/cb?code=c0de&state=s&access_token=other"}"#, tx.clone(), Vec::new()).await;
        let path = "/oauth2/authorize?client_id=42&response_type=code&scope=identify";
        assert_eq!(authorize(&rest, path, json!({"authorize": true})).await.unwrap(), "c0de");
        assert_eq!(*seen.lock(), [format!(r#"POST {path} {{"authorize":true}}"#)]);
        assert!(authorize(&rest, "/users/@me", json!({})).await.is_err());
        for reply in [r#"{}"#, r#"{"location":"https://app.example/cb?error=access_denied"}"#, r#"{"location":"nonsense"}"#] {
            let (rest, _) = server("200 OK", reply, tx.clone(), Vec::new()).await;
            assert!(authorize(&rest, path, json!({})).await.is_err(), "{reply}");
        }
    }

    #[tokio::test]
    async fn authentication_never_sends_the_account_credentials() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let head = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut chunk = [0u8; 4096];
            let n = sock.read(&mut chunk).await.unwrap();
            let reply = r#"{"scopes":["identify"]}"#;
            let response = format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{reply}", reply.len());
            sock.write_all(response.as_bytes()).await.unwrap();
            String::from_utf8_lossy(&chunk[..n]).to_ascii_lowercase()
        });
        let rest = RestClient::with_base(Some("account-token".into()), phoenix_api::ClientProperties::linux_desktop(), base);
        let reply = rest.application_authorization("app-token").await.unwrap();
        assert_eq!(reply["scopes"][0], "identify");
        let head = head.await.unwrap();
        assert!(head.starts_with("get /oauth2/@me "), "{head}");
        assert!(head.contains("authorization: bearer app-token"), "{head}");
        for secret in ["account-token", "cookie:", "x-super-properties", "x-fingerprint"] {
            assert!(!head.contains(secret), "{secret}: {head}");
        }
    }

    #[tokio::test]
    async fn join_leave_and_ticket_requests() {
        let (tx, _rx) = broadcast::channel(8);
        let (rest, seen) = server("200 OK", r#"{"ticket":"abc"}"#, tx, Vec::new()).await;
        join(&rest, "s", Id(42), "i-7-gc-5-3").await.unwrap();
        leave(&rest, "s", Id(42), "gc-5-3", "i-7-gc-5-3").await.unwrap();
        assert_eq!(proxy_ticket(&rest, Id(42)).await.unwrap().as_deref(), Some("abc"));
        assert!(join(&rest, "s", Id(42), "a/../b").await.is_err());
        assert!(leave(&rest, "s", Id(42), "gc-5-3?x", "i").await.is_err());
        assert!(join(&rest, "", Id(42), "i-7-gc-5-3").await.is_err());
        assert_eq!(
            *seen.lock(),
            [
                r#"POST /activities/applications/42/activity-instances/i-7-gc-5-3/join {"session_id":"s"}"#,
                r#"POST /applications/42/activities/gc-5-3/instances/i-7-gc-5-3/leave {"session_id":"s"}"#,
                "POST /applications/42/proxy-tickets {}",
            ]
        );
    }

    #[tokio::test]
    async fn a_missing_ticket_is_not_an_error() {
        let (tx, _rx) = broadcast::channel(8);
        let (rest, _) = server("404 Not Found", r#"{"message":"Unknown","code":0}"#, tx, Vec::new()).await;
        assert_eq!(proxy_ticket(&rest, Id(42)).await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_refused_session_is_not_hidden_behind_the_ticket() {
        let (tx, _rx) = broadcast::channel(8);
        let (rest, _) = server("401 Unauthorized", r#"{"message":"401: Unauthorized","code":0}"#, tx, Vec::new()).await;
        assert!(proxy_ticket(&rest, Id(42)).await.is_err());
    }
}
