use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Stdio};
#[cfg(unix)]
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::effects::Compositor;
use super::ffmpeg::FfmpegH264;
use super::testsrc::TestPattern;
use super::{EncodedVideo, VideoEncoder, VideoFrame};
use crate::codec::{Codec, VideoEncoderConfig};
use crate::{Error, Result};

pub const TEST_PATTERN: &str = "phoenix-test-pattern";

#[derive(Debug)]
pub enum Input {
    TestPattern,
    Device(String),
    #[cfg(windows)]
    Selected(super::desktop::Target),
    #[cfg(unix)]
    PipeWire { fd: std::os::fd::OwnedFd, node: u32 },
    #[cfg(unix)]
    #[doc(hidden)]
    Command(Vec<String>),
}

impl PartialEq for Input {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::TestPattern, Self::TestPattern) => true,
            (Self::Device(a), Self::Device(b)) => a == b,
            #[cfg(windows)]
            (Self::Selected(a), Self::Selected(b)) => a == b,
            #[cfg(unix)]
            (Self::PipeWire { node: a, .. }, Self::PipeWire { node: b, .. }) => a == b,
            #[cfg(unix)]
            (Self::Command(a), Self::Command(b)) => a == b,
            _ => false,
        }
    }
}

impl Input {
    pub fn from_name(name: Option<&str>) -> Self {
        match name {
            Some(TEST_PATTERN) => Self::TestPattern,
            #[cfg(windows)]
            other => Self::Device(other.map(str::to_owned).unwrap_or_default()),
            #[cfg(not(windows))]
            Some(d) if d.starts_with("/dev/video") => Self::Device(d.to_owned()),
            #[cfg(target_os = "linux")]
            other => {
                let sysfs = std::path::Path::new(V4L2_SYSFS);
                Self::Device(other.and_then(|l| v4l2_node(sysfs, l)).or_else(|| v4l2_default(sysfs)).unwrap_or_else(|| "/dev/video0".into()))
            }
            #[cfg(all(not(windows), not(target_os = "linux")))]
            _ => Self::Device("/dev/video0".into()),
        }
    }

    fn reads_device(&self) -> bool {
        #[cfg(windows)]
        if matches!(self, Self::Selected(_)) {
            return false;
        }
        !matches!(self, Self::TestPattern)
    }
}

#[cfg(target_os = "linux")]
pub const V4L2_SYSFS: &str = "/sys/class/video4linux";

#[cfg(target_os = "linux")]
fn v4l2_capture_nodes(sysfs: &std::path::Path) -> Vec<(bool, u32, String)> {
    let mut nodes: Vec<(bool, u32, String)> = std::fs::read_dir(sysfs)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n: u32 = e.file_name().to_str()?.strip_prefix("video")?.parse().ok()?;
            let index = std::fs::read_to_string(e.path().join("index")).ok().and_then(|s| s.trim().parse::<u32>().ok()).unwrap_or(0);
            let name = std::fs::read_to_string(e.path().join("name")).ok()?.trim().to_string();
            let virtual_node = !e.path().join("device").exists();
            let idle_loopback = std::fs::read_to_string(e.path().join("state")).is_ok_and(|s| s.trim() != "capture");
            (index == 0 && !idle_loopback).then_some((virtual_node, n, name))
        })
        .collect();
    nodes.sort();
    nodes
}

#[cfg(target_os = "linux")]
pub fn v4l2_cameras(sysfs: &std::path::Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, _, name) in v4l2_capture_nodes(sysfs) {
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn v4l2_default(sysfs: &std::path::Path) -> Option<String> {
    v4l2_capture_nodes(sysfs).first().map(|(_, n, _)| format!("/dev/video{n}"))
}

#[cfg(target_os = "linux")]
fn v4l2_node(sysfs: &std::path::Path, label: &str) -> Option<String> {
    std::fs::read_dir(sysfs)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let n: u32 = e.file_name().to_str()?.strip_prefix("video")?.parse().ok()?;
            let index = std::fs::read_to_string(e.path().join("index")).ok().and_then(|s| s.trim().parse::<u32>().ok()).unwrap_or(0);
            let name = std::fs::read_to_string(e.path().join("name")).ok()?;
            (index == 0 && name.trim() == label).then_some(n)
        })
        .min()
        .map(|n| format!("/dev/video{n}"))
}

#[cfg(not(windows))]
fn mjpeg_size(dev: &str, width: u32, height: u32) -> Option<String> {
    let out = super::ffmpeg::ffmpeg_command()
        .args(["-hide_banner", "-f", "v4l2", "-list_formats", "compressed", "-i", dev])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output()
        .ok()?;
    pick_mjpeg_size(&String::from_utf8_lossy(&out.stderr), width, height)
}

pub fn pick_mjpeg_size(listing: &str, width: u32, height: u32) -> Option<String> {
    let line = listing.lines().find(|l| l.contains("Compressed:") && l.contains("mjpeg"))?;
    let sizes: Vec<(u32, u32)> = line
        .rsplit(':')
        .next()?
        .split_whitespace()
        .filter_map(|t| {
            let (w, h) = t.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .collect();
    let fits = sizes.iter().filter(|&&(w, h)| w >= width && h >= height).min_by_key(|&&(w, h)| w * h);
    let (w, h) = fits.or_else(|| sizes.iter().max_by_key(|&&(w, h)| w * h))?;
    Some(format!("{w}x{h}"))
}

#[cfg(windows)]
pub fn windows_cameras() -> Vec<String> {
    let Ok(output) = super::ffmpeg::ffmpeg_command()
        .args(["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    parse_dshow_devices(&String::from_utf8_lossy(&output.stderr))
}

pub fn parse_dshow_devices(stderr: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut video_section = false;
    for line in stderr.lines() {
        let line = line.trim_end();
        if line.contains("DirectShow video devices") {
            video_section = true;
            continue;
        }
        if line.contains("DirectShow audio devices") {
            video_section = false;
            continue;
        }
        if line.contains("Alternative name") {
            continue;
        }
        let quoted = match (line.strip_suffix("\" (video)"), line.strip_suffix('"')) {
            (Some(rest), _) => rest,
            (None, Some(rest)) if video_section => rest,
            _ => continue,
        };
        let Some((_, name)) = quoted.split_once('"') else { continue };
        if !name.is_empty() && !out.iter().any(|n| n == name) {
            out.push(name.to_owned());
        }
    }
    out
}

pub type Preview = Arc<Mutex<Option<VideoFrame>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureParams {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
}

pub const KEYFRAME_MIN_INTERVAL: Duration = Duration::from_secs(1);
pub const WARMUP_KEYFRAME_AFTER: Duration = Duration::from_secs(1);

pub struct Camera {
    stop: Arc<AtomicBool>,
    keyframe: Arc<AtomicBool>,
    reconfig: Arc<Mutex<Option<CaptureParams>>>,
    thread: Option<JoinHandle<()>>,
    pub preview: Preview,
}

struct DeviceReader {
    child: Child,
    stdout: Option<std::process::ChildStdout>,
    held: Option<Held>,
}

#[cfg_attr(windows, allow(dead_code))]
struct Held {
    latest: Arc<Mutex<Latest>>,
    shown: Option<Arc<[u8]>>,
}

#[cfg_attr(windows, allow(dead_code))]
#[derive(Default)]
struct Latest {
    frame: Option<Vec<u8>>,
    ended: bool,
}

enum Grab {
    Frame(Arc<[u8]>),
    Waiting,
    Ended,
}

impl DeviceReader {
    fn open(input: &Input, width: u32, height: u32, fps: u32) -> Result<Self> {
        #[cfg(unix)]
        if let Input::PipeWire { fd, node } = input {
            return Self::pipewire(fd, *node, width, height, fps)?.hold((width * height * 4) as usize);
        }
        #[cfg(unix)]
        if let Input::Command(command) = input {
            return Self::command(command)?.hold((width * height * 4) as usize);
        }
        let mut cmd = super::ffmpeg::ffmpeg_command();
        cmd.args(["-hide_banner", "-loglevel", "error"]);
        let Input::Device(dev) = input else { return Err(Error::Encoder("invalid capture source".into())) };
        #[cfg(windows)]
        {
            let name = if dev.is_empty() { windows_cameras().into_iter().next().ok_or_else(|| Error::Encoder("no video capture device".into()))? } else { dev.clone() };
            cmd.args(["-f", "dshow", "-i", &format!("video={name}")]);
        }
        #[cfg(not(windows))]
        {
            cmd.args(["-f", "v4l2", "-framerate", &fps.to_string()]);
            if let Some(size) = mjpeg_size(dev, width, height) {
                cmd.args(["-input_format", "mjpeg", "-video_size", &size]);
            }
            cmd.args(["-i", dev]);
        }
        let fit = format!("scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height}");
        #[cfg(windows)]
        let filter = format!("fps={fps},{fit}");
        #[cfg(not(windows))]
        let filter = fit;
        let child = cmd
            .args(["-vf", &filter])
            .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Encoder(format!("ffmpeg capture: {e}")))?;
        Self::attach(child, "ffmpeg capture")
    }

    #[cfg(unix)]
    fn pipewire(fd: &std::os::fd::OwnedFd, node: u32, width: u32, height: u32, fps: u32) -> Result<Self> {
        let dup = fd.try_clone().map_err(Error::Io)?;
        let child = Command::new("gst-launch-1.0")
            .args(pipewire_args(node, width, height, fps))
            .stdin(Stdio::from(dup))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Encoder(format!("gst-launch pipewiresrc: {e}")))?;
        Self::attach(child, "pipewiresrc")
    }

    #[cfg(unix)]
    fn command(command: &[String]) -> Result<Self> {
        let (program, args) = command.split_first().ok_or_else(|| Error::Encoder("invalid capture source".into()))?;
        let child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Encoder(format!("capture command: {e}")))?;
        Self::attach(child, "capture command")
    }

    #[cfg(unix)]
    fn hold(mut self, len: usize) -> Result<Self> {
        let mut stdout = self.stdout.take().ok_or_else(|| Error::Encoder("capture stdout".into()))?;
        let latest = Arc::new(Mutex::new(Latest::default()));
        let shared = latest.clone();
        std::thread::Builder::new()
            .name("phoenix-capture-read".into())
            .spawn(move || {
                let mut buf = vec![0u8; len];
                while stdout.read_exact(&mut buf).is_ok() {
                    let Ok(mut latest) = shared.lock() else { break };
                    let spare = latest.frame.replace(buf);
                    drop(latest);
                    buf = spare.unwrap_or_else(|| vec![0u8; len]);
                }
                if let Ok(mut latest) = shared.lock() {
                    latest.ended = true;
                }
            })
            .map_err(Error::Io)?;
        self.held = Some(Held { latest, shown: None });
        Ok(self)
    }

    fn attach(mut child: Child, source: &'static str) -> Result<Self> {
        let stdout = child.stdout.take().ok_or_else(|| Error::Encoder(format!("{source} stdout")))?;
        let stderr = child.stderr.take();
        let reader = Self { child, stdout: Some(stdout), held: None };
        if let Some(stderr) = stderr {
            std::thread::Builder::new()
                .name("phoenix-capture-log".into())
                .spawn(move || drain_stderr(stderr, |line| tracing::warn!(source, "{line}")))
                .map_err(Error::Io)?;
        }
        Ok(reader)
    }

    fn frame(&mut self, len: usize) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; len];
        self.stdout.as_mut()?.read_exact(&mut buf).ok()?;
        Some(buf)
    }

    fn grab(&mut self, len: usize) -> Grab {
        let Some(held) = self.held.as_mut() else {
            return self.frame(len).map_or(Grab::Ended, |data| Grab::Frame(Arc::from(data)));
        };
        let Ok(mut latest) = held.latest.lock() else { return Grab::Ended };
        if latest.ended {
            return Grab::Ended;
        }
        let fresh = latest.frame.take();
        drop(latest);
        if let Some(data) = fresh {
            held.shown = Some(Arc::from(data));
        }
        held.shown.clone().map_or(Grab::Waiting, Grab::Frame)
    }
}

const STDERR_LINES: usize = 20;
const STDERR_LINE_BYTES: u64 = 4096;

fn drain_stderr(reader: impl Read, mut report: impl FnMut(&str)) {
    let mut reader = BufReader::new(reader);
    let mut line = Vec::new();
    let mut reported = 0;
    loop {
        line.clear();
        match reader.by_ref().take(STDERR_LINE_BYTES).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim();
        if text.is_empty() || reported > STDERR_LINES {
            continue;
        }
        report(if reported < STDERR_LINES { text } else { "further output ignored" });
        reported += 1;
    }
}

#[cfg(unix)]
fn pipewire_chain(width: u32, height: u32) -> Vec<String> {
    let caps = format!("video/x-raw,format=RGBA,width={width},height={height},pixel-aspect-ratio=1/1");
    [
        "videoconvert", "!", "videoscale", "add-borders=true", "!", &caps, "!",
        "queue", "leaky=downstream", "max-size-buffers=2", "max-size-bytes=0", "max-size-time=0", "!", "fdsink", "fd=1", "sync=false",
    ]
    .map(str::to_owned)
    .to_vec()
}

#[cfg(unix)]
fn pipewire_args(node: u32, width: u32, height: u32, fps: u32) -> Vec<String> {
    let path = format!("path={node}");
    let keepalive = format!("keepalive-time={}", (2000 / fps.max(1)).max(1));
    let mut args = ["-q", "pipewiresrc", "fd=0", &path, "do-timestamp=true", &keepalive, "always-copy=true", "!"].map(str::to_owned).to_vec();
    args.extend(pipewire_chain(width, height));
    args
}

impl Drop for DeviceReader {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Camera {
    pub fn start(
        input: Input,
        width: u32,
        height: u32,
        fps: u32,
        on_frame: impl FnMut(EncodedVideo) + Send + 'static,
    ) -> Result<Self> {
        Self::start_with(input, width, height, fps, 1_500_000, false, on_frame)
    }

    pub fn start_with(
        input: Input,
        width: u32,
        height: u32,
        fps: u32,
        bitrate: u32,
        screen: bool,
        on_frame: impl FnMut(EncodedVideo) + Send + 'static,
    ) -> Result<Self> {
        Self::start_with_factory(
            input,
            CaptureParams { width, height, fps, bitrate },
            screen,
            |cfg| Ok(Box::new(FfmpegH264::spawn(cfg)?)),
            on_frame,
        )
    }

    pub fn start_composited(
        input: Input,
        width: u32,
        height: u32,
        fps: u32,
        compositor: Compositor,
        on_frame: impl FnMut(EncodedVideo) + Send + 'static,
    ) -> Result<Self> {
        Self::start_composited_with_factory(
            input,
            CaptureParams { width, height, fps, bitrate: 1_500_000 },
            compositor,
            |cfg| Ok(Box::new(FfmpegH264::spawn(cfg)?)),
            on_frame,
        )
    }

    pub fn start_composited_with_factory<F>(
        input: Input,
        params: CaptureParams,
        compositor: Compositor,
        factory: F,
        on_frame: impl FnMut(EncodedVideo) + Send + 'static,
    ) -> Result<Self>
    where
        F: Fn(&VideoEncoderConfig) -> Result<Box<dyn VideoEncoder>> + Send + 'static,
    {
        Self::run(input, params, false, Some(compositor), factory, on_frame)
    }

    pub fn start_with_factory<F>(
        input: Input,
        params: CaptureParams,
        screen: bool,
        factory: F,
        on_frame: impl FnMut(EncodedVideo) + Send + 'static,
    ) -> Result<Self>
    where
        F: Fn(&VideoEncoderConfig) -> Result<Box<dyn VideoEncoder>> + Send + 'static,
    {
        Self::run(input, params, screen, None, factory, on_frame)
    }

    fn run<F>(
        input: Input,
        params: CaptureParams,
        screen: bool,
        mut compositor: Option<Compositor>,
        factory: F,
        mut on_frame: impl FnMut(EncodedVideo) + Send + 'static,
    ) -> Result<Self>
    where
        F: Fn(&VideoEncoderConfig) -> Result<Box<dyn VideoEncoder>> + Send + 'static,
    {
        if !crate::capture_guard::devices_allowed() {
            return Err(crate::Error::Unsupported("capture devices are forbidden in this session".into()));
        }
        let CaptureParams { width, height, fps, bitrate } = params;
        let stop = Arc::new(AtomicBool::new(false));
        let keyframe = Arc::new(AtomicBool::new(false));
        let reconfig: Arc<Mutex<Option<CaptureParams>>> = Arc::new(Mutex::new(None));
        let preview: Preview = Arc::new(Mutex::new(None));
        let cfg = VideoEncoderConfig::new(Codec::H264, width, height, fps, bitrate, screen);
        let mut enc = factory(&cfg)?;
        #[cfg(windows)]
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let needs_reader = input.reads_device();
        let initial_reader = if needs_reader { Some(DeviceReader::open(&input, width, height, fps)?) } else { None };
        let (s2, r2, p2, k2) = (stop.clone(), reconfig.clone(), preview.clone(), keyframe.clone());
        let thread = std::thread::Builder::new()
            .name("phoenix-camera".into())
            .spawn(move || {
                #[cfg(windows)]
                let selected = {
                    let source = match &input {
                        Input::Selected(id) => super::desktop::Capture::open(*id).map(Some),
                        _ => Ok(None),
                    };
                    match source {
                        Ok(handle) => {
                            let _ = ready_tx.send(Ok(()));
                            handle
                        }
                        Err(error) => {
                            let _ = ready_tx.send(Err(error));
                            return;
                        }
                    }
                };
                let mut current = params;
                let mut pattern = TestPattern::new(width, height, fps);
                let live = !matches!(input, Input::TestPattern);
                let mut device = initial_reader;
                let mut period = Duration::from_micros(1_000_000 / u64::from(fps.max(1)));
                let mut next = Instant::now();
                let mut first = true;
                let mut last_key = Instant::now();
                let mut warmup_key = true;
                let trace = std::env::var_os("PHOENIX_VOICE_TRACE").is_some();
                let mut meter = (Instant::now(), 0u32, 0u32, Duration::ZERO, 0u64, 0u32);
                let mut composing = Duration::ZERO;
                while !s2.load(Ordering::Relaxed) {
                    if let Some(target) = r2.lock().ok().and_then(|mut slot| slot.take())
                        && target != current
                    {
                        let new_cfg = VideoEncoderConfig::new(Codec::H264, target.width, target.height, target.fps, target.bitrate, screen);
                        match factory(&new_cfg) {
                            Ok(new_enc) => {
                                enc = new_enc;
                                if (target.width, target.height, target.fps) != (current.width, current.height, current.fps) {
                                    pattern = TestPattern::new(target.width, target.height, target.fps);
                                    drop(device.take());
                                    if needs_reader {
                                        device = DeviceReader::open(&input, target.width, target.height, target.fps)
                                            .inspect_err(|e| tracing::warn!(error = %e, "camera: capture reopen failed"))
                                            .ok();
                                    }
                                    period = Duration::from_micros(1_000_000 / u64::from(target.fps.max(1)));
                                }
                                current = target;
                                first = true;
                                warmup_key = true;
                            }
                            Err(e) => tracing::warn!(error = %e, "camera: reconfigure failed"),
                        }
                    }
                    let frame = match (live, device.as_mut()) {
                        (true, Some(d)) => match d.grab((current.width * current.height * 4) as usize) {
                            Grab::Frame(data) => VideoFrame { width: current.width, height: current.height, pts_us: super::clock_us(), data },
                            Grab::Waiting => {
                                std::thread::sleep(Duration::from_millis(5));
                                next = Instant::now();
                                continue;
                            }
                            Grab::Ended => {
                                let detail = if first { "no frame received" } else { "stream stopped" };
                                tracing::warn!(width = current.width, height = current.height, fps = current.fps, detail, "camera: capture source ended");
                                break;
                            }
                        },
                        #[cfg(windows)]
                        (true, None) if selected.is_some() => {
                            let Some(data) = selected.as_ref().and_then(|source| source.frame(current.width, current.height)) else {
                                std::thread::sleep(period);
                                continue;
                            };
                            VideoFrame { width: current.width, height: current.height, pts_us: super::clock_us(), data: Arc::from(data) }
                        }
                        (true, None) => break,
                        (false, _) => VideoFrame { pts_us: super::clock_us(), ..pattern.frame() },
                    };
                    let frame = match compositor.as_mut() {
                        Some(compositor) => {
                            let start = Instant::now();
                            let composed = compositor.apply(&frame);
                            composing += start.elapsed();
                            composed
                        }
                        None => frame,
                    };
                    if let Ok(mut p) = p2.lock() {
                        *p = Some(frame.clone());
                    }
                    let warmup = warmup_key && !first && last_key.elapsed() >= WARMUP_KEYFRAME_AFTER;
                    let force = first || warmup || (k2.load(Ordering::Relaxed) && last_key.elapsed() >= KEYFRAME_MIN_INTERVAL);
                    if warmup {
                        warmup_key = false;
                    }
                    if force {
                        k2.store(false, Ordering::Relaxed);
                        last_key = Instant::now();
                    }
                    let encode_start = Instant::now();
                    let mut out = match enc.encode(&frame, force) {
                        Ok(first) => first.into_iter().collect::<Vec<_>>(),
                        Err(e) => {
                            tracing::warn!(error = %e, "camera: encoder failed");
                            break;
                        }
                    };
                    out.extend(enc.drain());
                    meter.1 += 1;
                    meter.3 += encode_start.elapsed();
                    for e in out {
                        meter.2 += 1;
                        meter.4 += super::clock_us().saturating_sub(e.pts_us);
                        meter.5 = meter.5.max(u32::from(e.keyframe));
                        on_frame(e);
                    }
                    if trace && meter.0.elapsed() >= Duration::from_secs(5) {
                        let secs = meter.0.elapsed().as_secs_f64();
                        eprintln!(
                            "video-send: {}x{} target {} fps, captured {:.1} fps, sent {:.1} fps, effect {:.1} ms/frame, encode {:.1} ms/frame, capture to send {:.1} ms, keyframe {}",
                            current.width,
                            current.height,
                            current.fps,
                            f64::from(meter.1) / secs,
                            f64::from(meter.2) / secs,
                            composing.as_secs_f64() * 1000.0 / f64::from(meter.1.max(1)),
                            meter.3.as_secs_f64() * 1000.0 / f64::from(meter.1.max(1)),
                            meter.4 as f64 / 1000.0 / f64::from(meter.2.max(1)),
                            meter.5 == 1
                        );
                        meter = (Instant::now(), 0, 0, Duration::ZERO, 0, 0);
                        composing = Duration::ZERO;
                    }
                    first = false;
                    if !needs_reader || device.as_ref().is_some_and(|d| d.held.is_some()) {
                        next += period;
                        let now = Instant::now();
                        if next > now {
                            std::thread::sleep(next - now);
                        } else {
                            next = now;
                        }
                    }
                }
            })
            .map_err(Error::Io)?;
        #[cfg(windows)]
        ready_rx.recv().map_err(|e| Error::Encoder(e.to_string()))??;
        Ok(Self { stop, keyframe, reconfig, thread: Some(thread), preview })
    }

    pub fn reconfigure(&self, width: u32, height: u32, fps: u32, bitrate: u32) {
        if let Ok(mut slot) = self.reconfig.lock() {
            *slot = Some(CaptureParams { width, height, fps, bitrate });
        }
    }

    pub fn keyframe_flag(&self) -> Arc<AtomicBool> {
        self.keyframe.clone()
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_names() {
        assert_eq!(Input::from_name(Some(TEST_PATTERN)), Input::TestPattern);
        assert_eq!(Input::from_name(Some("/dev/video2")), Input::Device("/dev/video2".into()));
        #[cfg(all(not(windows), not(target_os = "linux")))]
        assert_eq!(Input::from_name(None), Input::Device("/dev/video0".into()));
        #[cfg(windows)]
        {
            assert_eq!(Input::from_name(None), Input::Device(String::new()));
            assert_eq!(Input::from_name(Some("USB Camera")), Input::Device("USB Camera".into()));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn v4l2_names_map_to_their_capture_node() {
        let root = std::env::temp_dir().join(format!("phoenix-v4l2-{}", std::process::id()));
        for (node, name, index) in [("video0", "Integrated Camera", 0), ("video1", "Integrated Camera", 1), ("video2", "USB Camera", 0), ("video3", "USB Camera", 1)] {
            let dir = root.join(node);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("name"), format!("{name}\n")).unwrap();
            std::fs::write(dir.join("index"), format!("{index}\n")).unwrap();
        }
        assert_eq!(v4l2_node(&root, "USB Camera").as_deref(), Some("/dev/video2"));
        assert_eq!(v4l2_node(&root, "Integrated Camera").as_deref(), Some("/dev/video0"));
        assert_eq!(v4l2_node(&root, "Missing"), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn real_cameras_come_before_loopback_nodes() {
        let root = std::env::temp_dir().join(format!("phoenix-v4l2-order-{}", std::process::id()));
        for (node, name, index, physical) in [("video0", "OBS Virtual Camera", 0, false), ("video1", "USB Camera", 0, true), ("video2", "USB Camera", 1, true)] {
            let dir = root.join(node);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("name"), format!("{name}\n")).unwrap();
            std::fs::write(dir.join("index"), format!("{index}\n")).unwrap();
            if physical {
                std::fs::create_dir_all(dir.join("device")).unwrap();
            }
        }
        assert_eq!(v4l2_cameras(&root), vec!["USB Camera", "OBS Virtual Camera"]);
        assert_eq!(v4l2_default(&root).as_deref(), Some("/dev/video1"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn mjpeg_size_prefers_the_smallest_mode_covering_the_target() {
        let l = "[in#0 @ 0x5] Compressed:       mjpeg :          Motion-JPEG : 1280x720 320x240 640x360 640x480 1920x1080";
        assert_eq!(pick_mjpeg_size(l, 640, 360).as_deref(), Some("640x360"));
        assert_eq!(pick_mjpeg_size(l, 1280, 720).as_deref(), Some("1280x720"));
        assert_eq!(pick_mjpeg_size(l, 3840, 2160).as_deref(), Some("1920x1080"));
        assert_eq!(pick_mjpeg_size("[in#0] Raw: yuyv422 : 640x480", 640, 480), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn idle_loopback_nodes_are_hidden_until_a_producer_starts() {
        let root = std::env::temp_dir().join(format!("phx-v4l2-loop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (node, name, state) in [("video0", "OBS Virtual Camera", Some("output")), ("video1", "USB Camera", None)] {
            let d = root.join(node);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("name"), format!("{name}\n")).unwrap();
            std::fs::write(d.join("index"), "0\n").unwrap();
            if let Some(s) = state {
                std::fs::write(d.join("state"), format!("{s}\n")).unwrap();
            } else {
                std::fs::create_dir_all(d.join("device")).unwrap();
            }
        }
        assert_eq!(v4l2_cameras(&root), vec!["USB Camera"]);
        std::fs::write(root.join("video0/state"), "capture\n").unwrap();
        assert_eq!(v4l2_cameras(&root), vec!["USB Camera", "OBS Virtual Camera"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn dshow_device_lists_keep_video_inputs_only() {
        let modern = "[dshow @ 000001] \"Integrated Camera\" (video)\n[dshow @ 000001]   Alternative name \"@device_pnp_\\\\?\\usb\"\n[dshow @ 000001] \"Microphone (Realtek)\" (audio)\n[dshow @ 000001] \"OBS Virtual Camera\" (video)\n";
        assert_eq!(parse_dshow_devices(modern), vec!["Integrated Camera", "OBS Virtual Camera"]);
        let legacy = "[dshow @ 01] DirectShow video devices (some may be both video and audio devices)\n[dshow @ 01]  \"USB2.0 HD UVC WebCam\"\n[dshow @ 01]     Alternative name \"@device_pnp_x\"\n[dshow @ 01] DirectShow audio devices\n[dshow @ 01]  \"Microphone\"\n";
        assert_eq!(parse_dshow_devices(legacy), vec!["USB2.0 HD UVC WebCam"]);
    }

    #[test]
    fn hot_reconfigure_recreates_encoder_and_forces_keyframe() {
        struct FakeEncoder {
            log: Arc<Mutex<Vec<(u32, u32, bool)>>>,
        }
        impl VideoEncoder for FakeEncoder {
            fn codec(&self) -> Codec {
                Codec::H264
            }
            fn encode(&mut self, frame: &VideoFrame, force_keyframe: bool) -> Result<Option<EncodedVideo>> {
                self.log.lock().unwrap().push((frame.width, frame.height, force_keyframe));
                Ok(Some(EncodedVideo { codec: Codec::H264, keyframe: force_keyframe, data: vec![0, 0, 0, 1, 0x65], pts_us: frame.pts_us }))
            }
            fn set_bitrate(&mut self, _bps: u32) -> Result<()> {
                Ok(())
            }
        }

        type Log<T> = Arc<Mutex<Vec<T>>>;
        let configs: Log<(u32, u32, u32, u32)> = Arc::new(Mutex::new(Vec::new()));
        let frames: Arc<Mutex<Vec<(u32, u32, bool)>>> = Arc::new(Mutex::new(Vec::new()));
        let (c2, f2) = (configs.clone(), frames.clone());
        let cam = Camera::start_with_factory(
            Input::TestPattern,
            CaptureParams { width: 640, height: 360, fps: 60, bitrate: 1_500_000 },
            true,
            move |cfg| {
                c2.lock().unwrap().push((cfg.width, cfg.height, cfg.fps, cfg.bitrate_bps));
                Ok(Box::new(FakeEncoder { log: f2.clone() }))
            },
            |_| {},
        )
        .unwrap();

        let deadline = Instant::now() + Duration::from_secs(2);
        while frames.lock().unwrap().is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!frames.lock().unwrap().is_empty());

        cam.reconfigure(1280, 720, 60, 4_500_000);
        let deadline = Instant::now() + Duration::from_secs(2);
        while !frames.lock().unwrap().iter().any(|&(w, h, _)| (w, h) == (1280, 720)) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }

        cam.reconfigure(1280, 720, 60, 4_500_000);
        std::thread::sleep(Duration::from_millis(40));
        cam.stop();

        let cfgs = configs.lock().unwrap().clone();
        assert_eq!(cfgs, vec![(640, 360, 60, 1_500_000), (1280, 720, 60, 4_500_000)]);
        let fl = frames.lock().unwrap();
        let first_new = fl.iter().find(|&&(w, h, _)| (w, h) == (1280, 720)).copied();
        assert_eq!(first_new, Some((1280, 720, true)));
    }

    #[test]
    fn preview_and_encoder_only_see_the_composed_image() {
        use crate::media::effects::{Effect, tests::LeftHalf};
        struct Frames(Arc<Mutex<Vec<VideoFrame>>>);
        impl VideoEncoder for Frames {
            fn codec(&self) -> Codec {
                Codec::H264
            }
            fn encode(&mut self, frame: &VideoFrame, _: bool) -> Result<Option<EncodedVideo>> {
                self.0.lock().unwrap().push(frame.clone());
                Ok(None)
            }
            fn set_bitrate(&mut self, _bps: u32) -> Result<()> {
                Ok(())
            }
        }
        let green: Arc<[u8]> = [0, 255, 0, 255].repeat(4).into();
        let handle = Arc::new(Mutex::new(Effect::Image(Arc::new(VideoFrame { width: 2, height: 2, pts_us: 0, data: green }))));
        let log = Arc::new(Mutex::new(Vec::new()));
        let l2 = log.clone();
        let cam = Camera::start_composited_with_factory(
            Input::TestPattern,
            CaptureParams { width: 64, height: 36, fps: 50, bitrate: 500_000 },
            Compositor::with_loader(handle, Box::new(|| Ok(Box::new(LeftHalf)))),
            move |_| Ok(Box::new(Frames(l2.clone()))),
            |_| {},
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while log.lock().unwrap().len() < 3 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let preview = cam.preview.clone();
        cam.stop();
        let shown = preview.lock().unwrap().clone().unwrap();
        let sent = log.lock().unwrap().clone();
        let original = TestPattern::new(64, 36, 50).frame();
        assert_eq!(shown.data, sent.last().unwrap().data);
        for frame in &sent {
            for y in 0..36 {
                let row = y * 64 * 4;
                assert!(frame.data[row + 48 * 4..row + 64 * 4].as_chunks::<4>().0.iter().all(|p| *p == [0, 255, 0, 255]));
            }
        }
        assert_eq!(sent[0].data[..16 * 4], original.data[..16 * 4]);
    }

    #[test]
    fn keyframe_requests_force_a_throttled_keyframe() {
        struct Keys(Arc<Mutex<Vec<bool>>>);
        impl VideoEncoder for Keys {
            fn codec(&self) -> Codec {
                Codec::H264
            }
            fn encode(&mut self, frame: &VideoFrame, force_keyframe: bool) -> Result<Option<EncodedVideo>> {
                self.0.lock().unwrap().push(force_keyframe);
                Ok(Some(EncodedVideo { codec: Codec::H264, keyframe: force_keyframe, data: vec![0, 0, 0, 1, 0x65], pts_us: frame.pts_us }))
            }
            fn set_bitrate(&mut self, _bps: u32) -> Result<()> {
                Ok(())
            }
        }
        let log = Arc::new(Mutex::new(Vec::new()));
        let l2 = log.clone();
        let cam = Camera::start_with_factory(
            Input::TestPattern,
            CaptureParams { width: 64, height: 36, fps: 50, bitrate: 500_000 },
            true,
            move |_| Ok(Box::new(Keys(l2.clone()))),
            |_| {},
        )
        .unwrap();
        let flag = cam.keyframe_flag();
        std::thread::sleep(Duration::from_millis(200));
        flag.store(true, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(200));
        assert!(flag.load(Ordering::Relaxed), "held back until the minimum interval passes");
        let deadline = Instant::now() + KEYFRAME_MIN_INTERVAL + Duration::from_secs(2);
        while flag.load(Ordering::Relaxed) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(100));
        cam.stop();
        let keys = log.lock().unwrap().clone();
        assert!(!flag.load(Ordering::Relaxed));
        assert!(keys[0]);
        assert_eq!(keys.iter().filter(|k| **k).count(), 2);
    }

    #[test]
    fn a_second_keyframe_follows_the_start_without_any_request() {
        struct Keys(Arc<Mutex<Vec<bool>>>);
        impl VideoEncoder for Keys {
            fn codec(&self) -> Codec {
                Codec::H264
            }
            fn encode(&mut self, frame: &VideoFrame, force_keyframe: bool) -> Result<Option<EncodedVideo>> {
                self.0.lock().unwrap().push(force_keyframe);
                Ok(Some(EncodedVideo { codec: Codec::H264, keyframe: force_keyframe, data: vec![0, 0, 0, 1, 0x65], pts_us: frame.pts_us }))
            }
            fn set_bitrate(&mut self, _bps: u32) -> Result<()> {
                Ok(())
            }
        }
        let log = Arc::new(Mutex::new(Vec::new()));
        let l2 = log.clone();
        let cam = Camera::start_with_factory(
            Input::TestPattern,
            CaptureParams { width: 64, height: 36, fps: 50, bitrate: 500_000 },
            true,
            move |_| Ok(Box::new(Keys(l2.clone()))),
            |_| {},
        )
        .unwrap();
        std::thread::sleep(WARMUP_KEYFRAME_AFTER + Duration::from_millis(600));
        cam.stop();
        let keys = log.lock().unwrap().clone();
        assert!(keys[0]);
        assert_eq!(keys.iter().filter(|k| **k).count(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn pipewire_chain_accepts_a_variable_rate_source() {
        let args = pipewire_args(42, 1280, 720, 30);
        assert!(args.iter().any(|a| a == "path=42"));
        assert!(args.iter().any(|a| a == "keepalive-time=66"));
        assert!(!args.iter().any(|a| a == "videorate" || a.contains("framerate=")));
        let queue = args.iter().position(|a| a == "queue").unwrap();
        let sink = args.iter().position(|a| a == "fdsink").unwrap();
        assert!(queue < sink);
        assert_eq!(args[queue + 1], "leaky=downstream");
        assert!(pipewire_args(42, 1280, 720, 60).iter().any(|a| a == "keepalive-time=33"));
    }

    #[cfg(unix)]
    #[test]
    fn pipewire_chain_runs_in_gstreamer() {
        if Command::new("gst-launch-1.0").arg("--version").output().is_err() {
            eprintln!("gst-launch-1.0 not found, pipeline not checked");
            return;
        }
        for rate in ["0/1", "10/1"] {
            let caps = format!("video/x-raw,format=BGRx,width=1280,height=800,framerate={rate}");
            let out = Command::new("gst-launch-1.0")
                .args(["-q", "videotestsrc", "is-live=true", "num-buffers=5", "!", &caps, "!"])
                .args(pipewire_chain(320, 180))
                .output()
                .unwrap();
            assert!(out.status.success(), "{rate}: {}", String::from_utf8_lossy(&out.stderr));
            assert!(!out.stdout.is_empty(), "{rate}");
            assert_eq!(out.stdout.len() % (320 * 180 * 4), 0, "{rate}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_noisy_capture_process_does_not_block_its_frames() {
        let child = Command::new("sh")
            .args(["-c", "head -c 300000 /dev/zero >&2; printf abcd"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut reader = DeviceReader::attach(child, "test").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(reader.frame(4)));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap().as_deref(), Some(&b"abcd"[..]));
    }

    #[cfg(unix)]
    #[test]
    fn a_silent_held_source_repeats_its_last_frame_until_its_process_ends() {
        struct Seen(Arc<Mutex<Vec<(u8, u64)>>>);
        impl VideoEncoder for Seen {
            fn codec(&self) -> Codec {
                Codec::H264
            }
            fn encode(&mut self, frame: &VideoFrame, _: bool) -> Result<Option<EncodedVideo>> {
                self.0.lock().unwrap().push((frame.data[0], frame.pts_us));
                Ok(None)
            }
            fn set_bitrate(&mut self, _bps: u32) -> Result<()> {
                Ok(())
            }
        }
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let (open, ended) = std::sync::mpsc::channel::<()>();
        let script = "head -c 64 /dev/zero; sleep 1; head -c 64 /dev/zero | tr '\\000' '\\377'; sleep 1";
        let cam = Camera::start_with_factory(
            Input::Command(["sh", "-c", script].map(str::to_owned).to_vec()),
            CaptureParams { width: 4, height: 4, fps: 50, bitrate: 500_000 },
            true,
            move |_| Ok(Box::new(Seen(log.clone()))),
            move |_| {
                let _ = &open;
            },
        )
        .unwrap();
        assert_eq!(ended.recv_timeout(Duration::from_secs(30)), Err(std::sync::mpsc::RecvTimeoutError::Disconnected));
        cam.stop();
        let seen = seen.lock().unwrap();
        assert!(seen.len() > 20, "{}", seen.len());
        assert_eq!(seen.first().map(|f| f.0), Some(0));
        assert_eq!(seen.last().map(|f| f.0), Some(255));
        assert!(seen.windows(2).all(|f| f[1].1 > f[0].1));
        assert!(seen.last().unwrap().1 - seen[0].1 >= 1_800_000);
    }

    #[test]
    fn capture_errors_are_reported_with_bounds() {
        let mut input = vec![b'x'; 10_000];
        input.extend_from_slice(b"\n\n\xff broken\n");
        for i in 0..100 {
            input.extend_from_slice(format!("line {i}\n").as_bytes());
        }
        let mut cursor = std::io::Cursor::new(input);
        let mut lines = Vec::new();
        drain_stderr(&mut cursor, |l| lines.push(l.to_owned()));
        assert_eq!(lines.len(), STDERR_LINES + 1);
        assert!(lines.iter().all(|l| l.len() <= STDERR_LINE_BYTES as usize));
        assert_eq!(lines[3], "\u{fffd} broken");
        assert_eq!(lines.last().map(String::as_str), Some("further output ignored"));
        assert_eq!(cursor.position(), cursor.get_ref().len() as u64);
    }
}
