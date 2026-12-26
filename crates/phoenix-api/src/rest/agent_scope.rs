use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use reqwest::Method;
use serde_json::Value;

use crate::error::Error;

pub const CHANNELS_ENV: &str = "PHX_TEST_SALONS";
const MAX_BYTES: u64 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TestChannels {
    pub text: u64,
    pub general: u64,
    pub voice: u64,
    pub voice2: Option<u64>,
    pub activity: Option<u64>,
}

#[derive(Debug, thiserror::Error)]
pub enum ChannelsError {
    #[error("test channel configuration missing at {}", .0.display())]
    Missing(PathBuf),
    #[error("test channel configuration path unavailable")]
    NoPath,
    #[error("cannot read test channel configuration: {0}")]
    Read(#[from] io::Error),
    #[error("test channel configuration exceeds 4 KiB")]
    TooLarge,
    #[error("line {line}, key {key}: {reason}")]
    Invalid { line: usize, key: String, reason: &'static str },
}

pub fn parse(input: &str) -> Result<TestChannels, ChannelsError> {
    const KEYS: [&str; 5] = ["TEXTE", "GENERAL", "VOCAL", "VOCAL2", "ACTIVITE"];
    let mut ids = [None; 5];
    for (index, line) in input.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let invalid = |key: &str, reason| ChannelsError::Invalid { line: index + 1, key: key.to_owned(), reason };
        let Some((key, value)) = line.split_once('=') else {
            let key = line.split_whitespace().next().filter(|k| KEYS.contains(k)).unwrap_or("<unknown>");
            return Err(invalid(key, "missing '='"));
        };
        let key = key.trim();
        let Some(slot) = KEYS.iter().position(|k| *k == key) else {
            let label = if key.starts_with(|c: char| c.is_ascii_alphabetic()) && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                key
            } else {
                "<unknown>"
            };
            return Err(invalid(label, "unknown key"));
        };
        if ids[slot].is_some() {
            return Err(invalid(key, "duplicate key"));
        }
        let value = id(value.trim()).filter(|v| *v != 0).ok_or_else(|| invalid(key, "expected a nonzero channel ID"))?;
        if ids.contains(&Some(value)) {
            return Err(invalid(key, "channel ID already assigned"));
        }
        ids[slot] = Some(value);
    }
    let required = |slot: usize| ids[slot].ok_or_else(|| ChannelsError::Invalid {
        line: input.lines().count() + 1,
        key: KEYS[slot].to_owned(),
        reason: "missing key",
    });
    Ok(TestChannels { text: required(0)?, general: required(1)?, voice: required(2)?, voice2: ids[3], activity: ids[4] })
}

pub fn load(path: &Path) -> Result<TestChannels, ChannelsError> {
    let file = File::open(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => ChannelsError::Missing(path.to_owned()),
        _ => ChannelsError::Read(e),
    })?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(ChannelsError::TooLarge);
    }
    parse(std::str::from_utf8(&bytes).map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?)
}

fn channels_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(CHANNELS_ENV).map(PathBuf::from).filter(|p| p.is_absolute()) {
        return Some(path);
    }
    if crate::paths::is_sandboxed() {
        return None;
    }
    std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute()).map(|home| home.join(".config/phoenix-test/salons"))
}

pub(crate) const FIXTURE: TestChannels = TestChannels { text: 9000000000000000001, general: 9000000000000000002, voice: 9000000000000000003, voice2: Some(9000000000000000004), activity: None };
static CHANNELS: OnceLock<Option<TestChannels>> = OnceLock::new();

pub fn channels() -> Option<TestChannels> {
    *CHANNELS.get_or_init(|| {
        if cfg!(test) {
            return Some(FIXTURE);
        }
        match channels_path().ok_or(ChannelsError::NoPath).and_then(|path| load(&path)) {
            Ok(channels) => Some(channels),
            Err(error) => {
                tracing::warn!(%error, "test channel writes disabled");
                None
            }
        }
    })
}

#[doc(hidden)]
pub fn install(channels: TestChannels) -> bool {
    CHANNELS.set(Some(channels)).is_ok()
}

pub fn is_sandbox(id: u64) -> bool {
    channels().is_some_and(|c| id == c.text)
}

pub fn is_test_voice(id: u64) -> bool {
    channels().is_some_and(|c| id == c.voice)
}

const CHANNEL_FIELDS: &[&str] = &["rate_limit_per_user", "topic"];
const THREAD_FIELDS: &[&str] = &["archived", "locked", "rate_limit_per_user"];

static THREADS: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static SCHEDULED: Mutex<Vec<u64>> = Mutex::new(Vec::new());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    Sandbox,
    Thread,
    General,
    Voice,
}

fn scope(channels: Option<&TestChannels>, id: u64) -> Option<Scope> {
    let c = channels?;
    if id == c.text {
        Some(Scope::Sandbox)
    } else if id == c.general {
        (!super::guard::automation_session()).then_some(Scope::General)
    } else if id == c.voice {
        Some(Scope::Voice)
    } else {
        THREADS.lock().is_ok_and(|t| t.contains(&id)).then_some(Scope::Thread)
    }
}

fn remember(set: &Mutex<Vec<u64>>, id: u64) {
    if let Ok(mut t) = set.lock()
        && !t.contains(&id)
    {
        t.push(id);
    }
}

fn known(set: &Mutex<Vec<u64>>, s: &str) -> bool {
    id(s).is_some_and(|id| set.lock().is_ok_and(|t| t.contains(&id)))
}

pub fn scoped(agent: bool, base: &str) -> bool {
    let rest = base.strip_prefix("http://").unwrap_or(base);
    agent && !(rest.starts_with("127.0.0.1:") || rest.starts_with("localhost:") || rest.starts_with("[::1]:"))
}

fn id(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn body_channel(body: Option<&Value>) -> Option<u64> {
    match body?.get("channel_id")? {
        Value::String(s) => id(s),
        Value::Number(n) => n.as_u64(),
        _ => None,
    }
}

fn fields_within(body: Option<&Value>, allowed: &[&str]) -> bool {
    body.and_then(Value::as_object).is_some_and(|o| !o.is_empty() && o.keys().all(|k| allowed.contains(&k.as_str())))
}

fn sandboxed(s: Scope) -> bool {
    matches!(s, Scope::Sandbox | Scope::Thread)
}

fn channel(method: &Method, s: Scope, rest: &[&str], body: Option<&Value>) -> bool {
    let m = |x: &[Method]| x.contains(method);
    match rest {
        [] => match s {
            Scope::Sandbox => m(&[Method::PATCH]) && fields_within(body, CHANNEL_FIELDS),
            Scope::Thread => m(&[Method::PATCH]) && fields_within(body, THREAD_FIELDS),
            Scope::General | Scope::Voice => false,
        },
        ["messages"] => m(&[Method::POST]) && s != Scope::Voice,
        ["typing"] | ["attachments"] => m(&[Method::POST]) && s != Scope::Voice,
        ["messages", msg] => m(&[Method::PATCH, Method::DELETE]) && sandboxed(s) && id(msg).is_some(),
        ["messages", msg, "reactions", _, ..] => m(&[Method::PUT, Method::DELETE]) && sandboxed(s) && id(msg).is_some(),
        ["pins", msg] | ["messages", "pins", msg] => m(&[Method::PUT, Method::DELETE]) && sandboxed(s) && id(msg).is_some(),
        ["messages", msg, "threads"] => m(&[Method::POST]) && s == Scope::Sandbox && id(msg).is_some(),
        ["threads"] => m(&[Method::POST]) && s == Scope::Sandbox,
        ["polls", msg, "answers", "@me"] => m(&[Method::PUT]) && sandboxed(s) && id(msg).is_some(),
        ["polls", msg, "expire"] => m(&[Method::POST]) && sandboxed(s) && id(msg).is_some(),
        ["thread-members", "@me"] => m(&[Method::POST, Method::PUT, Method::DELETE]) && s == Scope::Thread,
        ["thread-members", "@me", "settings"] => m(&[Method::PATCH]) && s == Scope::Thread,
        ["send-soundboard-sound"] => m(&[Method::POST]) && s == Scope::Voice,
        _ => false,
    }
}

fn keys_within(body: Option<&Value>, allowed: &[&str]) -> bool {
    body.is_none_or(|b| b.as_object().is_some_and(|o| o.keys().all(|k| allowed.contains(&k.as_str()))))
}

fn voice_location(location: &str, voice: u64) -> bool {
    matches!(location.split('-').collect::<Vec<_>>().as_slice(), ["gc", g, c] if id(g).is_some() && id(c) == Some(voice))
}

fn voice_instance(instance: &str, voice: u64) -> bool {
    instance.strip_prefix("i-").and_then(|r| r.split_once('-')).is_some_and(|(launch, location)| id(launch).is_some() && voice_location(location, voice))
}

fn activity(test: &TestChannels, seg: &[&str], body: Option<&Value>) -> bool {
    let Some(app) = test.activity else { return false };
    let ours = |s: &str| id(s) == Some(app);
    match seg {
        ["activities", c, a] => id(c) == Some(test.voice) && ours(a) && keys_within(body, &["session_id", "guild_id"]),
        ["activities", "applications", a, "activity-instances", instance, "join"] => ours(a) && voice_instance(instance, test.voice) && keys_within(body, &["session_id"]),
        ["applications", a, "activities", location, "instances", instance, "leave"] => {
            ours(a) && voice_location(location, test.voice) && voice_instance(instance, test.voice) && keys_within(body, &["session_id"])
        }
        ["applications", a, "proxy-tickets"] => ours(a) && keys_within(body, &[]),
        _ => false,
    }
}

const CONSENT_KEYS: &[&str] = &["client_id", "response_type", "scope", "state", "prompt", "code_challenge", "code_challenge_method"];

fn consent(test: &TestChannels, query: &str, body: Option<&Value>) -> bool {
    let Some(app) = test.activity else { return false };
    let Some(body) = body else { return false };
    let mut seen = Vec::new();
    let mut ours = false;
    for pair in query.split('&') {
        let Some((key, value)) = pair.split_once('=') else { return false };
        if !CONSENT_KEYS.contains(&key) || seen.contains(&key) || value.contains('#') {
            return false;
        }
        seen.push(key);
        ours |= key == "client_id" && id(value) == Some(app);
    }
    ours && keys_within(Some(body), &["permissions", "authorize", "integration_type", "location_context"]) && body.get("permissions").and_then(Value::as_str) == Some("0")
}

pub fn allows(method: &Method, path: &str, body: Option<&Value>) -> bool {
    allows_in(channels().as_ref(), method, path, body)
}

fn allows_in(channels: Option<&TestChannels>, method: &Method, path: &str, body: Option<&Value>) -> bool {
    if *method == Method::GET {
        return true;
    }
    let query = path.split_once('?').map_or("", |(_, q)| q);
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let seg: Vec<&str> = path.strip_prefix('/').unwrap_or(path).split('/').collect();
    if seg.iter().any(|s| s.is_empty() || *s == "." || *s == "..") {
        return false;
    }
    let post = *method == Method::POST;
    match seg.as_slice() {
        ["guilds", g, "members-search"] => return post && id(g).is_some(),
        ["users", "@me", "messages", "search", "tabs"] => return post,
        _ => {}
    }
    let Some(test) = channels else { return false };
    match seg.as_slice() {
        ["channels", c, rest @ ..] => id(c).and_then(|id| scope(channels, id)).is_some_and(|s| channel(method, s, rest, body)),
        ["interactions"] => post && body_channel(body).and_then(|id| scope(channels, id)).is_some_and(sandboxed),
        ["users", "@me", "scheduled-messages"] => post && body_channel(body) == Some(test.text),
        ["users", "@me", "scheduled-messages", m] => (*method == Method::PATCH || *method == Method::DELETE) && known(&SCHEDULED, m),
        ["users", "@me", "scheduled-messages", m, "send"] => post && known(&SCHEDULED, m),
        ["streams", key, "preview"] => post && key.split(':').any(|p| id(p) == Some(test.voice)),
        ["guilds", g, "members", "supplemental"] => post && id(g).is_some(),
        ["activities" | "applications", ..] => post && activity(test, &seg, body),
        ["oauth2", "authorize"] => post && consent(test, query, body),
        _ => false,
    }
}

pub fn refusal(method: &Method, path: &str, body: Option<&Value>) -> Option<Error> {
    (!allows(method, path, body)).then(|| super::guard::blocked(method, format!("{path} (outside the agent test channels)")))
}

pub fn observe(method: &Method, path: &str, reply: &[u8]) {
    observe_in(channels().as_ref(), method, path, reply);
}

fn observe_in(channels: Option<&TestChannels>, method: &Method, path: &str, reply: &[u8]) {
    let Some(c) = channels else { return };
    if *method != Method::POST {
        return;
    }
    let path = path.split('?').next().unwrap_or_default();
    let seg: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let thread = matches!(seg.as_slice(), ["channels", parent, "threads"] | ["channels", parent, "messages", _, "threads"] if id(parent) == Some(c.text));
    let scheduled = matches!(seg.as_slice(), ["users", "@me", "scheduled-messages"]);
    if !thread && !scheduled {
        return;
    }
    let Ok(v) = serde_json::from_slice::<Value>(reply) else { return };
    let field = |k: &str| v.get(k).and_then(Value::as_str).and_then(id);
    let Some(new) = field("id") else { return };
    if thread && field("parent_id") == Some(c.text) {
        remember(&THREADS, new);
    }
    if scheduled && field("channel_id") == Some(c.text) {
        remember(&SCHEDULED, new);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ok(m: Method, p: &str) -> bool {
        allows(&m, p, None)
    }

    fn obj(pairs: &[(&str, Value)]) -> Value {
        Value::Object(pairs.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect())
    }

    #[test]
    fn consent_is_only_allowed_for_the_test_activity() {
        let test = TestChannels { activity: Some(42), ..FIXTURE };
        let body = json!({ "permissions": "0", "authorize": true, "integration_type": 0, "location_context": {} });
        let post = |channels: &TestChannels, path: &str, body: &Value| allows_in(Some(channels), &Method::POST, path, Some(body));
        let path = "/oauth2/authorize?client_id=42&response_type=code&scope=identify&state=";
        assert!(post(&test, path, &body));
        let installed = json!({ "permissions": "0", "authorize": true, "integration_type": 1, "location_context": {} });
        assert!(post(&test, "/oauth2/authorize?client_id=42&response_type=code&scope=identify%20applications.commands&state=", &installed));
        assert!(!post(&FIXTURE, path, &body));
        assert!(!allows_in(None, &Method::POST, path, Some(&body)));
        for refused in [
            "/oauth2/authorize",
            "/oauth2/authorize?client_id=43&scope=identify",
            "/oauth2/authorize?client_id=42&client_id=43",
            "/oauth2/authorize?client_id=43&client_id=42",
            "/oauth2/authorize?client_id=42&client%5Fid=43",
            "/oauth2/authorize?client_id=42&guild_id=5",
            "/oauth2/authorize/x?client_id=42",
        ] {
            assert!(!post(&test, refused, &body), "{refused}");
        }
        assert!(!post(&test, path, &json!({ "permissions": "8", "authorize": true })));
        assert!(!post(&test, path, &json!({ "permissions": "0", "guild_id": "5" })));
        assert!(!allows_in(Some(&test), &Method::DELETE, path, Some(&body)));
    }

    #[test]
    fn roxas_ids_are_refused() {
        assert!(!ok(Method::POST, "/channels/1576039645127385188/messages"));
        assert!(!ok(Method::POST, "/channels/1403447573389381652/messages"));
        assert!(!ok(Method::POST, "/channels/1574900893613039696/send-soundboard-sound"));
        assert!(!allows(&Method::POST, "/users/@me/scheduled-messages", Some(&json!({ "channel_id": "1576039645127385188" }))));
        assert!(!allows(&Method::POST, "/users/@me/scheduled-messages", Some(&json!({ "channel_id": "1574900893613039696" }))));
    }

    #[test]
    fn scheduled_events_cannot_be_edited_or_cancelled() {
        let body = obj(&[("name", Value::String("n".into())), ("channel_id", Value::String(FIXTURE.voice.to_string()))]);
        assert!(!allows(&Method::PATCH, "/guilds/1/scheduled-events/5", Some(&body)));
        assert!(!allows(&Method::DELETE, "/guilds/1/scheduled-events/5", None));
    }

    #[test]
    fn fixture_channels_are_allowed() {
        let TestChannels { text, general, voice, voice2, .. } = FIXTURE;
        let voice2 = voice2.unwrap();
        let input = format!(" VOCAL = {voice}\r\n\r\n GENERAL={general} \r\n VOCAL2 = {voice2}\r\n TEXTE = {text}\r\n");
        let c = parse(&input).unwrap();
        assert_eq!(channels(), Some(c));
        for (id, route) in [(text, "messages"), (general, "messages"), (voice, "send-soundboard-sound")] {
            assert!(allows_in(Some(&c), &Method::POST, &format!("/channels/{id}/{route}"), None));
        }
        assert!(is_sandbox(text));
        assert!(is_test_voice(voice));
    }

    #[test]
    fn without_config_every_write_is_refused() {
        let text = FIXTURE.text;
        let thread_path = format!("/channels/{text}/threads");
        let scheduled_path = "/users/@me/scheduled-messages";
        let thread_reply = |id: &str| json!({ "id": id, "parent_id": text.to_string() }).to_string();
        let scheduled_reply = |id: &str| json!({ "id": id, "channel_id": text.to_string() }).to_string();
        observe_in(None, &Method::POST, &thread_path, thread_reply("701").as_bytes());
        observe_in(None, &Method::POST, scheduled_path, scheduled_reply("702").as_bytes());
        assert!(!ok(Method::POST, "/channels/701/messages"));
        assert!(!ok(Method::DELETE, "/users/@me/scheduled-messages/702"));

        observe_in(Some(&FIXTURE), &Method::POST, &thread_path, thread_reply("703").as_bytes());
        observe_in(Some(&FIXTURE), &Method::POST, scheduled_path, scheduled_reply("704").as_bytes());
        assert!(ok(Method::POST, "/channels/703/messages"));
        assert!(ok(Method::DELETE, "/users/@me/scheduled-messages/704"));
        assert!(!allows_in(None, &Method::PATCH, &format!("/channels/{text}"), Some(&json!({ "topic": "fixture" }))));
        let body = json!({ "channel_id": text });
        for (method, path) in [
            (Method::POST, format!("/channels/{text}/messages")),
            (Method::POST, format!("/channels/{}/messages", FIXTURE.general)),
            (Method::POST, format!("/channels/{}/send-soundboard-sound", FIXTURE.voice)),
            (Method::POST, format!("/channels/{text}/typing")),
            (Method::POST, format!("/channels/{text}/attachments")),
            (Method::PATCH, format!("/channels/{text}/messages/42")),
            (Method::DELETE, format!("/channels/{text}/messages/42")),
            (Method::PUT, format!("/channels/{text}/messages/42/reactions/x/@me")),
            (Method::PUT, format!("/channels/{text}/pins/42")),
            (Method::DELETE, format!("/channels/{text}/messages/pins/42")),
            (Method::POST, format!("/channels/{text}/messages/42/threads")),
            (Method::PUT, format!("/channels/{text}/polls/42/answers/@me")),
            (Method::POST, format!("/channels/{text}/polls/42/expire")),
            (Method::POST, thread_path),
            (Method::POST, "/channels/703/messages".into()),
            (Method::POST, "/channels/703/thread-members/@me".into()),
            (Method::PATCH, "/channels/703/thread-members/@me/settings".into()),
            (Method::POST, "/interactions".into()),
            (Method::POST, scheduled_path.into()),
            (Method::PATCH, format!("{scheduled_path}/704")),
            (Method::DELETE, format!("{scheduled_path}/704")),
            (Method::POST, format!("{scheduled_path}/704/send")),
            (Method::POST, format!("/streams/guild:1:{}:3/preview", FIXTURE.voice)),
        ] {
            assert!(allows_in(Some(&FIXTURE), &method, &path, Some(&body)), "{method} {path}");
            assert!(!allows_in(None, &method, &path, Some(&body)), "{method} {path}");
        }
        assert!(allows_in(None, &Method::GET, "/channels/703/messages", None));
        assert!(allows_in(None, &Method::POST, "/guilds/1/members-search", None));
        assert!(allows_in(None, &Method::POST, "/users/@me/messages/search/tabs", None));
    }

    #[test]
    fn invalid_lines_are_refused() {
        for (input, line, key) in [
            ("TEXTE=mfa.fixture-secret\nGENERAL=2\nVOCAL=3", 1, "TEXTE"),
            ("TEXTE=1\nGENERAL=0\nVOCAL=3", 2, "GENERAL"),
            ("TEXTE=1\nGENERAL=1\nVOCAL=3", 2, "GENERAL"),
            ("TEXTE=1\nGENERAL=2\nVOCAL=3\nVOCAL=4", 4, "VOCAL"),
            ("TEXTE=1\nGENERAL=2\nVOCAL=3\nAUTRE=mfa.fixture-secret", 4, "AUTRE"),
            ("TEXTE=1\nGENERAL=2\nVOCAL=3\nTEXTE mfa.fixture-secret", 4, "TEXTE"),
            ("TEXTE=1\nGENERAL=2", 3, "VOCAL"),
            ("mfa.fixture-secret", 1, "<unknown>"),
            ("TEXTE=1\nGENERAL=2\nVOCAL=3\nVOCAL2=0", 4, "VOCAL2"),
            ("TEXTE=1\nGENERAL=2\nVOCAL=3\nVOCAL2=mfa.fixture-secret", 4, "VOCAL2"),
            ("TEXTE=1\nGENERAL=2\nVOCAL=3\nVOCAL2=4\nVOCAL2=5", 5, "VOCAL2"),
            ("TEXTE=1\nGENERAL=2\nVOCAL=3\nVOCAL2=1", 4, "VOCAL2"),
            ("TEXTE=1\nGENERAL=2\nVOCAL=3\nVOCAL2=2", 4, "VOCAL2"),
            ("TEXTE=1\nGENERAL=2\nVOCAL=3\nVOCAL2=3", 4, "VOCAL2"),
            ("TEXTE=1\nGENERAL=2\nVOCAL2=4", 4, "VOCAL"),
        ] {
            let result = parse(input);
            let message = result.as_ref().unwrap_err().to_string();
            assert!(message.contains(&format!("line {line}, key {key}")));
            assert!(!message.contains("mfa.fixture-secret"));
            assert!(!allows_in(result.ok().as_ref(), &Method::POST, "/channels/1/messages", None));
        }
    }

    #[test]
    fn second_voice_channel_is_optional() {
        let two = parse("TEXTE=1\nGENERAL=2\nVOCAL=3\nVOCAL2=4").unwrap();
        assert_eq!(two, TestChannels { text: 1, general: 2, voice: 3, voice2: Some(4), activity: None });
        let one = parse("TEXTE=1\nGENERAL=2\nVOCAL=3").unwrap();
        assert_eq!(one.voice2, None);
        assert!(!allows_in(Some(&one), &Method::POST, "/channels/4/messages", None));
        assert!(!allows_in(Some(&one), &Method::POST, "/channels/4/send-soundboard-sound", None));
    }

    #[test]
    fn second_voice_channel_takes_no_rest_write() {
        let id = FIXTURE.voice2.unwrap();
        let c = format!("/channels/{id}");
        let body = json!({ "channel_id": id.to_string(), "topic": "t" });
        for (method, path) in [
            (Method::POST, format!("{c}/messages")),
            (Method::POST, format!("{c}/typing")),
            (Method::POST, format!("{c}/attachments")),
            (Method::POST, format!("{c}/send-soundboard-sound")),
            (Method::PATCH, c.clone()),
            (Method::DELETE, c.clone()),
            (Method::PATCH, format!("{c}/messages/42")),
            (Method::DELETE, format!("{c}/messages/42")),
            (Method::PUT, format!("{c}/voice-status")),
            (Method::POST, format!("/streams/guild:1:{id}:3/preview")),
            (Method::POST, "/interactions".into()),
            (Method::POST, "/users/@me/scheduled-messages".into()),
        ] {
            assert!(!allows(&method, &path, Some(&body)), "{method} {path}");
        }
        assert!(!is_test_voice(id));
        assert!(!is_sandbox(id));
    }

    #[test]
    fn activity_writes_are_limited_to_the_test_voice_and_application() {
        let c = parse("TEXTE=1\nGENERAL=2\nVOCAL=3\nVOCAL2=4\nACTIVITE=42").unwrap();
        assert_eq!(c.activity, Some(42));
        let session = json!({ "session_id": "s" });
        let launch = json!({ "session_id": "s", "guild_id": "5" });
        let allowed = [
            ("/activities/3/42", Some(&launch)),
            ("/activities/applications/42/activity-instances/i-7-gc-5-3/join", Some(&session)),
            ("/applications/42/activities/gc-5-3/instances/i-7-gc-5-3/leave", Some(&session)),
            ("/applications/42/proxy-tickets", None),
        ];
        for (path, body) in allowed {
            assert!(allows_in(Some(&c), &Method::POST, path, body), "{path}");
            assert!(!allows_in(None, &Method::POST, path, body), "{path}");
            assert!(!allows_in(Some(&TestChannels { activity: None, ..c }), &Method::POST, path, body), "{path}");
            assert!(!allows_in(Some(&TestChannels { activity: Some(43), ..c }), &Method::POST, path, body), "{path}");
            assert!(!allows_in(Some(&c), &Method::POST, path, Some(&json!({ "session_id": "s", "other": 1 }))), "{path}");
            for method in [Method::PUT, Method::PATCH, Method::DELETE] {
                assert!(!allows_in(Some(&c), &method, path, body), "{method} {path}");
            }
        }
        for path in [
            "/activities/1/42",
            "/activities/2/42",
            "/activities/4/42",
            "/activities/9/42",
            "/activities/3/43",
            "/activities/3",
            "/activities/3/42/",
            "/activities/3/42/extra",
            "/activities/applications/43/activity-instances/i-7-gc-5-3/join",
            "/activities/applications/42/activity-instances/i-7-gc-5-4/join",
            "/activities/applications/42/activity-instances/i-7-gc-5-33/join",
            "/activities/applications/42/activity-instances/i-7-pc-3/join",
            "/activities/applications/42/activity-instances/gc-5-3/join",
            "/activities/applications/42/activity-instances/7/join",
            "/applications/42/activities/gc-5-4/instances/i-7-gc-5-3/leave",
            "/applications/42/activities/gc-5-3/instances/i-7-gc-5-4/leave",
            "/applications/43/activities/gc-5-3/instances/i-7-gc-5-3/leave",
            "/applications/43/proxy-tickets",
            "/applications/42/commands",
            "/applications/42",
        ] {
            assert!(!allows_in(Some(&c), &Method::POST, path, None), "{path}");
        }
        assert!(!allows(&Method::POST, "/activities/9000000000000000003/42", None));
        assert!(parse("TEXTE=1\nGENERAL=2\nVOCAL=3\nACTIVITE=0").is_err());
        assert!(parse("TEXTE=1\nGENERAL=2\nVOCAL=3\nACTIVITE=4\nACTIVITE=5").is_err());
    }

    #[test]
    fn missing_file_is_refused() {
        let path = crate::paths::sandbox_root().unwrap().join("salons");
        let result = load(&path);
        assert!(matches!(&result, Err(ChannelsError::Missing(p)) if p == &path));
        assert!(!allows_in(result.ok().as_ref(), &Method::POST, &format!("/channels/{}/messages", FIXTURE.text), None));
    }

    #[test]
    fn file_size_limit_includes_blank_lines() {
        let root = crate::paths::sandbox_root().unwrap();
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("salons");
        let mut input = b"TEXTE=1\nGENERAL=2\nVOCAL=3\n".to_vec();
        input.resize(MAX_BYTES as usize, b'\n');
        std::fs::write(&path, &input).unwrap();
        assert_eq!(load(&path).unwrap(), TestChannels { text: 1, general: 2, voice: 3, voice2: None, activity: None });
        input.push(b'\n');
        std::fs::write(&path, input).unwrap();
        assert!(matches!(load(&path), Err(ChannelsError::TooLarge)));
    }

    #[test]
    fn favorite_expression_writes_are_refused_to_agents() {
        assert!(!ok(Method::PATCH, "/users/@me/settings-proto/2"));
        assert!(!ok(Method::PATCH, "/users/@me/settings-proto/1"));
        assert!(ok(Method::GET, "/users/@me/settings-proto/2"));
    }

    #[test]
    fn deleting_or_editing_the_sandbox_channel_itself_is_refused() {
        let s = format!("/channels/{}", FIXTURE.text);
        assert!(!ok(Method::DELETE, &s));
        assert!(!ok(Method::DELETE, &format!("{s}/")));
        assert!(!ok(Method::DELETE, &format!("{s}?reason=x")));
        assert!(!ok(Method::PUT, &s));
        assert!(!ok(Method::POST, &s));
        assert!(!allows(&Method::PATCH, &s, None));
        assert!(!allows(&Method::PATCH, &s, Some(&json!({}))));
        for field in ["name", "nsfw", "position", "parent_id", "permission_overwrites", "type", "default_auto_archive_duration"] {
            assert!(!allows(&Method::PATCH, &s, Some(&obj(&[(field, json!("x"))]))), "{field}");
            assert!(!allows(&Method::PATCH, &s, Some(&obj(&[("topic", json!("t")), (field, json!("x"))]))), "{field}");
        }
        assert!(refusal(&Method::DELETE, &s, None).is_some_and(|e| e.is_write_blocked()));
        for c in [FIXTURE.general, FIXTURE.voice] {
            assert!(!ok(Method::DELETE, &format!("/channels/{c}")));
            assert!(!allows(&Method::PATCH, &format!("/channels/{c}"), Some(&json!({ "topic": "t" }))));
        }
    }

    #[test]
    fn the_channel_builders_cannot_reach_the_sandbox_itself() {
        use super::super::guild_manage::{AdminCall, ChannelEdit, build};
        use crate::models::Snowflake;
        let del = build(&AdminCall::DeleteChannel { channel: Snowflake(FIXTURE.text) });
        assert!(!allows(&del.method, &del.path, del.body.as_ref()));
        let rename = build(&AdminCall::EditChannel { channel: Snowflake(FIXTURE.text), edit: ChannelEdit { name: Some("x".into()), ..Default::default() } });
        assert!(!allows(&rename.method, &rename.path, rename.body.as_ref()));
        let slow = build(&AdminCall::EditChannel { channel: Snowflake(FIXTURE.text), edit: ChannelEdit { slowmode: Some(5), ..Default::default() } });
        assert!(allows(&slow.method, &slow.path, slow.body.as_ref()));
        let topic = build(&AdminCall::EditChannel { channel: Snowflake(FIXTURE.text), edit: ChannelEdit { topic: Some("t".into()), ..Default::default() } });
        assert!(allows(&topic.method, &topic.path, topic.body.as_ref()));
    }

    #[test]
    fn slowmode_and_topic_are_the_only_channel_fields() {
        let s = format!("/channels/{}", FIXTURE.text);
        assert!(allows(&Method::PATCH, &s, Some(&json!({ "rate_limit_per_user": 10 }))));
        assert!(allows(&Method::PATCH, &s, Some(&json!({ "topic": "x", "rate_limit_per_user": 0 }))));
    }

    #[test]
    fn message_subresources_of_the_sandbox_are_allowed() {
        let s = format!("/channels/{}", FIXTURE.text);
        assert!(ok(Method::POST, &format!("{s}/messages")));
        assert!(ok(Method::PATCH, &format!("{s}/messages/42")));
        assert!(ok(Method::DELETE, &format!("{s}/messages/42")));
        assert!(ok(Method::PUT, &format!("{s}/messages/42/reactions/%F0%9F%91%8D/@me?location=Message&type=0")));
        assert!(ok(Method::DELETE, &format!("{s}/messages/42/reactions/%F0%9F%91%8D/0/@me")));
        assert!(ok(Method::PUT, &format!("{s}/pins/42")));
        assert!(ok(Method::DELETE, &format!("{s}/messages/pins/42")));
        assert!(ok(Method::POST, &format!("{s}/messages/42/threads")));
        assert!(ok(Method::POST, &format!("{s}/threads")));
        assert!(ok(Method::POST, &format!("{s}/typing")));
        assert!(ok(Method::POST, &format!("{s}/attachments")));
        assert!(ok(Method::PUT, &format!("{s}/polls/42/answers/@me")));
        assert!(!ok(Method::POST, &format!("{s}/messages/42/ack")));
        assert!(!ok(Method::POST, &format!("{s}/pins/ack")));
        assert!(!ok(Method::POST, "/guilds/1369382919948210248/ack"));
        assert!(!ok(Method::POST, "/read-states/ack-bulk"));
    }

    #[test]
    fn other_sandbox_channel_routes_are_refused() {
        let s = format!("/channels/{}", FIXTURE.text);
        for (m, p) in [
            (Method::POST, "/messages/bulk-delete"),
            (Method::POST, "/messages/42/crosspost"),
            (Method::DELETE, "/messages"),
            (Method::PUT, "/permissions/1369382919948210248"),
            (Method::DELETE, "/permissions/1369382919948210248"),
            (Method::POST, "/webhooks"),
            (Method::POST, "/invites"),
            (Method::POST, "/followers"),
            (Method::PUT, "/recipients/1"),
            (Method::PUT, "/voice-status"),
            (Method::POST, "/call/ring"),
            (Method::DELETE, "/messages/42/../.."),
            (Method::DELETE, "/messages/abc"),
            (Method::POST, "/send-soundboard-sound"),
        ] {
            assert!(!ok(m.clone(), &format!("{s}{p}")), "{m} {p}");
        }
    }

    #[test]
    fn general_only_takes_new_messages() {
        let g = format!("/channels/{}", FIXTURE.general);
        assert!(ok(Method::POST, &format!("{g}/messages")));
        assert!(ok(Method::POST, &format!("{g}/attachments")));
        assert!(!ok(Method::PATCH, &format!("{g}/messages/42")));
        assert!(!ok(Method::DELETE, &format!("{g}/messages/42")));
        assert!(!ok(Method::PUT, &format!("{g}/messages/42/reactions/x/@me")));
        assert!(!ok(Method::PUT, &format!("{g}/pins/42")));
        assert!(!ok(Method::POST, &format!("{g}/threads")));
        assert!(ok(Method::POST, &format!("/channels/{}/send-soundboard-sound", FIXTURE.voice)));
        assert!(!ok(Method::POST, &format!("/channels/{}/messages", FIXTURE.voice)));
    }

    #[test]
    fn guild_role_member_and_account_writes_are_refused() {
        for (m, p) in [
            (Method::PATCH, "/guilds/1369382919948210248"),
            (Method::DELETE, "/guilds/1369382919948210248"),
            (Method::POST, "/guilds/1369382919948210248/delete"),
            (Method::POST, "/guilds/1369382919948210248/channels"),
            (Method::PATCH, "/guilds/1369382919948210248/channels"),
            (Method::POST, "/guilds/1369382919948210248/roles"),
            (Method::PATCH, "/guilds/1369382919948210248/roles/1"),
            (Method::DELETE, "/guilds/1369382919948210248/roles/1"),
            (Method::PATCH, "/guilds/1369382919948210248/members/2"),
            (Method::DELETE, "/guilds/1369382919948210248/members/2"),
            (Method::PUT, "/guilds/1369382919948210248/members/2/roles/3"),
            (Method::PUT, "/guilds/1369382919948210248/bans/2"),
            (Method::POST, "/guilds/1369382919948210248/prune"),
            (Method::PATCH, "/guilds/1369382919948210248/voice-states/2"),
            (Method::PATCH, "/users/@me"),
            (Method::PATCH, "/users/@me/settings-proto/1"),
            (Method::POST, "/users/@me/channels"),
            (Method::DELETE, "/channels/1"),
            (Method::POST, "/channels/1/messages"),
            (Method::DELETE, "/webhooks/1"),
            (Method::POST, "/stage-instances"),
            (Method::POST, "/reporting/message"),
        ] {
            assert!(!ok(m.clone(), p), "{m} {p}");
        }
        assert!(ok(Method::POST, "/guilds/1369382919948210248/members-search"));
        assert!(ok(Method::POST, "/users/@me/messages/search/tabs"));
        assert!(ok(Method::GET, "/guilds/1369382919948210248/audit-logs"));
    }

    #[test]
    fn body_scoped_writes_need_the_sandbox() {
        assert!(allows(&Method::POST, "/interactions", Some(&json!({ "channel_id": FIXTURE.text.to_string() }))));
        assert!(!allows(&Method::POST, "/interactions", Some(&json!({ "channel_id": FIXTURE.general.to_string() }))));
        assert!(!allows(&Method::POST, "/interactions", None));
        assert!(allows(&Method::POST, "/users/@me/scheduled-messages", Some(&json!({ "channel_id": FIXTURE.text }))));
        assert!(!allows(&Method::POST, "/users/@me/scheduled-messages", Some(&json!({ "channel_id": "1" }))));
        assert!(!ok(Method::PATCH, "/users/@me/scheduled-messages/9"));
        let reply = json!({ "id": "1575000000000000009", "channel_id": FIXTURE.text.to_string() });
        observe(&Method::POST, "/users/@me/scheduled-messages", reply.to_string().as_bytes());
        assert!(ok(Method::PATCH, "/users/@me/scheduled-messages/1575000000000000009"));
        assert!(ok(Method::DELETE, "/users/@me/scheduled-messages/1575000000000000009"));
        assert!(ok(Method::POST, "/users/@me/scheduled-messages/1575000000000000009/send"));
        observe(&Method::POST, "/users/@me/scheduled-messages", br#"{"id":"1575000000000000010","channel_id":"1"}"#);
        assert!(!ok(Method::DELETE, "/users/@me/scheduled-messages/1575000000000000010"));
        assert!(ok(Method::POST, &format!("/streams/guild:1369382919948210248:{}:1/preview", FIXTURE.voice)));
        assert!(!ok(Method::POST, "/streams/guild:1:2:3/preview"));
    }

    #[test]
    fn threads_created_in_the_sandbox_get_message_rights_but_cannot_be_deleted() {
        let t = 1575000000000000001u64;
        assert!(!ok(Method::POST, &format!("/channels/{t}/messages")));
        let reply = json!({ "id": "1575000000000000001", "parent_id": FIXTURE.text.to_string() });
        observe(&Method::POST, &format!("/channels/{}/messages/42/threads", FIXTURE.text), reply.to_string().as_bytes());
        assert!(ok(Method::POST, &format!("/channels/{t}/messages")));
        assert!(ok(Method::POST, &format!("/channels/{t}/thread-members/@me")));
        assert!(allows(&Method::PATCH, &format!("/channels/{t}"), Some(&json!({ "archived": true }))));
        assert!(!allows(&Method::PATCH, &format!("/channels/{t}"), Some(&json!({ "name": "x" }))));
        assert!(!ok(Method::DELETE, &format!("/channels/{t}")));
        assert!(!ok(Method::POST, &format!("/channels/{t}/threads")));
        let reply = json!({ "id": "1575000000000000002", "parent_id": FIXTURE.general.to_string() });
        observe(&Method::POST, &format!("/channels/{}/threads", FIXTURE.general), reply.to_string().as_bytes());
        assert!(!ok(Method::POST, "/channels/1575000000000000002/messages"));
        observe(&Method::POST, &format!("/channels/{}/threads", FIXTURE.text), br#"{"id":"1575000000000000003","parent_id":"1369413820958904493"}"#);
        assert!(!ok(Method::POST, "/channels/1575000000000000003/messages"));
    }

    #[test]
    fn only_real_hosts_are_scoped() {
        assert!(scoped(true, "https://discord.com/api/v10"));
        assert!(scoped(true, "https://canary.discord.com/api/v9"));
        assert!(!scoped(false, "https://discord.com/api/v10"));
        assert!(!scoped(true, "http://127.0.0.1:4567"));
        assert!(!scoped(true, "http://localhost:80"));
        assert!(scoped(true, "http://127.0.0.1.evil.example:80"));
    }
}
