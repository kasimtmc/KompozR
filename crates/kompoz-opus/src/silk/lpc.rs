//! SILK's spectral envelope: NLSF dequantization and stabilization, NLSF to LPC conversion, the LPC stability
//! check (RFC 6716 4.2.7.5).

use super::fixed::*;
use super::tables::NlsfCodebook;
use super::tables_gen::LSF_COS_TAB_Q12;

pub(crate) const MAX_LPC_ORDER: usize = 16;

/// `silk_NLSF_unpack`: the entropy table offsets and predictor coefficients of a first-stage vector.
pub(crate) fn nlsf_unpack(ec_ix: &mut [i16], pred_q8: &mut [u8], cb: &NlsfCodebook, cb1_index: usize) {
    let order = cb.order;
    let sel = &cb.ec_sel[cb1_index * order / 2..];
    for i in (0..order).step_by(2) {
        let entry = sel[i / 2] as usize;
        ec_ix[i] = (((entry >> 1) & 7) * 9) as i16;
        pred_q8[i] = cb.pred_q8[i + (entry & 1) * (order - 1)];
        ec_ix[i + 1] = (((entry >> 5) & 7) * 9) as i16;
        pred_q8[i + 1] = cb.pred_q8[i + ((entry >> 4) & 1) * (order - 1) + 1];
    }
}

/// `silk_NLSF_decode`: the NLSFs (Q15) of the decoded indices.
pub(crate) fn nlsf_decode(nlsf_q15: &mut [i16], indices: &[i8], cb: &NlsfCodebook) {
    let order = cb.order;
    let mut ec_ix = [0i16; MAX_LPC_ORDER];
    let mut pred_q8 = [0u8; MAX_LPC_ORDER];
    let cb1 = indices[0] as usize;
    nlsf_unpack(&mut ec_ix, &mut pred_q8, cb, cb1);
    // Predictive residual dequantizer.
    let mut res_q10 = [0i16; MAX_LPC_ORDER];
    let mut out_q10: i32 = 0;
    for i in (0..order).rev() {
        let pred_q10 = (smulbb(out_q10, pred_q8[i] as i32)) >> 8;
        out_q10 = (indices[i + 1] as i32) << 10;
        if out_q10 > 0 {
            out_q10 -= 102;
        } else if out_q10 < 0 {
            out_q10 += 102;
        }
        out_q10 = smlawb(pred_q10, out_q10, cb.quant_step_size_q16);
        res_q10[i] = out_q10 as i16;
    }
    let cb_el = cb.cb1_q8(cb1);
    let cb_w = cb.cb1_wght_q9(cb1);
    for i in 0..order {
        let w = cb_w[i] as i32;
        let v = ((res_q10[i] as i32) << 14) / w + ((cb_el[i] as i32) << 7);
        nlsf_q15[i] = v.clamp(0, 32767) as i16;
    }
    nlsf_stabilize(&mut nlsf_q15[..order], cb.delta_min_q15);
}

/// `silk_NLSF_stabilize`: enforces the minimum spacing between NLSFs.
pub(crate) fn nlsf_stabilize(nlsf: &mut [i16], delta_min: &[i16]) {
    let l = nlsf.len();
    let mut loops = 0;
    while loops < 20 {
        let mut min_diff = nlsf[0] as i32 - delta_min[0] as i32;
        let mut ii = 0;
        for i in 1..l {
            let diff = nlsf[i] as i32 - (nlsf[i - 1] as i32 + delta_min[i] as i32);
            if diff < min_diff {
                min_diff = diff;
                ii = i;
            }
        }
        let diff = (1 << 15) - (nlsf[l - 1] as i32 + delta_min[l] as i32);
        if diff < min_diff {
            min_diff = diff;
            ii = l;
        }
        if min_diff >= 0 {
            return;
        }
        if ii == 0 {
            nlsf[0] = delta_min[0];
        } else if ii == l {
            nlsf[l - 1] = ((1 << 15) - delta_min[l] as i32) as i16;
        } else {
            let mut min_center = 0i32;
            for k in 0..ii {
                min_center += delta_min[k] as i32;
            }
            min_center += (delta_min[ii] as i32) >> 1;
            let mut max_center = 1i32 << 15;
            for k in (ii + 1..=l).rev() {
                max_center -= delta_min[k] as i32;
            }
            max_center -= (delta_min[ii] as i32) >> 1;
            let center =
                limit(rshift_round(nlsf[ii - 1] as i32 + nlsf[ii] as i32, 1), min_center, max_center) as i16 as i32;
            nlsf[ii - 1] = (center - ((delta_min[ii] as i32) >> 1)) as i16;
            nlsf[ii] = (nlsf[ii - 1] as i32 + delta_min[ii] as i32) as i16;
        }
        loops += 1;
    }
    // Fall back: sort, then push apart.
    for i in 1..l {
        let v = nlsf[i];
        let mut j = i;
        while j > 0 && nlsf[j - 1] > v {
            nlsf[j] = nlsf[j - 1];
            j -= 1;
        }
        nlsf[j] = v;
    }
    nlsf[0] = nlsf[0].max(delta_min[0]);
    for i in 1..l {
        nlsf[i] = nlsf[i].max(nlsf[i - 1].saturating_add(delta_min[i]));
    }
    nlsf[l - 1] = (nlsf[l - 1] as i32).min((1 << 15) - delta_min[l] as i32) as i16;
    for i in (0..l - 1).rev() {
        nlsf[i] = (nlsf[i] as i32).min(nlsf[i + 1] as i32 - delta_min[i + 1] as i32) as i16;
    }
}

const QA: i32 = 16;

fn nlsf2a_find_poly(out: &mut [i32], c_lsf: &[i32], dd: usize) {
    out[0] = 1 << QA;
    out[1] = -c_lsf[0];
    for k in 1..dd {
        let ftmp = c_lsf[2 * k] as i64;
        out[k + 1] =
            (out[k - 1].wrapping_shl(1)).wrapping_sub(rshift_round64(ftmp * out[k] as i64, QA) as i32);
        for n in (2..=k).rev() {
            out[n] = out[n]
                .wrapping_add(out[n - 2])
                .wrapping_sub(rshift_round64(ftmp * out[n - 1] as i64, QA) as i32);
        }
        out[1] = out[1].wrapping_sub(ftmp as i32);
    }
}

/// `silk_NLSF2A`: Q12 LPC coefficients from Q15 NLSFs (`a_q12.len()` is the order, 10 or 16).
pub(crate) fn nlsf2a(a_q12: &mut [i16], nlsf: &[i16]) {
    const ORDERING16: [usize; 16] = [0, 15, 8, 7, 4, 11, 12, 3, 2, 13, 10, 5, 6, 9, 14, 1];
    const ORDERING10: [usize; 10] = [0, 9, 6, 3, 4, 5, 8, 1, 2, 7];
    let d = a_q12.len();
    let ordering: &[usize] = if d == 16 { &ORDERING16 } else { &ORDERING10 };
    let mut cos_lsf_qa = [0i32; MAX_LPC_ORDER];
    for k in 0..d {
        let f_int = (nlsf[k] as i32) >> (15 - 7);
        let f_frac = nlsf[k] as i32 - (f_int << (15 - 7));
        let cos_val = LSF_COS_TAB_Q12[f_int as usize] as i32;
        let delta = LSF_COS_TAB_Q12[f_int as usize + 1] as i32 - cos_val;
        cos_lsf_qa[ordering[k]] = rshift_round((cos_val << 8) + delta * f_frac, 20 - QA);
    }
    let dd = d >> 1;
    let mut p = [0i32; MAX_LPC_ORDER / 2 + 1];
    let mut q = [0i32; MAX_LPC_ORDER / 2 + 1];
    nlsf2a_find_poly(&mut p, &cos_lsf_qa[0..], dd);
    nlsf2a_find_poly(&mut q, &cos_lsf_qa[1..], dd);
    let mut a32_qa1 = [0i32; MAX_LPC_ORDER];
    for k in 0..dd {
        let ptmp = p[k + 1].wrapping_add(p[k]);
        let qtmp = q[k + 1].wrapping_sub(q[k]);
        a32_qa1[k] = (-qtmp).wrapping_sub(ptmp);
        a32_qa1[d - k - 1] = qtmp.wrapping_sub(ptmp);
    }
    lpc_fit(a_q12, &mut a32_qa1[..d], 12, QA + 1);
    let mut i = 0;
    while lpc_inverse_pred_gain(a_q12) == 0 && i < 16 {
        bwexpander_32(&mut a32_qa1[..d], 65536 - (2 << i));
        for k in 0..d {
            a_q12[k] = rshift_round(a32_qa1[k], QA + 1 - 12) as i16;
        }
        i += 1;
    }
}

/// `silk_LPC_fit`: converts to int16 coefficients, chirping them until they fit.
pub(crate) fn lpc_fit(a_qout: &mut [i16], a_qin: &mut [i32], qout: i32, qin: i32) {
    let d = a_qout.len();
    let mut i = 0;
    let mut idx = 0;
    while i < 10 {
        let mut maxabs = 0i32;
        for k in 0..d {
            let absval = a_qin[k].wrapping_abs();
            if absval > maxabs {
                maxabs = absval;
                idx = k;
            }
        }
        maxabs = rshift_round(maxabs, qin - qout);
        if maxabs > i16::MAX as i32 {
            maxabs = maxabs.min(163838);
            let chirp_q16 = 65470 - ((maxabs - i16::MAX as i32) << 14) / ((maxabs.wrapping_mul(idx as i32 + 1)) >> 2);
            bwexpander_32(a_qin, chirp_q16);
        } else {
            break;
        }
        i += 1;
    }
    if i == 10 {
        for k in 0..d {
            a_qout[k] = sat16(rshift_round(a_qin[k], qin - qout)) as i16;
            a_qin[k] = (a_qout[k] as i32) << (qin - qout);
        }
    } else {
        for k in 0..d {
            a_qout[k] = rshift_round(a_qin[k], qin - qout) as i16;
        }
    }
}

const QA24: i32 = 24;
const A_LIMIT: i32 = 16773022;
const MIN_INV_GAIN_Q30: i32 = 107374;

fn mul32_frac_q(a: i32, b: i32, q: i32) -> i32 {
    rshift_round64(a as i64 * b as i64, q) as i32
}

fn lpc_inverse_pred_gain_qa(a_qa: &mut [i32]) -> i32 {
    let order = a_qa.len();
    let mut inv_gain_q30: i32 = 1 << 30;
    let mut k = order - 1;
    while k > 0 {
        if a_qa[k] > A_LIMIT || a_qa[k] < -A_LIMIT {
            return 0;
        }
        let rc_q31 = -(a_qa[k] << (31 - QA24));
        let rc_mult1_q30 = (1i32 << 30).wrapping_sub(smmul(rc_q31, rc_q31));
        inv_gain_q30 = smmul(inv_gain_q30, rc_mult1_q30) << 2;
        if inv_gain_q30 < MIN_INV_GAIN_Q30 {
            return 0;
        }
        let mult2q = 32 - clz32(rc_mult1_q30.wrapping_abs());
        let rc_mult2 = inverse32_varq(rc_mult1_q30, mult2q + 30);
        for n in 0..(k + 1) >> 1 {
            let tmp1 = a_qa[n];
            let tmp2 = a_qa[k - n - 1];
            let t64 = rshift_round64(sub_sat32(tmp1, mul32_frac_q(tmp2, rc_q31, 31)) as i64 * rc_mult2 as i64, mult2q);
            if t64 > i32::MAX as i64 || t64 < i32::MIN as i64 {
                return 0;
            }
            a_qa[n] = t64 as i32;
            let t64 = rshift_round64(sub_sat32(tmp2, mul32_frac_q(tmp1, rc_q31, 31)) as i64 * rc_mult2 as i64, mult2q);
            if t64 > i32::MAX as i64 || t64 < i32::MIN as i64 {
                return 0;
            }
            a_qa[k - n - 1] = t64 as i32;
        }
        k -= 1;
    }
    if a_qa[0] > A_LIMIT || a_qa[0] < -A_LIMIT {
        return 0;
    }
    let rc_q31 = -(a_qa[0] << (31 - QA24));
    let rc_mult1_q30 = (1i32 << 30).wrapping_sub(smmul(rc_q31, rc_q31));
    inv_gain_q30 = smmul(inv_gain_q30, rc_mult1_q30) << 2;
    if inv_gain_q30 < MIN_INV_GAIN_Q30 {
        return 0;
    }
    inv_gain_q30
}

/// `silk_LPC_inverse_pred_gain`: the inverse prediction gain (Q30), 0 if the filter is unstable.
pub(crate) fn lpc_inverse_pred_gain(a_q12: &[i16]) -> i32 {
    let mut atmp = [0i32; MAX_LPC_ORDER];
    let mut dc_resp = 0i32;
    for (k, &a) in a_q12.iter().enumerate() {
        dc_resp += a as i32;
        atmp[k] = (a as i32) << (QA24 - 12);
    }
    if dc_resp >= 4096 {
        return 0;
    }
    lpc_inverse_pred_gain_qa(&mut atmp[..a_q12.len()])
}

/// `silk_LPC_analysis_filter`: `out[ix] = in[ix] - prediction` for `ix` in `d..len`; the first `d` are 0.
pub(crate) fn lpc_analysis_filter(out: &mut [i16], input: &[i16], b: &[i16], len: usize) {
    let d = b.len();
    for ix in d..len {
        let mut acc: i32 = 0;
        for j in 0..d {
            acc = acc.wrapping_add((input[ix - 1 - j] as i32).wrapping_mul(b[j] as i32));
        }
        let o = ((input[ix] as i32) << 12).wrapping_sub(acc);
        out[ix] = sat16(rshift_round(o, 12)) as i16;
    }
    for o in out[..d].iter_mut() {
        *o = 0;
    }
}
