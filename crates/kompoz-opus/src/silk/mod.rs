//! The SILK decoder of RFC 6716 section 4.2, in fixed point exactly as the reference decoder computes it, with
//! its resampler to the output rate.

mod channel;
mod fixed;
mod lpc;
mod plc;
mod resampler;
mod tables;
#[rustfmt::skip]
mod tables_gen;

use channel::{Channel, CondCoding, MAX_FRAME_LENGTH, TYPE_NO_VOICE_ACTIVITY};
pub(crate) use channel::LostFlag;
use fixed::*;
use tables::*;
use tables_gen::*;

use crate::range::RangeDecoder;

/// What the Opus layer tells SILK about a frame (`silk_DecControlStruct`).
pub(crate) struct DecControl {
    pub(crate) n_channels_api: usize,
    pub(crate) n_channels_internal: usize,
    pub(crate) api_sample_rate: i32,
    pub(crate) internal_sample_rate: i32,
    pub(crate) payload_size_ms: i32,
}

#[derive(Clone, Default)]
struct StereoState {
    pred_prev_q13: [i32; 2],
    s_mid: [i16; 2],
    s_side: [i16; 2],
}

/// `silk_decoder`: up to two channels (mid and side) and the stereo state.
#[derive(Clone)]
pub(crate) struct SilkDecoder {
    ch: [Channel; 2],
    stereo: StereoState,
    n_channels_api: usize,
    n_channels_internal: usize,
    prev_decode_only_middle: bool,
    // Scratch: the frames of both channels at the internal rate, with 2 samples of history in front.
    tmp: [[i16; MAX_FRAME_LENGTH + 2]; 2],
    resampled: Vec<i16>,
}

impl SilkDecoder {
    pub(crate) fn new() -> SilkDecoder {
        SilkDecoder {
            ch: [Channel::new(), Channel::new()],
            stereo: StereoState::default(),
            n_channels_api: 0,
            n_channels_internal: 0,
            prev_decode_only_middle: false,
            tmp: [[0; MAX_FRAME_LENGTH + 2]; 2],
            resampled: Vec::new(),
        }
    }

    /// `silk_ResetDecoder`.
    pub(crate) fn reset(&mut self) {
        let resampled = std::mem::take(&mut self.resampled);
        *self = SilkDecoder::new();
        self.resampled = resampled;
    }

    /// `silk_Decode`: one SILK frame (10 or 20 ms) of a packet into `out` (interleaved by `n_channels_api`, at the
    /// API rate); returns the number of samples per channel written.
    pub(crate) fn decode(
        &mut self,
        ctl: &DecControl,
        lost: LostFlag,
        new_packet: bool,
        dec: &mut RangeDecoder,
        out: &mut [i16],
    ) -> Result<usize, crate::Error> {
        let nci = ctl.n_channels_internal;
        if new_packet {
            for c in self.ch[..nci].iter_mut() {
                c.n_frames_decoded = 0;
            }
        }
        if nci > self.n_channels_internal {
            self.ch[1] = Channel::new();
        }
        let stereo_to_mono = nci == 1
            && self.n_channels_internal == 2
            && ctl.internal_sample_rate == 1000 * self.ch[0].fs_khz;
        if self.ch[0].n_frames_decoded == 0 {
            for c in self.ch[..nci].iter_mut() {
                let (frames, subfr) = match ctl.payload_size_ms {
                    0 | 10 => (1, 2),
                    20 => (1, 4),
                    40 => (2, 4),
                    60 => (3, 4),
                    _ => return Err(crate::Error::Invalid("SILK frame size")),
                };
                c.n_frames_per_packet = frames;
                c.nb_subfr = subfr;
                let fs_khz = (ctl.internal_sample_rate >> 10) + 1;
                if fs_khz != 8 && fs_khz != 12 && fs_khz != 16 {
                    return Err(crate::Error::Invalid("SILK sample rate"));
                }
                c.set_fs(fs_khz, ctl.api_sample_rate);
            }
        }
        if ctl.n_channels_api == 2 && nci == 2 && (self.n_channels_api == 1 || self.n_channels_internal == 1) {
            self.stereo.pred_prev_q13 = [0; 2];
            self.stereo.s_side = [0; 2];
            self.ch[1].resampler = self.ch[0].resampler.clone();
        }
        self.n_channels_api = ctl.n_channels_api;
        self.n_channels_internal = nci;

        let mut ms_pred_q13 = [0i32; 2];
        let mut decode_only_middle = false;
        if lost != LostFlag::Lost && self.ch[0].n_frames_decoded == 0 {
            // The VAD and LBRR flags of the packet.
            for c in self.ch[..nci].iter_mut() {
                for i in 0..c.n_frames_per_packet {
                    c.vad_flags[i] = dec.bit_logp(1);
                }
                c.lbrr_flag = dec.bit_logp(1);
            }
            for c in self.ch[..nci].iter_mut() {
                c.lbrr_flags = [false; 3];
                if c.lbrr_flag {
                    if c.n_frames_per_packet == 1 {
                        c.lbrr_flags[0] = true;
                    } else {
                        let icdf: &[u8] =
                            if c.n_frames_per_packet == 2 { &LBRR_FLAGS_2_ICDF } else { &LBRR_FLAGS_3_ICDF };
                        let sym = dec.icdf(icdf, 8) + 1;
                        for i in 0..c.n_frames_per_packet {
                            c.lbrr_flags[i] = (sym >> i) & 1 != 0;
                        }
                    }
                }
            }
            if lost == LostFlag::Normal {
                // Skip the LBRR data.
                for i in 0..self.ch[0].n_frames_per_packet {
                    for n in 0..nci {
                        if self.ch[n].lbrr_flags[i] {
                            let mut pulses = [0i16; MAX_FRAME_LENGTH];
                            if nci == 2 && n == 0 {
                                stereo_decode_pred(dec, &mut ms_pred_q13);
                                if !self.ch[1].lbrr_flags[i] {
                                    decode_only_middle = dec.icdf(&STEREO_ONLY_CODE_MID_ICDF, 8) != 0;
                                }
                            }
                            let cond = if i > 0 && self.ch[n].lbrr_flags[i - 1] {
                                CondCoding::Conditionally
                            } else {
                                CondCoding::Independently
                            };
                            let c = &mut self.ch[n];
                            c.decode_indices(dec, i, true, cond);
                            channel::decode_pulses(
                                dec,
                                &mut pulses,
                                c.indices.signal_type as i32,
                                c.indices.quant_offset_type as i32,
                                c.frame_length,
                            );
                        }
                    }
                }
            }
        }
        let nfd = self.ch[0].n_frames_decoded.min(2);
        if nci == 2 {
            if lost == LostFlag::Normal || (lost == LostFlag::Lbrr && self.ch[0].lbrr_flags[nfd]) {
                stereo_decode_pred(dec, &mut ms_pred_q13);
                if (lost == LostFlag::Normal && !self.ch[1].vad_flags[nfd])
                    || (lost == LostFlag::Lbrr && !self.ch[1].lbrr_flags[nfd])
                {
                    decode_only_middle = dec.icdf(&STEREO_ONLY_CODE_MID_ICDF, 8) != 0;
                } else {
                    decode_only_middle = false;
                }
            } else {
                ms_pred_q13 = self.stereo.pred_prev_q13;
            }
        }
        if nci == 2 && !decode_only_middle && self.prev_decode_only_middle {
            let c = &mut self.ch[1];
            c.out_buf.fill(0);
            c.slpc_q14_buf = [0; 16];
            c.lag_prev = 100;
            c.last_gain_index = 10;
            c.prev_signal_type = TYPE_NO_VOICE_ACTIVITY;
            c.first_frame_after_reset = true;
        }
        let has_side = if lost == LostFlag::Normal {
            !decode_only_middle
        } else {
            !self.prev_decode_only_middle
                || (nci == 2
                    && lost == LostFlag::Lbrr
                    && self.ch[1].lbrr_flags[self.ch[1].n_frames_decoded.min(2)])
        };
        let mut n_samples_out_dec = 0;
        for n in 0..nci {
            if n == 0 || has_side {
                let frame_index = self.ch[0].n_frames_decoded as isize - n as isize;
                let cond = if frame_index <= 0 {
                    CondCoding::Independently
                } else if lost == LostFlag::Lbrr {
                    if self.ch[n].lbrr_flags[frame_index as usize - 1] {
                        CondCoding::Conditionally
                    } else {
                        CondCoding::Independently
                    }
                } else if n > 0 && self.prev_decode_only_middle {
                    CondCoding::IndependentlyNoLtpScaling
                } else {
                    CondCoding::Conditionally
                };
                let (tmp, c) = (&mut self.tmp[n], &mut self.ch[n]);
                n_samples_out_dec = c.decode_frame(dec, &mut tmp[2..], lost, cond);
            } else {
                self.tmp[n][2..2 + n_samples_out_dec].fill(0);
            }
            self.ch[n].n_frames_decoded += 1;
        }
        let fs_khz = self.ch[0].fs_khz;
        if ctl.n_channels_api == 2 && nci == 2 {
            let [t0, t1] = &mut self.tmp;
            stereo_ms_to_lr(&mut self.stereo, t0, t1, &ms_pred_q13, fs_khz, n_samples_out_dec);
        } else {
            let t0 = &mut self.tmp[0];
            t0[..2].copy_from_slice(&self.stereo.s_mid);
            self.stereo.s_mid.copy_from_slice(&t0[n_samples_out_dec..n_samples_out_dec + 2]);
        }
        let n_out = (n_samples_out_dec as i64 * ctl.api_sample_rate as i64 / (fs_khz as i64 * 1000)) as usize;
        let napi = ctl.n_channels_api;
        if out.len() < n_out * napi {
            return Err(crate::Error::Invalid("SILK output too long"));
        }
        self.resampled.resize(n_out, 0);
        for n in 0..napi.min(nci) {
            let src = &self.tmp[n][1..1 + n_samples_out_dec];
            self.ch[n].resampler.process(&mut self.resampled, src);
            for i in 0..n_out {
                out[n + napi * i] = self.resampled[i];
            }
        }
        if napi == 2 && nci == 1 {
            if stereo_to_mono {
                let src = &self.tmp[0][1..1 + n_samples_out_dec];
                self.ch[1].resampler.process(&mut self.resampled, src);
                for i in 0..n_out {
                    out[1 + 2 * i] = self.resampled[i];
                }
            } else {
                for i in 0..n_out {
                    out[1 + 2 * i] = out[2 * i];
                }
            }
        }
        if lost == LostFlag::Lost {
            for c in self.ch[..self.n_channels_internal].iter_mut() {
                c.last_gain_index = 10;
            }
        } else {
            self.prev_decode_only_middle = decode_only_middle;
        }
        Ok(n_out)
    }
}

/// `silk_stereo_decode_pred`.
fn stereo_decode_pred(dec: &mut RangeDecoder, pred_q13: &mut [i32; 2]) {
    let n = dec.icdf(&STEREO_PRED_JOINT_ICDF, 8);
    let mut ix = [[0usize; 3]; 2];
    ix[0][2] = n / 5;
    ix[1][2] = n - 5 * ix[0][2];
    for row in ix.iter_mut() {
        row[0] = dec.icdf(&UNIFORM3_ICDF, 8);
        row[1] = dec.icdf(&UNIFORM5_ICDF, 8);
    }
    for n in 0..2 {
        ix[n][0] += 3 * ix[n][2];
        let i0 = ix[n][0].min(14);
        let low_q13 = STEREO_PRED_QUANT_Q13[i0] as i32;
        let step_q13 = smulwb(STEREO_PRED_QUANT_Q13[i0 + 1] as i32 - low_q13, 6554);
        pred_q13[n] = smlabb(low_q13, step_q13, 2 * ix[n][1] as i32 + 1);
    }
    pred_q13[0] -= pred_q13[1];
}

/// `silk_stereo_MS_to_LR`: mid/side (with 2 samples of history in front) to left/right in place.
fn stereo_ms_to_lr(
    state: &mut StereoState,
    x1: &mut [i16],
    x2: &mut [i16],
    pred_q13: &[i32; 2],
    fs_khz: i32,
    frame_length: usize,
) {
    x1[..2].copy_from_slice(&state.s_mid);
    x2[..2].copy_from_slice(&state.s_side);
    state.s_mid.copy_from_slice(&x1[frame_length..frame_length + 2]);
    state.s_side.copy_from_slice(&x2[frame_length..frame_length + 2]);
    let mut pred0 = state.pred_prev_q13[0];
    let mut pred1 = state.pred_prev_q13[1];
    let interp = (8 * fs_khz) as usize;
    let denom_q16 = (1i32 << 16) / (8 * fs_khz);
    let delta0 = rshift_round(smulbb(pred_q13[0] - state.pred_prev_q13[0], denom_q16), 16);
    let delta1 = rshift_round(smulbb(pred_q13[1] - state.pred_prev_q13[1], denom_q16), 16);
    for n in 0..frame_length {
        if n < interp {
            pred0 += delta0;
            pred1 += delta1;
        } else if n == interp {
            pred0 = pred_q13[0];
            pred1 = pred_q13[1];
        }
        let sum = ((x1[n] as i32 + x1[n + 2] as i32) + ((x1[n + 1] as i32) << 1)) << 9;
        let sum = smlawb((x2[n + 1] as i32) << 8, sum, pred0);
        let sum = smlawb(sum, (x1[n + 1] as i32) << 11, pred1);
        x2[n + 1] = sat16(rshift_round(sum, 8)) as i16;
    }
    state.pred_prev_q13 = *pred_q13;
    for n in 0..frame_length {
        let sum = x1[n + 1] as i32 + x2[n + 1] as i32;
        let diff = x1[n + 1] as i32 - x2[n + 1] as i32;
        x1[n + 1] = sat16(sum) as i16;
        x2[n + 1] = sat16(diff) as i16;
    }
}
