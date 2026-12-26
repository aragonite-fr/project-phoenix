use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use parking_lot::Mutex;
use phoenix_voice::media::VideoFrame;
use phoenix_voice::media::effects::{Compositor, Effect, EffectHandle};

use crate::prefs::{VideoBackground, prefs};

pub const PRESET_URLS: [&str; 4] = [
    "https://cdn.discordapp.com/assets/content/e321ddf99270fad41d4c5b21de89a82984d8469c892a3f9a924f5996764d33b4.png",
    "https://cdn.discordapp.com/assets/content/435961b527cedf836cfdfb34cf7c4c7353b248f93be15c30a9a3b778b7d20c76.png",
    "https://cdn.discordapp.com/assets/content/cc4247f477caba753bfda3b66dd480a417c59ccd741b3809fedbfc3c8bdd49fd.png",
    "https://cdn.discordapp.com/assets/content/857242c637737acc689e8e06fdde1ce120fc595fd65833f4f86944eaea46527e.png",
];

const FIRST_PRESET: u8 = 5;

#[derive(Default)]
struct Images {
    ready: Option<(u8, Arc<VideoFrame>)>,
    loading: Vec<u8>,
}

fn images() -> &'static Mutex<Images> {
    static I: OnceLock<Mutex<Images>> = OnceLock::new();
    I.get_or_init(Mutex::default)
}

fn handle() -> &'static EffectHandle {
    static H: OnceLock<EffectHandle> = OnceLock::new();
    H.get_or_init(EffectHandle::default)
}

pub fn effect() -> EffectHandle {
    refresh();
    handle().clone()
}

pub fn compositor() -> Compositor {
    Compositor::new(effect())
}

pub fn refresh() {
    let mut current = handle().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let choice = prefs().lock().video_background;
    let mut images = images().lock();
    images.ready.take_if(|(n, _)| choice != VideoBackground::Preset(*n));
    *current = match choice {
        VideoBackground::None => Effect::None,
        VideoBackground::Blur => Effect::Blur,
        VideoBackground::Preset(n) => match &images.ready {
            Some((_, image)) => Effect::Image(image.clone()),
            None => {
                if !images.loading.contains(&n) && spawn_load(n) {
                    images.loading.push(n);
                }
                Effect::Image(Arc::new(VideoFrame { width: 1, height: 1, pts_us: 0, data: vec![30, 31, 34, 255].into() }))
            }
        },
    };
}

fn spawn_load(preset: u8) -> bool {
    std::thread::Builder::new()
        .name("phoenix-background".into())
        .spawn(move || {
            let image = load(preset);
            let found = image.is_some();
            {
                let mut images = images().lock();
                images.loading.retain(|n| *n != preset);
                if let Some(image) = image {
                    images.ready = Some((preset, Arc::new(image)));
                }
            }
            if found {
                refresh();
            } else {
                tracing::warn!(preset, "camera background image unavailable");
            }
        })
        .is_ok()
}

fn cache_file(preset: u8) -> Option<PathBuf> {
    Some(phoenix_base::paths::cache_dir()?.join("video-backgrounds").join(format!("bg{preset}.png")))
}

fn decode(bytes: &[u8]) -> Option<VideoFrame> {
    let image = image::load_from_memory(bytes).ok()?.into_rgba8();
    Some(VideoFrame { width: image.width(), height: image.height(), pts_us: 0, data: image.into_raw().into() })
}

fn load(preset: u8) -> Option<VideoFrame> {
    let url = PRESET_URLS.get(usize::from(preset.checked_sub(FIRST_PRESET)?))?;
    let file = cache_file(preset);
    if let Some(image) = file.as_ref().and_then(|f| std::fs::read(f).ok()).and_then(|b| decode(&b)) {
        return Some(image);
    }
    let bytes = phoenix_base::net::get(url, Some(Duration::from_secs(20)))?;
    let image = decode(&bytes)?;
    if let Some(file) = file {
        let store = || -> std::io::Result<()> {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let temporary = file.with_extension("png.tmp");
            std::fs::write(&temporary, &bytes)?;
            std::fs::rename(temporary, &file)
        };
        if let Err(error) = store() {
            tracing::warn!(%error, "could not cache the camera background image");
        }
    }
    Some(image)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use phoenix_voice::media::camera::{Camera, CaptureParams, Input};
    use phoenix_voice::media::testsrc::TestPattern;
    use phoenix_voice::codec::Codec;
    use phoenix_voice::media::{EncodedVideo, VideoEncoder};

    use super::*;

    struct Frames(Arc<Mutex<Vec<VideoFrame>>>);

    impl VideoEncoder for Frames {
        fn codec(&self) -> Codec {
            Codec::H264
        }
        fn encode(&mut self, frame: &VideoFrame, _: bool) -> phoenix_voice::Result<Option<EncodedVideo>> {
            self.0.lock().push(frame.clone());
            Ok(None)
        }
        fn set_bitrate(&mut self, _bps: u32) -> phoenix_voice::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_screen_share_capture_ignores_the_camera_background() {
        let previous = std::mem::replace(&mut prefs().lock().video_background, VideoBackground::Blur);
        let armed = matches!(*effect().lock().unwrap(), Effect::Blur);
        let log = Arc::new(Mutex::new(Vec::new()));
        let l2 = log.clone();
        let cam = Camera::start_with_factory(
            Input::TestPattern,
            CaptureParams { width: 64, height: 36, fps: 50, bitrate: 500_000 },
            true,
            move |_| Ok(Box::new(Frames(l2.clone()))),
            |_| {},
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while log.lock().len() < 3 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let preview = cam.preview.clone();
        cam.stop();
        prefs().lock().video_background = previous;
        refresh();

        assert!(armed);
        let shown = preview.lock().unwrap().clone().unwrap();
        let sent = log.lock().clone();
        assert!(sent.len() >= 3);
        assert_eq!(shown.data, sent.last().unwrap().data);
        let mut original = TestPattern::new(64, 36, 50);
        for frame in &sent {
            assert_eq!(frame.data, original.frame().data);
        }
    }
}
