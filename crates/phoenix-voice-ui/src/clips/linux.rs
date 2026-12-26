use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use phoenix_voice::{
    media::{
        camera::{Camera, CaptureParams, Input},
        ffmpeg::FfmpegH264,
    },
    screencast::PortalSession,
};

use super::{Save, buffer::Buffer};

const FPS: u32 = 24;
const STALLED: Duration = Duration::from_secs(10);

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
    let mut last_frame = Instant::now();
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
                last_frame = Instant::now();
                buffer.push(frame.pts_us, frame.keyframe, frame.data);
            }
            Err(mpsc::RecvTimeoutError::Timeout) if last_frame.elapsed() < STALLED => {}
            Err(_) => break Err("The captured source has ended.".into()),
        }
    };
    drop(session);
    drop(camera);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_are_fitted_into_720p() {
        assert_eq!(frame_size(Some((2560, 1440))), (1280, 720));
        assert_eq!(frame_size(Some((801, 601))), (800, 600));
        assert_eq!(frame_size(None), (1280, 720));
    }

    #[test]
    fn a_test_pattern_clip_is_an_h264_file_of_the_captured_length() {
        let directory = std::env::temp_dir().join(format!("phoenix-clip-test-{}", std::process::id()));
        let (sender, receiver) = mpsc::sync_channel::<Save>(1);
        let worker = std::thread::spawn(move || capture(Input::TestPattern, (320, 180), None, receiver));
        std::thread::sleep(Duration::from_secs(3));
        let (reply, result) = futures::channel::oneshot::channel();
        sender.send((directory.clone(), Duration::from_secs(30), reply)).unwrap();
        let path = futures::executor::block_on(result).unwrap().unwrap();
        drop(sender);
        assert_eq!(worker.join().unwrap(), Ok(()));
        let probe = std::process::Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "stream=codec_name:format=duration", "-of", "default=nw=1:nk=1"])
            .arg(&path)
            .output()
            .unwrap();
        let report = String::from_utf8_lossy(&probe.stdout);
        let mut lines = report.lines();
        assert_eq!(lines.next(), Some("h264"));
        let duration: f64 = lines.next().unwrap().parse().unwrap();
        std::fs::remove_dir_all(directory).unwrap();
        assert!((duration - 3.0).abs() <= 0.3, "{duration}");
    }
}
