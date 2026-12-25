use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use tokio::sync::mpsc::UnboundedSender;

use super::AudioEncoder;
use super::opus::{FRAME_SAMPLES, OpusEncoder};
use crate::connection::AudioOut;
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Tone,
    Monitor,
}

pub const BITRATE: i32 = 128_000;

pub struct Soundshare {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

pub fn tone_frame(n: u64) -> Vec<i16> {
    let mut pcm = Vec::with_capacity(FRAME_SAMPLES * 2);
    for i in 0..FRAME_SAMPLES as u64 {
        let t = (n * FRAME_SAMPLES as u64 + i) as f32 / 48_000.;
        let s = ((t * 330. * std::f32::consts::TAU).sin() * 1200.) as i16;
        pcm.extend_from_slice(&[s, s]);
    }
    pcm
}

impl Soundshare {
    pub fn start(source: Source, out: UnboundedSender<AudioOut>) -> Result<Self> {
        let mut enc = OpusEncoder::new(true, BITRATE)?;
        let feed = match source {
            Source::Monitor => monitor_feed()?,
            Source::Tone => Feed::Tone,
        };
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let detached = !matches!(feed, Feed::Tone) && cfg!(target_os = "linux");
        let thread = std::thread::Builder::new()
            .name("phoenix-soundshare".into())
            .spawn(move || {
                let mut send = |pcm: &[i16]| {
                    if s2.load(Ordering::SeqCst) {
                        return false;
                    }
                    let frame = if pcm.iter().all(|s| s.unsigned_abs() < 8) {
                        AudioOut::End
                    } else {
                        match enc.encode(pcm) {
                            Ok(f) => AudioOut::Frame(f),
                            Err(_) => return true,
                        }
                    };
                    out.send(frame).is_ok()
                };
                match feed {
                    #[cfg(all(target_os = "linux", feature = "audio"))]
                    Feed::Pulse => capture::run(&s2, &out, &mut send),
                    Feed::Tone => {
                        let mut next = Instant::now();
                        let mut n = 0u64;
                        while !s2.load(Ordering::Relaxed) {
                            next += Duration::from_millis(20);
                            let now = Instant::now();
                            if next > now {
                                std::thread::sleep(next - now);
                            } else {
                                next = now;
                            }
                            if !send(&tone_frame(n)) {
                                break;
                            }
                            n += 1;
                        }
                    }
                    #[cfg(all(any(windows, target_os = "macos"), feature = "audio"))]
                    Feed::Loopback => loopback_loop(&s2, &mut send),
                }
            })
            .map_err(Error::Io)?;
        Ok(Self { stop, thread: (!detached).then_some(thread) })
    }
}

enum Feed {
    Tone,
    #[cfg(all(target_os = "linux", feature = "audio"))]
    Pulse,
    #[cfg(all(any(windows, target_os = "macos"), feature = "audio"))]
    Loopback,
}

#[cfg(all(target_os = "linux", feature = "audio"))]
fn monitor_feed() -> Result<Feed> {
    Ok(Feed::Pulse)
}

#[cfg(all(any(windows, target_os = "macos"), feature = "audio"))]
fn monitor_feed() -> Result<Feed> {
    Ok(Feed::Loopback)
}

#[cfg(not(all(any(target_os = "linux", windows, target_os = "macos"), feature = "audio")))]
fn monitor_feed() -> Result<Feed> {
    Err(Error::Unsupported("system sound capture".into()))
}

#[cfg(all(any(windows, target_os = "macos"), feature = "audio"))]
fn loopback_loop(stop: &AtomicBool, send: &mut dyn FnMut(&[i16]) -> bool) {
    use crate::audio::dsp::{Resampler, to_i16};
    let (tx, rx) = std::sync::mpsc::channel();
    let Some((stream, rate)) = crate::audio::device::open_loopback(tx) else {
        tracing::warn!("no output loopback for the stream sound");
        return;
    };
    let mut rs = Resampler::new(rate, 48_000, 2);
    let mut pending: Vec<f32> = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(chunk) => rs.process(&chunk, &mut pending),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
        let mut sent = 0;
        while pending.len() - sent >= FRAME_SAMPLES * 2 {
            if !send(&to_i16(&pending[sent..sent + FRAME_SAMPLES * 2])) {
                drop(stream);
                return;
            }
            sent += FRAME_SAMPLES * 2;
        }
        pending.drain(..sent);
    }
    drop(stream);
}

impl Drop for Soundshare {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(all(target_os = "linux", feature = "audio"))]
mod capture {
    use std::collections::HashSet;
    use std::ffi::CString;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use futures_util::FutureExt;
    use pulseaudio::protocol;
    use serde_json::Value;
    use tokio::sync::mpsc::UnboundedSender;

    use super::FRAME_SAMPLES;
    use crate::audio::lock;
    use crate::audio::pulse::{STREAM_SOUND_NAME, default_monitor, default_sink};
    use crate::audio::qa_capture::{Refusal, check_outputs, pactl_list};
    use crate::connection::AudioOut;

    const FRAME_BYTES: usize = FRAME_SAMPLES * 4;
    const CONFIRM_PERIOD: Duration = Duration::from_millis(100);
    const CONFIRM_DEADLINE: Duration = Duration::from_secs(2);
    const WATCH_PERIOD: Duration = Duration::from_millis(500);
    const RETRY_DELAY: Duration = Duration::from_secs(1);
    const STOP_SLICE: Duration = Duration::from_millis(50);

    #[derive(Default)]
    struct Session {
        done: AtomicBool,
        confirmed: AtomicBool,
        cut: AtomicBool,
        cause: Mutex<Option<String>>,
    }

    struct Recorder {
        client: pulseaudio::Client,
        stream: Option<pulseaudio::RecordStream>,
    }

    impl Drop for Recorder {
        fn drop(&mut self) {
            match self.stream.take() {
                Some(stream) => drop(stream),
                None => drop(self.client.server_info().now_or_never()),
            }
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Step {
        Confirm,
        Wait,
        Cut,
    }

    fn judge(confirmed: bool, waited: Duration, found: &Result<(), Refusal>) -> Step {
        match found {
            Ok(()) => Step::Confirm,
            Err(Refusal::NoOutput(_)) if !confirmed && waited < CONFIRM_DEADLINE => Step::Wait,
            Err(_) => Step::Cut,
        }
    }

    fn record_params(index: u32, name: CString) -> protocol::RecordStreamParams {
        let mut props = protocol::Props::new();
        props.set(protocol::Prop::MediaName, name);
        protocol::RecordStreamParams {
            sample_spec: protocol::SampleSpec { format: protocol::SampleFormat::S16Le, channels: 2, sample_rate: 48_000 },
            channel_map: protocol::ChannelMap::stereo(),
            source_index: Some(index),
            source_name: None,
            buffer_attr: protocol::stream::BufferAttr { fragment_size: FRAME_BYTES as u32, ..Default::default() },
            flags: protocol::stream::StreamFlags { no_move: true, adjust_latency: true, ..Default::default() },
            props,
            ..Default::default()
        }
    }

    pub(super) fn run(stop: &AtomicBool, out: &UnboundedSender<AudioOut>, send: &mut dyn FnMut(&[i16]) -> bool) {
        let mut warned = HashSet::new();
        while !stop.load(Ordering::SeqCst) {
            let cause = match capture(stop, send) {
                Ok(cause) => cause,
                Err(cause) => cause.to_string(),
            };
            if stop.load(Ordering::SeqCst) || out.send(AudioOut::End).is_err() {
                return;
            }
            if warned.insert(cause.clone()) {
                tracing::warn!(reason = %cause, "no system sound for the stream");
            }
            let retry = Instant::now() + RETRY_DELAY;
            while !stop.load(Ordering::SeqCst) && Instant::now() < retry {
                std::thread::sleep(STOP_SLICE);
            }
        }
    }

    fn capture(stop: &AtomicBool, send: &mut dyn FnMut(&[i16]) -> bool) -> Result<String, Refusal> {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let unavailable = |e: &dyn std::fmt::Display| Refusal::Unavailable(e.to_string());
        let (monitor, index) = default_monitor()?;
        let name = format!("{STREAM_SOUND_NAME}-{}", SEQUENCE.fetch_add(1, Ordering::Relaxed));
        let media_name = CString::new(name.clone()).map_err(|e| unavailable(&e))?;
        let client = pulseaudio::Client::from_env(c"phoenix-stream-sound").map_err(|e| unavailable(&e))?;
        let mut recorder = Recorder { client, stream: None };
        let (tx, rx) = std::sync::mpsc::channel();
        let sink = move |buf: &[u8]| {
            let _ = tx.send(buf.to_vec());
        };
        let stream = futures_executor::block_on(recorder.client.create_record_stream(record_params(index, media_name), sink)).map_err(|e| unavailable(&e))?;
        recorder.stream = Some(stream);
        let session = Arc::new(Session::default());
        let s2 = session.clone();
        std::thread::Builder::new()
            .name("phoenix-soundshare-watch".into())
            .spawn(move || watch(&s2, &name, &monitor, index))
            .map_err(|e| unavailable(&e))?;
        pump(&rx, stop, &session, send);
        session.done.store(true, Ordering::SeqCst);
        let cause = lock(&session.cause).take();
        Ok(cause.unwrap_or_else(|| "the record stream stopped".into()))
    }

    fn pump(pcm_in: &Receiver<Vec<u8>>, stop: &AtomicBool, session: &Session, send: &mut dyn FnMut(&[i16]) -> bool) {
        let mut pending = Vec::new();
        while !stop.load(Ordering::SeqCst) && !session.cut.load(Ordering::SeqCst) {
            match pcm_in.recv_timeout(STOP_SLICE) {
                Ok(chunk) => pending.extend_from_slice(&chunk),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let (frames, _) = pending.as_chunks::<FRAME_BYTES>();
            let whole = frames.len() * FRAME_BYTES;
            for frame in frames {
                if !session.confirmed.load(Ordering::SeqCst) || stop.load(Ordering::SeqCst) {
                    break;
                }
                let pcm: Vec<i16> = frame.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
                if !send(&pcm) {
                    return;
                }
            }
            pending.drain(..whole);
        }
    }

    fn outputs_named(outputs: &Value, name: &str) -> Value {
        outputs.as_array().into_iter().flatten().filter(|o| o.pointer("/properties/media.name").and_then(Value::as_str) == Some(name)).cloned().collect()
    }

    fn probe(name: &str, monitor: &str, index: u32) -> Result<(), Refusal> {
        if format!("{}.monitor", default_sink()?) != monitor {
            return Err(Refusal::Unavailable("the default output changed".into()));
        }
        check_outputs(&outputs_named(&pactl_list("source-outputs")?, name), std::process::id(), index)
    }

    fn watch(session: &Session, name: &str, monitor: &str, index: u32) {
        let start = Instant::now();
        loop {
            let confirmed = session.confirmed.load(Ordering::SeqCst);
            std::thread::sleep(if confirmed { WATCH_PERIOD } else { CONFIRM_PERIOD });
            if session.done.load(Ordering::SeqCst) {
                return;
            }
            let found = probe(name, monitor, index);
            match judge(confirmed, start.elapsed(), &found) {
                Step::Confirm => session.confirmed.store(true, Ordering::SeqCst),
                Step::Wait => {}
                Step::Cut => {
                    session.confirmed.store(false, Ordering::SeqCst);
                    *lock(&session.cause) = found.err().map(|e| e.to_string());
                    session.cut.store(true, Ordering::SeqCst);
                    return;
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_record_stream_is_pinned_to_the_monitor() {
            let p = record_params(52, c"phoenix-stream-sound-0".into());
            assert_eq!(p.source_index, Some(52));
            assert_eq!(p.source_name, None);
            assert!(p.flags.no_move);
            assert_eq!(p.buffer_attr.fragment_size as usize, FRAME_BYTES);
        }

        #[test]
        fn the_watcher_confirms_waits_then_cuts() {
            let none = Err(Refusal::NoOutput(1));
            let moved = Err(Refusal::Moved { expected: 4, found: 3 });
            let early = Duration::from_millis(100);
            assert_eq!(judge(false, early, &Ok(())), Step::Confirm);
            assert_eq!(judge(false, early, &none), Step::Wait);
            assert_eq!(judge(false, CONFIRM_DEADLINE, &none), Step::Cut);
            assert_eq!(judge(true, early, &none), Step::Cut);
            assert_eq!(judge(false, early, &moved), Step::Cut);
            assert_eq!(judge(true, early, &moved), Step::Cut);
        }

        #[test]
        fn only_our_record_stream_is_checked_among_those_of_the_process() {
            let v = serde_json::json!([
                { "source": 66, "properties": { "application.process.id": "7", "media.name": "mic" } },
                { "source": 52, "properties": { "application.process.id": "7", "media.name": "phoenix-stream-sound-1" } }
            ]);
            assert_eq!(check_outputs(&outputs_named(&v, "phoenix-stream-sound-1"), 7, 52), Ok(()));
            assert_eq!(check_outputs(&outputs_named(&v, "phoenix-stream-sound-2"), 7, 52), Err(Refusal::NoOutput(7)));
        }

        #[test]
        fn nothing_is_sent_before_the_source_is_confirmed() {
            let (stop, session) = (AtomicBool::new(false), Session::default());
            let feed = || {
                let (tx, rx) = std::sync::mpsc::channel();
                for _ in 0..3 {
                    tx.send(vec![1u8; FRAME_BYTES]).expect("receiver");
                }
                rx
            };
            let mut sent = 0;
            pump(&feed(), &stop, &session, &mut |_| {
                sent += 1;
                true
            });
            assert_eq!(sent, 0);
            session.confirmed.store(true, Ordering::SeqCst);
            pump(&feed(), &stop, &session, &mut |_| {
                sent += 1;
                true
            });
            assert_eq!(sent, 3);
        }

        #[test]
        fn a_silent_stream_is_left_on_stop_or_cut() {
            let (_tx, rx) = std::sync::mpsc::channel();
            let start = Instant::now();
            pump(&rx, &AtomicBool::new(true), &Session::default(), &mut |_| true);
            let session = Session::default();
            session.cut.store(true, Ordering::SeqCst);
            pump(&rx, &AtomicBool::new(false), &session, &mut |_| true);
            assert!(start.elapsed() < Duration::from_secs(1));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tone_frames_are_20ms_stereo() {
        let f = super::tone_frame(3);
        assert_eq!(f.len(), super::FRAME_SAMPLES * 2);
        assert!(f.iter().any(|s| *s != 0));
    }
}
