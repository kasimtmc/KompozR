//! Decoding speed: `cargo run --release -p kompoz-opus --example bench [file.opus ...]` decodes each Ogg Opus file
//! (or, with none given, streams of each mode it makes with ffmpeg) and prints how many times faster than real
//! time it decodes.

#[path = "../tests/common/mod.rs"]
mod common;

use std::path::PathBuf;
use std::time::Instant;

use kompoz_opus::{OpusDecoder, OpusHead};

fn main() {
    let mut files: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    if files.is_empty() {
        if !common::have("ffmpeg") {
            return;
        }
        let dir = common::tmp("bench");
        for (name, ch, args) in [
            ("celt-stereo-128k", 2, &["-application", "lowdelay", "-b:a", "128k"][..]),
            ("celt-stereo-64k-5ms", 2, &["-application", "lowdelay", "-b:a", "64k", "-frame_duration", "5"]),
            ("silk-wb-mono-16k", 1, &["-application", "voip", "-b:a", "16k", "-cutoff", "8000"]),
            ("hybrid-stereo-40k", 2, &["-application", "voip", "-b:a", "40k"]),
            ("audio-stereo-96k", 2, &["-b:a", "96k"]),
            ("5.1-256k", 6, &["-b:a", "256k", "-mapping_family", "1"]),
        ] {
            let wav = dir.join(format!("{name}.wav"));
            let ogg = dir.join(format!("{name}.opus"));
            common::write_wav(&wav, 48000, ch, &common::signal(48000, ch, 20.0));
            common::ffmpeg_encode(&wav, &ogg, args);
            files.push(ogg);
        }
    }
    for path in files {
        let ogg = common::read_ogg(&std::fs::read(&path).expect("read the file"));
        let head = OpusHead::parse(&ogg.packets[0]).expect("an Ogg Opus file");
        let mut dec = OpusDecoder::new(&head).unwrap();
        let mut pcm = Vec::with_capacity(5760 * head.channels as usize);
        let mut samples = 0usize;
        let mut best = f64::MAX;
        for _ in 0..3 {
            dec.reset();
            samples = 0;
            let start = Instant::now();
            for p in &ogg.packets[2..] {
                pcm.clear();
                samples += dec.decode(p, &mut pcm).unwrap_or(0);
            }
            best = best.min(start.elapsed().as_secs_f64());
        }
        let seconds = samples as f64 / 48000.0;
        println!(
            "{}: {} channels, {seconds:.1} s of audio decoded in {:.1} ms: {:.0}x real time",
            path.file_stem().unwrap().to_string_lossy(),
            head.channels,
            best * 1000.0,
            seconds / best
        );
    }
}
