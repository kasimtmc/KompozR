//! ALAC's adaptive predictor: each sample predicted from the `order` before it, less the one before those, by
//! coefficients that move by one towards the signal after each sample (sign-sign adaptation, the oldest first,
//! until the residual's sign is used up).

use crate::bits::sign_extend;

/// `residual` turned into samples of `bits` bits in `out` (as long): the first sample as it is, then each the sum of
/// its residual and its prediction. `coefs` (the newest sample's first) adapt as they go. Order 0 copies; order 31
/// is the first-order predictor (each sample the one before plus its residual), the coefficients unused.
pub(crate) fn unpredict(residual: &[i32], out: &mut [i32], coefs: &mut [i16], bits: u32, shift: u32) {
    let n = residual.len();
    if n == 0 {
        return;
    }
    let order = coefs.len();
    out[0] = residual[0];
    if order == 0 {
        out[1..n].copy_from_slice(&residual[1..]);
        return;
    }
    if order == 31 {
        for j in 1..n {
            out[j] = sign_extend(out[j - 1].wrapping_add(residual[j]), bits);
        }
        return;
    }
    for j in 1..=order.min(n - 1) {
        out[j] = sign_extend(out[j - 1].wrapping_add(residual[j]), bits);
    }
    let round = if shift == 0 { 0 } else { 1i32 << (shift - 1) };
    for j in order + 1..n {
        let top = out[j - order - 1];
        let mut sum = 0i32;
        for k in 0..order {
            sum = sum.wrapping_add(i32::from(coefs[k]).wrapping_mul(out[j - 1 - k].wrapping_sub(top)));
        }
        let e = residual[j];
        out[j] = sign_extend(e.wrapping_add(top).wrapping_add(sum.wrapping_add(round) >> shift), bits);
        if e > 0 {
            let mut left = e;
            for k in (0..order).rev() {
                let d = top.wrapping_sub(out[j - 1 - k]);
                let s = d.signum();
                coefs[k] = coefs[k].wrapping_sub(s as i16);
                left = left.wrapping_sub(((order - k) as i32).wrapping_mul(s.wrapping_mul(d) >> shift));
                if left <= 0 {
                    break;
                }
            }
        } else if e < 0 {
            let mut left = e;
            for k in (0..order).rev() {
                let d = top.wrapping_sub(out[j - 1 - k]);
                let s = d.signum();
                coefs[k] = coefs[k].wrapping_add(s as i16);
                left = left.wrapping_sub(((order - k) as i32).wrapping_mul(s.wrapping_neg().wrapping_mul(d) >> shift));
                if left >= 0 {
                    break;
                }
            }
        }
    }
}

/// The first-order pass in place (mode 15's first of two).
pub(crate) fn integrate(samples: &mut [i32], bits: u32) {
    for j in 1..samples.len() {
        samples[j] = sign_extend(samples[j - 1].wrapping_add(samples[j]), bits);
    }
}
