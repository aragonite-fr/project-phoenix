use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ::url::Url;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::protocol::{CLOSE, FRAME, HANDSHAKE, Launch, MAX_LINE, Rpc};

pub const MAX_PENDING: usize = 8;
pub const MAX_PARTICIPANTS: usize = 100;
const MAX_NONCE: usize = 128;
const MAX_NAME: usize = 64;
const MAX_TEXT: usize = 2048;
const MAX_SCOPES: usize = 32;
const MAX_ACTIVITY: usize = 16 * 1024;

const PARTICIPANTS_UPDATE: &str = "ACTIVITY_INSTANCE_PARTICIPANTS_UPDATE";
const EVENTS: &[&str] = &[PARTICIPANTS_UPDATE, "ACTIVITY_LAYOUT_MODE_UPDATE"];
const ACTIVITY_FIELDS: &[&str] = &["state", "details", "timestamps", "assets", "party", "secrets", "instance"];

const INVALID_PAYLOAD: u16 = 4000;
const INVALID_COMMAND: u16 = 4002;
const INVALID_EVENT: u16 = 4004;
const INVALID_PERMISSIONS: u16 = 4006;

const CLOSE_CLIENT_ID: u16 = 4000;
const CLOSE_ORIGIN: u16 = 4001;
const CLOSE_VERSION: u16 = 4004;
const CLOSE_ENCODING: u16 = 4005;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Participant {
    pub id: String,
    pub username: String,
    pub global_name: Option<String>,
    pub discriminator: String,
    pub avatar: Option<String>,
    pub flags: u64,
    pub bot: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Application {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub user: Participant,
    pub participants: Vec<Participant>,
    pub app_name: String,
    pub channel_name: Option<String>,
    pub channel_type: u8,
    pub locale: String,
}

#[derive(Clone, PartialEq)]
pub enum Request {
    Authorize {
        scopes: Vec<String>,
        state: Option<String>,
        prompt: Option<String>,
        code_challenge: Option<String>,
        code_challenge_method: Option<String>,
    },
    Authenticate {
        access_token: String,
    },
    SetActivity {
        activity: Option<Value>,
    },
    OpenExternalLink {
        url: String,
    },
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Authorize { scopes, state, prompt, code_challenge, code_challenge_method } => f
                .debug_struct("Authorize")
                .field("scopes", scopes)
                .field("state", state)
                .field("prompt", prompt)
                .field("code_challenge", code_challenge)
                .field("code_challenge_method", code_challenge_method)
                .finish(),
            Self::Authenticate { .. } => f.debug_struct("Authenticate").finish_non_exhaustive(),
            Self::SetActivity { activity } => f.debug_struct("SetActivity").field("activity", activity).finish(),
            Self::OpenExternalLink { url } => f.debug_struct("OpenExternalLink").field("url", url).finish(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Authorized { code: String },
    Authenticated { scopes: Vec<String>, expires: String, application: Application },
    ActivitySet,
    LinkOpened(bool),
    Refused,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Output {
    Send(Rpc),
    Ask { id: u64, request: Request },
    Cancel { ids: Vec<u64> },
    Close,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Waiting,
    Ready,
    Closed,
}

enum Answer {
    Data(Value),
    Ask(Request),
    Fail(u16, &'static str),
}

pub struct Session {
    app_id: u64,
    frame_id: String,
    channel_id: u64,
    guild_id: Option<u64>,
    facts: Facts,
    state: State,
    subscriptions: BTreeSet<&'static str>,
    pending: BTreeMap<u64, (String, Request)>,
    last_id: u64,
}

impl Session {
    pub fn new(launch: &Launch, mut facts: Facts) -> Self {
        facts.participants.truncate(MAX_PARTICIPANTS);
        Self {
            app_id: launch.app_id,
            frame_id: launch.frame_id.clone(),
            channel_id: launch.channel_id,
            guild_id: launch.guild_id,
            facts,
            state: State::Waiting,
            subscriptions: BTreeSet::new(),
            pending: BTreeMap::new(),
            last_id: 0,
        }
    }

    pub fn receive(&mut self, message: &Rpc) -> Vec<Output> {
        if self.state == State::Closed || serde_json::to_string(message).map_or(true, |t| t.len() > MAX_LINE) {
            return Vec::new();
        }
        match message.0 {
            HANDSHAKE => {
                let cancel = self.cancel_pending();
                let answer = Output::Send(self.handshake(&message.1));
                cancel.into_iter().chain([answer]).collect()
            }
            FRAME if self.state == State::Ready => self.frame(&message.1).into_iter().collect(),
            CLOSE => {
                self.state = State::Closed;
                self.subscriptions.clear();
                self.cancel_pending().into_iter().chain([Output::Close]).collect()
            }
            _ => Vec::new(),
        }
    }

    fn cancel_pending(&mut self) -> Option<Output> {
        let ids: Vec<u64> = std::mem::take(&mut self.pending).into_keys().collect();
        (!ids.is_empty()).then_some(Output::Cancel { ids })
    }

    pub fn reply(&mut self, id: u64, reply: Reply) -> Option<Rpc> {
        let (nonce, request) = self.pending.get(&id)?;
        let data = match (request, reply) {
            (request, Reply::Refused) => {
                let refused = failure(command_name(request), nonce, INVALID_PERMISSIONS, "request refused");
                self.pending.remove(&id);
                return Some(refused);
            }
            (Request::Authorize { .. }, Reply::Authorized { code }) => json!({ "code": code }),
            (Request::Authenticate { access_token }, Reply::Authenticated { scopes, expires, application }) => {
                let user = &self.facts.user;
                json!({
                    "access_token": access_token,
                    "user": {
                        "id": user.id,
                        "username": user.username,
                        "discriminator": user.discriminator,
                        "global_name": user.global_name,
                        "avatar": user.avatar,
                        "public_flags": user.flags,
                    },
                    "scopes": scopes,
                    "expires": expires,
                    "application": application,
                })
            }
            (Request::SetActivity { activity }, Reply::ActivitySet) => self.activity_result(activity.as_ref()),
            (Request::OpenExternalLink { .. }, Reply::LinkOpened(opened)) => json!({ "opened": opened }),
            _ => return None,
        };
        let (nonce, request) = self.pending.remove(&id)?;
        Some(response(command_name(&request), &nonce, data))
    }

    pub fn set_participants(&mut self, mut participants: Vec<Participant>) -> Option<Rpc> {
        participants.truncate(MAX_PARTICIPANTS);
        if self.facts.participants == participants {
            return None;
        }
        self.facts.participants = participants;
        self.subscriptions.contains(PARTICIPANTS_UPDATE).then(|| dispatch(PARTICIPANTS_UPDATE, json!({ "participants": self.facts.participants })))
    }

    fn handshake(&mut self, data: &Value) -> Rpc {
        let refusal = if data["v"].as_u64() != Some(1) {
            Some((CLOSE_VERSION, "invalid version"))
        } else if !data["encoding"].is_null() && data["encoding"].as_str() != Some("json") {
            Some((CLOSE_ENCODING, "invalid encoding"))
        } else if data["client_id"].as_str() != Some(self.app_id.to_string().as_str()) {
            Some((CLOSE_CLIENT_ID, "invalid client id"))
        } else if data["frame_id"].as_str() != Some(self.frame_id.as_str()) {
            Some((CLOSE_ORIGIN, "invalid frame id"))
        } else {
            None
        };
        self.subscriptions.clear();
        if let Some((code, message)) = refusal {
            self.state = State::Closed;
            return Rpc(CLOSE, json!({ "code": code, "message": message }));
        }
        self.state = State::Ready;
        dispatch(
            "READY",
            json!({
                "v": 1,
                "config": { "cdn_host": "cdn.discordapp.com", "api_endpoint": "//discord.com/api", "environment": "production" },
            }),
        )
    }

    fn frame(&mut self, data: &Value) -> Option<Output> {
        let cmd = data["cmd"].as_str().filter(|c| c.len() <= MAX_NAME)?;
        let nonce = data["nonce"].as_str().filter(|n| n.len() <= MAX_NONCE)?;
        if self.pending.values().any(|(used, _)| used == nonce) {
            return Some(Output::Send(failure(cmd, nonce, INVALID_PAYLOAD, "nonce already in use")));
        }
        Some(match self.answer(cmd, &data["args"], data["evt"].as_str()) {
            Answer::Data(result) => Output::Send(response(cmd, nonce, result)),
            Answer::Ask(_) if self.pending.len() >= MAX_PENDING => Output::Send(failure(cmd, nonce, INVALID_PAYLOAD, "too many pending requests")),
            Answer::Ask(request) => {
                self.last_id += 1;
                self.pending.insert(self.last_id, (nonce.to_owned(), request.clone()));
                Output::Ask { id: self.last_id, request }
            }
            Answer::Fail(code, message) => Output::Send(failure(cmd, nonce, code, message)),
        })
    }

    fn answer(&mut self, cmd: &str, args: &Value, evt: Option<&str>) -> Answer {
        let invalid = Answer::Fail(INVALID_PAYLOAD, "invalid arguments");
        match cmd {
            "SUBSCRIBE" | "UNSUBSCRIBE" => {
                let Some(&event) = EVENTS.iter().find(|&&e| Some(e) == evt) else {
                    return Answer::Fail(INVALID_EVENT, "unsupported event");
                };
                if cmd == "SUBSCRIBE" {
                    self.subscriptions.insert(event);
                } else {
                    self.subscriptions.remove(event);
                }
                Answer::Data(json!({ "evt": event }))
            }
            "GET_CHANNEL" => {
                if args["channel_id"].as_str() != Some(self.channel_id.to_string().as_str()) {
                    return Answer::Fail(INVALID_PERMISSIONS, "channel not available");
                }
                Answer::Data(json!({
                    "id": self.channel_id.to_string(),
                    "type": self.facts.channel_type,
                    "guild_id": self.guild_id.map(|g| g.to_string()),
                    "name": self.facts.channel_name,
                    "voice_states": [],
                    "messages": [],
                }))
            }
            "GET_ACTIVITY_INSTANCE_CONNECTED_PARTICIPANTS" => Answer::Data(json!({ "participants": self.facts.participants })),
            "USER_SETTINGS_GET_LOCALE" => Answer::Data(json!({ "locale": self.facts.locale })),
            "SEND_ANALYTICS_EVENT" | "CAPTURE_LOG" => Answer::Data(Value::Null),
            "AUTHORIZE" => authorize(self.app_id, args).map_or(invalid, Answer::Ask),
            "AUTHENTICATE" => match text(&args["access_token"]) {
                Some(access_token) if !access_token.is_empty() => Answer::Ask(Request::Authenticate { access_token }),
                _ => invalid,
            },
            "SET_ACTIVITY" => set_activity(args).map_or(invalid, Answer::Ask),
            "OPEN_EXTERNAL_LINK" => match text(&args["url"]).and_then(|u| external_url(&u)) {
                Some(url) => Answer::Ask(Request::OpenExternalLink { url }),
                None => invalid,
            },
            _ => Answer::Fail(INVALID_COMMAND, "unsupported command"),
        }
    }

    fn activity_result(&self, activity: Option<&Value>) -> Value {
        let mut result = activity.and_then(Value::as_object).cloned().unwrap_or_default();
        result.entry("type").or_insert(json!(0));
        result.insert("name".into(), json!(self.facts.app_name));
        result.insert("application_id".into(), json!(self.app_id.to_string()));
        Value::Object(result)
    }
}

fn command_name(request: &Request) -> &'static str {
    match request {
        Request::Authorize { .. } => "AUTHORIZE",
        Request::Authenticate { .. } => "AUTHENTICATE",
        Request::SetActivity { .. } => "SET_ACTIVITY",
        Request::OpenExternalLink { .. } => "OPEN_EXTERNAL_LINK",
    }
}

fn text(value: &Value) -> Option<String> {
    value.as_str().filter(|s| s.len() <= MAX_TEXT).map(str::to_owned)
}

fn optional_text(value: &Value) -> Option<Option<String>> {
    if value.is_null() { Some(None) } else { text(value).map(Some) }
}

fn authorize(app_id: u64, args: &Value) -> Option<Request> {
    if args["client_id"].as_str() != Some(app_id.to_string().as_str()) {
        return None;
    }
    if !args["response_type"].is_null() && args["response_type"].as_str() != Some("code") {
        return None;
    }
    let scopes = args["scope"].as_array().filter(|s| !s.is_empty() && s.len() <= MAX_SCOPES)?;
    let scopes = scopes.iter().map(|s| s.as_str().filter(|s| scope_name(s)).map(str::to_owned)).collect::<Option<Vec<_>>>()?;
    Some(Request::Authorize {
        scopes,
        state: optional_text(&args["state"])?,
        prompt: optional_text(&args["prompt"])?,
        code_challenge: optional_text(&args["code_challenge"])?,
        code_challenge_method: optional_text(&args["code_challenge_method"])?,
    })
}

fn scope_name(scope: &str) -> bool {
    !scope.is_empty() && scope.len() <= MAX_NAME && scope.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'))
}

fn set_activity(args: &Value) -> Option<Request> {
    let activity = match args.as_object()?.get("activity")? {
        Value::Null => None,
        Value::Object(fields) => {
            let mut kept: Map<String, Value> =
                ACTIVITY_FIELDS.iter().filter_map(|&k| fields.get(k).filter(|v| !v.is_null()).map(|v| (k.to_owned(), v.clone()))).collect();
            if let Some(kind) = fields.get("type").filter(|v| !v.is_null()) {
                kept.insert("type".into(), json!(kind.as_u64()?));
            }
            let kept = Value::Object(kept);
            if kept.to_string().len() > MAX_ACTIVITY {
                return None;
            }
            Some(kept)
        }
        _ => return None,
    };
    Some(Request::SetActivity { activity })
}

fn external_url(target: &str) -> Option<String> {
    let url = Url::parse(target).ok()?;
    let web = matches!(url.scheme(), "https" | "http") && url.username().is_empty() && url.password().is_none();
    web.then(|| url.into())
}

fn dispatch(event: &str, data: Value) -> Rpc {
    Rpc(FRAME, json!({ "cmd": "DISPATCH", "data": data, "evt": event, "nonce": null }))
}

fn response(cmd: &str, nonce: &str, data: Value) -> Rpc {
    Rpc(FRAME, json!({ "cmd": cmd, "data": data, "evt": null, "nonce": nonce }))
}

fn failure(cmd: &str, nonce: &str, code: u16, message: &str) -> Rpc {
    Rpc(FRAME, json!({ "cmd": cmd, "data": { "code": code, "message": message }, "evt": "ERROR", "nonce": nonce }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::parse_rpc;

    const HELLO_FRAME: &str = r#"[0,{"client_id":"42","encoding":"json","frame_id":"f-1","sdk_version":"1.7.0","v":1}]"#;

    fn participant(id: &str) -> Participant {
        Participant { id: id.into(), username: "user".into(), discriminator: "0".into(), ..Participant::default() }
    }

    fn session() -> Session {
        let launch = Launch {
            app_id: 42,
            instance_id: "i-1".into(),
            launch_id: "2".into(),
            location_id: "gc-3-4".into(),
            channel_id: 4,
            guild_id: Some(3),
            frame_id: "f-1".into(),
            proxy_ticket: None,
            title: String::new(),
        };
        let facts = Facts {
            user: participant("7"),
            participants: vec![participant("7")],
            app_name: "Game".into(),
            channel_name: Some("voice".into()),
            channel_type: 2,
            locale: "fr".into(),
        };
        Session::new(&launch, facts)
    }

    fn ready() -> Session {
        let mut session = session();
        assert_eq!(feed(&mut session, HELLO_FRAME).len(), 1);
        session
    }

    fn feed(session: &mut Session, frame: &str) -> Vec<Output> {
        session.receive(&parse_rpc(frame).unwrap())
    }

    fn sent(output: Vec<Output>) -> Value {
        match output.as_slice() {
            [Output::Send(Rpc(FRAME, data))] => data.clone(),
            other => panic!("{other:?}"),
        }
    }

    fn asked(output: Vec<Output>) -> (u64, Request) {
        match output.as_slice() {
            [Output::Ask { id, request }] => (*id, request.clone()),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn handshake_is_answered_with_ready() {
        let mut session = session();
        assert_eq!(feed(&mut session, r#"[1,{"cmd":"USER_SETTINGS_GET_LOCALE","nonce":"n"}]"#), vec![]);
        let data = sent(feed(&mut session, HELLO_FRAME));
        assert_eq!((data["cmd"].as_str(), data["evt"].as_str()), (Some("DISPATCH"), Some("READY")));
        assert_eq!(data["data"]["v"], 1);
        assert_eq!(data["data"]["config"]["environment"], "production");
    }

    #[test]
    fn foreign_handshake_closes_the_session() {
        for (from, to, code) in [("\"42\"", "\"43\"", 4000), ("f-1", "f-2", 4001), ("\"v\":1", "\"v\":2", 4004), ("\"json\"", "\"etf\"", 4005)] {
            let mut session = session();
            let [Output::Send(Rpc(CLOSE, data))] = &feed(&mut session, &HELLO_FRAME.replace(from, to))[..] else { panic!("{to}") };
            assert_eq!(data["code"], code);
            assert_eq!(feed(&mut session, HELLO_FRAME), vec![]);
        }
    }

    #[test]
    fn read_commands_are_answered_from_the_facts() {
        let mut session = ready();
        let locale = sent(feed(&mut session, r#"[1,{"cmd":"USER_SETTINGS_GET_LOCALE","nonce":"a"}]"#));
        assert_eq!(locale, json!({"cmd": "USER_SETTINGS_GET_LOCALE", "data": {"locale": "fr"}, "evt": null, "nonce": "a"}));
        let channel = sent(feed(&mut session, r#"[1,{"cmd":"GET_CHANNEL","args":{"channel_id":"4"},"nonce":"b"}]"#));
        assert_eq!(channel["data"], json!({"id": "4", "type": 2, "guild_id": "3", "name": "voice", "voice_states": [], "messages": []}));
        let other = sent(feed(&mut session, r#"[1,{"cmd":"GET_CHANNEL","args":{"channel_id":"5"},"nonce":"c"}]"#));
        assert_eq!((other["evt"].as_str(), other["data"]["code"].as_u64()), (Some("ERROR"), Some(4006)));
        let people = sent(feed(&mut session, r#"[1,{"cmd":"GET_ACTIVITY_INSTANCE_CONNECTED_PARTICIPANTS","nonce":"d"}]"#));
        assert_eq!(people["data"]["participants"][0]["id"], "7");
    }

    #[test]
    fn other_commands_are_refused() {
        let mut session = ready();
        for cmd in ["GET_GUILDS", "SELECT_VOICE_CHANNEL", "START_PURCHASE", "DISPATCH"] {
            let data = sent(feed(&mut session, &format!(r#"[1,{{"cmd":"{cmd}","args":{{}},"nonce":"n"}}]"#)));
            assert_eq!((data["cmd"].as_str(), data["evt"].as_str(), data["data"]["code"].as_u64()), (Some(cmd), Some("ERROR"), Some(4002)));
        }
        assert_eq!(feed(&mut session, r#"[1,{"cmd":"GET_CHANNEL"}]"#), vec![]);
    }

    #[test]
    fn analytics_and_logs_succeed_without_asking_the_host() {
        let mut session = ready();
        for cmd in ["SEND_ANALYTICS_EVENT", "CAPTURE_LOG"] {
            let data = sent(feed(&mut session, &format!(r#"[1,{{"cmd":"{cmd}","args":{{"message":"m"}},"nonce":"n"}}]"#)));
            assert_eq!(data, json!({"cmd": cmd, "data": null, "evt": null, "nonce": "n"}));
        }
        for scope in ["identify guilds", "", "Identify", "a\\n"] {
            let frame = format!(r#"[1,{{"cmd":"AUTHORIZE","args":{{"client_id":"42","scope":["{scope}"]}},"nonce":"s"}}]"#);
            assert_eq!(sent(feed(&mut session, &frame))["evt"], "ERROR", "{scope}");
        }
    }

    #[test]
    fn participant_updates_follow_the_subscription() {
        let mut session = ready();
        assert_eq!(session.set_participants(vec![participant("7"), participant("8")]), None);
        let answer = sent(feed(&mut session, r#"[1,{"cmd":"SUBSCRIBE","evt":"ACTIVITY_INSTANCE_PARTICIPANTS_UPDATE","nonce":"a"}]"#));
        assert_eq!(answer["data"], json!({"evt": PARTICIPANTS_UPDATE}));
        let update = session.set_participants(vec![participant("7")]).unwrap();
        assert_eq!(update.1["evt"], PARTICIPANTS_UPDATE);
        assert_eq!(update.1["data"]["participants"].as_array().unwrap().len(), 1);
        sent(feed(&mut session, r#"[1,{"cmd":"UNSUBSCRIBE","evt":"ACTIVITY_INSTANCE_PARTICIPANTS_UPDATE","nonce":"b"}]"#));
        assert_eq!(session.set_participants(vec![]), None);
        let unknown = sent(feed(&mut session, r#"[1,{"cmd":"SUBSCRIBE","evt":"VOICE_STATE_UPDATE","nonce":"c"}]"#));
        assert_eq!(unknown["data"]["code"], 4004);
        assert!(session.subscriptions.is_empty());
    }

    #[test]
    fn authorization_goes_through_the_host_and_returns_only_the_code() {
        let mut session = ready();
        let frame =
            r#"[1,{"cmd":"AUTHORIZE","args":{"client_id":"42","response_type":"code","state":"","prompt":"none","scope":["identify"]},"nonce":"a"}]"#;
        let (id, request) = asked(feed(&mut session, frame));
        assert!(matches!(request, Request::Authorize { ref scopes, .. } if scopes == &["identify"]));
        assert_eq!(session.reply(id, Reply::LinkOpened(true)), None);
        let done = session.reply(id, Reply::Authorized { code: "abc".into() }).unwrap();
        assert_eq!(done.1["data"], json!({"code": "abc"}));
        assert_eq!(session.reply(id, Reply::Authorized { code: "abc".into() }), None);
        let foreign = sent(feed(&mut session, &frame.replace("\"42\"", "\"43\"")));
        assert_eq!(foreign["data"]["code"], 4000);
    }

    #[test]
    fn authentication_returns_the_token_the_page_sent() {
        let mut session = ready();
        let (id, request) = asked(feed(&mut session, r#"[1,{"cmd":"AUTHENTICATE","args":{"access_token":"app-token"},"nonce":"a"}]"#));
        assert_eq!(request, Request::Authenticate { access_token: "app-token".into() });
        let reply =
            Reply::Authenticated { scopes: vec!["identify".into()], expires: "2027-01-01T00:00:00Z".into(), application: Application::default() };
        let done = session.reply(id, reply).unwrap();
        assert_eq!(done.1["data"]["access_token"], "app-token");
        assert_eq!(done.1["data"]["user"]["id"], "7");
        for args in ["{}", r#"{"access_token":null}"#] {
            let refused = sent(feed(&mut session, &format!(r#"[1,{{"cmd":"AUTHENTICATE","args":{args},"nonce":"b"}}]"#)));
            assert_eq!(refused["evt"], "ERROR");
        }
    }

    #[test]
    fn activity_and_links_are_filtered_and_can_be_refused() {
        let mut session = ready();
        let frame = r#"[1,{"cmd":"SET_ACTIVITY","args":{"activity":{"type":0,"details":"d","buttons":[1]}},"nonce":"a"}]"#;
        let (id, request) = asked(feed(&mut session, frame));
        assert_eq!(request, Request::SetActivity { activity: Some(json!({"type": 0, "details": "d"})) });
        let done = session.reply(id, Reply::ActivitySet).unwrap();
        assert_eq!(done.1["data"], json!({"type": 0, "details": "d", "name": "Game", "application_id": "42"}));
        let (id, _) = asked(feed(&mut session, r#"[1,{"cmd":"OPEN_EXTERNAL_LINK","args":{"url":"https://example.com/a"},"nonce":"b"}]"#));
        let refused = session.reply(id, Reply::Refused).unwrap();
        assert_eq!((refused.1["cmd"].as_str(), refused.1["evt"].as_str()), (Some("OPEN_EXTERNAL_LINK"), Some("ERROR")));
        for url in ["file:///etc/passwd", "javascript:alert(1)", "https://u:p@example.com/"] {
            let data = sent(feed(&mut session, &format!(r#"[1,{{"cmd":"OPEN_EXTERNAL_LINK","args":{{"url":"{url}"}},"nonce":"c"}}]"#)));
            assert_eq!(data["evt"], "ERROR", "{url}");
        }
    }

    #[test]
    fn pending_requests_and_frames_are_bounded() {
        let mut session = ready();
        let frame = |n: usize| format!(r#"[1,{{"cmd":"OPEN_EXTERNAL_LINK","args":{{"url":"https://example.com/"}},"nonce":"{n}"}}]"#);
        for n in 0..MAX_PENDING {
            asked(feed(&mut session, &frame(n)));
        }
        assert_eq!(sent(feed(&mut session, &frame(0)))["evt"], "ERROR");
        assert_eq!(sent(feed(&mut session, &frame(MAX_PENDING)))["evt"], "ERROR");
        assert_eq!(session.pending.len(), MAX_PENDING);
        assert_eq!(session.receive(&Rpc(FRAME, json!({"cmd": "x", "nonce": "n", "args": "a".repeat(MAX_LINE)}))), vec![]);
        let closed = feed(&mut session, r#"[2,{"code":1000,"message":"bye","nonce":"z"}]"#);
        assert_eq!(closed, vec![Output::Cancel { ids: (1..=MAX_PENDING as u64).collect() }, Output::Close]);
        assert_eq!(session.reply(1, Reply::LinkOpened(true)), None);
        assert_eq!(feed(&mut session, &frame(99)), vec![]);
    }

    #[test]
    fn repeated_handshake_cancels_what_the_host_was_asked() {
        let mut session = ready();
        let frame = |n: usize| format!(r#"[1,{{"cmd":"OPEN_EXTERNAL_LINK","args":{{"url":"https://example.com/"}},"nonce":"{n}"}}]"#);
        let old: Vec<u64> = (0..MAX_PENDING).map(|n| asked(feed(&mut session, &frame(n))).0).collect();
        let again = feed(&mut session, HELLO_FRAME);
        assert!(matches!(&again[..], [Output::Cancel { ids }, Output::Send(Rpc(FRAME, _))] if *ids == old), "{again:?}");
        let (id, _) = asked(feed(&mut session, &frame(0)));
        assert!(!old.contains(&id));
        for &stale in &old {
            assert_eq!(session.reply(stale, Reply::LinkOpened(true)), None);
        }
        assert_eq!(session.reply(id, Reply::LinkOpened(true)).unwrap().1["nonce"], "0");
    }

    #[test]
    fn refused_handshake_cancels_pending_requests() {
        let mut session = ready();
        let (id, _) = asked(feed(&mut session, r#"[1,{"cmd":"AUTHENTICATE","args":{"access_token":"app-token"},"nonce":"a"}]"#));
        let refused = feed(&mut session, &HELLO_FRAME.replace("f-1", "f-2"));
        assert!(matches!(&refused[..], [Output::Cancel { ids }, Output::Send(Rpc(CLOSE, _))] if *ids == [id]), "{refused:?}");
        assert_eq!(session.reply(id, Reply::Refused), None);
    }

    #[test]
    fn debug_output_hides_the_access_token() {
        let mut session = ready();
        let output = feed(&mut session, r#"[1,{"cmd":"AUTHENTICATE","args":{"access_token":"app-token"},"nonce":"a"}]"#);
        let text = format!("{output:?}");
        assert!(text.contains("Authenticate") && !text.contains("app-token"), "{text}");
    }
}
