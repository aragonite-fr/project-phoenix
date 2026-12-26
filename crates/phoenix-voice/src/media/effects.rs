use std::sync::{Arc, Mutex, PoisonError};

use super::VideoFrame;
use super::background::{Mask, Segmenter, SelfieSegmenter};
use crate::Result;

const SHRINK: usize = 4;

#[derive(Debug, Clone, Default)]
pub enum Effect {
    #[default]
    None,
    Blur,
    Image(Arc<VideoFrame>),
}

pub type EffectHandle = Arc<Mutex<Effect>>;

pub type SegmenterLoader = Box<dyn FnMut() -> Result<Box<dyn Segmenter>> + Send>;

enum Model {
    Unloaded,
    Ready(Box<dyn Segmenter>),
    Failed,
}

struct Cover {
    source: Arc<VideoFrame>,
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

pub struct Compositor {
    effect: EffectHandle,
    load: SegmenterLoader,
    model: Model,
    mask: Option<Mask>,
    size: (u32, u32),
    cover: Option<Cover>,
}

impl Compositor {
    pub fn new(effect: EffectHandle) -> Self {
        Self::with_loader(effect, Box::new(|| Ok(Box::new(SelfieSegmenter::new()?) as Box<dyn Segmenter>)))
    }

    pub fn with_loader(effect: EffectHandle, load: SegmenterLoader) -> Self {
        Self { effect, load, model: Model::Unloaded, mask: None, size: (0, 0), cover: None }
    }

    fn reset(&mut self) {
        self.model = Model::Unloaded;
        self.mask = None;
        self.cover = None;
    }

    pub fn apply(&mut self, frame: &VideoFrame) -> VideoFrame {
        let effect = self.effect.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if matches!(effect, Effect::None) {
            self.reset();
            return frame.clone();
        }
        let (w, h) = (frame.width as usize, frame.height as usize);
        let len = w * h * 4;
        if len == 0 || frame.data.len() < len {
            return VideoFrame { data: [0, 0, 0, 255].repeat(w * h).into(), ..*frame };
        }
        if self.size != (frame.width, frame.height) {
            self.size = (frame.width, frame.height);
            self.mask = None;
        }
        self.update_mask(frame);
        let data = match &self.mask {
            None => blurred(&frame.data[..len], w, h, (w / SHRINK / 20).max(4)),
            Some(mask) => {
                let mut out = match &effect {
                    Effect::Image(source) if usable(source) => {
                        if !self.cover.as_ref().is_some_and(|c| Arc::ptr_eq(&c.source, source) && (c.width, c.height) == (w, h)) {
                            self.cover = Some(Cover { source: source.clone(), width: w, height: h, pixels: cover(source, w, h) });
                        }
                        self.cover.as_ref().map(|c| c.pixels.clone()).unwrap_or_else(|| vec![0; len])
                    }
                    _ => blurred(&frame.data[..len], w, h, (w / SHRINK / 40).max(2)),
                };
                composite(&mut out, &frame.data[..len], mask, w, h);
                out
            }
        };
        VideoFrame { width: frame.width, height: frame.height, pts_us: frame.pts_us, data: data.into() }
    }

    fn update_mask(&mut self, frame: &VideoFrame) {
        if matches!(self.model, Model::Unloaded) {
            self.model = match (self.load)() {
                Ok(model) => Model::Ready(model),
                Err(error) => {
                    tracing::warn!(%error, "camera background: segmentation unavailable, blurring the whole image");
                    Model::Failed
                }
            };
        }
        let Model::Ready(model) = &mut self.model else {
            self.mask = None;
            return;
        };
        match model.mask(frame) {
            Ok(mut next) if next.width > 0 && next.height > 0 && next.data.len() == next.width as usize * next.height as usize => {
                if let Some(previous) = self.mask.as_ref().filter(|p| (p.width, p.height) == (next.width, next.height)) {
                    for (value, old) in next.data.iter_mut().zip(&previous.data) {
                        if *value > *old {
                            *value = old + (*value - old) * 0.6;
                        }
                    }
                }
                self.mask = Some(next);
            }
            Ok(_) => self.mask = None,
            Err(error) => {
                tracing::debug!(%error, "camera background: segmentation failed");
                self.mask = None;
            }
        }
    }
}

fn usable(image: &VideoFrame) -> bool {
    let len = image.width as usize * image.height as usize * 4;
    len > 0 && image.data.len() >= len
}

fn taps(to: usize, from: usize, position: impl Fn(usize) -> f32) -> Vec<(usize, usize, u32)> {
    (0..to)
        .map(|i| {
            let p = position(i).clamp(0.0, (from - 1) as f32);
            let first = p as usize;
            (first, (first + 1).min(from - 1), ((p - first as f32) * 256.0) as u32)
        })
        .collect()
}

fn stretch(to: usize, from: usize) -> Vec<(usize, usize, u32)> {
    taps(to, from, |i| (i as f32 + 0.5) * from as f32 / to as f32 - 0.5)
}

fn resample(source: &[u8], stride: usize, columns: &[(usize, usize, u32)], rows: &[(usize, usize, u32)]) -> Vec<u8> {
    let line = |y: usize, out: &mut Vec<u16>| {
        let row = &source[y * stride * 4..];
        out.clear();
        for &(left, right, fx) in columns {
            let (l, r) = (&row[left * 4..left * 4 + 4], &row[right * 4..right * 4 + 4]);
            out.extend((0..4).map(|c| (u32::from(l[c]) * (256 - fx) + u32::from(r[c]) * fx) as u16));
        }
    };
    let mut out = Vec::with_capacity(columns.len() * rows.len() * 4);
    let (mut upper, mut lower) = (Vec::new(), Vec::new());
    let mut held = None;
    for &(top, bottom, fy) in rows {
        if held != Some((top, bottom)) {
            line(top, &mut upper);
            line(bottom, &mut lower);
            held = Some((top, bottom));
        }
        out.extend(upper.iter().zip(&lower).map(|(&a, &b)| ((u32::from(a) * (256 - fy) + u32::from(b) * fy) >> 16) as u8));
    }
    out
}

fn cover(image: &VideoFrame, w: usize, h: usize) -> Vec<u8> {
    let (iw, ih) = (image.width as usize, image.height as usize);
    if (iw, ih) == (w, h) {
        return image.data[..w * h * 4].to_vec();
    }
    let scale = (w as f32 / iw as f32).max(h as f32 / ih as f32);
    let columns = taps(w, iw, |x| (x as f32 + 0.5 - w as f32 / 2.0) / scale + iw as f32 / 2.0 - 0.5);
    let rows = taps(h, ih, |y| (y as f32 + 0.5 - h as f32 / 2.0) / scale + ih as f32 / 2.0 - 0.5);
    resample(&image.data, iw, &columns, &rows)
}

fn blurred(source: &[u8], w: usize, h: usize, radius: usize) -> Vec<u8> {
    let (sw, sh) = (w.div_ceil(SHRINK), h.div_ceil(SHRINK));
    let mut small = Vec::with_capacity(sw * sh * 4);
    for y in 0..sh {
        let rows = y * SHRINK..((y + 1) * SHRINK).min(h);
        for x in 0..sw {
            let columns = x * SHRINK..((x + 1) * SHRINK).min(w);
            let mut sum = [0u32; 4];
            for row in rows.clone() {
                for px in source[(row * w + columns.start) * 4..(row * w + columns.end) * 4].as_chunks::<4>().0 {
                    for c in 0..4 {
                        sum[c] += u32::from(px[c]);
                    }
                }
            }
            let count = (rows.len() * columns.len()) as u32;
            small.extend(sum.map(|s| (s / count) as u8));
        }
    }
    let mut scratch = vec![0; small.len()];
    for _ in 0..3 {
        box_pass(&small, &mut scratch, sh, sw, 1, sw, radius);
        box_pass(&scratch, &mut small, sw, sh, sw, 1, radius);
    }
    resample(&small, sw, &stretch(w, sw), &stretch(h, sh))
}

fn box_pass(from: &[u8], to: &mut [u8], lines: usize, length: usize, step: usize, line_step: usize, radius: usize) {
    let window = 2 * radius + 1;
    let inverse = (1 << 24) / window as u32 + 1;
    let (from, _) = from.as_chunks::<4>();
    let (to, _) = to.as_chunks_mut::<4>();
    for line in 0..lines {
        let at = |i: usize| line * line_step + i.min(length - 1) * step;
        let mut sum = [0u32; 4];
        for k in 0..window {
            let px = from[at(k.saturating_sub(radius))];
            sum = std::array::from_fn(|c| sum[c] + u32::from(px[c]));
        }
        for i in 0..length {
            to[at(i)] = sum.map(|s| ((s * inverse) >> 24) as u8);
            let (next, old) = (from[at(i + radius + 1)], from[at(i.saturating_sub(radius))]);
            sum = std::array::from_fn(|c| sum[c] + u32::from(next[c]) - u32::from(old[c]));
        }
    }
}

fn composite(background: &mut [u8], person: &[u8], mask: &Mask, w: usize, h: usize) {
    let (mw, mh) = (mask.width as usize, mask.height as usize);
    let weights: Vec<u32> = mask.data.iter().map(|v| (((v - 0.2) / 0.6).clamp(0.0, 1.0) * 256.0) as u32).collect();
    let columns = stretch(w, mw);
    for (y, &(top, bottom, fy)) in stretch(h, mh).iter().enumerate() {
        for (x, &(left, right, fx)) in columns.iter().enumerate() {
            let a = weights[top * mw + left] * (256 - fx) + weights[top * mw + right] * fx;
            let b = weights[bottom * mw + left] * (256 - fx) + weights[bottom * mw + right] * fx;
            let alpha = (a * (256 - fy) + b * fy) >> 16;
            let at = (y * w + x) * 4;
            for c in 0..4 {
                background[at + c] = ((u32::from(person[at + c]) * alpha + u32::from(background[at + c]) * (256 - alpha)) >> 8) as u8;
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use super::*;
    use crate::Error;

    pub(crate) struct LeftHalf;

    impl Segmenter for LeftHalf {
        fn mask(&mut self, _: &VideoFrame) -> Result<Mask> {
            Ok(Mask { width: 8, height: 4, data: (0..32).map(|i| if i % 8 < 4 { 1.0 } else { 0.0 }).collect() })
        }
    }

    struct Broken;

    impl Segmenter for Broken {
        fn mask(&mut self, _: &VideoFrame) -> Result<Mask> {
            Err(Error::Segmentation("broken".into()))
        }
    }

    const W: usize = 64;
    const H: usize = 36;

    fn checkers() -> VideoFrame {
        let data: Vec<u8> = (0..W * H).flat_map(|i| if (i % W + i / W).is_multiple_of(2) { [255, 255, 255, 255] } else { [0, 0, 0, 255] }).collect();
        VideoFrame { width: W as u32, height: H as u32, pts_us: 7, data: data.into() }
    }

    fn red() -> Effect {
        Effect::Image(Arc::new(VideoFrame { width: 3, height: 3, pts_us: 0, data: [200, 0, 0, 255].repeat(9).into() }))
    }

    fn compositor(effect: Effect, model: fn() -> Result<Box<dyn Segmenter>>) -> (Compositor, EffectHandle) {
        let handle: EffectHandle = Arc::new(Mutex::new(effect));
        (Compositor::with_loader(handle.clone(), Box::new(model)), handle)
    }

    fn original_pixels(out: &VideoFrame, source: &VideoFrame) -> usize {
        out.data.as_chunks::<4>().0.iter().zip(source.data.as_chunks::<4>().0).filter(|(a, b)| a == b).count()
    }

    #[test]
    fn the_person_is_untouched_and_the_background_replaced() {
        let source = checkers();
        let (mut c, _) = compositor(red(), || Ok(Box::new(LeftHalf)));
        let out = c.apply(&source);
        assert_eq!((out.width, out.height, out.pts_us), (source.width, source.height, 7));
        for y in 0..H {
            for x in 0..W {
                let at = (y * W + x) * 4;
                if x < W / 4 {
                    assert_eq!(out.data[at..at + 4], source.data[at..at + 4], "person {x} {y}");
                } else if x > 3 * W / 4 {
                    assert_eq!(out.data[at..at + 4], [200, 0, 0, 255], "background {x} {y}");
                }
            }
        }
    }

    #[test]
    fn a_failing_model_blurs_the_whole_image_from_the_first_frame() {
        let source = checkers();
        for model in [(|| Ok(Box::new(Broken) as Box<dyn Segmenter>)) as fn() -> Result<Box<dyn Segmenter>>, || Err(Error::Segmentation("no model".into()))] {
            for effect in [Effect::Blur, red()] {
                let (mut c, _) = compositor(effect, model);
                for _ in 0..3 {
                    let out = c.apply(&source);
                    assert_eq!(original_pixels(&out, &source), 0);
                    assert!(out.data.as_chunks::<4>().0.iter().all(|p| (60..=195).contains(&p[0])), "background still readable");
                }
            }
        }
    }

    #[test]
    fn a_mask_of_the_wrong_size_blurs_the_whole_image() {
        struct Short;
        impl Segmenter for Short {
            fn mask(&mut self, _: &VideoFrame) -> Result<Mask> {
                Ok(Mask { width: 8, height: 4, data: vec![1.0; 3] })
            }
        }
        let source = checkers();
        let (mut c, _) = compositor(Effect::Blur, || Ok(Box::new(Short)));
        assert_eq!(original_pixels(&c.apply(&source), &source), 0);
    }

    #[test]
    fn a_short_frame_never_passes_through() {
        let source = VideoFrame { width: 4, height: 4, pts_us: 0, data: vec![9; 12].into() };
        let (mut c, _) = compositor(Effect::Blur, || Ok(Box::new(LeftHalf)));
        assert_eq!(c.apply(&source).data.as_ref(), [0, 0, 0, 255].repeat(16));
    }

    #[test]
    fn no_effect_keeps_the_frame_and_loads_no_model() {
        static LOADS: AtomicUsize = AtomicUsize::new(0);
        let source = checkers();
        let (mut c, handle) = compositor(Effect::None, || {
            LOADS.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(LeftHalf))
        });
        assert!(Arc::ptr_eq(&c.apply(&source).data, &source.data));
        assert_eq!(LOADS.load(Ordering::SeqCst), 0);
        *handle.lock().unwrap() = Effect::Blur;
        assert_ne!(c.apply(&source).data, source.data);
        assert_eq!(LOADS.load(Ordering::SeqCst), 1);
        *handle.lock().unwrap() = Effect::None;
        assert!(Arc::ptr_eq(&c.apply(&source).data, &source.data));
        assert!(matches!(c.model, Model::Unloaded));
    }

    #[test]
    fn background_is_covered_at_once_and_uncovered_gradually() {
        struct Steps(Vec<f32>);
        impl Segmenter for Steps {
            fn mask(&mut self, _: &VideoFrame) -> Result<Mask> {
                Ok(Mask { width: 1, height: 1, data: vec![self.0.remove(0)] })
            }
        }
        let source = checkers();
        let (mut c, _) = compositor(red(), || Ok(Box::new(Steps(vec![1.0, 0.0, 1.0]))));
        assert_eq!(c.apply(&source).data, source.data);
        assert!(c.apply(&source).data.as_chunks::<4>().0.iter().all(|p| *p == [200, 0, 0, 255]));
        c.apply(&source);
        assert_eq!(c.mask.as_ref().unwrap().data, vec![0.6]);
    }

    #[test]
    fn a_moving_person_never_uncovers_the_room_even_with_a_slow_model() {
        struct SlowWhite;
        impl Segmenter for SlowWhite {
            fn mask(&mut self, frame: &VideoFrame) -> Result<Mask> {
                std::thread::sleep(Duration::from_millis(60));
                let data = frame.data.as_chunks::<4>().0.iter().map(|p| if p[0] == 255 { 1.0 } else { 0.0 }).collect();
                Ok(Mask { width: frame.width, height: frame.height, data })
            }
        }
        let standing_at = |left: usize| {
            let data: Vec<u8> = (0..W * H).flat_map(|i| if (left..left + 16).contains(&(i % W)) { [255; 4] } else { [(i % 97) as u8, 90, 30, 255] }).collect();
            VideoFrame { width: W as u32, height: H as u32, pts_us: 0, data: data.into() }
        };
        let (mut c, _) = compositor(red(), || Ok(Box::new(SlowWhite)));
        for left in [0, 24, 48, 8] {
            let source = standing_at(left);
            let out = c.apply(&source);
            for (at, (got, real)) in out.data.as_chunks::<4>().0.iter().zip(source.data.as_chunks::<4>().0).enumerate() {
                if !(left..left + 16).contains(&(at % W)) {
                    assert_ne!(got, real, "room visible at {at}, person at {left}");
                    assert_eq!(*got, [200, 0, 0, 255], "stale person at {at}, person at {left}");
                }
            }
        }
    }

    #[test]
    #[ignore = "timing, run in release"]
    fn timing_720p() {
        let data: Vec<u8> = (0..1280 * 720).flat_map(|i| [(i % 251) as u8, (i % 241) as u8, (i % 239) as u8, 255]).collect();
        let frame = VideoFrame { width: 1280, height: 720, pts_us: 0, data: data.into() };
        for effect in [Effect::Blur, red()] {
            let mut c = Compositor::new(Arc::new(Mutex::new(effect)));
            c.apply(&frame);
            let start = Instant::now();
            for _ in 0..40 {
                c.apply(&frame);
            }
            eprintln!("720p: {:.1} ms/frame", start.elapsed().as_secs_f64() * 1000.0 / 40.0);
        }
    }
}
