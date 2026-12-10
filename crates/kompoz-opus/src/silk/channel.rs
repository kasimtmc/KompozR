//! One SILK channel's decoder (RFC 6716 4.2.7 to 4.2.8): side information, excitation, the LTP and LPC synthesis.

use super::fixed::*;
use super::lpc::{lpc_analysis_filter, nlsf2a, nlsf_decode, nlsf_unpack, MAX_LPC_ORDER};
use super::plc::{Cng, Plc};
use super::resampler::Resampler;
use super::tables::*;
use super::tables_gen::*;
use crate::range::RangeDecoder;

pub(crate) const MAX_NB_SUBFR: usize = 4;
pub(crate) const MAX_FRAME_LENGTH: usize = 320;
pub(crate) const LTP_ORDER: usize = 5;
const MAX_LTP_MEM: usize = 320;
pub(crate) const TYPE_NO_VOICE_ACTIVITY: i32 = 0;
pub(crate) const TYPE_VOICED: i32 = 2;

/// How a frame's side information is coded relative to the previous frame.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CondCoding {
    Independently,
    IndependentlyNoLtpScaling,
    Conditionally,
}

/// The decoding mode of a SILK frame (`lostFlag` of the reference).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LostFlag {
    Normal,
    Lost,
    Lbrr,
}

#[derive(Clone, Default)]
pub(crate) struct Indices {
    pub(crate) gains_indices: [i8; MAX_NB_SUBFR],
    pub(crate) ltp_index: [i8; MAX_NB_SUBFR],
    pub(crate) nlsf_indices: [i8; MAX_LPC_ORDER + 1],
    pub(crate) lag_index: i16,
    pub(crate) contour_index: i8,
    pub(crate) signal_type: i8,
    pub(crate) quant_offset_type: i8,
    pub(crate) nlsf_interp_coef_q2: i8,
    pub(crate) per_index: i8,
    pub(crate) ltp_scale_index: i8,
    pub(crate) seed: i8,
}

/// The decoded parameters of one frame (`silk_decoder_control`).
#[derive(Clone, Default)]
pub(crate) struct Control {
    pub(crate) pitch_l: [i32; MAX_NB_SUBFR],
    pub(crate) gains_q16: [i32; MAX_NB_SUBFR],
    pub(crate) pred_coef_q12: [[i16; MAX_LPC_ORDER]; 2],
    pub(crate) ltp_coef_q14: [i16; LTP_ORDER * MAX_NB_SUBFR],
    pub(crate) ltp_scale_q14: i32,
}

/// `silk_decoder_state`.
#[derive(Clone)]
pub(crate) struct Channel {
    pub(crate) prev_gain_q16: i32,
    pub(crate) exc_q14: [i32; MAX_FRAME_LENGTH],
    pub(crate) slpc_q14_buf: [i32; MAX_LPC_ORDER],
    pub(crate) out_buf: [i16; MAX_FRAME_LENGTH + 2 * MAX_FRAME_LENGTH],
    pub(crate) lag_prev: i32,
    pub(crate) last_gain_index: i8,
    pub(crate) fs_khz: i32,
    pub(crate) fs_api_hz: i32,
    pub(crate) nb_subfr: usize,
    pub(crate) frame_length: usize,
    pub(crate) subfr_length: usize,
    pub(crate) ltp_mem_length: usize,
    pub(crate) lpc_order: usize,
    pub(crate) prev_nlsf_q15: [i16; MAX_LPC_ORDER],
    pub(crate) first_frame_after_reset: bool,
    pitch_lag_low_bits_icdf: &'static [u8],
    pitch_contour_icdf: &'static [u8],
    pub(crate) n_frames_decoded: usize,
    pub(crate) n_frames_per_packet: usize,
    ec_prev_signal_type: i32,
    ec_prev_lag_index: i16,
    pub(crate) vad_flags: [bool; 3],
    pub(crate) lbrr_flag: bool,
    pub(crate) lbrr_flags: [bool; 3],
    pub(crate) resampler: Resampler,
    nlsf_cb: &'static NlsfCodebook,
    pub(crate) indices: Indices,
    pub(crate) cng: Cng,
    pub(crate) loss_cnt: i32,
    pub(crate) prev_signal_type: i32,
    pub(crate) plc: Plc,
}

impl Channel {
    pub(crate) fn new() -> Channel {
        let mut c = Channel {
            prev_gain_q16: 65536,
            exc_q14: [0; MAX_FRAME_LENGTH],
            slpc_q14_buf: [0; MAX_LPC_ORDER],
            out_buf: [0; 3 * MAX_FRAME_LENGTH],
            lag_prev: 0,
            last_gain_index: 0,
            fs_khz: 0,
            fs_api_hz: 0,
            nb_subfr: 0,
            frame_length: 0,
            subfr_length: 0,
            ltp_mem_length: 0,
            lpc_order: 0,
            prev_nlsf_q15: [0; MAX_LPC_ORDER],
            first_frame_after_reset: true,
            pitch_lag_low_bits_icdf: &UNIFORM8_ICDF,
            pitch_contour_icdf: &PITCH_CONTOUR_ICDF,
            n_frames_decoded: 0,
            n_frames_per_packet: 0,
            ec_prev_signal_type: 0,
            ec_prev_lag_index: 0,
            vad_flags: [false; 3],
            lbrr_flag: false,
            lbrr_flags: [false; 3],
            resampler: Resampler::new(16000, 48000),
            nlsf_cb: &NLSF_CB_NB_MB,
            indices: Indices::default(),
            cng: Cng::default(),
            loss_cnt: 0,
            prev_signal_type: 0,
            plc: Plc::default(),
        };
        c.cng.reset(c.lpc_order);
        c.plc.reset(c.frame_length);
        c
    }

    /// `silk_decoder_set_fs`.
    pub(crate) fn set_fs(&mut self, fs_khz: i32, fs_api_hz: i32) {
        self.subfr_length = 5 * fs_khz as usize;
        let frame_length = self.nb_subfr * self.subfr_length;
        if self.fs_khz != fs_khz || self.fs_api_hz != fs_api_hz {
            self.resampler = Resampler::new(fs_khz * 1000, fs_api_hz);
            self.fs_api_hz = fs_api_hz;
        }
        if self.fs_khz != fs_khz || frame_length != self.frame_length {
            self.pitch_contour_icdf = match (fs_khz == 8, self.nb_subfr == MAX_NB_SUBFR) {
                (true, true) => &PITCH_CONTOUR_NB_ICDF,
                (true, false) => &PITCH_CONTOUR_10MS_NB_ICDF,
                (false, true) => &PITCH_CONTOUR_ICDF,
                (false, false) => &PITCH_CONTOUR_10MS_ICDF,
            };
            if self.fs_khz != fs_khz {
                self.ltp_mem_length = 20 * fs_khz as usize;
                if fs_khz == 8 || fs_khz == 12 {
                    self.lpc_order = 10;
                    self.nlsf_cb = &NLSF_CB_NB_MB;
                } else {
                    self.lpc_order = 16;
                    self.nlsf_cb = &NLSF_CB_WB;
                }
                self.pitch_lag_low_bits_icdf = match fs_khz {
                    16 => &UNIFORM8_ICDF,
                    12 => &UNIFORM6_ICDF,
                    _ => &UNIFORM4_ICDF,
                };
                self.first_frame_after_reset = true;
                self.lag_prev = 100;
                self.last_gain_index = 10;
                self.prev_signal_type = TYPE_NO_VOICE_ACTIVITY;
                self.out_buf = [0; 3 * MAX_FRAME_LENGTH];
                self.slpc_q14_buf = [0; MAX_LPC_ORDER];
            }
            self.fs_khz = fs_khz;
            self.frame_length = frame_length;
        }
    }

    /// `silk_decode_indices`.
    pub(crate) fn decode_indices(
        &mut self,
        dec: &mut RangeDecoder,
        frame_index: usize,
        decode_lbrr: bool,
        cond: CondCoding,
    ) {
        let ix = if decode_lbrr || self.vad_flags[frame_index] {
            dec.icdf(&TYPE_OFFSET_VAD_ICDF, 8) + 2
        } else {
            dec.icdf(&TYPE_OFFSET_NO_VAD_ICDF, 8)
        };
        let ind = &mut self.indices;
        ind.signal_type = (ix >> 1) as i8;
        ind.quant_offset_type = (ix & 1) as i8;
        // Gains.
        if cond == CondCoding::Conditionally {
            ind.gains_indices[0] = dec.icdf(&DELTA_GAIN_ICDF, 8) as i8;
        } else {
            let msb = dec.icdf(&GAIN_ICDF[ind.signal_type as usize], 8) as i32;
            ind.gains_indices[0] = ((msb << 3) + dec.icdf(&UNIFORM8_ICDF, 8) as i32) as i8;
        }
        for i in 1..self.nb_subfr {
            ind.gains_indices[i] = dec.icdf(&DELTA_GAIN_ICDF, 8) as i8;
        }
        // NLSFs.
        let cb = self.nlsf_cb;
        let n_vectors = 32;
        ind.nlsf_indices[0] = dec.icdf(&cb.cb1_icdf[(ind.signal_type as usize >> 1) * n_vectors..], 8) as i8;
        let mut ec_ix = [0i16; MAX_LPC_ORDER];
        let mut pred_q8 = [0u8; MAX_LPC_ORDER];
        nlsf_unpack(&mut ec_ix, &mut pred_q8, cb, ind.nlsf_indices[0] as usize);
        for i in 0..cb.order {
            let mut ix = dec.icdf(&cb.ec_icdf[ec_ix[i] as usize..], 8) as i32;
            if ix == 0 {
                ix -= dec.icdf(&NLSF_EXT_ICDF, 8) as i32;
            } else if ix == 8 {
                ix += dec.icdf(&NLSF_EXT_ICDF, 8) as i32;
            }
            ind.nlsf_indices[i + 1] = (ix - 4) as i8;
        }
        ind.nlsf_interp_coef_q2 =
            if self.nb_subfr == MAX_NB_SUBFR { dec.icdf(&NLSF_INTERPOLATION_FACTOR_ICDF, 8) as i8 } else { 4 };
        if ind.signal_type as i32 == TYPE_VOICED {
            let mut absolute = true;
            if cond == CondCoding::Conditionally && self.ec_prev_signal_type == TYPE_VOICED {
                let delta = dec.icdf(&PITCH_DELTA_ICDF, 8) as i32;
                if delta > 0 {
                    ind.lag_index = (self.ec_prev_lag_index as i32 + delta - 9) as i16;
                    absolute = false;
                }
            }
            if absolute {
                ind.lag_index = (dec.icdf(&PITCH_LAG_ICDF, 8) as i32 * (self.fs_khz >> 1)) as i16;
                ind.lag_index += dec.icdf(self.pitch_lag_low_bits_icdf, 8) as i16;
            }
            self.ec_prev_lag_index = ind.lag_index;
            ind.contour_index = dec.icdf(self.pitch_contour_icdf, 8) as i8;
            ind.per_index = dec.icdf(&LTP_PER_INDEX_ICDF, 8) as i8;
            let (_, icdf) = ltp_vq(ind.per_index as usize);
            for k in 0..self.nb_subfr {
                ind.ltp_index[k] = dec.icdf(icdf, 8) as i8;
            }
            ind.ltp_scale_index =
                if cond == CondCoding::Independently { dec.icdf(&LTPSCALE_ICDF, 8) as i8 } else { 0 };
        }
        self.ec_prev_signal_type = ind.signal_type as i32;
        ind.seed = dec.icdf(&UNIFORM4_ICDF, 8) as i8;
    }

    /// `silk_decode_parameters`.
    fn decode_parameters(&mut self, ctrl: &mut Control, cond: CondCoding) {
        // Gains.
        let mut prev = self.last_gain_index as i32;
        for k in 0..self.nb_subfr {
            let ind = self.indices.gains_indices[k] as i32;
            if k == 0 && cond != CondCoding::Conditionally {
                prev = ind.max(prev - 16);
            } else {
                let ind_tmp = ind - 4;
                let threshold = 2 * 36 - 64 + prev;
                if ind_tmp > threshold {
                    prev += (ind_tmp << 1) - threshold;
                } else {
                    prev += ind_tmp;
                }
            }
            prev = prev.clamp(0, 63);
            ctrl.gains_q16[k] = log2lin((smulwb(1907825, prev) + 2090).min(3967));
        }
        self.last_gain_index = prev as i8;
        // NLSFs to LPC.
        let order = self.lpc_order;
        let mut nlsf_q15 = [0i16; MAX_LPC_ORDER];
        nlsf_decode(&mut nlsf_q15, &self.indices.nlsf_indices, self.nlsf_cb);
        nlsf2a(&mut ctrl.pred_coef_q12[1][..order], &nlsf_q15[..order]);
        if self.first_frame_after_reset {
            self.indices.nlsf_interp_coef_q2 = 4;
        }
        if self.indices.nlsf_interp_coef_q2 < 4 {
            let mut nlsf0 = [0i16; MAX_LPC_ORDER];
            for i in 0..order {
                nlsf0[i] = (self.prev_nlsf_q15[i] as i32
                    + ((self.indices.nlsf_interp_coef_q2 as i32 * (nlsf_q15[i] as i32 - self.prev_nlsf_q15[i] as i32))
                        >> 2)) as i16;
            }
            nlsf2a(&mut ctrl.pred_coef_q12[0][..order], &nlsf0[..order]);
        } else {
            ctrl.pred_coef_q12[0] = ctrl.pred_coef_q12[1];
        }
        self.prev_nlsf_q15[..order].copy_from_slice(&nlsf_q15[..order]);
        if self.loss_cnt != 0 {
            bwexpander(&mut ctrl.pred_coef_q12[0][..order], 63570);
            bwexpander(&mut ctrl.pred_coef_q12[1][..order], 63570);
        }
        if self.indices.signal_type as i32 == TYPE_VOICED {
            decode_pitch(
                self.indices.lag_index as i32,
                self.indices.contour_index as usize,
                &mut ctrl.pitch_l,
                self.fs_khz,
                self.nb_subfr,
            );
            let (cbk, _) = ltp_vq(self.indices.per_index as usize);
            for k in 0..self.nb_subfr {
                let ix = (self.indices.ltp_index[k] as usize).min(cbk.len() - 1);
                for i in 0..LTP_ORDER {
                    ctrl.ltp_coef_q14[k * LTP_ORDER + i] = ((cbk[ix][i] as i32) << 7) as i16;
                }
            }
            ctrl.ltp_scale_q14 = LTP_SCALES_Q14[self.indices.ltp_scale_index as usize];
        } else {
            ctrl.pitch_l = [0; MAX_NB_SUBFR];
            ctrl.ltp_coef_q14 = [0; LTP_ORDER * MAX_NB_SUBFR];
            self.indices.per_index = 0;
            ctrl.ltp_scale_q14 = 0;
        }
    }

    /// `silk_decode_core`: excitation, long- and short-term synthesis.
    fn decode_core(&mut self, ctrl: &mut Control, xq: &mut [i16], pulses: &[i16]) {
        let mut s_ltp = [0i16; MAX_LTP_MEM];
        let mut s_ltp_q15 = [0i32; MAX_LTP_MEM + MAX_FRAME_LENGTH];
        let mut res_q14 = [0i32; MAX_FRAME_LENGTH / 4 * 2];
        let mut s_lpc_q14 = [0i32; MAX_FRAME_LENGTH / 4 * 2 + MAX_LPC_ORDER];
        let sig = self.indices.signal_type as usize;
        let offset_q10 = QUANTIZATION_OFFSETS_Q10[sig >> 1][self.indices.quant_offset_type as usize];
        let nlsf_interpolation_flag = self.indices.nlsf_interp_coef_q2 < 4;
        let mut rand_seed = self.indices.seed as i32;
        for i in 0..self.frame_length {
            rand_seed = silk_rand(rand_seed);
            let mut e = (pulses[i] as i32) << 14;
            if e > 0 {
                e -= 80 << 4;
            } else if e < 0 {
                e += 80 << 4;
            }
            e += offset_q10 << 4;
            if rand_seed < 0 {
                e = -e;
            }
            self.exc_q14[i] = e;
            rand_seed = rand_seed.wrapping_add(pulses[i] as i32);
        }
        s_lpc_q14[..MAX_LPC_ORDER].copy_from_slice(&self.slpc_q14_buf);
        let order = self.lpc_order;
        let sub = self.subfr_length;
        let mut s_ltp_buf_idx = self.ltp_mem_length;
        let mut lag = 0usize;
        for k in 0..self.nb_subfr {
            let a_q12: [i16; MAX_LPC_ORDER] = ctrl.pred_coef_q12[k >> 1];
            let mut signal_type = self.indices.signal_type as i32;
            let gain_q10 = ctrl.gains_q16[k] >> 6;
            let mut inv_gain_q31 = inverse32_varq(ctrl.gains_q16[k], 47);
            let gain_adj_q16 = if ctrl.gains_q16[k] != self.prev_gain_q16 {
                let adj = div32_varq(self.prev_gain_q16, ctrl.gains_q16[k], 16);
                for v in s_lpc_q14[..MAX_LPC_ORDER].iter_mut() {
                    *v = smulww(adj, *v);
                }
                adj
            } else {
                1 << 16
            };
            self.prev_gain_q16 = ctrl.gains_q16[k];
            if self.loss_cnt != 0
                && self.prev_signal_type == TYPE_VOICED
                && self.indices.signal_type as i32 != TYPE_VOICED
                && k < MAX_NB_SUBFR / 2
            {
                let b = &mut ctrl.ltp_coef_q14[k * LTP_ORDER..(k + 1) * LTP_ORDER];
                b.fill(0);
                b[LTP_ORDER / 2] = 4096;
                signal_type = TYPE_VOICED;
                ctrl.pitch_l[k] = self.lag_prev;
            }
            if signal_type == TYPE_VOICED {
                lag = ctrl.pitch_l[k].max(0) as usize;
                if k == 0 || (k == 2 && nlsf_interpolation_flag) {
                    // Re-whitening.
                    let start_idx = (self.ltp_mem_length as isize - lag as isize - order as isize - 2).max(0) as usize;
                    if k == 2 {
                        self.out_buf[self.ltp_mem_length..self.ltp_mem_length + 2 * sub]
                            .copy_from_slice(&xq[..2 * sub]);
                    }
                    lpc_analysis_filter(
                        &mut s_ltp[start_idx..],
                        &self.out_buf[start_idx + k * sub..],
                        &a_q12[..order],
                        self.ltp_mem_length - start_idx,
                    );
                    if k == 0 {
                        inv_gain_q31 = smulwb(inv_gain_q31, ctrl.ltp_scale_q14) << 2;
                    }
                    for i in 0..(lag + LTP_ORDER / 2).min(s_ltp_buf_idx) {
                        s_ltp_q15[s_ltp_buf_idx - i - 1] =
                            smulwb(inv_gain_q31, s_ltp[self.ltp_mem_length - i - 1] as i32);
                    }
                } else if gain_adj_q16 != 1 << 16 {
                    for i in 0..(lag + LTP_ORDER / 2).min(s_ltp_buf_idx) {
                        let v = &mut s_ltp_q15[s_ltp_buf_idx - i - 1];
                        *v = smulww(gain_adj_q16, *v);
                    }
                }
            }
            let exc = &self.exc_q14[k * sub..(k + 1) * sub];
            let res: &[i32] = if signal_type == TYPE_VOICED {
                let b = &ctrl.ltp_coef_q14[k * LTP_ORDER..(k + 1) * LTP_ORDER];
                for i in 0..sub {
                    // pred_lag_ptr = s_ltp_buf_idx - lag + 2 (+ i, as s_ltp_buf_idx grows)
                    let p = (s_ltp_buf_idx + 2).wrapping_sub(lag);
                    let mut ltp_pred_q13 = 2i32;
                    for (j, &bj) in b.iter().enumerate() {
                        let v = p.checked_sub(j).and_then(|ix| s_ltp_q15.get(ix)).copied().unwrap_or(0);
                        ltp_pred_q13 = smlawb(ltp_pred_q13, v, bj as i32);
                    }
                    res_q14[i] = exc[i].wrapping_add(ltp_pred_q13.wrapping_shl(1));
                    s_ltp_q15[s_ltp_buf_idx] = res_q14[i].wrapping_shl(1);
                    s_ltp_buf_idx += 1;
                }
                &res_q14[..sub]
            } else {
                exc
            };
            for i in 0..sub {
                let mut lpc_pred_q10 = (order >> 1) as i32;
                for j in 0..order {
                    lpc_pred_q10 = smlawb(lpc_pred_q10, s_lpc_q14[MAX_LPC_ORDER + i - j - 1], a_q12[j] as i32);
                }
                let v = add_sat32(res[i], lshift_sat32(lpc_pred_q10, 4));
                s_lpc_q14[MAX_LPC_ORDER + i] = v;
                xq[k * sub + i] = sat16(rshift_round(smulww(v, gain_q10), 8)) as i16;
            }
            s_lpc_q14.copy_within(sub..sub + MAX_LPC_ORDER, 0);
        }
        self.slpc_q14_buf.copy_from_slice(&s_lpc_q14[..MAX_LPC_ORDER]);
    }

    /// `silk_decode_frame`: one 10 or 20 ms frame into `out` (`frame_length` samples).
    pub(crate) fn decode_frame(
        &mut self,
        dec: &mut RangeDecoder,
        out: &mut [i16],
        lost: LostFlag,
        cond: CondCoding,
    ) -> usize {
        let l = self.frame_length;
        let mut ctrl = Control::default();
        if lost == LostFlag::Normal || (lost == LostFlag::Lbrr && self.lbrr_flags[self.n_frames_decoded]) {
            let mut pulses = [0i16; MAX_FRAME_LENGTH];
            self.decode_indices(dec, self.n_frames_decoded, lost == LostFlag::Lbrr, cond);
            decode_pulses(
                dec,
                &mut pulses,
                self.indices.signal_type as i32,
                self.indices.quant_offset_type as i32,
                self.frame_length,
            );
            self.decode_parameters(&mut ctrl, cond);
            self.decode_core(&mut ctrl, &mut out[..l], &pulses);
            let mv_len = self.ltp_mem_length - l;
            self.out_buf.copy_within(l..l + mv_len, 0);
            self.out_buf[mv_len..mv_len + l].copy_from_slice(&out[..l]);
            self.plc_update(&ctrl);
            self.loss_cnt = 0;
            self.prev_signal_type = self.indices.signal_type as i32;
            self.first_frame_after_reset = false;
        } else {
            self.plc_conceal(&mut ctrl, &mut out[..l]);
            let mv_len = self.ltp_mem_length - l;
            self.out_buf.copy_within(l..l + mv_len, 0);
            self.out_buf[mv_len..mv_len + l].copy_from_slice(&out[..l]);
        }
        self.cng_apply(&ctrl, &mut out[..l]);
        self.plc_glue_frames(&mut out[..l]);
        self.lag_prev = ctrl.pitch_l[self.nb_subfr - 1];
        l
    }
}

/// `silk_decode_pitch`.
fn decode_pitch(lag_index: i32, contour_index: usize, pitch_lags: &mut [i32; 4], fs_khz: i32, nb_subfr: usize) {
    let min_lag = 2 * fs_khz;
    let max_lag = 18 * fs_khz;
    let lag = min_lag + lag_index;
    for k in 0..nb_subfr {
        let off = if fs_khz == 8 {
            if nb_subfr == MAX_NB_SUBFR {
                CB_LAGS_STAGE2[k][contour_index.min(10)]
            } else {
                CB_LAGS_STAGE2_10MS[k][contour_index.min(2)]
            }
        } else if nb_subfr == MAX_NB_SUBFR {
            CB_LAGS_STAGE3[k][contour_index.min(33)]
        } else {
            CB_LAGS_STAGE3_10MS[k][contour_index.min(11)]
        };
        pitch_lags[k] = limit(lag + off as i32, min_lag, max_lag);
    }
}

fn decode_split(dec: &mut RangeDecoder, p: i32, table: &[u8]) -> (i16, i16) {
    if p > 0 {
        let c1 = dec.icdf(&table[SHELL_CODE_TABLE_OFFSETS[p as usize]..], 8) as i32;
        (c1 as i16, (p - c1) as i16)
    } else {
        (0, 0)
    }
}

/// `silk_shell_decoder`: 16 pulse counts from their sum.
fn shell_decoder(out: &mut [i16], dec: &mut RangeDecoder, pulses4: i32) {
    let t0 = &SHELL_CODE_TABLE0;
    let t1 = &SHELL_CODE_TABLE1;
    let t2 = &SHELL_CODE_TABLE2;
    let t3 = &SHELL_CODE_TABLE3;
    let (p3a, p3b) = decode_split(dec, pulses4, t3);
    let (p2a, p2b) = decode_split(dec, p3a as i32, t2);
    let (p1a, p1b) = decode_split(dec, p2a as i32, t1);
    (out[0], out[1]) = decode_split(dec, p1a as i32, t0);
    (out[2], out[3]) = decode_split(dec, p1b as i32, t0);
    let (p1c, p1d) = decode_split(dec, p2b as i32, t1);
    (out[4], out[5]) = decode_split(dec, p1c as i32, t0);
    (out[6], out[7]) = decode_split(dec, p1d as i32, t0);
    let (p2c, p2d) = decode_split(dec, p3b as i32, t2);
    let (p1e, p1f) = decode_split(dec, p2c as i32, t1);
    (out[8], out[9]) = decode_split(dec, p1e as i32, t0);
    (out[10], out[11]) = decode_split(dec, p1f as i32, t0);
    let (p1g, p1h) = decode_split(dec, p2d as i32, t1);
    (out[12], out[13]) = decode_split(dec, p1g as i32, t0);
    (out[14], out[15]) = decode_split(dec, p1h as i32, t0);
}

/// `silk_decode_pulses`: the quantized excitation of a frame.
pub(crate) fn decode_pulses(
    dec: &mut RangeDecoder,
    pulses: &mut [i16; MAX_FRAME_LENGTH],
    signal_type: i32,
    quant_offset_type: i32,
    frame_length: usize,
) {
    let rate_level = dec.icdf(&RATE_LEVELS_ICDF[(signal_type >> 1) as usize], 8);
    let mut iter = frame_length >> 4;
    if iter * 16 < frame_length {
        iter += 1;
    }
    let mut sum_pulses = [0i32; 20];
    let mut n_lshifts = [0i32; 20];
    for i in 0..iter {
        sum_pulses[i] = dec.icdf(&PULSES_PER_BLOCK_ICDF[rate_level], 8) as i32;
        while sum_pulses[i] == 17 {
            n_lshifts[i] += 1;
            let t = &PULSES_PER_BLOCK_ICDF[9][(n_lshifts[i] == 10) as usize..];
            sum_pulses[i] = dec.icdf(t, 8) as i32;
            if n_lshifts[i] > 10 {
                // A damaged stream; the reference can't go further either.
                break;
            }
        }
    }
    for i in 0..iter {
        let blk = &mut pulses[i * 16..i * 16 + 16];
        if sum_pulses[i] > 0 {
            shell_decoder(blk, dec, sum_pulses[i]);
        } else {
            blk.fill(0);
        }
    }
    for i in 0..iter {
        if n_lshifts[i] > 0 {
            let nls = n_lshifts[i];
            for k in 0..16 {
                let mut abs_q = pulses[i * 16 + k] as i32;
                for _ in 0..nls {
                    abs_q = (abs_q << 1) + dec.icdf(&LSB_ICDF, 8) as i32;
                }
                pulses[i * 16 + k] = abs_q as i16;
            }
            sum_pulses[i] |= nls << 5;
        }
    }
    // Signs.
    let base = 7 * (quant_offset_type + (signal_type << 1)) as usize;
    let icdf_ptr = &SIGN_ICDF[base..base + 7];
    let len = (frame_length + 8) >> 4;
    for i in 0..len {
        let p = sum_pulses[i];
        if p > 0 {
            let icdf = [icdf_ptr[((p & 0x1F) as usize).min(6)], 0];
            for j in 0..16 {
                let q = &mut pulses[i * 16 + j];
                if *q > 0 {
                    let s = dec.icdf(&icdf, 8) as i16;
                    *q *= 2 * s - 1;
                }
            }
        }
    }
}
