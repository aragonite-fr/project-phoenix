use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};

use futures::{AsyncReadExt, future::{BoxFuture, join_all}};
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, Url, http::HeaderValue};

use phoenix_discord::convert::AVATAR_SIZE;
use phoenix_media::cache::CachingHttpClient;

pub struct DemoPerson {
    pub name: &'static str,
    pub display: &'static str,
    pub avatar: (u64, &'static str),
    pub tag: Option<(u64, &'static str, &'static str)>,
}

const fn p(name: &'static str, display: &'static str, avatar: (u64, &'static str), tag: Option<(u64, &'static str, &'static str)>) -> DemoPerson {
    DemoPerson { name, display, avatar, tag }
}

pub const PEOPLE: &[DemoPerson] = &[
    p("phoenix", "Phoenix", (724847846897221642, "3fe240e01286b9ddd0c1add42b03325a"), Some((1369382919948210248, "GLAD", "68bd043e2369a73dd25501784a086e5a"))),
    p("wumpus", "Wumpus", (1549105151124701271, "52ff7e1ce55b1fe819e89554b38afa17"), None),
    p("clyde", "Clyde", (1231336466035245140, "fad2c9bdbedfad2291e5c77e6e3b8263"), None),
    p("ferris", "Ferris 🦀", (1161686474094301367, "130959d4b0ec7b37d4ebf4cca55874f8"), Some((399812551963049995, "ARCH", "176416ced6db0ec5ff8014ce2be3297f"))),
    p("nelly", "Nelly", (437297137257152513, "9ca16a6dfbba57be58c955409adb0ccb"), None),
    p("lester", "Lester", (1452229179625181207, "a78fa107df8c6c867e36061f61099d30"), Some((1554164635425443961, "ROOT", "e132c7dbddfd3071bf374d8f428db66c"))),
    p("aiko", "Aiko", (204774577027416064, "e467faa5940feb75c2d2909c48a07caf"), Some((500603666114281473, "SUNY", "ead40c6aa63f3427a25947f36b63bc0c"))),
    p("kaze", "kaze", (1377939901995155547, "b5d9b4eebe4a79dc2d1d0078a4aa4af1"), Some((1573331025076035706, "WM", "dea4f5f8e9aaa736c9b599506226508e"))),
    p("mira", "Mira", (1174259316329566213, "20a615c71568168343d200cbb37378b0"), None),
    p("toast", "toast", (1024742636709486683, "4afeba4b3adad7f07c3409da65817495"), None),
    p("orbit", "Orbit", (1141909667790979082, "00bac4cad20a71164a6bfba3778fe626"), Some((268882317391429632, "MATH", "9b43d5ec59ffd0a187b7d343ac707643"))),
    p("pixel", "pixel.dev", (1054876714301411390, "a_86a829c31cb097eda7dc547bcbc3eb99"), Some((1307018714557841438, "</>", "595e5c37c23a143735d31309a376b490"))),
    p("quartz", "Quartz", (1059125265411870750, "e935f29b87544cb0e315f25934c02f0b"), Some((696767722758864978, "NERD", "ee0e4ebbd87841efb018826a0992eb48"))),
    p("rune", "Rune", (1105952558524149811, "460ba2530a32dde83f71914b746b19f4"), Some((516367331358801950, "D&D", "4ef966b9bdd3ca7155e184e893314cd6"))),
    p("sable", "Sable", (1564412615512555522, "9fc7490f9878725bd84bca26ee77b4ee"), Some((1448911152997335135, "SSH", "04197b582bed6cb17f5c21c83a29a2b4"))),
    p("tidal", "Tidal", (742343474921078814, "d18569377734562eac785cee4cd211dc"), Some((1334818866630627409, "FR", "766f906c6c505e67a4cba98cf00eef31"))),
    p("umbra", "Umbra", (1562534388577734808, "f00950270d9accf6839fb58f2b32db8e"), None),
    p("vexel", "Vexel", (1258452885084049531, "cee2474d85804ea4d39960be51eee039"), Some((1518245134632751124, "DATA", "22957f5661c149eefe1ba25d2bec7060"))),
    p("willow", "Willow", (1147105618642087966, "05772fc7cf1cd9b7604ad3030da77f18"), Some((807537556002308147, "CAT", "683bf9bd8740cfb380134460ddeb754f"))),
    p("xeno", "xeno", (889843803660365864, "310952a63bfff2047ad7e62284791053"), None),
    p("yuzu", "Yuzu", (1231673971142037548, "9e336b2934c536ca9a9b0062ceae8fbf"), Some((779094028327059540, "WUFF", "752517ac009348c6be3e9c4eb004c363"))),
    p("zephyr", "Zephyr", (487572195909042187, "294aa63af63f5e443aa05e4d7ffcbd67"), Some((978336546065383535, "FXDL", "7f968d34689b032120d7a0f2a3d69b83"))),
    p("gpui-bot", "GPUI Bot", (995010152535179314, "a_e64a323cb65ce85ab8bafc70c58e9ed7"), None),
];

impl DemoPerson {
    pub fn avatar_url(&self) -> String {
        let (id, hash) = self.avatar;
        let ext = if hash.starts_with("a_") { "gif" } else { "png" };
        format!("{}/avatars/{id}/{hash}.{ext}?size={AVATAR_SIZE}", phoenix_api::models::CDN_BASE)
    }

    pub fn badge_url(&self) -> Option<String> {
        let (guild, _, badge) = self.tag?;
        let pg = phoenix_api::models::PrimaryGuild {
            identity_guild_id: Some(phoenix_api::models::Snowflake(guild)),
            identity_enabled: Some(true),
            tag: self.tag.map(|t| t.1.to_owned()),
            badge: Some(badge.to_owned()),
        };
        pg.badge_url()
    }
}

pub const SERVER_TAG: &str = "PHX";
pub const SERVER_TAG_BADGE: &str = "68bd043e2369a73dd25501784a086e5a";
const SERVER_TAG_BADGE_GUILD: u64 = 1369382919948210248;

pub fn server_badge_url(size: u32) -> String {
    format!("{}/clan-badges/{SERVER_TAG_BADGE_GUILD}/{SERVER_TAG_BADGE}.png?size={size}", phoenix_api::models::CDN_BASE)
}

pub fn alias(url: &str) -> Option<String> {
    let rest = url.strip_prefix(phoenix_api::models::CDN_BASE)?.strip_prefix('/')?;
    let (kind, rest) = rest.split_once('/')?;
    if kind != "clan-badges" && kind != "guild-tag-badges" {
        return None;
    }
    let (guild, file) = rest.split_once('/')?;
    let query = file.strip_prefix(SERVER_TAG_BADGE)?.strip_prefix(".png")?;
    (guild != SERVER_TAG_BADGE_GUILD.to_string()).then(|| {
        let size = query.strip_prefix("?size=").and_then(|s| s.parse().ok()).unwrap_or(32);
        server_badge_url(size)
    })
}

struct AliasClient(Arc<dyn HttpClient>);

impl HttpClient for AliasClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        self.0.user_agent()
    }

    fn proxy(&self) -> Option<&Url> {
        self.0.proxy()
    }

    fn send(&self, mut req: Request<AsyncBody>) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        if let Some((mime, bytes)) = req.uri().host().and_then(|host| crate::stickers::media(host, req.uri().path())) {
            return Box::pin(async move { Ok(Response::builder().header("Content-Type", mime).body(AsyncBody::from(bytes))?) });
        }
        if let Some(uri) = alias(&req.uri().to_string()).and_then(|u| u.parse().ok()) {
            *req.uri_mut() = uri;
        }
        self.0.send(req)
    }
}

pub fn urls() -> Vec<String> {
    PEOPLE
        .iter()
        .flat_map(|p| std::iter::once(p.avatar_url()).chain(p.badge_url()))
        .chain([16, 32].map(server_badge_url))
        .collect()
}

pub(crate) fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("phoenix-demo-media")
            .enable_all()
            .build()
            .expect("tokio runtime")
    })
}

pub fn client() -> Arc<dyn HttpClient> {
    let ua = phoenix_api::ClientProperties::default();
    let inner = Arc::new(phoenix_discord::http::CdnHttpClient::new(runtime().handle().clone(), ua.user_agent()));
    Arc::new(AliasClient(Arc::new(CachingHttpClient::new(inner))))
}

pub fn prefetch(http: &Arc<dyn HttpClient>) -> usize {
    let jobs = urls().into_iter().map(|url| {
        let http = http.clone();
        async move {
            let Ok(mut r) = http.get(&url, Default::default(), true).await else { return false };
            let mut bytes = Vec::new();
            r.status().is_success() && r.body_mut().read_to_end(&mut bytes).await.is_ok() && !bytes.is_empty()
        }
    });
    let all = join_all(jobs);
    let timed = async move { tokio::time::timeout(Duration::from_secs(20), all).await.unwrap_or_default() };
    runtime().block_on(timed).into_iter().filter(|ok| *ok).count()
}

pub fn install(cx: &mut gpui::App) {
    let http = client();
    if std::env::var_os("PHX_DEMO_NO_PREFETCH").is_none() {
        let n = prefetch(&http);
        tracing::info!("demo media: {n}/{} cached", urls().len());
    }
    cx.set_http_client(http);
}

pub fn sideways_phone_camera(width: u32, height: u32) -> phoenix_voice::media::VideoFrame {
    let (w, h) = (width.max(9), height.max(16));
    let mut px = vec![0u8; (w * h * 4) as usize];
    let (cx, cy, r) = (w as f32 / 2., h as f32 * 0.42, w as f32 * 0.22);
    for y in 0..h {
        for x in 0..w {
            let t = y as f32 / h as f32;
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            let rgb = if dx * dx + dy * dy < r * r {
                0xf0c8a0
            } else if t > 0.62 && dx.abs() < w as f32 * (0.2 + t - 0.62) {
                0x5865f2
            } else if t > 0.8 {
                0x3b6e3b
            } else {
                let mix = |a: u32, b: u32| (a as f32 + (b as f32 - a as f32) * t) as u32;
                (mix(0x4a, 0xa8) << 16) | (mix(0x90, 0xd8) << 8) | mix(0xe0, 0xf4)
            };
            let i = ((y * w + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[rgb as u8, (rgb >> 8) as u8, (rgb >> 16) as u8, 255]);
        }
    }
    let upright = phoenix_voice::media::VideoFrame { width: w, height: h, pts_us: 0, data: px.into() };
    phoenix_voice::media::rotate_frame(&upright, 270)
}

pub fn video_frame_image(f: &phoenix_voice::media::VideoFrame) -> Option<Arc<gpui::RenderImage>> {
    let frame = image::Frame::new(image::RgbaImage::from_raw(f.width, f.height, f.data.to_vec())?);
    Some(Arc::new(gpui::RenderImage::new(vec![frame])))
}

pub fn stream_still(width: u32, height: u32) -> Arc<gpui::RenderImage> {
    let (w, h) = (width.max(16), height.max(9));
    let mut px = vec![0u8; (w * h * 4) as usize];
    let mut put = |x0: u32, y0: u32, x1: u32, y1: u32, rgb: u32| {
        let [r, g, b] = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8];
        for y in y0.min(h)..y1.min(h) {
            for x in x0.min(w)..x1.min(w) {
                let i = ((y * w + x) * 4) as usize;
                px[i..i + 4].copy_from_slice(&[b, g, r, 255]);
            }
        }
    };
    for y in 0..h {
        for x in 0..w {
            let t = (x as f32 / w as f32 + y as f32 / h as f32) / 2.;
            let mix = |a: u32, b: u32| (a as f32 + (b as f32 - a as f32) * t) as u32;
            put(x, y, x + 1, y + 1, (mix(0x1e, 0x6d) << 16) | (mix(0x3a, 0x28) << 8) | mix(0x8a, 0xd9));
        }
    }
    let fx = |f: f32| (f * w as f32) as u32;
    let fy = |f: f32| (f * h as f32) as u32;
    put(fx(0.08), fy(0.08), fx(0.92), fy(0.86), 0x1e1f22);
    put(fx(0.08), fy(0.08), fx(0.92), fy(0.12), 0x2b2d31);
    for (i, c) in [0xff5f57u32, 0xfebc2e, 0x28c840].into_iter().enumerate() {
        let x = fx(0.095) + i as u32 * fy(0.03);
        put(x, fy(0.09), x + fy(0.018), fy(0.108), c);
    }
    put(fx(0.08), fy(0.12), fx(0.24), fy(0.86), 0x232428);
    for i in 0..9 {
        let y = fy(0.15) + i * fy(0.045);
        put(fx(0.095), y, fx(0.095) + fx(0.03 + (i % 4) as f32 * 0.02), y + fy(0.018), 0x4e5058);
    }
    let palette = [0xc678dd, 0x61afef, 0x98c379, 0xe5c07b, 0xe06c75, 0x56b6c2, 0xabb2bf];
    let mut seed = 0x9e37_79b9u32;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    let mut y = fy(0.15);
    while y + fy(0.02) < fy(0.84) {
        let mut x = fx(0.27) + (next() % 4) * fx(0.02);
        for _ in 0..(1 + next() % 5) {
            let len = fx(0.03) + (next() % 6) * fx(0.012);
            if x + len > fx(0.9) {
                break;
            }
            put(x, y, x + len, y + fy(0.016), palette[(next() as usize) % palette.len()]);
            x += len + fx(0.008);
        }
        y += fy(0.034);
    }
    put(0, fy(0.94), w, h, 0x111214);
    for i in 0..6 {
        let x = fx(0.4) + i * fy(0.06);
        put(x, fy(0.952), x + fy(0.036), fy(0.988), if i == 1 { 0x5865f2 } else { 0x3f4147 });
    }
    let frame = image::Frame::new(image::RgbaImage::from_raw(w, h, px).expect("sized buffer"));
    Arc::new(gpui::RenderImage::new(vec![frame]))
}

pub const VIEWER_SAMPLES: &[(&str, u32, u32)] = &[("panorama.png", 7680, 1920), ("tower.png", 1080, 4320), ("thumb.png", 300, 200)];

fn viewer_sample_path(name: &str, w: u32, h: u32) -> Option<std::path::PathBuf> {
    let dir = std::env::temp_dir().join("phoenix-mock-viewer");
    let path = dir.join(name);
    if path.exists() {
        return Some(path);
    }
    std::fs::create_dir_all(&dir).ok()?;
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
        let grid = x % 120 < 4 || y % 120 < 4;
        let edge = x < 12 || y < 12 || x + 12 >= w || y + 12 >= h;
        if edge {
            image::Rgb([255, 255, 255])
        } else if grid {
            image::Rgb([20, 20, 28])
        } else {
            image::Rgb([(88. + 140. * fx) as u8, (101. + 80. * fy) as u8, (242. - 120. * fx) as u8])
        }
    });
    let tmp = dir.join(format!(".{name}.tmp"));
    img.save_with_format(&tmp, image::ImageFormat::Png).ok()?;
    std::fs::rename(&tmp, &path).ok()?;
    Some(path)
}

pub fn viewer_samples() -> Vec<phoenix_model::Attachment> {
    VIEWER_SAMPLES
        .iter()
        .map(|&(name, w, h)| phoenix_model::Attachment {
            filename: name.into(),
            url: viewer_sample_path(name, w, h).map_or_else(|| format!("https://example.invalid/{name}"), |p| format!("local/{}", p.display())).into(),
            width: w,
            height: h,
            is_image: true,
            size: u64::from(w) * u64::from(h) / 4,
            kind: phoenix_model::AttachmentKind::Image,
            ..Default::default()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_demo_tag_has_a_badge() {
        for p in PEOPLE {
            if let Some((g, tag, b)) = p.tag {
                assert!(!tag.is_empty() && b.len() == 32 && g > 0, "{}", p.name);
                assert_eq!(p.badge_url().as_deref(), Some(format!("{}/guild-tag-badges/{g}/{b}.png?size=16", phoenix_api::models::CDN_BASE).as_str()));
            }
            assert!(p.avatar_url().contains(&p.avatar.0.to_string()));
        }
    }

    #[test]
    fn stream_still_is_a_full_frame() {
        let img = stream_still(320, 180);
        let size = img.size(0);
        assert_eq!((size.width.0, size.height.0), (320, 180));
        let bytes = img.as_bytes(0).expect("frame");
        assert!(bytes.chunks(4).all(|p| p[3] == 255));
        assert!(bytes.chunks(4).any(|p| p[..3] != bytes[..3]));
    }

    #[test]
    fn demo_avatars_are_distinct() {
        let mut ids: Vec<u64> = PEOPLE.iter().map(|p| p.avatar.0).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), PEOPLE.len());
    }

    #[test]
    fn demo_urls_pass_the_media_host_filter() {
        assert!(urls().iter().all(|u| phoenix_discord::http::host_allowed(u)));
    }
}

#[cfg(test)]
mod sticker_tests {
    use super::*;
    use crate::{MockBackend, PARITY_GUILD};
    use futures::executor::block_on;
    use phoenix_backend::backend::Backend;
    use phoenix_model::{AttachmentKind, Id, StickerFormat};

    #[test]
    fn catalog_has_unique_guild_and_pack_stickers() {
        let backend = MockBackend::synchronous();
        let mut ids = std::collections::HashSet::new();
        for guild in &backend.inner.lock().unwrap().guilds {
            let stickers = backend.guild_stickers(guild.id);
            assert!(!stickers.is_empty());
            for sticker in stickers {
                assert_eq!(sticker.guild, Some(guild.id));
                assert_eq!(sticker.format, StickerFormat::Png);
                assert!(ids.insert(sticker.id));
            }
        }
        assert!(backend.guild_stickers(Id(0)).is_empty());
        let packs = block_on(backend.sticker_packs()).unwrap();
        assert!(!packs.is_empty());
        for pack in packs {
            assert!(ids.insert(pack.id));
            assert!(!pack.stickers.is_empty());
            for sticker in pack.stickers {
                assert_eq!(sticker.guild, None);
                assert_eq!(sticker.format, StickerFormat::Lottie);
                assert!(ids.insert(sticker.id));
            }
        }
    }

    #[test]
    fn picker_and_sent_stickers_render_from_local_bytes() {
        let backend = MockBackend::synchronous();
        let channel = backend.inner.lock().unwrap().channels.iter()
            .find(|c| c.guild == Some(PARITY_GUILD) && c.name.as_ref() == "general").unwrap().id;
        let client = AliasClient(gpui::http_client::FakeHttpClient::with_404_response());
        let mut stickers = backend.guild_stickers(PARITY_GUILD);
        for pack in block_on(backend.sticker_packs()).unwrap() {
            stickers.extend(pack.stickers);
        }
        let mut history = block_on(backend.load_messages(channel, None, u32::MAX)).unwrap();
        for sticker in stickers {
            let preview = phoenix_media::sticker_url(sticker.id.0, sticker.format)
                .unwrap_or_else(|| phoenix_media::lottie::url(sticker.id.0));
            block_on(backend.send_sticker(channel, sticker.id)).unwrap();
            let updated = block_on(backend.load_messages(channel, None, u32::MAX)).unwrap();
            assert_eq!(updated.len(), history.len() + 1);
            let sent = updated.last().unwrap();
            assert_eq!(sent.channel, channel);
            let [attachment] = sent.attachments.as_slice() else { panic!("expected one sticker") };
            assert_eq!(attachment.kind, AttachmentKind::Sticker(sticker.format));
            assert_eq!(attachment.url, preview);
            let mut response = block_on(client.get(&preview, Default::default(), true)).unwrap();
            assert!(response.status().is_success());
            let mut bytes = Vec::new();
            block_on(response.body_mut().read_to_end(&mut bytes)).unwrap();
            match sticker.format {
                StickerFormat::Png => {
                    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).unwrap();
                    assert!(image.to_rgba8().pixels().any(|pixel| pixel[3] > 0));
                }
                StickerFormat::Lottie => {
                    let root = serde_json::from_slice(&bytes).unwrap();
                    let renderer = gpui::SvgRenderer::new(Arc::new(()));
                    let image = phoenix_media::lottie::rasterize_value(&root, &renderer, 96, false).unwrap();
                    assert!(image.frame_count() > 1);
                    assert!(image.as_bytes(0).unwrap().as_chunks::<4>().0.iter().any(|pixel| pixel[3] > 0));
                }
                _ => panic!("unexpected demo sticker format"),
            }
            history = updated;
        }
    }
}
