//! CELT's band shapes (RFC 6716 4.3.4 to 4.3.6): the recursive splitting of bands with their theta angles, time
//! and frequency resolution changes, stereo (mid/side, intensity, dual), spectral folding and anti-collapse, as
//! libopus's `quant_all_bands` decodes them.

use super::rate::{bits2pulses, get_pulses, pulses2bits};
use super::tables::*;
use super::vq::{alg_unquant, renormalise_vector};
use crate::range::{ilog, RangeDecoder, BITRES};

const SPREAD_AGGRESSIVE: usize = 3;

#[inline]
fn frac_mul16(a: i32, b: i32) -> i32 {
    (16384 + (a as i16 as i32) * (b as i16 as i32)) >> 15
}

fn bitexact_cos(x: i32) -> i32 {
    let tmp = (4096 + x * x) >> 13;
    let x2 = tmp;
    let x2 = (32767 - x2) + frac_mul16(x2, -7651 + frac_mul16(x2, 8277 + frac_mul16(-626, x2)));
    1 + x2
}

fn bitexact_log2tan(isin: i32, icos: i32) -> i32 {
    let lc = ilog(icos as u32);
    let ls = ilog(isin as u32);
    let icos = icos << (15 - lc);
    let isin = isin << (15 - ls);
    (ls - lc) * (1 << 11) + frac_mul16(isin, frac_mul16(isin, -2597) + 7932)
        - frac_mul16(icos, frac_mul16(icos, -2597) + 7932)
}

fn haar1(x: &mut [f32], n0: usize, stride: usize) {
    let n0 = n0 >> 1;
    let s = std::f32::consts::FRAC_1_SQRT_2;
    for i in 0..stride {
        for j in 0..n0 {
            let t1 = s * x[stride * 2 * j + i];
            let t2 = s * x[stride * (2 * j + 1) + i];
            x[stride * 2 * j + i] = t1 + t2;
            x[stride * (2 * j + 1) + i] = t1 - t2;
        }
    }
}

fn deinterleave_hadamard(tmp: &mut [f32], x: &mut [f32], n0: usize, stride: usize, hadamard: bool) {
    let n = n0 * stride;
    if hadamard {
        let ordery = &ORDERY_TABLE[stride - 2..];
        for i in 0..stride {
            for j in 0..n0 {
                tmp[ordery[i] * n0 + j] = x[j * stride + i];
            }
        }
    } else {
        for i in 0..stride {
            for j in 0..n0 {
                tmp[i * n0 + j] = x[j * stride + i];
            }
        }
    }
    x[..n].copy_from_slice(&tmp[..n]);
}

fn interleave_hadamard(tmp: &mut [f32], x: &mut [f32], n0: usize, stride: usize, hadamard: bool) {
    let n = n0 * stride;
    if hadamard {
        let ordery = &ORDERY_TABLE[stride - 2..];
        for i in 0..stride {
            for j in 0..n0 {
                tmp[j * stride + i] = x[ordery[i] * n0 + j];
            }
        }
    } else {
        for i in 0..stride {
            for j in 0..n0 {
                tmp[j * stride + i] = x[i * n0 + j];
            }
        }
    }
    x[..n].copy_from_slice(&tmp[..n]);
}

fn compute_qn(n: i32, b: i32, offset: i32, pulse_cap: i32, stereo: bool) -> i32 {
    let mut n2 = 2 * n - 1;
    if stereo && n == 2 {
        n2 -= 1;
    }
    let mut qb = sdiv(b + n2 * offset, n2);
    qb = qb.min(b - pulse_cap - (4 << BITRES));
    qb = qb.min(8 << BITRES);
    if qb < (1 << BITRES >> 1) {
        1
    } else {
        let qn = EXP2_TABLE8[(qb & 0x7) as usize] >> (14 - (qb >> BITRES));
        (qn + 1) >> 1 << 1
    }
}

#[inline]
fn sdiv(a: i32, b: i32) -> i32 {
    if b == 0 {
        0
    } else {
        a / b
    }
}

#[inline]
fn lcg_rand(seed: u32) -> u32 {
    seed.wrapping_mul(1664525).wrapping_add(1013904223)
}

struct Split {
    inv: bool,
    imid: i32,
    iside: i32,
    delta: i32,
    itheta: i32,
    qalloc: i32,
}

/// The state shared by the bands of a frame (`struct band_ctx`).
pub(crate) struct BandCtx<'a, 'b> {
    dec: &'a mut RangeDecoder<'b>,
    i: usize,
    intensity: usize,
    spread: usize,
    tf_change: i32,
    remaining_bits: i32,
    seed: u32,
    disable_inv: bool,
    // Scratch for the reordering and the fold source.
    tmp: [f32; 176],
}

impl BandCtx<'_, '_> {
    fn compute_theta(&mut self, n: i32, b: &mut i32, bb: i32, b0: i32, lm: i32, stereo: bool, fill: &mut u32) -> Split {
        let i = self.i;
        let pulse_cap = LOGN400[i] as i32 + lm * (1 << BITRES);
        let offset = (pulse_cap >> 1) - if stereo && n == 2 { 16 } else { 4 };
        let mut qn = compute_qn(n, *b, offset, pulse_cap, stereo);
        if stereo && i >= self.intensity {
            qn = 1;
        }
        let tell = self.dec.tell_frac() as i32;
        let mut itheta = 0i32;
        let mut inv = false;
        if qn != 1 {
            if stereo && n > 2 {
                let p0 = 3;
                let x0 = qn / 2;
                let ft = (p0 * (x0 + 1) + x0) as u32;
                let fs = self.dec.decode(ft) as i32;
                let x = if fs < (x0 + 1) * p0 { fs / p0 } else { x0 + 1 + (fs - (x0 + 1) * p0) };
                let (fl, fh) = if x <= x0 {
                    (p0 * x, p0 * (x + 1))
                } else {
                    ((x - 1 - x0) + (x0 + 1) * p0, (x - x0) + (x0 + 1) * p0)
                };
                self.dec.update(fl as u32, fh as u32, ft);
                itheta = x;
            } else if b0 > 1 || stereo {
                itheta = self.dec.uint((qn + 1) as u32) as i32;
            } else {
                let ft = ((qn >> 1) + 1) * ((qn >> 1) + 1);
                let fm = self.dec.decode(ft as u32) as i32;
                let (fl, fs);
                if fm < ((qn >> 1) * ((qn >> 1) + 1) >> 1) {
                    itheta = ((isqrt32(8 * fm as u32 + 1) as i32) - 1) >> 1;
                    fs = itheta + 1;
                    fl = itheta * (itheta + 1) >> 1;
                } else {
                    itheta = (2 * (qn + 1) - isqrt32(8 * (ft - fm - 1) as u32 + 1) as i32) >> 1;
                    fs = qn + 1 - itheta;
                    fl = ft - ((qn + 1 - itheta) * (qn + 2 - itheta) >> 1);
                }
                self.dec.update(fl as u32, (fl + fs) as u32, ft as u32);
            }
            itheta = ((itheta as u32 * 16384) / qn as u32) as i32;
        } else if stereo {
            if *b > 2 << BITRES && self.remaining_bits > 2 << BITRES {
                inv = self.dec.bit_logp(2);
            }
            if self.disable_inv {
                inv = false;
            }
            itheta = 0;
        }
        let qalloc = self.dec.tell_frac() as i32 - tell;
        *b -= qalloc;
        let (imid, iside, delta);
        if itheta == 0 {
            imid = 32767;
            iside = 0;
            *fill &= (1 << bb) - 1;
            delta = -16384;
        } else if itheta == 16384 {
            imid = 0;
            iside = 32767;
            *fill &= ((1 << bb) - 1) << bb;
            delta = 16384;
        } else {
            imid = bitexact_cos(itheta);
            iside = bitexact_cos(16384 - itheta);
            delta = frac_mul16((n - 1) << 7, bitexact_log2tan(iside, imid));
        }
        Split { inv, imid, iside, delta, itheta, qalloc }
    }

    fn quant_band_n1(&mut self, x: &mut [f32], y: Option<&mut [f32]>, lowband_out: Option<&mut [f32]>) -> u32 {
        let decode_one = |ctx: &mut Self, v: &mut [f32]| {
            let mut sign = 0;
            if ctx.remaining_bits >= 1 << BITRES {
                sign = ctx.dec.bits(1);
                ctx.remaining_bits -= 1 << BITRES;
            }
            v[0] = if sign != 0 { -1.0 } else { 1.0 };
        };
        decode_one(self, x);
        if let Some(y) = y {
            decode_one(self, y);
        }
        if let Some(lo) = lowband_out {
            lo[0] = x[0];
        }
        1
    }

    /// `quant_partition`: one band (or half of one), recursively split while it has too many bits for one PVQ.
    fn quant_partition(
        &mut self,
        x: &mut [f32],
        mut n: usize,
        b: i32,
        mut bb: usize,
        lowband: Option<&[f32]>,
        mut lm: i32,
        gain: f32,
        mut fill: u32,
    ) -> u32 {
        let i = self.i;
        let b0 = bb;
        let cache = pulse_cache(lm, i);
        let mut cm = 0u32;
        if lm != -1 && b > cache[cache[0] as usize] as i32 + 12 && n > 2 {
            let mut b = b;
            n >>= 1;
            let (xa, ya) = x.split_at_mut(n);
            lm -= 1;
            if bb == 1 {
                fill = (fill & 1) | (fill << 1);
            }
            bb = (bb + 1) >> 1;
            let sctx = self.compute_theta(n as i32, &mut b, bb as i32, b0 as i32, lm, false, &mut fill);
            let mid = (1.0 / 32768.0) * sctx.imid as f32;
            let side = (1.0 / 32768.0) * sctx.iside as f32;
            let mut delta = sctx.delta;
            let itheta = sctx.itheta;
            if b0 > 1 && (itheta & 0x3fff) != 0 {
                if itheta > 8192 {
                    delta -= delta >> (4 - lm);
                } else {
                    delta = (delta + ((n as i32) << BITRES >> (5 - lm))).min(0);
                }
            }
            let mut mbits = b.min((b - delta) / 2).max(0);
            let mut sbits = b - mbits;
            self.remaining_bits -= sctx.qalloc;
            let next_lowband2 = lowband.map(|l| &l[n..]);
            let rebalance = self.remaining_bits;
            if mbits >= sbits {
                cm = self.quant_partition(xa, n, mbits, bb, lowband, lm, gain * mid, fill);
                let rebalance = mbits - (rebalance - self.remaining_bits);
                if rebalance > 3 << BITRES && itheta != 0 {
                    sbits += rebalance - (3 << BITRES);
                }
                cm |= self.quant_partition(ya, n, sbits, bb, next_lowband2, lm, gain * side, fill >> bb) << (b0 >> 1);
            } else {
                cm = self.quant_partition(ya, n, sbits, bb, next_lowband2, lm, gain * side, fill >> bb) << (b0 >> 1);
                let rebalance = sbits - (rebalance - self.remaining_bits);
                if rebalance > 3 << BITRES && itheta != 16384 {
                    mbits += rebalance - (3 << BITRES);
                }
                cm |= self.quant_partition(xa, n, mbits, bb, lowband, lm, gain * mid, fill);
            }
        } else {
            let mut q = bits2pulses(i, lm, b);
            let mut curr_bits = pulses2bits(i, lm, q);
            self.remaining_bits -= curr_bits;
            while self.remaining_bits < 0 && q > 0 {
                self.remaining_bits += curr_bits;
                q -= 1;
                curr_bits = pulses2bits(i, lm, q);
                self.remaining_bits -= curr_bits;
            }
            if q != 0 {
                let k = get_pulses(q) as usize;
                cm = alg_unquant(&mut x[..n], n, k, self.spread, bb, self.dec, gain);
            } else {
                let cm_mask = ((1u64 << bb) - 1) as u32;
                fill &= cm_mask;
                if fill == 0 {
                    x[..n].fill(0.0);
                } else {
                    match lowband {
                        None => {
                            for v in x[..n].iter_mut() {
                                self.seed = lcg_rand(self.seed);
                                *v = ((self.seed as i32) >> 20) as f32;
                            }
                            cm = cm_mask;
                        }
                        Some(lb) => {
                            for j in 0..n {
                                self.seed = lcg_rand(self.seed);
                                let tmp = if self.seed & 0x8000 != 0 { 1.0 / 256.0 } else { -1.0 / 256.0 };
                                x[j] = lb[j] + tmp;
                            }
                            cm = fill;
                        }
                    }
                    renormalise_vector(&mut x[..n], gain);
                }
            }
        }
        cm
    }

    /// `quant_band`: a mono band (or one channel of a dual-stereo or the mid of a stereo band).
    fn quant_band(
        &mut self,
        x: &mut [f32],
        n: usize,
        b: i32,
        mut bb: usize,
        lowband: Option<&[f32]>,
        lm: i32,
        lowband_out: Option<&mut [f32]>,
        gain: f32,
        mut fill: u32,
    ) -> u32 {
        let n0 = n;
        let mut n_b = n;
        let b0_in = bb;
        let long_blocks = b0_in == 1;
        let mut tf_change = self.tf_change;
        n_b /= bb;
        if n == 1 {
            return self.quant_band_n1(x, None, lowband_out);
        }
        let mut recombine = 0;
        if tf_change > 0 {
            recombine = tf_change;
        }
        // The fold source, transformed along with the band (a copy: the caller's buffer stays as it was).
        let mut lb_buf = [0f32; 176];
        let lowband = lowband.map(|l| {
            lb_buf[..n].copy_from_slice(&l[..n]);
        });
        let have_lb = lowband.is_some();
        for k in 0..recombine {
            if have_lb {
                haar1(&mut lb_buf[..n], n >> k, 1 << k);
            }
            fill = BIT_INTERLEAVE_TABLE[(fill & 0xF) as usize] | (BIT_INTERLEAVE_TABLE[(fill >> 4) as usize & 0xF] << 2);
        }
        bb >>= recombine;
        n_b <<= recombine;
        let mut time_divide = 0;
        while (n_b & 1) == 0 && tf_change < 0 {
            if have_lb {
                haar1(&mut lb_buf[..n], n_b, bb);
            }
            fill |= fill << bb;
            bb <<= 1;
            n_b >>= 1;
            time_divide += 1;
            tf_change += 1;
        }
        let b0 = bb;
        let n_b0 = n_b;
        if b0 > 1 && have_lb {
            deinterleave_hadamard(&mut self.tmp, &mut lb_buf[..n], n_b >> recombine, b0 << recombine, long_blocks);
        }
        let lb = if have_lb { Some(&lb_buf[..n]) } else { None };
        let mut cm = self.quant_partition(x, n, b, bb, lb, lm, gain, fill);
        if b0 > 1 {
            interleave_hadamard(&mut self.tmp, &mut x[..n], n_b >> recombine, b0 << recombine, long_blocks);
        }
        let mut n_b = n_b0;
        bb = b0;
        for _ in 0..time_divide {
            bb >>= 1;
            n_b <<= 1;
            cm |= cm >> bb;
            haar1(&mut x[..n], n_b, bb);
        }
        for k in 0..recombine {
            cm = BIT_DEINTERLEAVE_TABLE[(cm & 0xF) as usize];
            haar1(&mut x[..n], n0 >> k, 1 << k);
        }
        bb <<= recombine;
        if let Some(lo) = lowband_out {
            let s = (n0 as f32).sqrt();
            for j in 0..n0 {
                lo[j] = s * x[j];
            }
        }
        cm & ((1u64 << bb) - 1) as u32
    }

    /// `quant_band_stereo`: a mid/side (or intensity) coded stereo band.
    fn quant_band_stereo(
        &mut self,
        x: &mut [f32],
        y: &mut [f32],
        n: usize,
        b: i32,
        bb: usize,
        lowband: Option<&[f32]>,
        lm: i32,
        lowband_out: Option<&mut [f32]>,
        mut fill: u32,
    ) -> u32 {
        if n == 1 {
            return self.quant_band_n1(x, Some(y), lowband_out);
        }
        let orig_fill = fill;
        let mut b = b;
        let sctx = self.compute_theta(n as i32, &mut b, bb as i32, bb as i32, lm, true, &mut fill);
        let mid = (1.0 / 32768.0) * sctx.imid as f32;
        let side = (1.0 / 32768.0) * sctx.iside as f32;
        let itheta = sctx.itheta;
        let mut cm;
        if n == 2 {
            let mut mbits = b;
            let mut sbits = 0;
            if itheta != 0 && itheta != 16384 {
                sbits = 1 << BITRES;
            }
            mbits -= sbits;
            let c = itheta > 8192;
            self.remaining_bits -= sctx.qalloc + sbits;
            let mut sign = 0;
            if sbits != 0 {
                sign = self.dec.bits(1) as i32;
            }
            let sign = (1 - 2 * sign) as f32;
            let (x2, y2) = if c { (&mut *y, &mut *x) } else { (&mut *x, &mut *y) };
            cm = self.quant_band(x2, n, mbits, bb, lowband, lm, lowband_out, 1.0, orig_fill);
            y2[0] = -sign * x2[1];
            y2[1] = sign * x2[0];
            x[0] *= mid;
            x[1] *= mid;
            y[0] *= side;
            y[1] *= side;
            let tmp = x[0];
            x[0] = tmp - y[0];
            y[0] += tmp;
            let tmp = x[1];
            x[1] = tmp - y[1];
            y[1] += tmp;
        } else {
            let mut mbits = b.min((b - sctx.delta) / 2).max(0);
            let mut sbits = b - mbits;
            self.remaining_bits -= sctx.qalloc;
            let rebalance = self.remaining_bits;
            if mbits >= sbits {
                cm = self.quant_band(x, n, mbits, bb, lowband, lm, lowband_out, 1.0, fill);
                let rebalance = mbits - (rebalance - self.remaining_bits);
                if rebalance > 3 << BITRES && itheta != 0 {
                    sbits += rebalance - (3 << BITRES);
                }
                cm |= self.quant_band(y, n, sbits, bb, None, lm, None, side, fill >> bb);
            } else {
                cm = self.quant_band(y, n, sbits, bb, None, lm, None, side, fill >> bb);
                let rebalance = sbits - (rebalance - self.remaining_bits);
                if rebalance > 3 << BITRES && itheta != 16384 {
                    mbits += rebalance - (3 << BITRES);
                }
                cm |= self.quant_band(x, n, mbits, bb, lowband, lm, lowband_out, 1.0, fill);
            }
        }
        if n != 2 {
            stereo_merge(&mut x[..n], &mut y[..n], mid);
        }
        if sctx.inv {
            for v in y[..n].iter_mut() {
                *v = -*v;
            }
        }
        cm
    }
}

fn isqrt32(v: u32) -> u32 {
    let mut g = (v as f64).sqrt() as u32;
    while g as u64 * g as u64 > v as u64 {
        g -= 1;
    }
    while (g as u64 + 1) * (g as u64 + 1) <= v as u64 {
        g += 1;
    }
    g
}

fn stereo_merge(x: &mut [f32], y: &mut [f32], mid: f32) {
    let mut xp = 0f32;
    let mut side = 0f32;
    for j in 0..x.len() {
        xp += y[j] * x[j];
        side += y[j] * y[j];
    }
    xp *= mid;
    let mid2 = mid;
    let el = mid2 * mid2 + side - 2.0 * xp;
    let er = mid2 * mid2 + side + 2.0 * xp;
    if er < 6e-4 || el < 6e-4 {
        y.copy_from_slice(x);
        return;
    }
    let lgain = 1.0 / el.sqrt();
    let rgain = 1.0 / er.sqrt();
    for j in 0..x.len() {
        let l = mid * x[j];
        let r = y[j];
        x[j] = lgain * (l - r);
        y[j] = rgain * (l + r);
    }
}

/// The inputs of `quant_all_bands` the decoder gives it.
pub(crate) struct AllBands<'p> {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) pulses: &'p [i32; NB_EBANDS],
    pub(crate) short_blocks: bool,
    pub(crate) spread: usize,
    pub(crate) dual_stereo: bool,
    pub(crate) intensity: usize,
    pub(crate) tf_res: &'p [i32; NB_EBANDS],
    pub(crate) total_bits: i32,
    pub(crate) balance: i32,
    pub(crate) lm: usize,
    pub(crate) coded_bands: usize,
    pub(crate) disable_inv: bool,
}

/// Scratch for `quant_all_bands` (the folding buffers of both channels).
pub(crate) struct BandsScratch {
    norm: Vec<f32>,
    lowband: Vec<f32>,
}

impl BandsScratch {
    pub(crate) fn new() -> BandsScratch {
        BandsScratch { norm: vec![0.0; 2 * 8 * 100], lowband: vec![0.0; 176] }
    }
}

/// `quant_all_bands` (decoder): every band's normalized shape into `x` (`y` for the second channel).
pub(crate) fn quant_all_bands(
    p: &AllBands,
    x_: &mut [f32],
    mut y_: Option<&mut [f32]>,
    collapse_masks: &mut [u8],
    dec: &mut RangeDecoder,
    seed: &mut u32,
    scratch: &mut BandsScratch,
) {
    let m = 1usize << p.lm;
    let lm = p.lm as i32;
    let b_blocks = if p.short_blocks { m } else { 1 };
    let c = if y_.is_some() { 2 } else { 1 };
    let norm_offset = m * eband(p.start) as usize;
    let nlast = m * eband(NB_EBANDS - 1) as usize - norm_offset;
    let (norm, norm2) = scratch.norm.split_at_mut(nlast);
    let mut lowband_offset = 0usize;
    let mut update_lowband = true;
    let mut dual_stereo = p.dual_stereo;
    let mut balance = p.balance;
    let mut ctx = BandCtx {
        dec,
        i: 0,
        intensity: p.intensity,
        spread: p.spread,
        tf_change: 0,
        remaining_bits: 0,
        seed: *seed,
        disable_inv: p.disable_inv,
        tmp: [0.0; 176],
    };
    for i in p.start..p.end {
        ctx.i = i;
        let last = i == p.end - 1;
        let lo = m * eband(i) as usize;
        let n = m * eband(i + 1) as usize - lo;
        let tell = ctx.dec.tell_frac() as i32;
        if i != p.start {
            balance -= tell;
        }
        let remaining_bits = p.total_bits - tell - 1;
        ctx.remaining_bits = remaining_bits;
        let b = if i + 1 <= p.coded_bands {
            let curr_balance = sdiv(balance, (p.coded_bands - i).min(3) as i32);
            0.max(16383.min((remaining_bits + 1).min(p.pulses[i] + curr_balance)))
        } else {
            0
        };
        if (m * eband(i) as usize >= n + m * eband(p.start) as usize || i == p.start + 1)
            && (update_lowband || lowband_offset == 0)
        {
            lowband_offset = i;
        }
        if i == p.start + 1 {
            let n1 = m * (eband(p.start + 1) - eband(p.start)) as usize;
            let n2 = m * (eband(p.start + 2) - eband(p.start + 1)) as usize;
            if n2 > n1 {
                norm.copy_within(2 * n1 - n2..n1, n1);
                if dual_stereo {
                    norm2.copy_within(2 * n1 - n2..n1, n1);
                }
            }
        }
        ctx.tf_change = p.tf_res[i];
        let mut effective_lowband: Option<usize> = None;
        let (mut x_cm, mut y_cm);
        if lowband_offset != 0 && (p.spread != SPREAD_AGGRESSIVE || b_blocks > 1 || ctx.tf_change < 0) {
            let eff = (m as isize * eband(lowband_offset) as isize - norm_offset as isize - n as isize).max(0) as usize;
            effective_lowband = Some(eff);
            let mut fold_start = lowband_offset;
            loop {
                fold_start -= 1;
                if m * eband(fold_start) as usize <= eff + norm_offset || fold_start == 0 {
                    break;
                }
            }
            let mut fold_end = lowband_offset - 1;
            loop {
                fold_end += 1;
                if !(fold_end < i && (m * eband(fold_end) as usize) < eff + norm_offset + n) {
                    break;
                }
            }
            x_cm = 0;
            y_cm = 0;
            let mut fold_i = fold_start;
            loop {
                x_cm |= collapse_masks[fold_i * c] as u32;
                y_cm |= collapse_masks[fold_i * c + c - 1] as u32;
                fold_i += 1;
                if fold_i >= fold_end {
                    break;
                }
            }
        } else {
            x_cm = ((1u64 << b_blocks) - 1) as u32;
            y_cm = x_cm;
        }
        if dual_stereo && i == p.intensity {
            dual_stereo = false;
            for j in 0..lo - norm_offset {
                norm[j] = 0.5 * (norm[j] + norm2[j]);
            }
        }
        let out_off = lo - norm_offset;
        let x = &mut x_[lo..lo + n];
        if dual_stereo {
            let y = &mut y_.as_deref_mut().unwrap()[lo..lo + n];
            let lb = effective_lowband.map(|e| {
                scratch.lowband[..n].copy_from_slice(&norm[e..e + n]);
                &scratch.lowband[..n]
            });
            let lo_out = if last { None } else { Some(&mut norm[out_off..out_off + n]) };
            x_cm = ctx.quant_band(x, n, b / 2, b_blocks, lb, lm, lo_out, 1.0, x_cm);
            let lb2 = effective_lowband.map(|e| {
                scratch.lowband[..n].copy_from_slice(&norm2[e..e + n]);
                &scratch.lowband[..n]
            });
            let lo_out2 = if last { None } else { Some(&mut norm2[out_off..out_off + n]) };
            y_cm = ctx.quant_band(y, n, b / 2, b_blocks, lb2, lm, lo_out2, 1.0, y_cm);
        } else {
            let lb = effective_lowband.map(|e| {
                scratch.lowband[..n].copy_from_slice(&norm[e..e + n]);
                &scratch.lowband[..n]
            });
            let lo_out = if last { None } else { Some(&mut norm[out_off..out_off + n]) };
            if let Some(yy) = y_.as_deref_mut() {
                let y = &mut yy[lo..lo + n];
                x_cm = ctx.quant_band_stereo(x, y, n, b, b_blocks, lb, lm, lo_out, x_cm | y_cm);
            } else {
                x_cm = ctx.quant_band(x, n, b, b_blocks, lb, lm, lo_out, 1.0, x_cm | y_cm);
            }
            y_cm = x_cm;
        }
        collapse_masks[i * c] = x_cm as u8;
        collapse_masks[i * c + c - 1] = y_cm as u8;
        balance += p.pulses[i] + tell;
        update_lowband = b > (n as i32) << BITRES;
    }
    *seed = ctx.seed;
}

/// `anti_collapse`: noise in the short blocks a transient frame left empty.
pub(crate) fn anti_collapse(
    x_: &mut [f32],
    collapse_masks: &[u8],
    lm: usize,
    c_count: usize,
    size: usize,
    start: usize,
    end: usize,
    log_e: &[f32],
    prev1: &[f32],
    prev2: &[f32],
    pulses: &[i32; NB_EBANDS],
    mut seed: u32,
) {
    for i in start..end {
        let n0 = (eband(i + 1) - eband(i)) as usize;
        let depth = (((1 + pulses[i]) as u32 / n0 as u32) >> lm) as i32;
        let thresh = 0.5 * (-0.125 * depth as f32).exp2();
        let sqrt_1 = 1.0 / ((n0 << lm) as f32).sqrt();
        for c in 0..c_count {
            let mut p1 = prev1[c * NB_EBANDS + i];
            let mut p2 = prev2[c * NB_EBANDS + i];
            if c_count == 1 {
                p1 = p1.max(prev1[NB_EBANDS + i]);
                p2 = p2.max(prev2[NB_EBANDS + i]);
            }
            let ediff = (log_e[c * NB_EBANDS + i] - p1.min(p2)).max(0.0);
            let mut r = 2.0 * (-ediff).exp2();
            if lm == 3 {
                r *= std::f32::consts::SQRT_2;
            }
            r = thresh.min(r);
            r *= sqrt_1;
            let xb = &mut x_[c * size + ((eband(i) as usize) << lm)..];
            let mut renormalize = false;
            for k in 0..1usize << lm {
                if collapse_masks[i * c_count + c] & (1 << k) == 0 {
                    for j in 0..n0 {
                        seed = lcg_rand(seed);
                        xb[(j << lm) + k] = if seed & 0x8000 != 0 { r } else { -r };
                    }
                    renormalize = true;
                }
            }
            if renormalize {
                renormalise_vector(&mut xb[..n0 << lm], 1.0);
            }
        }
    }
}
