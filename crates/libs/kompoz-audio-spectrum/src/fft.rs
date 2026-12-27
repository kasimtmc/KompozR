//! A radix-2 FFT of real samples, KompozR's own (no dependency): the `n` real samples packed as `n / 2` complex ones
//! (even samples real, odd imaginary), one iterative complex FFT of that half size, then the halves untangled into
//! the real signal's spectrum. Everything it needs (twiddles, bit reversal, scratch) is made once per size.

/// A complex number (re, im).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Complex {
    re: f32,
    im: f32,
}

impl Complex {
    #[inline]
    fn add(self, o: Complex) -> Complex {
        Complex { re: self.re + o.re, im: self.im + o.im }
    }
    #[inline]
    fn sub(self, o: Complex) -> Complex {
        Complex { re: self.re - o.re, im: self.im - o.im }
    }
    #[inline]
    fn mul(self, o: Complex) -> Complex {
        Complex { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re }
    }
    #[inline]
    fn conj(self) -> Complex {
        Complex { re: self.re, im: -self.im }
    }
}

/// The FFT of `n` real samples (`n` a power of two, at least 4).
#[derive(Clone, Debug)]
pub(crate) struct RealFft {
    n: usize,
    /// e^(-2πik/(n/2)), k < n/4: the half-size complex FFT's twiddles.
    twiddles: Vec<Complex>,
    /// e^(-2πik/n), k <= n/2: the untangling's.
    post: Vec<Complex>,
    /// The bit reversal of each index below n/2.
    reversed: Vec<u32>,
    buffer: Vec<Complex>,
}

impl RealFft {
    pub(crate) fn new(n: usize) -> RealFft {
        assert!(n.is_power_of_two() && n >= 4, "the FFT's size is a power of two, at least 4 ({n})");
        let half = n / 2;
        let twiddles = (0..half / 2)
            .map(|k| {
                let a = -2.0 * std::f64::consts::PI * k as f64 / half as f64;
                Complex { re: a.cos() as f32, im: a.sin() as f32 }
            })
            .collect();
        let post = (0..=half)
            .map(|k| {
                let a = -2.0 * std::f64::consts::PI * k as f64 / n as f64;
                Complex { re: a.cos() as f32, im: a.sin() as f32 }
            })
            .collect();
        let bits = half.trailing_zeros();
        let reversed = (0..half as u32).map(|i| if bits == 0 { 0 } else { i.reverse_bits() >> (32 - bits) }).collect();
        RealFft { n, twiddles, post, reversed, buffer: vec![Complex::default(); half] }
    }

    pub(crate) fn len(&self) -> usize {
        self.n
    }

    /// The squared magnitude |X[k]|² of each bin k = 0..=n/2 of `input` (`n` samples) into `out` (n/2 + 1).
    pub(crate) fn power(&mut self, input: &[f32], out: &mut [f32]) {
        let (n, half) = (self.n, self.n / 2);
        assert!(input.len() == n && out.len() == half + 1);
        for (i, &r) in self.reversed.iter().enumerate() {
            self.buffer[r as usize] = Complex { re: input[2 * i], im: input[2 * i + 1] };
        }
        // (the iterative Cooley–Tukey butterflies over the bit-reversed buffer)
        let mut size = 2;
        while size <= half {
            let step = half / size;
            for start in (0..half).step_by(size) {
                for j in 0..size / 2 {
                    let w = self.twiddles[j * step];
                    let a = self.buffer[start + j];
                    let b = self.buffer[start + j + size / 2].mul(w);
                    self.buffer[start + j] = a.add(b);
                    self.buffer[start + j + size / 2] = a.sub(b);
                }
            }
            size *= 2;
        }
        // X[k] = (Z[k] + Z*[h-k]) / 2 - i e^(-2πik/n) (Z[k] - Z*[h-k]) / 2, Z[h] = Z[0]
        for (k, o) in out.iter_mut().enumerate().take(half + 1) {
            let z = self.buffer[k % half];
            let zc = self.buffer[(half - k) % half].conj();
            let even = z.add(zc);
            let odd = z.sub(zc);
            // -i·odd = (odd.im, -odd.re)
            let rotated = Complex { re: odd.im, im: -odd.re }.mul(self.post[k]);
            let x = even.add(rotated);
            *o = (x.re * x.re + x.im * x.im) * 0.25;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The power spectrum by the definition (O(n²)).
    fn naive(input: &[f32]) -> Vec<f32> {
        let n = input.len();
        (0..=n / 2)
            .map(|k| {
                let (mut re, mut im) = (0.0f64, 0.0f64);
                for (t, &x) in input.iter().enumerate() {
                    let a = -2.0 * std::f64::consts::PI * (k * t) as f64 / n as f64;
                    re += x as f64 * a.cos();
                    im += x as f64 * a.sin();
                }
                (re * re + im * im) as f32
            })
            .collect()
    }

    #[test]
    fn it_matches_the_definition_at_every_size() {
        let mut seed = 12345u32;
        for n in [4usize, 8, 16, 64, 256, 1024] {
            let input: Vec<f32> = (0..n)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
                })
                .collect();
            let mut fft = RealFft::new(n);
            let mut out = vec![0.0; n / 2 + 1];
            fft.power(&input, &mut out);
            let want = naive(&input);
            let scale = want.iter().cloned().fold(1.0f32, f32::max);
            for (k, (a, b)) in out.iter().zip(&want).enumerate() {
                assert!((a - b).abs() <= scale * 1e-4, "n {n}, bin {k}: {a} against {b}");
            }
        }
    }
}
