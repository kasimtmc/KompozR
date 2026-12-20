//! VP9's frame headers: the uncompressed header (spec section 6.2, read bit by bit) and the compressed header
//! (section 6.3, read with the boolean decoder: transform mode and probability updates).

use super::probs::FrameContext;
use super::tables::INV_MAP_TABLE;
use crate::bool_decoder::BoolDecoder;
use crate::{Error, Result};

/// Reads the uncompressed header's fixed-width fields, most significant bit first.
pub(crate) struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8]) -> BitReader<'a> {
        BitReader { data, pos: 0 }
    }

    pub fn bit(&mut self) -> Result<u32> {
        let byte = *self.data.get(self.pos >> 3).ok_or(Error::Truncated)?;
        let b = (byte >> (7 - (self.pos & 7))) & 1;
        self.pos += 1;
        Ok(b as u32)
    }

    pub fn f(&mut self, n: u32) -> Result<u32> {
        let mut v = 0;
        for _ in 0..n {
            v = (v << 1) | self.bit()?;
        }
        Ok(v)
    }

    /// `s(n)`: a magnitude, then a sign.
    pub fn s(&mut self, n: u32) -> Result<i32> {
        let v = self.f(n)? as i32;
        Ok(if self.bit()? == 1 { -v } else { v })
    }

    /// The header's size in bytes once aligned.
    pub fn byte_pos(&self) -> usize {
        self.pos.div_ceil(8)
    }
}

pub(crate) const KEY_FRAME: u8 = 0;

pub(crate) const SEG_LVL_ALT_Q: usize = 0;
pub(crate) const SEG_LVL_ALT_L: usize = 1;
pub(crate) const SEG_LVL_REF_FRAME: usize = 2;
pub(crate) const SEG_LVL_SKIP: usize = 3;

#[derive(Clone, Default)]
pub(crate) struct Segmentation {
    pub enabled: bool,
    pub update_map: bool,
    pub temporal_update: bool,
    pub abs_or_delta_update: bool,
    pub tree_probs: [u8; 7],
    pub pred_probs: [u8; 3],
    pub feature_enabled: [[bool; 4]; 8],
    pub feature_data: [[i32; 4]; 8],
}

impl Segmentation {
    #[inline]
    pub fn active(&self, segment: u8, feature: usize) -> bool {
        self.enabled && self.feature_enabled[segment as usize][feature]
    }
}

/// The loop filter's settings; the deltas persist from frame to frame.
#[derive(Clone)]
pub(crate) struct LoopFilterParams {
    pub level: u8,
    pub sharpness: u8,
    pub delta_enabled: bool,
    pub ref_deltas: [i32; 4],
    pub mode_deltas: [i32; 2],
}

impl Default for LoopFilterParams {
    fn default() -> LoopFilterParams {
        LoopFilterParams {
            level: 0,
            sharpness: 0,
            delta_enabled: true,
            ref_deltas: [1, 0, -1, -1],
            mode_deltas: [0, 0],
        }
    }
}

pub(crate) const SWITCHABLE: u8 = 4;

/// Transform modes.
pub(crate) const TX_MODE_SELECT: u8 = 4;

pub(crate) const SINGLE_REFERENCE: u8 = 0;
pub(crate) const COMPOUND_REFERENCE: u8 = 1;
pub(crate) const REFERENCE_MODE_SELECT: u8 = 2;

/// One frame's uncompressed header, with what the decoder keeps between frames applied.
#[derive(Clone, Default)]
pub(crate) struct FrameHeader {
    pub profile: u8,
    pub show_existing_frame: bool,
    pub frame_to_show: usize,
    pub frame_type: u8,
    pub show_frame: bool,
    pub error_resilient_mode: bool,
    pub intra_only: bool,
    pub reset_frame_context: u8,
    pub bit_depth: u8,
    pub color_space: u8,
    pub color_range: bool,
    pub subsampling_x: bool,
    pub subsampling_y: bool,
    pub refresh_frame_flags: u8,
    pub ref_frame_idx: [usize; 3],
    pub width: u32,
    pub height: u32,
    pub render_width: u32,
    pub render_height: u32,
    pub allow_high_precision_mv: bool,
    pub interp_filter: u8,
    pub refresh_frame_context: bool,
    pub frame_parallel_decoding_mode: bool,
    pub frame_context_idx: usize,
    pub base_q_idx: i32,
    pub delta_q_y_dc: i32,
    pub delta_q_uv_dc: i32,
    pub delta_q_uv_ac: i32,
    pub lossless: bool,
    pub tile_cols_log2: u32,
    pub tile_rows_log2: u32,
    pub header_size: usize,
    /// The uncompressed header's size in bytes.
    pub uncompressed_size: usize,
    // Compressed header.
    pub tx_mode: u8,
    pub reference_mode: u8,
    pub comp_fixed_ref: u8,
    pub comp_var_ref: [u8; 2],
}

impl FrameHeader {
    pub fn frame_is_intra(&self) -> bool {
        self.frame_type == KEY_FRAME || self.intra_only
    }
}

/// What the uncompressed header reads from and writes to the decoder's state.
pub(crate) struct HeaderState<'s> {
    /// The reference slots' sizes, bit depths and subsamplings (None: empty).
    pub ref_sizes: &'s [Option<(u32, u32, u8, bool, bool)>; 8],
    pub sign_bias: &'s mut [bool; 4],
    pub lf: &'s mut LoopFilterParams,
    pub seg: &'s mut Segmentation,
    /// The colour configuration carried over from the last key or intra-only frame.
    pub last: &'s FrameHeader,
}

/// Whether a `ref_w` x `ref_h` reference can predict a `w` x `h` frame (at most twice as large, 16 times as small).
pub(crate) fn scalable(w: u32, h: u32, ref_w: u32, ref_h: u32) -> bool {
    2 * w >= ref_w && 2 * h >= ref_h && w <= 16 * ref_w && h <= 16 * ref_h
}

fn frame_sync(r: &mut BitReader) -> Result<()> {
    if r.f(8)? != 0x49 || r.f(8)? != 0x83 || r.f(8)? != 0x42 {
        return Err(Error::Invalid("VP9 frame sync code"));
    }
    Ok(())
}

fn color_config(r: &mut BitReader, h: &mut FrameHeader) -> Result<()> {
    h.bit_depth = if h.profile >= 2 { if r.bit()? == 1 { 12 } else { 10 } } else { 8 };
    h.color_space = r.f(3)? as u8;
    if h.color_space != 7 {
        h.color_range = r.bit()? == 1;
        if h.profile == 1 || h.profile == 3 {
            h.subsampling_x = r.bit()? == 1;
            h.subsampling_y = r.bit()? == 1;
            if h.subsampling_x && h.subsampling_y {
                return Err(Error::Invalid("4:2:0 in VP9 profile 1 or 3"));
            }
            if r.bit()? != 0 {
                return Err(Error::Invalid("VP9 reserved bit"));
            }
        } else {
            h.subsampling_x = true;
            h.subsampling_y = true;
        }
    } else {
        h.color_range = true;
        if h.profile == 1 || h.profile == 3 {
            h.subsampling_x = false;
            h.subsampling_y = false;
            if r.bit()? != 0 {
                return Err(Error::Invalid("VP9 reserved bit"));
            }
        } else {
            return Err(Error::Invalid("sRGB in VP9 profile 0 or 2"));
        }
    }
    Ok(())
}

fn frame_size(r: &mut BitReader, h: &mut FrameHeader) -> Result<()> {
    h.width = r.f(16)? + 1;
    h.height = r.f(16)? + 1;
    Ok(())
}

fn render_size(r: &mut BitReader, h: &mut FrameHeader) -> Result<()> {
    if r.bit()? == 1 {
        h.render_width = r.f(16)? + 1;
        h.render_height = r.f(16)? + 1;
    } else {
        h.render_width = h.width;
        h.render_height = h.height;
    }
    Ok(())
}

fn read_delta_q(r: &mut BitReader) -> Result<i32> {
    if r.bit()? == 1 { r.s(4) } else { Ok(0) }
}

fn read_prob(r: &mut BitReader) -> Result<u8> {
    if r.bit()? == 1 { Ok(r.f(8)? as u8) } else { Ok(255) }
}

/// Reads the uncompressed header (section 6.2). `setup_past_independence` and the frame context resets are left
/// to the caller (`past_independence` in the result's flags).
pub(crate) fn read_uncompressed(data: &[u8], st: HeaderState) -> Result<FrameHeader> {
    let mut r = BitReader::new(data);
    let mut h = FrameHeader::default();
    if r.f(2)? != 2 {
        return Err(Error::Invalid("VP9 frame marker"));
    }
    let lo = r.bit()?;
    let hi = r.bit()?;
    h.profile = (hi << 1 | lo) as u8;
    if h.profile == 3 && r.bit()? != 0 {
        return Err(Error::Unsupported("VP9 profile above 3"));
    }
    h.show_existing_frame = r.bit()? == 1;
    if h.show_existing_frame {
        h.frame_to_show = r.f(3)? as usize;
        h.uncompressed_size = r.byte_pos();
        return Ok(h);
    }
    h.frame_type = r.bit()? as u8;
    h.show_frame = r.bit()? == 1;
    h.error_resilient_mode = r.bit()? == 1;
    // Carried over unless this header sets them.
    h.bit_depth = st.last.bit_depth;
    h.color_space = st.last.color_space;
    h.color_range = st.last.color_range;
    h.subsampling_x = st.last.subsampling_x;
    h.subsampling_y = st.last.subsampling_y;
    if h.frame_type == KEY_FRAME {
        frame_sync(&mut r)?;
        color_config(&mut r, &mut h)?;
        frame_size(&mut r, &mut h)?;
        render_size(&mut r, &mut h)?;
        h.refresh_frame_flags = 0xff;
    } else {
        h.intra_only = if h.show_frame { false } else { r.bit()? == 1 };
        h.reset_frame_context = if h.error_resilient_mode { 0 } else { r.f(2)? as u8 };
        if h.intra_only {
            frame_sync(&mut r)?;
            if h.profile > 0 {
                color_config(&mut r, &mut h)?;
            } else {
                h.color_space = 1;
                h.color_range = false;
                h.subsampling_x = true;
                h.subsampling_y = true;
                h.bit_depth = 8;
            }
            h.refresh_frame_flags = r.f(8)? as u8;
            frame_size(&mut r, &mut h)?;
            render_size(&mut r, &mut h)?;
        } else {
            h.refresh_frame_flags = r.f(8)? as u8;
            for i in 0..3 {
                h.ref_frame_idx[i] = r.f(3)? as usize;
                st.sign_bias[1 + i] = r.bit()? == 1;
            }
            let mut found = false;
            for i in 0..3 {
                if r.bit()? == 1 {
                    let (w, hh, ..) = st.ref_sizes[h.ref_frame_idx[i]].ok_or(Error::MissingReference)?;
                    h.width = w;
                    h.height = hh;
                    found = true;
                    break;
                }
            }
            if !found {
                frame_size(&mut r, &mut h)?;
            }
            render_size(&mut r, &mut h)?;
            h.allow_high_precision_mv = r.bit()? == 1;
            h.interp_filter = if r.bit()? == 1 {
                SWITCHABLE
            } else {
                // literal_to_type: EIGHTTAP_SMOOTH, EIGHTTAP, EIGHTTAP_SHARP, BILINEAR.
                [1, 0, 2, 3][r.f(2)? as usize]
            };
            // Every reference of the same format; at least one of a size it can be scaled from.
            let mut usable = false;
            for i in 0..3 {
                let (w, hh, depth, sx, sy) = st.ref_sizes[h.ref_frame_idx[i]].ok_or(Error::MissingReference)?;
                if depth != h.bit_depth || sx != h.subsampling_x || sy != h.subsampling_y {
                    return Err(Error::Invalid("VP9 reference of another format"));
                }
                usable |= scalable(h.width, h.height, w, hh);
            }
            if !usable {
                return Err(Error::Invalid("VP9 references scaled too far"));
            }
        }
    }
    if !h.error_resilient_mode {
        h.refresh_frame_context = r.bit()? == 1;
        h.frame_parallel_decoding_mode = r.bit()? == 1;
    } else {
        h.refresh_frame_context = false;
        h.frame_parallel_decoding_mode = true;
    }
    h.frame_context_idx = r.f(2)? as usize;
    if h.frame_is_intra() || h.error_resilient_mode {
        // setup_past_independence's share of the header state (the rest is the caller's).
        *st.seg = Segmentation { tree_probs: st.seg.tree_probs, pred_probs: st.seg.pred_probs, ..Default::default() };
        *st.lf = LoopFilterParams::default();
        *st.sign_bias = [false; 4];
    }
    // Loop filter.
    st.lf.level = r.f(6)? as u8;
    st.lf.sharpness = r.f(3)? as u8;
    st.lf.delta_enabled = r.bit()? == 1;
    if st.lf.delta_enabled && r.bit()? == 1 {
        for i in 0..4 {
            if r.bit()? == 1 {
                st.lf.ref_deltas[i] = r.s(6)?;
            }
        }
        for i in 0..2 {
            if r.bit()? == 1 {
                st.lf.mode_deltas[i] = r.s(6)?;
            }
        }
    }
    // Quantization.
    h.base_q_idx = r.f(8)? as i32;
    h.delta_q_y_dc = read_delta_q(&mut r)?;
    h.delta_q_uv_dc = read_delta_q(&mut r)?;
    h.delta_q_uv_ac = read_delta_q(&mut r)?;
    h.lossless = h.base_q_idx == 0 && h.delta_q_y_dc == 0 && h.delta_q_uv_dc == 0 && h.delta_q_uv_ac == 0;
    // Segmentation.
    let seg = &mut *st.seg;
    seg.update_map = false;
    seg.enabled = r.bit()? == 1;
    if seg.enabled {
        seg.update_map = r.bit()? == 1;
        if seg.update_map {
            for i in 0..7 {
                seg.tree_probs[i] = read_prob(&mut r)?;
            }
            seg.temporal_update = r.bit()? == 1;
            for i in 0..3 {
                seg.pred_probs[i] = if seg.temporal_update { read_prob(&mut r)? } else { 255 };
            }
        }
        if r.bit()? == 1 {
            seg.abs_or_delta_update = r.bit()? == 1;
            const BITS: [u32; 4] = [8, 6, 2, 0];
            const SIGNED: [bool; 4] = [true, true, false, false];
            for i in 0..8 {
                for j in 0..4 {
                    let mut value = 0;
                    let enabled = r.bit()? == 1;
                    seg.feature_enabled[i][j] = enabled;
                    if enabled {
                        value = r.f(BITS[j])? as i32;
                        if SIGNED[j] && r.bit()? == 1 {
                            value = -value;
                        }
                    }
                    seg.feature_data[i][j] = value;
                }
            }
        }
    }
    // Tiles.
    let mi_cols = h.width.div_ceil(8);
    let sb64_cols = mi_cols.div_ceil(8);
    let mut min_log2 = 0;
    while (64 << min_log2) < sb64_cols {
        min_log2 += 1;
    }
    let mut max_log2 = 1;
    while (sb64_cols >> max_log2) >= 4 {
        max_log2 += 1;
    }
    max_log2 -= 1;
    h.tile_cols_log2 = min_log2;
    while h.tile_cols_log2 < max_log2 {
        if r.bit()? == 1 {
            h.tile_cols_log2 += 1;
        } else {
            break;
        }
    }
    h.tile_rows_log2 = r.bit()?;
    if h.tile_rows_log2 == 1 {
        h.tile_rows_log2 += r.bit()?;
    }
    h.header_size = r.f(16)? as usize;
    h.uncompressed_size = r.byte_pos();
    Ok(h)
}

fn decode_term_subexp(b: &mut BoolDecoder) -> u32 {
    if !b.read_bit() {
        return b.read_literal(4);
    }
    if !b.read_bit() {
        return b.read_literal(4) + 16;
    }
    if !b.read_bit() {
        return b.read_literal(5) + 32;
    }
    let v = b.read_literal(7);
    if v < 65 {
        return v + 64;
    }
    (v << 1) - 1 + b.read_bit() as u32
}

fn inv_recenter_nonneg(v: u32, m: u32) -> u32 {
    if v > 2 * m {
        v
    } else if v & 1 == 1 {
        m - ((v + 1) >> 1)
    } else {
        m + (v >> 1)
    }
}

fn diff_update_prob(b: &mut BoolDecoder, prob: &mut u8) {
    if b.read(252) {
        let delta = decode_term_subexp(b) as usize;
        let v = INV_MAP_TABLE[delta.min(254)] as u32;
        let m = *prob as u32 - 1;
        *prob = if (m << 1) <= 255 { 1 + inv_recenter_nonneg(v, m) } else { 255 - inv_recenter_nonneg(v, 255 - 1 - m) }
            as u8;
    }
}

fn update_mv_prob(b: &mut BoolDecoder, prob: &mut u8) {
    if b.read(252) {
        *prob = ((b.read_literal(7) << 1) | 1) as u8;
    }
}

/// Reads the compressed header (section 6.3) into `h` and the probabilities `fc`.
pub(crate) fn read_compressed(
    data: &[u8],
    h: &mut FrameHeader,
    fc: &mut FrameContext,
    sign_bias: &[bool; 4],
) -> Result<()> {
    let mut b = BoolDecoder::new(data);
    if b.read(128) {
        return Err(Error::Invalid("VP9 compressed header marker"));
    }
    // Transform mode.
    h.tx_mode = if h.lossless {
        0
    } else {
        let mut m = b.read_literal(2) as u8;
        if m == 3 {
            m += b.read_literal(1) as u8;
        }
        m
    };
    if h.tx_mode == TX_MODE_SELECT {
        for i in 0..2 {
            diff_update_prob(&mut b, &mut fc.tx8[i][0]);
        }
        for i in 0..2 {
            for j in 0..2 {
                diff_update_prob(&mut b, &mut fc.tx16[i][j]);
            }
        }
        for i in 0..2 {
            for j in 0..3 {
                diff_update_prob(&mut b, &mut fc.tx32[i][j]);
            }
        }
    }
    // Coefficient probabilities.
    let max_tx = [0, 1, 2, 3, 3][h.tx_mode as usize];
    for tx in 0..=max_tx {
        if b.read_literal(1) == 1 {
            for i in 0..2 {
                for j in 0..2 {
                    for k in 0..6 {
                        let max_l = if k == 0 { 3 } else { 6 };
                        for l in 0..max_l {
                            for m in 0..3 {
                                diff_update_prob(&mut b, &mut fc.coef[tx][i][j][k][l][m]);
                            }
                        }
                    }
                }
            }
        }
    }
    for i in 0..3 {
        diff_update_prob(&mut b, &mut fc.skip[i]);
    }
    if !h.frame_is_intra() {
        for i in 0..7 {
            for j in 0..3 {
                diff_update_prob(&mut b, &mut fc.inter_mode[i][j]);
            }
        }
        if h.interp_filter == SWITCHABLE {
            for j in 0..4 {
                for i in 0..2 {
                    diff_update_prob(&mut b, &mut fc.interp_filter[j][i]);
                }
            }
        }
        for i in 0..4 {
            diff_update_prob(&mut b, &mut fc.is_inter[i]);
        }
        // Reference mode.
        let compound_allowed = sign_bias[2] != sign_bias[1] || sign_bias[3] != sign_bias[1];
        h.reference_mode = SINGLE_REFERENCE;
        if compound_allowed && b.read_literal(1) == 1 {
            h.reference_mode = if b.read_literal(1) == 1 { REFERENCE_MODE_SELECT } else { COMPOUND_REFERENCE };
            if sign_bias[1] == sign_bias[2] {
                h.comp_fixed_ref = 3;
                h.comp_var_ref = [1, 2];
            } else if sign_bias[1] == sign_bias[3] {
                h.comp_fixed_ref = 2;
                h.comp_var_ref = [1, 3];
            } else {
                h.comp_fixed_ref = 1;
                h.comp_var_ref = [2, 3];
            }
        }
        if h.reference_mode == REFERENCE_MODE_SELECT {
            for i in 0..5 {
                diff_update_prob(&mut b, &mut fc.comp_mode[i]);
            }
        }
        if h.reference_mode != COMPOUND_REFERENCE {
            for i in 0..5 {
                diff_update_prob(&mut b, &mut fc.single_ref[i][0]);
                diff_update_prob(&mut b, &mut fc.single_ref[i][1]);
            }
        }
        if h.reference_mode != SINGLE_REFERENCE {
            for i in 0..5 {
                diff_update_prob(&mut b, &mut fc.comp_ref[i]);
            }
        }
        for i in 0..4 {
            for j in 0..9 {
                diff_update_prob(&mut b, &mut fc.y_mode[i][j]);
            }
        }
        for i in 0..16 {
            for j in 0..3 {
                diff_update_prob(&mut b, &mut fc.partition[i][j]);
            }
        }
        // Motion vector probabilities.
        for j in 0..3 {
            update_mv_prob(&mut b, &mut fc.mv_joint[j]);
        }
        for i in 0..2 {
            update_mv_prob(&mut b, &mut fc.mv_sign[i]);
            for j in 0..10 {
                update_mv_prob(&mut b, &mut fc.mv_class[i][j]);
            }
            update_mv_prob(&mut b, &mut fc.mv_class0_bit[i]);
            for j in 0..10 {
                update_mv_prob(&mut b, &mut fc.mv_bits[i][j]);
            }
        }
        for i in 0..2 {
            for j in 0..2 {
                for k in 0..3 {
                    update_mv_prob(&mut b, &mut fc.mv_class0_fr[i][j][k]);
                }
            }
            for k in 0..3 {
                update_mv_prob(&mut b, &mut fc.mv_fr[i][k]);
            }
        }
        if h.allow_high_precision_mv {
            for i in 0..2 {
                update_mv_prob(&mut b, &mut fc.mv_class0_hp[i]);
                update_mv_prob(&mut b, &mut fc.mv_hp[i]);
            }
        }
    }
    Ok(())
}
