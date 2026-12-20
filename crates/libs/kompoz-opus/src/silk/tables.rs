//! SILK's small tables (RFC 6716 4.2), and the NLSF codebooks gathered from the generated ones.

use super::tables_gen::*;

pub(crate) static TYPE_OFFSET_VAD_ICDF: [u8; 4] = [232, 158, 10, 0];
pub(crate) static TYPE_OFFSET_NO_VAD_ICDF: [u8; 2] = [230, 0];
pub(crate) static LBRR_FLAGS_2_ICDF: [u8; 3] = [203, 150, 0];
pub(crate) static LBRR_FLAGS_3_ICDF: [u8; 7] = [215, 195, 166, 125, 110, 82, 0];
pub(crate) static NLSF_INTERPOLATION_FACTOR_ICDF: [u8; 5] = [243, 221, 192, 181, 0];
pub(crate) static NLSF_EXT_ICDF: [u8; 7] = [100, 40, 16, 7, 3, 1, 0];
pub(crate) static UNIFORM3_ICDF: [u8; 3] = [171, 85, 0];
pub(crate) static UNIFORM4_ICDF: [u8; 4] = [192, 128, 64, 0];
pub(crate) static UNIFORM5_ICDF: [u8; 5] = [205, 154, 102, 51, 0];
pub(crate) static UNIFORM6_ICDF: [u8; 6] = [213, 171, 128, 85, 43, 0];
pub(crate) static UNIFORM8_ICDF: [u8; 8] = [224, 192, 160, 128, 96, 64, 32, 0];
pub(crate) static PITCH_CONTOUR_10MS_NB_ICDF: [u8; 3] = [113, 63, 0];
pub(crate) static LTP_PER_INDEX_ICDF: [u8; 3] = [179, 99, 0];
pub(crate) static LTPSCALE_ICDF: [u8; 3] = [128, 64, 0];
pub(crate) static LTP_SCALES_Q14: [i32; 3] = [15565, 12288, 8192];
pub(crate) static LSB_ICDF: [u8; 2] = [120, 0];
pub(crate) static STEREO_ONLY_CODE_MID_ICDF: [u8; 2] = [64, 0];
pub(crate) static SHELL_CODE_TABLE_OFFSETS: [usize; 17] =
    [0, 0, 2, 5, 9, 14, 20, 27, 35, 44, 54, 65, 77, 90, 104, 119, 135];
pub(crate) static CB_LAGS_STAGE2_10MS: [[i8; 3]; 2] = [[0, 1, 0], [0, 0, 1]];
/// Excitation offsets by signal type (unvoiced, voiced) and quantization offset type (RFC 6716 table 52).
pub(crate) static QUANTIZATION_OFFSETS_Q10: [[i32; 2]; 2] = [[100, 240], [32, 100]];
pub(crate) static RESAMPLER_UP2_HQ_0: [i32; 3] = [1746, 14986, 39083 - 65536];
pub(crate) static RESAMPLER_UP2_HQ_1: [i32; 3] = [6854, 25769, 55542 - 65536];

/// The LTP gain codebooks (Q7) and their entropy tables, by periodicity index.
pub(crate) fn ltp_vq(per_index: usize) -> (&'static [[i8; 5]], &'static [u8]) {
    match per_index {
        0 => (&LTP_GAIN_VQ_0, &LTP_GAIN_ICDF_0),
        1 => (&LTP_GAIN_VQ_1, &LTP_GAIN_ICDF_1),
        _ => (&LTP_GAIN_VQ_2, &LTP_GAIN_ICDF_2),
    }
}

/// An NLSF codebook (RFC 6716 4.2.7.5).
pub(crate) struct NlsfCodebook {
    pub(crate) order: usize,
    pub(crate) quant_step_size_q16: i32,
    cb1_q8: &'static [u8],
    cb1_wght_q9: &'static [i16],
    pub(crate) cb1_icdf: &'static [u8; 64],
    pub(crate) pred_q8: &'static [u8],
    pub(crate) ec_sel: &'static [u8],
    pub(crate) ec_icdf: &'static [u8; 72],
    pub(crate) delta_min_q15: &'static [i16],
}

impl NlsfCodebook {
    pub(crate) fn cb1_q8(&self, i: usize) -> &'static [u8] {
        &self.cb1_q8[i * self.order..(i + 1) * self.order]
    }
    pub(crate) fn cb1_wght_q9(&self, i: usize) -> &'static [i16] {
        &self.cb1_wght_q9[i * self.order..(i + 1) * self.order]
    }
}

pub(crate) static NLSF_CB_NB_MB: NlsfCodebook = NlsfCodebook {
    order: 10,
    quant_step_size_q16: 11796,
    cb1_q8: NLSF_NB_CB1_Q8.as_flattened(),
    cb1_wght_q9: NLSF_NB_CB1_WGHT_Q9.as_flattened(),
    cb1_icdf: &NLSF_NB_CB1_ICDF,
    pred_q8: &NLSF_NB_PRED_Q8,
    ec_sel: &NLSF_NB_EC_SEL,
    ec_icdf: &NLSF_NB_EC_ICDF,
    delta_min_q15: &NLSF_NB_DELTA_MIN_Q15,
};

pub(crate) static NLSF_CB_WB: NlsfCodebook = NlsfCodebook {
    order: 16,
    quant_step_size_q16: 9830,
    cb1_q8: NLSF_WB_CB1_Q8.as_flattened(),
    cb1_wght_q9: NLSF_WB_CB1_WGHT_Q9.as_flattened(),
    cb1_icdf: &NLSF_WB_CB1_ICDF,
    pred_q8: &NLSF_WB_PRED_Q8,
    ec_sel: &NLSF_WB_EC_SEL,
    ec_icdf: &NLSF_WB_EC_ICDF,
    delta_min_q15: &NLSF_WB_DELTA_MIN_Q15,
};
