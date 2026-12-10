//! SILK's fixed-point arithmetic (RFC 6716's reference code's macros), with C's wrap-around where the reference
//! relies on it.

#[inline]
pub(crate) fn smulwb(a: i32, b: i32) -> i32 {
    ((a as i64 * (b as i16) as i64) >> 16) as i32
}
#[inline]
pub(crate) fn smlawb(a: i32, b: i32, c: i32) -> i32 {
    a.wrapping_add(((b as i64 * (c as i16) as i64) >> 16) as i32)
}
#[inline]
pub(crate) fn smulww(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 16) as i32
}
#[inline]
pub(crate) fn smlaww(a: i32, b: i32, c: i32) -> i32 {
    a.wrapping_add(((b as i64 * c as i64) >> 16) as i32)
}
#[inline]
pub(crate) fn smulbb(a: i32, b: i32) -> i32 {
    (a as i16 as i32).wrapping_mul(b as i16 as i32)
}
#[inline]
pub(crate) fn smlabb(a: i32, b: i32, c: i32) -> i32 {
    a.wrapping_add((b as i16 as i32).wrapping_mul(c as i16 as i32))
}
#[inline]
pub(crate) fn smultt(a: i32, b: i32) -> i32 {
    (a >> 16).wrapping_mul(b >> 16)
}
#[inline]
pub(crate) fn smmul(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 32) as i32
}
#[inline]
pub(crate) fn rshift_round(a: i32, shift: i32) -> i32 {
    if shift == 1 {
        (a >> 1) + (a & 1)
    } else {
        ((a >> (shift - 1)) + 1) >> 1
    }
}
#[inline]
pub(crate) fn rshift_round64(a: i64, shift: i32) -> i64 {
    if shift == 1 {
        (a >> 1) + (a & 1)
    } else {
        ((a >> (shift - 1)) + 1) >> 1
    }
}
#[inline]
pub(crate) fn sat16(a: i32) -> i32 {
    a.clamp(i16::MIN as i32, i16::MAX as i32)
}
#[inline]
pub(crate) fn add_sat32(a: i32, b: i32) -> i32 {
    a.saturating_add(b)
}
#[inline]
pub(crate) fn sub_sat32(a: i32, b: i32) -> i32 {
    a.saturating_sub(b)
}
/// `silk_LIMIT`: clamps between two limits given in either order.
#[inline]
pub(crate) fn limit(a: i32, l1: i32, l2: i32) -> i32 {
    if l1 > l2 {
        if a > l1 {
            l1
        } else if a < l2 {
            l2
        } else {
            a
        }
    } else if a > l2 {
        l2
    } else if a < l1 {
        l1
    } else {
        a
    }
}
#[inline]
pub(crate) fn lshift_sat32(a: i32, shift: i32) -> i32 {
    limit(a, i32::MIN >> shift, i32::MAX >> shift) << shift
}
#[inline]
pub(crate) fn clz32(a: i32) -> i32 {
    (a as u32).leading_zeros() as i32
}
#[inline]
pub(crate) fn silk_rand(seed: i32) -> i32 {
    907633515i32.wrapping_add(seed.wrapping_mul(196314165))
}

/// `silk_INVERSE32_varQ`: 1 / b32 in Q `qres`.
pub(crate) fn inverse32_varq(b32: i32, qres: i32) -> i32 {
    let b_headrm = clz32(b32.wrapping_abs()) - 1;
    let b32_nrm = b32.wrapping_shl(b_headrm as u32);
    let d = b32_nrm >> 16;
    if d == 0 {
        return 0;
    }
    let b32_inv = (i32::MAX >> 2) / d;
    let mut result = b32_inv << 16;
    let err_q32 = ((1i32 << 29).wrapping_sub(smulwb(b32_nrm, b32_inv))).wrapping_shl(3);
    result = smlaww(result, err_q32, b32_inv);
    let lshift = 61 - b_headrm - qres;
    if lshift <= 0 {
        lshift_sat32(result, -lshift)
    } else if lshift < 32 {
        result >> lshift
    } else {
        0
    }
}

/// `silk_DIV32_varQ`: a32 / b32 in Q `qres`.
pub(crate) fn div32_varq(a32: i32, b32: i32, qres: i32) -> i32 {
    let a_headrm = clz32(a32.wrapping_abs()) - 1;
    let mut a32_nrm = a32.wrapping_shl(a_headrm as u32);
    let b_headrm = clz32(b32.wrapping_abs()) - 1;
    let b32_nrm = b32.wrapping_shl(b_headrm as u32);
    let d = b32_nrm >> 16;
    if d == 0 {
        return 0;
    }
    let b32_inv = (i32::MAX >> 2) / d;
    let mut result = smulwb(a32_nrm, b32_inv);
    a32_nrm = a32_nrm.wrapping_sub(smmul(b32_nrm, result).wrapping_shl(3));
    result = smlawb(result, a32_nrm, b32_inv);
    let lshift = 29 + a_headrm - b_headrm - qres;
    if lshift < 0 {
        lshift_sat32(result, -lshift)
    } else if lshift < 32 {
        result >> lshift
    } else {
        0
    }
}

/// `silk_log2lin`: 2^(x / 128).
pub(crate) fn log2lin(in_log_q7: i32) -> i32 {
    if in_log_q7 < 0 {
        return 0;
    } else if in_log_q7 >= 3967 {
        return i32::MAX;
    }
    let out = 1i32 << (in_log_q7 >> 7);
    let frac_q7 = in_log_q7 & 0x7F;
    let t = smlawb(frac_q7, smulbb(frac_q7, 128 - frac_q7), -174);
    if in_log_q7 < 2048 {
        out.wrapping_add(out.wrapping_mul(t) >> 7)
    } else {
        out.wrapping_add((out >> 7).wrapping_mul(t))
    }
}

/// `silk_SQRT_APPROX`.
pub(crate) fn sqrt_approx(x: i32) -> i32 {
    if x <= 0 {
        return 0;
    }
    let lz = clz32(x);
    let frac_q7 = ((x as u32).rotate_right(((24 - lz) as u32) & 31) & 0x7f) as i32;
    let mut y = if lz & 1 != 0 { 32768 } else { 46214 };
    y >>= lz >> 1;
    smlawb(y, y, smulbb(213, frac_q7))
}

/// `silk_sum_sqr_shift`: the energy of `x` and the right shift that keeps it in 32 bits with headroom.
pub(crate) fn sum_sqr_shift(x: &[i16]) -> (i32, i32) {
    let len = x.len() as i32;
    let pass = |shft: i32| -> i32 {
        let mut nrg: u32 = 0;
        let mut i = 0;
        while i + 1 < x.len() {
            let t = (x[i] as i32 * x[i] as i32) as u32;
            let t = t.wrapping_add((x[i + 1] as i32 * x[i + 1] as i32) as u32);
            nrg = nrg.wrapping_add(t >> shft);
            i += 2;
        }
        if i < x.len() {
            let t = (x[i] as i32 * x[i] as i32) as u32;
            nrg = nrg.wrapping_add(t >> shft);
        }
        nrg as i32
    };
    let mut shft = 31 - clz32(len);
    // The first pass starts from `len` (a rounding allowance), the second from 0.
    let nrg = (len as u32).wrapping_add(pass(shft) as u32) as i32;
    shft = (shft + 3 - clz32(nrg)).max(0);
    (pass(shft), shft)
}

/// `silk_bwexpander`: chirps the coefficients of an int16 filter.
pub(crate) fn bwexpander(ar: &mut [i16], mut chirp_q16: i32) {
    let d = ar.len();
    let chirp_minus_one_q16 = chirp_q16 - 65536;
    for a in ar[..d - 1].iter_mut() {
        *a = rshift_round(chirp_q16.wrapping_mul(*a as i32), 16) as i16;
        chirp_q16 += rshift_round(chirp_q16.wrapping_mul(chirp_minus_one_q16), 16);
    }
    ar[d - 1] = rshift_round(chirp_q16.wrapping_mul(ar[d - 1] as i32), 16) as i16;
}

/// `silk_bwexpander_32`.
pub(crate) fn bwexpander_32(ar: &mut [i32], mut chirp_q16: i32) {
    let d = ar.len();
    let chirp_minus_one_q16 = chirp_q16 - 65536;
    for a in ar[..d - 1].iter_mut() {
        *a = smulww(chirp_q16, *a);
        chirp_q16 += rshift_round(chirp_q16.wrapping_mul(chirp_minus_one_q16), 16);
    }
    ar[d - 1] = smulww(chirp_q16, ar[d - 1]);
}
