use std::sync::Arc;

use tract_onnx::prelude::*;

use super::VideoFrame;
use crate::{Error, Result};

const MODEL: &[u8] = include_bytes!("../../assets/segmentation/selfie_segmenter_landscape.onnx");
const WIDTH: usize = 256;
const HEIGHT: usize = 144;

#[derive(Debug, Clone, PartialEq)]
pub struct Mask {
    pub width: u32,
    pub height: u32,
    pub data: Vec<f32>,
}

pub trait Segmenter: Send {
    fn mask(&mut self, frame: &VideoFrame) -> Result<Mask>;
}

pub struct SelfieSegmenter {
    model: Arc<TypedRunnableModel>,
}

fn failed(e: TractError) -> Error {
    Error::Segmentation(format!("{e:#}"))
}

impl SelfieSegmenter {
    pub fn new() -> Result<Self> {
        let model = tract_onnx::onnx()
            .with_ignore_value_info(true)
            .model_for_read(&mut &MODEL[..])
            .and_then(|m| m.with_input_fact(0, f32::fact([1, 3, HEIGHT, WIDTH]).into()))
            .and_then(|m| m.into_optimized())
            .and_then(|m| m.into_runnable())
            .map_err(failed)?;
        Ok(Self { model })
    }
}

fn span(i: usize, from: usize, to: usize) -> std::ops::Range<usize> {
    let start = i * from / to;
    start..((i + 1) * from / to).max(start + 1)
}

fn input_planes(frame: &VideoFrame) -> Result<Vec<f32>> {
    let (w, h) = (frame.width as usize, frame.height as usize);
    if w == 0 || h == 0 || frame.data.len() < w * h * 4 {
        return Err(Error::Segmentation(format!("frame of {w}x{h} holds {} bytes", frame.data.len())));
    }
    let mut planes = vec![0.0f32; 3 * WIDTH * HEIGHT];
    for y in 0..HEIGHT {
        let rows = span(y, h, HEIGHT);
        for x in 0..WIDTH {
            let columns = span(x, w, WIDTH);
            let mut sum = [0u64; 3];
            for row in rows.clone() {
                for px in frame.data[(row * w + columns.start) * 4..(row * w + columns.end) * 4].as_chunks::<4>().0 {
                    for c in 0..3 {
                        sum[c] += u64::from(px[c]);
                    }
                }
            }
            let scale = 1.0 / (255.0 * (rows.len() * columns.len()) as f32);
            for c in 0..3 {
                planes[c * WIDTH * HEIGHT + y * WIDTH + x] = sum[c] as f32 * scale;
            }
        }
    }
    Ok(planes)
}

impl Segmenter for SelfieSegmenter {
    fn mask(&mut self, frame: &VideoFrame) -> Result<Mask> {
        let input = Tensor::from_shape(&[1, 3, HEIGHT, WIDTH], &input_planes(frame)?).map_err(failed)?;
        let outputs = self.model.run(tvec!(input.into())).map_err(failed)?;
        let values = outputs[0].to_plain_array_view::<f32>().map_err(failed)?;
        if values.len() != WIDTH * HEIGHT {
            return Err(Error::Segmentation(format!("unexpected mask shape {:?}", values.shape())));
        }
        Ok(Mask { width: WIDTH as u32, height: HEIGHT as u32, data: values.iter().map(|v| v.clamp(0.0, 1.0)).collect() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn portrait() -> VideoFrame {
        let file = std::io::BufReader::new(std::io::Cursor::new(include_bytes!("../../assets/segmentation/portrait.png")));
        let mut reader = png::Decoder::new(file).read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        let channels = info.color_type.samples();
        assert!(info.bit_depth == png::BitDepth::Eight && channels >= 3);
        let data: Vec<u8> = buf[..info.buffer_size()].chunks_exact(channels).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        VideoFrame { width: info.width, height: info.height, pts_us: 0, data: data.into() }
    }

    fn at(mask: &Mask, x: f32, y: f32) -> f32 {
        let (x, y) = ((x * mask.width as f32) as u32, (y * mask.height as f32) as u32);
        mask.data[(y * mask.width + x) as usize]
    }

    #[test]
    fn portrait_is_foreground_at_the_face_and_background_in_the_corners() {
        let mask = SelfieSegmenter::new().unwrap().mask(&portrait()).unwrap();
        assert_eq!(mask.data.len(), (mask.width * mask.height) as usize);
        let face = at(&mask, 0.44, 0.22);
        let corners = [at(&mask, 0.02, 0.02), at(&mask, 0.97, 0.02)];
        assert!(face > 0.8, "face {face}");
        assert!(corners.iter().all(|c| *c < 0.2), "corners {corners:?}");
    }

    #[test]
    fn plain_image_has_an_almost_empty_mask() {
        let data: Vec<u8> = [90u8, 120, 150, 255].repeat(640 * 360);
        let frame = VideoFrame { width: 640, height: 360, pts_us: 0, data: data.into() };
        let mask = SelfieSegmenter::new().unwrap().mask(&frame).unwrap();
        let covered = mask.data.iter().filter(|v| **v > 0.5).count() as f32 / mask.data.len() as f32;
        assert!(covered < 0.02, "covered {covered}");
    }

    #[test]
    fn short_frame_is_refused() {
        let frame = VideoFrame { width: 64, height: 36, pts_us: 0, data: vec![0u8; 16].into() };
        assert!(SelfieSegmenter::new().unwrap().mask(&frame).is_err());
    }
}
