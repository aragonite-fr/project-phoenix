pub mod background;
pub mod camera;
#[cfg(windows)]
pub mod desktop;
pub mod effects;
pub mod ffmpeg;
pub mod mock;
pub mod testsrc;
#[cfg(feature = "opus")]
pub mod opus;
#[cfg(feature = "opus")]
pub mod soundshare;
pub mod video;

use crate::codec::{Codec, VideoEncoderConfig};
use crate::Result;

pub fn clock_us() -> u64 {
    static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    EPOCH.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64
}

#[derive(Debug, Clone)]
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub pts_us: u64,
    pub data: std::sync::Arc<[u8]>,
}

pub fn rotate_frame(f: &VideoFrame, degrees: u16) -> VideoFrame {
    let (w, h) = (f.width as usize, f.height as usize);
    if !matches!(degrees, 90 | 180 | 270) || f.data.len() < w * h * 4 {
        return f.clone();
    }
    let (ow, oh) = if degrees == 180 { (w, h) } else { (h, w) };
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = match degrees {
                90 => (h - 1 - y, x),
                180 => (w - 1 - x, h - 1 - y),
                _ => (y, w - 1 - x),
            };
            let s = (y * w + x) * 4;
            let d = (ny * ow + nx) * 4;
            out[d..d + 4].copy_from_slice(&f.data[s..s + 4]);
        }
    }
    VideoFrame { width: ow as u32, height: oh as u32, pts_us: f.pts_us, data: out.into() }
}

#[derive(Debug, Clone)]
pub struct EncodedVideo {
    pub codec: Codec,
    pub keyframe: bool,
    pub data: Vec<u8>,
    pub pts_us: u64,
}

pub trait VideoEncoder: Send {
    fn codec(&self) -> Codec;
    fn encode(&mut self, frame: &VideoFrame, force_keyframe: bool) -> Result<Option<EncodedVideo>>;
    fn set_bitrate(&mut self, bps: u32) -> Result<()>;
    fn drain(&mut self) -> Vec<EncodedVideo> {
        Vec::new()
    }
}

pub trait VideoEncoderFactory: Send + Sync {
    fn create(&self, config: &VideoEncoderConfig) -> Result<Box<dyn VideoEncoder>>;
}

pub trait AudioEncoder: Send {
    fn encode(&mut self, pcm: &[i16]) -> Result<Vec<u8>>;
    fn set_bitrate(&mut self, bps: u32) -> Result<()>;
}

pub trait AudioDecoder: Send {
    fn decode(&mut self, packet: Option<&[u8]>) -> Result<Vec<i16>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceKind {
    Camera,
    Screen,
    Microphone,
}

pub trait CaptureSource: Send {
    fn kind(&self) -> SourceKind;
    fn next_video_frame(&mut self) -> Result<Option<VideoFrame>> {
        Ok(None)
    }
    fn next_audio_frame(&mut self) -> Result<Option<Vec<i16>>> {
        Ok(None)
    }
    fn stop(&mut self) -> Result<()>;
}

#[cfg(test)]
mod rotation_tests {
    use super::*;

    fn frame(w: u32, h: u32) -> VideoFrame {
        let data: Vec<u8> = (0..w * h).flat_map(|i| [i as u8; 4]).collect();
        VideoFrame { width: w, height: h, pts_us: 9, data: data.into() }
    }

    fn px(f: &VideoFrame, x: u32, y: u32) -> u8 {
        f.data[((y * f.width + x) * 4) as usize]
    }

    #[test]
    fn rotates_a_landscape_buffer_into_portrait() {
        let f = frame(3, 2);
        let r = rotate_frame(&f, 90);
        assert_eq!((r.width, r.height, r.pts_us), (2, 3, 9));
        assert_eq!([px(&r, 0, 0), px(&r, 1, 0), px(&r, 0, 2), px(&r, 1, 2)], [3, 0, 5, 2]);
        let r = rotate_frame(&f, 270);
        assert_eq!((r.width, r.height), (2, 3));
        assert_eq!([px(&r, 0, 0), px(&r, 1, 0), px(&r, 0, 2)], [2, 5, 0]);
        let r = rotate_frame(&f, 180);
        assert_eq!((r.width, r.height, px(&r, 0, 0), px(&r, 2, 1)), (3, 2, 5, 0));
        assert_eq!(rotate_frame(&f, 0).data, f.data);
    }
}
