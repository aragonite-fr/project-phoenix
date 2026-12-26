use std::{sync::mpsc, time::Duration};

use phoenix_voice::{
    media::{
        camera::{Camera, CaptureParams, Input},
        ffmpeg::FfmpegH264,
    },
    screencast::PortalSession,
};

use super::{Save, buffer::Buffer};

const FPS: u32 = 24;

pub(super) fn frame_size(source: Option<(u32, u32)>) -> (u32, u32) {
    let (width, height) = source.filter(|(w, h)| *w > 0 && *h > 0).unwrap_or((1280, 720));
    let scale = (1280.0 / f64::from(width)).min(720.0 / f64::from(height)).min(1.0);
    let even = |side: u32| ((f64::from(side) * scale).round() as u32 & !1).max(2);
    (even(width), even(height))
}

pub(super) fn capture(
    input: Input,
    size: (u32, u32),
    session: Option<PortalSession>,
    messages: mpsc::Receiver<Save>,
) -> Result<(), String> {
    record(input, size, session, messages, |_| {})
}

fn record(
    input: Input,
    size: (u32, u32),
    session: Option<PortalSession>,
    messages: mpsc::Receiver<Save>,
    mut kept: impl FnMut(u64),
) -> Result<(), String> {
    let (width, height) = size;
    let (frames, encoded) = mpsc::channel();
    let camera = Camera::start_with_factory(
        input,
        CaptureParams {
            width,
            height,
            fps: FPS,
            bitrate: 3_000_000,
        },
        true,
        |config| {
            let mut config = config.clone();
            config.keyframe_interval = FPS;
            Ok(Box::new(FfmpegH264::spawn(&config)?))
        },
        move |frame| {
            let _ = frames.send(frame);
        },
    )
    .map_err(|e| e.to_string())?;
    let mut buffer = Buffer::default();
    let result = loop {
        match messages.try_recv() {
            Ok((directory, length, reply)) => {
                let clip = buffer.last(length);
                std::thread::spawn(move || {
                    let _ = reply.send(clip.export(directory, FPS));
                });
            }
            Err(mpsc::TryRecvError::Disconnected) => break Ok(()),
            Err(mpsc::TryRecvError::Empty) => {}
        }
        match encoded.recv_timeout(Duration::from_millis(50)) {
            Ok(frame) => {
                let pts_us = frame.pts_us;
                buffer.push(pts_us, frame.keyframe, frame.data);
                kept(pts_us);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break Err("The captured source has ended.".into()),
        }
    };
    drop(session);
    drop(camera);
    result
}

#[cfg(test)]
mod tests {
    use std::{
        path::{Path, PathBuf},
        sync::{Arc, Mutex},
        time::Instant,
    };

    use super::*;

    type Span = Arc<Mutex<Option<(u64, u64)>>>;

    struct Recording {
        sender: mpsc::SyncSender<Save>,
        worker: std::thread::JoinHandle<Result<(), String>>,
        span: Span,
    }

    impl Recording {
        fn start(input: Input) -> Self {
            let (sender, receiver) = mpsc::sync_channel::<Save>(1);
            let span = Span::default();
            let seen = span.clone();
            let worker = std::thread::spawn(move || {
                record(input, (320, 180), None, receiver, |pts| {
                    let mut span = seen.lock().unwrap();
                    let first = span.map_or(pts, |span| span.0);
                    *span = Some((first, pts));
                })
            });
            Self { sender, worker, span }
        }

        fn seconds(&self) -> f64 {
            self.span.lock().unwrap().map_or(0.0, |(first, last)| (last - first) as f64 / 1_000_000.0)
        }

        fn wait_for(&self, seconds: f64) {
            let deadline = Instant::now() + Duration::from_secs(120);
            while self.seconds() < seconds {
                assert!(!self.worker.is_finished() && Instant::now() < deadline, "{}", self.seconds());
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        fn save(&self, name: &str) -> (PathBuf, f64) {
            let directory = std::env::temp_dir().join(format!("phoenix-clip-{name}-{}", std::process::id()));
            let before = self.seconds();
            let (reply, result) = futures::channel::oneshot::channel();
            self.sender.send((directory, Duration::from_secs(30), reply)).unwrap();
            let path = futures::executor::block_on(result).unwrap().unwrap();
            let after = self.seconds();
            let duration = duration_of_h264(&path);
            assert!(duration >= before - 0.3 && duration <= after + 0.3, "{before} {duration} {after}");
            (path, duration)
        }

        fn stop(self) {
            drop(self.sender);
            assert_eq!(self.worker.join().unwrap(), Ok(()));
        }
    }

    fn duration_of_h264(path: &Path) -> f64 {
        let probe = std::process::Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "stream=codec_name:format=duration", "-of", "default=nw=1:nk=1"])
            .arg(path)
            .output()
            .unwrap();
        let report = String::from_utf8_lossy(&probe.stdout);
        let mut lines = report.lines();
        assert_eq!(lines.next(), Some("h264"));
        lines.next().unwrap().parse().unwrap()
    }

    fn luma(path: &Path, seek: &[&str]) -> u8 {
        let frame = phoenix_voice::media::ffmpeg::ffmpeg_command()
            .args(["-v", "error"])
            .args(seek)
            .arg("-i")
            .arg(path)
            .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "gray", "-"])
            .output()
            .unwrap();
        frame.stdout[0]
    }

    fn script(script: &str) -> Input {
        Input::Command(["sh", "-c", script].map(str::to_owned).to_vec())
    }

    #[test]
    fn sources_are_fitted_into_720p() {
        assert_eq!(frame_size(Some((2560, 1440))), (1280, 720));
        assert_eq!(frame_size(Some((801, 601))), (800, 600));
        assert_eq!(frame_size(None), (1280, 720));
    }

    #[test]
    fn a_test_pattern_clip_is_an_h264_file_of_the_captured_length() {
        let recording = Recording::start(Input::TestPattern);
        recording.wait_for(3.0);
        let (path, duration) = recording.save("pattern");
        recording.stop();
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        assert!(duration >= 2.7, "{duration}");
    }

    #[test]
    fn a_source_silent_for_twelve_seconds_is_still_captured_in_real_time() {
        let recording = Recording::start(script(
            "head -c 230400 /dev/zero; sleep 12; head -c 230400 /dev/zero | tr '\\000' '\\377'; exec sleep 60",
        ));
        recording.wait_for(13.0);
        let (path, duration) = recording.save("silent");
        recording.stop();
        let (first, last) = (luma(&path, &[]), luma(&path, &["-sseof", "-0.3"]));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        assert!(duration >= 12.7, "{duration}");
        assert!(first < 40 && last > 200, "{first} {last}");
    }

    #[test]
    fn the_end_of_the_capture_process_closes_the_clip_source() {
        let recording = Recording::start(script("head -c 230400 /dev/zero; sleep 1"));
        assert_eq!(recording.worker.join().unwrap(), Err("The captured source has ended.".into()));
    }
}
