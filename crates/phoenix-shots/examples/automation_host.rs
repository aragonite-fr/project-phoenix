#[cfg(unix)]
#[path = "common/test_account.rs"]
mod test_account;

#[cfg(unix)]
mod imp {
    use std::{cell::RefCell, io::Cursor, rc::Rc, sync::Arc, time::Duration};

    use base64::Engine;
    use gpui::{AnyWindowHandle, AppContext, Entity, HeadlessAppContext, px, size};
    use gpui_component::Root;
    use phoenix_api::rest::agent_scope::{CHANNELS_ENV, channels};
    use phoenix_app::automation::{tools, transport};
    use phoenix_app::backend::Backend;
    use phoenix_app::discord_backend::DiscordBackend;
    use phoenix_app::{app::PhoenixApp, assets::Assets, mock::MockBackend};
    use serde_json::{Value, json};

    const FONTS: [&str; 6] = [
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Medium.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Italic.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ];

    const QA_ENV: &str = "PHX_QA_REAL";
    const QA_NAME: &str = "qa";

    fn qa_mode() -> bool {
        std::env::var_os(QA_ENV).is_some_and(|v| v == "1")
    }

    fn idle_limit() -> Duration {
        Duration::from_secs(std::env::var("PHX_QA_IDLE").ok().and_then(|v| v.parse().ok()).unwrap_or(600))
    }

    thread_local! {
        static CLOCK: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    }

    fn sync_clock(cx: &HeadlessAppContext) {
        let now = std::time::Instant::now();
        let prev = CLOCK.with(|c| c.replace(Some(now))).unwrap_or(now);
        cx.advance_clock(now - prev);
    }

    fn settle(cx: &mut HeadlessAppContext, budget: Duration) {
        let t0 = std::time::Instant::now();
        sync_clock(cx);
        cx.run_until_parked();
        while cx.background_executor().tick() && t0.elapsed() < budget {}
    }

    fn frame(cx: &mut HeadlessAppContext, win: AnyWindowHandle) {
        let _ = cx.update_window(win, |_, window, _| window.refresh());
        cx.simulate_frame_request(win);
        settle(cx, Duration::from_millis(300));
    }

    fn pump(cx: &mut HeadlessAppContext, win: AnyWindowHandle, n: usize) {
        for _ in 0..n {
            std::thread::sleep(Duration::from_millis(40));
            frame(cx, win);
        }
    }

    fn dim(key: &str, default: f32) -> f32 {
        std::env::var(key).ok().and_then(|v| v.parse::<f32>().ok()).filter(|v| *v > 0.).unwrap_or(default)
    }

    fn screenshot(cx: &mut HeadlessAppContext, win: AnyWindowHandle, region: Option<gpui::Bounds<gpui::Pixels>>) -> anyhow::Result<Value> {
        pump(cx, win, 2);
        let img = cx.capture_screenshot(win)?;
        let scale = cx.update_window(win, |_, window, _| window.scale_factor())?;
        let vw = cx.update_window(win, |_, window, _| f32::from(window.viewport_size().width))?;
        let img = match region {
            Some(b) => {
                let scale = if vw > 0. { img.width() as f32 / vw } else { scale };
                let x = (f32::from(b.origin.x) * scale).max(0.) as u32;
                let y = (f32::from(b.origin.y) * scale).max(0.) as u32;
                let w = ((f32::from(b.size.width) * scale) as u32).min(img.width().saturating_sub(x));
                let h = ((f32::from(b.size.height) * scale) as u32).min(img.height().saturating_sub(y));
                anyhow::ensure!(w > 0 && h > 0, "the region is outside the window");
                image::imageops::crop_imm(&img, x, y, w, h).to_image()
            }
            None => img,
        };
        let mut png = Vec::new();
        img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)?;
        Ok(json!({
            "width": img.width(),
            "height": img.height(),
            "scale": scale,
            "png_base64": base64::engine::general_purpose::STANDARD.encode(png),
        }))
    }

    const LOGGED_OUT_ENV: &str = "PHX_LOGGED_OUT";

    pub fn main() -> anyhow::Result<()> {

        phoenix_shots::isolate_prefs();
        if let Ok(f) = std::env::var("RUST_LOG") {
            let _ = tracing_subscriber::fmt().with_env_filter(phoenix_app::logging::filter_from(Some(&f))).with_writer(std::io::stderr).with_ansi(false).try_init();
        }
        if std::env::var_os("PHX_CSD").is_some_and(|v| v == "1") {
            phoenix_app::ui::title_bar::FORCE_CLIENT_DECORATIONS.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        anyhow::ensure!(phoenix_app::automation::enabled(), "set {}=1 to start the automation host", phoenix_app::automation::AUTOMATION_ENV);
        let qa = qa_mode();
        let private = transport::addr_from_env();
        if std::env::var_os(transport::ADDR_ENV).is_some() {
            anyhow::ensure!(private.is_some(), "{} must be an absolute socket path", transport::ADDR_ENV);
            anyhow::ensure!(!qa, "a private instance never uses the real account, unset {QA_ENV}");
            anyhow::ensure!(std::env::var_os("PHOENIX_MOCK").is_some_and(|v| v == "1"), "a private instance needs PHOENIX_MOCK=1");
        }
        let name = if qa { QA_NAME.to_owned() } else { std::env::var("PHX_AUTOMATION_NAME").unwrap_or_else(|_| format!("demo-{}", std::process::id())) };
        if qa {
            anyhow::ensure!(channels().is_some(), "set {CHANNELS_ENV}");
            let live = transport::dir().is_some_and(|d| std::os::unix::net::UnixStream::connect(d.join(format!("{QA_NAME}.sock"))).is_ok());
            anyhow::ensure!(!live, "a qa host is already running, only one real-account instance is allowed");
            phoenix_voice::capture_guard::forbid_devices();
            phoenix_voice::capture_guard::allow_qa_node_only();
        } else {
            phoenix_voice::capture_guard::forbid_devices();
            phoenix_app::demo_account::start_offline();
        }
        let text = gpui_platform::current_platform(true).text_system();
        let mut cx = HeadlessAppContext::with_platform(text, Arc::new(Assets), gpui_platform::current_headless_renderer);
        let fonts: Vec<std::borrow::Cow<'static, [u8]>> = FONTS.iter().filter_map(|p| std::fs::read(p).ok().map(Into::into)).collect();
        let backend: Arc<dyn Backend> = if qa {
            let real = DiscordBackend::with_store(Arc::new(crate::test_account::LoadOnlyStore));
            let http = real.http_client();
            cx.update(|cx| cx.set_http_client(Arc::new(phoenix_app::media::cache::CachingHttpClient::new(http))));
            Arc::new(real)
        } else {
            Arc::new(MockBackend::new())
        };
        cx.update(|cx| {
            let _ = cx.text_system().add_fonts(fonts);
            phoenix_app::init(cx);
            if !qa {
                phoenix_app::demo_media::install(cx);
            }
        });
        let view: Rc<RefCell<Option<Entity<PhoenixApp>>>> = Rc::default();
        let slot = view.clone();
        let win: AnyWindowHandle = cx
            .open_window(size(px(dim("PHX_W", 1280.)), px(dim("PHX_H", 800.))), |window, cx| {
                let v = cx.new(|cx| PhoenixApp::new(backend, window, cx));
                *slot.borrow_mut() = Some(v.clone());
                cx.new(|cx| Root::new(v, window, cx))
            })?
            .into();
        let app = view.borrow().clone().ok_or_else(|| anyhow::anyhow!("no view"))?;
        if let Some(scale) = std::env::var("PHX_SCALE").ok().and_then(|v| v.parse::<f32>().ok()).filter(|s| *s > 0.) {
            cx.update_window(win, |_, window, _| window.set_scale_factor(scale))?;
        }
        pump(&mut cx, win, 2);
        if qa {
            let mut ready = false;
            for _ in 0..90 {
                pump(&mut cx, win, 5);
                ready = cx.update(|cx| {
                    let a = app.read(cx);
                    !a.channels.is_empty() && !a.login.busy
                });
                if ready {
                    break;
                }
            }
            anyhow::ensure!(ready, "no READY on the real account (token file unavailable?)");
        } else if std::env::var_os(LOGGED_OUT_ENV).is_some_and(|v| v == "1") {
            pump(&mut cx, win, 30);
        } else {
            cx.update_window(win, |_, window, cx| {
                app.update(cx, |a, cx| {
                    a.login.with_token = true;
                    a.login.token.update(cx, |s, cx| s.set_value("mock-token", window, cx));
                    a.submit_login(window, cx);
                });
            })?;
            pump(&mut cx, win, 30);
        }
        let mut server = match private {
            Some(path) => transport::start_at(path)?,
            None => transport::start(&name)?,
        };
        println!("automation host ready on {}", server.socket.display());
        let ctx = tools::Ctx { win, app, offline: !qa };
        let mut last = std::time::Instant::now();
        loop {
            let Some(req) = server.try_next() else {
                if qa && last.elapsed() > idle_limit() {
                    println!("qa host idle, exiting");
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(15));
                sync_clock(&cx);
                cx.run_until_parked();
                continue;
            };
            last = std::time::Instant::now();
            frame(&mut cx, win);
            if req.tool == "restart" {
                req.reply(Ok(json!({ "restarting": true })));
                std::thread::sleep(Duration::from_millis(100));
                return Ok(());
            }
            let plan = cx.update(|app| tools::plan(&ctx, &req.tool, &req.args, app));
            let reply = match plan {
                Ok(tools::Outcome::Done(v)) => {
                    pump(&mut cx, win, 3);
                    Ok(v)
                }
                Ok(tools::Outcome::Steps(steps, v)) => {
                    for step in steps {
                        cx.update(|app| tools::apply(&ctx, step, app));
                        frame(&mut cx, win);
                    }
                    pump(&mut cx, win, 4);
                    Ok(v)
                }
                Ok(tools::Outcome::Screenshot(region)) => screenshot(&mut cx, win, region).map_err(|e| e.to_string()),
                Err(e) => Err(e),
            };
            req.reply(reply);
        }
    }
}

#[cfg(unix)]
fn main() -> anyhow::Result<()> {
    phoenix_shots::isolate_prefs();
    imp::main()
}

#[cfg(not(unix))]
fn main() {
    phoenix_shots::isolate_prefs();
    eprintln!("automation_host needs a Unix socket, it is not available on this platform");
}
