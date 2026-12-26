use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use phoenix_api::{Cache, GatewayEvent, GatewayHandle, models::Snowflake};
use phoenix_backend::backend::AppEvent;
use phoenix_model::Id;
use phoenix_voice::audio::AudioControl;
use phoenix_voice::audio::device::{AudioEngine, PlaybackSink};
use phoenix_voice::connection::{self, AudioOut, VoiceConfig, VoiceConnection, VoiceEvent};
use phoenix_voice::gateway::VoiceConnectInfo;
use tokio::sync::mpsc;

use super::{VoiceControl, VoiceStatus, VoiceUiEvent};

pub use phoenix_backend::hooks::Emit;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Target {
    guild: Option<u64>,
    channel: u64,
}

pub const STREAM_AUDIO_BIT: u64 = 1 << 63;

struct OwnStream {
    generation: u64,
    key: Option<String>,
    resolution: u32,
    fps: u32,
    rtc_server_id: Option<String>,
    conn: Option<VoiceConnection>,
    capture: Option<phoenix_voice::media::camera::Camera>,
    input: Option<phoenix_voice::media::camera::Input>,
    size: Option<(u32, u32)>,
    #[cfg(target_os = "linux")]
    portal: Option<phoenix_voice::screencast::PortalSession>,
    preview_failed: Option<std::time::Instant>,
    stats: connection::ConnStats,
    sound_source: phoenix_voice::media::soundshare::Source,
    sound: Option<phoenix_voice::media::soundshare::Source>,
    audio_tx: Option<mpsc::UnboundedSender<AudioOut>>,
    soundshare: Option<phoenix_voice::media::soundshare::Soundshare>,
}

struct Watch {
    generation: u64,
    owner: u64,
    rtc_server_id: Option<String>,
    conn: Option<VoiceConnection>,
    stats: connection::ConnStats,
    view: Option<(u32, u32)>,
    quality: Option<StreamQuality>,
    frames: std::collections::VecDeque<(std::time::Instant, u64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamQuality {
    pub height: Option<u32>,
    pub fps: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StreamMeta {
    pub viewers: Vec<u64>,
    pub paused: bool,
}

const FPS_DATAPOINTS: usize = 15;
const FPS_LONG: usize = 30;

pub fn low_fps_threshold(max_fps: u32) -> f32 {
    match max_fps {
        0..=5 => 3.,
        6..=15 => 8.,
        16..=30 => 15.,
        _ => 30.,
    }
}

fn window_fps(samples: &[(std::time::Instant, u64)]) -> Option<f32> {
    let (first, last) = (samples.first()?, samples.last()?);
    let secs = last.0.duration_since(first.0).as_secs_f32();
    (secs > 0.).then(|| last.1.saturating_sub(first.1) as f32 / secs)
}

pub fn view_low_fps(samples: &std::collections::VecDeque<(std::time::Instant, u64)>, max_fps: u32) -> bool {
    if samples.len() <= FPS_DATAPOINTS {
        return false;
    }
    let all: Vec<_> = samples.iter().copied().collect();
    let short = window_fps(&all[all.len() - FPS_DATAPOINTS - 1..]);
    let long = window_fps(&all[all.len().saturating_sub(FPS_LONG + 1)..]);
    let thr = low_fps_threshold(max_fps);
    short.is_some_and(|f| f < thr) || long.is_some_and(|f| f < thr)
}

fn stream_meta_map() -> &'static Mutex<std::collections::HashMap<String, StreamMeta>> {
    static M: OnceLock<Mutex<std::collections::HashMap<String, StreamMeta>>> = OnceLock::new();
    M.get_or_init(Default::default)
}

pub fn stream_meta(key: &str) -> Option<StreamMeta> {
    stream_meta_map().lock().get(key).cloned()
}

fn record_stream_meta(sc: &phoenix_api::gateway::events::StreamCreate) {
    let meta = StreamMeta { viewers: sc.viewer_ids.iter().map(|u| u.0).collect(), paused: sc.paused };
    stream_meta_map().lock().insert(sc.stream_key.clone(), meta);
}

pub fn stream_quality(owner: u64, me: u64) -> Option<StreamQuality> {
    let st = manager().state.lock();
    if owner == me {
        return st.own.as_ref().map(|o| StreamQuality { height: (o.resolution != 0).then_some(o.resolution), fps: o.fps });
    }
    st.watches.values().find(|w| w.owner == owner)?.quality
}

pub fn stream_view_low_fps(owner: u64) -> bool {
    let st = manager().state.lock();
    let Some(w) = st.watches.values().find(|w| w.owner == owner) else { return false };
    let paused = stream_meta_map().lock().iter().any(|(k, m)| m.paused && super::stream::parse_key(k).is_some_and(|p| p.owner == owner));
    !paused && w.quality.is_some_and(|q| view_low_fps(&w.frames, q.fps))
}

struct Running {
    conn: VoiceConnection,
    engine: Option<AudioEngine>,
    out_tx: mpsc::UnboundedSender<AudioOut>,
    sink: Arc<Mutex<Option<PlaybackSink>>>,
}

#[derive(Default)]
struct State {
    target: Option<Target>,
    session_id: Option<String>,
    server: Option<(String, String)>,
    running: Option<Running>,
    generation: u64,
    retries: u32,
    joining: bool,
    input: Option<String>,
    output: Option<String>,
    muted: bool,
    deafened: bool,
    ptt_key: Option<String>,
    global_binds: Vec<(String, String, String)>,
    camera_on: bool,
    priority: bool,
    camera_device: Option<String>,
    camera: Option<phoenix_voice::media::camera::Camera>,
    region: Option<String>,
    gw: Option<GatewayHandle>,
    emit: Option<Emit>,
    own: Option<OwnStream>,
    watches: std::collections::HashMap<String, Watch>,
    pending_watch: Option<String>,
    stream_generation: u64,
    call_view: Option<phoenix_voice::sink_wants::CallView>,
    #[cfg(target_os = "linux")]
    ptt_portal: Option<phoenix_voice::hotkey::GlobalPtt>,
    #[cfg(windows)]
    ptt_hotkey: Option<phoenix_voice::win_hotkey::Worker>,
}

pub struct VoiceManager {
    state: Mutex<State>,
    control: Arc<AudioControl>,
}

pub fn manager() -> &'static VoiceManager {
    static M: OnceLock<VoiceManager> = OnceLock::new();
    static INIT: std::sync::Once = std::sync::Once::new();
    let m = M.get_or_init(|| VoiceManager { state: Mutex::new(State::default()), control: Arc::new(AudioControl::default()) });
    INIT.call_once(|| {
        let controls = super::prefs::prefs().lock().controls();
        for c in controls {
            m.apply_control(None, c);
        }
    });
    m
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PortalState {
    #[default]
    Off,
    Pending,
    Bound(String),
    Unavailable(String),
}

#[cfg(target_os = "linux")]
pub fn configure_portal() -> bool {
    let st = manager().state.lock();
    let Some(p) = st.ptt_portal.as_ref() else { return false };
    p.configure();
    true
}

#[cfg(not(target_os = "linux"))]
pub fn configure_portal() -> bool {
    false
}

pub fn portal_state() -> &'static Mutex<PortalState> {
    static P: OnceLock<Mutex<PortalState>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(PortalState::Off))
}

fn ui(emit: &Emit, e: VoiceUiEvent) {
    emit(AppEvent::Voice(e));
}

pub const CAMERA_SIZE: (u32, u32, u32) = (1280, 720, 20);

type Decoders = std::collections::HashMap<u64, phoenix_voice::media::ffmpeg::FfmpegDecoder>;

fn remote() -> &'static Mutex<Decoders> {
    static R: OnceLock<Mutex<Decoders>> = OnceLock::new();
    R.get_or_init(Default::default)
}

pub fn remote_frame(user: u64) -> Option<phoenix_voice::media::VideoFrame> {
    let r = remote().lock();
    r.get(&user)?.latest.lock().ok()?.clone()
}

fn rotations() -> &'static Mutex<std::collections::HashMap<u64, u16>> {
    static R: OnceLock<Mutex<std::collections::HashMap<u64, u16>>> = OnceLock::new();
    R.get_or_init(Default::default)
}

pub fn remote_rotation(user: u64) -> u16 {
    rotations().lock().get(&user).copied().unwrap_or(0)
}

pub fn remote_video_active() -> bool {
    !remote().lock().is_empty() || !streams().lock().is_empty() || own_stream_active()
}

fn streams() -> &'static Mutex<Decoders> {
    static R: OnceLock<Mutex<Decoders>> = OnceLock::new();
    R.get_or_init(Default::default)
}

pub fn stream_frame(owner: u64) -> Option<phoenix_voice::media::VideoFrame> {
    let r = streams().lock();
    r.get(&owner)?.latest.lock().ok()?.clone()
}

pub fn own_stream_frame() -> Option<phoenix_voice::media::VideoFrame> {
    let st = manager().state.lock();
    let cap = st.own.as_ref()?.capture.as_ref()?;
    cap.preview.lock().ok()?.clone()
}

pub fn own_stream_active() -> bool {
    manager().state.lock().own.as_ref().is_some_and(|o| o.capture.is_some())
}

pub fn own_stream_stats() -> Option<connection::ConnStats> {
    manager().state.lock().own.as_ref().map(|o| o.stats)
}

pub fn own_stream_pending() -> bool {
    manager().state.lock().own.is_some()
}

pub fn watch_stats(key: &str) -> Option<connection::ConnStats> {
    manager().state.lock().watches.get(key).map(|w| w.stats)
}

pub fn watching(key: &str) -> bool {
    manager().state.lock().watches.contains_key(key)
}

fn push_video(map: &'static Mutex<Decoders>, user: u64, codec: phoenix_voice::codec::Codec, keyframe: bool, frame: &[u8], max: (u32, u32)) -> bool {
    use phoenix_voice::media::ffmpeg::FfmpegDecoder;
    let mut r = map.lock();
    use std::sync::atomic::{AtomicU8, Ordering};

    static SOFTWARE_ONLY: AtomicU8 = AtomicU8::new(0);
    let codec_bit = |codec: phoenix_voice::codec::Codec| 1u8 << (codec as u8);
    if let Some(d) = r.get_mut(&user) {
        let dead = !d.alive();
        if dead && d.hwaccel() {
            tracing::warn!("hardware video decoder stopped, using the software decoder");
            SOFTWARE_ONLY.fetch_or(codec_bit(d.codec()), Ordering::Relaxed);
        }
        if d.codec() != codec || dead {
            r.remove(&user);
        }
    }
    if let std::collections::hash_map::Entry::Vacant(v) = r.entry(user) {
        if !keyframe {
            return true;
        }
        let hwaccel = if SOFTWARE_ONLY.load(Ordering::Relaxed) & codec_bit(codec) == 0 {
            phoenix_voice::media::ffmpeg::decoder_hwaccel(codec)
        } else {
            None
        };
        match FfmpegDecoder::spawn_with(codec, max, hwaccel.as_deref()) {
            Ok(d) => {
                if let Some(sink) = crate::hooks::frame_sink(std::ptr::eq(map, streams()), user) {
                    d.set_sink(sink);
                }
                v.insert(d);
            }
            Err(e) => {
                tracing::warn!("video decoder unavailable: {e}");
                return false;
            }
        }
    }
    if let Some(d) = r.get_mut(&user)
        && let Err(error) = d.try_push(frame)
    {
        let decoded = d.decoded();
        let hardware = d.hwaccel();
        if hardware && decoded == 0 {
            SOFTWARE_ONLY.fetch_or(codec_bit(codec), Ordering::Relaxed);
        }
        let decoder = r.remove(&user);
        drop(r);
        tracing::warn!(?codec, %error, decoded, hardware, "video decoder reset while receiving a frame");
        drop(decoder);
        return true;
    }
    false
}

pub fn set_call_view(mut view: phoenix_voice::sink_wants::CallView) {
    view.video_disabled = super::prefs::prefs().lock().users.iter()
        .filter_map(|(&id, audio)| audio.video_disabled.then_some(id))
        .collect();
    let mut st = manager().state.lock();
    if st.call_view.as_ref() == Some(&view) {
        return;
    }
    if let Some(r) = st.running.as_ref() {
        r.conn.set_view(connection::VideoView::Call(view.clone()));
    }
    st.call_view = Some(view);
}

pub fn refresh_video_preferences() {
    let view = manager().state.lock().call_view.clone();
    set_call_view(view.unwrap_or(phoenix_voice::sink_wants::CallView { incoming_video: true, ..Default::default() }));
    let disabled = manager().state.lock().call_view.as_ref().map(|view| view.video_disabled.clone()).unwrap_or_default();
    for id in disabled {
        let decoder = remote().lock().remove(&id);
        drop(decoder);
    }
}

pub fn set_pip_view() {
    let view = manager().state.lock().call_view.clone().unwrap_or(phoenix_voice::sink_wants::CallView { incoming_video: true, ..Default::default() });
    set_call_view(phoenix_voice::sink_wants::CallView { pip: true, ..view });
}

pub fn set_stream_view(key: &str, width: u32, height: u32) {
    let mut st = manager().state.lock();
    let Some(w) = st.watches.get_mut(key) else { return };
    if w.view == Some((width, height)) {
        return;
    }
    w.view = Some((width, height));
    if let Some(c) = w.conn.as_ref() {
        c.set_view(connection::VideoView::Stream { width, height, zoom: 1.0 });
    }
}

pub fn in_call() -> bool {
    manager().state.lock().running.is_some()
}

pub fn camera_preview() -> Option<phoenix_voice::media::VideoFrame> {
    let st = manager().state.lock();
    let cam = st.camera.as_ref()?;
    cam.preview.lock().ok()?.clone()
}

pub fn camera_active() -> bool {
    manager().state.lock().camera.is_some()
}

struct PreviewOnly;

impl phoenix_voice::media::VideoEncoder for PreviewOnly {
    fn codec(&self) -> phoenix_voice::codec::Codec {
        phoenix_voice::codec::Codec::H264
    }

    fn encode(&mut self, _: &phoenix_voice::media::VideoFrame, _: bool) -> phoenix_voice::Result<Option<phoenix_voice::media::EncodedVideo>> {
        Ok(None)
    }

    fn set_bitrate(&mut self, _: u32) -> phoenix_voice::Result<()> {
        Ok(())
    }
}

enum VideoTest {
    Idle,
    Running { camera: phoenix_voice::media::camera::Camera, seen: std::time::Instant, started: std::time::Instant },
    Failed(super::MediaFailure),
}

fn video_test() -> &'static Mutex<VideoTest> {
    static T: OnceLock<Mutex<VideoTest>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(VideoTest::Idle))
}

const VIDEO_TEST_IDLE: std::time::Duration = std::time::Duration::from_millis(1500);

pub fn start_video_test() {
    let mut t = video_test().lock();
    if matches!(*t, VideoTest::Running { .. }) {
        return;
    }
    if !phoenix_voice::media::ffmpeg::available() {
        *t = VideoTest::Failed(super::MediaFailure::NoFfmpeg);
        return;
    }
    let device = super::prefs::prefs().lock().camera_device.clone();
    let input = phoenix_voice::media::camera::Input::from_name(device.as_deref());
    #[cfg(not(windows))]
    if let phoenix_voice::media::camera::Input::Device(dev) = &input
        && !std::path::Path::new(dev).exists()
    {
        *t = VideoTest::Failed(super::MediaFailure::NoDevice);
        return;
    }
    let (width, height, fps) = CAMERA_SIZE;
    let params = phoenix_voice::media::camera::CaptureParams { width, height, fps, bitrate: 0 };
    match phoenix_voice::media::camera::Camera::start_composited_with_factory(input, params, super::background::compositor(), |_| Ok(Box::new(PreviewOnly) as Box<dyn phoenix_voice::media::VideoEncoder>), |_| {}) {
        Ok(camera) => {
            let now = std::time::Instant::now();
            *t = VideoTest::Running { camera, seen: now, started: now };
            drop(t);
            watch_video_test();
        }
        Err(e) => {
            *t = VideoTest::Failed(if e.to_string().contains("no video capture device") { super::MediaFailure::NoDevice } else { super::MediaFailure::Other(e.to_string()) });
        }
    }
}

fn watch_video_test() {
    let spawned = std::thread::Builder::new().name("phoenix-video-test".into()).spawn(|| {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(250));
            let mut t = video_test().lock();
            let VideoTest::Running { camera, seen, started } = &*t else { return };
            let has_frame = camera.preview.lock().is_ok_and(|p| p.is_some());
            let next = if seen.elapsed() > VIDEO_TEST_IDLE {
                VideoTest::Idle
            } else if !has_frame && started.elapsed() > CAMERA_FIRST_FRAME {
                VideoTest::Failed(super::MediaFailure::NoDevice)
            } else {
                continue;
            };
            if let VideoTest::Running { camera, .. } = std::mem::replace(&mut *t, next) {
                std::thread::spawn(move || camera.stop());
            }
            return;
        }
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "video test watch thread");
    }
}

pub fn restart_video_test() {
    let running = {
        let mut t = video_test().lock();
        match std::mem::replace(&mut *t, VideoTest::Idle) {
            VideoTest::Running { camera, .. } => {
                std::thread::spawn(move || camera.stop());
                true
            }
            other => {
                *t = other;
                false
            }
        }
    };
    if running {
        start_video_test();
    }
}

pub fn video_test_running() -> bool {
    matches!(*video_test().lock(), VideoTest::Running { .. })
}

pub fn take_video_test_failure() -> Option<super::MediaFailure> {
    let mut t = video_test().lock();
    if !matches!(*t, VideoTest::Failed(_)) {
        return None;
    }
    match std::mem::replace(&mut *t, VideoTest::Idle) {
        VideoTest::Failed(f) => Some(f),
        _ => None,
    }
}

pub fn video_test_frame() -> Option<phoenix_voice::media::VideoFrame> {
    let mut t = video_test().lock();
    let VideoTest::Running { camera, seen, .. } = &mut *t else { return None };
    *seen = std::time::Instant::now();
    camera.preview.lock().ok()?.clone()
}

fn stop_camera(st: &mut State) {
    if let Some(c) = st.camera.take() {
        std::thread::spawn(move || c.stop());
    }
    if let Some(r) = st.running.as_ref() {
        r.conn.video(phoenix_voice::connection::VideoOut::Stop);
    }
}

fn camera_failed(st: &State, failure: super::MediaFailure) {
    tracing::warn!(?failure, "camera unavailable");
    if let Some(emit) = st.emit.as_ref() {
        ui(emit, VoiceUiEvent::CameraFailed(failure));
    }
}

fn screen_failed(st: &State, failure: super::MediaFailure) {
    tracing::warn!(?failure, "screen capture unavailable");
    if let Some(emit) = st.emit.as_ref() {
        ui(emit, VoiceUiEvent::ScreenFailed(failure));
    }
}

const CAMERA_FIRST_FRAME: std::time::Duration = std::time::Duration::from_secs(8);

fn start_camera(st: &mut State) {
    if st.camera.is_some() {
        return;
    }
    let Some(r) = st.running.as_ref() else { return };
    let conn = r.conn.clone();
    let device = st.camera_device.clone().or_else(|| super::prefs::prefs().lock().camera_device.clone());
    let input = phoenix_voice::media::camera::Input::from_name(device.as_deref());
    if !phoenix_voice::media::ffmpeg::available() {
        camera_failed(st, super::MediaFailure::NoFfmpeg);
        return;
    }
    #[cfg(not(windows))]
    if let phoenix_voice::media::camera::Input::Device(dev) = &input
        && !std::path::Path::new(dev).exists()
    {
        camera_failed(st, super::MediaFailure::NoDevice);
        return;
    }
    let (w, h, fps) = CAMERA_SIZE;
    conn.video(phoenix_voice::connection::VideoOut::Start { width: w, height: h, fps, bitrate: phoenix_voice::connection::CAMERA_MAX_BITRATE });
    let sink = conn.clone();
    match phoenix_voice::media::camera::Camera::start_composited(input, w, h, fps, super::background::compositor(), move |e| sink.video(phoenix_voice::connection::VideoOut::Frame(e))) {
        Ok(c) => {
            conn.forward_keyframe_requests(c.keyframe_flag());
            watch_first_frame(c.preview.clone());
            st.camera = Some(c);
        }
        Err(e) => {
            conn.video(phoenix_voice::connection::VideoOut::Stop);
            let failure = if e.to_string().contains("no video capture device") { super::MediaFailure::NoDevice } else { super::MediaFailure::Other(e.to_string()) };
            camera_failed(st, failure);
        }
    }
}

fn watch_first_frame(preview: phoenix_voice::media::camera::Preview) {
    let spawned = std::thread::Builder::new().name("phoenix-camera-watch".into()).spawn(move || {
        let deadline = std::time::Instant::now() + CAMERA_FIRST_FRAME;
        while std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(250));
            if preview.lock().is_ok_and(|p| p.is_some()) {
                return;
            }
        }
        let mut st = manager().state.lock();
        if !st.camera.as_ref().is_some_and(|c| Arc::ptr_eq(&c.preview, &preview)) {
            return;
        }
        st.camera_on = false;
        stop_camera(&mut st);
        if let (Some(gw), Some(t)) = (st.gw.as_ref(), st.target) {
            let _ = gw.update_voice_state_video(t.guild.map(Snowflake), Some(Snowflake(t.channel)), st.muted, st.deafened, false);
        }
        camera_failed(&st, super::MediaFailure::NoDevice);
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "camera watch thread");
    }
}

fn stop(st: &mut State) {
    st.camera_on = false;
    manager().control.clear_priority_speakers();
    remote().lock().clear();
    stop_own_stream(st, None);
    for key in st.watches.keys().cloned().collect::<Vec<_>>() {
        stop_watch(st, &key);
    }
    if let Some(c) = st.camera.take() {
        std::thread::spawn(move || c.stop());
    }
    if let Some(r) = st.running.take() {
        r.conn.close();
        if let Some(e) = r.engine {
            std::thread::spawn(move || e.stop());
        }
    }
}

fn start_engine(control: &Arc<AudioControl>, st: &State, out_tx: mpsc::UnboundedSender<AudioOut>) -> Option<AudioEngine> {
    control.reset_input_detection();
    control.set_input_watch(st.emit.clone().map(|emit| -> Arc<phoenix_voice::audio::InputWatchHook> { Arc::new(move |d| ui(&emit, VoiceUiEvent::InputDetected(d))) }));
    match AudioEngine::start(control.clone(), st.input.clone(), st.output.clone(), out_tx) {
        Ok(e) => Some(e),
        Err(e) => {
            tracing::warn!("audio devices unavailable: {e}");
            if std::env::var_os("PHOENIX_SOUND_LOG").is_some() {
                eprintln!("voice-audio: audio engine failed: {e}");
            }
            None
        }
    }
}

impl VoiceManager {
    pub fn control(&self) -> &Arc<AudioControl> {
        &self.control
    }

    pub fn join(&self, emit: &Emit, gw: &GatewayHandle, cache: &Cache, channel: Option<u64>) -> Result<(), String> {
        let mut st = self.state.lock();
        st.retries = 0;
        st.emit = Some(emit.clone());
        st.gw = Some(gw.clone());
        if channel.is_some() && st.target.map(|t| t.channel) == channel && st.running.is_some() {
            ui(emit, VoiceUiEvent::Status(VoiceStatus::Connected));
            return Ok(());
        }
        st.region = channel.and_then(|c| cache.channel(Snowflake(c))).and_then(|c| c.rtc_region.clone());
        stop(&mut st);
        let Some(ch) = channel else {
            if let Some(t) = begin_join(&mut st, None) {
                gw.update_voice_state(t.guild.map(Snowflake), None, st.muted, st.deafened).map_err(|e| e.to_string())?;
            }
            ui(emit, VoiceUiEvent::Status(VoiceStatus::Idle));
            return Ok(());
        };
        let guild = cache.channel(Snowflake(ch)).and_then(|c| c.guild_id).map(|g| g.0);
        begin_join(&mut st, Some(Target { guild, channel: ch }));
        gw.update_voice_state(guild.map(Snowflake), Some(Snowflake(ch)), st.muted, st.deafened).map_err(|e| e.to_string())?;
        ui(emit, VoiceUiEvent::Status(VoiceStatus::AwaitingEndpoint));
        Ok(())
    }

    pub fn on_gateway(&self, emit: &Emit, me: u64, ev: &GatewayEvent) {
        if std::env::var_os("PHOENIX_VOICE_TRACE").is_some() {
            match ev {
                GatewayEvent::VoiceStateUpdate(v) if v.user_id.0 == me => {
                    eprintln!("voice-trace: own voice state channel={:?} self_video={}", v.channel_id.map(|c| c.0), v.self_video)
                }
                GatewayEvent::VoiceServerUpdate(s) => eprintln!("voice-trace: server update endpoint_set={}", s.endpoint.is_some()),
                _ => {}
            }
        }
        let mut st = self.state.lock();
        st.emit = Some(emit.clone());
        match ev {
            GatewayEvent::StreamCreate(sc) => {
                record_stream_meta(sc);
                return on_stream_create(&mut st, me, sc);
            }
            GatewayEvent::StreamUpdate(sc) => return record_stream_meta(sc),
            GatewayEvent::StreamServerUpdate(su) => return on_stream_server(&mut st, me, su),
            GatewayEvent::StreamDelete(sd) => {
                stream_meta_map().lock().remove(&sd.stream_key);
                if std::env::var_os("PHOENIX_VOICE_TRACE").is_some() {
                    eprintln!("voice-trace: STREAM_DELETE key={} reason={:?}", sd.stream_key, sd.reason);
                }
                if st.own.as_ref().and_then(|o| o.key.as_deref()) == Some(sd.stream_key.as_str()) {
                    stop_own_stream(&mut st, sd.reason.clone());
                } else if st.watches.contains_key(&sd.stream_key) {
                    end_watch(&mut st, &sd.stream_key, false);
                }
                return;
            }
            _ => {}
        }
        let Some(target) = st.target else { return };
        match ev {
            GatewayEvent::VoiceStateUpdate(v) if v.user_id.0 == me => {
                let ours = own_session(&v.session_id, &phoenix_backend::session::session_id());
                let (guild, channel) = (v.guild_id.map(|g| g.0), v.channel_id.map(|c| c.0));
                let action = own_voice_state(target, st.joining, ours, guild, channel);
                if std::env::var_os("PHOENIX_VOICE_TRACE").is_some() {
                    eprintln!("voice-trace: own voice state target={} guild={guild:?} ours={ours} action={action:?}", target.channel);
                }
                let step = on_voice_state(&mut st, action, &v.session_id);
                self.apply_step(&mut st, emit, me, step);
            }
            GatewayEvent::VoiceServerUpdate(s) => {
                let running = st.running.is_some();
                let step = on_server_update(&mut st, s.guild_id.map(|g| g.0), s.channel_id.map(|c| c.0), s.endpoint.as_deref(), &s.token, running);
                if std::env::var_os("PHOENIX_VOICE_TRACE").is_some() {
                    eprintln!("voice-trace: server update target={} step={step:?}", target.channel);
                }
                self.apply_step(&mut st, emit, me, step);
            }
            _ => {}
        }
    }

    fn apply_step(&self, st: &mut State, emit: &Emit, me: u64, step: Step) {
        match step {
            Step::Nothing => {}
            Step::Start => self.try_start(st, emit, me),
            Step::Restart => {
                stop(st);
                st.generation += 1;
                self.try_start(st, emit, me);
            }
            Step::Idle => {
                stop(st);
                st.generation += 1;
                ui(emit, VoiceUiEvent::Status(VoiceStatus::Idle));
            }
            Step::AwaitEndpoint => {
                stop(st);
                ui(emit, VoiceUiEvent::Status(VoiceStatus::AwaitingEndpoint));
            }
        }
    }

    fn try_start(&self, st: &mut State, emit: &Emit, me: u64) {
        if std::env::var_os("PHOENIX_VOICE_TRACE").is_some() {
            eprintln!(
                "voice-trace: try_start target={:?} session={} server={} running={}",
                st.target.map(|t| t.channel),
                st.session_id.is_some(),
                st.server.is_some(),
                st.running.is_some()
            );
        }
        if st.running.is_some() {
            return;
        }
        let (Some(t), Some(session_id), Some((endpoint, token))) = (st.target, st.session_id.clone(), st.server.clone()) else {
            return;
        };
        let (out_tx, out_rx) = mpsc::unbounded_channel();
        let engine = start_engine(&self.control, st, out_tx.clone());
        let sink = Arc::new(Mutex::new(engine.as_ref().map(|e| e.sink())));
        let info = VoiceConnectInfo {
            endpoint,
            server_id: t.guild.unwrap_or(t.channel).to_string(),
            user_id: me.to_string(),
            session_id,
            token,
            max_dave_protocol_version: phoenix_voice::dave::MAX_PROTOCOL_VERSION,
            stream: false,
        };
        let endpoint = info.endpoint.split(':').next().unwrap_or_default().to_string();
        let s2 = sink.clone();
        let (conn, mut events) = connection::connect(
            VoiceConfig { info, channel_id: t.channel, user_id: me, persistent_key: crate::hooks::dave_key() },
            out_rx,
            Box::new(move |a| {
                if let Some(s) = s2.lock().as_ref() {
                    s.push(a);
                }
            }),
        );
        if let Some(v) = st.call_view.clone() {
            conn.set_view(connection::VideoView::Call(v));
        }
        conn.set_priority(st.priority);
        st.running = Some(Running { conn, engine, out_tx, sink });
        ui(emit, VoiceUiEvent::Status(VoiceStatus::Connecting));
        let generation = st.generation;
        let emit = emit.clone();
        tokio::spawn(async move {
            while let Some(ev) = events.recv().await {
                if manager().state.lock().generation != generation {
                    return;
                }
                if std::env::var_os("PHOENIX_VOICE_TRACE").is_some() && !matches!(ev, VoiceEvent::Video { .. } | VoiceEvent::Stats(_) | VoiceEvent::Ping(_)) {
                    eprintln!("voice-trace: {ev:?}");
                }
                let e = match ev {
                    VoiceEvent::Connected { mode, .. } => {
                        {
                            let mut st = manager().state.lock();
                            st.retries = 0;
                            if let Some(k) = st.pending_watch.take() {
                                start_watch(&mut st, k);
                            }
                        }
                        ui(&emit, VoiceUiEvent::Server { endpoint: endpoint.clone(), mode });
                        VoiceUiEvent::Status(VoiceStatus::Connected)
                    }
                    VoiceEvent::PrivacyCode(c) => VoiceUiEvent::PrivacyCode(c),
                    VoiceEvent::Stats(s) => VoiceUiEvent::Stats(s),
                    VoiceEvent::Ping(p) => VoiceUiEvent::Ping(p),
                    VoiceEvent::Speaking { user_id, speaking } => VoiceUiEvent::Speaking { user: Id(user_id), speaking },
                    VoiceEvent::SpeakingFlags { user_id, flags } => VoiceUiEvent::SpeakingFlags { user: Id(user_id), flags },
                    VoiceEvent::Clients { user_ids, connected } => VoiceUiEvent::Clients { users: user_ids.into_iter().map(Id).collect(), connected },
                    VoiceEvent::Encryption { e2ee, .. } => VoiceUiEvent::Encryption(e2ee),
                    VoiceEvent::Reconnecting => {
                        ping_on_reconnect(None);
                        VoiceUiEvent::Status(VoiceStatus::Reconnecting)
                    }
                    VoiceEvent::Video { user_id, codec, keyframe, rotation, frame } => {
                        if super::prefs::prefs().lock().user(Id(user_id)).video_disabled {
                            continue;
                        }
                        rotations().lock().insert(user_id, rotation);
                        if push_video(remote(), user_id, codec, keyframe, &frame, phoenix_voice::media::ffmpeg::CAMERA_MAX)
                            && let Some(r) = manager().state.lock().running.as_ref()
                        {
                            r.conn.request_keyframe(user_id);
                        }
                        continue;
                    }
                    VoiceEvent::VideoState { user_id, active } => {
                        if !active {
                            rotations().lock().remove(&user_id);
                            remote().lock().remove(&user_id);
                        }
                        continue;
                    }
                    VoiceEvent::VideoQuality { .. } => continue,
                    VoiceEvent::Disconnected { reason, retry } => {
                        let again = {
                            let mut st = manager().state.lock();
                            if st.generation != generation {
                                return;
                            }
                            stop(&mut st);
                            on_dropped(&mut st, retry)
                        };
                        if let Some((delay, next)) = again {
                            if std::env::var_os("PHOENIX_VOICE_TRACE").is_some() {
                                eprintln!("voice-trace: reconnecting in {}ms after: {reason}", delay.as_millis());
                            }
                            ui(&emit, VoiceUiEvent::Status(VoiceStatus::Reconnecting));
                            let emit = emit.clone();
                            tokio::spawn(async move {
                                tokio::time::sleep(delay).await;
                                let m = manager();
                                let mut st = m.state.lock();
                                if st.generation == next {
                                    m.try_start(&mut st, &emit, me);
                                }
                            });
                            return;
                        }
                        let status = VoiceStatus::from_disconnect(&reason);
                        ui(&emit, VoiceUiEvent::Error(reason));
                        VoiceUiEvent::Status(status)
                    }
                };
                ui(&emit, e);
            }
        });
    }

    pub fn apply_control(&self, gw: Option<&GatewayHandle>, c: VoiceControl) {
        let mut st = self.state.lock();
        if let Some(g) = gw {
            st.gw = Some(g.clone());
        }
        let mut resend = false;
        let mut restart = false;
        match c {
            VoiceControl::SetMute(m) => {
                st.muted = m;
                self.control.set_muted(m);
                resend = true;
            }
            VoiceControl::SetDeaf(d) => {
                st.deafened = d;
                self.control.set_deafened(d);
                resend = true;
            }
            VoiceControl::SetInputDevice(d) => {
                restart = st.input != d;
                st.input = d;
            }
            VoiceControl::SetOutputDevice(d) => {
                restart = st.output != d;
                st.output = d;
            }
            VoiceControl::SetSensitivity(t) => self.control.set_gate(t),
            VoiceControl::SetInputVolume(v) => self.control.set_input_gain(v),
            VoiceControl::SetOutputVolume(v) => self.control.set_output_gain(v),
            VoiceControl::SetUserVolume(u, v) => self.control.set_user_volume(u.0, v),
            VoiceControl::SetNoiseSuppression(v) => self.control.set_noise_suppression(v),
            VoiceControl::SetNoiseCancellation(v) => self.control.set_noise_cancellation(v),
            VoiceControl::SetVadKrisp(v) => self.control.set_vad_use_krisp(v),
            VoiceControl::SetEchoCancellation(v) => self.control.set_echo_cancellation(v),
            VoiceControl::SetAgc(v) => self.control.set_agc(v),
            VoiceControl::SetPushToTalk(v) => {
                self.control.set_push_to_talk(v);
                self.control.set_ptt_pressed(false);
            }
            VoiceControl::SetPttPressed(v) => self.control.set_ptt_pressed(v),
            VoiceControl::SetPriority(on) => {
                st.priority = on;
                if let Some(r) = st.running.as_ref() {
                    r.conn.set_priority(on);
                }
            }
            VoiceControl::SetPrioritySpeaker(u, on) => self.control.set_priority_speaker(u.0, on),
            VoiceControl::SetPttDelay(ms) => self.control.set_ptt_release_ms(ms),
            VoiceControl::SetCameraDevice(d) => {
                let changed = st.camera_device != d;
                st.camera_device = d;
                if changed && st.camera.is_some() {
                    stop_camera(&mut st);
                    start_camera(&mut st);
                    if st.camera.is_none() {
                        st.camera_on = false;
                        resend = true;
                    }
                }
            }
            VoiceControl::SetCamera(on) => {
                st.camera_on = on && st.target.is_some();
                if st.camera_on {
                    start_camera(&mut st);
                    st.camera_on = st.camera.is_some();
                } else {
                    stop_camera(&mut st);
                }
                resend = true;
            }
            VoiceControl::StartStream { source, resolution, fps, sound } => start_own_stream(&mut st, source, resolution, fps, sound),
            VoiceControl::UpdateStreamQuality { resolution, fps, sound } => update_own_stream(&mut st, resolution, fps, sound),
            VoiceControl::StopStream => stop_own_stream(&mut st, None),
            VoiceControl::WatchStream(key) => start_watch(&mut st, key),
            VoiceControl::WatchAfterJoin(key) => st.pending_watch = Some(key),
            VoiceControl::StopWatching(key) => stop_watch(&mut st, &key),
            VoiceControl::SetStreamVolume(u, v) => self.control.set_stream_volume(u.0, v),
            VoiceControl::SetStreamMute(u, m) => self.control.set_stream_muted(u.0, m),
            VoiceControl::SetPttKey(k) => {
                if st.ptt_key != k {
                    st.ptt_key = k;
                    self.bind_portal(&mut st);
                }
            }
            VoiceControl::SetGlobalKeybinds(b) => {
                if st.global_binds != b {
                    st.global_binds = b;
                    self.bind_portal(&mut st);
                }
            }
        }
        if resend
            && let (Some(gw), Some(t)) = (gw, st.target)
        {
            let _ = gw.update_voice_state_video(t.guild.map(Snowflake), Some(Snowflake(t.channel)), st.muted, st.deafened, st.camera_on);
        }
        if restart && st.running.is_some() {
            let Some(r) = st.running.as_ref() else { return };
            let out_tx = r.out_tx.clone();
            let sink = r.sink.clone();
            let old = st.running.as_mut().and_then(|r| r.engine.take());
            if let Some(e) = old {
                e.stop();
            }
            let engine = start_engine(&self.control, &st, out_tx);
            *sink.lock() = engine.as_ref().map(|e| e.sink());
            if let Some(r) = st.running.as_mut() {
                r.engine = engine;
            }
        }
    }
}

impl VoiceManager {
    #[cfg(target_os = "linux")]
    fn bind_portal(&self, st: &mut State) {
        use phoenix_voice::hotkey::{Binding, PortalStatus, SHORTCUT_ID};
        st.ptt_portal = None;
        let mut binds: Vec<Binding> = st.global_binds.iter().map(|(id, description, keystroke)| Binding { id: id.clone(), description: description.clone(), keystroke: keystroke.clone() }).collect();
        if let Some(k) = st.ptt_key.clone() {
            binds.insert(0, Binding { id: SHORTCUT_ID.into(), description: "Push to Talk".into(), keystroke: k });
        }
        let has_ptt = st.ptt_key.is_some();
        *portal_state().lock() = if has_ptt { PortalState::Pending } else { PortalState::Off };
        crate::hooks::set_portal(None);
        if binds.is_empty() {
            return;
        }
        st.ptt_portal = Some(phoenix_voice::hotkey::start(self.control.clone(), binds, crate::hooks::global_event, move |s| {
            let ptt = match &s {
                PortalStatus::Bound(list) => PortalState::Bound(list.iter().find(|(id, _)| id == SHORTCUT_ID).map(|(_, d)| d.clone()).unwrap_or_default()),
                PortalStatus::Unavailable(e) => PortalState::Unavailable(e.clone()),
            };
            if has_ptt {
                *portal_state().lock() = ptt;
            }
            crate::hooks::set_portal(match s {
                PortalStatus::Bound(list) => Some(list),
                PortalStatus::Unavailable(_) => None,
            });
        }));
    }

    #[cfg(windows)]
    fn bind_portal(&self, st: &mut State) {
        let keys: Vec<(String, String)> = st.ptt_key.iter().map(|k| ("push-to-talk".to_owned(), k.clone())).collect();
        if keys.is_empty() && st.ptt_hotkey.is_none() {
            return;
        }
        if st.ptt_hotkey.is_none() {
            let control = self.control.clone();
            st.ptt_hotkey = phoenix_voice::win_hotkey::Worker::start(move |_, down| control.set_ptt_pressed(down), |_| {}).ok();
        }
        if let Some(w) = st.ptt_hotkey.as_ref() {
            w.replace(keys);
        }
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    fn bind_portal(&self, _st: &mut State) {}
}

fn stream_ui(st: &State, e: super::StreamUiEvent) {
    if let Some(emit) = st.emit.as_ref() {
        ui(emit, VoiceUiEvent::Stream(e));
    }
}

fn start_own_stream(st: &mut State, source: super::StreamSource, resolution: u32, fps: u32, sound: bool) {
    stop_own_stream(st, None);
    let (Some(t), true) = (st.target, st.running.is_some()) else {
        stream_ui(st, super::StreamUiEvent::Failed("not connected to voice".into()));
        return;
    };
    if t.guild.is_none() {
        stream_ui(st, super::StreamUiEvent::Failed("Go Live needs a server voice channel".into()));
        return;
    }
    if !phoenix_voice::media::ffmpeg::available() {
        screen_failed(st, super::MediaFailure::NoFfmpeg);
        return;
    }
    st.stream_generation += 1;
    let generation = st.stream_generation;
    st.own = Some(OwnStream {
        generation,
        key: None,
        resolution,
        fps,
        rtc_server_id: None,
        conn: None,
        capture: None,
        input: None,
        size: None,
        #[cfg(target_os = "linux")]
        portal: None,
        preview_failed: None,
        stats: Default::default(),
        sound_source: if source == super::StreamSource::TestPattern {
            phoenix_voice::media::soundshare::Source::Tone
        } else {
            phoenix_voice::media::soundshare::Source::Monitor
        },
        sound: sound.then_some(if source == super::StreamSource::TestPattern {
            phoenix_voice::media::soundshare::Source::Tone
        } else {
            phoenix_voice::media::soundshare::Source::Monitor
        }),
        audio_tx: None,
        soundshare: None,
    });
    match source {
        #[cfg(windows)]
        super::StreamSource::Camera(name) => {
            if let Some(o) = st.own.as_mut() {
                o.input = Some(phoenix_voice::media::camera::Input::Device(name));
            }
            send_stream_create(st);
        }
        #[cfg(windows)]
        super::StreamSource::Selected { target, size } => {
            if let Some(o) = st.own.as_mut() {
                o.input = Some(phoenix_voice::media::camera::Input::Selected(target));
                o.size = size;
            }
            send_stream_create(st);
        }
        super::StreamSource::TestPattern => {
            if let Some(o) = st.own.as_mut() {
                o.input = Some(phoenix_voice::media::camera::Input::TestPattern);
            }
            send_stream_create(st);
        }
        #[cfg(target_os = "linux")]
        super::StreamSource::Portal(kind) => {
            let kind = match kind {
                super::stream::SourceKind::Screen => phoenix_voice::screencast::Kind::Screen,
                super::stream::SourceKind::Window => phoenix_voice::screencast::Kind::Window,
                super::stream::SourceKind::Any => phoenix_voice::screencast::Kind::Any,
            };
            phoenix_voice::screencast::pick(kind, move |r| {
                let mut st = manager().state.lock();
                if st.own.as_ref().map(|o| o.generation) != Some(generation) {
                    return;
                }
                match r {
                    Ok(p) => {
                        #[cfg(unix)]
                        if let Some(o) = st.own.as_mut() {
                            o.input = Some(phoenix_voice::media::camera::Input::PipeWire { fd: p.fd, node: p.node });
                            o.size = p.size;
                            o.portal = Some(p.session);
                        }
                        #[cfg(not(unix))]
                        let _ = p;
                        send_stream_create(&st);
                    }
                    Err(e) => {
                        st.own = None;
                        stream_ui(&st, super::StreamUiEvent::Failed(e));
                    }
                }
            });
        }
        #[cfg(not(target_os = "linux"))]
        super::StreamSource::Portal(_) => {
            st.own = None;
            stream_ui(st, super::StreamUiEvent::Failed("screen capture is only available on Linux".into()));
        }
    }
}

fn send_stream_create(st: &State) {
    let (Some(t), Some(gw)) = (st.target, st.gw.as_ref()) else { return };
    let Some(g) = t.guild else { return };
    if let Err(e) = gw.stream_create(Snowflake(g), Snowflake(t.channel), st.region.as_deref()) {
        stream_ui(st, super::StreamUiEvent::Failed(e.to_string()));
    }
}

fn update_own_stream(st: &mut State, resolution: u32, fps: u32, sound: bool) {
    let Some(o) = st.own.as_mut() else { return };
    let video_changed = o.resolution != resolution || o.fps != fps;
    o.resolution = resolution;
    o.fps = fps;
    if video_changed
        && let (Some(capture), Some(conn)) = (o.capture.as_ref(), o.conn.as_ref())
    {
        let (w, h) = super::stream::frame_size(resolution, o.size);
        let fps = fps.max(5);
        let bitrate = super::stream::bitrate(resolution, fps);
        capture.reconfigure(w, h, fps, bitrate);
        conn.video(phoenix_voice::connection::VideoOut::Update {
            width: w,
            height: h,
            fps,
            bitrate,
            source_resolution: resolution == 0,
        });
    }
    if sound && o.sound.is_none() {
        o.sound = Some(o.sound_source.clone());
        if o.capture.is_some()
            && let (Some(src), Some(tx)) = (o.sound.clone(), o.audio_tx.clone())
        {
            match phoenix_voice::media::soundshare::Soundshare::start(src, tx) {
                Ok(s) => o.soundshare = Some(s),
                Err(e) => tracing::warn!("stream audio unavailable: {e}"),
            }
        }
    } else if !sound && o.sound.is_some() {
        o.sound = None;
        if let Some(s) = o.soundshare.take() {
            std::thread::spawn(move || drop(s));
        }
        if let Some(tx) = o.audio_tx.as_ref() {
            let _ = tx.send(AudioOut::End);
        }
    }
}

fn stop_own_stream(st: &mut State, reason: Option<String>) {
    let Some(o) = st.own.take() else { return };
    if let (Some(k), Some(gw)) = (o.key.as_deref(), st.gw.as_ref()) {
        let _ = gw.stream_delete(k);
    }
    if let Some(c) = o.conn.as_ref() {
        c.video(phoenix_voice::connection::VideoOut::Stop);
        c.close();
    }
    if let Some(c) = o.capture {
        std::thread::spawn(move || c.stop());
    }
    if let Some(s) = o.soundshare {
        std::thread::spawn(move || drop(s));
    }
    if std::env::var_os("PHOENIX_VOICE_TRACE").is_some() {
        eprintln!("voice-trace: own stream stopped reason={reason:?}");
    }
    stream_ui(st, super::StreamUiEvent::Live(None));
}

fn on_stream_create(st: &mut State, me: u64, sc: &phoenix_api::gateway::events::StreamCreate) {
    let parsed = super::stream::parse_key(&sc.stream_key);
    if std::env::var_os("PHOENIX_VOICE_TRACE").is_some() {
        eprintln!("voice-trace: STREAM_CREATE key={} rtc_server_set={} viewers={} paused={}", sc.stream_key, sc.rtc_server_id.is_some(), sc.viewer_ids.len(), sc.paused);
    }
    if let Some(w) = st.watches.get_mut(&sc.stream_key) {
        w.rtc_server_id = sc.rtc_server_id.clone();
        return;
    }
    let target = st.target;
    if let Some(o) = st.own.as_mut()
        && parsed.is_some_and(|k| k.owner == me && Some(k.channel) == target.map(|t| t.channel))
        && o.key.as_ref().is_none_or(|k| *k == sc.stream_key)
    {
        o.key = Some(sc.stream_key.clone());
        o.rtc_server_id = sc.rtc_server_id.clone();
    }
}

fn on_stream_server(st: &mut State, me: u64, su: &phoenix_api::gateway::events::StreamServerUpdate) {
    if std::env::var_os("PHOENIX_VOICE_TRACE").is_some() {
        eprintln!("voice-trace: STREAM_SERVER_UPDATE key={} endpoint_set={}", su.stream_key, su.endpoint.is_some());
    }
    let Some(endpoint) = su.endpoint.clone() else { return };
    let Some(session_id) = st.session_id.clone().or_else(|| Some(phoenix_backend::session::session_id()).filter(|s| !s.is_empty())) else { return };
    let own = st.own.as_ref().is_some_and(|o| o.key.as_deref() == Some(su.stream_key.as_str()));
    if own {
        let Some(o) = st.own.as_mut() else { return };
        let Some(server_id) = o.rtc_server_id.clone() else { return };
        if let Some(c) = o.conn.take() {
            c.close();
        }
        let generation = o.generation;
        let info = stream_info(endpoint, server_id, me, session_id, su.token.clone());
        let (audio_tx, audio_rx) = mpsc::unbounded_channel();
        let (conn, events) = connection::connect(VoiceConfig { info, channel_id: st.target.map_or(0, |t| t.channel), user_id: me, persistent_key: crate::hooks::dave_key() }, audio_rx, Box::new(|_: connection::AudioIn| {}));
        o.conn = Some(conn);
        o.soundshare = None;
        o.audio_tx = Some(audio_tx);
        tokio::spawn(own_stream_events(generation, su.stream_key.clone(), events));
        return;
    }
    let Some(w) = st.watches.get_mut(&su.stream_key) else { return };
    let Some(server_id) = w.rtc_server_id.clone() else { return };
    if let Some(c) = w.conn.take() {
        c.close();
    }
    let owner = w.owner;
    let generation = w.generation;
    let sink = st.running.as_ref().map(|r| r.sink.clone());
    let info = stream_info(endpoint, server_id, me, session_id, su.token.clone());
    let (conn, events) = connection::connect(
        VoiceConfig { info, channel_id: super::stream::parse_key(&su.stream_key).map_or(0, |k| k.channel), user_id: me, persistent_key: crate::hooks::dave_key() },
        mpsc::unbounded_channel().1,
        Box::new(move |mut a: connection::AudioIn| {
            a.user_id = owner | STREAM_AUDIO_BIT;
            if let Some(s) = sink.as_ref().and_then(|s| s.lock().clone()) {
                s.push(a);
            }
        }),
    );
    if let Some(w) = st.watches.get_mut(&su.stream_key) {
        if let Some((width, height)) = w.view {
            conn.set_view(connection::VideoView::Stream { width, height, zoom: 1.0 });
        }
        w.conn = Some(conn);
    }
    tokio::spawn(watch_events(generation, su.stream_key.clone(), owner, events));
}

fn stream_info(endpoint: String, server_id: String, me: u64, session_id: String, token: String) -> VoiceConnectInfo {
    VoiceConnectInfo {
        endpoint,
        server_id,
        user_id: me.to_string(),
        session_id,
        token,
        max_dave_protocol_version: phoenix_voice::dave::MAX_PROTOCOL_VERSION,
        stream: true,
    }
}

fn ping_on_reconnect(stream_key: Option<&str>) {
    let Some(gw) = manager().state.lock().gw.clone() else { return };
    drop(match stream_key {
        Some(k) => gw.stream_ping(k),
        None => gw.voice_server_ping(),
    });
}

async fn own_stream_events(generation: u64, key: String, mut events: mpsc::UnboundedReceiver<VoiceEvent>) {
    while let Some(ev) = events.recv().await {
        let mut st = manager().state.lock();
        if st.own.as_ref().map(|o| o.generation) != Some(generation) {
            return;
        }
        if std::env::var_os("PHOENIX_VOICE_TRACE").is_some() && !matches!(ev, VoiceEvent::Video { .. } | VoiceEvent::Ping(_)) {
            eprintln!("voice-trace: stream(own) {ev:?}");
        }
        match ev {
            VoiceEvent::Connected { .. } => {
                start_capture(&mut st);
                if st.own.as_ref().is_some_and(|o| o.capture.is_some()) {
                    stream_ui(&st, super::StreamUiEvent::Live(Some(key.clone())));
                    let k = key.clone();
                    std::thread::Builder::new()
                        .name("phoenix-stream-preview".into())
                        .spawn(move || preview_loop(generation, k))
                        .ok();
                }
            }
            VoiceEvent::Stats(s) => {
                if let Some(o) = st.own.as_mut() {
                    o.stats = s;
                }
            }
            VoiceEvent::Reconnecting => {
                if let Some(gw) = st.gw.as_ref() {
                    drop(gw.stream_ping(&key));
                }
            }
            VoiceEvent::Disconnected { reason, .. } => {
                stop_own_stream(&mut st, Some(reason.clone()));
                stream_ui(&st, super::StreamUiEvent::Failed(reason));
                return;
            }
            _ => {}
        }
    }
}

fn start_capture(st: &mut State) {
    let Some(o) = st.own.as_mut() else { return };
    if o.capture.is_some() {
        return;
    }
    let (Some(conn), Some(input)) = (o.conn.clone(), o.input.take()) else { return };
    let (w, h) = super::stream::frame_size(o.resolution, o.size);
    let fps = o.fps.max(5);
    let bitrate = super::stream::bitrate(o.resolution, fps);
    conn.video(phoenix_voice::connection::VideoOut::Start { width: w, height: h, fps, bitrate });
    let sink = conn.clone();
    if let (Some(src), Some(tx)) = (o.sound.clone(), o.audio_tx.clone()) {
        match phoenix_voice::media::soundshare::Soundshare::start(src, tx) {
            Ok(s) => o.soundshare = Some(s),
            Err(e) => tracing::warn!("stream audio unavailable: {e}"),
        }
    }
    match phoenix_voice::media::camera::Camera::start_with(input, w, h, fps, bitrate, false, move |e| sink.video(phoenix_voice::connection::VideoOut::Frame(e))) {
        Ok(c) => {
            conn.forward_keyframe_requests(c.keyframe_flag());
            o.capture = Some(c);
        }
        Err(e) => {
            conn.video(phoenix_voice::connection::VideoOut::Stop);
            screen_failed(st, super::MediaFailure::Other(e.to_string()));
        }
    }
}

fn preview_loop(generation: u64, key: String) {
    use std::time::{Duration, Instant};
    std::thread::sleep(Duration::from_millis(super::stream::PREVIEW_FIRST_MS));
    let mut next = Instant::now();
    loop {
        let alive = |st: &State| st.own.as_ref().is_some_and(|o| o.generation == generation);
        if Instant::now() >= next && !super::stream::hide_preview() {
            let mut frame = None;
            for _ in 0..60 {
                let f = {
                    let st = manager().state.lock();
                    if !alive(&st) {
                        return;
                    }
                    st.own.as_ref().and_then(|o| o.capture.as_ref()).and_then(|c| c.preview.lock().ok()?.clone())
                };
                if let Some(f) = f.filter(|f| !super::stream::is_black(&f.data)) {
                    frame = Some(f);
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let thumb = frame.and_then(|f| super::stream::preview_jpeg(f.width, f.height, &f.data));
            let st = manager().state.lock();
            if !alive(&st) {
                return;
            }
            match thumb {
                Some(t) => {
                    stream_ui(&st, super::StreamUiEvent::Preview { key: key.clone(), thumbnail: t });
                    next = Instant::now() + Duration::from_millis(super::stream::PREVIEW_EVERY_MS);
                }
                None => next = Instant::now() + Duration::from_millis(super::stream::PREVIEW_RETRY_MS),
            }
        }
        std::thread::sleep(Duration::from_secs(1));
        let mut st = manager().state.lock();
        if !alive(&st) {
            return;
        }
        if let Some(failed) = st.own.as_mut().and_then(|o| o.preview_failed.take()) {
            next = failed + Duration::from_millis(super::stream::PREVIEW_RETRY_MS);
        }
    }
}

pub fn preview_uploaded(key: &str, ok: bool) {
    let mut st = manager().state.lock();
    if let Some(o) = st.own.as_mut().filter(|o| o.key.as_deref() == Some(key))
        && !ok
    {
        o.preview_failed = Some(std::time::Instant::now());
    }
}

fn start_watch(st: &mut State, key: String) {
    let Some(k) = super::stream::parse_key(&key) else { return };
    if st.watches.contains_key(&key) {
        return;
    }
    if st.target.is_some_and(|t| t.channel != k.channel) {
        return;
    }
    let Some(gw) = st.gw.clone() else {
        if std::env::var_os("PHOENIX_VOICE_TRACE").is_some() {
            eprintln!("voice-trace: watch {key}: no gateway");
        }
        return;
    };
    if std::env::var_os("PHOENIX_VOICE_TRACE").is_some() {
        eprintln!("voice-trace: op 20 STREAM_WATCH {key}");
    }
    st.stream_generation += 1;
    st.watches.insert(key.clone(), Watch { generation: st.stream_generation, owner: k.owner, rtc_server_id: None, conn: None, stats: Default::default(), view: None, quality: None, frames: Default::default() });
    if let Err(e) = gw.stream_watch(&key) {
        st.watches.remove(&key);
        stream_ui(st, super::StreamUiEvent::Failed(e.to_string()));
        return;
    }
    stream_ui(st, super::StreamUiEvent::Watching { key, on: true });
}

fn stop_watch(st: &mut State, key: &str) {
    end_watch(st, key, true);
}

fn end_watch(st: &mut State, key: &str, tell_server: bool) {
    let Some(w) = st.watches.remove(key) else { return };
    if tell_server && let Some(gw) = st.gw.as_ref() {
        let _ = gw.stream_delete(key);
    }
    if let Some(c) = w.conn {
        c.close();
    }
    streams().lock().remove(&w.owner);
    if let Some(s) = st.running.as_ref().and_then(|r| r.sink.lock().clone()) {
        s.remove_user(w.owner | STREAM_AUDIO_BIT);
    }
    stream_ui(st, super::StreamUiEvent::Watching { key: key.to_string(), on: false });
}

async fn watch_events(generation: u64, key: String, owner: u64, mut events: mpsc::UnboundedReceiver<VoiceEvent>) {
    while let Some(ev) = events.recv().await {
        if manager().state.lock().watches.get(&key).map(|w| w.generation) != Some(generation) {
            return;
        }
        if std::env::var_os("PHOENIX_VOICE_TRACE").is_some() && !matches!(ev, VoiceEvent::Video { .. } | VoiceEvent::Ping(_) | VoiceEvent::Stats(_)) {
            eprintln!("voice-trace: stream(watch) {ev:?}");
        }
        match ev {
            VoiceEvent::Video { codec, keyframe, frame, .. } => {
                if push_video(streams(), owner, codec, keyframe, &frame, phoenix_voice::media::ffmpeg::STREAM_MAX)
                    && let Some(c) = manager().state.lock().watches.get(&key).and_then(|w| w.conn.clone())
                {
                    c.request_keyframe(owner);
                }
            }
            VoiceEvent::Stats(s) => {
                if let Some(w) = manager().state.lock().watches.get_mut(&key) {
                    w.stats = s;
                    w.frames.push_back((std::time::Instant::now(), s.video_frames_received));
                    while w.frames.len() > FPS_LONG + 1 {
                        w.frames.pop_front();
                    }
                }
            }
            VoiceEvent::VideoQuality { user_id, quality } if user_id == owner => {
                if let Some(w) = manager().state.lock().watches.get_mut(&key) {
                    w.quality = Some(StreamQuality { height: quality.height, fps: quality.fps });
                }
            }
            VoiceEvent::VideoState { active: false, .. } => {
                streams().lock().remove(&owner);
            }
            VoiceEvent::Reconnecting => ping_on_reconnect(Some(&key)),
            VoiceEvent::Disconnected { .. } => {
                let mut st = manager().state.lock();
                stop_watch(&mut st, &key);
                return;
            }
            _ => {}
        }
    }
}

const MAX_RETRIES: u32 = 3;

fn retry_delay(retryable: bool, retries: u32) -> Option<std::time::Duration> {
    (retryable && retries < MAX_RETRIES).then(|| std::time::Duration::from_millis(1000 << retries))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OwnVoice {
    Ignore,
    Left,
    Joined(Target),
    Moved(Target),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Nothing,
    Start,
    Restart,
    Idle,
    AwaitEndpoint,
}

fn begin_join(st: &mut State, next: Option<Target>) -> Option<Target> {
    st.generation += 1;
    st.session_id = None;
    st.server = None;
    st.joining = next.is_some();
    match next {
        Some(t) => st.target.replace(t),
        None => st.target.take(),
    }
}

fn own_session(session: &str, gateway: &str) -> bool {
    session.is_empty() || gateway.is_empty() || session == gateway
}

fn on_voice_state(st: &mut State, action: OwnVoice, session: &str) -> Step {
    match action {
        OwnVoice::Ignore => Step::Nothing,
        OwnVoice::Left => {
            st.target = None;
            Step::Idle
        }
        OwnVoice::Moved(t) => {
            st.target = Some(t);
            st.joining = false;
            st.session_id = Some(session.to_owned());
            Step::Restart
        }
        OwnVoice::Joined(t) => {
            st.target = Some(t);
            st.joining = false;
            if st.session_id.as_deref() != Some(session) {
                st.session_id = Some(session.to_owned());
            }
            Step::Start
        }
    }
}

fn on_server_update(st: &mut State, guild: Option<u64>, channel: Option<u64>, endpoint: Option<&str>, token: &str, running: bool) -> Step {
    let Some(target) = st.target else { return Step::Nothing };
    let ours = match target.guild {
        Some(g) => guild == Some(g),
        None => channel == Some(target.channel) || guild.is_none(),
    };
    if !ours {
        return Step::Nothing;
    }
    match endpoint {
        Some(ep) => {
            let new = Some((ep.to_owned(), token.to_owned()));
            if st.server == new && running {
                return Step::Nothing;
            }
            st.retries = 0;
            st.server = new;
            Step::Restart
        }
        None => {
            st.server = None;
            Step::AwaitEndpoint
        }
    }
}

fn on_dropped(st: &mut State, retry: bool) -> Option<(std::time::Duration, u64)> {
    let delay = retry_delay(retry, st.retries);
    if delay.is_some() {
        st.retries += 1;
        st.generation += 1;
    }
    delay.map(|d| (d, st.generation))
}

fn own_voice_state(target: Target, joining: bool, ours: bool, guild: Option<u64>, channel: Option<u64>) -> OwnVoice {
    if !ours {
        let same = match target.guild {
            Some(g) => guild == Some(g),
            None => guild.is_none(),
        };
        return if same && channel.is_some() && !joining { OwnVoice::Left } else { OwnVoice::Ignore };
    }
    match channel {
        Some(c) if c == target.channel => OwnVoice::Joined(Target { guild: guild.or(target.guild), channel: c }),
        Some(c) if guild == target.guild && !joining => OwnVoice::Moved(Target { guild, channel: c }),
        None if guild == target.guild && !joining => OwnVoice::Left,
        _ => OwnVoice::Ignore,
    }
}

pub fn devices() -> (Vec<String>, Vec<String>) {
    (phoenix_voice::audio::device::input_devices(), phoenix_voice::audio::device::output_devices())
}

struct Hooks;

impl phoenix_backend::hooks::VoiceHooks for Hooks {
    fn on_gateway(&self, emit: &Emit, me: u64, ev: &GatewayEvent) {
        manager().on_gateway(emit, me, ev);
    }

    fn join(&self, emit: &Emit, gw: &GatewayHandle, cache: &Cache, channel: Option<u64>) -> Result<(), String> {
        manager().join(emit, gw, cache, channel)
    }

    fn apply_control(&self, gw: Option<&GatewayHandle>, control: VoiceControl) {
        manager().apply_control(gw, control);
    }
}

pub fn install_hooks() {
    phoenix_backend::hooks::install_voice(Box::new(Hooks));
}

#[cfg(any(test, feature = "testing"))]
pub mod testing {
    use phoenix_voice::codec::Codec;
    use phoenix_voice::media::ffmpeg;
    use phoenix_voice::rtp::RtpHeader;
    use phoenix_voice::video_rx::{self, Layer, VideoReceiver};
    use std::time::{Duration, Instant};

    use super::{Decoders, push_video, remote, rotations, streams};

    fn map(stream: bool) -> &'static parking_lot::Mutex<Decoders> {
        if stream { streams() } else { remote() }
    }

    pub fn ready(codec: Codec) -> bool {
        ffmpeg::available() && ffmpeg::decoder_support().codecs.contains(&codec)
    }

    pub fn inject(stream: bool, user: u64, codec: Codec, frames: &[Vec<u8>], max: (u32, u32)) -> usize {
        let map = map(stream);
        let mut rx = VideoReceiver::default();
        rx.set_layers(user, vec![Layer { ssrc: 77, rtx_ssrc: 0, quality: 100 }]);
        let now = Instant::now();
        rx.push(&RtpHeader::new(codec.payload_type(), 0, 0, 77, true), &[0x10, 0, 0, 0, 0x65], now);
        let packets = video_rx::rtp_packets(codec, frames, 77, 1, 1100).expect("packetize");
        let mut pushed = 0;
        for (h, p) in &packets {
            for f in rx.push(h, p, now) {
                let key = video_rx::is_keyframe(codec, &f.data);
                assert!(rx.accept(&f, key), "{} frame refused", codec.name());
                assert!(!push_video(map, user, codec, key, &f.data, max), "{} decoder asked for a keyframe", codec.name());
                pushed += 1;
            }
        }
        let t = Instant::now();
        while map.lock().get(&user).map_or(0, |d| d.decoded()) < pushed as u64 && t.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
        pushed
    }

    pub fn push(stream: bool, user: u64, codec: Codec, keyframe: bool, frame: &[u8], max: (u32, u32)) -> bool {
        push_video(map(stream), user, codec, keyframe, frame, max)
    }

    pub fn has_decoder(stream: bool, user: u64) -> bool {
        map(stream).lock().contains_key(&user)
    }

    pub fn decoder_codec(stream: bool, user: u64) -> Option<Codec> {
        map(stream).lock().get(&user).map(|d| d.codec())
    }

    pub fn forget(stream: bool, user: u64) {
        map(stream).lock().remove(&user);
    }

    pub fn set_rotation(user: u64, rotation: Option<u16>) {
        match rotation {
            Some(r) => rotations().lock().insert(user, r),
            None => rotations().lock().remove(&user),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{decoder_codec, forget, has_decoder, inject, push, ready, set_rotation};
    use super::{remote_frame, remote_rotation, stream_frame};
    use phoenix_voice::codec::Codec;
    use phoenix_voice::media::ffmpeg;
    use phoenix_voice::video_rx;

    #[test]
    fn low_fps_warning_follows_the_client_thresholds() {
        use super::{low_fps_threshold, view_low_fps};
        assert_eq!([5, 15, 30, 60].map(low_fps_threshold), [3., 8., 15., 30.]);
        let t0 = std::time::Instant::now();
        let series = |fps: u64, n: u64| -> std::collections::VecDeque<_> { (0..n).map(|i| (t0 + std::time::Duration::from_secs(i), i * fps)).collect() };
        assert!(!view_low_fps(&series(5, 15), 30));
        assert!(view_low_fps(&series(10, 16), 30));
        assert!(!view_low_fps(&series(20, 16), 30));
        assert!(view_low_fps(&series(20, 31), 60));
        let mut s = series(30, 16);
        for i in 16..31u64 {
            s.push_back((t0 + std::time::Duration::from_secs(i), 15 * 30 + (i - 15) * 2));
        }
        assert!(view_low_fps(&s, 30));
    }
    #[test]
    fn synthetic_cameras_are_decoded() {
        for (i, codec) in [Codec::H264, Codec::Vp8, Codec::Av1].into_iter().enumerate() {
            if !ready(codec) {
                continue;
            }
            let Some(frames) = ffmpeg::synthetic_frames(codec, "color=c=0x00ff00:s=320x180:r=15", 4) else { continue };
            let user = 9_100 + i as u64;
            assert_eq!(inject(false, user, codec, &frames, ffmpeg::CAMERA_MAX), frames.len(), "{}", codec.name());
            let f = remote_frame(user).unwrap_or_else(|| panic!("{} produced no frame", codec.name()));
            assert_eq!((f.width, f.height), (320, 180), "{}", codec.name());
            let px = &f.data[(90 * 320 + 160) * 4..][..4];
            assert!(px[1] > 200 && px[0] < 60 && px[2] < 60, "{} centre pixel {px:?} is not green", codec.name());
            forget(false, user);
            assert!(remote_frame(user).is_none());
        }
    }

    #[test]
    fn a_portrait_camera_keeps_its_size() {
        if !ready(Codec::Vp8) {
            return;
        }
        let Some(frames) = ffmpeg::synthetic_frames(Codec::Vp8, "testsrc2=s=360x640:r=15", 3) else { return };
        let user = 9_200;
        inject(false, user, Codec::Vp8, &frames, ffmpeg::CAMERA_MAX);
        let f = remote_frame(user).expect("frame");
        assert_eq!((f.width, f.height), (360, 640));
        forget(false, user);
    }

    #[test]
    fn remote_rotation_is_tracked_per_user() {
        let user = 9_201;
        set_rotation(user, Some(270));
        assert_eq!(remote_rotation(user), 270);
        set_rotation(user, None);
        assert_eq!(remote_rotation(user), 0);
    }

    #[test]
    fn a_watched_go_live_is_decoded_and_capped() {
        if !ready(Codec::H264) {
            return;
        }
        let Some(frames) = ffmpeg::synthetic_frames(Codec::H264, "testsrc2=s=2560x1440:r=15", 3) else { return };
        let owner = 9_300;
        assert_eq!(inject(true, owner, Codec::H264, &frames, ffmpeg::STREAM_MAX), frames.len());
        let f = stream_frame(owner).expect("stream frame");
        assert_eq!((f.width, f.height), ffmpeg::STREAM_MAX);
        forget(true, owner);
        assert!(stream_frame(owner).is_none());
    }

    #[test]
    fn delta_frames_without_a_decoder_ask_for_a_keyframe() {
        if !ready(Codec::Vp8) {
            return;
        }
        let Some(frames) = ffmpeg::synthetic_frames(Codec::Vp8, "testsrc2=s=160x90:r=15", 3) else { return };
        let user = 9_400;
        assert!(video_rx::is_keyframe(Codec::Vp8, &frames[0]));
        assert!(!video_rx::is_keyframe(Codec::Vp8, &frames[1]));
        assert!(push(false, user, Codec::Vp8, false, &frames[1], ffmpeg::CAMERA_MAX));
        assert!(!has_decoder(false, user));
        assert!(!push(false, user, Codec::Vp8, true, &frames[0], ffmpeg::CAMERA_MAX));
        assert!(has_decoder(false, user));
        if ready(Codec::H264)
            && let Some(h264) = ffmpeg::synthetic_frames(Codec::H264, "testsrc2=s=160x90:r=15", 1)
        {
            assert!(!push(false, user, Codec::H264, true, &h264[0], ffmpeg::CAMERA_MAX));
            assert_eq!(decoder_codec(false, user), Some(Codec::H264));
        }
        forget(false, user);
    }
}

#[cfg(test)]
mod voice_state_tests {
    use super::*;

    const A: Target = Target { guild: Some(10), channel: 100 };
    const B: Target = Target { guild: Some(20), channel: 200 };

    #[test]
    fn leaving_the_old_guild_keeps_the_new_target() {
        assert_eq!(own_voice_state(B, false, true, Some(10), None), OwnVoice::Ignore);
        assert_eq!(own_voice_state(B, false, true, Some(20), Some(200)), OwnVoice::Joined(B));
        assert_eq!(own_voice_state(A, false, true, Some(20), None), OwnVoice::Ignore);
        assert_eq!(own_voice_state(A, false, true, Some(10), Some(100)), OwnVoice::Joined(A));
    }

    #[test]
    fn a_late_state_of_another_guild_is_ignored() {
        assert_eq!(own_voice_state(B, false, true, Some(10), Some(100)), OwnVoice::Ignore);
    }

    #[test]
    fn leaving_and_moving_in_the_same_guild() {
        assert_eq!(own_voice_state(A, false, true, Some(10), None), OwnVoice::Left);
        assert_eq!(own_voice_state(A, false, true, Some(10), Some(101)), OwnVoice::Moved(Target { guild: Some(10), channel: 101 }));
    }

    #[test]
    fn the_old_state_of_a_quick_rejoin_is_ignored() {
        let a2 = Target { guild: Some(10), channel: 101 };
        assert_eq!(own_voice_state(a2, true, true, Some(10), None), OwnVoice::Ignore);
        assert_eq!(own_voice_state(a2, true, true, Some(10), Some(100)), OwnVoice::Ignore);
        assert_eq!(own_voice_state(a2, true, true, Some(10), Some(101)), OwnVoice::Joined(a2));
    }

    #[test]
    fn private_calls_have_no_guild() {
        let dm = Target { guild: None, channel: 300 };
        assert_eq!(own_voice_state(dm, false, true, None, Some(300)), OwnVoice::Joined(dm));
        assert_eq!(own_voice_state(dm, false, true, None, None), OwnVoice::Left);
        assert_eq!(own_voice_state(dm, false, true, Some(10), None), OwnVoice::Ignore);
        assert_eq!(own_voice_state(Target { guild: None, channel: 100 }, false, true, Some(10), Some(100)), OwnVoice::Joined(A));
    }

    #[test]
    fn another_session_taking_the_call_stops_without_rejoining() {
        assert_eq!(own_voice_state(A, false, false, Some(10), Some(100)), OwnVoice::Left);
        assert_eq!(own_voice_state(A, false, false, Some(10), Some(101)), OwnVoice::Left);
        assert_eq!(own_voice_state(A, false, false, Some(20), Some(200)), OwnVoice::Ignore);
        assert_eq!(own_voice_state(A, true, false, Some(10), Some(100)), OwnVoice::Ignore);
        let mut st = State { target: Some(A), session_id: Some("ours".into()), ..Default::default() };
        assert_eq!(on_voice_state(&mut st, OwnVoice::Left, "theirs"), Step::Idle);
        assert!(st.target.is_none());
        let dm = Target { guild: None, channel: 300 };
        assert_eq!(own_voice_state(dm, false, false, None, Some(300)), OwnVoice::Left);
        assert_eq!(own_voice_state(dm, false, false, None, Some(301)), OwnVoice::Left);
        assert_eq!(own_voice_state(dm, false, false, Some(10), Some(100)), OwnVoice::Ignore);
    }

    #[test]
    fn a_dropped_connection_is_retried_three_times() {
        let d: Vec<_> = (0..4).map(|n| retry_delay(true, n).map(|d| d.as_millis())).collect();
        assert_eq!(d, [Some(1000), Some(2000), Some(4000), None]);
        assert_eq!(retry_delay(false, 0), None);
    }

    #[test]
    fn switching_guilds_reaches_a_startable_state() {
        let mut st = State { target: Some(B), ..Default::default() };
        for (g, c) in [(Some(10), None), (Some(20), Some(200))] {
            match own_voice_state(st.target.unwrap(), true, true, g, c) {
                OwnVoice::Joined(t) | OwnVoice::Moved(t) => {
                    st.target = Some(t);
                    st.session_id = Some("s2".into());
                }
                OwnVoice::Left => st.target = None,
                OwnVoice::Ignore => {}
            }
        }
        st.server = Some(("new".into(), "t2".into()));
        assert_eq!(st.target, Some(B));
        assert!(st.session_id.is_some() && st.server.is_some() && st.running.is_none());
    }
    const A2: Target = Target { guild: Some(10), channel: 101 };

    #[derive(Default)]
    struct Sim {
        st: State,
        live: Option<(u64, String, String)>,
        pending: Option<u64>,
        idle: bool,
    }

    impl Sim {
        fn connected(t: Target) -> Self {
            let mut s = Sim::default();
            s.join(t);
            s.state(true, "me", t.guild, Some(t.channel));
            s.server(t.guild, "tok-a");
            assert_eq!(s.live, Some((t.channel, "me".into(), "tok-a".into())));
            s
        }

        fn join(&mut self, t: Target) {
            self.live = None;
            begin_join(&mut self.st, Some(t));
        }

        fn state(&mut self, ours: bool, session: &str, guild: Option<u64>, channel: Option<u64>) {
            let Some(t) = self.st.target else { return };
            let action = own_voice_state(t, self.st.joining, ours, guild, channel);
            let step = on_voice_state(&mut self.st, action, session);
            self.step(step);
        }

        fn server(&mut self, guild: Option<u64>, token: &str) {
            let step = on_server_update(&mut self.st, guild, None, Some("ep"), token, self.live.is_some());
            self.step(step);
        }

        fn drop_conn(&mut self, retry: bool) {
            self.live = None;
            self.pending = on_dropped(&mut self.st, retry).map(|(_, g)| g);
        }

        fn retry_fires(&mut self) {
            if self.pending.take() == Some(self.st.generation) {
                self.start();
            }
        }

        fn step(&mut self, step: Step) {
            match step {
                Step::Nothing => {}
                Step::Start => self.start(),
                Step::Restart => {
                    self.live = None;
                    self.st.generation += 1;
                    self.start();
                }
                Step::Idle => {
                    self.live = None;
                    self.st.generation += 1;
                    self.idle = true;
                }
                Step::AwaitEndpoint => self.live = None,
            }
        }

        fn start(&mut self) {
            if self.live.is_some() {
                return;
            }
            if let (Some(t), Some(s), Some((_, tok))) = (self.st.target, self.st.session_id.clone(), self.st.server.clone()) {
                self.live = Some((t.channel, s, tok));
            }
        }
    }

    fn live(channel: u64, session: &str, token: &str) -> Option<(u64, String, String)> {
        Some((channel, session.into(), token.into()))
    }

    #[test]
    fn switching_inside_a_guild_connects_to_the_new_channel() {
        let mut s = Sim::connected(A);
        s.join(A2);
        s.state(true, "me", Some(10), Some(101));
        assert_eq!(s.live, None);
        s.server(Some(10), "tok-b");
        assert_eq!(s.live, live(101, "me", "tok-b"));

        let mut s = Sim::connected(A);
        s.join(A2);
        s.server(Some(10), "tok-b");
        s.state(true, "me", Some(10), Some(101));
        assert_eq!(s.live, live(101, "me", "tok-b"));
    }

    #[test]
    fn switching_guilds_connects_to_the_new_guild() {
        let mut s = Sim::connected(A);
        s.join(B);
        s.state(true, "me", Some(10), None);
        s.server(Some(10), "tok-stale");
        s.state(true, "me", Some(20), Some(200));
        assert_eq!(s.live, None);
        s.server(Some(20), "tok-b");
        assert_eq!(s.live, live(200, "me", "tok-b"));
        assert!(!s.idle);
    }

    #[test]
    fn going_back_quickly_inside_a_guild_ends_on_the_first_channel() {
        let mut s = Sim::connected(A);
        s.join(A2);
        s.join(A);
        s.state(true, "me", Some(10), Some(101));
        s.server(Some(10), "tok-b");
        assert_eq!(s.live, None);
        s.state(true, "me", Some(10), Some(100));
        s.server(Some(10), "tok-a2");
        assert_eq!(s.live, live(100, "me", "tok-a2"));
    }

    #[test]
    fn going_back_quickly_across_guilds_never_connects_to_the_middle_one() {
        let mut s = Sim::connected(A);
        s.join(B);
        s.join(A);
        s.state(true, "me", Some(10), None);
        s.state(true, "me", Some(20), Some(200));
        s.server(Some(20), "tok-b");
        assert_eq!(s.live, None);
        s.state(true, "me", Some(20), None);
        s.state(true, "me", Some(10), Some(100));
        s.server(Some(10), "tok-a2");
        assert_eq!(s.live, live(100, "me", "tok-a2"));
        assert!(!s.idle);
    }

    #[test]
    fn switching_while_a_reconnect_is_pending_drops_the_reconnect() {
        let mut s = Sim::connected(A);
        s.drop_conn(true);
        assert!(s.pending.is_some());
        s.join(B);
        s.retry_fires();
        assert_eq!(s.live, None);
        s.state(true, "me", Some(10), None);
        s.state(true, "me", Some(20), Some(200));
        s.server(Some(20), "tok-b");
        assert_eq!(s.live, live(200, "me", "tok-b"));
    }

    #[test]
    fn a_reconnect_reuses_our_session() {
        let mut s = Sim::connected(A);
        s.state(false, "web", Some(20), Some(200));
        s.drop_conn(true);
        s.retry_fires();
        assert_eq!(s.live, live(100, "me", "tok-a"));
    }

    #[test]
    fn another_client_in_the_channel_we_join_does_not_lend_its_session() {
        let mut s = Sim::connected(A);
        s.join(A2);
        s.state(false, "web", Some(10), Some(101));
        s.server(Some(10), "tok-b");
        assert_eq!(s.live, None);
        s.state(true, "me", Some(10), Some(101));
        assert_eq!(s.live, live(101, "me", "tok-b"));
    }

    #[test]
    fn another_client_taking_our_guild_voice_disconnects_us() {
        let mut s = Sim::connected(A);
        s.state(false, "web", Some(10), Some(100));
        assert!(s.idle && s.live.is_none() && s.st.target.is_none());

        let mut s = Sim::connected(A);
        s.state(false, "web", Some(10), Some(101));
        assert!(s.idle && s.live.is_none());

        let mut s = Sim::connected(A);
        s.state(false, "web", Some(10), None);
        s.state(false, "web", Some(20), Some(200));
        s.state(false, "web", Some(20), None);
        assert!(!s.idle);
        assert_eq!(s.live, live(100, "me", "tok-a"));
    }

    #[test]
    fn sessions_are_matched_only_when_both_are_known() {
        assert!(own_session("abc", "abc"));
        assert!(!own_session("abc", "def"));
        assert!(own_session("", "def") && own_session("abc", ""));
    }
}
