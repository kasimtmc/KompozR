//! VP9's probability tables (a frame context), the counts a frame gathers while it is decoded, and the backward
//! adaptation that merges the two (spec sections 8.3 and 8.4).

use super::tables::*;

pub(crate) type CoefProbs = [[[[[[u8; 3]; 6]; 6]; 2]; 2]; 4];

/// Every probability a frame's syntax is decoded with; four of them are kept between frames.
#[derive(Clone)]
pub(crate) struct FrameContext {
    pub tx8: [[u8; 1]; 2],
    pub tx16: [[u8; 2]; 2],
    pub tx32: [[u8; 3]; 2],
    pub coef: CoefProbs,
    pub skip: [u8; 3],
    pub inter_mode: [[u8; 3]; 7],
    pub interp_filter: [[u8; 2]; 4],
    pub is_inter: [u8; 4],
    pub comp_mode: [u8; 5],
    pub single_ref: [[u8; 2]; 5],
    pub comp_ref: [u8; 5],
    pub y_mode: [[u8; 9]; 4],
    pub uv_mode: [[u8; 9]; 10],
    pub partition: [[u8; 3]; 16],
    pub mv_joint: [u8; 3],
    pub mv_sign: [u8; 2],
    pub mv_class: [[u8; 10]; 2],
    pub mv_class0_bit: [u8; 2],
    pub mv_bits: [[u8; 10]; 2],
    pub mv_class0_fr: [[[u8; 3]; 2]; 2],
    pub mv_fr: [[u8; 3]; 2],
    pub mv_class0_hp: [u8; 2],
    pub mv_hp: [u8; 2],
}

impl Default for FrameContext {
    fn default() -> FrameContext {
        let t = &DEFAULT_TX_PROBS;
        FrameContext {
            tx8: [[t[1][0][0]], [t[1][1][0]]],
            tx16: [[t[2][0][0], t[2][0][1]], [t[2][1][0], t[2][1][1]]],
            tx32: [t[3][0], t[3][1]],
            coef: DEFAULT_COEF_PROBS,
            skip: DEFAULT_SKIP_PROB,
            inter_mode: DEFAULT_INTER_MODE_PROBS,
            interp_filter: DEFAULT_INTERP_FILTER_PROBS,
            is_inter: DEFAULT_IS_INTER_PROB,
            comp_mode: DEFAULT_COMP_MODE_PROB,
            single_ref: DEFAULT_SINGLE_REF_PROB,
            comp_ref: DEFAULT_COMP_REF_PROB,
            y_mode: DEFAULT_Y_MODE_PROBS,
            uv_mode: DEFAULT_UV_MODE_PROBS,
            partition: DEFAULT_PARTITION_PROBS,
            mv_joint: DEFAULT_MV_JOINT_PROBS,
            mv_sign: DEFAULT_MV_SIGN_PROB,
            mv_class: DEFAULT_MV_CLASS_PROBS,
            mv_class0_bit: DEFAULT_MV_CLASS0_BIT_PROB,
            mv_bits: DEFAULT_MV_BITS_PROB,
            mv_class0_fr: DEFAULT_MV_CLASS0_FR_PROBS,
            mv_fr: DEFAULT_MV_FR_PROBS,
            mv_class0_hp: DEFAULT_MV_CLASS0_HP_PROB,
            mv_hp: DEFAULT_MV_HP_PROB,
        }
    }
}

/// How often each value of each syntax element was decoded in each context, for the adaptation.
#[derive(Clone)]
pub(crate) struct Counts {
    pub intra_mode: [[u32; 10]; 4],
    pub uv_mode: [[u32; 10]; 10],
    pub partition: [[u32; 4]; 16],
    pub interp_filter: [[u32; 3]; 4],
    pub inter_mode: [[u32; 4]; 7],
    pub tx8: [[u32; 2]; 2],
    pub tx16: [[u32; 3]; 2],
    pub tx32: [[u32; 4]; 2],
    pub is_inter: [[u32; 2]; 4],
    pub comp_mode: [[u32; 2]; 5],
    pub single_ref: [[[u32; 2]; 2]; 5],
    pub comp_ref: [[u32; 2]; 5],
    pub skip: [[u32; 2]; 3],
    pub mv_joint: [u32; 4],
    pub mv_sign: [[u32; 2]; 2],
    pub mv_class: [[u32; 11]; 2],
    pub mv_class0_bit: [[u32; 2]; 2],
    pub mv_class0_fr: [[[u32; 4]; 2]; 2],
    pub mv_class0_hp: [[u32; 2]; 2],
    pub mv_bits: [[[u32; 2]; 10]; 2],
    pub mv_fr: [[u32; 4]; 2],
    pub mv_hp: [[u32; 2]; 2],
    /// Tokens as ZERO, ONE, TWO or more, and (index 3) the "no more coefficients" marker.
    pub token: [[[[[[u32; 4]; 6]; 6]; 2]; 2]; 4],
    /// How often the "more coefficients" question was asked.
    pub more_coefs: [[[[[u32; 6]; 6]; 2]; 2]; 4],
}

impl Default for Counts {
    fn default() -> Counts {
        Counts {
            intra_mode: [[0; 10]; 4],
            uv_mode: [[0; 10]; 10],
            partition: [[0; 4]; 16],
            interp_filter: [[0; 3]; 4],
            inter_mode: [[0; 4]; 7],
            tx8: [[0; 2]; 2],
            tx16: [[0; 3]; 2],
            tx32: [[0; 4]; 2],
            is_inter: [[0; 2]; 4],
            comp_mode: [[0; 2]; 5],
            single_ref: [[[0; 2]; 2]; 5],
            comp_ref: [[0; 2]; 5],
            skip: [[0; 2]; 3],
            mv_joint: [0; 4],
            mv_sign: [[0; 2]; 2],
            mv_class: [[0; 11]; 2],
            mv_class0_bit: [[0; 2]; 2],
            mv_class0_fr: [[[0; 4]; 2]; 2],
            mv_class0_hp: [[0; 2]; 2],
            mv_bits: [[[0; 2]; 10]; 2],
            mv_fr: [[0; 4]; 2],
            mv_hp: [[0; 2]; 2],
            token: [[[[[[0; 4]; 6]; 6]; 2]; 2]; 4],
            more_coefs: [[[[[0; 6]; 6]; 2]; 2]; 4],
        }
    }
}

fn add<const N: usize>(a: &mut [u32; N], b: &[u32; N]) {
    for (x, y) in a.iter_mut().zip(b) {
        *x += y;
    }
}

impl Counts {
    /// Adds another tile's counts.
    pub fn merge(&mut self, o: &Counts) {
        for i in 0..4 {
            add(&mut self.intra_mode[i], &o.intra_mode[i]);
            add(&mut self.interp_filter[i], &o.interp_filter[i]);
            add(&mut self.is_inter[i], &o.is_inter[i]);
        }
        for i in 0..10 {
            add(&mut self.uv_mode[i], &o.uv_mode[i]);
        }
        for i in 0..16 {
            add(&mut self.partition[i], &o.partition[i]);
        }
        for i in 0..7 {
            add(&mut self.inter_mode[i], &o.inter_mode[i]);
        }
        for i in 0..2 {
            add(&mut self.tx8[i], &o.tx8[i]);
            add(&mut self.tx16[i], &o.tx16[i]);
            add(&mut self.tx32[i], &o.tx32[i]);
            add(&mut self.mv_sign[i], &o.mv_sign[i]);
            add(&mut self.mv_class[i], &o.mv_class[i]);
            add(&mut self.mv_class0_bit[i], &o.mv_class0_bit[i]);
            add(&mut self.mv_class0_hp[i], &o.mv_class0_hp[i]);
            add(&mut self.mv_fr[i], &o.mv_fr[i]);
            add(&mut self.mv_hp[i], &o.mv_hp[i]);
            for j in 0..2 {
                add(&mut self.mv_class0_fr[i][j], &o.mv_class0_fr[i][j]);
            }
            for j in 0..10 {
                add(&mut self.mv_bits[i][j], &o.mv_bits[i][j]);
            }
        }
        for i in 0..5 {
            add(&mut self.comp_mode[i], &o.comp_mode[i]);
            add(&mut self.comp_ref[i], &o.comp_ref[i]);
            add(&mut self.single_ref[i][0], &o.single_ref[i][0]);
            add(&mut self.single_ref[i][1], &o.single_ref[i][1]);
        }
        for i in 0..3 {
            add(&mut self.skip[i], &o.skip[i]);
        }
        add(&mut self.mv_joint, &o.mv_joint);
        for t in 0..4 {
            for i in 0..2 {
                for j in 0..2 {
                    for k in 0..6 {
                        add(&mut self.more_coefs[t][i][j][k], &o.more_coefs[t][i][j][k]);
                        for l in 0..6 {
                            add(&mut self.token[t][i][j][k][l], &o.token[t][i][j][k][l]);
                        }
                    }
                }
            }
        }
    }
}

// The decoding trees (spec section 9.3.1): `tree[i]`, `tree[i + 1]` a node's branches, positive the next node,
// else minus a leaf's value.
pub(crate) const PARTITION_TREE: [i8; 6] = [0, 2, -1, 4, -2, -3];
pub(crate) const INTRA_MODE_TREE: [i8; 18] = [0, 2, -9, 4, -1, 6, 8, 12, -2, 10, -4, -5, -3, 14, -8, 16, -6, -7];
pub(crate) const SEGMENT_TREE: [i8; 14] = [2, 4, 6, 8, 10, 12, 0, -1, -2, -3, -4, -5, -6, -7];
pub(crate) const TX_SIZE_32_TREE: [i8; 6] = [0, 2, -1, 4, -2, -3];
pub(crate) const TX_SIZE_16_TREE: [i8; 4] = [0, 2, -1, -2];
pub(crate) const TX_SIZE_8_TREE: [i8; 2] = [0, -1];
/// Leaves are `inter_mode` (y_mode - NEARESTMV): NEARESTMV 0, NEARMV 1, ZEROMV 2, NEWMV 3.
pub(crate) const INTER_MODE_TREE: [i8; 6] = [-2, 2, 0, 4, -1, -3];
pub(crate) const INTERP_FILTER_TREE: [i8; 4] = [0, 2, -1, -2];
pub(crate) const MV_JOINT_TREE: [i8; 6] = [0, 2, -1, 4, -2, -3];
pub(crate) const MV_CLASS_TREE: [i8; 20] = [0, 2, -1, 4, 6, 8, -2, -3, 10, 12, -4, -5, -6, 14, 16, 18, -7, -8, -9, -10];
pub(crate) const MV_FR_TREE: [i8; 6] = [0, 2, -1, 4, -2, -3];
const BINARY_TREE: [i8; 2] = [0, -1];
const SMALL_TOKEN_TREE: [i8; 6] = [0, 0, 0, 4, -1, -2];

const COUNT_SAT: u32 = 20;
const MAX_UPDATE_FACTOR: u32 = 128;

fn merge_prob(pre: u8, ct0: u32, ct1: u32, count_sat: u32, max_update_factor: u32) -> u8 {
    let den = ct0 + ct1;
    let prob = if den == 0 { 128 } else { ((ct0 as u64 * 256 + (den >> 1) as u64) / den as u64).clamp(1, 255) as u32 };
    let count = den.min(count_sat);
    let factor = max_update_factor * count / count_sat;
    ((pre as u32 * (256 - factor) + prob * factor + 128) >> 8) as u8
}

fn merge_probs(tree: &[i8], i: usize, probs: &mut [u8], counts: &[u32], sat: u32, factor: u32) -> u32 {
    let s = tree[i];
    let left = if s <= 0 { counts[-s as usize] } else { merge_probs(tree, s as usize, probs, counts, sat, factor) };
    let r = tree[i + 1];
    let right = if r <= 0 { counts[-r as usize] } else { merge_probs(tree, r as usize, probs, counts, sat, factor) };
    probs[i >> 1] = merge_prob(probs[i >> 1], left, right, sat, factor);
    left + right
}

fn adapt_probs(tree: &[i8], probs: &mut [u8], counts: &[u32]) {
    merge_probs(tree, 0, probs, counts, COUNT_SAT, MAX_UPDATE_FACTOR);
}

fn adapt_prob(prob: &mut u8, counts: &[u32; 2]) {
    *prob = merge_prob(*prob, counts[0], counts[1], COUNT_SAT, MAX_UPDATE_FACTOR);
}

/// Section 8.4.3: `fc` holds the saved context's coefficient probabilities on entry (spec `load_probs`).
pub(crate) fn adapt_coef_probs(fc: &mut FrameContext, c: &Counts, frame_is_intra: bool, last_was_key: bool) {
    let factor = if frame_is_intra || !last_was_key { 112 } else { 128 };
    for t in 0..4 {
        for i in 0..2 {
            for j in 0..2 {
                for k in 0..6 {
                    let max_l = if k == 0 { 3 } else { 6 };
                    for l in 0..max_l {
                        let p = &mut fc.coef[t][i][j][k][l];
                        let tok = &c.token[t][i][j][k][l];
                        merge_probs(&SMALL_TOKEN_TREE, 2, p, &tok[..3], 24, factor);
                        let more = c.more_coefs[t][i][j][k][l];
                        let no_more = tok[3];
                        merge_probs(&BINARY_TREE, 0, p, &[no_more, more - no_more], 24, factor);
                    }
                }
            }
        }
    }
}

/// Section 8.4.4: `fc` holds the saved context's probabilities on entry (spec `load_probs` and `load_probs2`).
pub(crate) fn adapt_noncoef_probs(fc: &mut FrameContext, c: &Counts, switchable: bool, tx_select: bool, hp: bool) {
    for i in 0..4 {
        adapt_prob(&mut fc.is_inter[i], &c.is_inter[i]);
    }
    for i in 0..5 {
        adapt_prob(&mut fc.comp_mode[i], &c.comp_mode[i]);
        adapt_prob(&mut fc.comp_ref[i], &c.comp_ref[i]);
        for j in 0..2 {
            adapt_prob(&mut fc.single_ref[i][j], &c.single_ref[i][j]);
        }
    }
    for i in 0..7 {
        adapt_probs(&INTER_MODE_TREE, &mut fc.inter_mode[i], &c.inter_mode[i]);
    }
    for i in 0..4 {
        adapt_probs(&INTRA_MODE_TREE, &mut fc.y_mode[i], &c.intra_mode[i]);
    }
    for i in 0..10 {
        adapt_probs(&INTRA_MODE_TREE, &mut fc.uv_mode[i], &c.uv_mode[i]);
    }
    for i in 0..16 {
        adapt_probs(&PARTITION_TREE, &mut fc.partition[i], &c.partition[i]);
    }
    for i in 0..3 {
        adapt_prob(&mut fc.skip[i], &c.skip[i]);
    }
    if switchable {
        for i in 0..4 {
            adapt_probs(&INTERP_FILTER_TREE, &mut fc.interp_filter[i], &c.interp_filter[i]);
        }
    }
    if tx_select {
        for i in 0..2 {
            adapt_probs(&TX_SIZE_8_TREE, &mut fc.tx8[i], &c.tx8[i]);
            adapt_probs(&TX_SIZE_16_TREE, &mut fc.tx16[i], &c.tx16[i]);
            adapt_probs(&TX_SIZE_32_TREE, &mut fc.tx32[i], &c.tx32[i]);
        }
    }
    adapt_probs(&MV_JOINT_TREE, &mut fc.mv_joint, &c.mv_joint);
    for i in 0..2 {
        adapt_prob(&mut fc.mv_sign[i], &c.mv_sign[i]);
        adapt_probs(&MV_CLASS_TREE, &mut fc.mv_class[i], &c.mv_class[i]);
        adapt_prob(&mut fc.mv_class0_bit[i], &c.mv_class0_bit[i]);
        for j in 0..10 {
            adapt_prob(&mut fc.mv_bits[i][j], &c.mv_bits[i][j]);
        }
        for j in 0..2 {
            adapt_probs(&MV_FR_TREE, &mut fc.mv_class0_fr[i][j], &c.mv_class0_fr[i][j]);
        }
        adapt_probs(&MV_FR_TREE, &mut fc.mv_fr[i], &c.mv_fr[i]);
        if hp {
            adapt_prob(&mut fc.mv_class0_hp[i], &c.mv_class0_hp[i]);
            adapt_prob(&mut fc.mv_hp[i], &c.mv_hp[i]);
        }
    }
}

/// The probabilities of the token tree's nodes past the third (spec 9.3.2's `pareto`), for each value of the third
/// node's probability (index `p - 1`).
pub(crate) static PARETO_FULL: [[u8; 8]; 255] = {
    let mut t = [[0u8; 8]; 255];
    let mut p = 1;
    while p <= 255 {
        let x = (p - 1) / 2;
        let mut n = 0;
        while n < 8 {
            t[p - 1][n] =
                if p & 1 == 1 { PARETO[x][n] } else { ((PARETO[x][n] as u32 + PARETO[x + 1][n] as u32) >> 1) as u8 };
            n += 1;
        }
        p += 1;
    }
    t
};
