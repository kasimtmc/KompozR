//! KompozR's own Zstandard decoder (kompoz-archive's `zst`: what a `.tar.zst` or `.zst` from anywhere is read
//! with): any bytes decode or are an error, never a panic, its window and output held to their limits; read in
//! small pieces they decode the same; and what decodes is encoded again (KompozR's own encoder) to a frame that
//! decodes to it.
#![no_main]

use std::io::Read;

use kompoz_archive::zstd::{ZstdDecoder, ZstdEncoder};
use libfuzzer_sys::fuzz_target;

const LIMIT: u64 = 4 << 20;

fn decode(data: &[u8], piece: usize) -> Option<Vec<u8>> {
    let mut decoder = ZstdDecoder::new(data).window_limit(LIMIT);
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
    let level = data.first().map_or(3, |b| u32::from(b % 9) + 1);
    let mut encoder = ZstdEncoder::new(Vec::new(), level);
    std::io::Write::write_all(&mut encoder, &whole).unwrap();
    let frame = encoder.finish().unwrap();
    assert_eq!(kompoz_archive::zstd::decompress(&frame, whole.len() + 1).unwrap(), whole);
});
