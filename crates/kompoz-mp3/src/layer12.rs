//! Layers I and II (ISO/IEC 11172-3 2.4.1.5 to 2.4.3.3, and ISO/IEC 13818-3's lower sampling frequencies):
//! bit allocation, scalefactors (Layer II's selection information), sample grouping, requantization and the
//! joint stereo bound, into subband samples for the synthesis filterbank.

use crate::bits::BitReader;
use crate::header::{FrameHeader, Mode};
use crate::{Error, crc};

/// Subband samples of one frame: per channel, up to 36 slots of 32 subbands.
pub(crate) type Slots = [[[f32; 32]; 36]; 2];

/// The scalefactors: `2^(1 - i / 3)` for index `i` (63 is not a scalefactor and reads as 0, as mpg123 has it).
fn scalefactor(i: u32) -> f32 {
    if i >= 63 { 0.0 } else { (2f64.powf(1.0 - i as f64 / 3.0)) as f32 }
}

/// A requantized sample: code `v` of `n` levels to `(2v - (n - 1)) / n`, which is the standard's
/// `C * (s''' + D)` for every quantization class.
#[inline]
fn requantize(v: u32, n: u32) -> f32 {
    (2.0 * v as f32 - (n - 1) as f32) / n as f32
}

/// The joint stereo bound (the first subband coded once for both channels).
fn bound(h: &FrameHeader, limit: usize) -> usize {
    if h.mode == Mode::JointStereo { (4 * (h.mode_extension as usize + 1)).min(limit) } else { limit }
}

/// Decodes a Layer I frame (whole, header first) into 12 slots; whether its CRC (if any) matched.
pub(crate) fn decode_layer1(h: &FrameHeader, frame: &[u8], out: &mut Slots) -> Result<bool, Error> {
    let nch = h.channels as usize;
    let start = 4 + 2 * h.crc as usize;
    let mut br = BitReader::new(frame.get(start..).ok_or(Error::Truncated)?);
    let bound = bound(h, 32);
    let mut alloc = [[0u32; 32]; 2];
    for sb in 0..32 {
        let shared = sb >= bound;
        for ch in 0..nch {
            alloc[ch][sb] = if shared && ch == 1 { alloc[0][sb] } else { br.read(4) };
            if alloc[ch][sb] == 15 {
                return Err(Error::Invalid("Layer I bit allocation 15"));
            }
        }
    }
    let crc_ok = !h.crc || crc::check(frame, br.pos());
    let mut scale = [[0f32; 32]; 2];
    for sb in 0..32 {
        for ch in 0..nch {
            if alloc[ch][sb] != 0 {
                scale[ch][sb] = scalefactor(br.read(6));
            }
        }
    }
    for s in 0..12 {
        for sb in 0..32 {
            let shared = sb >= bound;
            let mut value = 0f32;
            for ch in 0..nch {
                let a = alloc[ch][sb];
                if a == 0 {
                    out[ch][s][sb] = 0.0;
                    continue;
                }
                if !(shared && ch == 1) {
                    let bits = a + 1;
                    value = requantize(br.read(bits), (1 << bits) - 1);
                }
                out[ch][s][sb] = value * scale[ch][sb];
            }
        }
    }
    if br.pos() > br.len() {
        return Err(Error::Truncated);
    }
    Ok(crc_ok)
}

/// A Layer II quantization class: levels, and whether three samples are grouped in one codeword.
#[derive(Clone, Copy)]
struct Class {
    levels: u32,
    /// The bits of one codeword: of three grouped samples, or of one sample.
    bits: u32,
    grouped: bool,
}

/// ISO/IEC 11172-3 Table 3-B.4's classes.
const CLASSES: [Class; 17] = [
    Class { levels: 3, bits: 5, grouped: true },
    Class { levels: 5, bits: 7, grouped: true },
    Class { levels: 7, bits: 3, grouped: false },
    Class { levels: 9, bits: 10, grouped: true },
    Class { levels: 15, bits: 4, grouped: false },
    Class { levels: 31, bits: 5, grouped: false },
    Class { levels: 63, bits: 6, grouped: false },
    Class { levels: 127, bits: 7, grouped: false },
    Class { levels: 255, bits: 8, grouped: false },
    Class { levels: 511, bits: 9, grouped: false },
    Class { levels: 1023, bits: 10, grouped: false },
    Class { levels: 2047, bits: 11, grouped: false },
    Class { levels: 4095, bits: 12, grouped: false },
    Class { levels: 8191, bits: 13, grouped: false },
    Class { levels: 16383, bits: 14, grouped: false },
    Class { levels: 32767, bits: 15, grouped: false },
    Class { levels: 65535, bits: 16, grouped: false },
];

/// A subband's allocation rule: the classes its allocation codes 1, 2, ... select (the code's width is the
/// number of bits to hold them all).
struct Rule {
    nbal: u32,
    classes: &'static [u8],
}

const R4_A0: Rule = Rule { nbal: 4, classes: &[0, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16] };
const R4_A3: Rule = Rule { nbal: 4, classes: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16] };
const R3_A11: Rule = Rule { nbal: 3, classes: &[0, 1, 2, 3, 4, 5, 16] };
const R2_A23: Rule = Rule { nbal: 2, classes: &[0, 1, 16] };
const R4_C0: Rule = Rule { nbal: 4, classes: &[0, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] };
const R3_C2: Rule = Rule { nbal: 3, classes: &[0, 1, 3, 4, 5, 6, 7] };
const R4_L0: Rule = Rule { nbal: 4, classes: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14] };
const R3_L4: Rule = Rule { nbal: 3, classes: &[0, 1, 3, 4, 5, 6, 7] };
const R2_L11: Rule = Rule { nbal: 2, classes: &[0, 1, 3] };

/// The rule of subband `sb` in an allocation table: ISO/IEC 11172-3 Tables 3-B.2a to d (`0` to `3`) and ISO/IEC
/// 13818-3 Table B.1 (`4`).
fn rule(table: usize, sb: usize) -> &'static Rule {
    match table {
        0 | 1 => match sb {
            0..=2 => &R4_A0,
            3..=10 => &R4_A3,
            11..=22 => &R3_A11,
            _ => &R2_A23,
        },
        2 | 3 => match sb {
            0..=1 => &R4_C0,
            _ => &R3_C2,
        },
        _ => match sb {
            0..=3 => &R4_L0,
            4..=10 => &R3_L4,
            _ => &R2_L11,
        },
    }
}

/// The allocation table of a frame (an index for [`rule`]) and its number of coded subbands.
fn table(h: &FrameHeader, frame_len: usize) -> (usize, usize) {
    if h.is_lsf() {
        return (4, 30);
    }
    let bitrate = if h.bitrate_kbps != 0 {
        h.bitrate_kbps
    } else {
        // Free format: the bitrate the frame's length gives.
        ((frame_len - h.padding as usize) as u64 * h.sample_rate as u64 / 144_000) as u32
    };
    let per_channel = bitrate / h.channels as u32;
    let table = if (h.sample_rate == 48000 && per_channel >= 56) || (56..=80).contains(&per_channel) {
        0
    } else if h.sample_rate != 48000 && per_channel >= 96 {
        1
    } else if h.sample_rate != 32000 && per_channel <= 48 {
        2
    } else {
        3
    };
    (table, [27, 30, 8, 12][table])
}

/// Decodes a Layer II frame (whole, header first) into 36 slots; whether its CRC (if any) matched.
pub(crate) fn decode_layer2(h: &FrameHeader, frame: &[u8], out: &mut Slots) -> Result<bool, Error> {
    let nch = h.channels as usize;
    let start = 4 + 2 * h.crc as usize;
    let mut br = BitReader::new(frame.get(start..).ok_or(Error::Truncated)?);
    let (table, limit) = table(h, frame.len());
    let bound = bound(h, limit);
    // The class of each allocated subband (None: not allocated).
    let mut class: [[Option<Class>; 32]; 2] = [[None; 32]; 2];
    for sb in 0..limit {
        let rule = rule(table, sb);
        for ch in 0..nch {
            class[ch][sb] = if sb >= bound && ch == 1 {
                class[0][sb]
            } else {
                match br.read(rule.nbal) as usize {
                    0 => None,
                    a => Some(CLASSES[rule.classes[a - 1] as usize]),
                }
            };
        }
    }
    let mut scfsi = [[0u32; 32]; 2];
    for sb in 0..limit {
        for ch in 0..nch {
            if class[ch][sb].is_some() {
                scfsi[ch][sb] = br.read(2);
            }
        }
    }
    let crc_ok = !h.crc || crc::check(frame, br.pos());
    let mut scale = [[[0f32; 3]; 32]; 2];
    for sb in 0..limit {
        for ch in 0..nch {
            if class[ch][sb].is_some() {
                let s = &mut scale[ch][sb];
                match scfsi[ch][sb] {
                    0 => *s = [br.read(6), br.read(6), br.read(6)].map(scalefactor),
                    1 => {
                        let a = scalefactor(br.read(6));
                        *s = [a, a, scalefactor(br.read(6))];
                    }
                    2 => *s = [scalefactor(br.read(6)); 3],
                    _ => {
                        let a = scalefactor(br.read(6));
                        let b = scalefactor(br.read(6));
                        *s = [a, b, b];
                    }
                }
            }
        }
    }
    for gr in 0..12 {
        let part = gr / 4;
        for sb in 0..32 {
            let mut values = [0f32; 3];
            for ch in 0..nch {
                let Some(c) = class[ch][sb].filter(|_| sb < limit) else {
                    for j in 0..3 {
                        out[ch][gr * 3 + j][sb] = 0.0;
                    }
                    continue;
                };
                if !(sb >= bound && ch == 1) {
                    if c.grouped {
                        let mut code = br.read(c.bits);
                        for v in values.iter_mut() {
                            *v = requantize(code % c.levels, c.levels);
                            code /= c.levels;
                        }
                    } else {
                        for v in values.iter_mut() {
                            *v = requantize(br.read(c.bits), c.levels);
                        }
                    }
                }
                let s = scale[ch][sb][part];
                for j in 0..3 {
                    out[ch][gr * 3 + j][sb] = values[j] * s;
                }
            }
        }
    }
    if br.pos() > br.len() {
        return Err(Error::Truncated);
    }
    Ok(crc_ok)
}
