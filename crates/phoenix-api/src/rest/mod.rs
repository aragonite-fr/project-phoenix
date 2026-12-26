pub mod guard;
pub mod agent_scope;
pub mod form;
pub mod auth;
pub mod profile;
pub mod settings;
pub mod cookies;
pub mod net;
pub mod ratelimit;
pub mod science;
pub mod search;
pub mod commands;
pub mod inbox;
pub mod moderation;
pub mod forum;
pub mod message_actions;
pub mod members;
pub mod guild_admin;
pub mod reporting;
pub mod guild_manage;
pub mod guild_server;
pub mod threads;
pub mod thread_create;
pub mod content_inventory;
pub mod collectibles;
pub mod frecency;
pub mod favorites;
pub mod soundboard;
pub mod voice_regions;
pub mod context;
pub mod experiments;
pub mod stage;
pub mod streams;
pub mod uploads;
pub mod backoff;

use std::sync::Arc;
use std::time::{Duration, Instant};

use net::header::{HeaderMap, HeaderValue};
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{ApiErrorBody, Error, Result};
use crate::models::*;
use crate::props::ClientProperties;
use ratelimit::{RateLimitInfo, RateLimiter, major_param, route_key};

pub const API_BASE: &str = "https://discord.com/api/v9";
const ORIGIN: &str = "https://discord.com";
const REFERER: &str = "https://discord.com/channels/@me";

static SHARED_JAR: std::sync::OnceLock<Arc<cookies::CookieJar>> = std::sync::OnceLock::new();

fn jar_for(base: &str) -> Arc<cookies::CookieJar> {
    if base != API_BASE || crate::paths::is_sandboxed() {
        return Arc::new(cookies::CookieJar::default());
    }
    SHARED_JAR
        .get_or_init(|| Arc::new(cookies::CookieJar::default_file().map(cookies::CookieJar::persistent).unwrap_or_default()))
        .clone()
}

fn base_host(base: &str) -> (String, String, bool) {
    url::Url::parse(base).map_or_else(
        |_| (String::new(), "/".into(), true),
        |u| (u.host_str().unwrap_or_default().to_ascii_lowercase(), u.path().trim_end_matches('/').to_owned(), u.scheme() == "https"),
    )
}

#[derive(Debug, Clone, Default)]
pub struct FileUpload {
    pub filename: String,
    pub bytes: Vec<u8>,
    pub content_type: Option<String>,
    pub description: Option<String>,
    pub spoiler: bool,
    pub duration_secs: Option<f64>,
    pub waveform: Option<String>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MessageQuery {
    pub before: Option<MessageId>,
    pub after: Option<MessageId>,
    pub around: Option<MessageId>,
    pub limit: Option<u8>,
}

impl MessageQuery {
    pub fn latest(limit: u8) -> Self {
        Self { limit: Some(limit), ..Default::default() }
    }
    pub fn before(id: MessageId, limit: u8) -> Self {
        Self { before: Some(id), limit: Some(limit), ..Default::default() }
    }
    pub fn after(id: MessageId, limit: u8) -> Self {
        Self { after: Some(id), limit: Some(limit), ..Default::default() }
    }
    pub fn around(id: MessageId, limit: u8) -> Self {
        Self { around: Some(id), limit: Some(limit), ..Default::default() }
    }

    fn to_query(self) -> String {
        let mut q = vec![format!("limit={}", self.limit.unwrap_or(50).clamp(1, 100))];
        if let Some(b) = self.before {
            q.push(format!("before={b}"));
        } else if let Some(a) = self.after {
            q.push(format!("after={a}"));
        } else if let Some(a) = self.around {
            q.push(format!("around={a}"));
        }
        q.join("&")
    }
}

#[derive(Debug, Clone, Default)]
pub struct CreateMessage {
    pub content: String,
    pub nonce: Option<String>,
    pub tts: bool,
    pub flags: Option<u64>,
    pub message_reference: Option<MessageReference>,
    pub sticker_ids: Vec<Snowflake>,
    pub allowed_mentions: Option<Value>,
    pub attachments: Vec<Value>,
    pub components: Vec<Value>,
    pub location: Option<String>,
}

pub const MOBILE_NETWORK_TYPE: &str = "unknown";
pub const ACTIVITY_STREAM_REQUEST: u8 = 6;

#[derive(Serialize)]
struct WireMessage<'a> {
    mobile_network_type: &'static str,
    content: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    nonce: Option<&'a str>,
    tts: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    message_reference: Option<WireReference<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    allowed_mentions: Option<&'a Value>,
    flags: u64,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    components: &'a [Value],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    sticker_ids: &'a [Snowflake],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    attachments: Vec<OrderedJson<'a>>,
}

pub struct OrderedJson<'a>(pub &'a Value, pub &'static [&'static str]);

impl Serialize for OrderedJson<'_> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let Value::Object(map) = self.0 else { return self.0.serialize(s) };
        let mut m = s.serialize_map(Some(map.len()))?;
        for k in self.1 {
            if let Some(v) = map.get(*k) {
                m.serialize_entry(k, v)?;
            }
        }
        for (k, v) in map.iter().filter(|(k, _)| !self.1.contains(&k.as_str())) {
            m.serialize_entry(k, v)?;
        }
        m.end()
    }
}

#[derive(Serialize)]
#[serde(untagged)]
enum WireReference<'a> {
    Reply {
        #[serde(skip_serializing_if = "Option::is_none")]
        guild_id: Option<GuildId>,
        #[serde(skip_serializing_if = "Option::is_none")]
        channel_id: Option<ChannelId>,
        #[serde(skip_serializing_if = "Option::is_none")]
        message_id: Option<MessageId>,
    },
    Other(&'a MessageReference),
}

impl<'a> WireReference<'a> {
    fn of(r: &'a MessageReference) -> Self {
        if r.kind.is_none() && r.fail_if_not_exists.is_none() {
            WireReference::Reply { guild_id: r.guild_id, channel_id: r.channel_id, message_id: r.message_id }
        } else {
            WireReference::Other(r)
        }
    }
}

impl Serialize for CreateMessage {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        WireMessage {
            mobile_network_type: MOBILE_NETWORK_TYPE,
            content: &self.content,
            nonce: self.nonce.as_deref(),
            tts: self.tts,
            message_reference: self.message_reference.as_ref().map(WireReference::of),
            allowed_mentions: self.allowed_mentions.as_ref(),
            flags: self.flags.unwrap_or(0),
            components: &self.components,
            sticker_ids: &self.sticker_ids,
            attachments: self.attachments.iter().map(|a| OrderedJson(a, uploads::ATTACHMENT_ORDER)).collect(),
        }
        .serialize(s)
    }
}

impl CreateMessage {
    pub fn text(content: impl Into<String>) -> Self {
        Self { content: content.into(), ..Default::default() }
    }

    pub fn reply_to(mut self, channel: ChannelId, message: MessageId, mention: bool) -> Self {
        self.message_reference = Some(MessageReference {
            kind: None,
            message_id: Some(message),
            channel_id: Some(channel),
            guild_id: None,
            fail_if_not_exists: None,
        });
        if !mention {
            self.allowed_mentions = Some(json!({"parse": ["users", "roles", "everyone"], "replied_user": false}));
        }
        self
    }

    pub fn in_guild(mut self, guild: Option<GuildId>) -> Self {
        if let Some(r) = self.message_reference.as_mut() {
            r.guild_id = guild;
        }
        self
    }

    pub fn with_location(mut self, location: impl Into<String>) -> Self {
        self.location = Some(location.into());
        self
    }
}

pub(crate) fn message_context(msg: &CreateMessage) -> Vec<(&'static str, String)> {
    let loc = msg.location.as_deref().unwrap_or(if msg.flags.is_some_and(|f| (f & (1 << 13)) != 0) {
        "voice_message"
    } else {
        "chat_input"
    });
    context::location(Some(loc))
}

#[derive(Clone)]
pub enum LoginResponse {
    Token { user_id: Option<UserId>, token: String },
    MfaRequired {
        user_id: Option<UserId>,
        ticket: String,
        totp: bool,
        sms: bool,
        backup: bool,
        webauthn: bool,
        login_instance_id: Option<String>,
    },
}

impl std::fmt::Debug for LoginResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Token { user_id, .. } => {
                f.debug_struct("Token").field("user_id", user_id).field("token", &"<redacted>").finish()
            }
            Self::MfaRequired { user_id, totp, sms, backup, webauthn, .. } => f
                .debug_struct("MfaRequired")
                .field("user_id", user_id)
                .field("ticket", &"<redacted>")
                .field("totp", totp)
                .field("sms", sms)
                .field("backup", backup)
                .field("webauthn", webauthn)
                .finish(),
        }
    }
}

#[derive(Deserialize)]
struct RawLogin {
    #[serde(default)]
    user_id: Option<UserId>,
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    mfa: bool,
    #[serde(default)]
    ticket: Option<String>,
    #[serde(default)]
    totp: bool,
    #[serde(default)]
    sms: bool,
    #[serde(default)]
    backup: bool,
    #[serde(default)]
    webauthn: Option<Value>,
    #[serde(default)]
    login_instance_id: Option<String>,
}

enum Body {
    None,
    Json(Value),
    Ordered(Value, Vec<u8>),
    Form(form::FormBody),
}

struct Inner {
    http: net::Client,
    base: String,
    token: Option<String>,
    props: ClientProperties,
    super_props: [String; 2],
    limiter: RateLimiter,
    max_retries: u32,
    locale: parking_lot::RwLock<String>,
    timezone: Option<String>,
    notes: parking_lot::Mutex<std::collections::HashMap<u64, Arc<tokio::sync::OnceCell<String>>>>,
    proto_writer: settings::ProtoWriter,
    fingerprint: parking_lot::RwLock<Option<String>>,
    sec_ch_ua: String,
    cookies: Arc<cookies::CookieJar>,
    host: (String, String, bool),
    referer: parking_lot::RwLock<String>,
    experiments: tokio::sync::OnceCell<Value>,
    pacer: ratelimit::SendPacer,
    ack_token: parking_lot::Mutex<Option<String>>,
    send_queue: tokio::sync::Mutex<()>,
    captcha: parking_lot::RwLock<Option<crate::captcha::Solver>>,
}

#[derive(Clone, Default)]
pub struct CaptchaSolution {
    pub key: String,
    pub rqtoken: Option<String>,
    pub session_id: Option<String>,
}

impl std::fmt::Debug for CaptchaSolution {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CaptchaSolution(<redacted>)")
    }
}

impl CaptchaSolution {
    pub fn from_challenge(key: String, body: &ApiErrorBody) -> Self {
        Self { key, rqtoken: body.captcha_rqtoken.clone(), session_id: body.captcha_session_id.clone() }
    }

    pub fn headers(&self) -> Vec<(&'static str, String)> {
        let mut h = vec![("x-captcha-key", self.key.clone())];
        if let Some(t) = &self.rqtoken {
            h.push(("x-captcha-rqtoken", t.clone()));
        }
        if let Some(s) = &self.session_id {
            h.push(("x-captcha-session-id", s.clone()));
        }
        h
    }
}

static SENT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn requests_sent() -> u64 {
    SENT.load(std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone)]
pub struct RestClient {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for RestClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RestClient").field("base", &self.inner.base).finish_non_exhaustive()
    }
}

const DISCORD_EPOCH_MS: u64 = 1_420_070_400_000;

fn last_viewed_days(now_ms: u64) -> u64 {
    (now_ms.saturating_sub(DISCORD_EPOCH_MS)).div_ceil(86_400_000)
}

#[derive(Serialize)]
struct AckBody<'a> {
    token: Option<&'a str>,
    last_viewed: u64,
}

fn ack_body_at(token: Option<&str>, now_ms: u64) -> Body {
    let b = AckBody { token, last_viewed: last_viewed_days(now_ms) };
    Body::Ordered(json!({ "token": token, "last_viewed": b.last_viewed }), serde_json::to_vec(&b).unwrap_or_default())
}

fn ack_body(token: Option<&str>) -> Body {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    ack_body_at(token, now)
}

pub(crate) fn emoji_segment(emoji: &ReactionEmoji) -> String {
    let mut out = String::new();
    for b in emoji.route_form().bytes() {
        if b.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn add_reaction_path(channel: ChannelId, message: MessageId, emoji: &ReactionEmoji) -> String {
    format!("/channels/{channel}/messages/{message}/reactions/{}/@me?location=Message&type=0", emoji_segment(emoji))
}

pub fn remove_reaction_path(channel: ChannelId, message: MessageId, emoji: &ReactionEmoji, user: &str) -> String {
    format!("/channels/{channel}/messages/{message}/reactions/{}/0/{user}?location=Message&burst=false", emoji_segment(emoji))
}

fn ack_token(bytes: &[u8]) -> Option<String> {
    serde_json::from_slice::<Value>(bytes).ok()?.get("token")?.as_str().map(str::to_owned)
}

impl RestClient {
    pub fn new(token: impl Into<String>, props: ClientProperties) -> Self {
        Self::build(Some(token.into()), props, API_BASE.to_owned())
    }

    pub fn unauthenticated(props: ClientProperties) -> Self {
        Self::build(None, props, API_BASE.to_owned())
    }

    pub fn with_base(token: Option<String>, props: ClientProperties, base: impl Into<String>) -> Self {
        Self::build(token, props, base.into())
    }

    fn build(token: Option<String>, props: ClientProperties, base: String) -> Self {
        let http = net::client();
        let chrome = props.user_agent().split("Chrome/").nth(1).and_then(|r| r.split(' ').next()).unwrap_or(crate::props::DEFAULT_CHROME_VERSION).to_owned();
        let super_props = [props.to_header_with("focused"), props.to_header_with("unfocused")];
        let referer = if token.is_some() { REFERER.to_owned() } else { format!("{ORIGIN}/login") };
        let locale = crate::props::os_discord_locale();
        let cookies = jar_for(&base);
        let host = base_host(&base);
        if base == API_BASE && !host.0.is_empty() {
            cookies.set_session(&host.0, "locale", &locale);
        }
        Self {
            inner: Arc::new(Inner { http, token, props, super_props, limiter: RateLimiter::new(), max_retries: 3,
                locale: parking_lot::RwLock::new(locale),
                timezone: crate::props::os_timezone(),
                notes: Default::default(),
                proto_writer: Default::default(),
                fingerprint: Default::default(),
                sec_ch_ua: crate::props::sec_ch_ua(&chrome),
                cookies,
                host,
                referer: parking_lot::RwLock::new(referer),
                experiments: Default::default(),
                pacer: ratelimit::SendPacer::new(guard::agent_session()),
                ack_token: Default::default(),
                send_queue: Default::default(),
                captcha: Default::default(),
                base,
            }),
        }
    }

    pub fn token(&self) -> Option<&str> {
        self.inner.token.as_deref()
    }

    pub fn properties(&self) -> &ClientProperties {
        &self.inner.props
    }

    pub fn set_locale(&self, locale: &str) {
        if !locale.is_empty() {
            *self.inner.locale.write() = locale.to_owned();
            if !self.inner.host.0.is_empty() {
                self.inner.cookies.set_session(&self.inner.host.0, "locale", locale);
            }
        }
    }

    pub fn has_discord_cookies(&self) -> bool {
        self.inner.cookies.has_discord_cookies(&self.inner.host.0, cookies::now_secs())
    }

    pub async fn bootstrap_cookies(&self) -> Result<()> {
        if self.has_discord_cookies() {
            return Ok(());
        }
        let _ = self.fetch_experiments().await?;
        Ok(())
    }

    pub fn locale(&self) -> String {
        self.inner.locale.read().clone()
    }

    fn headers(&self, method: &Method) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert("sec-ch-ua-platform", HeaderValue::from_static(crate::props::sec_ch_ua_platform(&self.inner.props.os)));
        if let Some(t) = &self.inner.token
            && let Ok(v) = HeaderValue::from_str(t)
        {
            h.insert(net::header::AUTHORIZATION, v);
        }
        if let Ok(v) = HeaderValue::from_str(&self.inner.referer.read()) {
            h.insert(net::header::REFERER, v);
        }
        if let Ok(v) = HeaderValue::from_str(self.inner.props.user_agent()) {
            h.insert(net::header::USER_AGENT, v);
        }
        if let Some(enc) = net::ACCEPT_ENCODING {
            h.insert(net::header::ACCEPT_ENCODING, HeaderValue::from_static(enc));
        }
        h.insert("x-debug-options", HeaderValue::from_static("bugReporterEnabled"));
        let locale = self.inner.locale.read().clone();
        if let Ok(v) = HeaderValue::from_str(&crate::props::accept_language(&locale, &crate::props::os_locale_tag()))
        {
            h.insert(net::header::ACCEPT_LANGUAGE, v);
        }
        if let Ok(v) = HeaderValue::from_str(&self.inner.sec_ch_ua) {
            h.insert("sec-ch-ua", v);
        }
        h.insert("sec-ch-ua-mobile", HeaderValue::from_static("?0"));
        if let Some(tz) = &self.inner.timezone
            && let Ok(v) = HeaderValue::from_str(tz)
        {
            h.insert("x-discord-timezone", v);
        }
        let state = usize::from(crate::props::client_app_state() != "focused");
        if let Ok(v) = HeaderValue::from_str(&self.inner.super_props[state]) {
            h.insert("x-super-properties", v);
        }
        if let Ok(v) = HeaderValue::from_str(&locale) {
            h.insert("x-discord-locale", v);
        }
        if let Some(fp) = self.inner.fingerprint.read().as_deref()
            && let Ok(v) = HeaderValue::from_str(fp)
        {
            h.insert("x-fingerprint", v);
        }
        h.insert(net::header::ACCEPT, HeaderValue::from_static("*/*"));
        if *method != Method::GET && *method != Method::HEAD {
            h.insert(net::header::ORIGIN, HeaderValue::from_static(ORIGIN));
        }
        h.insert("sec-fetch-site", HeaderValue::from_static("same-origin"));
        h.insert("sec-fetch-mode", HeaderValue::from_static("cors"));
        h.insert("sec-fetch-dest", HeaderValue::from_static("empty"));
        h.insert("priority", HeaderValue::from_static("u=1, i"));
        h
    }

    fn cookie_headers(&self, path: &str, h: &mut HeaderMap) {
        let (host, prefix, secure) = &self.inner.host;
        let full = format!("{prefix}{path}");
        for c in self.inner.cookies.crumbs(host, &full, *secure) {
            if let Ok(v) = HeaderValue::from_str(&c) {
                h.append(net::header::COOKIE, v);
            }
        }
    }

    pub fn set_referer_route(&self, route: &str) {
        let route = if route.starts_with('/') { route } else { "/channels/@me" };
        *self.inner.referer.write() = format!("{ORIGIN}{route}");
    }

    pub fn referer_route(&self) -> String {
        let r = self.inner.referer.read();
        r.strip_prefix(ORIGIN).unwrap_or("/channels/@me").to_owned()
    }

    pub fn cookie_names(&self) -> Vec<String> {
        self.inner.cookies.names()
    }

    async fn raw(&self, method: Method, path: &str, body: Body) -> Result<(StatusCode, Vec<u8>)> {
        self.raw_failed(method, path, body, 0).await
    }

    async fn raw_failed(&self, method: Method, path: &str, body: Body, failed: u32) -> Result<(StatusCode, Vec<u8>)> {
        self.raw_with(method, path, body, failed, &[]).await
    }

    pub fn set_captcha_solver(&self, solver: Option<crate::captcha::Solver>) {
        *self.inner.captcha.write() = solver;
    }

    fn captcha_solver(&self) -> Option<crate::captcha::Solver> {
        self.inner.captcha.read().clone().or_else(crate::captcha::global)
    }

    async fn raw_with(&self, method: Method, path: &str, body: Body, failed: u32, extra: &[(&'static str, String)]) -> Result<(StatusCode, Vec<u8>)> {
        let mut headers = extra.to_vec();
        let mut solves = 0;
        loop {
            match self.raw_once(method.clone(), path, &body, failed, &headers).await {
                Err(Error::CaptchaRequired { sitekey, body: challenge }) if solves < crate::captcha::MAX_SOLVES => {
                    let Some(solve) = self.captcha_solver() else { return Err(Error::CaptchaRequired { sitekey, body: challenge }) };
                    let Some(solution) = solve((*challenge).clone()).await else {
                        return Err(Error::CaptchaRequired { sitekey, body: challenge });
                    };
                    solves += 1;
                    headers.retain(|(k, _)| !k.starts_with("x-captcha-"));
                    headers.extend(solution.headers());
                    tracing::info!(%method, path, "captcha solved, replaying the request");
                }
                other => return other,
            }
        }
    }

    async fn raw_once(&self, method: Method, path: &str, body: &Body, failed: u32, extra: &[(&'static str, String)]) -> Result<(StatusCode, Vec<u8>)> {
        let sent = match body {
            Body::Json(v) | Body::Ordered(v, _) => Some(v),
            Body::None | Body::Form(_) => None,
        };
        if let Some(err) = crate::offline::refusal(&method, path) {
            return Err(err);
        }
        if let Some(err) = crate::trap::refusal(&method, path, sent) {
            tracing::warn!(%method, path, "trap channel: write refused");
            return Err(err);
        }
        let scoped = agent_scope::scoped(guard::agent_session(), &self.inner.base);
        if scoped && let Some(err) = agent_scope::refusal(&method, path, sent) {
            tracing::warn!(%method, path, "agent session: write refused");
            return Err(err);
        }
        let route = route_key(method.as_str(), path);
        let major = major_param(path).to_owned();
        let url = format!("{}{}", self.inner.base, path);
        let mut attempt = 0;
        let mut backoff = backoff::Backoff::default();
        if let Some(kind) = ratelimit::paced_kind(method.as_str(), path) {
            while let Some(wait) = self.inner.pacer.acquire(kind, &major, Instant::now()) {
                tracing::debug!(%route, ?wait, "send pacer: waiting");
                tokio::time::sleep(wait).await;
            }
        }
        loop {
            while let Some(wait) = self.inner.limiter.acquire(&route, &major, Instant::now()) {
                tracing::debug!(%route, ?wait, "rate limit: waiting");
                tokio::time::sleep(wait).await;
            }
            let mut headers = self.headers(&method);
            let retried = failed + backoff.fails();
            if retried > 0
                && let Ok(v) = HeaderValue::from_str(&retried.to_string())
            {
                headers.insert("x-failed-requests", v);
            }
            for (name, value) in extra {
                if let (Ok(n), Ok(v)) = (net::header::HeaderName::from_bytes(name.as_bytes()), HeaderValue::from_str(value)) {
                    headers.insert(n, v);
                }
            }
            self.cookie_headers(path, &mut headers);
            let payload = match body {
                Body::None if matches!(method, Method::POST | Method::PUT | Method::PATCH) => Some(Vec::new()),
                Body::None => None,
                Body::Json(v) => {
                    headers.insert(net::header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
                    Some(serde_json::to_vec(v).unwrap_or_default())
                }
                Body::Ordered(_, bytes) => {
                    headers.insert(net::header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
                    Some(bytes.clone())
                }
                Body::Form(f) => {
                    let boundary = form::FormBody::boundary();
                    if let Ok(v) = HeaderValue::from_str(&form::FormBody::content_type(&boundary)) {
                        headers.insert(net::header::CONTENT_TYPE, v);
                    }
                    for (k, v) in &f.headers {
                        if let (Ok(k), Ok(v)) = (net::header::HeaderName::from_bytes(k.as_bytes()), HeaderValue::from_str(v)) {
                            headers.insert(k, v);
                        }
                    }
                    Some(f.encode(&boundary))
                }
            };
            if let Some(p) = &payload {
                headers.insert(net::header::CONTENT_LENGTH, HeaderValue::from(p.len()));
            }
            let mut req = self.inner.http.request(method.clone(), &url).headers(net::chromium_order(headers));
            if let Some(p) = payload {
                req = req.body(p);
            }
            SENT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let resp = match req.send().await {
                Ok(r) => r,
                Err(e) => {
                    self.inner.limiter.release(&route, &major);
                    return Err(e.into());
                }
            };
            let status = resp.status();
            self.inner.cookies.store(&self.inner.host.0, &format!("{}{path}", self.inner.host.1), resp.headers());
            let info = RateLimitInfo::from_headers(resp.headers());
            let now = Instant::now();
            self.inner.limiter.update(&route, &major, &info, now);
            let bytes = resp.bytes().await?.to_vec();

            if status == StatusCode::TOO_MANY_REQUESTS {
                #[derive(Deserialize, Default)]
                struct Rl {
                    #[serde(default)]
                    retry_after: f64,
                    #[serde(default)]
                    global: bool,
                }
                let rl: Rl = serde_json::from_slice(&bytes).unwrap_or_default();
                let retry = Duration::from_secs_f64(rl.retry_after.clamp(0.0, 3600.0))
                    .max(info.reset_after.unwrap_or_default());
                let global = rl.global || info.global;
                self.inner.limiter.on_429(&route, &major, retry, global, now);
                if attempt >= self.inner.max_retries {
                    return Err(Error::RateLimited { retry_after: retry, global });
                }
                attempt += 1;
                tracing::warn!(%route, ?retry, global, "429, retrying");
                continue;
            }
            if backoff::retries_status(status.as_u16()) && attempt < self.inner.max_retries {
                attempt += 1;
                tokio::time::sleep(backoff.fail()).await;
                continue;
            }
            if !status.is_success() {
                let raw = String::from_utf8_lossy(&bytes).into_owned();
                let body: ApiErrorBody = serde_json::from_slice(&bytes).unwrap_or_default();
                if body.captcha_key.is_some() {
                    return Err(Error::CaptchaRequired { sitekey: body.captcha_sitekey.clone(), body: Box::new(body) });
                }
                return Err(Error::Api { status: status.as_u16(), body: Box::new(body), raw });
            }
            if scoped {
                agent_scope::observe(&method, path, &bytes);
            }
            return Ok((status, bytes));
        }
    }

    async fn call<T: DeserializeOwned>(&self, method: Method, path: &str, body: Body) -> Result<T> {
        let (_, bytes) = self.raw(method, path, body).await?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    async fn call_empty(&self, method: Method, path: &str, body: Body) -> Result<()> {
        self.raw(method, path, body).await.map(|_| ())
    }

    pub async fn get_me(&self) -> Result<User> {
        self.call(Method::GET, "/users/@me", Body::None).await
    }

    pub async fn get_user(&self, id: UserId) -> Result<User> {
        self.call(Method::GET, &format!("/users/{id}"), Body::None).await
    }

    pub async fn get_guilds(&self) -> Result<Vec<PartialGuild>> {
        self.call(Method::GET, "/users/@me/guilds?with_counts=true", Body::None).await
    }

    pub async fn get_private_channels(&self) -> Result<Vec<Channel>> {
        self.call(Method::GET, "/users/@me/channels", Body::None).await
    }

    pub async fn create_dm(&self, recipient: UserId) -> Result<Channel> {
        self.create_group_dm(&[recipient]).await
    }

    pub async fn create_group_dm(&self, recipients: &[UserId]) -> Result<Channel> {
        let body = Body::Json(json!({ "recipients": recipients }));
        let (_, bytes) = self.raw_with(Method::POST, "/users/@me/channels", body, 0, &context::location(None)).await?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub async fn get_relationships(&self) -> Result<Vec<Relationship>> {
        self.call(Method::GET, "/users/@me/relationships", Body::None).await
    }

    pub async fn request_json(&self, method: Method, path: &str, body: Option<Value>) -> Result<Value> {
        let body = body.map(Body::Json).unwrap_or(Body::None);
        let (_, bytes) = self.raw(method, path, body).await?;
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub async fn application_authorization(&self, access_token: &str) -> Result<Value> {
        const PATH: &str = "/oauth2/@me";
        if let Some(err) = crate::offline::refusal(&Method::GET, PATH) {
            return Err(err);
        }
        let mut bearer = HeaderValue::from_str(&format!("Bearer {access_token}")).map_err(|_| guard::blocked(&Method::GET, "/oauth2/@me (invalid token)"))?;
        bearer.set_sensitive(true);
        let client = net::builder().redirect(net::redirect::Policy::none()).build()?;
        let response = client
            .get(format!("{}{PATH}", self.inner.base))
            .header(net::header::AUTHORIZATION, bearer)
            .header(net::header::USER_AGENT, self.inner.props.user_agent())
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            return Err(Error::Api { status: status.as_u16(), body: Box::default(), raw: String::new() });
        }
        Ok(serde_json::from_slice(&response.bytes().await?)?)
    }

    pub async fn request_json_with(&self, method: Method, path: &str, body: Option<Value>, extra: &[(&'static str, String)]) -> Result<Value> {
        let body = body.map(Body::Json).unwrap_or(Body::None);
        let (_, bytes) = self.raw_with(method, path, body, 0, extra).await?;
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub async fn request_json_mfa(&self, method: Method, path: &str, body: Option<Value>, mfa_token: &str) -> Result<Value> {
        let body = body.map(Body::Json).unwrap_or(Body::None);
        let (_, bytes) = self.raw_with(method, path, body, 0, &[("x-discord-mfa-authorization", mfa_token.to_owned())]).await?;
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub async fn mfa_finish(&self, ticket: &str, method: guild_manage::AdminMfaMethod, code: &str) -> Result<String> {
        #[derive(Deserialize)]
        struct T {
            token: String,
        }
        let code: String = code.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
        let t: T = self.call(Method::POST, "/mfa/finish", Body::Json(json!({ "ticket": ticket, "mfa_type": method.api_name(), "data": code }))).await?;
        Ok(t.token)
    }

    pub async fn get_guild(&self, id: GuildId) -> Result<Guild> {
        self.call(Method::GET, &format!("/guilds/{id}"), Body::None).await
    }

    pub async fn get_guild_channels(&self, id: GuildId) -> Result<Vec<Channel>> {
        self.call(Method::GET, &format!("/guilds/{id}/channels"), Body::None).await
    }

    pub async fn get_guild_member(&self, guild: GuildId, user: UserId) -> Result<Member> {
        self.call(Method::GET, &format!("/guilds/{guild}/members/{user}"), Body::None).await
    }

    pub async fn get_channel(&self, id: ChannelId) -> Result<Channel> {
        self.call(Method::GET, &format!("/channels/{id}"), Body::None).await
    }

    pub async fn get_messages(&self, channel: ChannelId, q: MessageQuery) -> Result<Vec<Message>> {
        self.call(Method::GET, &format!("/channels/{channel}/messages?{}", q.to_query()), Body::None)
            .await
    }

    pub async fn get_pinned_messages(&self, channel: ChannelId) -> Result<Vec<Message>> {
        self.call(Method::GET, &format!("/channels/{channel}/pins"), Body::None).await
    }

    pub async fn request_stream(&self, channel: ChannelId, target: Snowflake, application_id: Option<&str>, party_id: Option<&str>, session_id: &str) -> Result<Message> {
        let mut activity = serde_json::json!({ "type": ACTIVITY_STREAM_REQUEST, "session_id": session_id, "target_user_id": target.to_string() });
        if let Some(p) = party_id {
            activity["party_id"] = p.into();
        }
        let mut body = serde_json::json!({
            "mobile_network_type": MOBILE_NETWORK_TYPE,
            "content": format!("<@{target}>"),
            "nonce": Snowflake::next_nonce().to_string(),
            "tts": false,
            "flags": 0,
            "activity": activity,
        });
        if let Some(a) = application_id {
            body["application_id"] = a.into();
        }
        let _queue = self.inner.send_queue.lock().await;
        self.call(Method::POST, &format!("/channels/{channel}/messages"), Body::Json(body)).await
    }

    pub async fn send_message(&self, channel: ChannelId, msg: CreateMessage) -> Result<Message> {
        self.send_message_failed(channel, msg, 0).await
    }

    pub async fn send_message_failed(&self, channel: ChannelId, mut msg: CreateMessage, failed: u32) -> Result<Message> {
        fill_nonce(&mut msg);
        let extra = message_context(&msg);
        let _queue = self.inner.send_queue.lock().await;
        let body = Body::Ordered(serde_json::to_value(&msg)?, serde_json::to_vec(&msg)?);
        let (_, bytes) = self.raw_with(Method::POST, &format!("/channels/{channel}/messages"), body, failed, &extra).await?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub async fn send_message_with_files(
        &self,
        channel: ChannelId,
        mut msg: CreateMessage,
        files: Vec<FileUpload>,
    ) -> Result<Message> {
        self.send_message_with_uploads_chunked(channel, &mut msg, files, None, uploads::UPLOAD_CHUNK).await
    }

    pub async fn edit_message(&self, channel: ChannelId, message: MessageId, content: &str) -> Result<Message> {
        self.call(
            Method::PATCH,
            &format!("/channels/{channel}/messages/{message}"),
            Body::Json(json!({ "content": content })),
        )
        .await
    }

    pub async fn patch_message_attachments(&self, channel: ChannelId, message: MessageId, attachments: Value) -> Result<Message> {
        self.call(
            Method::PATCH,
            &format!("/channels/{channel}/messages/{message}"),
            Body::Json(json!({ "attachments": attachments })),
        )
        .await
    }

    pub async fn patch_message_flags(&self, channel: ChannelId, message: MessageId, flags: u64) -> Result<Message> {
        self.call(Method::PATCH, &format!("/channels/{channel}/messages/{message}"), Body::Json(json!({ "flags": flags }))).await
    }

    pub async fn delete_message(&self, channel: ChannelId, message: MessageId) -> Result<()> {
        self.call_empty(Method::DELETE, &format!("/channels/{channel}/messages/{message}"), Body::None)
            .await
    }

    pub async fn ack_message(&self, channel: ChannelId, message: MessageId) -> Result<()> {
        let sent = self.inner.ack_token.lock().clone();
        let (_, bytes) = self
            .raw(Method::POST, &format!("/channels/{channel}/messages/{message}/ack"), ack_body(sent.as_deref()))
            .await?;
        if let Some(next) = ack_token(&bytes) {
            let mut t = self.inner.ack_token.lock();
            if *t == sent {
                *t = Some(next);
            }
        }
        Ok(())
    }

    pub async fn ack_message_manual(&self, channel: ChannelId, message: MessageId, mention_count: u32) -> Result<()> {
        self.call_empty(
            Method::POST,
            &format!("/channels/{channel}/messages/{message}/ack"),
            Body::Json(json!({ "manual": true, "mention_count": mention_count })),
        )
        .await
    }

    pub async fn pin_message(&self, channel: ChannelId, message: MessageId) -> Result<()> {
        self.call_empty(Method::PUT, &format!("/channels/{channel}/pins/{message}"), Body::None).await
    }

    pub async fn unpin_message(&self, channel: ChannelId, message: MessageId) -> Result<()> {
        self.call_empty(Method::DELETE, &format!("/channels/{channel}/pins/{message}"), Body::None).await
    }

    pub async fn trigger_typing(&self, channel: ChannelId) -> Result<()> {
        self.call_empty(Method::POST, &format!("/channels/{channel}/typing"), Body::None).await
    }

    fn reaction_path(channel: ChannelId, message: MessageId, emoji: &ReactionEmoji) -> String {
        format!("/channels/{channel}/messages/{message}/reactions/{}", emoji_segment(emoji))
    }

    pub async fn add_reaction(&self, channel: ChannelId, message: MessageId, emoji: &ReactionEmoji) -> Result<()> {
        self.call_empty(Method::PUT, &add_reaction_path(channel, message, emoji), Body::None).await
    }

    pub async fn remove_own_reaction(&self, channel: ChannelId, message: MessageId, emoji: &ReactionEmoji) -> Result<()> {
        self.call_empty(Method::DELETE, &remove_reaction_path(channel, message, emoji, "@me"), Body::None).await
    }

    pub async fn remove_user_reaction(
        &self,
        channel: ChannelId,
        message: MessageId,
        emoji: &ReactionEmoji,
        user: UserId,
    ) -> Result<()> {
        self.call_empty(Method::DELETE, &remove_reaction_path(channel, message, emoji, &user.to_string()), Body::None).await
    }

    pub async fn get_reactions(
        &self,
        channel: ChannelId,
        message: MessageId,
        emoji: &ReactionEmoji,
        limit: u8,
        burst: bool,
    ) -> Result<Vec<User>> {
        let p = format!("{}?limit={}&type={}", Self::reaction_path(channel, message, emoji), limit.clamp(1, 100), u8::from(burst));
        self.call(Method::GET, &p, Body::None).await
    }

    pub async fn get_gateway_url(&self) -> Result<String> {
        #[derive(Deserialize)]
        struct G {
            url: String,
        }
        let g: G = self.call(Method::GET, "/gateway", Body::None).await?;
        Ok(g.url)
    }

    pub async fn login(&self, login: &str, password: &str) -> Result<LoginResponse> {
        self.login_with(login, password, None).await
    }

    pub async fn login_with(&self, login: &str, password: &str, captcha: Option<&CaptchaSolution>) -> Result<LoginResponse> {
        self.login_undelete(login, password, false, captcha).await
    }

    pub async fn login_undelete(&self, login: &str, password: &str, undelete: bool, captcha: Option<&CaptchaSolution>) -> Result<LoginResponse> {
        let body = Body::Json(json!({
            "login": login,
            "password": password,
            "undelete": undelete,
            "login_source": null,
            "gift_code_sku_id": null,
        }));
        let headers = captcha.map(CaptchaSolution::headers).unwrap_or_default();
        let (_, bytes) = self.raw_with(Method::POST, "/auth/login", body, 0, &headers).await?;
        parse_login(serde_json::from_slice(&bytes)?)
    }

    pub fn fingerprint(&self) -> Option<String> {
        self.inner.fingerprint.read().clone()
    }

    pub fn set_fingerprint(&self, fp: Option<String>) {
        *self.inner.fingerprint.write() = fp.filter(|f| !f.is_empty());
    }

    pub async fn ensure_fingerprint(&self) -> Option<String> {
        if self.inner.token.is_some() {
            return None;
        }
        if let Some(fp) = self.fingerprint() {
            return Some(fp);
        }
        #[derive(Deserialize)]
        struct E {
            #[serde(default)]
            fingerprint: Option<String>,
        }
        let e: E = serde_json::from_value(self.fetch_experiments().await.ok()?).ok()?;
        self.set_fingerprint(e.fingerprint);
        self.fingerprint()
    }
}

fn parse_login(raw: RawLogin) -> Result<LoginResponse> {
    if let Some(token) = raw.token {
        return Ok(LoginResponse::Token { user_id: raw.user_id, token });
    }
    if raw.mfa
        && let Some(ticket) = raw.ticket
    {
        return Ok(LoginResponse::MfaRequired {
            user_id: raw.user_id,
            ticket,
            totp: raw.totp,
            sms: raw.sms,
            backup: raw.backup,
            webauthn: raw.webauthn.is_some_and(|v| !v.is_null()),
            login_instance_id: raw.login_instance_id,
        });
    }
    Err(Error::Protocol("login response had neither token nor MFA ticket".into()))
}

fn fill_nonce(msg: &mut CreateMessage) {
    if msg.nonce.is_none() {
        msg.nonce = Some(Snowflake::next_nonce().to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_hint_follows_props() {
        use crate::props::DesktopOs;
        for (os, hint) in [(DesktopOs::Linux, "\"Linux\""), (DesktopOs::Windows, "\"Windows\""), (DesktopOs::MacOs, "\"macOS\"")] {
            let props = ClientProperties::from_parts(os, &crate::BuildInfo::default_for(os), &crate::props::Host::current());
            let rest = RestClient::unauthenticated(props);
            assert_eq!(rest.headers(&Method::GET)["sec-ch-ua-platform"], hint);
        }
    }

    #[test]
    fn ack_cycles_the_token_like_the_client() {
        let raw = |b: Body| match b {
            Body::Ordered(_, bytes) => String::from_utf8(bytes).unwrap(),
            _ => panic!("ack must be an ordered JSON body"),
        };
        let now = 1_795_600_800_000;
        assert_eq!(last_viewed_days(now), 4347);
        assert_eq!(raw(ack_body_at(None, now)), r#"{"token":null,"last_viewed":4347}"#);
        assert_eq!(raw(ack_body_at(Some("abc"), now)), r#"{"token":"abc","last_viewed":4347}"#);
        assert_eq!(ack_token(br#"{"token":"next"}"#).as_deref(), Some("next"));
        assert_eq!(ack_token(br#"{"token":null}"#), None);
        assert_eq!(ack_token(b""), None);
    }

    #[test]
    fn message_query() {
        assert_eq!(MessageQuery::latest(50).to_query(), "limit=50");
        assert_eq!(MessageQuery::before(Snowflake(5), 200).to_query(), "limit=100&before=5");
    }

    #[test]
    fn login_shapes() {
        let t: RawLogin = serde_json::from_str(r#"{"user_id":"1","token":"abc","user_settings":{}}"#).unwrap();
        assert!(matches!(parse_login(t).unwrap(), LoginResponse::Token { token, .. } if token == "abc"));
        let m: RawLogin = serde_json::from_str(
            r#"{"user_id":"1","mfa":true,"sms":false,"ticket":"tkt","backup":true,"totp":true,"webauthn":null}"#,
        )
        .unwrap();
        match parse_login(m).unwrap() {
            LoginResponse::MfaRequired { ticket, totp, webauthn, .. } => {
                assert_eq!(ticket, "tkt");
                assert!(totp);
                assert!(!webauthn);
            }
            _ => panic!(),
        }
    }

    #[test]
    fn nonce_and_reply_serialization() {
        let mut m = CreateMessage::text("hi").reply_to(Snowflake(1), Snowflake(2), false);
        fill_nonce(&mut m);
        let v = serde_json::to_value(&m).unwrap();
        assert_eq!(v["content"], "hi");
        assert_eq!(v["message_reference"]["message_id"], "2");
        assert_eq!(v["allowed_mentions"]["replied_user"], false);
        assert!(v["nonce"].as_str().unwrap().parse::<u64>().is_ok());
        assert_eq!(v["tts"], false);
        assert!(v["message_reference"].get("fail_if_not_exists").is_none());
    }

    #[test]
    fn text_message_matches_client_body() {
        let mut m = CreateMessage::text("hello there");
        m.nonce = Some("1445000000000000000".into());
        let raw = String::from_utf8(serde_json::to_vec(&m).unwrap()).unwrap();
        assert_eq!(raw, r#"{"mobile_network_type":"unknown","content":"hello there","nonce":"1445000000000000000","tts":false,"flags":0}"#);
    }

    #[test]
    fn reply_body_matches_client_order() {
        let mut m = CreateMessage::text("ok").reply_to(Snowflake(1), Snowflake(2), false);
        m.nonce = Some("3".into());
        let raw = String::from_utf8(serde_json::to_vec(&m).unwrap()).unwrap();
        assert_eq!(
            raw,
            r#"{"mobile_network_type":"unknown","content":"ok","nonce":"3","tts":false,"message_reference":{"channel_id":"1","message_id":"2"},"allowed_mentions":{"parse":["users","roles","everyone"],"replied_user":false},"flags":0}"#
        );
    }

    #[test]
    fn frequent_writes_match_the_client_routes() {
        let uni = ReactionEmoji { id: None, name: Some("👍".into()), animated: false };
        let custom = ReactionEmoji { id: Some(Snowflake(9)), name: Some("cat".into()), animated: false };
        assert_eq!(add_reaction_path(Snowflake(1), Snowflake(2), &uni), "/channels/1/messages/2/reactions/%F0%9F%91%8D/@me?location=Message&type=0");
        assert_eq!(add_reaction_path(Snowflake(1), Snowflake(2), &custom), "/channels/1/messages/2/reactions/cat:9/@me?location=Message&type=0");
        assert_eq!(remove_reaction_path(Snowflake(1), Snowflake(2), &uni, "@me"), "/channels/1/messages/2/reactions/%F0%9F%91%8D/0/@me?location=Message&burst=false");
        assert_eq!(remove_reaction_path(Snowflake(1), Snowflake(2), &custom, "3"), "/channels/1/messages/2/reactions/cat:9/0/3?location=Message&burst=false");
    }

    #[test]
    fn guild_reply_reference_matches_get_send_message_options_for_reply() {
        let mut m = CreateMessage::text("ok").reply_to(Snowflake(1), Snowflake(2), true).in_guild(Some(Snowflake(9)));
        m.nonce = Some("3".into());
        let raw = String::from_utf8(serde_json::to_vec(&m).unwrap()).unwrap();
        assert_eq!(
            raw,
            r#"{"mobile_network_type":"unknown","content":"ok","nonce":"3","tts":false,"message_reference":{"guild_id":"9","channel_id":"1","message_id":"2"},"flags":0}"#
        );
    }

    #[test]
    fn client_never_sends_enforce_nonce() {
        let mut m = CreateMessage::text("x");
        fill_nonce(&mut m);
        let v = serde_json::to_value(&m).unwrap();
        assert!(v.get("enforce_nonce").is_none());
        let n: u64 = v["nonce"].as_str().unwrap().parse().unwrap();
        let ms = (n >> 22) + 1_420_070_400_000;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        assert!(now.abs_diff(ms) < 5_000);
        assert!((n & ((1 << 22) - 1)) <= 4095);
    }

    #[test]
    fn message_context_follows_location_and_omits_it_from_body() {
        let m = CreateMessage::text("hi");
        assert_eq!(message_context(&m), [("x-context-properties", "eyJsb2NhdGlvbiI6ImNoYXRfaW5wdXQifQ==".to_owned())]);
        let mut vm = CreateMessage::text("");
        vm.flags = Some(1 << 13);
        assert_eq!(message_context(&vm), [("x-context-properties", "eyJsb2NhdGlvbiI6InZvaWNlX21lc3NhZ2UifQ==".to_owned())]);
        let fwd = CreateMessage::text("note").with_location("forwarding");
        assert_eq!(message_context(&fwd), [("x-context-properties", "eyJsb2NhdGlvbiI6ImZvcndhcmRpbmcifQ==".to_owned())]);
        let v = serde_json::to_value(&fwd).unwrap();
        assert!(v.get("location").is_none());
    }
}
