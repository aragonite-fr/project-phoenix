use std::sync::Arc;

use gpui::{AnyElement, IntoElement, ParentElement, Styled, Window, div};
use phoenix_model::Id;
use phoenix_theme::generated::idx;
use phoenix_voice::media::VideoFrame;

use crate::call::{rotated_aspect, stream_id};
use crate::call_controls::t;

pub type VideoImage = Arc<gpui::RenderImage>;
type FrameCache = std::collections::HashMap<u64, (u64, VideoImage)>;
type Prepared = std::collections::HashMap<(bool, u64), (u64, VideoImage)>;
type PreviewJob = ((bool, u64), VideoFrame, u32, bool);

const CAMERA_SLOT: (bool, u64) = (false, u64::MAX);
const OWN_STREAM_SLOT: (bool, u64) = (true, u64::MAX);

thread_local! {
    static CAMERA_FRAME: std::cell::RefCell<Option<(u64, VideoImage)>> = const { std::cell::RefCell::new(None) };
    static REMOTE_FRAMES: std::cell::RefCell<FrameCache> = std::cell::RefCell::new(FrameCache::new());
    static RETIRED: std::cell::RefCell<(Vec<VideoImage>, Vec<VideoImage>)> = Default::default();
    static STREAM_FRAMES: std::cell::RefCell<FrameCache> = Default::default();
    static DEMO_STILLS: std::cell::RefCell<std::collections::HashMap<u64, VideoImage>> = Default::default();
    static PREVIEW_PENDING: std::cell::RefCell<std::collections::HashMap<(bool, u64), u64>> = Default::default();
}

pub fn mirrored_image(frame: Option<VideoFrame>) -> Option<VideoImage> {
    let Some(f) = frame else {
        prepared().lock().remove(&CAMERA_SLOT);
        retire(CAMERA_FRAME.with(|c| c.borrow_mut().take()));
        return None;
    };
    if let Some((pts, img)) = CAMERA_FRAME.with(|c| c.borrow().clone())
        && pts == f.pts_us
    {
        return Some(img);
    }
    let previous = CAMERA_FRAME.with(|c| c.borrow().as_ref().map(|(_, img)| img.clone()));
    let pts = f.pts_us;
    let (img, fresh) = preview_image(CAMERA_SLOT, f, 2, true, previous)?;
    if fresh {
        retire(CAMERA_FRAME.with(|c| c.borrow_mut().replace((pts, img.clone()))));
    }
    Some(img)
}

fn sampled_image(slot: (bool, u64), f: &VideoFrame, step: u32, mirror: bool) -> Option<VideoImage> {
    let rgba = image::RgbaImage::from_raw(
        f.width / step,
        f.height / step,
        sample_swapped(f, step, mirror)?,
    )?;
    Some(Arc::new(
        gpui::RenderImage::new(vec![image::Frame::new(rgba)]).with_stream(stream_id(slot)),
    ))
}

fn preview_worker() -> Option<&'static std::sync::mpsc::SyncSender<PreviewJob>> {
    static W: std::sync::OnceLock<Option<std::sync::mpsc::SyncSender<PreviewJob>>> =
        std::sync::OnceLock::new();
    W.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::sync_channel::<PreviewJob>(2);
        std::thread::Builder::new()
            .name("phoenix-video-preview".into())
            .spawn(move || {
                for (slot, f, step, mirror) in rx {
                    if let Some(img) = sampled_image(slot, &f, step, mirror) {
                        let old = prepared().lock().insert(slot, (f.pts_us, img));
                        drop(old);
                    }
                }
            })
            .ok()
            .map(|_| tx)
    })
    .as_ref()
}

fn preview_image(
    slot: (bool, u64),
    f: VideoFrame,
    step: u32,
    mirror: bool,
    previous: Option<VideoImage>,
) -> Option<(VideoImage, bool)> {
    if let Some(img) = take_prepared(slot.0, slot.1, f.pts_us) {
        return Some((img, true));
    }
    let Some(previous) = previous else {
        return sampled_image(slot, &f, step, mirror).map(|img| (img, true));
    };
    let pts = f.pts_us;
    let fresh = PREVIEW_PENDING.with(|p| p.borrow_mut().insert(slot, pts) != Some(pts));
    if fresh && preview_worker().is_none_or(|w| w.try_send((slot, f, step, mirror)).is_err()) {
        PREVIEW_PENDING.with(|p| p.borrow_mut().remove(&slot));
    }
    Some((previous, false))
}

pub fn sample_swapped(f: &VideoFrame, step: u32, mirror: bool) -> Option<Vec<u8>> {
    let (sw, w, h) = (
        f.width as usize,
        (f.width / step) as usize,
        (f.height / step) as usize,
    );
    let step = step as usize;
    if w == 0 || h == 0 {
        return Some(Vec::new());
    }
    let src = f
        .data
        .get(..((h - 1) * step * sw + (w - 1) * step + 1) * 4)?;
    let mut buf = vec![0u8; w * h * 4];
    for (y, out) in buf.chunks_exact_mut(w * 4).enumerate() {
        let row = &src[y * step * sw * 4..];
        for (x, o) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let sx = if mirror { w - 1 - x } else { x };
            let p = &row[sx * step * 4..sx * step * 4 + 4];
            o.copy_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
    }
    Some(buf)
}

fn retire(old: Option<(u64, VideoImage)>) {
    if let Some((_, img)) = old {
        RETIRED.with(|r| r.borrow_mut().0.push(img));
    }
}

pub fn release_video_images(window: &mut Window, cx: &mut gpui::App) {
    let aged = RETIRED.with(|r| {
        let mut r = r.borrow_mut();
        let fresh = std::mem::take(&mut r.0);
        std::mem::replace(&mut r.1, fresh)
    });
    for img in aged {
        cx.drop_image(img, Some(window));
    }
}

pub fn remote_aspect(frame: Option<VideoFrame>, rotation: u16) -> Option<f32> {
    let f = frame.filter(|f| f.height > 0 && f.width > 0)?;
    Some(rotated_aspect(f.width, f.height, rotation))
}

pub fn video_loading() -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .child(
            div()
                .w_full()
                .aspect_ratio(16. / 9.)
                .opacity(0.6)
                .bg(gpui::linear_gradient(
                    120.,
                    gpui::linear_color_stop(t(idx::PRIMARY_730), 0.),
                    gpui::linear_color_stop(t(idx::PRIMARY_660), 1.),
                )),
        )
        .into_any_element()
}

fn prepared() -> &'static parking_lot::Mutex<Prepared> {
    static P: std::sync::OnceLock<parking_lot::Mutex<Prepared>> = std::sync::OnceLock::new();
    P.get_or_init(Default::default)
}

fn take_prepared(stream: bool, user: u64, key: u64) -> Option<VideoImage> {
    let mut p = prepared().lock();
    match p.get(&(stream, user)) {
        Some((k, _)) if *k == key => p.remove(&(stream, user)).map(|(_, img)| img),
        _ => None,
    }
}

pub fn frame_sink(
    stream: bool,
    user: u64,
    rotation_of: fn(u64) -> u16,
) -> phoenix_voice::media::ffmpeg::FrameSink {
    Arc::new(move |f: &VideoFrame, buf: Vec<u8>| {
        let rotation = if stream { 0 } else { rotation_of(user) };
        let key = f.pts_us ^ (u64::from(rotation) << 60);
        let (w, h, data) = if matches!(rotation, 90 | 180 | 270) {
            let r = phoenix_voice::media::rotate_frame(f, rotation);
            (r.width, r.height, r.data.to_vec())
        } else {
            (f.width, f.height, buf)
        };
        let Some(rgba) = image::RgbaImage::from_raw(w, h, data) else {
            return;
        };
        let img = Arc::new(
            gpui::RenderImage::new(vec![image::Frame::new(rgba)])
                .with_stream(stream_id((stream, user))),
        );
        let old = prepared().lock().insert((stream, user), (key, img));
        drop(old);
    })
}

pub fn remote_image(user: Id, frame: Option<VideoFrame>, rotation: u16) -> Option<VideoImage> {
    let Some(f) = frame else {
        prepared().lock().remove(&(false, user.0));
        retire(REMOTE_FRAMES.with(|c| c.borrow_mut().remove(&user.0)));
        return None;
    };
    let key = f.pts_us ^ (u64::from(rotation) << 60);
    if let Some((pts, img)) = REMOTE_FRAMES.with(|c| c.borrow().get(&user.0).cloned())
        && pts == key
    {
        return Some(img);
    }
    let img = match take_prepared(false, user.0, key) {
        Some(img) => img,
        None => {
            let f = phoenix_voice::media::rotate_frame(&f, rotation);
            let frame = image::Frame::new(image::RgbaImage::from_raw(
                f.width,
                f.height,
                f.data.to_vec(),
            )?);
            Arc::new(gpui::RenderImage::new(vec![frame]).with_stream(stream_id((false, user.0))))
        }
    };
    retire(REMOTE_FRAMES.with(|c| c.borrow_mut().insert(user.0, (key, img.clone()))));
    Some(img)
}

pub fn set_demo_still(owner: Id, img: Option<VideoImage>) {
    DEMO_STILLS.with(|m| match img {
        Some(i) => {
            m.borrow_mut().insert(owner.0, i);
        }
        None => {
            m.borrow_mut().remove(&owner.0);
        }
    });
}

pub fn demo_still(owner: Id) -> Option<VideoImage> {
    DEMO_STILLS.with(|m| m.borrow().get(&owner.0).cloned())
}

pub fn stream_image(owner: Id, own: bool, frame: Option<VideoFrame>) -> Option<VideoImage> {
    let Some(f) = frame else {
        prepared().lock().remove(&if own {
            OWN_STREAM_SLOT
        } else {
            (true, owner.0)
        });
        retire(STREAM_FRAMES.with(|c| c.borrow_mut().remove(&owner.0)));
        return None;
    };
    if let Some((pts, img)) = STREAM_FRAMES.with(|c| c.borrow().get(&owner.0).cloned())
        && pts == f.pts_us
    {
        return Some(img);
    }
    if !own && let Some(img) = take_prepared(true, owner.0, f.pts_us) {
        retire(STREAM_FRAMES.with(|c| c.borrow_mut().insert(owner.0, (f.pts_us, img.clone()))));
        return Some(img);
    }
    let pts = f.pts_us;
    let img = if own {
        let step = if f.width > 1280 { 2 } else { 1 };
        let previous = STREAM_FRAMES.with(|c| c.borrow().get(&owner.0).map(|(_, img)| img.clone()));
        let (img, fresh) = preview_image(OWN_STREAM_SLOT, f, step, false, previous)?;
        if !fresh {
            return Some(img);
        }
        img
    } else {
        let rgba = image::RgbaImage::from_raw(f.width, f.height, f.data.to_vec())?;
        Arc::new(
            gpui::RenderImage::new(vec![image::Frame::new(rgba)])
                .with_stream(stream_id((true, owner.0))),
        )
    };
    retire(STREAM_FRAMES.with(|c| c.borrow_mut().insert(owner.0, (pts, img.clone()))));
    Some(img)
}

#[cfg(test)]
mod tests {
    #[test]
    fn sampled_previews_match_the_per_pixel_reference() {
        for (fw, fh) in [(7u32, 5u32), (8, 6), (1, 1), (1281, 721)] {
            let data: Vec<u8> = (0..fw * fh * 4).map(|i| (i * 31 % 251) as u8).collect();
            let f = phoenix_voice::media::VideoFrame {
                width: fw,
                height: fh,
                pts_us: 1,
                data: data.into(),
            };
            for (step, mirror) in [(2, true), (1, false), (2, false)] {
                let (w, h) = (fw / step, fh / step);
                let mut want = Vec::new();
                for y in 0..h {
                    for x in 0..w {
                        let sx = if mirror { w - 1 - x } else { x };
                        let i = ((y * step * fw + sx * step) * 4) as usize;
                        want.extend_from_slice(&[
                            f.data[i + 2],
                            f.data[i + 1],
                            f.data[i],
                            f.data[i + 3],
                        ]);
                    }
                }
                assert_eq!(
                    super::sample_swapped(&f, step, mirror),
                    Some(want),
                    "{fw}x{fh} {step} {mirror}"
                );
            }
        }
    }

    #[test]
    fn replaced_video_frames_are_queued_for_atlas_release() {
        let img = std::sync::Arc::new(gpui::RenderImage::new(vec![image::Frame::new(
            image::RgbaImage::new(2, 2),
        )]));
        super::retire(Some((1, img.clone())));
        super::retire(None);
        assert_eq!(super::RETIRED.with(|r| r.borrow().0.len()), 1);
        assert_eq!(std::sync::Arc::strong_count(&img), 2);
    }
}
