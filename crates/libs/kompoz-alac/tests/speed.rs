//! Decoding speed: a minute of CD audio and of high-resolution and surround audio, as ffmpeg's ALAC encoder
//! encodes them, decoded to `f32` packet by packet; prints how many times faster than real time (run with
//! `--release` for the real figure: `cargo test --release -p kompoz-alac --test speed -- --nocapture`).

mod common;

use std::time::Instant;

use common::{Kind, ffmpeg_stream, mp4_packets, signal};
use kompoz_alac::{AlacConfig, AlacDecoder};

#[test]
fn faster_than_real_time() {
    for (name, channels, bits, rate, seconds) in
        [("speed-cd.m4a", 2, 16, 44100, 60), ("speed-hires.m4a", 2, 24, 96000, 30), ("speed-7.1.m4a", 8, 24, 48000, 20)]
    {
        let n = rate as usize * seconds;
        let src = signal(Kind::Music, channels, bits, n, 1);
        let Some(path) = ffmpeg_stream(name, &src, channels, bits, rate, &[]) else { return };
        drop(src);
        let (cookie, packets) = mp4_packets(&std::fs::read(&path).unwrap());
        let mut dec = AlacDecoder::new(&AlacConfig::parse(&cookie).unwrap());
        let mut out = Vec::with_capacity(4096 * channels);
        let mut best = f64::MAX;
        for _ in 0..3 {
            let t = Instant::now();
            let mut samples = 0;
            for p in &packets {
                out.clear();
                samples += dec.decode(p, &mut out).unwrap();
            }
            assert_eq!(samples, n);
            best = best.min(t.elapsed().as_secs_f64());
        }
        let factor = seconds as f64 / best;
        eprintln!(
            "{name}: {seconds} s of {channels} ch {bits}-bit {rate} Hz decoded in {:.1} ms: {factor:.0}x real time",
            best * 1000.0
        );
        assert!(factor > 1.0, "{name}: slower than real time");
    }
}
