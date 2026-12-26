use phoenix_ui_kit::a11y::A11yExt as _;
use std::{path::PathBuf, time::Duration};

use gpui::{Context, SharedString};
use phoenix_host::AppHost;
use phoenix_i18n::t;

mod buffer;
#[cfg(target_os = "linux")]
mod linux;

use buffer::ExportResult;

pub trait ClipsHost: AppHost {
    fn clips(&self) -> &Clips;
    fn clips_mut(&mut self) -> &mut Clips;
}

pub const ENABLED: &str = "clips-enabled";
pub const LENGTH: &str = "clips-length";
pub const SECONDS: [u64; 3] = [30, 60, 120];

pub use phoenix_backend::types::clips::Source;

pub fn sources() -> Result<Vec<Source>, String> {
    #[cfg(windows)]
    {
        phoenix_voice::media::desktop::Capture::list(true)
            .map(|sources| sources.into_iter().map(|(target, title, _)| Source { title, target }).collect())
            .map_err(|error| error.to_string())
    }
    #[cfg(not(windows))]
    Ok(Vec::new())
}

type Save = (PathBuf, Duration, futures::channel::oneshot::Sender<ExportResult>);

#[derive(Default)]
pub struct Clips {
    sender: Option<std::sync::mpsc::SyncSender<Save>>,
    generation: u64,
    pub choosing: bool,
    pub title: Option<String>,
    pub saving: bool,
    pub message: Option<SharedString>,
    pub last_saved: Option<PathBuf>,
}

impl Clips {
    pub fn active(&self) -> bool {
        self.sender.is_some()
    }

    pub fn stop(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.sender = None;
        self.title = None;
        self.choosing = false;
    }

    #[cfg(any(target_os = "linux", test))]
    fn begin_choosing(&mut self) -> u64 {
        self.stop();
        self.choosing = true;
        self.generation
    }

    #[cfg(any(target_os = "linux", test))]
    fn chosen(&mut self, generation: u64) -> bool {
        let wanted = self.choosing && self.generation == generation;
        if wanted {
            self.choosing = false;
        }
        wanted
    }
}

pub fn folder<H: AppHost>(app: &H) -> PathBuf {
    app.local_prefs()
        .clips_directory
        .clone()
        .unwrap_or_else(|| phoenix_base::paths::downloads_dir().join("Phoenix Clips"))
}

pub fn start<H: ClipsHost>(app: &mut H, source: Source, cx: &mut Context<H>) {
    if !app.local_prefs().flag(ENABLED, false) || !cfg!(windows) {
        return;
    }
    let title = source.title.clone();
    launch(app, title, move |messages| {
        #[cfg(windows)]
        let result = windows_capture::capture(source, messages);
        #[cfg(not(windows))]
        let result = {
            let _ = (source, messages);
            Ok::<(), String>(())
        };
        result
    }, cx);
}

#[cfg(target_os = "linux")]
pub fn choose<H: ClipsHost>(app: &mut H, cx: &mut Context<H>) {
    if !app.local_prefs().flag(ENABLED, false) {
        return;
    }
    let generation = app.clips_mut().begin_choosing();
    app.clips_mut().message = None;
    let (picked, choice) = futures::channel::oneshot::channel();
    phoenix_voice::screencast::pick(phoenix_voice::screencast::Kind::Any, move |result| {
        let _ = picked.send(result);
    });
    cx.spawn(async move |app, cx| {
        let Ok(result) = choice.await else { return };
        let _ = app.update(cx, |a, cx| {
            if !a.clips_mut().chosen(generation) || !a.local_prefs().flag(ENABLED, false) {
                return;
            }
            match result {
                Ok(picked) => {
                    let size = linux::frame_size(picked.size);
                    let input = phoenix_voice::media::camera::Input::PipeWire { fd: picked.fd, node: picked.node };
                    let session = picked.session;
                    launch(a, t!("game.clips.shared_source").to_string(), move |messages| linux::capture(input, size, Some(session), messages), cx);
                }
                Err(error) => a.clips_mut().message = Some(format!("{} {error}", t!("game.clips.failed")).into()),
            }
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

fn launch<H: ClipsHost>(
    app: &mut H,
    title: String,
    job: impl FnOnce(std::sync::mpsc::Receiver<Save>) -> Result<(), String> + Send + 'static,
    cx: &mut Context<H>,
) {
    app.clips_mut().stop();
    let generation = app.clips_mut().generation;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let (finished, completion) = futures::channel::oneshot::channel();
    app.clips_mut().title = Some(title);
    app.clips_mut().message = None;
    app.clips_mut().sender = Some(tx);
    if std::thread::Builder::new()
        .name("phoenix-clips".into())
        .spawn(move || {
            let _ = finished.send(job(rx));
        })
        .is_err()
    {
        app.clips_mut().stop();
        app.clips_mut().message = Some(t!("game.clips.failed"));
        cx.notify();
        return;
    }
    cx.spawn(async move |app, cx| {
        let result = completion.await;
        let _ = app.update(cx, |a, cx| {
            if a.clips().generation != generation {
                return;
            }
            a.clips_mut().stop();
            a.clips_mut().message = Some(match result {
                Ok(Err(error)) => format!("{} {error}", t!("game.clips.failed")).into(),
                _ => t!("game.clips.stopped"),
            });
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

pub fn stop<H: ClipsHost>(app: &mut H, cx: &mut Context<H>) {
    app.clips_mut().stop();
    app.clips_mut().message = Some(t!("game.clips.stopped"));
    cx.notify();
}

pub fn activity<H: ClipsHost>(app: &H, cx: &mut Context<H>) -> impl gpui::IntoElement {
    use phoenix_theme::{c, generated::idx, tok, z};
    use phoenix_ui_kit::{
        controls::{self, BtnKind},
        icon::{Icon, icon},
        tooltip::Tipped as _,
    };
    use gpui::{ParentElement, Styled, div, prelude::*};

    let label = app.clips().title.clone().unwrap_or_default();
    div()
        .flex()
        .items_center()
        .gap(z(6.))
        .p(z(8.))
        .border_b_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .child(div().size(z(7.)).flex_none().rounded_full().bg(c(tok(idx::TEXT_FEEDBACK_CRITICAL))))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(z(12.))
                .child(label),
        )
        .when(!app.clips().saving, |d| {
            d.child(
                controls::button_sm("game-clip-save-sidebar", t!("game.clips"), BtnKind::Secondary)
                    .on_click(cx.listener(|a: &mut H, _, _, cx| save(a, cx)))
                    .tip(t!("game.clips.save")),
            )
        })
        .child(
            div()
                .id("game-clip-stop-sidebar")
                .flex_none()
                .cursor_pointer()
                .p(z(4.))
                .a11y_button(|| t!("game.clips.stop"))
                .on_click(cx.listener(|a: &mut H, _, _, cx| stop(a, cx)))
                .tip(t!("game.clips.stop"))
                .child(icon(Icon::Close, 16., c(tok(idx::TEXT_MUTED)))),
        )
}

pub fn save<H: ClipsHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(sender) = app.clips().sender.as_ref().filter(|_| !app.clips().saving) else {
        return;
    };
    let (response, result) = futures::channel::oneshot::channel();
    let length = SECONDS[app.local_prefs().pick(LENGTH, 0).min(SECONDS.len() - 1)];
    if sender.try_send((folder(app), Duration::from_secs(length), response)).is_err() {
        return;
    }
    app.clips_mut().saving = true;
    app.clips_mut().message = Some(t!("game.clips.saving"));
    cx.spawn(async move |app, cx| {
        let result = result.await;
        let _ = app.update(cx, |a, cx| {
            a.clips_mut().saving = false;
            let message = match result {
                Ok(Ok(path)) => {
                    a.clips_mut().last_saved = Some(path);
                    t!("game.clips.saved")
                }
                Ok(Err(error)) => format!("{} {error}", t!("game.clips.failed")).into(),
                Err(_) => t!("game.clips.stopped"),
            };
            a.clips_mut().message = Some(message.clone());
            a.toast(message, cx);
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

#[cfg(windows)]
mod windows_capture {
    use std::{
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
        time::{Duration, Instant},
    };

    use phoenix_voice::{
        codec::{Codec, VideoEncoderConfig},
        media::{
            VideoEncoder, VideoFrame,
            desktop::{Capture, Target},
            ffmpeg::FfmpegH264,
        },
    };

    use super::{Save, Source, buffer::Buffer};

    const FPS: u32 = 24;

    type Latest = Arc<Mutex<Option<Result<Arc<[u8]>, String>>>>;

    struct FramePump {
        stop: Arc<AtomicBool>,
        latest: Latest,
    }

    impl FramePump {
        fn start(target: Target, width: u32, height: u32, period: Duration) -> Result<Self, String> {
            let pump = Self {
                stop: Arc::new(AtomicBool::new(false)),
                latest: Arc::new(Mutex::new(None)),
            };
            let stop = pump.stop.clone();
            let latest = pump.latest.clone();
            std::thread::Builder::new()
                .name("phoenix-clip-source".into())
                .spawn(move || {
                    if let Err(error) = capture_frames(target, width, height, period, &stop, &latest)
                        && let Ok(mut latest) = latest.lock()
                    {
                        *latest = Some(Err(error));
                    }
                })
                .map_err(|e| e.to_string())?;
            Ok(pump)
        }
    }

    impl Drop for FramePump {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
        }
    }

    fn capture_frames(target: Target, width: u32, height: u32, period: Duration, stop: &AtomicBool, latest: &Latest) -> Result<(), String> {
        let source = Capture::open(target).map_err(|e| e.to_string())?;
        let mut last_frame = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            let now = Instant::now();
            if let (Capture::Window(window), Target::Window { pid, .. }) = (&source, target)
                && window.pid().ok() != Some(pid)
            {
                return Err("The selected window was closed.".into());
            }
            if let Some(data) = source.frame(width, height) {
                *latest.lock().map_err(|e| e.to_string())? = Some(Ok(data.into()));
                last_frame = now;
            } else if now.duration_since(last_frame) >= Duration::from_secs(3) {
                return Err("The selected window can no longer be captured.".into());
            }
            std::thread::sleep(period.saturating_sub(now.elapsed()));
        }
        Ok(())
    }

    pub(super) fn capture(source: Source, messages: mpsc::Receiver<Save>) -> Result<(), String> {
        let (width, height) = Capture::open(source.target)
            .map_err(|e| e.to_string())?
            .size()
            .filter(|(w, h)| *w > 0 && *h > 0)
            .ok_or("Window is unavailable.")?;
        let scale = (1280.0 / f64::from(width)).min(720.0 / f64::from(height)).min(1.0);
        let width = ((f64::from(width) * scale).round() as u32 & !1).max(2);
        let height = ((f64::from(height) * scale).round() as u32 & !1).max(2);
        let period = Duration::from_secs_f64(1.0 / f64::from(FPS));
        let pump = FramePump::start(source.target, width, height, period)?;
        let mut config = VideoEncoderConfig::new(Codec::H264, width, height, FPS, 3_000_000, true);
        config.keyframe_interval = FPS;
        let mut encoder = FfmpegH264::spawn(&config).map_err(|e| e.to_string())?;
        let mut buffer = Buffer::default();
        let start = Instant::now();
        let mut deadline = start;
        loop {
            match messages.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok((directory, length, reply)) => {
                    let clip = buffer.last(length);
                    std::thread::spawn(move || {
                        let _ = reply.send(clip.export(directory, FPS));
                    });
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            let now = Instant::now();
            deadline = (deadline + period).max(now);
            let data = pump.latest.lock().map_err(|e| e.to_string())?.clone();
            let Some(data) = data else { continue };
            let data = data?;
            let frame = VideoFrame {
                width,
                height,
                pts_us: start.elapsed().as_micros() as u64,
                data,
            };
            let Some(encoded) = encoder.encode(&frame, false).map_err(|e| e.to_string())? else {
                continue;
            };
            buffer.push(encoded.pts_us, encoded.keyframe, encoded.data);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_portal_answer_is_ignored() {
        let mut clips = Clips::default();
        let first = clips.begin_choosing();
        clips.stop();
        assert!(!clips.chosen(first));
        let second = clips.begin_choosing();
        assert!(!clips.chosen(first));
        assert!(clips.chosen(second));
        assert!(!clips.chosen(second));
    }
}
