//! Measures the decoder's speed: decodes Ogg Vorbis files and prints how many times faster than real time it is.
//!
//! `cargo run --release -p kompoz-vorbis --example bench [file.ogg ...]`; without files it makes a stereo and a
//! 5.1 stream of a minute each with ffmpeg (libvorbis) in the target directory.

use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use kompoz_vorbis::VorbisDecoder;

/// The packets of an Ogg file's first logical stream.
fn ogg_packets(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut packets = Vec::new();
    let mut partial = Vec::new();
    let mut at = 0;
    let mut serial = None;
    while at + 27 <= bytes.len() && &bytes[at..at + 4] == b"OggS" {
        let segments = bytes[at + 26] as usize;
        let lacing = &bytes[at + 27..at + 27 + segments];
        let page_serial = &bytes[at + 14..at + 18];
        let mut body = at + 27 + segments;
        let next = body + lacing.iter().map(|&l| l as usize).sum::<usize>();
        if *serial.get_or_insert(page_serial) == page_serial {
            for &l in lacing {
                partial.extend_from_slice(&bytes[body..body + l as usize]);
                body += l as usize;
                if l < 255 {
                    packets.push(std::mem::take(&mut partial));
                }
            }
        }
        at = next;
    }
    packets
}

fn make(name: &str, args: &[&str]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../target/tmp/kompoz-vorbis-bench");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    if !path.exists() {
        let status = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(args)
            .arg(&path)
            .status()
            .expect("ffmpeg is needed to make the streams (or pass Ogg Vorbis files)");
        assert!(status.success());
    }
    path
}

fn main() {
    let mut files: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    if files.is_empty() {
        let music = "aevalsrc=exprs='0.3*sin(2*PI*(220+50*sin(t))*t)+0.2*(2*random(0)-1)*lt(mod(t,0.5),0.1)|0.3*sin(2*PI*330*t)+0.1*(2*random(1)-1)':c=stereo:s=44100:d=60";
        files.push(make("stereo-q5.ogg", &["-f", "lavfi", "-i", music, "-c:a", "libvorbis", "-q:a", "5"]));
        files.push(make(
            "surround-q3.ogg",
            &[
                "-f",
                "lavfi",
                "-i",
                music,
                "-af",
                "aresample=48000,pan=5.1|c0=c0|c1=c1|c2=c0|c3=c1|c4=c0|c5=c1",
                "-c:a",
                "libvorbis",
                "-q:a",
                "3",
            ],
        ));
    }
    for file in files {
        let packets = ogg_packets(&std::fs::read(&file).unwrap());
        let mut decoder = VorbisDecoder::new(&packets[0], &packets[1], &packets[2]).unwrap();
        let mut out = Vec::new();
        let rounds = 5;
        let mut frames = 0;
        let start = Instant::now();
        for _ in 0..rounds {
            decoder.reset();
            for p in &packets[3..] {
                out.clear();
                frames += decoder.decode(p, &mut out).unwrap();
            }
        }
        let seconds = start.elapsed().as_secs_f64();
        let audio = frames as f64 / decoder.sample_rate() as f64;
        println!(
            "{}: {} ch {} Hz, {:.1} s of audio in {:.3} s: {:.0}x real time",
            file.display(),
            decoder.channels(),
            decoder.sample_rate(),
            audio,
            seconds,
            audio / seconds
        );
    }
}
