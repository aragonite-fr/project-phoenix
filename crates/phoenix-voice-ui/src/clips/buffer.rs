use std::{collections::VecDeque, fs, io::Write, path::PathBuf, process::Stdio, sync::Arc, time::Duration};

use phoenix_voice::media::ffmpeg::ffmpeg_command;

pub(super) type ExportResult = Result<PathBuf, String>;

const KEPT: Duration = Duration::from_secs(121);
const MAX_BYTES: usize = 64 * 1024 * 1024;

struct Group {
    start_us: u64,
    frames: Vec<(u64, Arc<[u8]>)>,
    bytes: usize,
}

#[derive(Default)]
pub(super) struct Buffer {
    groups: VecDeque<Group>,
    bytes: usize,
}

pub(super) struct Clip {
    frames: Vec<(u64, Arc<[u8]>)>,
}

impl Buffer {
    pub(super) fn push(&mut self, pts_us: u64, keyframe: bool, data: Vec<u8>) {
        if keyframe {
            self.groups.push_back(Group {
                start_us: pts_us,
                frames: Vec::new(),
                bytes: 0,
            });
        }
        if let Some(group) = self.groups.back_mut() {
            group.bytes += data.len();
            self.bytes += data.len();
            group.frames.push((pts_us, data.into()));
        }
        while self
            .groups
            .front()
            .is_some_and(|group| u128::from(pts_us.saturating_sub(group.start_us)) > KEPT.as_micros() || self.bytes > MAX_BYTES)
        {
            self.bytes -= self.groups.pop_front().map_or(0, |group| group.bytes);
        }
    }

    pub(super) fn last(&self, length: Duration) -> Clip {
        let latest = self.groups.back().and_then(|group| group.frames.last()).map_or(0, |frame| frame.0);
        let limit = latest.saturating_sub(u64::try_from(length.as_micros()).unwrap_or(u64::MAX));
        let first = self.groups.iter().rposition(|group| group.start_us <= limit).unwrap_or(0);
        Clip {
            frames: self.groups.iter().skip(first).flat_map(|group| group.frames.iter().cloned()).collect(),
        }
    }
}

impl Clip {
    fn rate(&self, nominal: u32) -> f64 {
        match (self.frames.first(), self.frames.last()) {
            (Some(first), Some(last)) if last.0 > first.0 => (self.frames.len() - 1) as f64 * 1_000_000.0 / (last.0 - first.0) as f64,
            _ => f64::from(nominal),
        }
    }

    pub(super) fn export(self, directory: PathBuf, nominal: u32) -> ExportResult {
        if self.frames.is_empty() {
            return Err("The clip buffer is still empty.".into());
        }
        fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S-%3f");
        let path = directory.join(format!("Phoenix_{stamp}-{}.mp4", std::process::id()));
        let reserved = fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| e.to_string())?;
        drop(reserved);
        let result = (|| -> Result<(), String> {
            let mut process = ffmpeg_command()
                .args(["-hide_banner", "-loglevel", "error", "-r"])
                .arg(format!("{:.6}", self.rate(nominal)))
                .args(["-f", "h264", "-i", "pipe:0", "-c:v", "copy", "-movflags", "+faststart", "-y"])
                .arg(&path)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| e.to_string())?;
            let written = {
                let Some(mut input) = process.stdin.take() else {
                    return Err("FFmpeg input is unavailable.".into());
                };
                self.frames.iter().try_for_each(|frame| input.write_all(&frame.1))
            };
            let status = process.wait().map_err(|e| e.to_string())?;
            written.map_err(|e| e.to_string())?;
            if !status.success() {
                return Err("FFmpeg could not export the clip.".into());
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&path);
        }
        result.map(|()| path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(seconds: u64) -> Buffer {
        let mut buffer = Buffer::default();
        for n in 0..seconds * 10 {
            buffer.push(n * 100_000, n % 10 == 0, vec![0; 4]);
        }
        buffer
    }

    #[test]
    fn saves_the_groups_covering_the_requested_length() {
        let buffer = filled(150);
        for length in [30u64, 60, 120] {
            let clip = buffer.last(Duration::from_secs(length));
            let span = clip.frames.last().unwrap().0 - clip.frames[0].0;
            assert_eq!(clip.frames[0].0 % 1_000_000, 0);
            assert!((length * 1_000_000..(length + 1) * 1_000_000).contains(&span), "{length}: {span}");
        }
        assert!(149_900_000 - buffer.groups[0].start_us <= KEPT.as_micros() as u64);
    }

    #[test]
    fn the_rate_follows_timestamps_when_frames_are_missing() {
        let mut buffer = Buffer::default();
        for n in (0..100u64).filter(|n| n % 4 != 1) {
            buffer.push(n * 40_000, n == 0, vec![0]);
        }
        let clip = buffer.last(Duration::from_secs(30));
        let duration = clip.frames.len() as f64 / clip.rate(24);
        assert!((duration - 4.0).abs() < 0.1, "{duration}");
        assert_eq!(Buffer::default().last(Duration::from_secs(30)).rate(24), 24.0);
    }

    #[test]
    fn the_buffer_stays_under_its_byte_budget() {
        let mut buffer = Buffer::default();
        for n in 0..100u64 {
            buffer.push(n * 1_000_000, true, vec![0; 1024 * 1024]);
        }
        assert_eq!(buffer.bytes, MAX_BYTES);
        assert_eq!(buffer.groups.len(), 64);
    }
}
