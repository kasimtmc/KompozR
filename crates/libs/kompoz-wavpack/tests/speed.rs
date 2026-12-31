//! Decoding speed: a minute of CD audio and of high-resolution and surround audio, as `wavpack` encodes them,
//! decoded to `f32` packet by packet; prints how many times faster than real time (run with `--release` for the real
//! figure: `cargo test --release -p kompoz-wavpack --test speed -- --nocapture`).

mod common;

use std::time::Instant;

use common::{Kind, packets, path, signal, wavpack_stream, write_wav};
use kompoz_wavpack::WavPackDecoder;

#[test]
fn faster_than_real_time() {
    for (name, channels, bits, rate, seconds, args) in [
        ("speed-cd", 2, 16, 44100, 60, &[][..]),
        ("speed-cd-hhx6", 2, 16, 44100, 30, &["-hhx6"][..]),
        ("speed-hires", 2, 24, 96000, 30, &["-hh"][..]),
        ("speed-5.1", 6, 24, 48000, 20, &["-h"][..]),
        ("speed-hybrid", 2, 16, 44100, 60, &["-b4"][..]),
    ] {
        let n = rate as usize * seconds;
        let src = signal(Kind::Music, channels, bits, n, 1);
        let wav = path(name, "wav");
        write_wav(&wav, &src, channels, bits, rate, false, (channels > 2).then_some(0x3F));
        drop(src);
        let Some(wv) = wavpack_stream(name, &wav, args) else { return };
        let bytes = std::fs::read(&wv).unwrap();
        let packets = packets(&bytes);
        let mut dec = WavPackDecoder::new();
        let mut out = Vec::new();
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
