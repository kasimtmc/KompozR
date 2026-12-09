//! Macroblock prediction records: modes, reference frames and motion vectors (RFC 6386 sections 11, 16 and 17).

use super::tables::*;
use crate::bool_decoder::BoolDecoder;

pub(crate) const DC_PRED: u8 = 0;
pub(crate) const V_PRED: u8 = 1;
pub(crate) const H_PRED: u8 = 2;
pub(crate) const TM_PRED: u8 = 3;
pub(crate) const B_PRED: u8 = 4;
pub(crate) const NEARESTMV: u8 = 5;
pub(crate) const NEARMV: u8 = 6;
pub(crate) const ZEROMV: u8 = 7;
pub(crate) const NEWMV: u8 = 8;
pub(crate) const SPLITMV: u8 = 9;

pub(crate) const B_DC_PRED: u8 = 0;
pub(crate) const B_TM_PRED: u8 = 1;
pub(crate) const B_VE_PRED: u8 = 2;
pub(crate) const B_HE_PRED: u8 = 3;
pub(crate) const B_LD_PRED: u8 = 4;
pub(crate) const B_RD_PRED: u8 = 5;
pub(crate) const B_VR_PRED: u8 = 6;
pub(crate) const B_VL_PRED: u8 = 7;
pub(crate) const B_HD_PRED: u8 = 8;
#[allow(dead_code)] // Named for the list; the predictor's fallback arm handles it.
pub(crate) const B_HU_PRED: u8 = 9;

const LEFT4X4: i32 = 0;
const ABOVE4X4: i32 = 1;
const ZERO4X4: i32 = 2;

/// Reference frames: the frame being decoded (intra), the last, golden and alt-ref frames.
pub(crate) const INTRA_FRAME: u8 = 0;
pub(crate) const LAST_FRAME: u8 = 1;
pub(crate) const GOLDEN_FRAME: u8 = 2;
pub(crate) const ALTREF_FRAME: u8 = 3;

/// A motion vector in quarter pixels times two (luma's eighth-pixel units, its low bit always 0).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Mv {
    pub y: i16,
    pub x: i16,
}

impl Mv {
    pub const ZERO: Mv = Mv { y: 0, x: 0 };

    fn is_zero(self) -> bool {
        self == Mv::ZERO
    }
}

/// One macroblock's prediction record.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct MbInfo {
    pub y_mode: u8,
    pub uv_mode: u8,
    pub ref_frame: u8,
    pub segment: u8,
    /// Its mb_skip_coeff flag (no residual coded).
    pub skip: bool,
    /// The split partitioning (SPLITMV).
    pub partitioning: u8,
    pub mv: Mv,
    /// B_PRED's subblock modes.
    pub bmodes: [u8; 16],
    /// SPLITMV's subblock vectors.
    pub mvs: [Mv; 16],
}

/// The probabilities modes are read with this frame.
pub(crate) struct ModeProbs<'a> {
    pub y_mode: &'a [u8; 4],
    pub uv_mode: &'a [u8; 3],
    pub mv: &'a [[u8; 19]; 2],
    pub prob_intra: u8,
    pub prob_last: u8,
    pub prob_golden: u8,
    pub sign_bias: [bool; 4],
}

/// The motion vector bounds of a macroblock (eighth pixels): vectors are clamped to point no further than one
/// macroblock past the frame's edges.
#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
}

impl Bounds {
    pub fn of(mb_col: usize, mb_row: usize, mb_cols: usize, mb_rows: usize) -> Bounds {
        Bounds {
            left: -(((mb_col as i32) + 1) << 7),
            right: ((mb_cols - mb_col) as i32) << 7,
            top: -(((mb_row as i32) + 1) << 7),
            bottom: ((mb_rows - mb_row) as i32) << 7,
        }
    }

    fn clamp(&self, mv: Mv) -> Mv {
        Mv {
            x: (mv.x as i32).clamp(self.left, self.right) as i16,
            y: (mv.y as i32).clamp(self.top, self.bottom) as i16,
        }
    }
}

fn block_mode_of(mode: u8) -> u8 {
    match mode {
        V_PRED => B_VE_PRED,
        H_PRED => B_HE_PRED,
        TM_PRED => B_TM_PRED,
        _ => B_DC_PRED,
    }
}

/// A key frame's macroblock modes; `above` and `left` the neighbours (a border record outside the frame: DC_PRED).
pub(crate) fn read_kf_modes(bd: &mut BoolDecoder, this: &mut MbInfo, above: &MbInfo, left: &MbInfo) {
    let y_mode = bd.read_tree(&KF_Y_MODE_TREE, &KF_Y_MODE_PROBS) as u8;
    this.y_mode = y_mode;
    if y_mode == B_PRED {
        for i in 0..16 {
            let a = if i < 4 {
                if above.y_mode == B_PRED { above.bmodes[i + 12] } else { block_mode_of(above.y_mode) }
            } else {
                this.bmodes[i - 4]
            };
            let l = if i & 3 == 0 {
                if left.y_mode == B_PRED { left.bmodes[i + 3] } else { block_mode_of(left.y_mode) }
            } else {
                this.bmodes[i - 1]
            };
            this.bmodes[i] = bd.read_tree(&B_MODE_TREE, &KF_B_MODE_PROBS[a as usize][l as usize]) as u8;
        }
    } else {
        this.bmodes = [block_mode_of(y_mode); 16];
    }
    this.uv_mode = bd.read_tree(&UV_MODE_TREE, &KF_UV_MODE_PROBS) as u8;
    this.ref_frame = INTRA_FRAME;
    this.mv = Mv::ZERO;
    this.mvs = [Mv::ZERO; 16];
}

fn read_mv_component(bd: &mut BoolDecoder, p: &[u8; 19]) -> i16 {
    const IS_SHORT: usize = 0;
    const SIGN: usize = 1;
    const SHORT: usize = 2;
    const BITS: usize = 9;
    let mut x: i32;
    if bd.read(p[IS_SHORT]) {
        x = 0;
        for i in 0..3 {
            x += (bd.read(p[BITS + i]) as i32) << i;
        }
        for i in (4..10).rev() {
            x += (bd.read(p[BITS + i]) as i32) << i;
        }
        if x & 0xFFF0 == 0 || bd.read(p[BITS + 3]) {
            x += 8;
        }
    } else {
        x = bd.read_tree(&SMALL_MV_TREE, &p[SHORT..SHORT + 7]);
    }
    if x != 0 && bd.read(p[SIGN]) {
        x = -x;
    }
    (x * 2) as i16
}

fn read_mv(bd: &mut BoolDecoder, probs: &[[u8; 19]; 2]) -> Mv {
    let y = read_mv_component(bd, &probs[0]);
    let x = read_mv_component(bd, &probs[1]);
    Mv { y, x }
}

/// An inter frame's macroblock record. `above_left`, `above` and `left` are the neighbours (border records:
/// intra, zero vectors).
pub(crate) fn read_inter_modes(
    bd: &mut BoolDecoder,
    probs: &ModeProbs,
    this: &mut MbInfo,
    above: &MbInfo,
    left: &MbInfo,
    above_left: &MbInfo,
    bounds: &Bounds,
) {
    if !bd.read(probs.prob_intra) {
        // An intra macroblock in an inter frame: probabilities from the header, no contexts.
        let y_mode = bd.read_tree(&Y_MODE_TREE, probs.y_mode) as u8;
        this.y_mode = y_mode;
        if y_mode == B_PRED {
            for i in 0..16 {
                this.bmodes[i] = bd.read_tree(&B_MODE_TREE, &B_MODE_PROBS) as u8;
            }
        } else {
            this.bmodes = [block_mode_of(y_mode); 16];
        }
        this.uv_mode = bd.read_tree(&UV_MODE_TREE, probs.uv_mode) as u8;
        this.ref_frame = INTRA_FRAME;
        this.mv = Mv::ZERO;
        this.mvs = [Mv::ZERO; 16];
        return;
    }
    this.ref_frame = if bd.read(probs.prob_last) {
        if bd.read(probs.prob_golden) { ALTREF_FRAME } else { GOLDEN_FRAME }
    } else {
        LAST_FRAME
    };
    this.uv_mode = DC_PRED;

    // Find the near vectors (RFC 6386 section 16.3).
    let mut near = [Mv::ZERO; 4];
    let mut cnt = [0i32; 4];
    let mut idx = 0usize;
    let own_bias = probs.sign_bias[this.ref_frame as usize];
    let bias = |mb: &MbInfo, mv: Mv| -> Mv {
        if probs.sign_bias[mb.ref_frame as usize] != own_bias { Mv { y: -mv.y, x: -mv.x } } else { mv }
    };
    if above.ref_frame != INTRA_FRAME {
        if !above.mv.is_zero() {
            idx += 1;
            near[idx] = bias(above, above.mv);
            cnt[idx] += 2;
        } else {
            cnt[0] += 2;
        }
    }
    if left.ref_frame != INTRA_FRAME {
        if !left.mv.is_zero() {
            let mv = bias(left, left.mv);
            if mv != near[idx] {
                idx += 1;
                near[idx] = mv;
            }
            cnt[idx] += 2;
        } else {
            cnt[0] += 2;
        }
    }
    if above_left.ref_frame != INTRA_FRAME {
        if !above_left.mv.is_zero() {
            let mv = bias(above_left, above_left.mv);
            if mv != near[idx] {
                idx += 1;
                near[idx] = mv;
            }
            cnt[idx] += 1;
        } else {
            cnt[0] += 1;
        }
    }
    // Three different vectors: the above-left one counts for the nearest if equal to it.
    if cnt[3] != 0 && near[idx] == near[1] {
        cnt[1] += 1;
    }
    cnt[3] = (above.y_mode == SPLITMV) as i32 * 2
        + (left.y_mode == SPLITMV) as i32 * 2
        + (above_left.y_mode == SPLITMV) as i32;
    if cnt[2] > cnt[1] {
        cnt.swap(1, 2);
        near.swap(1, 2);
    }
    if cnt[1] >= cnt[0] {
        near[0] = near[1];
    }
    let best = bounds.clamp(near[0]);
    let mode_probs = [
        MODE_CONTEXTS[cnt[0] as usize][0],
        MODE_CONTEXTS[cnt[1] as usize][1],
        MODE_CONTEXTS[cnt[2] as usize][2],
        MODE_CONTEXTS[cnt[3] as usize][3],
    ];
    let mode = bd.read_tree(&MV_REF_TREE, &mode_probs) as u8;
    this.y_mode = mode;
    match mode {
        NEARESTMV => this.mv = bounds.clamp(near[1]),
        NEARMV => this.mv = bounds.clamp(near[2]),
        ZEROMV => this.mv = Mv::ZERO,
        NEWMV => {
            let d = read_mv(bd, probs.mv);
            this.mv = Mv { y: d.y.wrapping_add(best.y), x: d.x.wrapping_add(best.x) };
        }
        _ => {
            // SPLITMV.
            let partitioning = bd.read_tree(&SPLIT_MV_TREE, &SPLIT_MV_PROBS) as usize;
            this.partitioning = partitioning as u8;
            let part = &MV_PARTITIONS[partitioning];
            let parts = [2, 2, 4, 16][partitioning];
            for j in 0..parts {
                let k = part.iter().position(|&p| p as usize == j).unwrap();
                let left_mv = if k & 3 == 0 {
                    if left.y_mode == SPLITMV { left.mvs[k + 3] } else { left.mv }
                } else {
                    this.mvs[k - 1]
                };
                let above_mv = if k < 4 {
                    if above.y_mode == SPLITMV { above.mvs[k + 12] } else { above.mv }
                } else {
                    this.mvs[k - 4]
                };
                let lez = left_mv.is_zero();
                let aez = above_mv.is_zero();
                let lea = left_mv == above_mv;
                let ctx = if lea && lez {
                    4
                } else if lea {
                    3
                } else if aez {
                    2
                } else if lez {
                    1
                } else {
                    0
                };
                let mv = match bd.read_tree(&SUB_MV_REF_TREE, &SUB_MV_REF_PROBS[ctx]) {
                    LEFT4X4 => left_mv,
                    ABOVE4X4 => above_mv,
                    ZERO4X4 => Mv::ZERO,
                    _ => {
                        let d = read_mv(bd, probs.mv);
                        Mv { y: d.y.wrapping_add(best.y), x: d.x.wrapping_add(best.x) }
                    }
                };
                for (b, &p) in part.iter().enumerate() {
                    if p as usize == j {
                        this.mvs[b] = mv;
                    }
                }
            }
            this.mv = this.mvs[15];
            return;
        }
    }
    this.mvs = [this.mv; 16];
}
