//! The decimation filters: linear-phase lowpass FIRs designed by the window method with a Kaiser window (Kaiser's
//! formulas for the length and β of an attenuation), computed when a converter is made, in `f64`.

/// The stopband attenuation every stage is designed for, in dB (its passband ripple is as small: 10^(-120/20)).
pub(crate) const ATTENUATION_DB: f64 = 120.0;

/// I₀, the modified Bessel function of the first kind of order 0 (its power series, to double precision).
fn bessel_i0(x: f64) -> f64 {
    let q = x * x / 4.0;
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..200 {
        term *= q / (k as f64 * k as f64);
        sum += term;
        if term < sum * 1e-17 {
            break;
        }
    }
    sum
}

/// Kaiser's β for an attenuation of `a` dB.
fn kaiser_beta(a: f64) -> f64 {
    if a > 50.0 {
        0.1102 * (a - 8.7)
    } else if a >= 21.0 {
        0.5842 * (a - 21.0).powf(0.4) + 0.07886 * (a - 21.0)
    } else {
        0.0
    }
}

/// The taps a Kaiser-windowed lowpass needs for `a` dB over a transition of `width` Hz at `rate` (Kaiser's
/// estimate), at least 3.
pub(crate) fn kaiser_taps(a: f64, width: f64, rate: f64) -> usize {
    let dw = 2.0 * std::f64::consts::PI * width / rate;
    (((a - 7.95) / (2.285 * dw)).ceil() as usize + 1).max(3)
}

/// A lowpass of `taps` taps at `rate` Hz, flat to `pass` Hz and down by [`ATTENUATION_DB`] from `stop` Hz: the
/// ideal lowpass cut halfway between them, windowed, its gain at 0 Hz made exactly 1.
pub(crate) fn lowpass(taps: usize, pass: f64, stop: f64, rate: f64) -> Vec<f64> {
    let cut = (pass + stop) / 2.0 / rate;
    let beta = kaiser_beta(ATTENUATION_DB);
    let middle = (taps - 1) as f64 / 2.0;
    let i0_beta = bessel_i0(beta);
    let mut h: Vec<f64> = (0..taps)
        .map(|n| {
            let t = n as f64 - middle;
            let sinc = if t == 0.0 {
                2.0 * cut
            } else {
                (2.0 * std::f64::consts::PI * cut * t).sin() / (std::f64::consts::PI * t)
            };
            let r = if middle > 0.0 { t / middle } else { 0.0 };
            sinc * bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / i0_beta
        })
        .collect();
    let sum: f64 = h.iter().sum();
    h.iter_mut().for_each(|c| *c /= sum);
    h
}

/// A filter's gain at `hz` (its rate `rate`).
pub(crate) fn gain(h: &[f64], hz: f64, rate: f64) -> f64 {
    let w = 2.0 * std::f64::consts::PI * hz / rate;
    let (mut re, mut im) = (0.0, 0.0);
    for (n, c) in h.iter().enumerate() {
        re += c * (w * n as f64).cos();
        im -= c * (w * n as f64).sin();
    }
    (re * re + im * im).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i0_is_the_bessel_function() {
        // (I₀(0) = 1; I₀(1) and I₀(10) as tabulated)
        assert_eq!(bessel_i0(0.0), 1.0);
        assert!((bessel_i0(1.0) - 1.266_065_877_752_008_4).abs() < 1e-15);
        assert!((bessel_i0(10.0) / 2_815.716_628_466_254 - 1.0).abs() < 1e-14);
    }

    /// A designed lowpass meets what it was designed for: flat to its pass edge, 120 dB down from its stop edge.
    #[test]
    fn a_lowpass_meets_its_design() {
        let (pass, stop, rate) = (40_000.0, 68_000.0, 352_800.0);
        let taps = kaiser_taps(ATTENUATION_DB, stop - pass, rate);
        let h = lowpass(taps, pass, stop, rate);
        for i in 0..=400 {
            let f = pass * i as f64 / 400.0;
            assert!((20.0 * gain(&h, f, rate).log10()).abs() < 0.001, "{f} Hz");
        }
        for i in 0..=2000 {
            let f = stop + (rate / 2.0 - stop) * i as f64 / 2000.0;
            assert!(20.0 * gain(&h, f, rate).log10() < -ATTENUATION_DB + 1.0, "{f} Hz");
        }
    }
}
