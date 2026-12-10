//! CELT's band energies (RFC 6716 4.3.2): the Laplace-coded coarse energy with its time and frequency
//! prediction, the fine energy and the final energy bits.

use super::tables::*;
use crate::range::RangeDecoder;

const LAPLACE_MINP: u32 = 1;
const LAPLACE_NMIN: u32 = 16;
pub(crate) const MAX_FINE_BITS: i32 = 8;

fn laplace_get_freq1(fs0: u32, decay: i32) -> u32 {
    let ft = 32768 - LAPLACE_MINP * (2 * LAPLACE_NMIN) - fs0;
    ((ft as i64 * (16384 - decay) as i64) >> 15) as u32
}

/// `ec_laplace_decode`.
pub(crate) fn laplace_decode(dec: &mut RangeDecoder, mut fs: u32, decay: i32) -> i32 {
    let mut val = 0i32;
    let fm = dec.decode_bin(15);
    let mut fl = 0u32;
    if fm >= fs {
        val += 1;
        fl = fs;
        fs = laplace_get_freq1(fs, decay) + LAPLACE_MINP;
        while fs > LAPLACE_MINP && fm >= fl + 2 * fs {
            fs *= 2;
            fl += fs;
            fs = (((fs - 2 * LAPLACE_MINP) as i64 * decay as i64) >> 15) as u32;
            fs += LAPLACE_MINP;
            val += 1;
        }
        if fs <= LAPLACE_MINP {
            let di = (fm - fl) >> 1;
            val += di as i32;
            fl += 2 * di * LAPLACE_MINP;
        }
        if fm < fl + fs {
            val = -val;
        } else {
            fl += fs;
        }
    }
    let fh = (fl + fs).min(32768);
    // A damaged stream can put fm past what the model allows; keep the decoder consistent.
    let fl = fl.min(fh.saturating_sub(1));
    dec.update(fl, fh, 32768);
    val
}

/// `unquant_coarse_energy`.
pub(crate) fn unquant_coarse_energy(
    start: usize,
    end: usize,
    old_ebands: &mut [f32],
    intra: bool,
    dec: &mut RangeDecoder,
    c_count: usize,
    lm: usize,
) {
    let prob_model = &E_PROB_MODEL[lm][intra as usize];
    let mut prev = [0f32; 2];
    let (coef, beta) = if intra { (0.0, BETA_INTRA) } else { (PRED_COEF[lm], BETA_COEF[lm]) };
    let budget = dec.storage as i32 * 8;
    for i in start..end {
        for c in 0..c_count {
            let tell = dec.tell();
            let qi = if budget - tell >= 15 {
                let pi = 2 * i.min(20);
                laplace_decode(dec, (prob_model[pi] as u32) << 7, (prob_model[pi + 1] as i32) << 6)
            } else if budget - tell >= 2 {
                let qi = dec.icdf(&SMALL_ENERGY_ICDF, 2) as i32;
                (qi >> 1) ^ -(qi & 1)
            } else if budget - tell >= 1 {
                -(dec.bit_logp(1) as i32)
            } else {
                -1
            };
            let q = qi as f32;
            let e = &mut old_ebands[i + c * NB_EBANDS];
            *e = e.max(-9.0);
            let tmp = coef * *e + prev[c] + q;
            *e = tmp;
            prev[c] = prev[c] + q - beta * q;
        }
    }
}

/// `unquant_fine_energy`.
pub(crate) fn unquant_fine_energy(
    start: usize,
    end: usize,
    old_ebands: &mut [f32],
    fine_quant: &[i32],
    dec: &mut RangeDecoder,
    c_count: usize,
) {
    for i in start..end {
        if fine_quant[i] <= 0 {
            continue;
        }
        for c in 0..c_count {
            let q2 = dec.bits(fine_quant[i] as u32);
            let offset = (q2 as f32 + 0.5) * (1 << (14 - fine_quant[i])) as f32 * (1.0 / 16384.0) - 0.5;
            old_ebands[i + c * NB_EBANDS] += offset;
        }
    }
}

/// `unquant_energy_finalise`.
pub(crate) fn unquant_energy_finalise(
    start: usize,
    end: usize,
    old_ebands: &mut [f32],
    fine_quant: &[i32],
    fine_priority: &[i32],
    mut bits_left: i32,
    dec: &mut RangeDecoder,
    c_count: usize,
) {
    for prio in 0..2 {
        let mut i = start;
        while i < end && bits_left >= c_count as i32 {
            if fine_quant[i] >= MAX_FINE_BITS || fine_priority[i] != prio {
                i += 1;
                continue;
            }
            for c in 0..c_count {
                let q2 = dec.bits(1);
                let offset = (q2 as f32 - 0.5) * (1 << (14 - fine_quant[i] - 1)) as f32 * (1.0 / 16384.0);
                old_ebands[i + c * NB_EBANDS] += offset;
                bits_left -= 1;
            }
            i += 1;
        }
    }
}
