use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::{RecvTimeoutError, sync_channel};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use phoenix_voice::media::VideoFrame;
use image::ImageDecoder;
use phoenix_voice::media::effects::{Compositor, Effect, EffectHandle};
use phoenix_voice::media::ffmpeg::ffmpeg_command;

use crate::prefs::{VideoBackground, prefs};

pub const PRESET_URLS: [&str; 4] = [
    "https://cdn.discordapp.com/assets/content/e321ddf99270fad41d4c5b21de89a82984d8469c892a3f9a924f5996764d33b4.png",
    "https://cdn.discordapp.com/assets/content/435961b527cedf836cfdfb34cf7c4c7353b248f93be15c30a9a3b778b7d20c76.png",
    "https://cdn.discordapp.com/assets/content/cc4247f477caba753bfda3b66dd480a417c59ccd741b3809fedbfc3c8bdd49fd.png",
    "https://cdn.discordapp.com/assets/content/857242c637737acc689e8e06fdde1ce120fc595fd65833f4f86944eaea46527e.png",
];

pub const ANIMATED_URLS: [&str; 4] = [
    "https://cdn.discordapp.com/assets/content/0f96e9ef2cf5c9d2eef831bd1e4155973a608f9662cb9a2bf91a2523b918c803.mp4",
    "https://cdn.discordapp.com/assets/content/52f91129995158682c465310f61e64cd61fbf227f0dc6b43313c5e8226818661.mp4",
    "https://cdn.discordapp.com/assets/content/67802e4ea1da5f87f7610d4143626979e6337d37d4e16c1eff2d45276dd70a89.mp4",
    "https://cdn.discordapp.com/assets/content/39743155a132962e7f660f16833725034975458ec167d30d9c6971f93b439422.mp4",
];

const FIRST_PRESET: u8 = 5;
const CUSTOM_FILE: &str = "video-background.png";
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const IMPORT_LIMIT: u64 = 256 * 1024 * 1024;

#[derive(Default)]
struct Images {
    ready: Option<(VideoBackground, Arc<VideoFrame>)>,
    loading: Vec<VideoBackground>,
    imports: u64,
    playing: bool,
}

fn images() -> &'static Mutex<Images> {
    static I: OnceLock<Mutex<Images>> = OnceLock::new();
    I.get_or_init(Mutex::default)
}

fn handle() -> &'static EffectHandle {
    static H: OnceLock<EffectHandle> = OnceLock::new();
    H.get_or_init(EffectHandle::default)
}

fn lock_effect() -> std::sync::MutexGuard<'static, Effect> {
    handle().lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn in_use() -> bool {
    Arc::strong_count(handle()) > 1
}

fn animated(choice: VideoBackground) -> Option<u8> {
    match choice {
        VideoBackground::Preset(n @ 1..FIRST_PRESET) => Some(n),
        _ => None,
    }
}

fn solid() -> Effect {
    Effect::Image(Arc::new(VideoFrame { width: 1, height: 1, pts_us: 0, data: vec![30, 31, 34, 255].into() }))
}

pub fn effect() -> EffectHandle {
    refresh();
    handle().clone()
}

pub fn compositor() -> Compositor {
    let compositor = Compositor::new(handle().clone());
    refresh();
    compositor
}

pub fn refresh() {
    let mut current = lock_effect();
    let choice = prefs().lock().video_background;
    let mut images = images().lock();
    images.ready.take_if(|(c, _)| *c != choice);
    *current = match choice {
        VideoBackground::None => Effect::None,
        VideoBackground::Blur => Effect::Blur,
        VideoBackground::Custom | VideoBackground::Preset(_) => match &images.ready {
            Some((_, image)) => Effect::Image(image.clone()),
            None => {
                if animated(choice).is_some() {
                    if !images.playing && in_use() {
                        images.playing = spawn_player(video_dir());
                    }
                } else if !images.loading.contains(&choice) && spawn_load(choice, images.imports) {
                    images.loading.push(choice);
                }
                solid()
            }
        },
    };
}

pub fn import_custom(source: &Path) -> image::ImageResult<()> {
    let mut decoder = image::ImageReader::open(source)?.with_guessed_format()?.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(IMPORT_LIMIT);
    limits.reserve(decoder.total_bytes())?;
    let mut image = image::DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    if image.width() > WIDTH || image.height() > HEIGHT {
        image = image.resize(WIDTH, HEIGHT, image::imageops::FilterType::Triangle);
    }
    let file = custom_file().ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temporary = file.with_extension("png.tmp");
    image.into_rgba8().save_with_format(&temporary, image::ImageFormat::Png)?;
    std::fs::rename(temporary, file)?;
    {
        let mut images = images().lock();
        images.imports += 1;
        images.loading.retain(|c| *c != VideoBackground::Custom);
        images.ready.take_if(|(c, _)| *c == VideoBackground::Custom);
    }
    refresh();
    Ok(())
}

fn custom_file() -> Option<PathBuf> {
    Some(phoenix_base::paths::config_dir()?.join(CUSTOM_FILE))
}

fn video_dir() -> Option<PathBuf> {
    Some(phoenix_base::paths::cache_dir()?.join("video-backgrounds"))
}

fn image_source(choice: VideoBackground) -> Option<(Option<&'static str>, PathBuf)> {
    match choice {
        VideoBackground::Custom => Some((None, custom_file()?)),
        VideoBackground::Preset(n) => {
            let url = PRESET_URLS.get(usize::from(n.checked_sub(FIRST_PRESET)?))?;
            Some((Some(url), video_dir()?.join(format!("bg{n}.png"))))
        }
        VideoBackground::None | VideoBackground::Blur => None,
    }
}

fn spawn_load(choice: VideoBackground, imports: u64) -> bool {
    let source = image_source(choice);
    std::thread::Builder::new()
        .name("phoenix-background".into())
        .spawn(move || {
            let image = source.and_then(|(url, file)| load(url, &file));
            let found = image.is_some();
            {
                let mut images = images().lock();
                if choice == VideoBackground::Custom && imports != images.imports {
                    return;
                }
                images.loading.retain(|c| *c != choice);
                if let Some(image) = image {
                    images.ready = Some((choice, Arc::new(image)));
                }
            }
            if found {
                refresh();
            } else {
                tracing::warn!(?choice, "camera background image unavailable");
            }
        })
        .is_ok()
}

fn decode(bytes: &[u8]) -> Option<VideoFrame> {
    let image = image::load_from_memory(bytes).ok()?.into_rgba8();
    Some(VideoFrame { width: image.width(), height: image.height(), pts_us: 0, data: image.into_raw().into() })
}

fn store(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut temporary = file.as_os_str().to_owned();
    temporary.push(".tmp");
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(temporary, file)
}

fn load(url: Option<&str>, file: &Path) -> Option<VideoFrame> {
    if let Some(image) = std::fs::read(file).ok().and_then(|b| decode(&b)) {
        return Some(image);
    }
    let bytes = phoenix_base::net::get(url?, Some(Duration::from_secs(20)))?;
    let image = decode(&bytes)?;
    if let Err(error) = store(file, &bytes) {
        tracing::warn!(%error, "could not cache the camera background image");
    }
    Some(image)
}

fn spawn_player(dir: Option<PathBuf>) -> bool {
    let Some(dir) = dir else { return false };
    std::thread::Builder::new().name("phoenix-background-video".into()).spawn(move || run_player(&dir)).is_ok()
}

fn run_player(dir: &Path) {
    let mut failed = None;
    loop {
        let n = {
            let mut current = lock_effect();
            let choice = prefs().lock().video_background;
            let mut images = images().lock();
            if animated(choice).is_some() {
                images.ready = None;
                *current = solid();
            }
            match animated(choice).filter(|n| in_use() && failed != Some(*n)) {
                Some(n) => n,
                None => {
                    images.playing = false;
                    return;
                }
            }
        };
        if !play(n, dir) {
            tracing::warn!(preset = n, "camera background video unavailable");
            failed = Some(n);
        }
    }
}

fn wanted(n: u8) -> bool {
    let _current = lock_effect();
    prefs().lock().video_background == VideoBackground::Preset(n) && in_use()
}

fn publish(n: u8, data: Vec<u8>) -> bool {
    let image = Arc::new(VideoFrame { width: WIDTH, height: HEIGHT, pts_us: 0, data: data.into() });
    let mut current = lock_effect();
    let choice = prefs().lock().video_background;
    let mut images = images().lock();
    if choice != VideoBackground::Preset(n) || !in_use() {
        return false;
    }
    images.ready = Some((choice, image.clone()));
    *current = Effect::Image(image);
    true
}

fn play(n: u8, dir: &Path) -> bool {
    let file = dir.join(format!("bg{n}.mp4"));
    if !file.is_file() {
        let Some(url) = ANIMATED_URLS.get(usize::from(n) - 1) else { return false };
        let Some(bytes) = phoenix_base::net::get(url, Some(Duration::from_secs(60))) else { return false };
        if let Err(error) = store(&file, &bytes) {
            tracing::warn!(%error, "could not cache the camera background video");
            return false;
        }
    }
    if !wanted(n) {
        return true;
    }
    let filter = format!("fps=15,scale={WIDTH}:{HEIGHT}:force_original_aspect_ratio=increase,crop={WIDTH}:{HEIGHT}");
    let spawned = ffmpeg_command()
        .args(["-nostdin", "-v", "error", "-re", "-stream_loop", "-1", "-i"])
        .arg(&file)
        .args(["-an", "-vf", &filter, "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => {
            tracing::warn!(%error, "could not start ffmpeg for the camera background");
            return false;
        }
    };
    let (tx, rx) = sync_channel(1);
    let reader = child.stdout.take().map(|mut out| {
        std::thread::spawn(move || {
            loop {
                let mut data = vec![0; (WIDTH * HEIGHT * 4) as usize];
                if out.read_exact(&mut data).is_err() || tx.send(data).is_err() {
                    break;
                }
            }
        })
    });
    let mut last = Instant::now();
    let mut shown = false;
    let healthy = loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(data) => {
                if !publish(n, data) {
                    break true;
                }
                shown = true;
                last = Instant::now();
            }
            Err(RecvTimeoutError::Timeout) if last.elapsed() < FRAME_TIMEOUT => {
                if !wanted(n) {
                    break true;
                }
            }
            Err(_) => break false,
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    drop(rx);
    if let Some(reader) = reader {
        let _ = reader.join();
    }
    if !healthy && !shown {
        let _ = std::fs::remove_file(&file);
    }
    healthy
}

#[cfg(test)]
mod tests {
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

    static SERIAL: Mutex<()> = Mutex::new(());

    fn choose(choice: VideoBackground) {
        prefs().lock().video_background = choice;
        refresh();
    }

    fn pixel() -> Option<[u8; 4]> {
        match &*lock_effect() {
            Effect::Image(image) => Some([image.data[0], image.data[1], image.data[2], image.data[3]]),
            _ => None,
        }
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while !done() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn red() -> bool {
        pixel().is_some_and(|p| p[0] > 180 && p[2] < 80)
    }

    fn blue() -> bool {
        pixel().is_some_and(|p| p[2] > 180 && p[0] < 80)
    }

    const SOLID: [u8; 4] = [30, 31, 34, 255];

    #[cfg(target_os = "linux")]
    fn processes_reading(file: &Path) -> usize {
        let needle = file.to_string_lossy().into_owned();
        std::fs::read_dir("/proc")
            .unwrap()
            .flatten()
            .filter_map(|e| std::fs::read(e.path().join("cmdline")).ok())
            .filter(|line| line.split(|b| *b == 0).any(|arg| arg == needle.as_bytes()))
            .count()
    }

    #[cfg(not(target_os = "linux"))]
    fn processes_reading(_: &Path) -> usize {
        0
    }

    #[test]
    fn an_animated_background_plays_loops_and_stops_with_the_camera() {
        let _serial = SERIAL.lock();
        phoenix_api::paths::sandbox();
        choose(VideoBackground::None);
        let file = video_dir().unwrap().join("bg1.mp4");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let made = ffmpeg_command()
            .args(["-v", "error", "-f", "lavfi", "-i", "color=red:s=64x36:d=1:r=15", "-f", "lavfi", "-i", "color=blue:s=64x36:d=1:r=15"])
            .args(["-filter_complex", "concat=n=2", "-pix_fmt", "yuv420p"])
            .arg(&file)
            .status()
            .unwrap();
        assert!(made.success());

        choose(VideoBackground::Preset(1));
        assert_eq!(pixel(), Some(SOLID));
        assert!(!images().lock().playing);

        let camera = compositor();
        until("red", red);
        until("blue", blue);
        until("the loop back to red", red);
        assert_eq!(processes_reading(&file), usize::from(cfg!(target_os = "linux")));

        choose(VideoBackground::Blur);
        until("the player to stop on a new choice", || !images().lock().playing);
        assert_eq!(processes_reading(&file), 0);
        assert!(matches!(*lock_effect(), Effect::Blur));

        choose(VideoBackground::Preset(1));
        until("red again", red);
        drop(camera);
        until("the player to stop without a camera", || !images().lock().playing);
        assert_eq!(processes_reading(&file), 0);
        assert_eq!(pixel(), Some(SOLID));
        assert!(images().lock().ready.is_none());
        choose(VideoBackground::None);
    }

    #[test]
    fn a_broken_video_or_image_leaves_a_plain_background() {
        let _serial = SERIAL.lock();
        phoenix_api::paths::sandbox();
        choose(VideoBackground::None);
        let file = video_dir().unwrap().join("bg2.mp4");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"not a video").unwrap();
        choose(VideoBackground::Preset(2));
        let camera = compositor();
        until("the player to give up", || !images().lock().playing);
        assert_eq!(pixel(), Some(SOLID));
        assert!(!file.exists());

        let made = ffmpeg_command().args(["-v", "error", "-f", "lavfi", "-i", "color=red:s=64x36:d=1:r=15", "-pix_fmt", "yuv420p"]).arg(&file).status().unwrap();
        assert!(made.success());
        crate::prefs::choose_video_background(VideoBackground::Preset(2));
        until("the same choice to retry", red);
        drop(camera);
        until("the player to stop without a camera", || !images().lock().playing);

        let custom = custom_file().unwrap();
        std::fs::create_dir_all(custom.parent().unwrap()).unwrap();
        std::fs::write(&custom, b"not an image").unwrap();
        choose(VideoBackground::Custom);
        until("the loader to give up", || images().lock().loading.is_empty());
        assert_eq!(pixel(), Some(SOLID));
        assert!(import_custom(&custom).is_err());
        choose(VideoBackground::None);
    }

    #[test]
    fn an_imported_image_is_shrunk_and_replaces_the_previous_one() {
        let _serial = SERIAL.lock();
        phoenix_api::paths::sandbox();
        choose(VideoBackground::None);
        let dir = video_dir().unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        let picked = dir.join("picked.png");
        image::RgbaImage::from_pixel(2560, 720, image::Rgba([255, 0, 0, 255])).save(&picked).unwrap();
        import_custom(&picked).unwrap();
        assert_eq!(image::image_dimensions(custom_file().unwrap()).unwrap(), (1280, 360));
        choose(VideoBackground::Custom);
        until("red", red);
        image::RgbaImage::from_pixel(64, 36, image::Rgba([0, 0, 255, 255])).save(&picked).unwrap();
        import_custom(&picked).unwrap();
        until("blue", blue);
        choose(VideoBackground::None);
    }

    #[test]
    fn an_image_that_would_decode_too_large_is_refused_and_changes_nothing() {
        let _serial = SERIAL.lock();
        phoenix_api::paths::sandbox();
        choose(VideoBackground::None);
        let dir = video_dir().unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good.png");
        image::RgbaImage::from_pixel(64, 36, image::Rgba([255, 0, 0, 255])).save(&good).unwrap();
        import_custom(&good).unwrap();
        choose(VideoBackground::Custom);
        until("red", red);
        let before = std::fs::read(custom_file().unwrap()).unwrap();

        let huge = dir.join("huge.gif");
        let mut gif = b"GIF89a".to_vec();
        gif.extend([0xff, 0xff, 0xff, 0xff, 0x80, 0, 0, 0, 0, 0, 255, 255, 255]);
        gif.extend([0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 0x01, 0, 0x3b]);
        std::fs::write(&huge, gif).unwrap();

        assert!(matches!(import_custom(&huge), Err(image::ImageError::Limits(_))));
        assert_eq!(std::fs::read(custom_file().unwrap()).unwrap(), before);
        assert_eq!(prefs().lock().video_background, VideoBackground::Custom);
        assert!(red());
        choose(VideoBackground::None);
    }

    #[test]
    #[ignore = "downloads the eight presets from the Discord CDN"]
    fn the_eight_presets_download_and_decode() {
        phoenix_api::paths::sandbox();
        let dir = video_dir().unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        for n in FIRST_PRESET..FIRST_PRESET + 4 {
            let (url, file) = image_source(VideoBackground::Preset(n)).unwrap();
            let image = load(url, &file).unwrap_or_else(|| panic!("preset {n}"));
            assert!(image.width > 1 && image.height > 1);
        }
        for (i, url) in ANIMATED_URLS.iter().enumerate() {
            let file = dir.join(format!("bg{}.mp4", i + 1));
            store(&file, &phoenix_base::net::get(url, Some(Duration::from_secs(60))).unwrap_or_else(|| panic!("{url}"))).unwrap();
            let out = ffmpeg_command().args(["-v", "error", "-i"]).arg(&file).args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgba", "-"]).output().unwrap();
            assert!(out.status.success() && !out.stdout.is_empty(), "{url}");
        }
    }

    #[test]
    fn the_screen_share_capture_ignores_the_camera_background() {
        let _serial = SERIAL.lock();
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
