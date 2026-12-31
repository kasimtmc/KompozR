//! The tests' own small ALAC encoder, for what ffmpeg's doesn't write: 20 and 32 bits, escape elements of every
//! depth, shifted-out bytes, mid-side weights, the first-order predictor and mode 15, fixed adaptive predictors,
//! DSE and FIL elements, partial frames. Written from the format's description (the residual of each predictor,
//! the adaptive Golomb-Rice coder's code), apart from the decoder; its streams are decoded by ffmpeg too.

use kompoz_alac::AlacConfig;

pub struct BitWriter {
    pub bytes: Vec<u8>,
    bits: u32,
    fill: u32,
}

impl BitWriter {
    pub fn new() -> BitWriter {
        BitWriter { bytes: Vec::new(), bits: 0, fill: 0 }
    }

    /// The low `n` (0 to 32) bits of `v`.
    pub fn put(&mut self, n: u32, v: u32) {
        for i in (0..n).rev() {
            self.bits = (self.bits << 1) | ((v >> i) & 1);
            self.fill += 1;
            if self.fill == 8 {
                self.bytes.push(self.bits as u8);
                self.bits = 0;
                self.fill = 0;
            }
        }
    }

    pub fn align(&mut self) {
        while self.fill != 0 {
            self.put(1, 0);
        }
    }
}

/// How a channel is predicted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Prediction {
    /// Order 0: the residuals are the samples.
    Copy,
    /// Order 31: each sample less the one before.
    FirstOrder,
    /// Mode 15: the adaptive predictor of these coefficients and shift, then the first-order pass over its
    /// residuals.
    Mode15(&'static [i16], u32),
    /// The adaptive predictor of these starting coefficients (the newest sample's first) and shift.
    Adaptive(&'static [i16], u32),
}

/// One frame's choices.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub escape: bool,
    /// Bytes shifted out (0 to 2).
    pub shift: u32,
    /// Mid-side's (mixBits, mixRes) of a pair.
    pub mix: (u32, i32),
    pub prediction: Prediction,
    /// The Rice history multiplier's factor (0 to 7).
    pub pb_factor: u32,
    /// Put a DSE and a FIL element before the channels.
    pub extra_elements: bool,
}

pub const PLAIN: Frame = Frame {
    escape: false,
    shift: 0,
    mix: (0, 0),
    prediction: Prediction::Adaptive(&[2, -1], 1),
    pb_factor: 4,
    extra_elements: false,
};

fn sx(v: i64, bits: u32) -> i32 {
    let s = 64 - bits;
    ((v << s) >> s) as i32
}

/// The residuals the adaptive predictor of `coefs` and `shift` turns into `x` (`bits` wide), the coefficients
/// adapting as the decoder's do.
fn adaptive_residuals(x: &[i32], coefs: &[i16], shift: u32, bits: u32) -> Vec<i32> {
    let order = coefs.len();
    if order == 0 {
        return x.to_vec();
    }
    let mut c: Vec<i32> = coefs.iter().map(|&c| i32::from(c)).collect();
    let mut e = vec![0i32; x.len()];
    if x.is_empty() {
        return e;
    }
    e[0] = x[0];
    for j in 1..=order.min(x.len() - 1) {
        e[j] = sx(i64::from(x[j]) - i64::from(x[j - 1]), bits);
    }
    let round = if shift == 0 { 0 } else { 1i32 << (shift - 1) };
    for j in order + 1..x.len() {
        let top = i64::from(x[j - order - 1]);
        // (the sum in 32 bits, as the format's arithmetic is: a large coefficient's product wraps)
        let mut sum = 0i32;
        for k in 0..order {
            sum = sum.wrapping_add(c[k].wrapping_mul(x[j - 1 - k].wrapping_sub(top as i32)));
        }
        let predicted = top + i64::from(sum.wrapping_add(round) >> shift);
        let r = sx(i64::from(x[j]) - predicted, bits);
        e[j] = r;
        // (each coefficient moves by one against the error's sign, the oldest first, until the error is spent)
        let mut left = i64::from(r);
        let sign = left.signum();
        for k in (0..order).rev() {
            if left * sign <= 0 {
                break;
            }
            let d = top - i64::from(x[j - 1 - k]);
            let s = d.signum() * sign;
            c[k] -= s as i32;
            left -= (((d * s) as i32) >> shift) as i64 * (order - k) as i64;
        }
    }
    e
}

/// One channel's residuals for its prediction.
fn residuals(x: &[i32], p: Prediction, bits: u32) -> Vec<i32> {
    let difference = |x: &[i32]| -> Vec<i32> {
        (0..x.len()).map(|j| if j == 0 { x[0] } else { sx(i64::from(x[j]) - i64::from(x[j - 1]), bits) }).collect()
    };
    match p {
        Prediction::Copy => x.to_vec(),
        Prediction::FirstOrder => difference(x),
        Prediction::Mode15(c, s) => difference(&adaptive_residuals(x, c, s, bits)),
        Prediction::Adaptive(c, s) => adaptive_residuals(x, c, s, bits),
    }
}

/// A Golomb code of divisor 2^k - 1 (the decoder's form), escaped past 8 to `width` bits.
fn golomb(w: &mut BitWriter, value: u32, k: u32, width: u32) {
    let m = (1u32 << k) - 1;
    let q = value.checked_div(m).unwrap_or(u32::MAX);
    if q >= 9 {
        w.put(9, 0x1FF);
        w.put(width, value);
        return;
    }
    for _ in 0..q {
        w.put(1, 1);
    }
    w.put(1, 0);
    let r = value - q * m;
    if k > 0 {
        if r == 0 {
            w.put(k - 1, 0);
        } else {
            w.put(k, r + 1);
        }
    }
}

/// The adaptive Golomb-Rice coding of `e` (`width` wide when escaped).
fn rice(w: &mut BitWriter, e: &[i32], config: &AlacConfig, pb_factor: u32, width: u32) {
    let pb = u32::from(config.pb) * pb_factor / 4;
    let kb = u32::from(config.kb);
    let mut mb = u32::from(config.mb);
    let mut zmode = 0u32;
    let mut c = 0;
    while c < e.len() {
        let k = (31 - ((mb >> 9) + 3).leading_zeros()).min(kb);
        let coded = if e[c] >= 0 { (e[c] as u32) << 1 } else { ((!e[c]) as u32) << 1 | 1 };
        let value = coded.wrapping_sub(zmode);
        golomb(w, value, k, width);
        c += 1;
        mb = pb.wrapping_mul(coded).wrapping_add(mb).wrapping_sub(pb.wrapping_mul(mb) >> 9);
        if value > 0xFFFF {
            mb = 0xFFFF;
        }
        zmode = 0;
        if (mb << 2) < 512 && c < e.len() {
            zmode = 1;
            let k = mb.leading_zeros() - 24 + ((mb + 16) >> 6);
            assert!(k <= kb, "a run's parameter past kb");
            let mut run = 0;
            while c + run < e.len() && e[c + run] == 0 && run < 65535 {
                run += 1;
            }
            golomb(w, run as u32, k, 16);
            c += run;
            if run >= 65535 {
                zmode = 0;
            }
            mb = 0;
        }
    }
}

/// One element of one channel (`chans` of one) or a pair, of `n` samples each of the frame's.
fn element(w: &mut BitWriter, config: &AlacConfig, f: &Frame, chans: &[Vec<i32>], partial: bool) {
    let depth = u32::from(config.bit_depth);
    let n = chans[0].len();
    let pair = chans.len() == 2;
    w.put(3, if pair { 1 } else { 0 });
    w.put(4, 0);
    w.put(12, 0);
    let shift = if f.escape { 0 } else { f.shift };
    w.put(4, (u32::from(partial) << 3) | (shift << 1) | u32::from(f.escape));
    if partial {
        w.put(32, n as u32);
    }
    if f.escape {
        for i in 0..n {
            for c in chans {
                w.put(depth, c[i] as u32);
            }
        }
        return;
    }
    let s = shift * 8;
    let wide = depth - s + u32::from(pair);
    let high: Vec<Vec<i32>> = chans.iter().map(|c| c.iter().map(|&v| v >> s).collect()).collect();
    let (mix_bits, mix_res) = if pair { f.mix } else { (0, 0) };
    let coded: Vec<Vec<i32>> = if pair && mix_res != 0 {
        let v: Vec<i32> = (0..n).map(|i| high[0][i] - high[1][i]).collect();
        let u: Vec<i32> = (0..n).map(|i| high[1][i] + ((v[i] * mix_res) >> mix_bits)).collect();
        vec![u, v]
    } else {
        high
    };
    w.put(8, mix_bits);
    w.put(8, mix_res as u32 & 0xFF);
    for _ in 0..chans.len() {
        let (mode, sh, coefs): (u32, u32, &[i16]) = match f.prediction {
            Prediction::Copy => (0, 9, &[]),
            Prediction::FirstOrder => (0, 9, &[0; 31]),
            Prediction::Mode15(c, sh) => (15, sh, c),
            Prediction::Adaptive(c, sh) => (0, sh, c),
        };
        w.put(8, (mode << 4) | sh);
        w.put(8, (f.pb_factor << 5) | coefs.len() as u32);
        for &c in coefs {
            w.put(16, c as u16 as u32);
        }
    }
    if s > 0 {
        for i in 0..n {
            for c in chans {
                w.put(s, c[i] as u32 & ((1 << s) - 1));
            }
        }
    }
    for c in &coded {
        let e = residuals(c, f.prediction, wide);
        rice(w, &e, config, f.pb_factor, wide);
    }
}

/// A frame of `chans` (each channel's samples, in the elements' order: ALAC's, centre first) of `config`.
pub fn frame(config: &AlacConfig, f: &Frame, chans: &[Vec<i32>]) -> Vec<u8> {
    let mut w = BitWriter::new();
    let partial = chans[0].len() != config.frame_length as usize;
    if f.extra_elements {
        // (a DSE of 3 bytes, aligned; a FIL of 20 bytes)
        w.put(3, 4);
        w.put(4, 0);
        w.put(1, 1);
        w.put(8, 3);
        w.align();
        w.put(24, 0xABCDEF);
        w.put(3, 6);
        w.put(4, 15);
        w.put(8, 6);
        for _ in 0..20 {
            w.put(8, 0x5A);
        }
    }
    let mut c = 0;
    while c < chans.len() {
        let take = if chans.len() - c >= 2 && !(chans.len() >= 3 && c == 0) { 2 } else { 1 };
        element(&mut w, config, f, &chans[c..c + take], partial);
        c += take;
    }
    w.put(3, 7);
    w.align();
    w.bytes
}

/// A config of these.
pub fn config(bits: u8, channels: u8, frame_length: u32, rate: u32) -> AlacConfig {
    AlacConfig {
        frame_length,
        compatible_version: 0,
        bit_depth: bits,
        pb: 40,
        mb: 10,
        kb: 14,
        channels,
        max_run: 255,
        max_frame_bytes: 0,
        avg_bit_rate: 0,
        sample_rate: rate,
    }
}

/// `src` (interleaved, 1 or 2 channels) as frames of `config`, each made with `choose(frame index)`.
pub fn encode(config: &AlacConfig, src: &[i32], choose: impl Fn(usize) -> Frame) -> Vec<Vec<u8>> {
    let ch = usize::from(config.channels);
    let len = config.frame_length as usize;
    let frames = src.len() / ch;
    (0..frames.div_ceil(len))
        .map(|i| {
            let range = i * len..((i + 1) * len).min(frames);
            let chans: Vec<Vec<i32>> = (0..ch).map(|c| range.clone().map(|j| src[j * ch + c]).collect()).collect();
            frame(config, &choose(i), &chans)
        })
        .collect()
}
