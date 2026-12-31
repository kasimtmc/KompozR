//! (stage 21) KompozR's Monkey's Audio decoder: a file's header (its first two bytes' length of the input, from its
//! `MAC `), then its frames as the engine's demuxer gives them (length-prefixed packets: each its block count, the
//! bytes skipped, the frame's bytes), each decoded; never a panic.
#![no_main]

use kompoz_ape::ApeDecoder;
use kompoz_fuzz::length_prefixed;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((n, rest)) = data.split_first_chunk::<2>() else { return };
    let n = usize::from(u16::from_le_bytes(*n)).min(rest.len());
    let Ok(mut decoder) = ApeDecoder::new(&rest[..n]) else { return };
    let mut out = Vec::new();
    for packet in length_prefixed(&rest[n..]) {
        let _ = decoder.decode_i32(packet, &mut out);
        out.clear();
    }
});
