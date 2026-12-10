//! The CELT decoder of RFC 6716 section 4.3 (with RFC 8251's changes), in floating point as libopus's float build
//! decodes it, with its packet-loss concealment.

mod bands;
mod energy;
mod mdct;
mod pitch;
mod rate;
mod tables;
#[rustfmt::skip]
mod tables_gen;
mod vq;

use bands::{AllBands, BandsScratch, anti_collapse, quant_all_bands};
use energy::{unquant_coarse_energy, unquant_energy_finalise, unquant_fine_energy};
use mdct::{MdctScratch, imdct};
use pitch::{autocorr, celt_lpc, comb_filter_inplace, comb_filter_to, pitch_downsample, pitch_search};
use rate::{compute_allocation, init_caps};
pub(crate) use tables::WINDOW120;
use tables::*;

use crate::range::{BITRES, RangeDecoder};

const DECODE_BUFFER_SIZE: usize = 2048;
const MAX_PERIOD: usize = 1024;
const LPC_ORDER: usize = 24;
const PLC_PITCH_LAG_MAX: usize = 720;
const PLC_PITCH_LAG_MIN: usize = 100;
const BUF: usize = DECODE_BUFFER_SIZE + OVERLAP;

/// A CELT decoder (`CELTDecoder`) at 48 kHz.
pub(crate) struct CeltDecoder {
    channels: usize,
    pub(crate) stream_channels: usize,
    pub(crate) start: usize,
    pub(crate) end: usize,
    disable_inv: bool,
    pub(crate) rng: u32,
    loss_duration: i32,
    skip_plc: bool,
    postfilter_period: usize,
    postfilter_period_old: usize,
    postfilter_gain: f32,
    postfilter_gain_old: f32,
    postfilter_tapset: usize,
    postfilter_tapset_old: usize,
    last_pitch_index: usize,
    preemph_mem: [f32; 2],
    decode_mem: [Vec<f32>; 2],
    lpc: [[f32; LPC_ORDER]; 2],
    old_band_e: [f32; 2 * NB_EBANDS],
    old_log_e: [f32; 2 * NB_EBANDS],
    old_log_e2: [f32; 2 * NB_EBANDS],
    background_log_e: [f32; 2 * NB_EBANDS],
    // Scratch.
    x: Vec<f32>,
    freq: Vec<f32>,
    mdct: MdctScratch,
    bands: BandsScratch,
}

impl CeltDecoder {
    pub(crate) fn new(channels: usize) -> CeltDecoder {
        let mut d = CeltDecoder {
            channels,
            stream_channels: channels,
            start: 0,
            end: NB_EBANDS,
            disable_inv: channels == 1,
            rng: 0,
            loss_duration: 0,
            skip_plc: true,
            postfilter_period: 0,
            postfilter_period_old: 0,
            postfilter_gain: 0.0,
            postfilter_gain_old: 0.0,
            postfilter_tapset: 0,
            postfilter_tapset_old: 0,
            last_pitch_index: 0,
            preemph_mem: [0.0; 2],
            decode_mem: [vec![0.0; BUF], vec![0.0; BUF]],
            lpc: [[0.0; LPC_ORDER]; 2],
            old_band_e: [0.0; 2 * NB_EBANDS],
            old_log_e: [-28.0; 2 * NB_EBANDS],
            old_log_e2: [-28.0; 2 * NB_EBANDS],
            background_log_e: [0.0; 2 * NB_EBANDS],
            x: vec![0.0; 2 * 960],
            freq: vec![0.0; 2 * 960],
            mdct: MdctScratch::new(),
            bands: BandsScratch::new(),
        };
        d.reset();
        d
    }

    /// `OPUS_RESET_STATE`: everything but the configuration.
    pub(crate) fn reset(&mut self) {
        self.rng = 0;
        self.loss_duration = 0;
        self.skip_plc = true;
        self.postfilter_period = 0;
        self.postfilter_period_old = 0;
        self.postfilter_gain = 0.0;
        self.postfilter_gain_old = 0.0;
        self.postfilter_tapset = 0;
        self.postfilter_tapset_old = 0;
        self.last_pitch_index = 0;
        self.preemph_mem = [0.0; 2];
        for m in self.decode_mem.iter_mut() {
            m.fill(0.0);
        }
        self.lpc = [[0.0; LPC_ORDER]; 2];
        self.old_band_e = [0.0; 2 * NB_EBANDS];
        self.old_log_e = [-28.0; 2 * NB_EBANDS];
        self.old_log_e2 = [-28.0; 2 * NB_EBANDS];
        self.background_log_e = [0.0; 2 * NB_EBANDS];
    }

    /// `celt_decode_with_ec`: one frame of `frame_size` samples (120, 240, 480 or 960) appended, interleaved by
    /// the decoder's channel count, to `pcm`'s first `frame_size * channels` values. `data` None (or a frame of
    /// at most one byte) conceals a lost frame. `dec` is the Opus layer's range decoder in hybrid mode.
    pub(crate) fn decode<'a>(
        &mut self,
        data: Option<&'a [u8]>,
        pcm: &mut [f32],
        frame_size: usize,
        dec: Option<&mut RangeDecoder<'a>>,
    ) -> Result<usize, crate::Error> {
        let cc = self.channels;
        let c_count = self.stream_channels;
        let lm = match frame_size {
            120 => 0,
            240 => 1,
            480 => 2,
            960 => 3,
            _ => return Err(crate::Error::Invalid("CELT frame size")),
        };
        let m = 1usize << lm;
        let n = m * SHORT_MDCT_SIZE;
        let start = self.start;
        let end = self.end;
        let eff_end = end.min(NB_EBANDS);
        let len = data.map_or(0, |d| d.len());
        if len > 1275 {
            return Err(crate::Error::Invalid("CELT frame too long"));
        }
        let data = match data {
            Some(d) if d.len() > 1 => d,
            _ => {
                self.decode_lost(n, lm);
                self.deemphasis(pcm, n);
                return Ok(frame_size);
            }
        };
        // Pitch-based concealment needs two packets in a row.
        if self.loss_duration == 0 {
            self.skip_plc = false;
        }
        let mut own;
        let dec: &mut RangeDecoder = match dec {
            Some(d) => d,
            None => {
                own = RangeDecoder::new(data);
                &mut own
            }
        };
        if c_count == 1 {
            for i in 0..NB_EBANDS {
                self.old_band_e[i] = self.old_band_e[i].max(self.old_band_e[NB_EBANDS + i]);
            }
        }
        let total_bits = len as i32 * 8;
        let mut tell = dec.tell();
        let silence = if tell >= total_bits {
            true
        } else if tell == 1 {
            dec.bit_logp(15)
        } else {
            false
        };
        if silence {
            tell = len as i32 * 8;
            dec.skip_to_end(len as u32);
        }
        let mut postfilter_gain = 0f32;
        let mut postfilter_pitch = 0usize;
        let mut postfilter_tapset = 0usize;
        if start == 0 && tell + 16 <= total_bits {
            if dec.bit_logp(1) {
                let octave = dec.uint(6);
                postfilter_pitch = ((16 << octave) + dec.bits(4 + octave) - 1) as usize;
                let qg = dec.bits(3);
                if dec.tell() + 2 <= total_bits {
                    postfilter_tapset = dec.icdf(&TAPSET_ICDF, 2);
                }
                postfilter_gain = 0.09375 * (qg + 1) as f32;
            }
            tell = dec.tell();
        }
        let is_transient = if lm > 0 && tell + 3 <= total_bits {
            let t = dec.bit_logp(3);
            tell = dec.tell();
            t
        } else {
            false
        };
        let short_blocks = is_transient;
        let intra_ener = if tell + 3 <= total_bits { dec.bit_logp(3) } else { false };
        // After a loss, make the energy prediction safe (continue a falling trend, else take the lowest of the
        // last frames) to reduce the risk of loud artifacts.
        if !intra_ener && self.loss_duration != 0 {
            let missing = (self.loss_duration >> lm).min(10);
            let safety = match lm {
                0 => 1.5,
                1 => 0.5,
                _ => 0.0,
            };
            for c in 0..2 {
                for i in start..end {
                    let k = c * NB_EBANDS + i;
                    let (e0, e1, e2) = (self.old_band_e[k], self.old_log_e[k], self.old_log_e2[k]);
                    self.old_band_e[k] = if e0 < e1.max(e2) {
                        let slope = (e1 - e0).max(0.5 * (e2 - e0));
                        (e0 - (0.0f32).max((1 + missing) as f32 * slope)).max(-20.0)
                    } else {
                        e0.min(e1).min(e2)
                    };
                    self.old_band_e[k] -= safety;
                }
            }
        }
        unquant_coarse_energy(start, end, &mut self.old_band_e, intra_ener, dec, c_count, lm);
        let mut tf_res = [0i32; NB_EBANDS];
        tf_decode(start, end, is_transient, &mut tf_res, lm, dec);
        tell = dec.tell();
        let mut spread = 2usize;
        if tell + 4 <= total_bits {
            spread = dec.icdf(&SPREAD_ICDF, 5);
        }
        let mut cap = [0i32; NB_EBANDS];
        init_caps(&mut cap, lm, c_count);
        let mut offsets = [0i32; NB_EBANDS];
        let mut dynalloc_logp = 6;
        let mut total_bits8 = total_bits << BITRES;
        let mut tellf = dec.tell_frac() as i32;
        for i in start..end {
            let width = (c_count as i32 * (eband(i + 1) - eband(i))) << lm;
            let quanta = (width << BITRES).min((6 << BITRES).max(width));
            let mut loop_logp = dynalloc_logp;
            let mut boost = 0;
            while tellf + (loop_logp << BITRES) < total_bits8 && boost < cap[i] {
                let flag = dec.bit_logp(loop_logp as u32);
                tellf = dec.tell_frac() as i32;
                if !flag {
                    break;
                }
                boost += quanta;
                total_bits8 -= quanta;
                loop_logp = 1;
            }
            offsets[i] = boost;
            if boost > 0 {
                dynalloc_logp = (dynalloc_logp - 1).max(2);
            }
        }
        let alloc_trim = if tellf + (6 << BITRES) <= total_bits8 { dec.icdf(&TRIM_ICDF, 7) as i32 } else { 5 };
        let mut bits = ((len as i32 * 8) << BITRES) - dec.tell_frac() as i32 - 1;
        let anti_collapse_rsv =
            if is_transient && lm >= 2 && bits >= (lm as i32 + 2) << BITRES { 1 << BITRES } else { 0 };
        bits -= anti_collapse_rsv;
        let alloc = compute_allocation(start, end, &offsets, &cap, alloc_trim, bits, c_count, lm, dec);
        unquant_fine_energy(start, end, &mut self.old_band_e, &alloc.fine_quant, dec, c_count);
        for c in 0..cc {
            self.decode_mem[c].copy_within(n..DECODE_BUFFER_SIZE + OVERLAP / 2, 0);
        }
        let mut collapse_masks = [0u8; 2 * NB_EBANDS];
        let (xa, xb) = self.x.split_at_mut(n);
        let p = AllBands {
            start,
            end,
            pulses: &alloc.pulses,
            short_blocks,
            spread,
            dual_stereo: alloc.dual_stereo,
            intensity: alloc.intensity,
            tf_res: &tf_res,
            total_bits: (len as i32 * (8 << BITRES)) - anti_collapse_rsv,
            balance: alloc.balance,
            lm,
            coded_bands: alloc.coded_bands,
            disable_inv: self.disable_inv,
        };
        let y = if c_count == 2 { Some(&mut xb[..n]) } else { None };
        quant_all_bands(&p, &mut xa[..n], y, &mut collapse_masks, dec, &mut self.rng, &mut self.bands);
        let mut anti_collapse_on = false;
        if anti_collapse_rsv > 0 {
            anti_collapse_on = dec.bits(1) != 0;
        }
        let bits_left = len as i32 * 8 - dec.tell();
        unquant_energy_finalise(
            start,
            end,
            &mut self.old_band_e,
            &alloc.fine_quant,
            &alloc.fine_priority,
            bits_left,
            dec,
            c_count,
        );
        if anti_collapse_on {
            anti_collapse(
                &mut self.x,
                &collapse_masks,
                lm,
                c_count,
                n,
                start,
                end,
                &self.old_band_e,
                &self.old_log_e,
                &self.old_log_e2,
                &alloc.pulses,
                self.rng,
            );
        }
        if silence {
            self.old_band_e = [-28.0; 2 * NB_EBANDS];
        }
        self.synthesis(n, lm, start, eff_end, c_count, is_transient, silence);
        for c in 0..cc {
            self.postfilter_period = self.postfilter_period.max(15);
            self.postfilter_period_old = self.postfilter_period_old.max(15);
            let off = DECODE_BUFFER_SIZE - n;
            comb_filter_inplace(
                &mut self.decode_mem[c],
                off,
                self.postfilter_period_old,
                self.postfilter_period,
                SHORT_MDCT_SIZE,
                self.postfilter_gain_old,
                self.postfilter_gain,
                self.postfilter_tapset_old,
                self.postfilter_tapset,
                &WINDOW120,
                OVERLAP,
            );
            if lm != 0 {
                comb_filter_inplace(
                    &mut self.decode_mem[c],
                    off + SHORT_MDCT_SIZE,
                    self.postfilter_period,
                    postfilter_pitch,
                    n - SHORT_MDCT_SIZE,
                    self.postfilter_gain,
                    postfilter_gain,
                    self.postfilter_tapset,
                    postfilter_tapset,
                    &WINDOW120,
                    OVERLAP,
                );
            }
        }
        self.postfilter_period_old = self.postfilter_period;
        self.postfilter_gain_old = self.postfilter_gain;
        self.postfilter_tapset_old = self.postfilter_tapset;
        self.postfilter_period = postfilter_pitch;
        self.postfilter_gain = postfilter_gain;
        self.postfilter_tapset = postfilter_tapset;
        if lm != 0 {
            self.postfilter_period_old = self.postfilter_period;
            self.postfilter_gain_old = self.postfilter_gain;
            self.postfilter_tapset_old = self.postfilter_tapset;
        }
        if c_count == 1 {
            self.old_band_e.copy_within(0..NB_EBANDS, NB_EBANDS);
        }
        if !is_transient {
            self.old_log_e2 = self.old_log_e;
            self.old_log_e = self.old_band_e;
        } else {
            for i in 0..2 * NB_EBANDS {
                self.old_log_e[i] = self.old_log_e[i].min(self.old_band_e[i]);
            }
        }
        // The noise floor rises by up to 2.4 dB/s, or by all the lost time's worth after a loss (DTX).
        let max_bg = (self.loss_duration + m as i32).min(160) as f32 * 0.001;
        for i in 0..2 * NB_EBANDS {
            self.background_log_e[i] = (self.background_log_e[i] + max_bg).min(self.old_band_e[i]);
        }
        for c in 0..2 {
            for i in (0..start).chain(end..NB_EBANDS) {
                self.old_band_e[c * NB_EBANDS + i] = 0.0;
                self.old_log_e[c * NB_EBANDS + i] = -28.0;
                self.old_log_e2[c * NB_EBANDS + i] = -28.0;
            }
        }
        self.rng = dec.rng;
        self.deemphasis(pcm, n);
        self.loss_duration = 0;
        Ok(frame_size)
    }

    /// `celt_synthesis`: the bands' shapes scaled by their energies, through the IMDCT into the decode memory.
    fn synthesis(
        &mut self,
        n: usize,
        lm: usize,
        start: usize,
        eff_end: usize,
        c_count: usize,
        is_transient: bool,
        silence: bool,
    ) {
        let cc = self.channels;
        let m = 1 << lm;
        let (b, nb, shift) = if is_transient { (m, SHORT_MDCT_SIZE, MAX_LM) } else { (1, n, MAX_LM - lm) };
        let off = DECODE_BUFFER_SIZE - n;
        let mut freq = std::mem::take(&mut self.freq);
        if cc == 2 && c_count == 1 {
            denormalise_bands(&self.x[..n], &mut freq[..n], &self.old_band_e[..NB_EBANDS], start, eff_end, m, silence);
            for c in 0..2 {
                for bi in 0..b {
                    imdct(
                        &mut self.mdct,
                        &freq[bi..n],
                        &mut self.decode_mem[c][off + nb * bi..],
                        &WINDOW120,
                        OVERLAP,
                        shift,
                        b,
                    );
                }
            }
        } else if cc == 1 && c_count == 2 {
            let (freq, freq2) = freq.split_at_mut(n);
            denormalise_bands(&self.x[..n], freq, &self.old_band_e[..NB_EBANDS], start, eff_end, m, silence);
            denormalise_bands(
                &self.x[n..2 * n],
                &mut freq2[..n],
                &self.old_band_e[NB_EBANDS..],
                start,
                eff_end,
                m,
                silence,
            );
            for i in 0..n {
                freq[i] = 0.5 * freq[i] + 0.5 * freq2[i];
            }
            for bi in 0..b {
                imdct(
                    &mut self.mdct,
                    &freq[bi..n],
                    &mut self.decode_mem[0][off + nb * bi..],
                    &WINDOW120,
                    OVERLAP,
                    shift,
                    b,
                );
            }
        } else {
            for c in 0..cc {
                denormalise_bands(
                    &self.x[c * n..(c + 1) * n],
                    &mut freq[..n],
                    &self.old_band_e[c * NB_EBANDS..],
                    start,
                    eff_end,
                    m,
                    silence,
                );
                for bi in 0..b {
                    imdct(
                        &mut self.mdct,
                        &freq[bi..n],
                        &mut self.decode_mem[c][off + nb * bi..],
                        &WINDOW120,
                        OVERLAP,
                        shift,
                        b,
                    );
                }
            }
        }
        self.freq = freq;
    }

    /// `deemphasis`: the last `n` samples of the decode memory, de-emphasized and scaled to -1..1, into `pcm`.
    fn deemphasis(&mut self, pcm: &mut [f32], n: usize) {
        let cc = self.channels;
        let off = DECODE_BUFFER_SIZE - n;
        for c in 0..cc {
            let mut mem = self.preemph_mem[c];
            let x = &self.decode_mem[c][off..off + n];
            for j in 0..n {
                let tmp = x[j] + 1e-30 + mem;
                mem = PREEMPH * tmp;
                pcm[j * cc + c] = tmp * (1.0 / 32768.0);
            }
            self.preemph_mem[c] = mem;
        }
    }

    /// `celt_decode_lost`: concealment by pitch repetition (or noise after a few losses).
    fn decode_lost(&mut self, n: usize, lm: usize) {
        let cc = self.channels;
        let start = self.start;
        let noise_based = self.loss_duration >= 40 || start != 0 || self.skip_plc;
        if noise_based {
            let end = self.end;
            let eff_end = start.max(end.min(NB_EBANDS));
            let decay = if self.loss_duration == 0 { 1.5 } else { 0.5 };
            for c in 0..cc {
                for i in start..end {
                    let k = c * NB_EBANDS + i;
                    self.old_band_e[k] = self.background_log_e[k].max(self.old_band_e[k] - decay);
                }
            }
            let mut seed = self.rng;
            let m = 1usize << lm;
            for c in 0..cc {
                for i in start..eff_end {
                    let boffs = n * c + m * eband(i) as usize;
                    let blen = m * (eband(i + 1) - eband(i)) as usize;
                    for j in 0..blen {
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        self.x[boffs + j] = ((seed as i32) >> 20) as f32;
                    }
                    vq::renormalise_vector(&mut self.x[boffs..boffs + blen], 1.0);
                }
            }
            self.rng = seed;
            for c in 0..cc {
                self.decode_mem[c].copy_within(n..DECODE_BUFFER_SIZE + OVERLAP / 2, 0);
            }
            let sc = self.stream_channels;
            self.stream_channels = cc;
            self.synthesis(n, lm, start, eff_end, cc, false, false);
            self.stream_channels = sc;
            // The post-filter with the last parameters.
            self.postfilter_period = self.postfilter_period.max(15);
            self.postfilter_period_old = self.postfilter_period_old.max(15);
            for c in 0..cc {
                let off = DECODE_BUFFER_SIZE - n;
                comb_filter_inplace(
                    &mut self.decode_mem[c],
                    off,
                    self.postfilter_period_old,
                    self.postfilter_period,
                    SHORT_MDCT_SIZE,
                    self.postfilter_gain_old,
                    self.postfilter_gain,
                    self.postfilter_tapset_old,
                    self.postfilter_tapset,
                    &WINDOW120,
                    OVERLAP,
                );
                if lm != 0 {
                    comb_filter_inplace(
                        &mut self.decode_mem[c],
                        off + SHORT_MDCT_SIZE,
                        self.postfilter_period,
                        self.postfilter_period,
                        n - SHORT_MDCT_SIZE,
                        self.postfilter_gain,
                        self.postfilter_gain,
                        self.postfilter_tapset,
                        self.postfilter_tapset,
                        &WINDOW120,
                        OVERLAP,
                    );
                }
            }
            self.postfilter_period_old = self.postfilter_period;
            self.postfilter_gain_old = self.postfilter_gain;
            self.postfilter_tapset_old = self.postfilter_tapset;
            // Pitch-based concealment waits for two packets in a row again.
            self.skip_plc = true;
        } else {
            let mut fade = 1.0f32;
            let pitch_index = if self.loss_duration == 0 {
                let mut lp = vec![0f32; DECODE_BUFFER_SIZE >> 1];
                let chans: Vec<&[f32]> = (0..cc).map(|c| &self.decode_mem[c][..DECODE_BUFFER_SIZE]).collect();
                pitch_downsample(&chans, &mut lp);
                let p = pitch_search(
                    &lp[PLC_PITCH_LAG_MAX >> 1..],
                    &lp,
                    DECODE_BUFFER_SIZE - PLC_PITCH_LAG_MAX,
                    PLC_PITCH_LAG_MAX - PLC_PITCH_LAG_MIN,
                );
                let p = PLC_PITCH_LAG_MAX.saturating_sub(p).max(PLC_PITCH_LAG_MIN);
                self.last_pitch_index = p;
                p
            } else {
                fade = 0.8;
                self.last_pitch_index
            };
            let exc_length = (2 * pitch_index).min(MAX_PERIOD);
            let mut exc_buf = vec![0f32; MAX_PERIOD + LPC_ORDER];
            let mut etmp = [0f32; OVERLAP];
            let window = &WINDOW120;
            for c in 0..cc {
                let buf = &mut self.decode_mem[c];
                for i in 0..MAX_PERIOD + LPC_ORDER {
                    exc_buf[i] = buf[DECODE_BUFFER_SIZE - MAX_PERIOD - LPC_ORDER + i];
                }
                if self.loss_duration == 0 {
                    let mut ac = [0f32; LPC_ORDER + 1];
                    autocorr(&exc_buf[LPC_ORDER..], &mut ac, Some(window), OVERLAP, LPC_ORDER);
                    ac[0] *= 1.0001;
                    for i in 1..=LPC_ORDER {
                        ac[i] -= ac[i] * (0.008 * 0.008) * (i * i) as f32;
                    }
                    celt_lpc(&mut self.lpc[c], &ac);
                }
                let lpc = self.lpc[c];
                // The excitation of the last exc_length samples (an FIR with the LPC).
                let s0 = LPC_ORDER + MAX_PERIOD - exc_length;
                let mut fir = vec![0f32; exc_length];
                for i in 0..exc_length {
                    let mut sum = exc_buf[s0 + i];
                    for j in 0..LPC_ORDER {
                        sum += lpc[j] * exc_buf[s0 + i - j - 1];
                    }
                    fir[i] = sum;
                }
                exc_buf[s0..s0 + exc_length].copy_from_slice(&fir);
                let exc = &exc_buf[LPC_ORDER..];
                let decay = {
                    let mut e1 = 1f32;
                    let mut e2 = 1f32;
                    let dl = exc_length >> 1;
                    for i in 0..dl {
                        let e = exc[MAX_PERIOD - dl + i];
                        e1 += e * e;
                        let e = exc[MAX_PERIOD - 2 * dl + i];
                        e2 += e * e;
                    }
                    // libopus's float build: its SHR32(E1, 1) does not shift.
                    e1 = e1.min(e2);
                    (e1 / e2).sqrt()
                };
                buf.copy_within(n..DECODE_BUFFER_SIZE, 0);
                let extrapolation_offset = MAX_PERIOD - pitch_index;
                let extrapolation_len = n + OVERLAP;
                let mut attenuation = fade * decay;
                let mut s1 = 0f32;
                let mut j = 0;
                for i in 0..extrapolation_len {
                    if j >= pitch_index {
                        j -= pitch_index;
                        attenuation *= decay;
                    }
                    buf[DECODE_BUFFER_SIZE - n + i] = attenuation * exc[extrapolation_offset + j];
                    let tmp = buf[DECODE_BUFFER_SIZE - MAX_PERIOD - n + extrapolation_offset + j];
                    s1 += tmp * tmp;
                    j += 1;
                }
                // LPC synthesis from the last decoded samples.
                let mut mem = [0f32; LPC_ORDER];
                for i in 0..LPC_ORDER {
                    mem[i] = buf[DECODE_BUFFER_SIZE - n - 1 - i];
                }
                for i in 0..extrapolation_len {
                    let p = DECODE_BUFFER_SIZE - n + i;
                    let mut sum = buf[p];
                    for k in 0..LPC_ORDER {
                        sum -= lpc[k] * mem[k];
                    }
                    mem.copy_within(0..LPC_ORDER - 1, 1);
                    mem[0] = sum;
                    buf[p] = sum;
                }
                let mut s2 = 0f32;
                for i in 0..extrapolation_len {
                    let t = buf[DECODE_BUFFER_SIZE - n + i];
                    s2 += t * t;
                }
                // (Written to catch a NaN from the filter too.)
                if s1.partial_cmp(&(0.2 * s2)) != Some(std::cmp::Ordering::Greater) {
                    buf[DECODE_BUFFER_SIZE - n..DECODE_BUFFER_SIZE - n + extrapolation_len].fill(0.0);
                } else if s1 < s2 {
                    let ratio = ((s1 + 1.0) / (s2 + 1.0)).sqrt();
                    for i in 0..OVERLAP {
                        let g = 1.0 - window[i] * (1.0 - ratio);
                        buf[DECODE_BUFFER_SIZE - n + i] *= g;
                    }
                    for i in OVERLAP..extrapolation_len {
                        buf[DECODE_BUFFER_SIZE - n + i] *= ratio;
                    }
                }
                // Pre-filter the overlap for the next frame (the post-filter will be applied again), and fold it
                // as TDAC would.
                comb_filter_to(
                    &mut etmp,
                    buf,
                    DECODE_BUFFER_SIZE,
                    self.postfilter_period,
                    OVERLAP,
                    -self.postfilter_gain,
                    self.postfilter_tapset,
                );
                for i in 0..OVERLAP / 2 {
                    buf[DECODE_BUFFER_SIZE + i] = window[i] * etmp[OVERLAP - 1 - i] + window[OVERLAP - i - 1] * etmp[i];
                }
            }
        }
        self.loss_duration = (self.loss_duration + (1 << lm)).min(10000);
    }
}

/// `tf_decode`.
fn tf_decode(
    start: usize,
    end: usize,
    is_transient: bool,
    tf_res: &mut [i32; NB_EBANDS],
    lm: usize,
    dec: &mut RangeDecoder,
) {
    let mut budget = dec.storage * 8;
    let mut tell = dec.tell() as u32;
    let mut logp = if is_transient { 2 } else { 4 };
    let tf_select_rsv = lm > 0 && tell + logp < budget;
    budget -= tf_select_rsv as u32;
    let mut tf_changed = 0;
    let mut curr = 0;
    for r in tf_res[start..end].iter_mut() {
        if tell + logp <= budget {
            curr ^= dec.bit_logp(logp) as i32;
            tell = dec.tell() as u32;
            tf_changed |= curr;
        }
        *r = curr;
        logp = if is_transient { 4 } else { 5 };
    }
    let ti = 4 * is_transient as usize;
    let mut tf_select = 0;
    if tf_select_rsv
        && TF_SELECT_TABLE[lm][ti + tf_changed as usize] != TF_SELECT_TABLE[lm][ti + 2 + tf_changed as usize]
    {
        tf_select = dec.bit_logp(1) as usize;
    }
    for r in tf_res[start..end].iter_mut() {
        *r = TF_SELECT_TABLE[lm][ti + 2 * tf_select + *r as usize] as i32;
    }
}

/// `denormalise_bands`: band shapes times their energies (log2 domain, relative to the band means).
fn denormalise_bands(
    x: &[f32],
    freq: &mut [f32],
    band_log_e: &[f32],
    start: usize,
    end: usize,
    m: usize,
    silence: bool,
) {
    let n = freq.len();
    let (start, end, bound) = if silence { (0, 0, 0) } else { (start, end, m * eband(end) as usize) };
    let s0 = m * eband(start) as usize;
    freq[..s0].fill(0.0);
    for i in start..end {
        let lg = band_log_e[i] + E_MEANS[i];
        let g = lg.min(32.0).exp2();
        for j in m * eband(i) as usize..m * eband(i + 1) as usize {
            freq[j] = x[j] * g;
        }
    }
    freq[bound.max(s0)..n].fill(0.0);
}
