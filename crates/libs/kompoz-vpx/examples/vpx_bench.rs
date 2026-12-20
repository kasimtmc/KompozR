//! Decoding speed: `cargo run --release -p kompoz-vpx --example vpx_bench -- <file.ivf> [threads] [fp]` decodes
//! the file's VP8 or VP9 stream a few times and prints the frames per second (`fp`: VP9 frame-parallel).

use std::time::Instant;

use kompoz_vpx::ivf::IvfReader;
use kompoz_vpx::{Vp8Decoder, Vp9Decoder};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("usage: vpx_bench <file.ivf> [threads]");
    let threads: Option<usize> = args.next().map(|t| t.parse().expect("threads: a number"));
    let frame_parallel = args.next().is_some_and(|a| a == "fp");
    let data = std::fs::read(&path).expect("the IVF file");
    let header = IvfReader::new(&data).expect("an IVF file").header;
    let packets: Vec<&[u8]> = IvfReader::new(&data).unwrap().map(|p| p.unwrap().data).collect();
    let vp9 = &header.fourcc == b"VP90";
    let mut best = f64::MAX;
    let mut shown = 0;
    for _ in 0..3 {
        let start = Instant::now();
        shown = 0;
        if vp9 {
            let mut d = match threads {
                Some(t) if frame_parallel => Vp9Decoder::with_frame_parallel(t),
                Some(t) => Vp9Decoder::with_threads(t),
                None => Vp9Decoder::new(),
            };
            for p in &packets {
                shown += d.decode(p).expect("decodes").is_some() as usize;
            }
            while d.flush().is_some() {
                shown += 1;
            }
        } else {
            let mut d = threads.map_or_else(Vp8Decoder::new, Vp8Decoder::with_threads);
            for p in &packets {
                shown += d.decode(p).expect("decodes").is_some() as usize;
            }
        }
        best = best.min(start.elapsed().as_secs_f64());
    }
    println!(
        "{path}: {}x{} {}, {shown} frames in {:.3} s: {:.1} fps",
        header.width,
        header.height,
        if vp9 { "VP9" } else { "VP8" },
        best,
        shown as f64 / best
    );
}
