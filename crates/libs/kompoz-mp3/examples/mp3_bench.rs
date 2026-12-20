//! Decoding speed: `cargo run --release -p kompoz-mp3 --example mp3_bench -- <file>` decodes an MPEG audio file
//! (any layer) a few times and prints how many times faster than real time the best run was.

use std::time::Instant;

use kompoz_mp3::{FrameHeader, Mp3Decoder};

fn main() {
    let path = std::env::args().nth(1).expect("usage: mp3_bench <file>");
    let data = std::fs::read(&path).expect("the file");
    let mut frames = Vec::new();
    let mut at = 0;
    if data.starts_with(b"ID3") && data.len() >= 10 {
        at = 10 + data[6..10].iter().fold(0usize, |s, &b| (s << 7) | (b & 0x7f) as usize);
    }
    while at + 4 <= data.len() {
        let Some(h) = FrameHeader::parse(&data[at..]) else {
            at += 1;
            continue;
        };
        let len = match h.frame_len {
            0 => FrameHeader::free_format_len(&data[at..]).unwrap_or(data.len() - at),
            len => len,
        };
        frames.push(&data[at..(at + len).min(data.len())]);
        at += len;
    }
    let mut best = f64::MAX;
    let mut samples = 0;
    let mut rate = 0;
    let mut out = Vec::with_capacity(1152 * 2);
    for _ in 0..5 {
        let mut decoder = Mp3Decoder::new();
        samples = 0;
        let start = Instant::now();
        for frame in &frames {
            out.clear();
            samples += decoder.decode(frame, &mut out).unwrap_or(0);
        }
        best = best.min(start.elapsed().as_secs_f64());
        rate = decoder.sample_rate();
    }
    let seconds = samples as f64 / rate.max(1) as f64;
    println!(
        "{path}: {} frames, {seconds:.1} s of audio decoded in {:.2} ms: {:.0} times real time",
        frames.len(),
        best * 1000.0,
        seconds / best
    );
}
