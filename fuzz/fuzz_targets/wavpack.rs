//! (stage 21) KompozR's WavPack decoder on a `.wv` stream: its blocks (each header parsed), a packet the blocks of
//! one sample range (initial to final), each decoded; the bytes as one packet too; never a panic. (Under cargo-fuzz,
//! `cfg(fuzzing)`, a block's wrong checksum is let through where the decoder checks one, so the changes reach its
//! sub-blocks.)
#![no_main]

use kompoz_fuzz::MAX_PACKETS;
use kompoz_wavpack::{BlockHeader, WavPackDecoder, stream_info};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut decoder = WavPackDecoder::new();
    let mut out = Vec::new();
    let _ = stream_info(data);
    let _ = decoder.decode_i32(data, &mut out);
    decoder.reset();
    let (mut at, mut start) = (0usize, 0usize);
    for _ in 0..MAX_PACKETS {
        let Some(header) = data.get(at..).and_then(BlockHeader::parse) else { break };
        let end = at.saturating_add(header.block_size as usize + 8).min(data.len());
        at = end;
        if header.is_final() {
            out.clear();
            let _ = decoder.decode_i32(&data[start..end], &mut out);
            start = end;
        }
    }
});
