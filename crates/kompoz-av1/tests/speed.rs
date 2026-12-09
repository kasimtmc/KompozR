//! Decoding speed: frames per second for a stream, by threads (ignored: it needs a stream).
//!
//! ```sh
//! KOMPOZ_AV1_BENCH=stream.ivf cargo test --release -p kompoz-av1 --test speed -- --ignored --nocapture
//! ```
//!
//! (`KOMPOZ_AV1_BENCH_THREADS`: the thread counts, comma-separated; 1, 4 and 0 (one per CPU) by default.)

mod common;

use std::time::Instant;

use kompoz_av1::Av1DecoderSettings;

#[test]
#[ignore = "needs a stream: KOMPOZ_AV1_BENCH=<file>"]
fn speed() {
    let path = std::env::var("KOMPOZ_AV1_BENCH").expect("set KOMPOZ_AV1_BENCH to an AV1 stream (IVF or OBUs)");
    let threads = std::env::var("KOMPOZ_AV1_BENCH_THREADS").unwrap_or_else(|_| "1,4,0".into());
    let units = common::read_units(&std::fs::read(&path).unwrap());
    for threads in threads.split(',').map(|t| t.trim().parse::<u32>().unwrap()) {
        let settings = Av1DecoderSettings { threads, ..Default::default() };
        let mut size = (0, 0);
        let start = Instant::now();
        let frames = common::decode(&units, settings, |f| size = (f.width, f.height)).unwrap();
        let seconds = start.elapsed().as_secs_f64();
        eprintln!(
            "{path}: {}x{}, {frames} frames, {threads} threads: {:.1} fps ({seconds:.2} s)",
            size.0,
            size.1,
            frames as f64 / seconds
        );
    }
}
