use std::sync::atomic::{AtomicUsize, Ordering};

use futures_util::{SinkExt, StreamExt};
use phoenix_backend::backend::Backend;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;

use super::*;
use crate::store::MemoryStore;

type OnMe = Arc<dyn Fn() + Send + Sync>;

const REFUSED: &str = "Your session is no longer valid. Please log in again.";

#[derive(Default)]
struct Accounts {
    main: MemoryStore,
    account: MemoryStore,
}

impl TokenStore for Accounts {
    fn load(&self) -> Result<Option<Secret>, String> {
        self.main.load()
    }
    fn save(&self, token: &Secret) -> Result<(), String> {
        self.main.save(token)
    }
    fn clear(&self) -> Result<(), String> {
        self.main.clear()
    }
    fn load_account(&self, _: u64) -> Result<Option<Secret>, String> {
        self.account.load()
    }
    fn save_account(&self, _: u64, token: &Secret) -> Result<(), String> {
        self.account.save(token)
    }
    fn clear_account(&self, _: u64) -> Result<(), String> {
        self.account.clear()
    }
}

fn accounts() -> Arc<Accounts> {
    let store = Arc::new(Accounts::default());
    store.main.save(&Secret::new("dead-token")).unwrap();
    store.account.save(&Secret::new("dead-token")).unwrap();
    store
}

async fn refusing_rest(on_me: OnMe) -> String {
    fake_rest("401 Unauthorized", r#"{"message":"401: Unauthorized","code":0}"#, on_me).await
}

fn value(store: &MemoryStore) -> Option<String> {
    store.load().unwrap().map(|t| t.expose().to_owned())
}

async fn fake_rest(me_status: &'static str, me_body: &'static str, on_me: OnMe) -> String {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let on_me = on_me.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16384];
                let mut len = 0;
                while !buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut buf[len..]).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => len += n,
                    }
                }
                let me = buf[..len].starts_with(b"GET /users/@me ");
                if me {
                    on_me();
                }
                let (status, body) = if me { (me_status, me_body) } else { ("200 OK", "{}") };
                let resp = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}", body.len());
                let _ = s.write_all(resp.as_bytes()).await;
            });
        }
    });
    base
}

async fn fake_gateway(close: Option<u16>) -> (String, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", l.local_addr().unwrap());
    let connections = Arc::new(AtomicUsize::new(0));
    let count = connections.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = l.accept().await {
            count.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let Ok(mut ws) = tokio_tungstenite::accept_async(tcp).await else { return };
                if let Some(code) = close {
                    let _ = ws.send(WsMessage::Close(Some(CloseFrame { code: code.into(), reason: "Authentication failed.".into() }))).await;
                }
                while let Some(Ok(_)) = ws.next().await {}
            });
        }
    });
    (url, connections)
}

fn backend(api_base: String, gateway_url: String, store: Arc<dyn TokenStore>) -> DiscordBackend {
    let inner = Inner {
        rt: phoenix_api::net::handle(),
        sink: Mutex::new(None),
        session: Mutex::new(None),
        mfa_ticket: Mutex::new(None),
        mfa_instance: Mutex::new(None),
        mfa_opts: Mutex::new(Default::default()),
        suspended_token: Mutex::new(None),
        remote_auth: Mutex::new(None),
        pre_rest: Mutex::new(None),
        pre_session_pages: Mutex::new(Vec::new()),
        store,
        commits: Default::default(),
        saved_token: Mutex::new(None),
        props: ClientProperties::default(),
        api_base,
        gateway_url,
    };
    DiscordBackend { inner: Arc::new(inner) }
}

async fn refused(login: BoxFuture<ReadyData>) {
    let res = tokio::time::timeout(Duration::from_secs(20), login).await.expect("the refusal must end the login");
    let Err(e) = res else { panic!("a refused token cannot log in") };
    assert_eq!(e.user_message(), REFUSED);
}

async fn assert_refused(rest: String, gateway: String) {
    let store = accounts();
    let b = backend(rest, gateway, store.clone());
    static NEXT: AtomicUsize = AtomicUsize::new(990_000);
    let channel = NEXT.fetch_add(1, Ordering::SeqCst) as u64;
    msg_cache::put_with(channel, &[], true);
    assert!(msg_cache::peek(channel).is_some());
    refused(b.restore_session().unwrap()).await;
    assert!(msg_cache::peek(channel).is_none(), "the refused account's messages are dropped");
    assert_eq!(value(&store.main), None, "the dead token is forgotten");
    assert!(b.inner.session.lock().is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rest_401_at_startup_returns_to_login() {
    let rest = refusing_rest(Arc::new(|| {})).await;
    let (gateway, _) = fake_gateway(None).await;
    assert_refused(rest, gateway).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_4004_close_at_startup_returns_to_login_without_reconnecting() {
    let rest = fake_rest("200 OK", r#"{"id":"1","username":"a","discriminator":"0"}"#, Arc::new(|| {})).await;
    let (gateway, connections) = fake_gateway(Some(4004)).await;
    assert_refused(rest, gateway).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(connections.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_saved_while_restoring_survives_the_refusal() {
    let store = accounts();
    let other = store.clone();
    let rest = refusing_rest(Arc::new(move || other.main.save(&Secret::new("valid-token")).unwrap())).await;
    let (gateway, _) = fake_gateway(None).await;
    let b = backend(rest, gateway, store.clone());
    refused(b.restore_session().unwrap()).await;
    assert_eq!(value(&store.main).as_deref(), Some("valid-token"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_account_switch_only_forgets_the_refused_token() {
    let store = accounts();
    let rest = refusing_rest(Arc::new(|| {})).await;
    let (gateway, _) = fake_gateway(None).await;
    refused(backend(rest, gateway.clone(), store.clone()).switch_account(1)).await;
    assert_eq!(value(&store.account), None);

    let store = accounts();
    let other = store.clone();
    let rest = refusing_rest(Arc::new(move || other.account.save(&Secret::new("valid-token")).unwrap())).await;
    refused(backend(rest, gateway, store.clone()).switch_account(1)).await;
    assert_eq!(value(&store.account).as_deref(), Some("valid-token"));
}

async fn token_rest() -> String {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16384];
                let mut len = 0;
                while !buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut buf[len..]).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => len += n,
                    }
                }
                let head = String::from_utf8_lossy(&buf[..len]).into_owned();
                let me = head.starts_with("GET /users/@me ");
                let (status, body) = match me {
                    true if head.contains("dead-token") => ("401 Unauthorized", r#"{"message":"401: Unauthorized","code":0}"#),
                    true => ("200 OK", r#"{"id":"2","username":"b","discriminator":"0"}"#),
                    false => ("200 OK", "{}"),
                };
                let resp = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}", body.len());
                let _ = s.write_all(resp.as_bytes()).await;
            });
        }
    });
    base
}

async fn ready_gateway() -> String {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((tcp, _)) = l.accept().await {
            tokio::spawn(async move {
                let Ok(mut ws) = tokio_tungstenite::accept_async(tcp).await else { return };
                let hello = r#"{"op":10,"d":{"heartbeat_interval":45000}}"#;
                let ready = r#"{"op":0,"s":1,"t":"READY","d":{"v":9,"user":{"id":"2","username":"b","discriminator":"0"},"session_id":"s","guilds":[]}}"#;
                if ws.send(WsMessage::Text(hello.into())).await.is_err() {
                    return;
                }
                let _ = ws.next().await;
                let _ = ws.send(WsMessage::Text(ready.into())).await;
                while let Some(Ok(_)) = ws.next().await {}
            });
        }
    });
    url
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_switch_keeps_the_running_session_and_its_token() {
    let store = accounts();
    store.main.save(&Secret::new("valid-token")).unwrap();
    store.account.save(&Secret::new("valid-token")).unwrap();
    let b = backend(token_rest().await, ready_gateway().await, store.clone());
    tokio::time::timeout(Duration::from_secs(20), b.switch_account(2)).await.unwrap().unwrap();
    let session = b.inner.session.lock().clone().unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    store.account.save(&Secret::new("dead-token")).unwrap();
    refused(b.switch_account(3)).await;
    assert!(b.inner.session.lock().clone().is_some_and(|s| Arc::ptr_eq(&s, &session)));
    assert_eq!(value(&store.main).as_deref(), Some("valid-token"));
    b.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_restore_that_fails_after_a_switch_is_superseded() {
    let store = accounts();
    store.account.save(&Secret::new("valid-token")).unwrap();
    let commits = Arc::new(Mutex::new(None::<Arc<Inner>>));
    let seen = commits.clone();
    let rest = refusing_rest(Arc::new(move || {
        if let Some(inner) = seen.lock().as_ref() {
            inner.commits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }))
    .await;
    let (gateway, _) = fake_gateway(None).await;
    let b = backend(rest, gateway, store.clone());
    *commits.lock() = Some(b.inner.clone());
    let res = tokio::time::timeout(Duration::from_secs(20), b.restore_session().unwrap()).await.unwrap();
    assert!(res.err().unwrap().is_superseded());
    assert_eq!(value(&store.main), None, "the dead token is still forgotten");
}
