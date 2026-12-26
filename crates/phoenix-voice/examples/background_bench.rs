use std::time::Instant;

use phoenix_voice::media::background::{Segmenter, SelfieSegmenter};
use phoenix_voice::media::testsrc::TestPattern;

const RUNS: usize = 300;

fn main() {
    let start = Instant::now();
    let mut segmenter = SelfieSegmenter::new().expect("load model");
    println!("load_ms={:.1}", start.elapsed().as_secs_f64() * 1e3);
    for (width, height) in [(640, 360), (1280, 720), (1920, 1080)] {
        let mut source = TestPattern::new(width, height, 30);
        let mut times: Vec<f64> = (0..RUNS)
            .map(|_| {
                let frame = source.frame();
                let start = Instant::now();
                std::hint::black_box(segmenter.mask(&frame).expect("mask"));
                start.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!("{width}x{height} runs={RUNS} median_ms={:.2} p95_ms={:.2} max_ms={:.2}", times[RUNS / 2], times[RUNS * 95 / 100], times[RUNS - 1]);
    }
}
