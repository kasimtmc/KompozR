//! Damaged and hostile input never panics: truncated frames, flipped bits (every one an error: the CRCs catch
//! them), random bytes behind valid headers with the CRC-16 made right (so the decoder reads garbage all the way
//! through its subframes and channel decorrelation), and damaged metadata.

mod common;

use common::craft::{Header, PLAIN, Residual, Sub, decorrelated, frame};
use common::{Kind, Rng, signal};
use kompoz_flac::{Error, FlacDecoder, FrameHeader, Metadata, StreamInfo};

/// Frames of several kinds, crafted (so no tool is needed): every subframe type and stereo mode, 16 and 32 bits.
fn frames() -> Vec<(StreamInfo, Vec<u8>)> {
    let mut out = Vec::new();
    for (bits, assignment, sub) in [
        (16, 10, Sub::Lpc(vec![5, -3, 1], 4, 2, Residual { wide: true, partition_order: 2, escape_every: 3 })),
        (16, 8, Sub::Fixed(2, PLAIN)),
        (32, 9, Sub::Verbatim),
        (24, 1, Sub::Fixed(4, Residual { wide: false, partition_order: 4, escape_every: 2 })),
    ] {
        let block = 576;
        let src = signal(Kind::Music, 2, bits, block, bits as u64);
        let l: Vec<i64> = src.iter().step_by(2).map(|&s| s as i64).collect();
        let r: Vec<i64> = src.iter().skip(1).step_by(2).map(|&s| s as i64).collect();
        let (c0, c1) = decorrelated(assignment, &l, &r);
        let h = Header { variable: false, number: 3, block, rate: 44100, rate_from_info: false, bits, assignment };
        let f = frame(h, &[(c0, 0, sub.clone()), (c1, 0, sub)]);
        let info = StreamInfo {
            min_block: block as u16,
            max_block: block as u16,
            sample_rate: 44100,
            channels: 2,
            bits_per_sample: bits as u8,
            ..StreamInfo::default()
        };
        out.push((info, f));
    }
    out
}

#[test]
fn truncations_and_bit_flips_are_errors() {
    let mut flips = 0;
    for (info, f) in frames() {
        let mut dec = FlacDecoder::new(&info);
        let mut out = Vec::new();
        assert_eq!(dec.decode_i32(&f, &mut out), Ok(576));
        for n in 0..f.len() {
            assert!(dec.decode_i32(&f[..n], &mut out).is_err(), "prefix {n} decoded");
            assert_eq!(dec.frame_len(&f[..n]).ok().flatten(), None);
        }
        // Every single flipped bit is caught (by the CRC-16 at the latest).
        for bit in 0..f.len() * 8 {
            let mut g = f.clone();
            g[bit / 8] ^= 0x80 >> (bit % 8);
            let r = dec.decode_i32(&g, &mut out);
            assert!(r.is_err(), "bit {bit} flipped decoded: {r:?}");
            let _ = dec.frame_len(&g);
            let _ = FrameHeader::parse(&g, Some(&info));
            flips += 1;
        }
    }
    eprintln!("{flips} single bit flips: every one an error");
}

#[test]
fn garbage_with_valid_checksums_never_panics() {
    let mut rng = Rng::new(42);
    let mut decoded = 0;
    let mut runs = 0;
    let infos = [
        StreamInfo { max_block: 4096, sample_rate: 44100, channels: 2, bits_per_sample: 16, ..StreamInfo::default() },
        StreamInfo { max_block: 16, sample_rate: 8000, channels: 1, bits_per_sample: 32, ..StreamInfo::default() },
        StreamInfo { channels: 8, bits_per_sample: 4, ..StreamInfo::default() },
        // STREAMINFO not known: channel count unchecked, bits per sample only from the header.
        StreamInfo::default(),
    ];
    for i in 0..1500 {
        let info = infos[i % infos.len()];
        let mut dec = FlacDecoder::new(&info);
        // A valid header of a small block (so random subframes can end within the data), any channel coding.
        let block = 1 + rng.next() as usize % 64;
        // Mostly the channel coding STREAMINFO allows.
        let assignment = match info.channels {
            _ if rng.next().is_multiple_of(20) => (rng.next() % 11) as u8,
            0 => (rng.next() % 11) as u8,
            2 => [1, 8, 9, 10][rng.next() as usize % 4],
            n => n - 1,
        };
        let bits = [4, 8, 12, 16, 20, 24, 32][rng.next() as usize % 7];
        let h = Header {
            variable: rng.next().is_multiple_of(2),
            number: rng.next() % 1000,
            block,
            rate: 44100,
            rate_from_info: false,
            bits,
            assignment,
        };
        // Subframes whose headers are mostly plausible (any type, wasted bits now and then, a residual coding
        // and partition order), the rest random bits.
        let channels = if assignment >= 8 { 2 } else { assignment as usize + 1 };
        let mut f = common::craft::frame_raw(h, |w| {
            for c in 0..channels {
                let side = matches!((assignment, c), (8 | 10, 1) | (9, 0));
                let header_bits = if bits == 4 { info.bits_per_sample as u32 } else { bits };
                w.bit(rng.next().is_multiple_of(50));
                let kind = match rng.next() % 8 {
                    0 => 0,
                    1 => 1,
                    2 | 3 => 8 + rng.next() % 5,
                    4..=6 => 32 + rng.next() % 32,
                    _ => rng.next() % 64,
                };
                w.bits(kind, 6);
                let wasted = if rng.next().is_multiple_of(4) { 1 + rng.next() % 6 } else { 0 };
                if wasted > 0 {
                    w.bit(true);
                    w.unary(wasted - 1);
                } else {
                    w.bit(false);
                }
                let sb = (header_bits + side as u32).saturating_sub(wasted as u32).max(1);
                let (order, lpc) = match kind {
                    8..=12 => (kind - 8, false),
                    32.. => (kind - 31, true),
                    _ => (0, false),
                };
                for _ in 0..order {
                    w.bits(rng.next(), sb);
                }
                if lpc {
                    let precision = 1 + rng.next() % 15;
                    w.bits(precision - 1, 4);
                    w.bits(rng.next() % 16, 5);
                    for _ in 0..order {
                        w.bits(rng.next(), precision as u32);
                    }
                }
                if kind >= 8 {
                    let wide = rng.next() % 2;
                    w.bits(wide, 2);
                    w.bits(rng.next() % 6 / 4, 4);
                    w.bits(rng.next() % 20, 4 + wide as u32);
                }
                let raw = match kind {
                    0 => sb as u64,
                    1 => sb as u64 * block as u64,
                    _ => block as u64 * (1 + rng.next() % 24),
                };
                for _ in 0..raw {
                    w.bit(rng.next().is_multiple_of(3));
                }
            }
        });
        f.truncate(f.len() - 2);
        let start = 6;
        // The CRC-16 put after every possible end, so whichever the decoder finds checks out.
        for end in start..f.len() {
            let mut g = f[..end].to_vec();
            let crc = common::crc16(&g);
            g.extend(crc.to_be_bytes());
            g.extend(&f[end..]);
            let mut out = Vec::new();
            if dec.decode_i32(&g, &mut out).is_ok() {
                decoded += 1;
            }
            let mut fl = Vec::new();
            let _ = dec.decode(&g, &mut fl);
            let _ = dec.frame_len(&g);
            runs += 1;
        }
    }
    eprintln!(
        "{runs} decodes of random subframes behind valid headers: {decoded} decoded (checksums right), none panicked"
    );
    assert!(decoded > 100);
}

#[test]
fn random_bytes_never_panic() {
    let mut rng = Rng::new(7);
    let info =
        StreamInfo { max_block: 4096, sample_rate: 44100, channels: 2, bits_per_sample: 16, ..StreamInfo::default() };
    let mut dec = FlacDecoder::new(&info);
    for _ in 0..20000 {
        let len = rng.next() as usize % 200;
        let mut b: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        if len >= 2 && rng.next().is_multiple_of(2) {
            b[0] = 0xFF;
            b[1] = 0xF8 | (b[1] & 1);
        }
        let mut out = Vec::new();
        let _ = dec.decode(&b, &mut out);
        let _ = dec.frame_len(&b);
        let _ = FrameHeader::parse(&b, None);
        let _ = FrameHeader::parse(&b, Some(&info));
        let _ = StreamInfo::parse(&b);
        let _ = Metadata::parse_native(&b);
        let _ = Metadata::parse_dfla(&b);
        let _ = Metadata::parse_ogg_first(&b);
        let _ = Metadata::default().add_block(&b);
    }
}

#[test]
fn damaged_metadata_never_panics() {
    // A native start with every block type this decoder reads.
    let mut m = b"fLaC".to_vec();
    m.extend([0, 0, 0, 34]);
    m.extend([16, 0, 16, 0, 0, 0, 10, 0, 1, 0]);
    m.extend(((44100u64 << 44) | (1 << 41) | (15 << 36) | 123456).to_be_bytes());
    m.extend([7; 16]);
    m.extend([3, 0, 0, 36]);
    for p in [(0u64, 0u64, 4096u16), (u64::MAX, 0, 0)] {
        m.extend(p.0.to_be_bytes());
        m.extend(p.1.to_be_bytes());
        m.extend(p.2.to_be_bytes());
    }
    let mut vc = Vec::new();
    vc.extend(5u32.to_le_bytes());
    vc.extend(b"maker");
    vc.extend(2u32.to_le_bytes());
    for c in [&b"TITLE=x"[..], b"NOEQUALS"] {
        vc.extend((c.len() as u32).to_le_bytes());
        vc.extend(c);
    }
    m.extend([4, 0, 0, vc.len() as u8]);
    m.extend(&vc);
    m.extend([0x81, 0, 0, 3, 0, 0, 0]);
    let (meta, used) = Metadata::parse_native(&m).unwrap();
    assert_eq!(used, m.len());
    assert_eq!(meta.stream_info.total_samples, 123456);
    assert_eq!((meta.stream_info.channels, meta.stream_info.bits_per_sample), (2, 16));
    assert_eq!(meta.seek_table.len(), 1);
    assert_eq!(meta.vendor, "maker");
    assert_eq!(meta.comments, vec![("TITLE".into(), "x".into()), ("NOEQUALS".into(), String::new())]);
    for n in 0..m.len() {
        assert!(Metadata::parse_native(&m[..n]).is_err(), "prefix {n}");
    }
    let mut rng = Rng::new(1);
    for _ in 0..20000 {
        let mut g = m.clone();
        for _ in 0..1 + rng.next() % 4 {
            let i = rng.next() as usize % g.len();
            g[i] ^= 1 << (rng.next() % 8);
        }
        let _ = Metadata::parse_native(&g);
        let _ = Metadata::parse_dfla(&g[3..]);
    }
    assert!(matches!(Metadata::parse_native(b"OggS1234"), Err(Error::Invalid(_))));
}
