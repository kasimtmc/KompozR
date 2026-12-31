//! Decoding speed: CD audio and high-resolution audio as the tests' encoder writes them at the normal, high, extra
//! high and insane levels, decoded to `f32` frame by frame; prints how many times faster than real time (run with
//! `--release` for the real figure, of a minute each: `cargo test --release -p kompoz-ape --test speed --
//! --nocapture`).

mod common;

use std::time::Instant;

use common::encoder::{Params, encode};
use common::{Kind, packets, signal};
use kompoz_ape::ApeDecoder;

#[test]
fn faster_than_real_time() {
    let seconds = if cfg!(debug_assertions) { 2 } else { 60 };
    for (name, level, bits, rate) in [
        ("normal-cd", 2000, 16, 44100),
        ("extra-high-cd", 4000, 16, 44100),
        ("insane-cd", 5000, 16, 44100),
        ("high-hires", 3000, 24, 96000),
    ] {
        let n = rate as usize * seconds;
        let src = signal(Kind::Music, 2, bits, n, 1);
        let mut p = Params::new(3990, level, bits as u16, 2);
        p.rate = rate;
        p.blocks_per_frame = 73728 * 4;
        let file = encode(&p, &src);
        drop(src);
        let (config, _, packets) = packets(&file);
        let mut d = ApeDecoder::new(&config).unwrap();
        let mut out = Vec::with_capacity(73728 * 8);
        let mut best = f64::MAX;
        for _ in 0..2 {
            let t = Instant::now();
            let mut samples = 0;
            for f in &packets {
                out.clear();
                samples += d.decode(f, &mut out).unwrap();
            }
            assert_eq!(samples, n);
            best = best.min(t.elapsed().as_secs_f64());
        }
        let factor = seconds as f64 / best;
        eprintln!(
            "{name}: {seconds} s of stereo {bits}-bit {rate} Hz decoded in {:.1} ms: {factor:.0}x real time",
            best * 1000.0
        );
        assert!(cfg!(debug_assertions) || factor > 1.0, "{name}: slower than real time");
    }
}
