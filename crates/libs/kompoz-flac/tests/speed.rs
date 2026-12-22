//! Decoding speed: a minute of CD audio and of high-resolution and surround audio, as `flac -8` encodes them,
//! decoded to `f32` frame by frame; prints how many times faster than real time (run with `--release` for the real
//! figure: `cargo test --release -p kompoz-flac --test speed -- --nocapture`).

mod common;

use std::time::Instant;

use common::{Kind, flac_stream, signal};
use kompoz_flac::{FlacDecoder, Metadata};

#[test]
fn faster_than_real_time() {
    for (name, channels, bits, rate, seconds, args) in [
        ("speed-cd", 2, 16, 44100, 60, &["-8"][..]),
        ("speed-cd-0", 2, 16, 44100, 60, &["-0"][..]),
        ("speed-hires", 2, 24, 96000, 30, &["-8"][..]),
        ("speed-7.1", 8, 24, 48000, 20, &["-8"][..]),
        ("speed-lpc32", 2, 16, 44100, 30, &["-l", "32", "-q", "15"][..]),
    ] {
        let n = rate as usize * seconds;
        let src = signal(Kind::Music, channels, bits, n, 1);
        let Some(path) = flac_stream(&format!("{name}.flac"), &src, channels, bits, rate, args) else { return };
        drop(src);
        let bytes = std::fs::read(&path).unwrap();
        let (meta, start) = Metadata::parse_native(&bytes).unwrap();
        let mut dec = FlacDecoder::new(&meta.stream_info);
        // The frames first (as a demuxer gives them), then the decoding timed on its own.
        let mut frames = Vec::new();
        let mut pos = start;
        while pos < bytes.len() {
            let len = dec.frame_len(&bytes[pos..]).unwrap().unwrap();
            frames.push(&bytes[pos..pos + len]);
            pos += len;
        }
        let mut out = Vec::with_capacity(8192 * channels);
        let mut best = f64::MAX;
        for _ in 0..3 {
            let t = Instant::now();
            let mut samples = 0;
            for f in &frames {
                out.clear();
                samples += dec.decode(f, &mut out).unwrap();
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
