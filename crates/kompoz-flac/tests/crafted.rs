//! Streams crafted by the tests' own small encoder, for what libFLAC's encoder never writes: escaped Rice
//! partitions, LPC of every order with any precision and shift, 33-bit side channels, the header's every coding,
//! variable block sizes. Each is decoded as the crafter meant it, and as `flac -d` (libFLAC) decodes it.

mod common;

use common::craft::{BitWriter, Header, PLAIN, Residual, Sub, coded_number, decorrelated, frame, frame_raw, native};
use common::{Kind, Rng, decode_native, dir, flac, reference, signal};
use kompoz_flac::{Error, FlacDecoder, FrameHeader, StreamInfo};

/// One channel of an interleaved signal.
fn channel(src: &[i32], channels: usize, c: usize) -> Vec<i64> {
    src.iter().skip(c).step_by(channels).map(|&s| s as i64).collect()
}

/// Checks that the crafted frames decode to `expected` (per channel), by us and by `flac -d`.
fn check(name: &str, frames: &[Vec<u8>], blocks: &[usize], expected: &[Vec<i64>], rate: u32, bits: u32) {
    let channels = expected.len();
    let total: usize = blocks.iter().sum();
    let min = blocks[..blocks.len() - 1].iter().copied().min().unwrap_or(blocks[0]);
    let max = blocks.iter().copied().max().unwrap();
    let bytes = native(frames, min.min(max), max, rate, channels, bits, total as u64);
    let interleaved: Vec<i32> = (0..total).flat_map(|i| expected.iter().map(move |c| c[i] as i32)).collect();
    let d = decode_native(&bytes);
    assert_eq!(d.frames, frames.len());
    assert!(d.samples == interleaved, "{name}: our decode isn't what was crafted");
    let mut checked = "";
    if flac() {
        let path = dir().join(format!("crafted-{name}.flac"));
        std::fs::write(&path, &bytes).unwrap();
        assert!(reference(&path) == interleaved, "{name}: flac -d's decode isn't what was crafted");
        checked = " and flac -d";
    }
    eprintln!(
        "crafted {name}: {} frames, {} samples, {channels} ch, {bits} bits: as crafted by us{checked}",
        d.frames,
        interleaved.len()
    );
}

fn header(block: usize, rate: u32, bits: u32, assignment: u8, number: u64) -> Header {
    Header { variable: false, number, block, rate, rate_from_info: false, bits, assignment }
}

#[test]
fn escaped_partitions() {
    let block = 4096;
    let src = signal(Kind::Mixed, 2, 16, block * 16, 7);
    let (l, r) = (channel(&src, 2, 0), channel(&src, 2, 1));
    let mut frames = Vec::new();
    let mut i = 0;
    for wide in [false, true] {
        for (porder, every) in [(0, 1), (1, 1), (3, 2), (4, 3), (8, 1), (2, 4)] {
            let res = Residual { wide, partition_order: porder, escape_every: every };
            let (a, b) = (l[i * block..(i + 1) * block].to_vec(), r[i * block..(i + 1) * block].to_vec());
            let sub = if i % 2 == 0 { Sub::Fixed(2, res) } else { Sub::Lpc(vec![3, -1], 3, 1, res) };
            frames.push(frame(header(block, 44100, 16, 1, i as u64), &[(a, 0, sub.clone()), (b, 0, sub)]));
            i += 1;
        }
    }
    let blocks = vec![block; frames.len()];
    check("escaped", &frames, &blocks, &[l[..i * block].to_vec(), r[..i * block].to_vec()], 44100, 16);
}

#[test]
fn escape_widths_0_to_31() {
    // 32-bit samples, FIXED order 0 (the residual is the sample): partition p of 32 holds values of p bits.
    let block = 2048;
    let mut rng = Rng::new(9);
    let s: Vec<i64> = (0..block)
        .map(|i| {
            let w = (i / 64) as u32;
            match w {
                0 => 0,
                // The extremes of w bits now and then, otherwise anything in them.
                _ if i % 7 == 0 => -(1i64 << (w - 1)),
                _ if i % 7 == 1 => (1i64 << (w - 1)) - 1,
                _ => (rng.next() as i64) >> (64 - w),
            }
        })
        .collect();
    let mut frames = Vec::new();
    for wide in [false, true] {
        let res = Residual { wide, partition_order: 5, escape_every: 1 };
        frames.push(frame(header(block, 44100, 32, 0, wide as u64), &[(s.clone(), 0, Sub::Fixed(0, res))]));
    }
    check("escape-widths", &frames, &[block; 2], &[[s.clone(), s].concat()], 44100, 32);
}

#[test]
fn lpc_every_order_precision_and_shift() {
    let block = 1152;
    let mut rng = Rng::new(3);
    let mut frames = Vec::new();
    let mut expected = Vec::new();
    let mut n = 0u64;
    for order in 1..=32usize {
        for precision in [1, 2, 7, 12, 15] {
            let shift = ((order as u32 * 7 + precision) % 16) as i32;
            // Coefficients small enough that the prediction stays near the signal (the residual fits 32 bits).
            let cap = ((1i64 << (precision - 1)) - 1).min(((1i64 << shift) * 2 / order as i64).max(1));
            let coefs: Vec<i64> = (0..order)
                .map(|_| (rng.next() % (2 * cap as u64 + 1)) as i64 - cap)
                .map(|c| c.clamp(-(1i64 << (precision - 1)), (1i64 << (precision - 1)) - 1))
                .collect();
            let src = signal(Kind::Music, 1, 24, block, n);
            let s = channel(&src, 1, 0);
            let res = Residual { wide: true, partition_order: (order % 4) as u32, escape_every: 0 };
            frames
                .push(frame(header(block, 48000, 24, 0, n), &[(s.clone(), 0, Sub::Lpc(coefs, precision, shift, res))]));
            expected.extend(s);
            n += 1;
        }
    }
    let blocks = vec![block; frames.len()];
    check("lpc-any", &frames, &blocks, &[expected], 48000, 24);
}

#[test]
fn side_channel_33_bits() {
    // Left and right near the 32-bit extremes and opposite: their difference needs 33 bits.
    let block = 2048;
    let a = ((1i64 << 31) - 1) as f64;
    let l: Vec<i64> = (0..block * 6).map(|i| (a * (i as f64 * 0.01).sin()).round() as i64).collect();
    let r: Vec<i64> = l.iter().map(|&v| (-v - 1).max(-(1 << 31))).collect();
    let mut frames = Vec::new();
    let subs = [
        Sub::Verbatim,
        Sub::Fixed(2, PLAIN),
        Sub::Fixed(4, Residual { wide: true, partition_order: 2, escape_every: 2 }),
        Sub::Lpc(vec![2, -1], 1 + 2, 0, PLAIN),
        Sub::Verbatim,
        Sub::Fixed(3, Residual { wide: true, partition_order: 0, escape_every: 0 }),
    ];
    for (i, sub) in subs.into_iter().enumerate() {
        let assignment = [8, 9, 10][i % 3];
        let range = i * block..(i + 1) * block;
        let (c0, c1) = decorrelated(assignment, &l[range.clone()], &r[range]);
        frames.push(frame(header(block, 96000, 32, assignment, i as u64), &[(c0, 0, sub.clone()), (c1, 0, sub)]));
    }
    // The extremes themselves: left the largest, right the smallest (side 2^32 - 1), and the other way.
    let el: Vec<i64> = (0..block).map(|i| if i % 3 == 0 { (1 << 31) - 1 } else { -(1 << 31) }).collect();
    let er: Vec<i64> = el.iter().map(|&v| if v > 0 { -(1 << 31) } else { (1 << 31) - 1 }).collect();
    let mut all_l = l.clone();
    let mut all_r = r.clone();
    for assignment in [8, 9, 10] {
        let (c0, c1) = decorrelated(assignment, &el, &er);
        let n = frames.len() as u64;
        frames.push(frame(header(block, 96000, 32, assignment, n), &[(c0, 0, Sub::Verbatim), (c1, 0, Sub::Verbatim)]));
        all_l.extend(&el);
        all_r.extend(&er);
    }
    let blocks = vec![block; frames.len()];
    check("side33", &frames, &blocks, &[all_l, all_r], 96000, 32);
}

#[test]
fn wasted_bits_every_subframe_type() {
    let block = 1024;
    let mut frames = Vec::new();
    let mut l = Vec::new();
    let mut r = Vec::new();
    let cases: [(u32, Sub); 6] = [
        (31, Sub::Verbatim),
        (31, Sub::Constant),
        (8, Sub::Fixed(1, PLAIN)),
        (12, Sub::Lpc(vec![1], 1 + 1, 0, PLAIN)),
        (1, Sub::Fixed(0, Residual { wide: false, partition_order: 1, escape_every: 2 })),
        (20, Sub::Verbatim),
    ];
    for (i, (wasted, sub)) in cases.into_iter().enumerate() {
        let src = signal(if i == 1 { Kind::Silence } else { Kind::Music }, 2, 32, block, i as u64);
        let m = !((1i64 << wasted) - 1);
        let mut a: Vec<i64> = channel(&src, 2, 0).iter().map(|v| v & m).collect();
        let mut b: Vec<i64> = channel(&src, 2, 1).iter().map(|v| v & m).collect();
        if wasted == 31 {
            // Only 0 and -2^31 have 31 low zero bits.
            a = (0..block).map(|i| if i % 5 < 2 && i != 0 { -(1 << 31) } else { 0 }).collect();
            b = a.iter().map(|&v| if v == 0 { -(1 << 31) } else { 0 }).collect();
            if matches!(sub, Sub::Constant) {
                a = vec![-(1 << 31); block];
                b = vec![0; block];
            }
        }
        // Left/side for the verbatim ones: the side channel has 33 bits, `wasted` of them zero.
        let assignment = if matches!(sub, Sub::Verbatim) { 8 } else { 1 };
        let (c0, c1) = decorrelated(assignment, &a, &b);
        frames.push(frame(
            header(block, 44100, 32, assignment, i as u64),
            &[(c0, wasted, sub.clone()), (c1, wasted, sub)],
        ));
        l.extend(a);
        r.extend(b);
    }
    let blocks = vec![block; frames.len()];
    check("wasted", &frames, &blocks, &[l, r], 44100, 32);
}

#[test]
fn header_codings() {
    // Block sizes in 8 and 16 bits, sample rates in kHz, Hz and tens of Hz, bits per sample only STREAMINFO says.
    for (name, block, rate, bits) in [
        ("b8-khz", 200, 48000 * 5, 20),
        ("b16-hz", 3000, 7350, 12),
        ("b16-10hz", 999, 384000, 8),
        ("b8-4bit", 17, 655350, 4),
        ("b16-streaminfo-rate", 65535, 705601, 24),
        ("b16-1hz", 300, 1, 16),
    ] {
        let mut frames = Vec::new();
        let mut expected = vec![Vec::new(), Vec::new()];
        for i in 0..3u64 {
            let src = signal(Kind::Mixed, 2, bits, block, i);
            let (a, b) = (channel(&src, 2, 0), channel(&src, 2, 1));
            let sub = Sub::Fixed(1, PLAIN);
            let (c0, c1) = decorrelated(10, &a, &b);
            frames.push(frame(header(block, rate, bits, 10, i), &[(c0, 0, sub.clone()), (c1, 0, sub)]));
            expected[0].extend(a);
            expected[1].extend(b);
        }
        let h = FrameHeader::parse(&frames[0], None).unwrap();
        assert_eq!(h.block_size as usize, block);
        let known = !matches!(name, "b16-streaminfo-rate");
        assert_eq!(h.sample_rate, known.then_some(rate), "{name}");
        assert_eq!(h.bits, [8, 12, 16, 20, 24, 32].contains(&bits).then_some(bits as u8), "{name}");
        check(name, &frames, &[block; 3], &expected, rate, bits);
    }
}

#[test]
fn coded_numbers() {
    for (variable, number) in [
        (false, 0),
        (false, 127),
        (false, 128),
        (false, 2047),
        (false, 2048),
        (false, 65535),
        (false, 65536),
        (false, (1 << 21) - 1),
        (false, 1 << 21),
        (false, 1 << 26),
        (false, (1 << 31) - 1),
        (true, 1 << 31),
        (true, (1 << 36) - 1),
    ] {
        let h = Header { variable, number, block: 4096, rate: 44100, rate_from_info: false, bits: 16, assignment: 0 };
        let f = frame(h, &[(vec![0; 4096], 0, Sub::Constant)]);
        let p = FrameHeader::parse(&f, None).unwrap();
        assert_eq!((p.variable, p.number, p.header_len), (variable, number, 5 + coded_number(number).len()));
        let info = StreamInfo {
            min_block: 4096,
            max_block: 4096,
            sample_rate: 44100,
            channels: 1,
            bits_per_sample: 16,
            ..StreamInfo::default()
        };
        assert_eq!(p.first_sample(&info), if variable { number } else { number * 4096 });
        let mut out = Vec::new();
        assert_eq!(FlacDecoder::new(&info).decode_i32(&f, &mut out), Ok(4096));
    }
    // A fixed-size stream's frame number has at most 31 bits.
    let h = Header {
        variable: false,
        number: 1 << 31,
        block: 4096,
        rate: 44100,
        rate_from_info: false,
        bits: 16,
        assignment: 0,
    };
    assert_eq!(FrameHeader::parse(&frame(h, &[(vec![0; 4096], 0, Sub::Constant)]), None), None);
}

#[test]
fn variable_block_sizes() {
    let sizes = [16, 17, 1000, 4608, 192, 33, 4096, 65535, 576, 23, 5];
    let total: usize = sizes.iter().sum();
    let src = signal(Kind::Mixed, 2, 16, total, 11);
    let (l, r) = (channel(&src, 2, 0), channel(&src, 2, 1));
    let mut frames = Vec::new();
    let mut pos = 0;
    for (i, &n) in sizes.iter().enumerate() {
        let order = (i % 5).min(n);
        let res = Residual { wide: i % 2 == 0, partition_order: 0, escape_every: 0 };
        let sub = if i % 3 == 0 { Sub::Lpc(vec![2, -1], 3, 0, res) } else { Sub::Fixed(order, res) };
        let h = Header {
            variable: true,
            number: pos as u64,
            block: n,
            rate: 44100,
            rate_from_info: true,
            bits: 16,
            assignment: [1, 8, 9, 10][i % 4],
        };
        let (c0, c1) = decorrelated(h.assignment, &l[pos..pos + n], &r[pos..pos + n]);
        frames.push(frame(h, &[(c0, 0, sub.clone()), (c1, 0, sub)]));
        pos += n;
    }
    check("variable", &frames, &sizes, &[l, r], 44100, 16);
}

#[test]
fn variable_block_sizes_from_libflac_frames() {
    // libFLAC's own frames (LPC, every stereo mode), each segment encoded with its own block size, re-framed into
    // one variable block size stream: each header's frame number becomes its first sample.
    if !flac() {
        eprintln!("flac is not installed: skipped");
        return;
    }
    let sizes = [4096usize, 1152, 17, 65535, 333, 16, 4608, 2000];
    let total: usize = sizes.iter().sum();
    let src = signal(Kind::Mixed, 2, 16, total, 5);
    let mut frames = Vec::new();
    let mut pos = 0;
    for &n in &sizes {
        let part = &src[pos * 2..(pos + n) * 2];
        let b = n.to_string();
        let path = common::flac_stream(&format!("reframe-{n}.flac"), part, 2, 16, 44100, &["-8", "-b", &b]).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let d = decode_native(&bytes);
        assert_eq!(d.frames, 1);
        let (_, start) = kompoz_flac::Metadata::parse_native(&bytes).unwrap();
        let f = &bytes[start..];
        let h = FrameHeader::parse(f, None).unwrap();
        // The header rebuilt: the variable block size bit set, the coded number now the first sample.
        let mut nf = vec![f[0], f[1] | 1, f[2], f[3]];
        nf.extend(coded_number(pos as u64));
        nf.extend(&f[4 + coded_number(h.number).len()..h.header_len - 1]);
        nf.push(common::crc8(&nf));
        nf.extend(&f[h.header_len..f.len() - 2]);
        let crc = common::crc16(&nf);
        nf.extend(crc.to_be_bytes());
        frames.push(nf);
        pos += n;
    }
    let expected = vec![channel(&src, 2, 0), channel(&src, 2, 1)];
    check("libflac-reframed", &frames, &sizes, &expected, 44100, 16);
}

/// A one-channel 16-bit frame of 256 samples whose subframe `body` writes.
fn raw(body: impl FnOnce(&mut BitWriter)) -> Vec<u8> {
    frame_raw(header(256, 44100, 16, 0, 0), body)
}

fn decode(frame: &[u8]) -> Result<usize, Error> {
    let info = StreamInfo {
        min_block: 256,
        max_block: 256,
        sample_rate: 44100,
        channels: 1,
        bits_per_sample: 16,
        ..StreamInfo::default()
    };
    FlacDecoder::new(&info).decode_i32(frame, &mut Vec::new())
}

#[test]
fn invalid_frames() {
    let s: Vec<i64> = (0..256).map(|i| i * 3).collect();
    // A valid frame first (the crafting works).
    assert_eq!(decode(&raw(|w| common::craft::subframe(w, &s, 16, 0, &Sub::Fixed(1, PLAIN)))), Ok(256));
    let invalid = |f: Vec<u8>, why: &str| {
        assert!(matches!(decode(&f), Err(Error::Invalid(_))), "{why}: {:?}", decode(&f));
    };
    // A negative LPC shift.
    invalid(raw(|w| common::craft::subframe(w, &s, 16, 0, &Sub::Lpc(vec![1], 2, -1, PLAIN))), "negative shift");
    // Coefficient precision code 15.
    invalid(
        raw(|w| {
            w.bits(0x20, 8); // padding, LPC order 1, no wasted bits
            w.signed(0, 16);
            w.bits(15, 4);
        }),
        "precision 15",
    );
    // Reserved subframe types.
    for kind in [2, 3, 4, 5, 6, 7, 13, 14, 15, 16, 24, 31] {
        invalid(
            raw(|w| {
                w.bits(kind << 1, 8);
                w.bits(0, 16 * 256);
            }),
            "reserved subframe type",
        );
    }
    // The padding bit set.
    invalid(raw(|w| w.bits(0x80, 8)), "padding bit");
    // Reserved residual coding methods.
    for method in [2, 3] {
        invalid(
            raw(|w| {
                w.bits(8 << 1, 8); // FIXED order 0
                w.bits(method, 2);
                w.bits(0, 4 + 4 + 300);
            }),
            "residual method",
        );
    }
    // A partition order the block size can't split (256 >> 9 is 0) and one leaving the first partition fewer
    // samples than the predictor's order.
    for (order, porder) in [(0, 9), (4, 7), (1, 9)] {
        invalid(
            raw(|w| {
                w.bits((8 + order) << 1, 8);
                w.bits(0, 16 * order as u32);
                w.bits(0, 2);
                w.bits(porder, 4);
                w.bits(0, 512);
            }),
            "partition order",
        );
    }
    // Wasted bits as many as the bits per sample.
    invalid(
        raw(|w| {
            w.bits(1, 8); // CONSTANT with wasted bits
            w.unary(15);
            w.bits(0, 8);
        }),
        "wasted bits",
    );
    let good = raw(|w| common::craft::subframe(w, &s, 16, 0, &Sub::Verbatim));
    // Header fields: no sync code, a reserved bit, block size code 0, rate code 15, reserved channel assignments,
    // bits code 3 (each with the header's CRC-8 made right again).
    let rehead = |edit: &dyn Fn(&mut Vec<u8>)| {
        let h = FrameHeader::parse(&good, None).unwrap();
        let mut f = good[..h.header_len - 1].to_vec();
        edit(&mut f);
        f.push(common::crc8(&f));
        f.extend(&good[h.header_len..]);
        f
    };
    invalid(rehead(&|f| f[1] = 0xFA), "sync code");
    invalid(rehead(&|f| f[3] |= 1), "reserved header bit");
    invalid(rehead(&|f| f[2] &= 0x0F), "block size code 0");
    invalid(rehead(&|f| f[2] |= 0x0F), "sample rate code 15");
    for ch in 11..16 {
        invalid(rehead(&|f| f[3] = (f[3] & 0x0F) | ch << 4), "reserved channel assignment");
    }
    invalid(rehead(&|f| f[3] = (f[3] & 0xF1) | 3 << 1), "bits code 3");
    // The checksums.
    let mut f = good.clone();
    f[4] ^= 1;
    invalid(f, "CRC-8");
    let mut f = good.clone();
    let n = f.len();
    f[n - 1] ^= 0x40;
    invalid(f, "CRC-16");
    // Truncated: every shorter prefix.
    for n in 0..good.len() {
        let r = decode(&good[..n]);
        assert!(r == Err(Error::Truncated) || matches!(r, Err(Error::Invalid(_))), "prefix {n}: {r:?}");
    }
    // A frame whose channel count differs from STREAMINFO's.
    invalid(rehead(&|f| f[3] = (f[3] & 0x0F) | 1 << 4), "channel count");
}
