//! kompoz-archive's xz reader (`xz`: KompozR's own container over lzma-rust2's LZMA2, delta and BCJ filters; what
//! a `.tar.xz` or `.xz` from anywhere is read with): any bytes decode or are an error, never a panic, the dictionary
//! and the output held to their limits; read in small pieces they decode the same.
#![no_main]

use std::io::Read;

use kompoz_archive::xz::XzDecoder;
use libfuzzer_sys::fuzz_target;

const LIMIT: u64 = 4 << 20;

fn decode(data: &[u8], piece: usize) -> Option<Vec<u8>> {
    let mut decoder = XzDecoder::new(data).dictionary_limit(LIMIT);
    let mut out = Vec::new();
    let mut buf = vec![0u8; piece];
    loop {
        match decoder.read(&mut buf) {
            Ok(0) => return Some(out),
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(_) => return None,
        }
        if out.len() as u64 > LIMIT {
            return None;
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let Some(whole) = decode(data, 64 << 10) else { return };
    assert_eq!(decode(data, 7).as_deref(), Some(&whole[..]), "read in small pieces, the same bytes");
});
