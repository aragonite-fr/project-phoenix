use std::hash::{BuildHasher, RandomState};
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use futures::channel::{mpsc as events, oneshot};
use futures::{SinkExt, StreamExt};
use gpui::{Context, SharedString};
use phoenix_activity::protocol::{self, CLOSE, Command, Event, Launch, Rpc};
use phoenix_activity::rpc::{Application, Facts, Output, Participant, Reply, Request, Session};
use phoenix_backend::backend::{ActivityInstance, BackendError, BoxFuture};
use serde_json::Value;

use crate::app::PhoenixApp;
use crate::model::{ChannelKind, Id, ImageRef};
use crate::ui::modals::activity_consent;

const EXIT_POLLS: u32 = 20;
const EXIT_POLL: Duration = Duration::from_millis(100);

pub struct Activities {
    program: Option<PathBuf>,
    current: Option<Running>,
    generation: u64,
}

impl Default for Activities {
    fn default() -> Self {
        Self { program: find_program(), current: None, generation: 0 }
    }
}

struct Running {
    generation: u64,
    channel: Id,
    application: Id,
    name: SharedString,
    instance: Option<(String, String)>,
    window: Option<Window>,
    consent: Option<u64>,
    errored: bool,
}

struct Window {
    commands: mpsc::Sender<Command>,
    child: Option<Child>,
    session: Session,
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Close);
        let Some(mut child) = self.child.take() else { return };
        std::thread::spawn(move || {
            for _ in 0..EXIT_POLLS {
                if !matches!(child.try_wait(), Ok(None)) {
                    return;
                }
                std::thread::sleep(EXIT_POLL);
            }
            let _ = child.kill();
            let _ = child.wait();
        });
    }
}

fn find_program() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let program = exe.parent()?.join(format!("phoenix-activity{}", std::env::consts::EXE_SUFFIX));
    program.is_file().then_some(program)
}

fn write_commands(mut stdin: ChildStdin, commands: mpsc::Receiver<Command>) {
    for command in commands {
        let Ok(mut line) = serde_json::to_string(&command) else { continue };
        line.push('\n');
        if stdin.write_all(line.as_bytes()).and_then(|()| stdin.flush()).is_err() {
            return;
        }
    }
}

fn read_events(stdout: ChildStdout, mut sink: events::Sender<Event>) {
    let mut reader = BufReader::new(stdout);
    loop {
        match protocol::read_line(&mut reader) {
            Ok(Some(line)) => {
                let Ok(event) = serde_json::from_str::<Event>(&line) else { continue };
                if futures::executor::block_on(sink.send(event)).is_err() {
                    return;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {}
            Ok(None) | Err(_) => return,
        }
    }
}

fn open_window(program: &Path, launch: Launch, facts: Facts) -> io::Result<(Window, events::Receiver<Event>)> {
    let session = Session::new(&launch, facts);
    let mut child = phoenix_activity::host::command(program).stderr(Stdio::null()).spawn()?;
    let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
    let (commands, queue) = mpsc::channel();
    let window = Window { commands, child: Some(child), session };
    let (Some(stdin), Some(stdout)) = (stdin, stdout) else { return Err(io::ErrorKind::BrokenPipe.into()) };
    let (sink, receiver) = events::channel(64);
    std::thread::Builder::new().name("activity-write".into()).spawn(move || write_commands(stdin, queue))?;
    std::thread::Builder::new().name("activity-read".into()).spawn(move || read_events(stdout, sink))?;
    let _ = window.commands.send(Command::Open(launch));
    Ok((window, receiver))
}

#[derive(Default)]
struct Exchange {
    send: Vec<Rpc>,
    ask: Vec<(u64, Request)>,
    cancel: Vec<u64>,
    close: bool,
}

fn exchange(session: &mut Session, message: &Rpc) -> Exchange {
    let mut done = Exchange::default();
    for output in session.receive(message) {
        match output {
            Output::Send(rpc) => {
                done.close |= rpc.0 == CLOSE;
                done.send.push(rpc);
            }
            Output::Ask { id, request: request @ (Request::Authorize { .. } | Request::Authenticate { .. }) } => done.ask.push((id, request)),
            Output::Ask { id, request } => {
                let reply = match request {
                    Request::SetActivity { activity: None } => Reply::ActivitySet,
                    _ => Reply::Refused,
                };
                done.send.extend(session.reply(id, reply));
            }
            Output::Cancel { ids } => done.cancel.extend(ids),
            Output::Close => done.close = true,
        }
    }
    done
}

fn authorize_path(application: Id, scopes: &[String], extras: [(&str, Option<String>); 4]) -> String {
    let encode = phoenix_backend::rest::discovery::encode;
    let mut path = format!("/oauth2/authorize?client_id={}&response_type=code&scope={}", application.0, encode(&scopes.join(" ")));
    for (key, value) in extras {
        if let Some(value) = value {
            path.push_str(&format!("&{key}={}", encode(&value)));
        }
    }
    path
}

fn authorization(application: Id, me: Id, reply: &Value) -> Option<Reply> {
    let app = &reply["application"];
    if app["id"].as_str() != Some(application.0.to_string().as_str()) {
        return None;
    }
    if reply["user"]["id"].as_str().is_some_and(|id| id != me.0.to_string()) {
        return None;
    }
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    Some(Reply::Authenticated {
        scopes: reply["scopes"].as_array()?.iter().map(|s| s.as_str().map(str::to_owned)).collect::<Option<_>>()?,
        expires: reply["expires"].as_str()?.to_owned(),
        application: Application { id: text(&app["id"]), name: text(&app["name"]), description: text(&app["description"]), icon: app["icon"].as_str().map(str::to_owned) },
    })
}

fn frame_id() -> String {
    let state = RandomState::new();
    let hex = format!("{:016x}{:016x}", state.hash_one(1u8), state.hash_one(2u8));
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

fn avatar_hash(avatar: &ImageRef) -> Option<String> {
    let ImageRef::Url(url) = avatar else { return None };
    let (_, rest) = url.split_once("/avatars/")?;
    let (_, file) = rest.split_once('/')?;
    file.split(['.', '?']).next().filter(|h| !h.is_empty()).map(str::to_owned)
}

impl PhoenixApp {
    pub(crate) fn activity_launch(&mut self, application: Id, name: SharedString, cx: &mut Context<Self>) {
        let Some(channel) = self.vc.voice_channel else { return };
        if self.activity_already_open(channel, application) {
            return;
        }
        let Some(program) = self.activity.program.clone() else {
            self.activity_in_browser(phoenix_home_ui::app_launcher::activity_url(application.0), cx);
            return;
        };
        let generation = self.activity_begin(channel, application, name, cx);
        let launch = self.backend.activity_launch(self.channel_guild(channel), channel, application);
        self.activity_open(generation, channel, program, launch, cx);
    }

    pub(crate) fn activity_join(&mut self, application: Id, cx: &mut Context<Self>) {
        let Some(channel) = self.vc.voice_channel else { return };
        if self.activity_already_open(channel, application) {
            return;
        }
        let guild = self.channel_guild(channel);
        let Some(program) = self.activity.program.clone() else {
            self.activity_in_browser(phoenix_voice_ui::activity::join_url(guild, channel), cx);
            return;
        };
        let found = guild.and_then(|g| {
            phoenix_model::guild_live::get(g.0)
                .activities
                .into_iter()
                .find(|((_, app), activity)| *app == application.0 && activity.channel == Some(channel.0))
        });
        let Some(((location, _), activity)) = found else {
            self.parity_toast(crate::t!("activity.join_gone"), cx);
            return;
        };
        let Some(instance) = activity.composite_instance_id.clone() else {
            self.parity_toast(crate::t!("activity.join_gone"), cx);
            return;
        };
        let name = phoenix_voice_ui::activity_view::info(application.0).name.unwrap_or_default();
        let generation = self.activity_begin(channel, application, name, cx);
        let join = self.backend.activity_join(application, instance);
        let launch = Box::pin(async move { join.await.map(|()| ActivityInstance { location, application, activity }) });
        self.activity_open(generation, channel, program, launch, cx);
    }

    fn activity_already_open(&self, channel: Id, application: Id) -> bool {
        self.activity.current.as_ref().is_some_and(|r| r.channel == channel && r.application == application)
    }

    fn activity_in_browser(&mut self, url: String, cx: &mut Context<Self>) {
        self.parity_toast(crate::t!("activity.program_missing"), cx);
        cx.open_url(&url);
    }

    fn activity_begin(&mut self, channel: Id, application: Id, name: SharedString, cx: &mut Context<Self>) -> u64 {
        self.activity_stop(cx);
        self.activity.generation += 1;
        let generation = self.activity.generation;
        self.activity.current = Some(Running { generation, channel, application, name, instance: None, window: None, consent: None, errored: false });
        generation
    }

    fn activity_open(&mut self, generation: u64, channel: Id, program: PathBuf, launch: BoxFuture<ActivityInstance>, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let instance = match launch.await {
                Ok(instance) => instance,
                Err(e) => {
                    let _ = this.update(cx, |app, cx| app.activity_failed(generation, &e, cx));
                    return;
                }
            };
            let ticket = backend.activity_proxy_ticket(instance.application).await;
            let _ = this.update(cx, |app, cx| app.activity_show(generation, channel, &program, instance, ticket, cx));
        })
        .detach();
    }

    fn activity_current(&mut self, generation: u64) -> Option<&mut Running> {
        self.activity.current.as_mut().filter(|r| r.generation == generation)
    }

    fn activity_failed(&mut self, generation: u64, error: &BackendError, cx: &mut Context<Self>) {
        if self.activity_current(generation).is_none() {
            return;
        }
        tracing::warn!(error = error.user_message(), "activity start failed");
        self.activity_stop(cx);
        self.parity_toast(crate::t!("activity.start_failed", reason = error.user_message()), cx);
    }

    fn activity_show(
        &mut self,
        generation: u64,
        channel: Id,
        program: &Path,
        instance: ActivityInstance,
        ticket: Result<Option<String>, BackendError>,
        cx: &mut Context<Self>,
    ) {
        let ActivityInstance { location, application, activity } = instance;
        let Some(instance_id) = activity.composite_instance_id.clone() else {
            self.activity_failed(generation, &BackendError("invalid activity instance".into()), cx);
            return;
        };
        let Some(running) = self.activity_current(generation) else {
            let superseded = self.activity.current.as_ref().is_some_and(|r| r.application == application && r.channel == channel);
            if !superseded {
                self.activity_detach(self.activity_leaving(application, location, instance_id), cx);
            }
            return;
        };
        running.instance = Some((location.clone(), instance_id.clone()));
        let name = running.name.clone();
        let ticket = match ticket {
            Ok(ticket) => ticket,
            Err(e) => {
                self.activity_failed(generation, &e, cx);
                return;
            }
        };
        let launch = Launch {
            app_id: application.0,
            instance_id,
            launch_id: activity.launch_id.clone().unwrap_or_default(),
            location_id: location,
            channel_id: channel.0,
            guild_id: self.channel_guild(channel).map(|g| g.0),
            frame_id: frame_id(),
            proxy_ticket: ticket,
            title: name.to_string(),
        };
        let facts = self.activity_facts(channel, &name, &activity.users);
        match open_window(program, launch, facts) {
            Ok((window, mut events)) => {
                let Some(running) = self.activity_current(generation) else { return };
                running.window = Some(window);
                tracing::info!(application = application.0, "activity window started");
                cx.spawn(async move |this, cx| {
                    while let Some(event) = events.next().await {
                        if this.update(cx, |app, cx| app.activity_event(generation, event, cx)).is_err() {
                            return;
                        }
                    }
                    let _ = this.update(cx, |app, cx| app.activity_gone(generation, cx));
                })
                .detach();
            }
            Err(e) => self.activity_failed(generation, &BackendError(e.to_string()), cx),
        }
    }

    fn activity_event(&mut self, generation: u64, event: Event, cx: &mut Context<Self>) {
        let Some(running) = self.activity_current(generation) else { return };
        let Some(window) = running.window.as_mut() else { return };
        match event {
            Event::Opened { sandboxed } => tracing::info!(sandboxed, "activity window opened"),
            Event::Rpc { message } => {
                let done = exchange(&mut window.session, &message);
                for message in done.send {
                    let _ = window.commands.send(Command::Rpc { message });
                }
                self.activity_cancel(generation, &done.cancel, cx);
                if done.close {
                    self.activity_stop(cx);
                    return;
                }
                for (id, request) in done.ask {
                    match request {
                        Request::Authorize { scopes, state, prompt, code_challenge, code_challenge_method } => {
                            let extras = [("state", state), ("prompt", prompt), ("code_challenge", code_challenge), ("code_challenge_method", code_challenge_method)];
                            self.activity_authorize(generation, id, scopes, extras, cx);
                        }
                        Request::Authenticate { access_token } => self.activity_authenticate(generation, id, access_token, cx),
                        _ => self.activity_reply(generation, id, Reply::Refused),
                    }
                }
            }
            Event::Closed => self.activity_stop(cx),
            Event::Error { reason } => {
                running.errored = true;
                tracing::warn!(%reason, "activity window error");
                self.parity_toast(crate::t!("activity.window_error", reason = reason), cx);
            }
        }
    }

    fn activity_reply(&mut self, generation: u64, id: u64, reply: Reply) {
        let Some(window) = self.activity_current(generation).and_then(|r| r.window.as_mut()) else { return };
        if let Some(message) = window.session.reply(id, reply) {
            let _ = window.commands.send(Command::Rpc { message });
        }
    }

    fn activity_consenting(&mut self, generation: u64, id: u64) -> Option<&mut Running> {
        self.activity_current(generation).filter(|r| r.consent == Some(id))
    }

    fn activity_cancel(&mut self, generation: u64, ids: &[u64], cx: &mut Context<Self>) {
        let Some(running) = self.activity_current(generation) else { return };
        if running.consent.is_some_and(|id| ids.contains(&id)) {
            running.consent = None;
            activity_consent::close();
            cx.notify();
        }
    }

    fn activity_refuse(&mut self, generation: u64, id: u64, error: Option<&BackendError>, cx: &mut Context<Self>) {
        let Some(running) = self.activity_consenting(generation, id) else { return };
        running.consent = None;
        self.activity_reply(generation, id, Reply::Refused);
        if let Some(error) = error {
            tracing::warn!(error = error.user_message(), "activity authorization failed");
            self.parity_toast(crate::t!("activity.window_error", reason = error.user_message()), cx);
        }
    }

    fn activity_authorize(&mut self, generation: u64, id: u64, scopes: Vec<String>, extras: [(&'static str, Option<String>); 4], cx: &mut Context<Self>) {
        let Some(running) = self.activity_current(generation) else { return };
        if running.consent.is_some() {
            self.activity_reply(generation, id, Reply::Refused);
            return;
        }
        running.consent = Some(id);
        let (application, channel) = (running.application, running.channel);
        let path = authorize_path(application, &scopes, extras);
        let body = serde_json::json!({
            "permissions": "0",
            "authorize": true,
            "integration_type": u8::from(scopes.iter().any(|s| s == "applications.commands")),
            "location_context": {
                "guild_id": self.channel_guild(channel).map_or("10000".to_owned(), |g| g.0.to_string()),
                "channel_id": channel.0.to_string(),
                "channel_type": self.activity_channel_type(channel),
            },
        });
        let info = self.backend.directory_get(path.clone());
        cx.spawn(async move |this, cx| {
            let info = info.await;
            let Ok(Some(decision)) = this.update(cx, |app, cx| app.activity_consent_show(generation, id, application, scopes, info, cx)) else { return };
            let allowed = decision.await.unwrap_or(false);
            let Ok(Some(grant)) = this.update(cx, |app, cx| {
                app.activity_consenting(generation, id)?;
                if !allowed {
                    app.activity_refuse(generation, id, None, cx);
                    return None;
                }
                Some(app.backend.activity_authorize(path, body))
            }) else {
                return;
            };
            let code = grant.await;
            let _ = this.update(cx, |app, cx| match code {
                Ok(code) => {
                    let Some(running) = app.activity_consenting(generation, id) else { return };
                    running.consent = None;
                    app.activity_reply(generation, id, Reply::Authorized { code });
                }
                Err(e) => app.activity_refuse(generation, id, Some(&e), cx),
            });
        })
        .detach();
    }

    fn activity_consent_show(
        &mut self,
        generation: u64,
        id: u64,
        application: Id,
        scopes: Vec<String>,
        info: Result<Value, BackendError>,
        cx: &mut Context<Self>,
    ) -> Option<oneshot::Receiver<bool>> {
        self.activity_consenting(generation, id)?;
        let info = match info {
            Ok(info) => info,
            Err(e) => {
                self.activity_refuse(generation, id, Some(&e), cx);
                return None;
            }
        };
        let ours = info["application"]["id"].as_str() == Some(application.0.to_string().as_str());
        let Some(auth) = phoenix_modals_ui::app_install::parse_auth(&info).filter(|a| ours && !a.name.is_empty()) else {
            self.activity_refuse(generation, id, Some(&BackendError("invalid application".into())), cx);
            return None;
        };
        let decision = activity_consent::open(auth, scopes);
        cx.defer(|cx| crate::deeplink::focus(None, cx));
        cx.notify();
        Some(decision)
    }

    fn activity_authenticate(&mut self, generation: u64, id: u64, access_token: String, cx: &mut Context<Self>) {
        let Some(application) = self.activity_current(generation).map(|r| r.application) else { return };
        let check = self.backend.activity_authenticate(access_token);
        cx.spawn(async move |this, cx| {
            let reply = check.await;
            let _ = this.update(cx, |app, _| {
                let reply = match reply {
                    Ok(reply) => authorization(application, app.me.id, &reply),
                    Err(e) => {
                        tracing::warn!(error = e.user_message(), "activity authentication failed");
                        None
                    }
                };
                app.activity_reply(generation, id, reply.unwrap_or(Reply::Refused));
            });
        })
        .detach();
    }

    fn activity_gone(&mut self, generation: u64, cx: &mut Context<Self>) {
        let Some(errored) = self.activity_current(generation).map(|r| r.errored) else { return };
        self.activity_stop(cx);
        if !errored {
            self.parity_toast(crate::t!("activity.window_stopped"), cx);
        }
    }

    fn activity_leaving(&self, application: Id, location: String, instance: String) -> BoxFuture<()> {
        tracing::info!(application = application.0, "activity left");
        self.backend.activity_leave(application, location, instance)
    }

    fn activity_detach(&self, leave: BoxFuture<()>, cx: &mut Context<Self>) {
        cx.spawn(async move |_, _| {
            if let Err(e) = leave.await {
                tracing::warn!(error = e.user_message(), "could not leave the activity");
            }
        })
        .detach();
    }

    pub(crate) fn activity_take(&mut self) -> Option<BoxFuture<()>> {
        let running = self.activity.current.take()?;
        if running.consent.is_some() {
            activity_consent::close();
        }
        let (location, instance) = running.instance?;
        Some(self.activity_leaving(running.application, location, instance))
    }

    pub(crate) fn activity_stop(&mut self, cx: &mut Context<Self>) {
        if let Some(leave) = self.activity_take() {
            self.activity_detach(leave, cx);
        }
    }

    pub(crate) fn activity_sync(&mut self, cx: &mut Context<Self>) {
        let Some(running) = self.activity.current.as_ref() else { return };
        if self.vc.voice_channel != Some(running.channel) {
            self.activity_stop(cx);
            return;
        }
        if running.window.is_none() {
            return;
        }
        let Some((location, _)) = running.instance.as_ref() else { return };
        let Some(guild) = self.channel_guild(running.channel) else { return };
        let Some(activity) = phoenix_model::guild_live::get(guild.0).activities.remove(&(location.clone(), running.application.0)) else { return };
        let participants = self.activity_participants(Some(guild), &activity.users);
        let Some(window) = self.activity.current.as_mut().and_then(|r| r.window.as_mut()) else { return };
        if let Some(message) = window.session.set_participants(participants) {
            let _ = window.commands.send(Command::Rpc { message });
        }
    }

    fn activity_participant(&self, guild: Option<Id>, id: Id) -> Option<Participant> {
        let user = if id == self.me.id { &self.me } else { self.users.get(&id)? };
        Some(Participant {
            id: user.id.0.to_string(),
            username: user.name.to_string(),
            global_name: (user.display_name != user.name).then(|| user.display_name.to_string()),
            discriminator: "0".into(),
            avatar: avatar_hash(&user.avatar),
            flags: user.flags,
            bot: user.bot,
            nickname: self.member_nick_in(guild, id).map(|n| n.to_string()),
        })
    }

    fn activity_participants(&self, guild: Option<Id>, users: &[u64]) -> Vec<Participant> {
        let me = self.me.id.0;
        std::iter::once(me)
            .chain(users.iter().copied().filter(|u| *u != me))
            .filter_map(|u| self.activity_participant(guild, Id(u)))
            .collect()
    }

    fn activity_channel_type(&self, channel: Id) -> u8 {
        match self.channels.get(&channel).map(|c| c.kind) {
            _ if self.channel_guild(channel).is_none() => 1,
            Some(ChannelKind::Stage) => 13,
            _ => 2,
        }
    }

    fn activity_facts(&self, channel: Id, name: &str, users: &[u64]) -> Facts {
        let guild = self.channel_guild(channel);
        let found = self.channels.get(&channel);
        Facts {
            user: self.activity_participant(guild, self.me.id).unwrap_or_default(),
            participants: self.activity_participants(guild, users),
            app_name: name.to_owned(),
            channel_name: found.map(|c| c.name.to_string()),
            channel_type: self.activity_channel_type(channel),
            locale: phoenix_i18n::locale().to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{backend::Backend, mock::MockBackend};

    fn in_voice(cx: &mut gpui::TestAppContext) -> (Arc<MockBackend>, gpui::WindowHandle<PhoenixApp>, Id) {
        let backend = Arc::new(MockBackend::synchronous());
        let ready = futures::executor::block_on(backend.login(crate::backend::Credentials::Token("x".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        let voice = window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                let voice = app.guilds.iter().find_map(|g| app.guild_channels.get(&g.id)?.iter().copied().find(|c| app.channels[c].kind == ChannelKind::Voice)).unwrap();
                app.vc.voice_channel = Some(voice);
                cx.notify();
                voice
            })
            .unwrap();
        cx.run_until_parked();
        (backend, window, voice)
    }

    #[gpui::test]
    fn picking_an_activity_in_voice_launches_it_without_opening_a_link(cx: &mut gpui::TestAppContext) {
        let (backend, window, voice) = in_voice(cx);
        window
            .update(cx, |app, w, cx| {
                app.activity.program = Some(PathBuf::from("/nonexistent/phoenix-activity"));
                crate::ui::chat::app_launcher::open_activities(app, cx);
                crate::ui::chat::app_launcher::picked(app, Id(9001), "Pixel Garden".into(), w, cx);
            })
            .unwrap();
        cx.run_until_parked();
        let calls = backend.activity_calls();
        assert_eq!(calls.first(), Some(&format!("launch {} 9001", voice.0)));
        assert!(calls.get(1).is_some_and(|c| c.starts_with("leave 9001 ")), "{calls:?}");
        assert_eq!(cx.opened_url(), None);
    }

    #[gpui::test]
    fn joining_an_activity_of_the_channel_calls_join_without_opening_a_link(cx: &mut gpui::TestAppContext) {
        let (backend, window, voice) = in_voice(cx);
        window
            .update(cx, |app, _, cx| {
                let guild = app.channel_guild(voice).unwrap();
                phoenix_model::guild_live::load_activities(
                    guild.0,
                    &[serde_json::json!({
                        "application_id": "9002",
                        "launch_id": "1",
                        "composite_instance_id": "i-1-gc",
                        "location": { "id": "gc", "channel_id": voice.0.to_string() },
                        "participants": [{ "user_id": "5" }],
                    })],
                );
                app.activity.program = Some(PathBuf::from("/nonexistent/phoenix-activity"));
                app.activity_join(Id(9002), cx);
                phoenix_model::guild_live::forget(guild.0);
            })
            .unwrap();
        cx.run_until_parked();
        assert_eq!(backend.activity_calls(), ["join 9002 i-1-gc", "leave 9002 gc i-1-gc"]);
        assert_eq!(cx.opened_url(), None);
    }

    #[gpui::test]
    fn without_the_program_the_browser_opens_and_nothing_is_launched(cx: &mut gpui::TestAppContext) {
        let (backend, window, _) = in_voice(cx);
        window
            .update(cx, |app, _, cx| {
                app.activity.program = None;
                app.activity_launch(Id(9001), "Pixel Garden".into(), cx);
                assert!(app.parity.toast.is_some());
            })
            .unwrap();
        assert!(cx.opened_url().is_some());
        assert!(backend.activity_calls().is_empty());
    }

    #[gpui::test]
    fn leaving_the_voice_channel_leaves_the_activity(cx: &mut gpui::TestAppContext) {
        let (backend, window, voice) = in_voice(cx);
        window
            .update(cx, |app, _, cx| {
                let generation = app.activity_begin(voice, Id(9001), "Pixel Garden".into(), cx);
                app.activity_current(generation).unwrap().instance = Some(("gc-1-2".into(), "i-1-gc-1-2".into()));
                cx.notify();
            })
            .unwrap();
        cx.run_until_parked();
        assert!(backend.activity_calls().is_empty());
        window
            .update(cx, |app, _, cx| {
                app.vc.voice_channel = None;
                cx.notify();
            })
            .unwrap();
        cx.run_until_parked();
        assert_eq!(backend.activity_calls(), ["leave 9001 gc-1-2 i-1-gc-1-2"]);
    }

    #[gpui::test]
    fn a_launch_finished_after_hanging_up_is_left_at_once(cx: &mut gpui::TestAppContext) {
        let (backend, window, _) = in_voice(cx);
        window
            .update(cx, |app, _, cx| {
                app.activity.program = Some(PathBuf::from("/nonexistent/phoenix-activity"));
                app.activity_launch(Id(9001), "Pixel Garden".into(), cx);
                app.vc.voice_channel = None;
                cx.notify();
            })
            .unwrap();
        cx.run_until_parked();
        let calls = backend.activity_calls();
        assert_eq!(calls.len(), 2, "{calls:?}");
        assert!(calls[1].starts_with("leave 9001 "), "{calls:?}");
    }

    fn session() -> Session {
        let launch = Launch {
            app_id: 42,
            instance_id: "i".into(),
            launch_id: "1".into(),
            location_id: "gc-1-2".into(),
            channel_id: 2,
            guild_id: Some(1),
            frame_id: "f".into(),
            proxy_ticket: None,
            title: String::new(),
        };
        Session::new(&launch, Facts::default())
    }

    fn message(text: &str) -> Rpc {
        protocol::parse_rpc(text).unwrap()
    }

    #[test]
    fn links_are_refused_and_a_refused_handshake_closes() {
        let mut ready = session();
        let done = exchange(&mut ready, &message(r#"[0,{"v":1,"client_id":"42","frame_id":"f"}]"#));
        assert!(done.send.len() == 1 && !done.close);
        for frame in [
            r#"[1,{"cmd":"OPEN_EXTERNAL_LINK","args":{"url":"https://example.com/"},"nonce":"b"}]"#,
            r#"[1,{"cmd":"SET_ACTIVITY","args":{"activity":{"details":"d"}},"nonce":"c"}]"#,
        ] {
            let done = exchange(&mut ready, &message(frame));
            assert_eq!((done.send[0].1["evt"].as_str(), done.close), (Some("ERROR"), false), "{frame}");
        }
        let done = exchange(&mut ready, &message(r#"[1,{"cmd":"SET_ACTIVITY","args":{"activity":null},"nonce":"d"}]"#));
        assert!(done.send[0].1["evt"].is_null());
        let done = exchange(&mut session(), &message(r#"[0,{"v":1,"client_id":"43","frame_id":"f"}]"#));
        assert!(done.send[0].0 == CLOSE && done.close);
    }

    const AUTHORIZE: &str =
        r#"[1,{"cmd":"AUTHORIZE","args":{"client_id":"9001","response_type":"code","state":"s t","prompt":"none","scope":["identify","guilds"]},"nonce":"a"}]"#;

    struct Page {
        backend: Arc<MockBackend>,
        window: gpui::WindowHandle<PhoenixApp>,
        generation: u64,
        commands: mpsc::Receiver<Command>,
    }

    impl Page {
        fn open(cx: &mut gpui::TestAppContext) -> Self {
            let (backend, window, voice) = in_voice(cx);
            let (sender, commands) = mpsc::channel();
            let generation = window
                .update(cx, |app, _, cx| {
                    let generation = app.activity_begin(voice, Id(9001), "Pixel Garden".into(), cx);
                    let launch = Launch {
                        app_id: 9001,
                        instance_id: "i".into(),
                        launch_id: "1".into(),
                        location_id: "gc-1-2".into(),
                        channel_id: voice.0,
                        guild_id: app.channel_guild(voice).map(|g| g.0),
                        frame_id: "f".into(),
                        proxy_ticket: None,
                        title: String::new(),
                    };
                    let facts = app.activity_facts(voice, "Pixel Garden", &[]);
                    app.activity_current(generation).unwrap().window = Some(Window { commands: sender, child: None, session: Session::new(&launch, facts) });
                    generation
                })
                .unwrap();
            let page = Self { backend, window, generation, commands };
            page.say(cx, r#"[0,{"v":1,"client_id":"9001","frame_id":"f"}]"#);
            assert_eq!(page.heard().len(), 1);
            page
        }

        fn say(&self, cx: &mut gpui::TestAppContext, frame: &str) {
            let event = Event::Rpc { message: message(frame) };
            self.window.update(cx, |app, _, cx| app.activity_event(self.generation, event, cx)).unwrap();
            cx.run_until_parked();
        }

        fn heard(&self) -> Vec<Value> {
            self.commands.try_iter().filter_map(|c| match c { Command::Rpc { message } => Some(message.1), _ => None }).collect()
        }

        fn decide(&self, cx: &mut gpui::TestAppContext, allow: bool) {
            assert!(activity_consent::decide(allow));
            cx.run_until_parked();
        }
    }

    #[gpui::test]
    fn nothing_is_authorized_without_a_click_and_the_page_only_gets_the_code(cx: &mut gpui::TestAppContext) {
        let page = Page::open(cx);
        page.say(cx, AUTHORIZE);
        assert_eq!(activity_consent::shown(), Some(("Pixel Garden".into(), vec!["identify".into(), "guilds".into()])));
        assert!(page.backend.activity_calls().is_empty());
        assert!(page.heard().is_empty());
        page.decide(cx, true);
        assert_eq!(page.backend.activity_calls(), ["authorize /oauth2/authorize?client_id=9001&response_type=code&scope=identify%20guilds&state=s%20t&prompt=none"]);
        let heard = page.heard();
        assert_eq!(heard, [serde_json::json!({"cmd": "AUTHORIZE", "data": {"code": "mock-code"}, "evt": null, "nonce": "a"})]);
        assert_eq!(activity_consent::shown(), None);
    }

    #[gpui::test]
    fn the_commands_scope_authorizes_a_user_install(cx: &mut gpui::TestAppContext) {
        let page = Page::open(cx);
        let (guild, channel) = page
            .window
            .update(cx, |app, _, _| {
                let channel = app.vc.voice_channel.unwrap();
                (app.channel_guild(channel).unwrap().0.to_string(), channel.0.to_string())
            })
            .unwrap();
        for frame in [AUTHORIZE.to_owned(), AUTHORIZE.replace("\"guilds\"", "\"applications.commands\"")] {
            page.say(cx, &frame);
            page.decide(cx, true);
        }
        let body = |integration: u8| {
            serde_json::json!({
                "permissions": "0",
                "authorize": true,
                "integration_type": integration,
                "location_context": { "guild_id": guild, "channel_id": channel, "channel_type": 2 },
            })
        };
        assert_eq!(page.backend.activity_bodies(), [body(0), body(1)]);
    }

    #[gpui::test]
    fn refusing_or_closing_the_consent_sends_nothing(cx: &mut gpui::TestAppContext) {
        let page = Page::open(cx);
        for close in [false, true] {
            page.say(cx, AUTHORIZE);
            if close {
                crate::actions::close_modal();
                cx.run_until_parked();
            } else {
                page.decide(cx, false);
            }
            let heard = page.heard();
            assert_eq!(heard.len(), 1);
            assert_eq!(heard[0]["evt"], "ERROR");
            assert_eq!(activity_consent::shown(), None);
        }
        assert!(page.backend.activity_calls().is_empty());
    }

    #[gpui::test]
    fn a_second_request_is_refused_and_a_cancel_closes_the_consent(cx: &mut gpui::TestAppContext) {
        let page = Page::open(cx);
        page.say(cx, AUTHORIZE);
        page.say(cx, &AUTHORIZE.replace("\"a\"", "\"b\""));
        let heard = page.heard();
        assert_eq!((heard[0]["nonce"].as_str(), heard[0]["evt"].as_str()), (Some("b"), Some("ERROR")));
        page.say(cx, r#"[0,{"v":1,"client_id":"9001","frame_id":"f"}]"#);
        assert_eq!(activity_consent::shown(), None);
        assert_eq!(page.heard().len(), 1);
        assert!(page.backend.activity_calls().is_empty());
    }

    #[gpui::test]
    fn leaving_voice_closes_the_consent_without_authorizing(cx: &mut gpui::TestAppContext) {
        let page = Page::open(cx);
        page.say(cx, AUTHORIZE);
        page.window
            .update(cx, |app, _, cx| {
                app.vc.voice_channel = None;
                cx.notify();
            })
            .unwrap();
        cx.run_until_parked();
        assert_eq!(activity_consent::shown(), None);
        assert!(page.backend.activity_calls().is_empty());
    }

    #[gpui::test]
    fn a_window_error_is_not_replaced_when_the_program_exits(cx: &mut gpui::TestAppContext) {
        let page = Page::open(cx);
        page.window
            .update(cx, |app, _, cx| {
                app.activity_event(page.generation, Event::Error { reason: "no display".into() }, cx);
                let shown = app.parity.toast.clone();
                app.activity_gone(page.generation, cx);
                assert_eq!(app.parity.toast, shown);
                assert!(app.activity.current.is_none());
            })
            .unwrap();
    }

    #[gpui::test]
    fn authentication_answers_for_the_application_of_the_token(cx: &mut gpui::TestAppContext) {
        let page = Page::open(cx);
        page.say(cx, r#"[1,{"cmd":"AUTHENTICATE","args":{"access_token":"app-token"},"nonce":"a"}]"#);
        let heard = page.heard();
        assert_eq!(heard[0]["data"]["access_token"], "app-token");
        assert_eq!(heard[0]["data"]["application"]["id"], "9001");
        assert_eq!(heard[0]["data"]["scopes"][0], "identify");
        assert!(authorization(Id(9002), Id(1), &serde_json::json!({"application": {"id": "9001"}, "scopes": [], "expires": "e"})).is_none());
        assert!(authorization(Id(9001), Id(1), &serde_json::json!({"application": {"id": "9001"}, "user": {"id": "2"}, "scopes": [], "expires": "e"})).is_none());
    }
}
