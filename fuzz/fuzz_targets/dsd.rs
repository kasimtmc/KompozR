//! (stage 21) KompozR's DSD to PCM conversion: its first byte the rate (DSD64 to DSD512, of 44.1 or 48 kHz), the
//! channels (1 to 8) and the PCM rate, the rest the 1-bit stream in pieces of any length; never a panic, and as many
//! frames out as the bytes in say.
#![no_main]

use kompoz_dsd::{DsdToPcm, PcmRate};
use kompoz_fuzz::length_prefixed;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&b, rest)) = data.split_first() else { return };
    let base = if b & 1 == 0 { 44_100 } else { 48_000 };
    let rate = base * (64 << ((b >> 1) & 3));
    let channels = usize::from((b >> 3) & 7) + 1;
    let pcm = if b & 0x40 == 0 { PcmRate::High } else { PcmRate::Standard };
    let Ok(mut converter) = DsdToPcm::new(rate, channels, pcm) else { return };
    let mut out = Vec::new();
    for piece in length_prefixed(rest) {
        out.clear();
        let frames = converter.convert(piece, &mut out);
        assert_eq!(out.len(), frames * channels);
    }
});
