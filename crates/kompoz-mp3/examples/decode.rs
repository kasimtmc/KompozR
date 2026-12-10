//! Decodes an MPEG audio file (MP3, MP2 or MP1) to raw 32-bit float samples (little-endian, interleaved):
//! `cargo run --release -p kompoz-mp3 --example decode -- <in> <out.f32>`. The Xing/Info frame is skipped.

use kompoz_mp3::{FrameHeader, Mp3Decoder, VbrInfo};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, input, output] = &args[..] else {
        eprintln!("usage: decode <in> <out.f32>");
        std::process::exit(2);
    };
    let data = std::fs::read(input).expect("read the input");
    let mut decoder = Mp3Decoder::new();
    let mut out = Vec::new();
    let mut at = 0;
    if data.starts_with(b"ID3") && data.len() >= 10 {
        at = 10 + data[6..10].iter().fold(0usize, |s, &b| (s << 7) | (b & 0x7f) as usize);
    }
    let mut first = true;
    while at + 4 <= data.len() {
        let Some(h) = FrameHeader::parse(&data[at..]) else {
            at += 1;
            continue;
        };
        let len = match h.frame_len {
            0 => FrameHeader::free_format_len(&data[at..]).unwrap_or(data.len() - at),
            len => len,
        };
        let frame = &data[at..(at + len).min(data.len())];
        if !(first && VbrInfo::parse(frame).is_some())
            && let Err(e) = decoder.decode(frame, &mut out)
        {
            eprintln!("frame at {at}: {e}");
        }
        first = false;
        at += len;
    }
    let bytes: Vec<u8> = out.iter().flat_map(|s| s.to_le_bytes()).collect();
    std::fs::write(output, bytes).expect("write the output");
    eprintln!(
        "{} Hz, {} channels, {} sample frames",
        decoder.sample_rate(),
        decoder.channels(),
        out.len() / decoder.channels().max(1)
    );
}
