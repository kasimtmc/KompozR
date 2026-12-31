//! Damaged and hostile input never panics and never passes off wrong samples as good: every truncation of a frame,
//! flipped bits anywhere in it, random bytes behind a valid frame header, and damaged or random file headers. A
//! frame decodes to its own samples or is an error.

mod common;

use common::encoder::{Params, encode};
use common::{Kind, Rng, packets, signal};
use kompoz_ape::{ApeDecoder, ApeHeader, Error};

/// Files of a few kinds: their headers, frames, and each frame's samples.
fn cases() -> Vec<(Vec<u8>, Vec<Vec<u8>>, Vec<Vec<i32>>)> {
    let mut out = Vec::new();
    for (version, level, bits, channels, kind) in [
        (3990, 3000, 16, 2, Kind::Music),
        (3990, 5000, 24, 1, Kind::Noise),
        (3990, 1000, 8, 2, Kind::Mixed),
        (3970, 2000, 16, 2, Kind::Music),
    ] {
        let mut p = Params::new(version, level, bits, channels);
        let frames = if version < 3980 { 1500 } else { 3000 };
        if version >= 3980 {
            p.blocks_per_frame = 1000;
        }
        let src = signal(kind, usize::from(channels), u32::from(bits), frames, 5);
        let file = encode(&p, &src);
        let (config, header, packets) = packets(&file);
        let per = header.blocks_per_frame as usize * usize::from(channels);
        let samples = src.chunks(per).map(<[i32]>::to_vec).collect();
        out.push((config, packets, samples));
    }
    out
}

/// A frame's decode is an error or its own samples.
fn decodes_right_or_not(d: &mut ApeDecoder, packet: &[u8], samples: &[i32], what: &str) {
    let mut out = Vec::new();
    match d.decode_i32(packet, &mut out) {
        Ok(_) => assert_eq!(out, samples, "{what}: wrong samples passed off as good"),
        Err(_) => assert!(out.is_empty(), "{what}: samples left behind by an error"),
    }
}

#[test]
fn truncated_frames() {
    for (config, packets, samples) in cases() {
        let mut d = ApeDecoder::new(&config).unwrap();
        for (packet, samples) in packets.iter().zip(&samples) {
            let step = (packet.len() / 150).max(1);
            for len in (0..packet.len()).step_by(step) {
                decodes_right_or_not(&mut d, &packet[..len], samples, &format!("cut at {len}"));
            }
            // (the whole frame still decodes after them)
            let mut out = Vec::new();
            assert!(d.decode_i32(packet, &mut out).is_ok());
            assert_eq!(&out, samples);
        }
    }
}

#[test]
fn flipped_bits() {
    let mut rng = Rng::new(17);
    for (config, packets, samples) in cases() {
        let mut d = ApeDecoder::new(&config).unwrap();
        for (packet, samples) in packets.iter().zip(&samples) {
            for _ in 0..150 {
                let mut p = packet.clone();
                let bit = rng.next() as usize % (p.len() * 8);
                p[bit / 8] ^= 1 << (bit % 8);
                decodes_right_or_not(&mut d, &p, samples, &format!("bit {bit}"));
            }
        }
    }
}

#[test]
fn random_bytes_behind_a_valid_frame_header() {
    let mut rng = Rng::new(23);
    for (config, packets, _) in cases() {
        let mut d = ApeDecoder::new(&config).unwrap();
        for packet in &packets {
            for _ in 0..60 {
                let mut p = packet[..8].to_vec();
                let len = rng.next() as usize % 3000;
                p.extend((0..len).map(|_| rng.next() as u8));
                let mut out = Vec::new();
                // (random data passes the CRC once in 2^31: an error)
                assert!(d.decode_i32(&p, &mut out).is_err());
                assert!(out.is_empty());
            }
        }
        // (frame headers that can't be: no samples, too many, a skip past a word)
        let mut out = Vec::new();
        let mut p = packets[0].clone();
        p[..4].copy_from_slice(&0u32.to_le_bytes());
        assert!(matches!(d.decode_i32(&p, &mut out), Err(Error::Invalid(_))));
        p[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(d.decode_i32(&p, &mut out), Err(Error::Invalid(_))));
        let mut p = packets[0].clone();
        p[4..8].copy_from_slice(&4u32.to_le_bytes());
        assert!(matches!(d.decode_i32(&p, &mut out), Err(Error::Invalid(_))));
        assert_eq!(d.decode_i32(&[0; 7], &mut out), Err(Error::Truncated));
    }
}

#[test]
fn damaged_and_random_headers() {
    for (config, _, _) in cases() {
        for len in 0..config.len() {
            let _ = ApeHeader::parse(&config[..len]);
            let _ = ApeDecoder::new(&config[..len]);
        }
        let mut rng = Rng::new(config.len() as u64);
        for _ in 0..2000 {
            let mut c = config.clone();
            let at = 4 + rng.next() as usize % (c.len() - 4);
            c[at] = rng.next() as u8;
            if let Ok(mut d) = ApeDecoder::new(&c) {
                let mut out = Vec::new();
                let _ = d.decode_i32(&[1, 0, 0, 0, 0, 0, 0, 0, 0x80, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0], &mut out);
            }
        }
    }
    assert_eq!(ApeHeader::parse(b"MAC"), Err(Error::Truncated));
    assert!(matches!(ApeHeader::parse(b"FLAC\x96\x0f"), Err(Error::Invalid(_))));
    // (versions before 3.95, after 3.99, and what no encoder writes)
    let header = ApeHeader {
        version: 3990,
        compression: 2000,
        format_flags: 0,
        channels: 2,
        bits: 16,
        sample_rate: 44100,
        blocks_per_frame: 73728,
        final_frame_blocks: 1,
        total_frames: 1,
    };
    assert!(ApeDecoder::with_header(header).is_ok());
    for (h, unsupported) in [
        (ApeHeader { version: 3930, ..header }, true),
        (ApeHeader { version: 3999, ..header }, true),
        (ApeHeader { channels: 6, ..header }, true),
        (ApeHeader { bits: 32, ..header }, true),
        (ApeHeader { bits: 12, ..header }, false),
        (ApeHeader { channels: 0, ..header }, false),
        (ApeHeader { compression: 2500, ..header }, false),
        (ApeHeader { compression: 6000, ..header }, false),
        (ApeHeader { sample_rate: 0, ..header }, false),
    ] {
        let e = ApeDecoder::with_header(h).unwrap_err();
        assert_eq!(matches!(e, Error::Unsupported(_)), unsupported, "{h:?}: {e}");
    }
}
