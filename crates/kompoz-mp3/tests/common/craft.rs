//! Streams the tests build themselves, for what no installed encoder makes: Layer I (a minimal encoder quantizing
//! tones straight into subbands) and Layer III frames with intensity stereo and mixed blocks (spectra of -1, 0 and 1
//! coded in count1 table B, with random scalefactors, gains and block types).

// The encoders follow the decoder's indexed notation (subband, channel and sample indices into several arrays).
#![allow(clippy::needless_range_loop)]

/// A deterministic random source (xorshift).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9e3779b97f4a7c15) | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number in `0..n`.
    pub fn below(&mut self, n: u32) -> u32 {
        (self.next() >> 33) as u32 % n.max(1)
    }

    /// A float in -1..1.
    pub fn signed(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
}

/// Writes bits, most significant first.
#[derive(Default)]
pub struct BitWriter {
    pub bytes: Vec<u8>,
    pub bits: usize,
}

impl BitWriter {
    pub fn put(&mut self, value: u32, n: u32) {
        for i in (0..n).rev() {
            if self.bits.is_multiple_of(8) {
                self.bytes.push(0);
            }
            if (value >> i) & 1 != 0 {
                *self.bytes.last_mut().unwrap() |= 0x80 >> (self.bits % 8);
            }
            self.bits += 1;
        }
    }
}

/// The CRC-16 of the header's last two bytes and the first `bits` bits of `body`.
pub fn crc16(header: &[u8], body: &[u8], bits: usize) -> u16 {
    let mut crc = 0xffffu16;
    let mut feed = |bit: u8| {
        let top = (crc >> 15) as u8 & 1;
        crc <<= 1;
        if top ^ bit != 0 {
            crc ^= 0x8005;
        }
    };
    for &b in &header[2..4] {
        for i in 0..8 {
            feed((b >> (7 - i)) & 1);
        }
    }
    for i in 0..bits {
        feed((body[i / 8] >> (7 - i % 8)) & 1);
    }
    crc
}

/// A Layer I stream's settings.
pub struct Layer1 {
    /// Header bits 12..13 of the version: 3 MPEG-1, 2 MPEG-2, 0 MPEG-2.5.
    pub version: u32,
    pub rate_index: u32,
    pub bitrate_index: u32,
    /// 0 stereo, 1 joint stereo, 2 dual channel, 3 mono.
    pub mode: u32,
    pub mode_extension: u32,
    pub crc: bool,
    pub frames: usize,
}

const L1_BITRATES: [[u32; 15]; 2] = [
    [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448],
    [0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256],
];

/// A minimal Layer I encoder: each subband carries a tone of its own (with a little noise) straight in the subband
/// domain; scalefactors from each subband's peak; bits allocated from the low subbands up while the frame has room.
pub fn layer1_stream(s: &Layer1, seed: u64) -> Vec<u8> {
    let mut rng = Rng::new(seed);
    let rate = [44100, 48000, 32000][s.rate_index as usize]
        >> match s.version {
            3 => 0,
            2 => 1,
            _ => 2,
        };
    let kbps = L1_BITRATES[(s.version != 3) as usize][s.bitrate_index as usize];
    let nch = if s.mode == 3 { 1 } else { 2 };
    let bound = if s.mode == 1 { 4 * (s.mode_extension as usize + 1) } else { 32 };
    let mut out = Vec::new();
    // The slots (4 bytes) per frame, with padding spreading the remainder.
    let slots_num = 12 * kbps as u64 * 1000;
    let mut rest = 0u64;
    let mut phase = [[0f64; 32]; 2];
    for frame in 0..s.frames {
        rest += slots_num % rate as u64;
        let padding = rest >= rate as u64;
        if padding {
            rest -= rate as u64;
        }
        let len = (slots_num / rate as u64 + padding as u64) as usize * 4;
        // Subband samples: a tone per subband, louder low, changing frame by frame.
        let mut x = [[[0f64; 12]; 32]; 2];
        for ch in 0..nch {
            for sb in 0..32 {
                let amp = 0.9 / (1.0 + sb as f64 * 0.3) * (0.3 + 0.7 * ((frame + sb + ch) % 5) as f64 / 4.0);
                let w = 0.2 + 0.1 * sb as f64 + 0.05 * ch as f64;
                for t in 0..12 {
                    phase[ch][sb] += w;
                    x[ch][sb][t] = amp * phase[ch][sb].sin() + 0.01 * rng.signed();
                }
            }
        }
        // Scalefactors: the smallest 2^(1 - i/3) not below the peak.
        let mut scf = [[0u32; 32]; 2];
        for ch in 0..nch {
            for sb in 0..32 {
                let peak = x[ch][sb].iter().fold(0f64, |m, v| m.max(v.abs())).max(1e-9);
                let mut i = 0;
                while i < 62 && 2f64.powf(1.0 - (i + 1) as f64 / 3.0) >= peak {
                    i += 1;
                }
                scf[ch][sb] = i;
            }
        }
        // Allocation: from 15 bits down by subband, then fit the frame.
        let header_bits = 32 + if s.crc { 16 } else { 0 };
        let alloc_bits: usize = (0..32).map(|sb| if sb < bound { 4 * nch } else { 4 }).sum();
        let mut alloc = [[0u32; 32]; 2];
        for ch in 0..nch {
            for sb in 0..32 {
                alloc[ch][sb] = (14u32).saturating_sub(sb as u32 / 2 + ch as u32 * 2 + rng.below(3));
            }
        }
        for sb in bound..32 {
            alloc[1][sb] = alloc[0][sb];
        }
        let cost = |alloc: &[[u32; 32]; 2]| -> usize {
            let mut bits = header_bits + alloc_bits;
            for sb in 0..32 {
                for ch in 0..nch {
                    if alloc[ch][sb] != 0 {
                        bits += 6;
                        if sb < bound || ch == 0 {
                            bits += 12 * (alloc[ch][sb] as usize + 1);
                        }
                    }
                }
            }
            bits
        };
        assert!(header_bits + alloc_bits <= len * 8, "a frame too small for its bit allocation");
        while cost(&alloc) > len * 8 {
            // Take a bit from the largest allocation, the highest subband first.
            let (ch, sb) = (0..nch)
                .flat_map(|ch| (0..32).map(move |sb| (ch, sb)))
                .max_by_key(|&(ch, sb)| (alloc[ch][sb], sb))
                .unwrap();
            alloc[ch][sb] -= 1;
            if sb >= bound {
                let a = alloc[ch][sb];
                alloc[0][sb] = a;
                alloc[1][sb] = a;
            }
        }
        let mut w = BitWriter::default();
        let header = 0xffe0_0000u32
            | (s.version << 19)
            | (3 << 17)
            | ((!s.crc) as u32) << 16
            | (s.bitrate_index << 12)
            | (s.rate_index << 10)
            | (padding as u32) << 9
            | (s.mode << 6)
            | (s.mode_extension << 4);
        w.put(header, 32);
        if s.crc {
            w.put(0, 16);
        }
        let body_start = w.bits;
        for sb in 0..32 {
            for ch in 0..nch {
                if sb < bound || ch == 0 {
                    w.put(alloc[ch][sb], 4);
                }
            }
        }
        let protected = w.bits - body_start;
        for sb in 0..32 {
            for ch in 0..nch {
                if alloc[ch][sb] != 0 {
                    w.put(scf[ch][sb], 6);
                }
            }
        }
        for t in 0..12 {
            for sb in 0..32 {
                for ch in 0..nch {
                    if sb >= bound && ch == 1 {
                        continue;
                    }
                    let a = alloc[ch][sb];
                    if a == 0 {
                        continue;
                    }
                    let nb = a + 1;
                    let n = ((1u32 << nb) - 1) as f64;
                    let sf = 2f64.powf(1.0 - scf[ch][sb] as f64 / 3.0);
                    let v = ((x[ch][sb][t] / sf * n + n - 1.0) / 2.0).round().clamp(0.0, n - 1.0) as u32;
                    w.put(v, nb);
                }
            }
        }
        let mut bytes = w.bytes;
        bytes.resize(len, 0);
        if s.crc {
            let crc = crc16(&bytes[..4], &bytes[6..], protected);
            bytes[4..6].copy_from_slice(&crc.to_be_bytes());
        }
        out.extend_from_slice(&bytes);
    }
    out
}

/// A Layer III stream's settings for [`layer3_stream`].
pub struct Layer3 {
    /// 3 MPEG-1, 2 MPEG-2, 0 MPEG-2.5.
    pub version: u32,
    pub rate_index: u32,
    pub bitrate_index: u32,
    /// 0 stereo, 1 joint stereo, 3 mono.
    pub mode: u32,
    pub mode_extension: u32,
    pub crc: bool,
    pub frames: usize,
    /// The block kinds frames cycle through: 0 long, 1 start, 2 short, 3 stop, 4 mixed.
    pub blocks: &'static [u8],
}

const L3_BITRATES: [[u32; 15]; 2] = [
    [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],
    [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
];

/// Short-block band starts of a rate (for the right channel's zero part per window).
fn short_bands(version: u32, rate_index: u32) -> [usize; 14] {
    match (version, rate_index) {
        (3, 0) => [0, 4, 8, 12, 16, 22, 30, 40, 52, 66, 84, 106, 136, 192],
        (3, 1) => [0, 4, 8, 12, 16, 22, 28, 38, 50, 64, 80, 100, 126, 192],
        (3, _) => [0, 4, 8, 12, 16, 22, 30, 42, 58, 78, 104, 138, 180, 192],
        (2, 0) => [0, 4, 8, 12, 18, 24, 32, 42, 56, 74, 100, 132, 174, 192],
        (2, 1) => [0, 4, 8, 12, 18, 26, 36, 48, 62, 80, 104, 136, 180, 192],
        (0, 2) => [0, 8, 16, 24, 36, 52, 72, 96, 124, 160, 162, 164, 166, 192],
        _ => [0, 4, 8, 12, 18, 26, 36, 48, 62, 80, 104, 134, 174, 192],
    }
}

/// Layer III frames of random spectra (values -1, 0 and 1 in count1 table B, no reservoir) with random
/// scalefactors and gains: in joint stereo, the right channel zero above a random point (per window in short
/// blocks), so intensity stereo codes the rest from the right channel's scalefactors (illegal positions too).
pub fn layer3_stream(s: &Layer3, seed: u64) -> Vec<u8> {
    let mut rng = Rng::new(seed);
    let lsf = s.version != 3;
    let rate = [44100, 48000, 32000][s.rate_index as usize]
        >> match s.version {
            3 => 0,
            2 => 1,
            _ => 2,
        };
    let kbps = L3_BITRATES[lsf as usize][s.bitrate_index as usize];
    let nch = if s.mode == 3 { 1 } else { 2 };
    let granules = if lsf { 1 } else { 2 };
    let side_len = match (lsf, nch) {
        (false, 1) => 17,
        (false, _) => 32,
        (true, 1) => 9,
        _ => 17,
    };
    let intensity = s.mode == 1 && s.mode_extension & 1 != 0;
    let bands = short_bands(s.version, s.rate_index);
    let mut out = Vec::new();
    let num = (if lsf { 72 } else { 144 }) * kbps as u64 * 1000;
    let mut rest = 0u64;
    for frame in 0..s.frames {
        rest += num % rate as u64;
        let padding = rest >= rate as u64;
        if padding {
            rest -= rate as u64;
        }
        let len = (num / rate as u64 + padding as u64) as usize;
        let header = 0xffe0_0000u32
            | (s.version << 19)
            | (1 << 17)
            | ((!s.crc) as u32) << 16
            | (s.bitrate_index << 12)
            | (s.rate_index << 10)
            | (padding as u32) << 9
            | (s.mode << 6)
            | (s.mode_extension << 4);
        let mut side = BitWriter::default();
        let mut main = BitWriter::default();
        side.put(0, if lsf { 8 } else { 9 });
        side.put(
            0,
            match (lsf, nch) {
                (false, 1) => 5,
                (false, _) => 3,
                (true, 1) => 1,
                _ => 2,
            },
        );
        if !lsf {
            side.put(0, 4 * nch as u32);
        }
        for gr in 0..granules {
            let kind = s.blocks[(frame * granules + gr) % s.blocks.len()];
            // The right channel's zero part: from a random line (long) or band per window (short).
            let right_from = 24 + rng.below(300) as usize;
            let mut right_short_from = [rng.below(13) as usize, rng.below(13) as usize, rng.below(13) as usize];
            // Now and then a mixed block's right channel ends in its long part (intensity coded from there).
            let mut right_long_end = 36;
            if rng.below(3) == 0 {
                right_short_from = [3; 3];
                right_long_end = rng.below(36) as usize;
            }
            for ch in 0..nch {
                let start = main.bits;
                let (block_type, mixed) = match kind {
                    4 => (2u32, true),
                    k => (k as u32, false),
                };
                let short = block_type == 2;
                let right_is = intensity && ch == 1;
                // Scalefactors.
                let compress;
                let preflag = !lsf && rng.below(4) == 0;
                if lsf {
                    if right_is {
                        // slen 3, 3, 3, 0 (illegal position 7, where mpg123 and the standard agree).
                        compress = ((3 * 36 + 3 * 6 + 3) << 1) | rng.below(2);
                        let counts: [usize; 3] = match (short, mixed) {
                            (false, _) => [7, 7, 7],
                            (true, false) => [12, 12, 12],
                            (true, true) => [6, 15, 12],
                        };
                        for c in counts {
                            for _ in 0..c {
                                main.put(rng.below(8), 3);
                            }
                        }
                    } else {
                        // slen 2, 2, 1, 1.
                        compress = ((2 * 5 + 2) << 4) | (1 << 2) | 1;
                        let counts: [usize; 4] = match (short, mixed) {
                            (false, _) => [6, 5, 5, 5],
                            (true, false) => [9, 9, 9, 9],
                            (true, true) => [6, 9, 9, 9],
                        };
                        for (i, c) in counts.into_iter().enumerate() {
                            for _ in 0..c {
                                main.put(rng.below(if i < 2 { 4 } else { 2 }), if i < 2 { 2 } else { 1 });
                            }
                        }
                    }
                } else {
                    // slen 3 and 3 (or 4 and 2 outside intensity stereo).
                    compress = if right_is || rng.below(2) == 0 { 13 } else { 14 };
                    let (slen1, slen2) = if compress == 13 { (3, 3) } else { (4, 2) };
                    if short {
                        if mixed {
                            for _ in 0..8 {
                                main.put(rng.below(1 << slen1), slen1);
                            }
                        }
                        for sfb in if mixed { 3 } else { 0 }..12 {
                            let slen = if sfb < 6 { slen1 } else { slen2 };
                            for _ in 0..3 {
                                main.put(rng.below(1 << slen), slen);
                            }
                        }
                    } else {
                        for sfb in 0..21 {
                            let slen = if sfb < 11 { slen1 } else { slen2 };
                            main.put(rng.below(1 << slen), slen);
                        }
                    }
                }
                // The spectrum in coding order (short blocks: band by band, window by window).
                let mut values = [0i32; 576];
                let top = 120 + rng.below(456) as usize;
                for (i, v) in values.iter_mut().enumerate().take(top) {
                    let zero = if ch == 1 && intensity {
                        if mixed && i < 36 {
                            i >= right_long_end
                        } else if short {
                            // The window of line i in coding order.
                            let first = if mixed { 3 } else { 0 };
                            let mut w = 0;
                            let mut sfb_of = 12;
                            for sfb in first..13 {
                                let lo = 3 * bands[sfb];
                                let width = bands[sfb + 1] - bands[sfb];
                                if i >= lo && i < lo + 3 * width {
                                    w = (i - lo) / width;
                                    sfb_of = sfb;
                                    break;
                                }
                            }
                            sfb_of >= right_short_from[w].max(first)
                        } else {
                            i >= right_from
                        }
                    } else {
                        false
                    };
                    if !zero && rng.below(3) != 0 {
                        *v = if rng.below(2) == 0 { 1 } else { -1 };
                    }
                }
                for i in (0..top.div_ceil(4) * 4).step_by(4) {
                    let q: [i32; 4] = [values[i], values[i + 1], values[i + 2], values[i + 3]];
                    let pattern = q.iter().fold(0, |p, &v| (p << 1) | (v != 0) as u32);
                    main.put(15 - pattern, 4);
                    for v in q {
                        if v != 0 {
                            main.put((v < 0) as u32, 1);
                        }
                    }
                }
                let part2_3 = main.bits - start;
                // Side information.
                side.put(part2_3 as u32, 12);
                side.put(0, 9);
                side.put(170 + rng.below(30), 8);
                side.put(compress, if lsf { 9 } else { 4 });
                if block_type != 0 {
                    side.put(1, 1);
                    side.put(block_type, 2);
                    side.put(mixed as u32, 1);
                    side.put(0, 10);
                    for _ in 0..3 {
                        side.put(rng.below(3), 3);
                    }
                } else {
                    side.put(0, 1);
                    side.put(0, 15);
                    side.put(rng.below(16), 4);
                    side.put(rng.below(8), 3);
                }
                if !lsf {
                    side.put(preflag as u32, 1);
                }
                side.put(rng.below(2), 1);
                side.put(1, 1);
            }
        }
        assert_eq!(side.bits, side_len * 8);
        let mut bytes = header.to_be_bytes().to_vec();
        if s.crc {
            let crc = crc16(&bytes, &side.bytes, side.bits);
            bytes.extend_from_slice(&crc.to_be_bytes());
        }
        bytes.extend_from_slice(&side.bytes);
        assert!(bytes.len() + main.bytes.len() <= len, "the frame's main data doesn't fit");
        bytes.extend_from_slice(&main.bytes);
        bytes.resize(len, 0);
        out.extend_from_slice(&bytes);
    }
    out
}
