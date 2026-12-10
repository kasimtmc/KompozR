//! Restoring predicted subframes: FLAC's fixed predictors (RFC 9639 section 9.2.5) and its linear predictors
//! (section 9.2.6), each sample the residual already in place plus the prediction from the samples before it.
//! Hostile streams can overflow the 64-bit sums; the arithmetic wraps there (valid streams never do).

/// Restores a subframe of fixed predictor `order` (0 to 4) in place.
pub(crate) fn fixed(order: usize, s: &mut [i64]) {
    match order {
        1 => {
            for i in 1..s.len() {
                s[i] = s[i].wrapping_add(s[i - 1]);
            }
        }
        2 => {
            for i in 2..s.len() {
                let p = s[i - 1].wrapping_mul(2).wrapping_sub(s[i - 2]);
                s[i] = s[i].wrapping_add(p);
            }
        }
        3 => {
            for i in 3..s.len() {
                let p = s[i - 1].wrapping_sub(s[i - 2]).wrapping_mul(3).wrapping_add(s[i - 3]);
                s[i] = s[i].wrapping_add(p);
            }
        }
        4 => {
            for i in 4..s.len() {
                let p = s[i - 1]
                    .wrapping_add(s[i - 3])
                    .wrapping_mul(4)
                    .wrapping_sub(s[i - 2].wrapping_mul(6))
                    .wrapping_sub(s[i - 4]);
                s[i] = s[i].wrapping_add(p);
            }
        }
        _ => {}
    }
}

/// Restores a subframe of linear prediction with `coefs` (the coefficient of the sample just before first) and
/// the right `shift` in place.
pub(crate) fn lpc(coefs: &[i64], shift: u32, s: &mut [i64]) {
    // The coefficients reversed, so the history window `s[i - order..i]` multiplies them in order.
    let order = coefs.len();
    let mut rev = [0i64; 32];
    for (r, &c) in rev[..order].iter_mut().zip(coefs.iter().rev()) {
        *r = c;
    }
    macro_rules! orders {
        ($($n:literal)*) => {
            match order {
                $($n => lpc_n::<$n>(rev[..$n].try_into().unwrap_or(&[0; $n]), shift, s),)*
                _ => {}
            }
        };
    }
    orders!(1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32);
}

#[inline(always)]
fn lpc_n<const N: usize>(rev: &[i64; N], shift: u32, s: &mut [i64]) {
    for i in N..s.len() {
        let hist: &[i64; N] = s[i - N..i].try_into().unwrap_or(&[0; N]);
        let mut sum = 0i64;
        for j in 0..N {
            sum = sum.wrapping_add(hist[j].wrapping_mul(rev[j]));
        }
        s[i] = s[i].wrapping_add(sum >> shift);
    }
}
