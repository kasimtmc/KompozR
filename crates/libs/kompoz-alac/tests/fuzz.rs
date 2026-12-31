//! Damaged and hostile input never panics: every truncation of a frame, every flipped bit, random bytes, random
//! bytes after a valid element header, and damaged cookies. (ALAC has no checksum: a flipped bit may decode to other
//! samples; it must still never panic, read past the packet or allocate past the cookie's frame length.)

mod common;

use common::encoder::{Frame, PLAIN, Prediction, config, encode};
use common::{Kind, Rng, signal};
use kompoz_alac::{AlacConfig, AlacDecoder, Error};

/// Frames of several kinds, made by the tests' own encoder (so no tool is needed).
fn frames() -> Vec<(AlacConfig, Vec<u8>)> {
    let mut out = Vec::new();
    for (bits, channels, frame) in [
        (16u8, 2u8, PLAIN),
        (24, 2, Frame { shift: 1, mix: (2, 2), ..PLAIN }),
        (32, 1, Frame { shift: 2, prediction: Prediction::Mode15(&[2, -1], 3), ..PLAIN }),
        (20, 2, Frame { escape: true, ..PLAIN }),
        (16, 1, Frame { prediction: Prediction::FirstOrder, extra_elements: true, ..PLAIN }),
    ] {
        let c = config(bits, channels, 512, 44100);
        let src = signal(Kind::Mixed, usize::from(channels), u32::from(bits), 512, u64::from(bits));
        for p in encode(&c, &src, |_| frame) {
            out.push((c, p));
        }
    }
    out
}

fn decode(config: &AlacConfig, packet: &[u8]) -> Result<usize, Error> {
    let mut d = AlacDecoder::new(config);
    let mut out = Vec::new();
    let r = d.decode(packet, &mut out);
    if let Ok(n) = r {
        assert!(n <= config.frame_length as usize);
        assert_eq!(out.len(), n * usize::from(config.channels));
    }
    r
}

#[test]
fn every_truncation_is_an_error() {
    for (c, f) in frames() {
        assert!(decode(&c, &f).is_ok());
        for len in 0..f.len().saturating_sub(1) {
            // (the end element's byte may go: the packet's end stands for it)
            assert!(decode(&c, &f[..len]).is_err(), "a frame cut to {len} of {} bytes decoded", f.len());
        }
    }
}

#[test]
fn flipped_bits_never_panic() {
    for (c, f) in frames() {
        for bit in 0..f.len() * 8 {
            let mut g = f.clone();
            g[bit / 8] ^= 0x80 >> (bit % 8);
            let _ = decode(&c, &g);
        }
    }
}

#[test]
fn random_bytes_never_panic() {
    let mut rng = Rng::new(42);
    let configs: Vec<AlacConfig> = frames().into_iter().map(|(c, _)| c).collect();
    for i in 0..20000 {
        let len = (rng.next() % 600) as usize;
        let mut b: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        if i % 2 == 0 && b.len() > 3 {
            // (a valid start: an SCE or CPE whose 12 unused bits are 0)
            b[0] &= 0x3F;
            b[1] &= 0xE0;
            b[2] &= 0x01;
        }
        let _ = decode(&configs[i % configs.len()], &b);
    }
}

#[test]
fn damaged_cookies_are_errors() {
    let good = config(16, 2, 4096, 44100).to_bytes();
    for len in 0..24 {
        assert!(AlacConfig::parse(&good[..len]).is_err());
    }
    let mut rng = Rng::new(7);
    for _ in 0..20000 {
        let len = (rng.next() % 80) as usize;
        let mut b: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        if len >= 36 && rng.next().is_multiple_of(2) {
            b[..4].copy_from_slice(&36u32.to_be_bytes());
            b[4..8].copy_from_slice(b"alac");
        }
        if let Ok(c) = AlacConfig::parse(&b) {
            let _ = decode(&c, &b);
        }
    }
    // (the largest frame length taken, a frame whose header claims it)
    let mut big = config(32, 8, 1 << 20, 44100);
    assert!(AlacConfig::parse(&big.to_bytes()).is_ok());
    big.frame_length = (1 << 20) + 1;
    assert_eq!(AlacConfig::parse(&big.to_bytes()), Err(Error::Invalid("frame length")));
}
