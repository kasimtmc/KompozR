//! KompozR's FLAC decoder on a native FLAC file: its metadata blocks (STREAMINFO, seek table, comments, pictures),
//! then its frames, each measured and decoded; never a panic. The bytes as MP4's `dfLa` and Ogg FLAC's first packet
//! too. (Under cargo-fuzz, `cfg(fuzzing)`, a frame's wrong CRC-8 or CRC-16 is let through, so the fuzzer's changes
//! reach the subframes.)
#![no_main]

use kompoz_flac::{FlacDecoder, Metadata};
use kompoz_fuzz::MAX_PACKETS;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = Metadata::parse_dfla(data);
    let _ = Metadata::parse_ogg_first(data);
    let Ok((metadata, mut at)) = Metadata::parse_native(data) else { return };
    let mut decoder = FlacDecoder::new(&metadata.stream_info);
    let mut out = Vec::new();
    for _ in 0..MAX_PACKETS {
        let Ok(Some(len)) = decoder.frame_len(&data[at..]) else { break };
        let _ = decoder.decode_i32(&data[at..at + len.min(data.len() - at)], &mut out);
        out.clear();
        at += len.max(1);
        if at >= data.len() {
            break;
        }
    }
});
