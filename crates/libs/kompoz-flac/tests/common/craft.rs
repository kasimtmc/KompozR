//! A small FLAC encoder for crafting streams with what libFLAC's encoder never writes (escaped Rice partitions,
//! any LPC coefficients, precision and shift, 33-bit side channels, every header coding, variable block sizes),
//! written from RFC 9639 independently of the decoder.

use super::{crc8, crc16};

/// Writes bits MSB first.
#[derive(Default)]
pub struct BitWriter {
    pub bytes: Vec<u8>,
    acc: u8,
    n: u32,
}

impl BitWriter {
    pub fn bit(&mut self, b: bool) {
        self.acc = self.acc << 1 | b as u8;
        self.n += 1;
        if self.n == 8 {
            self.bytes.push(self.acc);
            self.acc = 0;
            self.n = 0;
        }
    }
    /// The low `bits` bits of `v`.
    pub fn bits(&mut self, v: u64, bits: u32) {
        for i in (0..bits).rev() {
            self.bit(v.checked_shr(i).unwrap_or(0) & 1 != 0);
        }
    }
    pub fn signed(&mut self, v: i64, bits: u32) {
        assert!(bits == 64 || (v >= -(1i64 << (bits - 1)) && v < (1i64 << (bits - 1))), "{v} in {bits} bits");
        self.bits(v as u64, bits);
    }
    pub fn unary(&mut self, zeros: u64) {
        for _ in 0..zeros {
            self.bit(false);
        }
        self.bit(true);
    }
    pub fn align(&mut self) {
        while self.n != 0 {
            self.bit(false);
        }
    }
}

/// How a subframe's residual is coded.
#[derive(Clone, Copy, Debug)]
pub struct Residual {
    /// 4-bit (false) or 5-bit (true) Rice parameters.
    pub wide: bool,
    pub partition_order: u32,
    /// Escape (raw bits) every partition whose index modulo this is 0 (0: none).
    pub escape_every: usize,
}

pub const PLAIN: Residual = Residual { wide: false, partition_order: 0, escape_every: 0 };

/// A subframe's coding.
#[derive(Clone, Debug)]
pub enum Sub {
    Constant,
    Verbatim,
    Fixed(usize, Residual),
    /// Coefficients (the one for the sample just before first), precision, shift.
    Lpc(Vec<i64>, u32, i32, Residual),
}

/// The bits a signed value needs.
fn signed_bits(v: i64) -> u32 {
    if v >= 0 { 65 - v.leading_zeros() } else { 65 - (!v).leading_zeros() }
}

fn residual(w: &mut BitWriter, res: &[i64], order: usize, block: usize, r: Residual) {
    w.bits(r.wide as u64, 2);
    w.bits(r.partition_order as u64, 4);
    let parts = 1usize << r.partition_order;
    let psize = block >> r.partition_order;
    assert_eq!(psize * parts, block);
    let (pbits, escape) = if r.wide { (5, 31) } else { (4, 15) };
    let mut pos = 0;
    for p in 0..parts {
        let n = if p == 0 { psize - order } else { psize };
        let part = &res[pos..pos + n];
        pos += n;
        if r.escape_every != 0 && p % r.escape_every == 0 {
            let width = part.iter().map(|&v| if v == 0 { 0 } else { signed_bits(v) }).max().unwrap_or(0);
            w.bits(escape, pbits);
            w.bits(width as u64, 5);
            for &v in part {
                if width > 0 {
                    w.signed(v, width);
                }
            }
            continue;
        }
        let fold = |v: i64| if v >= 0 { (v as u64) << 1 } else { ((-v) as u64) * 2 - 1 };
        let cost = |k: u32| part.iter().map(|&v| (fold(v) >> k) + 1 + k as u64).sum::<u64>();
        let k = (0..escape as u32).min_by_key(|&k| cost(k)).unwrap();
        w.bits(k as u64, pbits);
        for &v in part {
            let f = fold(v);
            w.unary(f >> k);
            w.bits(f & ((1 << k) - 1), k);
        }
    }
}

/// Writes one subframe of `samples` (`bits` bits each, the side channel's extra bit included), `wasted` low bits
/// zero in every sample.
pub fn subframe(w: &mut BitWriter, samples: &[i64], bits: u32, wasted: u32, sub: &Sub) {
    w.bit(false);
    let kind = match sub {
        Sub::Constant => 0,
        Sub::Verbatim => 1,
        Sub::Fixed(order, _) => 8 + *order as u64,
        Sub::Lpc(c, ..) => 31 + c.len() as u64,
    };
    w.bits(kind, 6);
    if wasted > 0 {
        w.bit(true);
        w.unary(wasted as u64 - 1);
    } else {
        w.bit(false);
    }
    let s: Vec<i64> = samples.iter().map(|&v| v >> wasted).collect();
    assert!(samples.iter().all(|&v| v & ((1 << wasted) - 1) == 0));
    let bits = bits - wasted;
    match sub {
        Sub::Constant => {
            assert!(s.iter().all(|&v| v == s[0]));
            w.signed(s[0], bits);
        }
        Sub::Verbatim => s.iter().for_each(|&v| w.signed(v, bits)),
        Sub::Fixed(order, r) => {
            let order = *order;
            s[..order].iter().for_each(|&v| w.signed(v, bits));
            let res: Vec<i64> = (order..s.len())
                .map(|i| {
                    let p = match order {
                        0 => 0,
                        1 => s[i - 1],
                        2 => 2 * s[i - 1] - s[i - 2],
                        3 => 3 * s[i - 1] - 3 * s[i - 2] + s[i - 3],
                        _ => 4 * s[i - 1] - 6 * s[i - 2] + 4 * s[i - 3] - s[i - 4],
                    };
                    s[i] - p
                })
                .collect();
            residual(w, &res, order, s.len(), *r);
        }
        Sub::Lpc(coefs, precision, shift, r) => {
            let order = coefs.len();
            s[..order].iter().for_each(|&v| w.signed(v, bits));
            w.bits(*precision as u64 - 1, 4);
            w.signed(*shift as i64, 5);
            coefs.iter().for_each(|&c| w.signed(c, *precision));
            let res: Vec<i64> = (order..s.len())
                .map(|i| {
                    let sum: i64 = (0..order).map(|j| coefs[j] * s[i - 1 - j]).sum();
                    s[i] - (sum >> shift.max(&0))
                })
                .collect();
            residual(w, &res, order, s.len(), *r);
        }
    }
}

/// How a frame's header says its fields.
#[derive(Clone, Copy, Debug)]
pub struct Header {
    pub variable: bool,
    /// Frame number (fixed) or first sample (variable).
    pub number: u64,
    pub block: usize,
    pub rate: u32,
    /// Say the rate as STREAMINFO's (code 0) where possible.
    pub rate_from_info: bool,
    pub bits: u32,
    /// The channel assignment code: 0..=7 independent, 8 left/side, 9 right/side, 10 mid/side.
    pub assignment: u8,
}

/// The coded (UTF-8-like) number.
pub fn coded_number(v: u64) -> Vec<u8> {
    if v < 0x80 {
        return vec![v as u8];
    }
    let mut n = 2;
    while v >= 1u64 << (5 * n + 1) {
        n += 1;
    }
    let mut out = vec![0u8; n];
    let mut x = v;
    for i in (1..n).rev() {
        out[i] = 0x80 | (x & 0x3F) as u8;
        x >>= 6;
    }
    out[0] = (0xFF00u16 >> n) as u8 | x as u8;
    out
}

/// A frame: its header, `channels` subframes (each its samples, wasted bits and coding), the CRCs.
pub fn frame(h: Header, subs: &[(Vec<i64>, u32, Sub)]) -> Vec<u8> {
    frame_raw(h, |w| {
        for (c, (samples, wasted, sub)) in subs.iter().enumerate() {
            assert_eq!(samples.len(), h.block);
            let side = match h.assignment {
                8 | 10 => c == 1,
                9 => c == 0,
                _ => false,
            };
            subframe(w, samples, h.bits + side as u32, *wasted, sub);
        }
    })
}

/// A frame with `h`'s header, the subframes `body` writes, and the CRCs.
pub fn frame_raw(h: Header, body: impl FnOnce(&mut BitWriter)) -> Vec<u8> {
    let mut b = vec![0xFF, 0xF8 | h.variable as u8];
    let (bs_code, bs_extra): (u8, Vec<u8>) = match h.block {
        192 => (1, vec![]),
        576 | 1152 | 2304 | 4608 => (2 + (h.block / 576).trailing_zeros() as u8, vec![]),
        256 | 512 | 1024 | 2048 | 4096 | 8192 | 16384 | 32768 => (8 + (h.block / 256).trailing_zeros() as u8, vec![]),
        n if n <= 256 => (6, vec![(n - 1) as u8]),
        n => (7, ((n - 1) as u16).to_be_bytes().to_vec()),
    };
    let table = [
        (88200, 1),
        (176400, 2),
        (192000, 3),
        (8000, 4),
        (16000, 5),
        (22050, 6),
        (24000, 7),
        (32000, 8),
        (44100, 9),
        (48000, 10),
        (96000, 11),
    ];
    let (sr_code, sr_extra): (u8, Vec<u8>) = if h.rate_from_info {
        (0, vec![])
    } else if let Some(&(_, c)) = table.iter().find(|(r, _)| *r == h.rate) {
        (c, vec![])
    } else if h.rate.is_multiple_of(1000) && h.rate / 1000 <= 255 {
        (12, vec![(h.rate / 1000) as u8])
    } else if h.rate <= 65535 {
        (13, (h.rate as u16).to_be_bytes().to_vec())
    } else if h.rate.is_multiple_of(10) && h.rate / 10 <= 65535 {
        (14, ((h.rate / 10) as u16).to_be_bytes().to_vec())
    } else {
        (0, vec![])
    };
    let bits_code = match h.bits {
        8 => 1,
        12 => 2,
        16 => 4,
        20 => 5,
        24 => 6,
        32 => 7,
        _ => 0,
    };
    b.push(bs_code << 4 | sr_code);
    b.push(h.assignment << 4 | bits_code << 1);
    b.extend(coded_number(h.number));
    b.extend(bs_extra);
    b.extend(sr_extra);
    b.push(crc8(&b));
    let mut w = BitWriter { bytes: b, acc: 0, n: 0 };
    body(&mut w);
    w.align();
    let mut out = w.bytes;
    let crc = crc16(&out);
    out.extend_from_slice(&crc.to_be_bytes());
    out
}

/// The channels a channel assignment codes for left and right (interleaved stereo `l`, `r`).
pub fn decorrelated(assignment: u8, l: &[i64], r: &[i64]) -> (Vec<i64>, Vec<i64>) {
    let side: Vec<i64> = l.iter().zip(r).map(|(a, b)| a - b).collect();
    match assignment {
        8 => (l.to_vec(), side),
        9 => (side, r.to_vec()),
        10 => (l.iter().zip(r).map(|(a, b)| (a + b) >> 1).collect(), side),
        _ => (l.to_vec(), r.to_vec()),
    }
}

/// A native stream: "fLaC", STREAMINFO (the MD5 left unset, frame sizes unknown) and `frames`.
pub fn native(
    frames: &[Vec<u8>],
    min_block: usize,
    max_block: usize,
    rate: u32,
    channels: usize,
    bits: u32,
    total: u64,
) -> Vec<u8> {
    let mut out = b"fLaC".to_vec();
    out.extend_from_slice(&[0x80, 0, 0, 34]);
    out.extend_from_slice(&(min_block as u16).to_be_bytes());
    out.extend_from_slice(&(max_block as u16).to_be_bytes());
    out.extend_from_slice(&[0; 6]);
    let packed = (rate as u64) << 44 | ((channels as u64 - 1) << 41) | ((bits as u64 - 1) << 36) | total;
    out.extend_from_slice(&packed.to_be_bytes());
    out.extend_from_slice(&[0; 16]);
    for f in frames {
        out.extend_from_slice(f);
    }
    out
}
