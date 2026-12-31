//! Conversion speed: half a minute of stereo DSD64 and DSD128 converted to both PCM rates; prints how many times
//! faster than real time (run with `--release` for the real figure: `cargo test --release -p kompoz-dsd --test
//! speed -- --nocapture`).

use kompoz_dsd::{DsdToPcm, PcmRate};
use std::time::Instant;

#[test]
fn faster_than_real_time() {
    for (name, rate, pcm) in [
        ("DSD64 → 176.4 kHz", 2_822_400u32, PcmRate::High),
        ("DSD64 → 88.2 kHz", 2_822_400, PcmRate::Standard),
        ("DSD128 → 176.4 kHz", 5_644_800, PcmRate::High),
    ] {
        // (a debug build's run is short: its figure means nothing)
        let seconds = if cfg!(debug_assertions) { 2 } else { 30 };
        let mut x = 0x9E37_79B9u32;
        let dsd: Vec<u8> = (0..rate as usize / 8 * 2 * seconds)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x as u8
            })
            .collect();
        let mut c = DsdToPcm::new(rate, 2, pcm).unwrap();
        let mut out = Vec::with_capacity(16_384);
        let mut best = f64::MAX;
        for _ in 0..2 {
            c.reset();
            let t = Instant::now();
            let mut frames = 0;
            for piece in dsd.chunks(8192) {
                out.clear();
                frames += c.convert(piece, &mut out);
            }
            assert_eq!(frames, seconds * c.pcm_rate() as usize);
            best = best.min(t.elapsed().as_secs_f64());
        }
        let factor = seconds as f64 / best;
        eprintln!("{name}: {seconds} s of stereo converted in {:.1} ms: {factor:.0}x real time", best * 1000.0);
        // (only an optimized build's figure is the decoder's: a debug build on a busy runner may be slower than
        // real time and still right)
        if !cfg!(debug_assertions) {
            assert!(factor > 1.0, "{name}: slower than real time");
        }
    }
}
