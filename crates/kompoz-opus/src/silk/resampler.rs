//! SILK's decoder-side resampler from its internal rate (8, 12 or 16 kHz) to the output rate, the reference
//! decoder's: a 2x all-pass upsampler followed by a fractional FIR interpolator (`silk_resampler_private_IIR_FIR`),
//! or the 2x upsampler alone, or a copy.

use super::fixed::{sat16, smlawb, smulwb, smulww};
use super::tables::{RESAMPLER_UP2_HQ_0, RESAMPLER_UP2_HQ_1};
use super::tables_gen::RESAMPLER_FRAC_FIR_12;

const ORDER_FIR_12: usize = 8;
const MAX_BATCH_SIZE_MS: i32 = 10;
const MAX_FS_IN_KHZ: usize = 16;
const BATCH_MAX: usize = MAX_FS_IN_KHZ * 10;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Kind {
    #[default]
    Copy,
    Up2Hq,
    IirFir,
}

/// `silk_resampler_state_struct` (decoder use: upsampling or equal rates only).
#[derive(Clone)]
pub(crate) struct Resampler {
    s_iir: [i32; 6],
    s_fir: [i16; ORDER_FIR_12],
    delay_buf: [i16; 48],
    kind: Kind,
    batch_size: usize,
    inv_ratio_q16: i32,
    input_delay: usize,
    fs_in_khz: usize,
    fs_out_khz: usize,
}

fn rate_id(r: i32) -> usize {
    match r {
        8000 => 0,
        12000 => 1,
        16000 => 2,
        24000 => 3,
        _ => 4,
    }
}

impl Resampler {
    /// `silk_resampler_init` for the decoder; `fs_out` is at least `fs_in`.
    pub(crate) fn new(fs_in: i32, fs_out: i32) -> Resampler {
        const DELAY_MATRIX_DEC: [[usize; 5]; 3] = [[4, 0, 2, 0, 0], [0, 9, 4, 7, 4], [0, 3, 12, 7, 7]];
        let mut s = Resampler {
            input_delay: DELAY_MATRIX_DEC[rate_id(fs_in).min(2)][rate_id(fs_out)],
            fs_in_khz: (fs_in / 1000) as usize,
            fs_out_khz: (fs_out / 1000) as usize,
            batch_size: (fs_in / 1000 * MAX_BATCH_SIZE_MS) as usize,
            s_iir: [0; 6],
            s_fir: [0; ORDER_FIR_12],
            delay_buf: [0; 48],
            kind: Kind::Copy,
            inv_ratio_q16: 0,
        };
        let mut up2x = 0;
        s.kind = if fs_out > fs_in {
            if fs_out == 2 * fs_in {
                Kind::Up2Hq
            } else {
                up2x = 1;
                Kind::IirFir
            }
        } else {
            Kind::Copy
        };
        s.inv_ratio_q16 = (((fs_in as i64) << (14 + up2x)) / fs_out as i64) as i32 * 4;
        while smulww(s.inv_ratio_q16, fs_out) < (fs_in << up2x) {
            s.inv_ratio_q16 += 1;
        }
        s
    }

    /// `silk_resampler`: `input` (a frame, 10 or 20 ms at the input rate) into `out`.
    pub(crate) fn process(&mut self, out: &mut [i16], input: &[i16]) {
        let fs_in = self.fs_in_khz;
        let fs_out = self.fs_out_khz;
        let n = fs_in - self.input_delay;
        let d = self.input_delay;
        self.delay_buf[d..d + n].copy_from_slice(&input[..n]);
        let delay = self.delay_buf;
        match self.kind {
            Kind::IirFir => {
                self.iir_fir(&mut out[..fs_out], &delay[..fs_in]);
                self.iir_fir(&mut out[fs_out..], &input[n..input.len() - fs_in + n]);
            }
            Kind::Up2Hq => {
                up2_hq(&mut self.s_iir, &mut out[..fs_out], &delay[..fs_in]);
                up2_hq(&mut self.s_iir, &mut out[fs_out..], &input[n..input.len() - fs_in + n]);
            }
            Kind::Copy => {
                out[..fs_in].copy_from_slice(&delay[..fs_in]);
                out[fs_out..fs_out + input.len() - fs_in].copy_from_slice(&input[n..input.len() - fs_in + n]);
            }
        }
        let len = input.len();
        self.delay_buf[..d].copy_from_slice(&input[len - d..]);
    }

    fn iir_fir(&mut self, mut out: &mut [i16], mut input: &[i16]) {
        let mut buf = [0i16; 2 * BATCH_MAX + ORDER_FIR_12];
        buf[..ORDER_FIR_12].copy_from_slice(&self.s_fir);
        let incr = self.inv_ratio_q16;
        let mut n_in;
        loop {
            n_in = input.len().min(self.batch_size);
            up2_hq(&mut self.s_iir, &mut buf[ORDER_FIR_12..ORDER_FIR_12 + 2 * n_in], &input[..n_in]);
            let max_index_q16 = (n_in as i32) << 17;
            let mut index_q16 = 0i32;
            let mut o = 0;
            while index_q16 < max_index_q16 {
                let table_index = smulwb(index_q16 & 0xFFFF, 12) as usize;
                let p = &buf[(index_q16 >> 16) as usize..];
                let f0 = &RESAMPLER_FRAC_FIR_12[table_index];
                let f1 = &RESAMPLER_FRAC_FIR_12[11 - table_index];
                let mut res_q15 = p[0] as i32 * f0[0] as i32;
                res_q15 += p[1] as i32 * f0[1] as i32;
                res_q15 += p[2] as i32 * f0[2] as i32;
                res_q15 += p[3] as i32 * f0[3] as i32;
                res_q15 += p[4] as i32 * f1[3] as i32;
                res_q15 += p[5] as i32 * f1[2] as i32;
                res_q15 += p[6] as i32 * f1[1] as i32;
                res_q15 += p[7] as i32 * f1[0] as i32;
                if o < out.len() {
                    out[o] = sat16(((res_q15 >> 14) + 1) >> 1) as i16;
                }
                o += 1;
                index_q16 += incr;
            }
            let l = out.len();
            out = &mut std::mem::take(&mut out)[o.min(l)..];
            input = &input[n_in..];
            if !input.is_empty() {
                buf.copy_within(n_in << 1..(n_in << 1) + ORDER_FIR_12, 0);
            } else {
                break;
            }
        }
        self.s_fir.copy_from_slice(&buf[n_in << 1..(n_in << 1) + ORDER_FIR_12]);
    }
}

/// `silk_resampler_private_up2_HQ`: 2x upsampling with two three-stage all-pass chains.
fn up2_hq(s: &mut [i32; 6], out: &mut [i16], input: &[i16]) {
    for (k, &x) in input.iter().enumerate() {
        let in32 = (x as i32) << 10;
        let y = in32 - s[0];
        let xx = smulwb(y, RESAMPLER_UP2_HQ_0[0]);
        let out32_1 = s[0] + xx;
        s[0] = in32 + xx;
        let y = out32_1 - s[1];
        let xx = smulwb(y, RESAMPLER_UP2_HQ_0[1]);
        let out32_2 = s[1] + xx;
        s[1] = out32_1 + xx;
        let y = out32_2 - s[2];
        let xx = smlawb(y, y, RESAMPLER_UP2_HQ_0[2]);
        let out32_1 = s[2] + xx;
        s[2] = out32_2 + xx;
        out[2 * k] = sat16(((out32_1 >> 9) + 1) >> 1) as i16;

        let y = in32 - s[3];
        let xx = smulwb(y, RESAMPLER_UP2_HQ_1[0]);
        let out32_1 = s[3] + xx;
        s[3] = in32 + xx;
        let y = out32_1 - s[4];
        let xx = smulwb(y, RESAMPLER_UP2_HQ_1[1]);
        let out32_2 = s[4] + xx;
        s[4] = out32_1 + xx;
        let y = out32_2 - s[5];
        let xx = smlawb(y, y, RESAMPLER_UP2_HQ_1[2]);
        let out32_1 = s[5] + xx;
        s[5] = out32_2 + xx;
        out[2 * k + 1] = sat16(((out32_1 >> 9) + 1) >> 1) as i16;
    }
}
