//! CELT's pitch post-filter (RFC 6716 4.3.7.1) and the analysis its packet-loss concealment uses (libopus's
//! pitch search, LPC and filters).

use super::tables::COMB_GAINS;

const COMBFILTER_MINPERIOD: usize = 15;

/// `comb_filter` in place on `buf[off..off + n]` (reading history before `off`): the gain and period cross-fade
/// from (`t0`, `g0`, `tapset0`) to (`t1`, `g1`, `tapset1`) over the window's overlap.
pub(crate) fn comb_filter_inplace(
    buf: &mut [f32],
    off: usize,
    t0: usize,
    t1: usize,
    n: usize,
    g0: f32,
    g1: f32,
    tapset0: usize,
    tapset1: usize,
    window: &[f32],
    overlap: usize,
) {
    if g0 == 0.0 && g1 == 0.0 {
        return;
    }
    let t0 = t0.max(COMBFILTER_MINPERIOD);
    let t1 = t1.max(COMBFILTER_MINPERIOD);
    if off < t0.max(t1) + 2 {
        return;
    }
    let g00 = g0 * COMB_GAINS[tapset0][0];
    let g01 = g0 * COMB_GAINS[tapset0][1];
    let g02 = g0 * COMB_GAINS[tapset0][2];
    let g10 = g1 * COMB_GAINS[tapset1][0];
    let g11 = g1 * COMB_GAINS[tapset1][1];
    let g12 = g1 * COMB_GAINS[tapset1][2];
    let mut x1 = buf[off + 1 - t1];
    let mut x2 = buf[off - t1];
    let mut x3 = buf[off - t1 - 1];
    let mut x4 = buf[off - t1 - 2];
    let overlap = if g0 == g1 && t0 == t1 && tapset0 == tapset1 { 0 } else { overlap.min(n) };
    let mut i = 0;
    while i < overlap {
        let p = off + i;
        let x0 = buf[p + 2 - t1];
        let f = window[i] * window[i];
        let y = buf[p]
            + ((1.0 - f) * g00) * buf[p - t0]
            + ((1.0 - f) * g01) * (buf[p + 1 - t0] + buf[p - t0 - 1])
            + ((1.0 - f) * g02) * (buf[p + 2 - t0] + buf[p - t0 - 2])
            + (f * g10) * x2
            + (f * g11) * (x1 + x3)
            + (f * g12) * (x0 + x4);
        buf[p] = y;
        x4 = x3;
        x3 = x2;
        x2 = x1;
        x1 = x0;
        i += 1;
    }
    if g1 == 0.0 {
        return;
    }
    while i < n {
        let p = off + i;
        let x0 = buf[p + 2 - t1];
        buf[p] = buf[p] + g10 * x2 + g11 * (x1 + x3) + g12 * (x0 + x4);
        x4 = x3;
        x3 = x2;
        x2 = x1;
        x1 = x0;
        i += 1;
    }
}

/// `comb_filter` from `x` (with history before `xoff`) into `y` (not in place), as the concealment's pre-filter.
pub(crate) fn comb_filter_to(
    y: &mut [f32],
    x: &[f32],
    xoff: usize,
    t: usize,
    n: usize,
    g: f32,
    tapset: usize,
) {
    let t = t.max(COMBFILTER_MINPERIOD);
    if g == 0.0 || xoff < t + 2 {
        y[..n].copy_from_slice(&x[xoff..xoff + n]);
        return;
    }
    let g0 = g * COMB_GAINS[tapset][0];
    let g1 = g * COMB_GAINS[tapset][1];
    let g2 = g * COMB_GAINS[tapset][2];
    for i in 0..n {
        let p = xoff + i;
        y[i] = x[p] + g0 * x[p - t] + g1 * (x[p + 1 - t] + x[p - t - 1]) + g2 * (x[p + 2 - t] + x[p - t - 2]);
    }
}

fn inner_prod(x: &[f32], y: &[f32]) -> f32 {
    x.iter().zip(y).map(|(a, b)| a * b).sum()
}

/// `_celt_autocorr` with an optional window on both ends.
pub(crate) fn autocorr(x: &[f32], ac: &mut [f32], window: Option<&[f32]>, overlap: usize, lag: usize) {
    let n = x.len();
    let mut xx = x.to_vec();
    if let Some(w) = window {
        for i in 0..overlap {
            xx[i] = x[i] * w[i];
            xx[n - i - 1] = x[n - i - 1] * w[i];
        }
    }
    for k in 0..=lag {
        ac[k] = inner_prod(&xx[..n - k], &xx[k..]);
    }
}

/// `_celt_lpc`: Levinson-Durbin.
pub(crate) fn celt_lpc(lpc: &mut [f32], ac: &[f32]) {
    let p = lpc.len();
    lpc.fill(0.0);
    let mut error = ac[0];
    if ac[0] > 1e-10 {
        for i in 0..p {
            let mut rr = 0f32;
            for j in 0..i {
                rr += lpc[j] * ac[i - j];
            }
            rr += ac[i + 1];
            let r = -rr / error;
            lpc[i] = r;
            for j in 0..(i + 1) >> 1 {
                let t1 = lpc[j];
                let t2 = lpc[i - 1 - j];
                lpc[j] = t1 + r * t2;
                lpc[i - 1 - j] = t2 + r * t1;
            }
            error -= r * r * error;
            if error <= 0.001 * ac[0] {
                break;
            }
        }
    }
}

fn find_best_pitch(xcorr: &[f32], y: &[f32], len: usize, max_pitch: usize, best: &mut [usize; 2]) {
    let mut syy = 1f32;
    let mut best_num = [-1f32; 2];
    let mut best_den = [0f32; 2];
    *best = [0, 1];
    for v in &y[..len] {
        syy += v * v;
    }
    for i in 0..max_pitch {
        if xcorr[i] > 0.0 {
            let x16 = xcorr[i] * 1e-12;
            let num = x16 * x16;
            if num * best_den[1] > best_num[1] * syy {
                if num * best_den[0] > best_num[0] * syy {
                    best_num[1] = best_num[0];
                    best_den[1] = best_den[0];
                    best[1] = best[0];
                    best_num[0] = num;
                    best_den[0] = syy;
                    best[0] = i;
                } else {
                    best_num[1] = num;
                    best_den[1] = syy;
                    best[1] = i;
                }
            }
        }
        syy += y[i + len] * y[i + len] - y[i] * y[i];
        syy = syy.max(1.0);
    }
}

/// `pitch_downsample` of one or two channels into `x_lp` (half the length).
pub(crate) fn pitch_downsample(x: &[&[f32]], x_lp: &mut [f32]) {
    let half = x_lp.len();
    for (c, ch) in x.iter().enumerate() {
        for i in 1..half {
            let v = 0.5 * (0.5 * (ch[2 * i - 1] + ch[2 * i + 1]) + ch[2 * i]);
            if c == 0 {
                x_lp[i] = v;
            } else {
                x_lp[i] += v;
            }
        }
        let v = 0.5 * (0.5 * ch[1] + ch[0]);
        if c == 0 {
            x_lp[0] = v;
        } else {
            x_lp[0] += v;
        }
    }
    let mut ac = [0f32; 5];
    autocorr(x_lp, &mut ac, None, 0, 4);
    ac[0] *= 1.0001;
    for i in 1..=4 {
        let f = 0.008 * i as f32;
        ac[i] -= ac[i] * f * f;
    }
    let mut lpc = [0f32; 4];
    celt_lpc(&mut lpc, &ac);
    let mut tmp = 1f32;
    for l in lpc.iter_mut() {
        tmp *= 0.9;
        *l *= tmp;
    }
    let c1 = 0.8f32;
    let lpc2 = [lpc[0] + 0.8, lpc[1] + c1 * lpc[0], lpc[2] + c1 * lpc[1], lpc[3] + c1 * lpc[2], c1 * lpc[3]];
    let mut mem = [0f32; 5];
    for v in x_lp.iter_mut() {
        let s = *v + lpc2[0] * mem[0] + lpc2[1] * mem[1] + lpc2[2] * mem[2] + lpc2[3] * mem[3] + lpc2[4] * mem[4];
        mem = [*v, mem[0], mem[1], mem[2], mem[3]];
        *v = s;
    }
}

/// `pitch_search`: the lag (in `x_lp`'s samples) best matching `x_lp` in `y`.
pub(crate) fn pitch_search(x_lp: &[f32], y: &[f32], len: usize, max_pitch: usize) -> usize {
    let lag = len + max_pitch;
    let x4: Vec<f32> = (0..len >> 2).map(|j| x_lp[2 * j]).collect();
    let y4: Vec<f32> = (0..lag >> 2).map(|j| y[2 * j]).collect();
    let mut xcorr = vec![0f32; max_pitch >> 1];
    for i in 0..max_pitch >> 2 {
        xcorr[i] = inner_prod(&x4, &y4[i..i + (len >> 2)]);
    }
    let mut best = [0usize; 2];
    find_best_pitch(&xcorr, &y4, len >> 2, max_pitch >> 2, &mut best);
    for i in 0..max_pitch >> 1 {
        xcorr[i] = 0.0;
        if (i as isize - 2 * best[0] as isize).abs() > 2 && (i as isize - 2 * best[1] as isize).abs() > 2 {
            continue;
        }
        let sum = inner_prod(&x_lp[..len >> 1], &y[i..i + (len >> 1)]);
        xcorr[i] = sum.max(-1.0);
    }
    find_best_pitch(&xcorr, y, len >> 1, max_pitch >> 1, &mut best);
    let mut offset = 0isize;
    if best[0] > 0 && best[0] < (max_pitch >> 1) - 1 {
        let a = xcorr[best[0] - 1];
        let b = xcorr[best[0]];
        let c = xcorr[best[0] + 1];
        if (c - a) > 0.7 * (b - a) {
            offset = 1;
        } else if (a - c) > 0.7 * (b - c) {
            offset = -1;
        }
    }
    (2 * best[0] as isize - offset).max(0) as usize
}
