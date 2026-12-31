//! The decoder against the reference files the system's `zstd` made (`tests/fixtures/zstd`), the encoder's frames
//! decoded by ours and, where it is installed, by `zstd` itself.

use std::io::{Read, Write};

use super::*;
use crate::Error;
use crate::testdata::{corpus, fixture, input, noise, run, tool};

fn decode(data: &[u8]) -> Result<Vec<u8>, Error> {
    decompress(data, 1 << 30)
}

#[test]
fn the_reference_files_decode() {
    for (file, what) in [
        ("text-1", "text"),
        ("text-3", "text"),
        ("text-19", "text"),
        ("short-long", "short"),
        ("short-nocheck", "short"),
        ("short-fast", "short"),
        ("short-btultra", "text"),
        ("noise", "noise"),
        ("zeros", "zeros"),
        ("mixed", "mixed"),
        ("mixed-streamed", "mixed"),
        ("small", "small"),
        ("empty", "empty"),
    ] {
        let data = fixture(&format!("zstd/{file}.zst"));
        assert!(is_zstd(&data), "{file}");
        assert!(decode(&data).unwrap() == input(what), "{file}");
    }
    // (two frames, a skippable one between)
    let frames = decode(&fixture("zstd/frames.zst")).unwrap();
    assert!(frames == [input("small"), corpus(20_000, 6)].concat());
}

#[test]
fn a_stream_decodes_as_it_is_read_in_small_pieces() {
    let data = fixture("zstd/mixed.zst");
    let mut decoder = ZstdDecoder::new(&data[..]);
    let mut out = Vec::new();
    let mut piece = [0u8; 777];
    loop {
        let n = decoder.read(&mut piece).unwrap();
        if n == 0 {
            break;
        }
        out.extend_from_slice(&piece[..n]);
    }
    assert!(out == input("mixed"));
}

#[test]
fn damage_is_found() {
    let data = fixture("zstd/text-3.zst");
    // (its checksum)
    let mut bad = data.clone();
    *bad.last_mut().unwrap() ^= 1;
    assert!(matches!(decode(&bad), Err(Error::Malformed(_))));
    // (cut short)
    assert!(decode(&data[..data.len() / 2]).is_err());
    // (bytes in its middle flipped: an error or other bytes, never a panic)
    for at in (20..data.len()).step_by(97) {
        let mut bad = data.clone();
        bad[at] ^= 0x5A;
        let _ = decode(&bad);
    }
    // (more than its limit)
    assert!(matches!(decompress(&data, 1000), Err(Error::TooLarge(_))));
}

#[test]
fn a_window_past_the_limit_is_refused() {
    let data = fixture("zstd/short-long.zst");
    let mut out = Vec::new();
    let refused = ZstdDecoder::new(&data[..]).window_limit(1 << 20).read_to_end(&mut out);
    assert!(matches!(crate::from_io(refused.unwrap_err()), Error::TooLarge(_)));
}

#[test]
fn a_dictionary_frame_is_refused() {
    // (a frame header: single segment, a one-byte dictionary id, a one-byte size)
    let frame = [0x28, 0xB5, 0x2F, 0xFD, 0x21, 0x07, 0x05, 0x01, 0x00, 0x00];
    assert!(matches!(decode(&frame), Err(Error::Unsupported(_))));
}

fn inputs() -> Vec<(&'static str, Vec<u8>)> {
    let mut repeats = Vec::new();
    for n in 0..2000u32 {
        repeats.extend_from_slice(format!("line {} of {}\n", n % 37, n % 11).as_bytes());
    }
    vec![
        ("text", input("text")),
        ("mixed", input("mixed")),
        ("noise", noise(300_000, 9)),
        ("zeros", vec![0; 400_000]),
        ("repeats", repeats),
        ("small", input("small")),
        ("one", vec![7]),
        ("empty", Vec::new()),
        // (past one block, past the smallest window)
        ("long", [corpus(700_000, 11), noise(5_000, 12), corpus(700_000, 11)].concat()),
    ]
}

#[test]
fn what_is_encoded_decodes() {
    for level in [1, 3, 6, 9] {
        for (name, data) in inputs() {
            let frame = compress(&data, level);
            assert!(decode(&frame).unwrap() == data, "{name} at level {level}");
        }
    }
}

#[test]
fn the_encoder_streams() {
    let data = input("mixed");
    let mut encoder = ZstdEncoder::new(Vec::new(), 3);
    for piece in data.chunks(1001) {
        encoder.write_all(piece).unwrap();
    }
    let frame = encoder.finish().unwrap();
    assert!(decode(&frame).unwrap() == data);
    // (its size said before: in the frame's header)
    let mut sized = ZstdEncoder::with_size(Vec::new(), 3, Some(data.len() as u64));
    sized.write_all(&data).unwrap();
    assert!(decode(&sized.finish().unwrap()).unwrap() == data);
    let mut wrong = ZstdEncoder::with_size(Vec::new(), 3, Some(5));
    assert!(wrong.write_all(&data).is_err() || wrong.finish().is_err());
}

#[test]
fn the_system_zstd_reads_what_is_encoded() {
    let Some(zstd) = tool("zstd") else {
        eprintln!("(no zstd installed: not checked)");
        return;
    };
    for level in [1, 3, 9] {
        for (name, data) in inputs() {
            let frame = compress(&data, level);
            assert!(run(&zstd, &["-d", "-q", "-c"], &frame) == data, "{name} at level {level}");
        }
    }
}

/// The encoder's ratios beside the system `zstd`'s (`cargo test -p kompoz-archive --features zst,write --
/// --ignored --nocapture zstd_ratios`): what the reference documents.
#[test]
#[ignore]
fn zstd_ratios() {
    let zstd = tool("zstd");
    for (name, data) in inputs().into_iter().filter(|(_, d)| d.len() > 10_000) {
        for level in [1, 3, 9] {
            let start = std::time::Instant::now();
            let ours = compress(&data, level).len();
            let took = start.elapsed();
            let theirs = zstd.as_ref().map(|z| run(z, &["-q", "-c", &format!("-{level}")], &data).len());
            let theirs19 = zstd.as_ref().map(|z| run(z, &["-q", "-c", "-19"], &data).len());
            println!(
                "{name:8} {:>8} level {level}: ours {ours:>8} ({took:?}), zstd -{level} {theirs:?}, zstd -19 {theirs19:?}",
                data.len()
            );
        }
    }
}
