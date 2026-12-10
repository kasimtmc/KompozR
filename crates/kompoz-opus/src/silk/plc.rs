//! SILK's packet-loss concealment and comfort noise (the reference decoder's `PLC.c` and `CNG.c`).

use super::channel::{
    Channel, Control, LTP_ORDER, MAX_FRAME_LENGTH, MAX_NB_SUBFR, TYPE_NO_VOICE_ACTIVITY, TYPE_VOICED,
};
use super::fixed::*;
use super::lpc::{MAX_LPC_ORDER, lpc_analysis_filter, lpc_inverse_pred_gain, nlsf2a};

const HARM_ATT_Q15: [i32; 2] = [32440, 31130];
const PLC_RAND_ATTENUATE_V_Q15: [i32; 2] = [31130, 26214];
const PLC_RAND_ATTENUATE_UV_Q15: [i32; 2] = [32440, 29491];
const RAND_BUF_SIZE: usize = 128;
const RAND_BUF_MASK: i32 = 127;
const V_PITCH_GAIN_START_MIN_Q14: i32 = 11469;
const V_PITCH_GAIN_START_MAX_Q14: i32 = 15565;
const BWE_COEF_Q16: i32 = 64881;
const PITCH_DRIFT_FAC_Q16: i32 = 655;

/// `silk_PLC_struct`.
#[derive(Clone, Default)]
pub(crate) struct Plc {
    pitch_l_q8: i32,
    ltp_coef_q14: [i16; LTP_ORDER],
    prev_lpc_q12: [i16; MAX_LPC_ORDER],
    last_frame_lost: bool,
    rand_seed: i32,
    pub(crate) rand_scale_q14: i16,
    conc_energy: i32,
    conc_energy_shift: i32,
    prev_ltp_scale_q14: i16,
    pub(crate) prev_gain_q16: [i32; 2],
    fs_khz: i32,
    nb_subfr: usize,
    subfr_length: usize,
}

impl Plc {
    pub(crate) fn reset(&mut self, frame_length: usize) {
        self.pitch_l_q8 = (frame_length as i32) << 7;
        self.prev_gain_q16 = [65536, 65536];
        self.subfr_length = 20;
        self.nb_subfr = 2;
    }
}

/// `silk_CNG_struct`.
#[derive(Clone)]
pub(crate) struct Cng {
    exc_buf_q14: [i32; MAX_FRAME_LENGTH],
    smth_nlsf_q15: [i16; MAX_LPC_ORDER],
    synth_state: [i32; MAX_LPC_ORDER],
    smth_gain_q16: i32,
    rand_seed: i32,
    fs_khz: i32,
}

impl Default for Cng {
    fn default() -> Cng {
        Cng {
            exc_buf_q14: [0; MAX_FRAME_LENGTH],
            smth_nlsf_q15: [0; MAX_LPC_ORDER],
            synth_state: [0; MAX_LPC_ORDER],
            smth_gain_q16: 0,
            rand_seed: 0,
            fs_khz: 0,
        }
    }
}

impl Cng {
    pub(crate) fn reset(&mut self, lpc_order: usize) {
        let step = i16::MAX as i32 / (lpc_order as i32 + 1);
        let mut acc = 0;
        for i in 0..lpc_order {
            acc += step;
            self.smth_nlsf_q15[i] = acc as i16;
        }
        self.smth_gain_q16 = 0;
        self.rand_seed = 3176576;
    }
}

/// LPC synthesis shared by the concealment and the comfort noise: `state[MAX_LPC_ORDER + i]` is the excitation in,
/// the filtered signal out.
#[inline]
fn lpc_synth(state: &mut [i32], i: usize, a_q12: &[i16]) -> i32 {
    let order = a_q12.len();
    let mut pred = (order >> 1) as i32;
    for j in 0..order {
        pred = smlawb(pred, state[MAX_LPC_ORDER + i - j - 1], a_q12[j] as i32);
    }
    let v = add_sat32(state[MAX_LPC_ORDER + i], lshift_sat32(pred, 4));
    state[MAX_LPC_ORDER + i] = v;
    v
}

impl Channel {
    fn plc_check_fs(&mut self) {
        if self.fs_khz != self.plc.fs_khz {
            self.plc.reset(self.frame_length);
            self.plc.fs_khz = self.fs_khz;
        }
    }

    /// `silk_PLC_update`: remembers what concealment needs from a good frame.
    pub(crate) fn plc_update(&mut self, ctrl: &Control) {
        self.plc_check_fs();
        let nb = self.nb_subfr;
        self.prev_signal_type = self.indices.signal_type as i32;
        let mut ltp_gain_q14 = 0i32;
        let plc = &mut self.plc;
        if self.indices.signal_type as i32 == TYPE_VOICED {
            let mut j = 0;
            while j * self.subfr_length < ctrl.pitch_l[nb - 1].max(0) as usize {
                if j == nb {
                    break;
                }
                let base = (nb - 1 - j) * LTP_ORDER;
                let temp: i32 = ctrl.ltp_coef_q14[base..base + LTP_ORDER].iter().map(|&v| v as i32).sum();
                if temp > ltp_gain_q14 {
                    ltp_gain_q14 = temp;
                    plc.ltp_coef_q14.copy_from_slice(&ctrl.ltp_coef_q14[base..base + LTP_ORDER]);
                    plc.pitch_l_q8 = ctrl.pitch_l[nb - 1 - j] << 8;
                }
                j += 1;
            }
            plc.ltp_coef_q14 = [0; LTP_ORDER];
            plc.ltp_coef_q14[LTP_ORDER / 2] = ltp_gain_q14 as i16;
            if ltp_gain_q14 < V_PITCH_GAIN_START_MIN_Q14 {
                let scale_q10 = (V_PITCH_GAIN_START_MIN_Q14 << 10) / ltp_gain_q14.max(1);
                for c in plc.ltp_coef_q14.iter_mut() {
                    *c = (smulbb(*c as i32, scale_q10) >> 10) as i16;
                }
            } else if ltp_gain_q14 > V_PITCH_GAIN_START_MAX_Q14 {
                let scale_q14 = (V_PITCH_GAIN_START_MAX_Q14 << 14) / ltp_gain_q14.max(1);
                for c in plc.ltp_coef_q14.iter_mut() {
                    *c = (smulbb(*c as i32, scale_q14) >> 14) as i16;
                }
            }
        } else {
            plc.pitch_l_q8 = (self.fs_khz * 18) << 8;
            plc.ltp_coef_q14 = [0; LTP_ORDER];
        }
        plc.prev_lpc_q12[..self.lpc_order].copy_from_slice(&ctrl.pred_coef_q12[1][..self.lpc_order]);
        plc.prev_ltp_scale_q14 = ctrl.ltp_scale_q14 as i16;
        plc.prev_gain_q16.copy_from_slice(&ctrl.gains_q16[nb - 2..nb]);
        plc.subfr_length = self.subfr_length;
        plc.nb_subfr = nb;
    }

    /// `silk_PLC_conceal` (and the loss count of `silk_PLC`): a frame extrapolated from the last ones.
    pub(crate) fn plc_conceal(&mut self, ctrl: &mut Control, frame: &mut [i16]) {
        self.plc_check_fs();
        let order = self.lpc_order;
        let ltp_mem = self.ltp_mem_length;
        let frame_length = self.frame_length;
        let sub = self.subfr_length;
        let mut s_ltp_q14 = [0i32; 2 * MAX_FRAME_LENGTH + MAX_FRAME_LENGTH];
        let mut s_ltp = [0i16; MAX_FRAME_LENGTH + MAX_FRAME_LENGTH];
        let prev_gain_q10 = [self.plc.prev_gain_q16[0] >> 6, self.plc.prev_gain_q16[1] >> 6];
        if self.first_frame_after_reset {
            self.plc.prev_lpc_q12 = [0; MAX_LPC_ORDER];
        }
        // Energies of the last two subframes' excitation.
        let mut exc_buf = [0i16; 2 * MAX_FRAME_LENGTH / 4];
        for k in 0..2 {
            for i in 0..sub {
                let ix = i + (k + self.nb_subfr - 2) * sub;
                exc_buf[k * sub + i] = sat16(smulww(self.exc_q14[ix], prev_gain_q10[k]) >> 8) as i16;
            }
        }
        let (energy1, shift1) = sum_sqr_shift(&exc_buf[..sub]);
        let (energy2, shift2) = sum_sqr_shift(&exc_buf[sub..2 * sub]);
        let rand_off = if (energy1 >> shift2) < (energy2 >> shift1) {
            ((self.plc.nb_subfr as isize - 1) * self.plc.subfr_length as isize - RAND_BUF_SIZE as isize).max(0) as usize
        } else {
            (self.plc.nb_subfr as isize * self.plc.subfr_length as isize - RAND_BUF_SIZE as isize).max(0) as usize
        };
        let mut b_q14 = self.plc.ltp_coef_q14;
        let mut rand_scale_q14 = self.plc.rand_scale_q14 as i32;
        let att = (self.loss_cnt as usize).min(1);
        let harm_gain_q15 = HARM_ATT_Q15[att];
        let mut rand_gain_q15 = if self.prev_signal_type == TYPE_VOICED {
            PLC_RAND_ATTENUATE_V_Q15[att]
        } else {
            PLC_RAND_ATTENUATE_UV_Q15[att]
        };
        bwexpander(&mut self.plc.prev_lpc_q12[..order], BWE_COEF_Q16);
        let a_q12 = self.plc.prev_lpc_q12;
        if self.loss_cnt == 0 {
            rand_scale_q14 = 1 << 14;
            if self.prev_signal_type == TYPE_VOICED {
                for &b in b_q14.iter() {
                    rand_scale_q14 -= b as i32;
                }
                rand_scale_q14 = (rand_scale_q14 as i16).max(3277) as i32;
                rand_scale_q14 = (smulbb(rand_scale_q14, self.plc.prev_ltp_scale_q14 as i32) >> 14) as i16 as i32;
            } else {
                let inv_gain_q30 = lpc_inverse_pred_gain(&self.plc.prev_lpc_q12[..order]);
                let mut down_scale_q30 = ((1i32 << 30) >> 3).min(inv_gain_q30);
                down_scale_q30 = ((1i32 << 30) >> 8).max(down_scale_q30);
                down_scale_q30 <<= 3;
                rand_gain_q15 = smulwb(down_scale_q30, rand_gain_q15) >> 14;
            }
        }
        let mut rand_seed = self.plc.rand_seed;
        let mut lag = rshift_round(self.plc.pitch_l_q8, 8).max(0) as usize;
        let mut s_ltp_buf_idx = ltp_mem;
        // Rewhiten the LTP state.
        let idx = (ltp_mem as isize - lag as isize - order as isize - 2).max(0) as usize;
        lpc_analysis_filter(&mut s_ltp[idx..], &self.out_buf[idx..], &a_q12[..order], ltp_mem - idx);
        let mut inv_gain_q30 = inverse32_varq(self.plc.prev_gain_q16[1], 46);
        inv_gain_q30 = inv_gain_q30.min(i32::MAX >> 1);
        for i in idx + order..ltp_mem {
            s_ltp_q14[i] = smulwb(inv_gain_q30, s_ltp[i] as i32);
        }
        // LTP synthesis.
        for _ in 0..self.nb_subfr {
            for _ in 0..sub {
                let p = (s_ltp_buf_idx + 2).wrapping_sub(lag);
                let mut ltp_pred_q12 = 2i32;
                for (j, &bj) in b_q14.iter().enumerate() {
                    let v = p.checked_sub(j).and_then(|ix| s_ltp_q14.get(ix)).copied().unwrap_or(0);
                    ltp_pred_q12 = smlawb(ltp_pred_q12, v, bj as i32);
                }
                rand_seed = silk_rand(rand_seed);
                let ridx = ((rand_seed >> 25) & RAND_BUF_MASK) as usize;
                let r = self.exc_q14.get(rand_off + ridx).copied().unwrap_or(0);
                s_ltp_q14[s_ltp_buf_idx] = smlawb(ltp_pred_q12, r, rand_scale_q14).wrapping_shl(2);
                s_ltp_buf_idx += 1;
            }
            for b in b_q14.iter_mut() {
                *b = (smulbb(harm_gain_q15, *b as i32) >> 15) as i16;
            }
            rand_scale_q14 = smulbb(rand_scale_q14, rand_gain_q15) >> 15;
            self.plc.pitch_l_q8 = smlawb(self.plc.pitch_l_q8, self.plc.pitch_l_q8, PITCH_DRIFT_FAC_Q16);
            self.plc.pitch_l_q8 = self.plc.pitch_l_q8.min((18 * self.fs_khz) << 8);
            lag = rshift_round(self.plc.pitch_l_q8, 8).max(0) as usize;
        }
        // LPC synthesis.
        let base = ltp_mem - MAX_LPC_ORDER;
        s_ltp_q14[base..ltp_mem].copy_from_slice(&self.slpc_q14_buf);
        let state = &mut s_ltp_q14[base..];
        for i in 0..frame_length {
            let v = lpc_synth(state, i, &a_q12[..order]);
            frame[i] = sat16(rshift_round(smulww(v, prev_gain_q10[1]), 8)) as i16;
        }
        self.slpc_q14_buf.copy_from_slice(&state[frame_length..frame_length + MAX_LPC_ORDER]);
        self.plc.rand_seed = rand_seed;
        self.plc.rand_scale_q14 = rand_scale_q14 as i16;
        // The reduced LTP gains carry over to the next lost frame (libopus reduces them in place).
        self.plc.ltp_coef_q14 = b_q14;
        for p in ctrl.pitch_l.iter_mut() {
            *p = lag as i32;
        }
        self.loss_cnt += 1;
    }

    /// `silk_PLC_glue_frames`: fades a good frame in after concealed ones.
    pub(crate) fn plc_glue_frames(&mut self, frame: &mut [i16]) {
        let length = frame.len() as i32;
        let plc = &mut self.plc;
        if self.loss_cnt != 0 {
            (plc.conc_energy, plc.conc_energy_shift) = sum_sqr_shift(frame);
            plc.last_frame_lost = true;
        } else {
            if plc.last_frame_lost {
                let (mut energy, energy_shift) = sum_sqr_shift(frame);
                if energy_shift > plc.conc_energy_shift {
                    plc.conc_energy >>= energy_shift - plc.conc_energy_shift;
                } else if energy_shift < plc.conc_energy_shift {
                    energy >>= plc.conc_energy_shift - energy_shift;
                }
                // libopus (1.6) fades in only at 8 and 12 kHz; at 16 kHz the decoded frame follows as it is.
                if energy > plc.conc_energy && self.fs_khz != 16 {
                    let lz = clz32(plc.conc_energy) - 1;
                    plc.conc_energy = plc.conc_energy.wrapping_shl(lz as u32);
                    energy >>= (24 - lz).max(0);
                    let frac_q24 = plc.conc_energy / energy.max(1);
                    let mut gain_q16 = sqrt_approx(frac_q24) << 4;
                    let mut slope_q16 = ((1i32 << 16) - gain_q16) / length;
                    slope_q16 <<= 2;
                    for s in frame.iter_mut() {
                        *s = smulwb(gain_q16, *s as i32) as i16;
                        gain_q16 += slope_q16;
                        if gain_q16 > 1 << 16 {
                            break;
                        }
                    }
                }
            }
            plc.last_frame_lost = false;
        }
    }

    /// `silk_CNG`: updates the comfort noise estimate, and adds it to a concealed frame.
    pub(crate) fn cng_apply(&mut self, ctrl: &Control, frame: &mut [i16]) {
        let order = self.lpc_order;
        if self.fs_khz != self.cng.fs_khz {
            self.cng.reset(order);
            self.cng.fs_khz = self.fs_khz;
        }
        let cng = &mut self.cng;
        let sub = self.subfr_length;
        if self.loss_cnt == 0 && self.prev_signal_type == TYPE_NO_VOICE_ACTIVITY {
            for i in 0..order {
                cng.smth_nlsf_q15[i] = (cng.smth_nlsf_q15[i] as i32
                    + smulwb(self.prev_nlsf_q15[i] as i32 - cng.smth_nlsf_q15[i] as i32, 16348))
                    as i16;
            }
            let mut max_gain_q16 = 0;
            let mut subfr = 0;
            for i in 0..self.nb_subfr {
                if ctrl.gains_q16[i] > max_gain_q16 {
                    max_gain_q16 = ctrl.gains_q16[i];
                    subfr = i;
                }
            }
            cng.exc_buf_q14.copy_within(0..(self.nb_subfr - 1) * sub, sub);
            cng.exc_buf_q14[..sub].copy_from_slice(&self.exc_q14[subfr * sub..(subfr + 1) * sub]);
            for i in 0..self.nb_subfr {
                cng.smth_gain_q16 = cng.smth_gain_q16.wrapping_add(smulwb(ctrl.gains_q16[i] - cng.smth_gain_q16, 4634));
                if smulww(cng.smth_gain_q16, 46396) > ctrl.gains_q16[i] {
                    cng.smth_gain_q16 = ctrl.gains_q16[i];
                }
            }
        }
        if self.loss_cnt != 0 {
            let length = frame.len();
            let mut sig = [0i32; MAX_FRAME_LENGTH + MAX_LPC_ORDER];
            let mut gain_q16 = smulww(self.plc.rand_scale_q14 as i32, self.plc.prev_gain_q16[1]);
            if gain_q16 >= (1 << 21) || cng.smth_gain_q16 > (1 << 23) {
                gain_q16 = smultt(gain_q16, gain_q16);
                gain_q16 = smultt(cng.smth_gain_q16, cng.smth_gain_q16).wrapping_sub(gain_q16.wrapping_shl(5));
                gain_q16 = sqrt_approx(gain_q16).wrapping_shl(16);
            } else {
                gain_q16 = smulww(gain_q16, gain_q16);
                gain_q16 = smulww(cng.smth_gain_q16, cng.smth_gain_q16).wrapping_sub(gain_q16.wrapping_shl(5));
                gain_q16 = sqrt_approx(gain_q16).wrapping_shl(8);
            }
            let gain_q10 = gain_q16 >> 6;
            // Excitation.
            let mut exc_mask = 255usize;
            while exc_mask > length {
                exc_mask >>= 1;
            }
            let mut seed = cng.rand_seed;
            for i in 0..length {
                seed = silk_rand(seed);
                let idx = ((seed >> 24) as usize) & exc_mask;
                sig[MAX_LPC_ORDER + i] = cng.exc_buf_q14[idx];
            }
            cng.rand_seed = seed;
            let mut a_q12 = [0i16; MAX_LPC_ORDER];
            nlsf2a(&mut a_q12[..order], &cng.smth_nlsf_q15[..order]);
            sig[..MAX_LPC_ORDER].copy_from_slice(&cng.synth_state);
            for i in 0..length {
                let v = lpc_synth(&mut sig, i, &a_q12[..order]);
                let add = sat16(rshift_round(smulww(v, gain_q10), 8));
                frame[i] = (frame[i] as i32 + add).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            }
            cng.synth_state.copy_from_slice(&sig[length..length + MAX_LPC_ORDER]);
        } else {
            cng.synth_state[..order].fill(0);
        }
    }
}

#[allow(dead_code)]
const _: () = assert!(MAX_NB_SUBFR == 4);
