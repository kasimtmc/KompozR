//! CELT's inverse MDCT (RFC 6716 4.3.7): a pre-rotation, a complex FFT of N/4 points (mixed radix 5, 3, 4, 2 as
//! libopus factors it, sharing one twiddle table), a post-rotation and the windowed TDAC mirroring.

use super::tables_gen::{FFT_BITREV60, FFT_BITREV120, FFT_BITREV240, FFT_BITREV480, FFT_TWIDDLES480, MDCT_TWIDDLES960};
use crate::simd::multiversion;

#[derive(Clone, Copy, Default)]
pub(crate) struct Cpx {
    r: f32,
    i: f32,
}

#[inline(always)]
fn cmul(a: Cpx, b: Cpx) -> Cpx {
    Cpx { r: a.r * b.r - a.i * b.i, i: a.r * b.i + a.i * b.r }
}
#[inline(always)]
fn cadd(a: Cpx, b: Cpx) -> Cpx {
    Cpx { r: a.r + b.r, i: a.i + b.i }
}
#[inline(always)]
fn csub(a: Cpx, b: Cpx) -> Cpx {
    Cpx { r: a.r - b.r, i: a.i - b.i }
}

/// One FFT size of the four the IMDCT uses (480, 240, 120, 60 points).
struct FftState {
    nfft: usize,
    /// Radix and remaining length of each stage.
    factors: &'static [(usize, usize)],
    bitrev: &'static [i16],
    /// Stride into the 480-point twiddles.
    shift: usize,
}

static FFTS: [FftState; 4] = [
    FftState { nfft: 480, factors: &[(5, 96), (3, 32), (4, 8), (2, 4), (4, 1)], bitrev: &FFT_BITREV480, shift: 0 },
    FftState { nfft: 240, factors: &[(5, 48), (3, 16), (4, 4), (4, 1)], bitrev: &FFT_BITREV240, shift: 1 },
    FftState { nfft: 120, factors: &[(5, 24), (3, 8), (2, 4), (4, 1)], bitrev: &FFT_BITREV120, shift: 2 },
    FftState { nfft: 60, factors: &[(5, 12), (3, 4), (4, 1)], bitrev: &FFT_BITREV60, shift: 3 },
];

#[inline(always)]
fn tw(i: usize) -> Cpx {
    let t = FFT_TWIDDLES480[i];
    Cpx { r: t[0], i: t[1] }
}

fn bfly2(f: &mut [Cpx], m: usize, n: usize) {
    debug_assert_eq!(m, 4);
    let twv = std::f32::consts::FRAC_1_SQRT_2;
    for blk in f.as_chunks_mut::<8>().0.iter_mut().take(n) {
        let (a, b) = blk.split_at_mut(4);
        let t = b[0];
        b[0] = csub(a[0], t);
        a[0] = cadd(a[0], t);
        let t = Cpx { r: (b[1].r + b[1].i) * twv, i: (b[1].i - b[1].r) * twv };
        b[1] = csub(a[1], t);
        a[1] = cadd(a[1], t);
        let t = Cpx { r: b[2].i, i: -b[2].r };
        b[2] = csub(a[2], t);
        a[2] = cadd(a[2], t);
        let t = Cpx { r: (b[3].i - b[3].r) * twv, i: -(b[3].i + b[3].r) * twv };
        b[3] = csub(a[3], t);
        a[3] = cadd(a[3], t);
    }
}

fn bfly4(f: &mut [Cpx], fstride: usize, m: usize, n: usize, mm: usize) {
    if m == 1 {
        for q in f.as_chunks_mut::<4>().0.iter_mut().take(n) {
            let s0 = csub(q[0], q[2]);
            q[0] = cadd(q[0], q[2]);
            let s1 = cadd(q[1], q[3]);
            q[2] = csub(q[0], s1);
            q[0] = cadd(q[0], s1);
            let s1 = csub(q[1], q[3]);
            q[1] = Cpx { r: s0.r + s1.i, i: s0.i - s1.r };
            q[3] = Cpx { r: s0.r - s1.i, i: s0.i + s1.r };
        }
    } else {
        for i in 0..n {
            let base = i * mm;
            for j in 0..m {
                let k = base + j;
                let s0 = cmul(f[k + m], tw(j * fstride));
                let s1 = cmul(f[k + 2 * m], tw(2 * j * fstride));
                let s2 = cmul(f[k + 3 * m], tw(3 * j * fstride));
                let s5 = csub(f[k], s1);
                f[k] = cadd(f[k], s1);
                let s3 = cadd(s0, s2);
                let s4 = csub(s0, s2);
                f[k + 2 * m] = csub(f[k], s3);
                f[k] = cadd(f[k], s3);
                f[k + m] = Cpx { r: s5.r + s4.i, i: s5.i - s4.r };
                f[k + 3 * m] = Cpx { r: s5.r - s4.i, i: s5.i + s4.r };
            }
        }
    }
}

fn bfly3(f: &mut [Cpx], fstride: usize, m: usize, n: usize, mm: usize) {
    let epi3 = tw(fstride * m);
    for i in 0..n {
        let base = i * mm;
        for j in 0..m {
            let k = base + j;
            let s1 = cmul(f[k + m], tw(j * fstride));
            let s2 = cmul(f[k + 2 * m], tw(2 * j * fstride));
            let s3 = cadd(s1, s2);
            let mut s0 = csub(s1, s2);
            let fm = Cpx { r: f[k].r - s3.r * 0.5, i: f[k].i - s3.i * 0.5 };
            s0 = Cpx { r: s0.r * epi3.i, i: s0.i * epi3.i };
            f[k] = cadd(f[k], s3);
            f[k + 2 * m] = Cpx { r: fm.r + s0.i, i: fm.i - s0.r };
            f[k + m] = Cpx { r: fm.r - s0.i, i: fm.i + s0.r };
        }
    }
}

fn bfly5(f: &mut [Cpx], fstride: usize, m: usize, n: usize, mm: usize) {
    let ya = tw(fstride * m);
    let yb = tw(fstride * 2 * m);
    for i in 0..n {
        let base = i * mm;
        for u in 0..m {
            let k = base + u;
            let s0 = f[k];
            let s1 = cmul(f[k + m], tw(u * fstride));
            let s2 = cmul(f[k + 2 * m], tw(2 * u * fstride));
            let s3 = cmul(f[k + 3 * m], tw(3 * u * fstride));
            let s4 = cmul(f[k + 4 * m], tw(4 * u * fstride));
            let s7 = cadd(s1, s4);
            let s10 = csub(s1, s4);
            let s8 = cadd(s2, s3);
            let s9 = csub(s2, s3);
            f[k] = Cpx { r: f[k].r + (s7.r + s8.r), i: f[k].i + (s7.i + s8.i) };
            let s5 = Cpx { r: s0.r + (s7.r * ya.r + s8.r * yb.r), i: s0.i + (s7.i * ya.r + s8.i * yb.r) };
            let s6 = Cpx { r: s10.i * ya.i + s9.i * yb.i, i: -(s10.r * ya.i + s9.r * yb.i) };
            f[k + m] = csub(s5, s6);
            f[k + 4 * m] = cadd(s5, s6);
            let s11 = Cpx { r: s0.r + (s7.r * yb.r + s8.r * ya.r), i: s0.i + (s7.i * yb.r + s8.i * ya.r) };
            let s12 = Cpx { r: s9.i * ya.i - s10.i * yb.i, i: s10.r * yb.i - s9.r * ya.i };
            f[k + 2 * m] = cadd(s11, s12);
            f[k + 3 * m] = csub(s11, s12);
        }
    }
}

/// `opus_fft_impl`: an unscaled forward FFT in place (input in bit-reversed order).
fn fft_impl(st: &FftState, f: &mut [Cpx]) {
    let shift = st.shift;
    let nst = st.factors.len();
    let mut fstride = [1usize; 8];
    for l in 0..nst {
        fstride[l + 1] = fstride[l] * st.factors[l].0;
    }
    let mut m = st.factors[nst - 1].1;
    for i in (0..nst).rev() {
        let m2 = if i != 0 { st.factors[i - 1].1 } else { 1 };
        match st.factors[i].0 {
            2 => bfly2(f, m, fstride[i]),
            4 => bfly4(f, fstride[i] << shift, m, fstride[i], m2),
            3 => bfly3(f, fstride[i] << shift, m, fstride[i], m2),
            _ => bfly5(f, fstride[i] << shift, m, fstride[i], m2),
        }
        m = m2;
    }
}

/// The scratch an IMDCT needs (N/4 complex values for the largest N).
pub(crate) struct MdctScratch {
    buf: Vec<Cpx>,
}

impl MdctScratch {
    pub(crate) fn new() -> MdctScratch {
        MdctScratch { buf: vec![Cpx::default(); 480] }
    }
}

/// `clt_mdct_backward`: the IMDCT of `input` (read with `stride`, N/2 coefficients where N = 1920 >> shift),
/// windowed and written to `out[0..N/2 + overlap]` with the first `overlap` samples added by TDAC as libopus does
/// (the caller keeps the previous frame's tail there).
pub(crate) fn imdct(
    scratch: &mut MdctScratch,
    input: &[f32],
    out: &mut [f32],
    window: &[f32],
    overlap: usize,
    shift: usize,
    stride: usize,
) {
    let mut n = 1920usize;
    let mut trig_off = 0;
    for _ in 0..shift {
        n >>= 1;
        trig_off += n;
    }
    let n2 = n >> 1;
    let n4 = n >> 2;
    let trig = &MDCT_TWIDDLES960[trig_off..];
    let st = &FFTS[shift];
    debug_assert_eq!(st.nfft, n4);
    let y = &mut scratch.buf[..n4];
    // Pre-rotation into bit-reversed order.
    pre_rotate(y, input, trig, st.bitrev, n2, n4, stride);
    fft_impl(st, y);
    // Post-rotation, de-shuffling from both ends.
    let half = overlap >> 1;
    let yo = &mut out[half..half + n2];
    post_rotate(yo, y, trig, n2, n4);
    // TDAC mirroring with the window.
    for i in 0..overlap / 2 {
        let x1 = out[overlap - 1 - i];
        let x2 = out[i];
        let wp1 = window[i];
        let wp2 = window[overlap - 1 - i];
        out[i] = wp2 * x2 - wp1 * x1;
        out[overlap - 1 - i] = wp1 * x2 + wp2 * x1;
    }
}

#[inline(always)]
fn pre_rotate_imp(y: &mut [Cpx], input: &[f32], trig: &[f32], bitrev: &[i16], n2: usize, n4: usize, stride: usize) {
    for i in 0..n4 {
        let rev = bitrev[i] as usize;
        let x1 = input[2 * i * stride];
        let x2 = input[stride * (n2 - 1) - 2 * i * stride];
        let yr = x2 * trig[i] + x1 * trig[n4 + i];
        let yi = x1 * trig[i] - x2 * trig[n4 + i];
        y[rev] = Cpx { r: yi, i: yr };
    }
}
multiversion!(fn pre_rotate(y: &mut [Cpx], input: &[f32], trig: &[f32], bitrev: &[i16], n2: usize, n4: usize, stride: usize) => pre_rotate_imp);

#[inline(always)]
fn post_rotate_imp(yo: &mut [f32], y: &[Cpx], trig: &[f32], n2: usize, n4: usize) {
    // `y` as interleaved floats: yo[2k] = y[k].r, yo[2k+1] = y[k].i.
    for (k, c) in y.iter().enumerate() {
        yo[2 * k] = c.r;
        yo[2 * k + 1] = c.i;
    }
    let mut i0 = 0usize;
    let mut i1 = n2 - 2;
    for i in 0..(n4 + 1) >> 1 {
        let re = yo[i0 + 1];
        let im = yo[i0];
        let t0 = trig[i];
        let t1 = trig[n4 + i];
        let yr = re * t0 + im * t1;
        let yi = re * t1 - im * t0;
        let re = yo[i1 + 1];
        let im = yo[i1];
        yo[i0] = yr;
        yo[i1 + 1] = yi;
        let t0 = trig[n4 - i - 1];
        let t1 = trig[n2 - i - 1];
        let yr = re * t0 + im * t1;
        let yi = re * t1 - im * t0;
        yo[i1] = yr;
        yo[i0 + 1] = yi;
        i0 += 2;
        i1 = i1.wrapping_sub(2);
    }
}
multiversion!(fn post_rotate(yo: &mut [f32], y: &[Cpx], trig: &[f32], n2: usize, n4: usize) => post_rotate_imp);
