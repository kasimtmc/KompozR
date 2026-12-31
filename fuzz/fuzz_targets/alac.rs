//! (stage 21) KompozR's ALAC decoder: a magic cookie (its first byte's length of the input, any of its forms: bare,
//! in an `alac` atom, after a `frma` atom), then its frames (length-prefixed packets), each decoded; never a panic.
#![no_main]

use kompoz_alac::{AlacConfig, AlacDecoder};
use kompoz_fuzz::length_prefixed;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&n, rest)) = data.split_first() else { return };
    let n = usize::from(n).min(rest.len());
    let Ok(config) = AlacConfig::parse(&rest[..n]) else { return };
    let _ = config.to_bytes();
    let mut decoder = AlacDecoder::new(&config);
    let mut out = Vec::new();
    for packet in length_prefixed(&rest[n..]) {
        let _ = decoder.decode_i32(packet, &mut out);
        out.clear();
    }
});
