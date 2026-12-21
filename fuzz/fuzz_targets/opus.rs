//! KompozR's Opus decoder (SILK, CELT, hybrid; mono, stereo and multistream): the first packet an OpusHead (else a
//! plain stereo stream), the others audio packets, decoded, concealed or recovered from the next one's FEC; never a
//! panic. Packets are length-prefixed ([`kompoz_fuzz::length_prefixed`]).
#![no_main]

use kompoz_fuzz::length_prefixed;
use kompoz_opus::{OpusDecoder, OpusHead};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let packets = length_prefixed(data);
    let Some((first, rest)) = packets.split_first() else { return };
    let head = OpusHead::parse(first).or_else(|_| OpusHead::from_dops(first)).unwrap_or_else(|_| OpusHead::stereo());
    let Ok(mut decoder) = OpusDecoder::new(&head) else { return };
    let mut out = Vec::new();
    for (i, packet) in rest.iter().enumerate() {
        let _ = OpusDecoder::packet_frames(packet);
        let _ = match packet.first().map(|b| b % 8) {
            Some(0) if i + 1 < rest.len() => decoder.decode_fec(rest[i + 1], 960, &mut out),
            Some(1) => decoder.conceal(480, &mut out),
            _ => decoder.decode(packet, &mut out),
        };
        out.clear();
    }
});
