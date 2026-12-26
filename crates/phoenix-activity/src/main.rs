use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Instant;

use phoenix_activity::protocol::{self, Budget, Command, Event};
use phoenix_activity::url::navigation_allowed;
use tao::dpi::LogicalSize;
use tao::event::{Event as LoopEvent, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::WindowBuilder;

#[cfg_attr(target_os = "linux", path = "engine_webkit.rs")]
#[cfg_attr(not(target_os = "linux"), path = "engine_wry.rs")]
mod engine;

fn emit(event: &Event) {
    let Ok(line) = serde_json::to_string(event) else { return };
    let mut out = io::stdout().lock();
    if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
        std::process::exit(0);
    }
}

fn read_commands(proxy: EventLoopProxy<Command>) {
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        while let Ok(Some(line)) = protocol::read_line(&mut input) {
            match protocol::parse_command(&line) {
                Some(command) => {
                    if proxy.send_event(command).is_err() {
                        return;
                    }
                }
                None => emit(&Event::Error { reason: "invalid command".into() }),
            }
        }
        let _ = proxy.send_event(Command::Close);
    });
}

fn secret() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn data_dir(app_id: u64) -> Result<PathBuf, String> {
    let dir = dirs::data_dir().ok_or("no data directory")?.join("phoenix").join("activities").join(app_id.to_string());
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

struct Inbox {
    app_id: u64,
    secret: String,
    budget: Budget,
}

impl Inbox {
    fn receive(&mut self, source: &str, body: &str) {
        if !navigation_allowed(self.app_id, source) {
            return;
        }
        let Some(body) = body.strip_prefix(self.secret.as_str()) else { return };
        if !self.budget.allow(Instant::now()) {
            return;
        }
        if let Some(message) = protocol::parse_rpc(body) {
            emit(&Event::Rpc { message });
        }
    }
}

fn run() -> Result<(), String> {
    let test_page = cfg!(all(debug_assertions, target_os = "linux")) && std::env::args().any(|a| a == "--test-page");
    let first = protocol::read_line(&mut io::stdin().lock()).map_err(|e| e.to_string())?;
    let Some(first) = first else { return Ok(()) };
    let Some(Command::Open(launch)) = protocol::parse_command(&first) else { return Err("the first command must be open".into()) };

    let event_loop = EventLoopBuilder::<Command>::with_user_event().build();
    let title = if launch.title.is_empty() { "Phoenix" } else { launch.title.as_str() };
    let window = WindowBuilder::new().with_title(title).with_inner_size(LogicalSize::new(960.0, 600.0)).build(&event_loop).map_err(|e| e.to_string())?;
    let inbox = Inbox { app_id: launch.app_id, secret: secret()?, budget: Budget::new(Instant::now()) };
    let view = engine::Engine::open(&window, &launch, &data_dir(launch.app_id)?, inbox, event_loop.create_proxy(), test_page)?;
    emit(&Event::Opened { sandboxed: cfg!(target_os = "linux") });
    read_commands(event_loop.create_proxy());

    event_loop.run(move |event, _, flow| {
        let _keep = &window;
        *flow = ControlFlow::Wait;
        match event {
            LoopEvent::UserEvent(Command::Rpc { message }) => {
                if let Ok(script) = phoenix_activity::delivery_script(&message)
                    && let Err(e) = view.eval(&script)
                {
                    emit(&Event::Error { reason: e });
                }
            }
            LoopEvent::UserEvent(Command::Close) | LoopEvent::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                emit(&Event::Closed);
                *flow = ControlFlow::Exit;
            }
            _ => {}
        }
    })
}

fn main() {
    if let Err(reason) = run() {
        emit(&Event::Error { reason });
        std::process::exit(1);
    }
}
