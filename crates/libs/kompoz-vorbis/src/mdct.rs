//! The inverse MDCT of Vorbis's blocks (64 to 8192 samples), through a DCT-IV of half the size computed with a
//! complex FFT of a quarter of the size (a radix-2 Stockham FFT on split real and imaginary arrays, whose loops
//! the compiler vectorizes; on x86-64 they also run as an AVX2 copy where the CPU has it). Twiddles are computed
//! in double precision.

use crate::simd::multiversion;

/// The transform of one block size.
pub(crate) struct Imdct {
    /// The block size (`n` output samples from `n/2` coefficients).
    n: usize,
    pre_re: Vec<f32>,
    pre_im: Vec<f32>,
    post_re: Vec<f32>,
    post_im: Vec<f32>,
    /// The FFT's twiddles `exp(-2 pi i t / (n/4))`, `t < n/8`.
    tw_re: Vec<f32>,
    tw_im: Vec<f32>,
    a_re: Vec<f32>,
    a_im: Vec<f32>,
    b_re: Vec<f32>,
    b_im: Vec<f32>,
    /// The DCT-IV's output.
    u: Vec<f32>,
}

impl Imdct {
    pub fn new(n: usize) -> Imdct {
        let m = n / 2;
        let l = n / 4;
        let pi = std::f64::consts::PI;
        let angle = |k: usize| -pi * k as f64 / m as f64;
        let post = |k: usize| -pi * (k as f64 + 0.25) / m as f64;
        let fft = |t: usize| -2.0 * pi * t as f64 / l as f64;
        Imdct {
            n,
            pre_re: (0..l).map(|k| angle(k).cos() as f32).collect(),
            pre_im: (0..l).map(|k| angle(k).sin() as f32).collect(),
            post_re: (0..l).map(|k| post(k).cos() as f32).collect(),
            post_im: (0..l).map(|k| post(k).sin() as f32).collect(),
            tw_re: (0..l / 2).map(|t| fft(t).cos() as f32).collect(),
            tw_im: (0..l / 2).map(|t| fft(t).sin() as f32).collect(),
            a_re: vec![0.0; l],
            a_im: vec![0.0; l],
            b_re: vec![0.0; l],
            b_im: vec![0.0; l],
            u: vec![0.0; m],
        }
    }

    /// `y[j] = sum_k x[k] cos(2 pi / n (j + 1/2 + n/4) (k + 1/2))` for `j < n`, from the `n/2` values of `x`.
    pub fn inverse(&mut self, x: &[f32], y: &mut [f32]) {
        let n = self.n;
        let m = n / 2;
        let x = &x[..m];
        let y = &mut y[..n];
        // The DCT-IV u[j] = sum_k x[k] cos(pi / m (j + 1/2) (k + 1/2)): pairs (x[2k], x[m-1-2k]) as complex
        // values, turned, transformed, turned again.
        pre_twiddle(x, &self.pre_re, &self.pre_im, &mut self.a_re, &mut self.a_im);
        let in_b = fft(&mut self.a_re, &mut self.a_im, &mut self.b_re, &mut self.b_im, &self.tw_re, &self.tw_im);
        let (re, im) = if in_b { (&self.b_re, &self.b_im) } else { (&self.a_re, &self.a_im) };
        post_twiddle(re, im, &self.post_re, &self.post_im, &mut self.u);
        // The IMDCT from the DCT-IV's symmetries: y[j] = u[j + m/2] for j < m/2, -u[3m/2 - 1 - j] up to 3m/2,
        // -u[j - 3m/2] after.
        let u = &self.u;
        let h = m / 2;
        y[..h].copy_from_slice(&u[h..]);
        for (j, v) in y[h..h + m].iter_mut().enumerate() {
            *v = -u[m - 1 - j];
        }
        for (v, &s) in y[h + m..].iter_mut().zip(&u[..h]) {
            *v = -s;
        }
    }
}

#[inline(always)]
fn pre_twiddle_imp(x: &[f32], pre_re: &[f32], pre_im: &[f32], re: &mut [f32], im: &mut [f32]) {
    let m = x.len();
    let l = re.len();
    for k in 0..l {
        let a = x[2 * k];
        let b = x[m - 1 - 2 * k];
        re[k] = a * pre_re[k] - b * pre_im[k];
        im[k] = a * pre_im[k] + b * pre_re[k];
    }
}

multiversion!(fn pre_twiddle(x: &[f32], pre_re: &[f32], pre_im: &[f32], re: &mut [f32], im: &mut [f32]) => pre_twiddle_imp);

#[inline(always)]
fn post_twiddle_imp(re: &[f32], im: &[f32], post_re: &[f32], post_im: &[f32], u: &mut [f32]) {
    let m = u.len();
    let l = re.len();
    for k in 0..l {
        let tr = re[k] * post_re[k] - im[k] * post_im[k];
        let ti = re[k] * post_im[k] + im[k] * post_re[k];
        u[2 * k] = tr;
        u[m - 1 - 2 * k] = -ti;
    }
}

multiversion!(fn post_twiddle(re: &[f32], im: &[f32], post_re: &[f32], post_im: &[f32], u: &mut [f32]) => post_twiddle_imp);

/// One radix-2 Stockham stage: `len` the current transform length, `s` the stride (`len * s` is the size).
#[inline(always)]
fn stage_imp(
    x_re: &[f32],
    x_im: &[f32],
    y_re: &mut [f32],
    y_im: &mut [f32],
    tw_re: &[f32],
    tw_im: &[f32],
    len: usize,
    s: usize,
) {
    let m = len / 2;
    if s == 1 {
        for p in 0..m {
            let (wr, wi) = (tw_re[p], tw_im[p]);
            let (ar, ai) = (x_re[p], x_im[p]);
            let (br, bi) = (x_re[p + m], x_im[p + m]);
            y_re[2 * p] = ar + br;
            y_im[2 * p] = ai + bi;
            let (dr, di) = (ar - br, ai - bi);
            y_re[2 * p + 1] = dr * wr - di * wi;
            y_im[2 * p + 1] = dr * wi + di * wr;
        }
        return;
    }
    for p in 0..m {
        let (wr, wi) = (tw_re[p * s], tw_im[p * s]);
        let a_re = &x_re[s * p..s * p + s];
        let a_im = &x_im[s * p..s * p + s];
        let b_re = &x_re[s * (p + m)..s * (p + m) + s];
        let b_im = &x_im[s * (p + m)..s * (p + m) + s];
        let (y0_re, y1_re) = y_re[s * 2 * p..s * 2 * p + 2 * s].split_at_mut(s);
        let (y0_im, y1_im) = y_im[s * 2 * p..s * 2 * p + 2 * s].split_at_mut(s);
        for q in 0..s {
            let (ar, ai, br, bi) = (a_re[q], a_im[q], b_re[q], b_im[q]);
            y0_re[q] = ar + br;
            y0_im[q] = ai + bi;
            let (dr, di) = (ar - br, ai - bi);
            y1_re[q] = dr * wr - di * wi;
            y1_im[q] = dr * wi + di * wr;
        }
    }
}

multiversion!(fn stage(
    x_re: &[f32],
    x_im: &[f32],
    y_re: &mut [f32],
    y_im: &mut [f32],
    tw_re: &[f32],
    tw_im: &[f32],
    len: usize,
    s: usize,
) => stage_imp);

/// The forward complex FFT (`exp(-2 pi i j k / size)`) of `a`; returns whether the result is in `b` (else `a`).
fn fft(a_re: &mut [f32], a_im: &mut [f32], b_re: &mut [f32], b_im: &mut [f32], tw_re: &[f32], tw_im: &[f32]) -> bool {
    let size = a_re.len();
    let mut len = size;
    let mut s = 1;
    let mut in_b = false;
    while len > 1 {
        if in_b {
            stage(b_re, b_im, a_re, a_im, tw_re, tw_im, len, s);
        } else {
            stage(a_re, a_im, b_re, b_im, tw_re, tw_im, len, s);
        }
        in_b = !in_b;
        len /= 2;
        s *= 2;
    }
    in_b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_definition() {
        // (Under Miri, thousands of times slower, the small sizes: the definition's sum is n² cosines.)
        let largest = if cfg!(miri) { 8 } else { 11 };
        for bits in 6..=largest {
            let n = 1usize << bits;
            let x: Vec<f32> =
                (0..n / 2).map(|k| ((k * 7919 % 113) as f32 / 56.0 - 1.0) / (1.0 + k as f32 * 0.1)).collect();
            let mut y = vec![0f32; n];
            Imdct::new(n).inverse(&x, &mut y);
            let mut worst = 0f64;
            for (j, &v) in y.iter().enumerate() {
                let mut sum = 0f64;
                for (k, &c) in x.iter().enumerate() {
                    sum += c as f64
                        * (2.0 * std::f64::consts::PI / n as f64
                            * (j as f64 + 0.5 + n as f64 / 4.0)
                            * (k as f64 + 0.5))
                            .cos();
                }
                worst = worst.max((sum - v as f64).abs());
            }
            assert!(worst < 2e-5, "n {n}: {worst}");
        }
    }
}
