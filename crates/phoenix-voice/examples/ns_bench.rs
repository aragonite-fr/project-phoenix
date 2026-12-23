use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use phoenix_voice::audio::processing::{BLOCK, ChainSettings, InputChain};

fn read_wav(path: &Path) -> Vec<f32> {
    let b = std::fs::read(path).expect("read wav");
    let mut i = 12;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let len = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        if id == b"data" {
            let end = (i + 8 + len).min(b.len());
            return b[i + 8..end].as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c) as f32 / 32768.0).collect();
        }
        i += 8 + len + (len & 1);
    }
    Vec::new()
}

fn write_wav(path: &Path, x: &[f32]) {
    let data: Vec<u8> = x.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
    let mut h = Vec::with_capacity(44 + data.len());
    h.extend_from_slice(b"RIFF");
    h.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes());
    h.extend_from_slice(&1u16.to_le_bytes());
    h.extend_from_slice(&1u16.to_le_bytes());
    h.extend_from_slice(&48_000u32.to_le_bytes());
    h.extend_from_slice(&96_000u32.to_le_bytes());
    h.extend_from_slice(&2u16.to_le_bytes());
    h.extend_from_slice(&16u16.to_le_bytes());
    h.extend_from_slice(b"data");
    h.extend_from_slice(&(data.len() as u32).to_le_bytes());
    h.extend_from_slice(&data);
    std::fs::write(path, h).expect("write wav");
}

fn settings(mode: &str) -> ChainSettings {
    match mode {
        "standard" => ChainSettings { noise_suppression: true, ..ChainSettings::OFF },
        "rnnoise" => ChainSettings { noise_cancellation: true, ..ChainSettings::OFF },
        _ => ChainSettings::OFF,
    }
}

fn main() {
    #[cfg(target_arch = "x86_64")]
    #[allow(deprecated)]
    // SAFETY: setting FTZ and DAZ in MXCSR only changes how this thread rounds denormals.
    unsafe {
        use std::arch::x86_64::{_mm_getcsr, _mm_setcsr};
        if std::env::var_os("NS_FTZ").is_some() {
            _mm_setcsr(_mm_getcsr() | 0x8040);
        }
    }
    let args: Vec<String> = std::env::args().collect();
    let (input, output, mode) = (PathBuf::from(&args[1]), PathBuf::from(&args[2]), args[3].as_str());
    std::fs::create_dir_all(&output).expect("mkdir");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&input).expect("dir").filter_map(|e| e.ok().map(|e| e.path())).collect();
    files.sort();
    let mut busy = Duration::ZERO;
    let mut worst = Duration::ZERO;
    let mut blocks = 0u64;
    let mut delay = 0usize;
    for f in &files {
        let x = read_wav(f);
        let mut y = Vec::with_capacity(x.len());
        let mut push = |blk: &[f32], took: Duration| {
            y.extend_from_slice(blk);
            busy += took;
            worst = worst.max(took);
            blocks += 1;
        };
        #[cfg(feature = "deepfilter")]
        let df_done = mode.starts_with("deepfilter");
        #[cfg(not(feature = "deepfilter"))]
        let df_done = false;
        #[cfg(feature = "deepfilter")]
        if df_done {
            let mut df = deep_filter_rt::tract::DfTract::default();
            if mode == "deepfilter-pass" {
                df.set_atten_lim(0.0);
            }
            if let Some(db) = mode.strip_prefix("deepfilter-lim").and_then(|v| v.parse::<f32>().ok()) {
                df.set_atten_lim(db);
            }
            delay = df.delay();
            let mut noisy = ndarray::Array2::<f32>::zeros((1, BLOCK));
            let mut enh = ndarray::Array2::<f32>::zeros((1, BLOCK));
            for c in x.chunks(BLOCK).chain(std::iter::repeat_n(&[0.0f32; BLOCK][..], delay.div_ceil(BLOCK))) {
                noisy.fill(0.0);
                noisy.row_mut(0).as_slice_mut().unwrap()[..c.len()].copy_from_slice(c);
                let t = Instant::now();
                df.process(noisy.view(), enh.view_mut()).expect("df");
                push(enh.row(0).as_slice().unwrap(), t.elapsed());
            }
        }
        if !df_done {
            let mut chain = InputChain::new(settings(mode), None);
            delay = chain.latency_samples();
            let mut blk = [0.0f32; BLOCK];
            for c in x.chunks(BLOCK).chain(std::iter::repeat_n(&[0.0f32; BLOCK][..], delay.div_ceil(BLOCK))) {
                blk.fill(0.0);
                blk[..c.len()].copy_from_slice(c);
                let t = Instant::now();
                chain.process(&mut blk);
                push(&blk, t.elapsed());
            }
        }
        let y: Vec<f32> = y.into_iter().skip(delay).take(x.len()).collect();
        write_wav(&output.join(f.file_name().unwrap()), &y);
    }
    let avg = busy.as_secs_f64() * 1e6 / blocks.max(1) as f64;
    println!("{mode} files={} blocks={blocks} avg_us={avg:.1} max_us={} cpu_pct={:.2} delay_ms={:.1}", files.len(), worst.as_micros(), avg / 100.0, delay as f64 / 48.0);
}
