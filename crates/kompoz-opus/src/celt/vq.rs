//! CELT's pyramid vector quantizer (RFC 6716 4.3.4): codeword decoding (CWRS), normalization and the spreading
//! rotation.

use super::tables::pvq_u;
use crate::range::RangeDecoder;

/// `cwrsi`: the pulse vector of codeword `i` (n dimensions, k pulses); returns its squared norm.
fn cwrsi(mut n: usize, mut k: usize, mut i: u32, y: &mut [i32]) -> f32 {
    let u = pvq_u();
    let mut yy = 0f32;
    let mut yi = 0;
    while n > 2 {
        let val;
        if k >= n {
            // Lots of pulses.
            let mut p = u.u(n, k + 1);
            let s: i32 = if i >= p { -1 } else { 0 };
            i = i.wrapping_sub(p & s as u32);
            let k0 = k;
            let q = u.u(n, n);
            if q > i {
                k = n;
                loop {
                    k -= 1;
                    p = u.u(k, n);
                    if p <= i || k == 0 {
                        break;
                    }
                }
            } else {
                p = u.u(n, k);
                while p > i && k > 0 {
                    k -= 1;
                    p = u.u(n, k);
                }
            }
            i = i.wrapping_sub(p);
            val = ((k0 as i32 - k as i32) + s) ^ s;
        } else {
            // Lots of dimensions.
            let mut p = u.u(k, n);
            let q = u.u(k + 1, n);
            if p <= i && i < q {
                i -= p;
                val = 0;
            } else {
                let s: i32 = if i >= q { -1 } else { 0 };
                i = i.wrapping_sub(q & s as u32);
                let k0 = k;
                loop {
                    if k == 0 {
                        p = 0;
                        break;
                    }
                    k -= 1;
                    p = u.u(k, n);
                    if p <= i {
                        break;
                    }
                }
                i = i.wrapping_sub(p);
                val = ((k0 as i32 - k as i32) + s) ^ s;
            }
        }
        y[yi] = val;
        yi += 1;
        yy += (val * val) as f32;
        n -= 1;
    }
    // n == 2
    let p = 2 * k as u32 + 1;
    let s: i32 = if i >= p { -1 } else { 0 };
    i = i.wrapping_sub(p & s as u32);
    let k0 = k as i32;
    let kk = ((i as u64 + 1) >> 1) as i32;
    if kk != 0 {
        i = i.wrapping_sub(2 * kk as u32 - 1);
    }
    let val = ((k0 - kk) + s) ^ s;
    y[yi] = val;
    yy += (val * val) as f32;
    // n == 1
    let s = -(i as i32);
    let val = (kk + s) ^ s;
    y[yi + 1] = val;
    yy += (val * val) as f32;
    yy
}

/// The number of codewords V(n, k).
pub(crate) fn pvq_v(n: usize, k: usize) -> u64 {
    let u = pvq_u();
    u.u(n, k) as u64 + u.u(n, k + 1) as u64
}

/// `decode_pulses`.
pub(crate) fn decode_pulses(y: &mut [i32], n: usize, k: usize, dec: &mut RangeDecoder) -> f32 {
    let v = pvq_v(n, k);
    if v <= 1 || v > u32::MAX as u64 {
        // Not a codebook a valid stream uses.
        dec.error = true;
        y[..n].fill(0);
        y[0] = k as i32;
        return (k * k) as f32;
    }
    let i = dec.uint(v as u32);
    cwrsi(n, k, i, y)
}

fn exp_rotation1(x: &mut [f32], len: usize, stride: usize, c: f32, s: f32) {
    let ms = -s;
    if len <= stride {
        return;
    }
    for i in 0..len - stride {
        let x1 = x[i];
        let x2 = x[i + stride];
        x[i + stride] = c * x2 + s * x1;
        x[i] = c * x1 + ms * x2;
    }
    if len >= 2 * stride + 1 {
        for i in (0..=len - 2 * stride - 1).rev() {
            let x1 = x[i];
            let x2 = x[i + stride];
            x[i + stride] = c * x2 + s * x1;
            x[i] = c * x1 + ms * x2;
        }
    }
}

/// `exp_rotation` (the decoder's direction): undoes the encoder's spreading.
pub(crate) fn exp_rotation(x: &mut [f32], len: usize, dir: i32, stride: usize, k: usize, spread: usize) {
    const SPREAD_FACTOR: [usize; 3] = [15, 10, 5];
    if 2 * k >= len || spread == 0 {
        return;
    }
    let factor = SPREAD_FACTOR[spread - 1];
    let gain = len as f32 / (len + factor * k) as f32;
    let theta = 0.5 * (gain * gain);
    let c = (0.5 * std::f32::consts::PI * theta).cos();
    let s = (0.5 * std::f32::consts::PI * (1.0 - theta)).cos();
    let mut stride2 = 0;
    if len >= 8 * stride {
        stride2 = 1;
        while (stride2 * stride2 + stride2) * stride + (stride >> 2) < len {
            stride2 += 1;
        }
    }
    let l = len / stride;
    for i in 0..stride {
        let xs = &mut x[i * l..(i + 1) * l];
        if dir < 0 {
            if stride2 != 0 {
                exp_rotation1(xs, l, stride2, s, c);
            }
            exp_rotation1(xs, l, 1, c, s);
        } else {
            exp_rotation1(xs, l, 1, c, -s);
            if stride2 != 0 {
                exp_rotation1(xs, l, stride2, s, -c);
            }
        }
    }
}

fn extract_collapse_mask(iy: &[i32], n: usize, b: usize) -> u32 {
    if b <= 1 {
        return 1;
    }
    let n0 = n / b;
    let mut mask = 0u32;
    for i in 0..b {
        let mut tmp = 0;
        for j in 0..n0 {
            tmp |= iy[i * n0 + j];
        }
        mask |= ((tmp != 0) as u32) << i;
    }
    mask
}

/// `alg_unquant`: a band's normalized shape from its codeword; returns the collapse mask.
pub(crate) fn alg_unquant(
    x: &mut [f32],
    n: usize,
    k: usize,
    spread: usize,
    b: usize,
    dec: &mut RangeDecoder,
    gain: f32,
) -> u32 {
    let mut iy = [0i32; 176];
    let ryy = decode_pulses(&mut iy, n, k, dec);
    let g = (1.0 / ryy.sqrt()) * gain;
    for i in 0..n {
        x[i] = g * iy[i] as f32;
    }
    exp_rotation(x, n, -1, b, k, spread);
    extract_collapse_mask(&iy, n, b)
}

/// `renormalise_vector`.
pub(crate) fn renormalise_vector(x: &mut [f32], gain: f32) {
    let e: f32 = 1e-15 + x.iter().map(|v| v * v).sum::<f32>();
    let g = (1.0 / e.sqrt()) * gain;
    for v in x.iter_mut() {
        *v *= g;
    }
}
