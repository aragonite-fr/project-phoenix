use std::hash::{BuildHasher, RandomState};
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use futures::channel::mpsc as events;
use futures::{SinkExt, StreamExt};
use gpui::{Context, SharedString};
use phoenix_activity::protocol::{self, CLOSE, Command, Event, Launch, Rpc};
use phoenix_activity::rpc::{Facts, Output, Participant, Reply, Request, Session};
use phoenix_backend::backend::{ActivityInstance, BackendError, BoxFuture};

use crate::app::PhoenixApp;
use crate::model::{ChannelKind, Id, ImageRef};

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

fn exchange(session: &mut Session, message: &Rpc) -> (Vec<Rpc>, bool) {
    let mut send = Vec::new();
    let mut close = false;
    for output in session.receive(message) {
        match output {
            Output::Send(rpc) => {
                close |= rpc.0 == CLOSE;
                send.push(rpc);
            }
            Output::Ask { id, request } => {
                let reply = match request {
                    Request::SetActivity { activity: None } => Reply::ActivitySet,
                    _ => Reply::Refused,
                };
                send.extend(session.reply(id, reply));
            }
            Output::Cancel { .. } => {}
            Output::Close => close = true,
        }
    }
    (send, close)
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
        self.activity_open(generation, program, launch, cx);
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
        self.activity_open(generation, program, launch, cx);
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
        self.activity.current = Some(Running { generation, channel, application, name, instance: None, window: None });
        generation
    }

    fn activity_open(&mut self, generation: u64, program: PathBuf, launch: BoxFuture<ActivityInstance>, cx: &mut Context<Self>) {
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
            let _ = this.update(cx, |app, cx| app.activity_show(generation, &program, instance, ticket, cx));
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
            let superseded = self.activity.current.as_ref().is_some_and(|r| r.application == application);
            if !superseded {
                self.activity_detach(self.activity_leaving(application, location, instance_id), cx);
            }
            return;
        };
        running.instance = Some((location.clone(), instance_id.clone()));
        let (channel, name) = (running.channel, running.name.clone());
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
        let Some(window) = self.activity_current(generation).and_then(|r| r.window.as_mut()) else { return };
        match event {
            Event::Opened { sandboxed } => tracing::info!(sandboxed, "activity window opened"),
            Event::Rpc { message } => {
                let (send, close) = exchange(&mut window.session, &message);
                for message in send {
                    let _ = window.commands.send(Command::Rpc { message });
                }
                if close {
                    self.activity_stop(cx);
                }
            }
            Event::Closed => self.activity_stop(cx),
            Event::Error { reason } => {
                tracing::warn!(%reason, "activity window error");
                self.parity_toast(crate::t!("activity.window_error", reason = reason), cx);
            }
        }
    }

    fn activity_gone(&mut self, generation: u64, cx: &mut Context<Self>) {
        if self.activity_current(generation).is_none() {
            return;
        }
        self.activity_stop(cx);
        self.parity_toast(crate::t!("activity.window_stopped"), cx);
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

    fn activity_facts(&self, channel: Id, name: &str, users: &[u64]) -> Facts {
        let guild = self.channel_guild(channel);
        let found = self.channels.get(&channel);
        Facts {
            user: self.activity_participant(guild, self.me.id).unwrap_or_default(),
            participants: self.activity_participants(guild, users),
            app_name: name.to_owned(),
            channel_name: found.map(|c| c.name.to_string()),
            channel_type: match found.map(|c| c.kind) {
                _ if guild.is_none() => 1,
                Some(ChannelKind::Stage) => 13,
                _ => 2,
            },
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
    fn consent_requests_are_refused_and_a_refused_handshake_closes() {
        let mut ready = session();
        let (send, close) = exchange(&mut ready, &message(r#"[0,{"v":1,"client_id":"42","frame_id":"f"}]"#));
        assert!(send.len() == 1 && !close);
        for frame in [
            r#"[1,{"cmd":"AUTHENTICATE","args":{"access_token":"t"},"nonce":"a"}]"#,
            r#"[1,{"cmd":"OPEN_EXTERNAL_LINK","args":{"url":"https://example.com/"},"nonce":"b"}]"#,
            r#"[1,{"cmd":"SET_ACTIVITY","args":{"activity":{"details":"d"}},"nonce":"c"}]"#,
        ] {
            let (send, close) = exchange(&mut ready, &message(frame));
            assert_eq!((send[0].1["evt"].as_str(), close), (Some("ERROR"), false), "{frame}");
        }
        let (send, _) = exchange(&mut ready, &message(r#"[1,{"cmd":"SET_ACTIVITY","args":{"activity":null},"nonce":"d"}]"#));
        assert!(send[0].1["evt"].is_null());
        let (send, close) = exchange(&mut session(), &message(r#"[0,{"v":1,"client_id":"43","frame_id":"f"}]"#));
        assert!(send[0].0 == CLOSE && close);
    }
}
