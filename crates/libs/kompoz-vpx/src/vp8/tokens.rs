//! DCT/WHT coefficient tokens (RFC 6386 section 13): read, dequantized, stored in raster order.

use super::tables::{COEFF_BANDS, ZIGZAG};
use crate::bool_decoder::BoolDecoder;

/// The coefficient probabilities: [block type][band][context][node].
pub(crate) type CoeffProbs = [[[[u8; 11]; 3]; 8]; 4];

/// A macroblock's coefficients: 16 Y blocks, 4 U, 4 V, then Y2.
pub(crate) type MbCoeffs = [[i16; 16]; 25];

/// Dequantization factors (DC, AC) of Y (after Y2 or not), Y2 and chroma.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Dequant {
    pub y: [i16; 2],
    pub y2: [i16; 2],
    pub uv: [i16; 2],
}

/// Which blocks of a macroblock have coefficients: bit `i` set if block `i` (0..25) has any, and whether it has any
/// beyond the first (so the full inverse transform runs, else its DC-only form).
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Nonzero {
    pub any: u32,
    pub ac: u32,
}

const CAT_PROBS: [&[u8]; 6] = [
    &[159],
    &[165, 145],
    &[173, 148, 140],
    &[176, 155, 140, 135],
    &[180, 157, 141, 134, 130],
    &[254, 254, 243, 230, 196, 177, 153, 140, 133, 130, 129],
];
const CAT_BASE: [i32; 6] = [5, 7, 11, 19, 35, 67];

/// One block's tokens; returns (whether any token was read, whether a coefficient past the first was set).
#[inline]
fn read_block(
    bd: &mut BoolDecoder,
    probs: &[[[u8; 11]; 3]; 8],
    ctx: usize,
    first: usize,
    dq: [i16; 2],
    out: &mut [i16; 16],
) -> (bool, bool) {
    let mut c = first;
    let mut p = &probs[COEFF_BANDS[c] as usize][ctx];
    if !bd.read(p[0]) {
        return (false, false);
    }
    let mut ac = false;
    loop {
        if !bd.read(p[1]) {
            // A zero: the next token can't be the end of the block.
            if c == 15 {
                return (true, ac);
            }
            c += 1;
            p = &probs[COEFF_BANDS[c] as usize][0];
            continue;
        }
        let (v, next_ctx) = if !bd.read(p[2]) {
            (1, 1)
        } else {
            let v = if !bd.read(p[3]) {
                if !bd.read(p[4]) {
                    2
                } else if !bd.read(p[5]) {
                    3
                } else {
                    4
                }
            } else {
                let cat = if !bd.read(p[6]) {
                    if !bd.read(p[7]) { 0 } else { 1 }
                } else if !bd.read(p[8]) {
                    if !bd.read(p[9]) { 2 } else { 3 }
                } else if !bd.read(p[10]) {
                    4
                } else {
                    5
                };
                let mut extra = 0;
                for &prob in CAT_PROBS[cat] {
                    extra = (extra << 1) | bd.read(prob) as i32;
                }
                CAT_BASE[cat] + extra
            };
            (v, 2)
        };
        let v = if bd.read_bit() { -v } else { v };
        let q = dq[(c > 0) as usize] as i32;
        out[ZIGZAG[c] as usize] = (v * q) as i16;
        ac |= c > 0;
        if c == 15 {
            return (true, ac);
        }
        c += 1;
        p = &probs[COEFF_BANDS[c] as usize][next_ctx];
        if !bd.read(p[0]) {
            return (true, ac);
        }
    }
}

/// The token contexts of a macroblock row's left edge or of one macroblock column's top: 4 Y, 2 U, 2 V, Y2.
pub(crate) type TokenCtx = [bool; 9];

/// Reads a macroblock's coefficients (zeroed by the caller) into `coeffs`; `has_y2` for the modes with a second
/// order block (all but B_PRED and SPLITMV).
pub(crate) fn read_mb_tokens(
    bd: &mut BoolDecoder,
    probs: &CoeffProbs,
    dq: &Dequant,
    has_y2: bool,
    above: &mut TokenCtx,
    left: &mut TokenCtx,
    coeffs: &mut MbCoeffs,
) -> Nonzero {
    let mut nz = Nonzero::default();
    let (y_type, first) = if has_y2 {
        let ctx = above[8] as usize + left[8] as usize;
        let (any, ac) = read_block(bd, &probs[1], ctx, 0, dq.y2, &mut coeffs[24]);
        above[8] = any;
        left[8] = any;
        nz.any |= (any as u32) << 24;
        nz.ac |= (ac as u32) << 24;
        (0, 1)
    } else {
        (3, 0)
    };
    for i in 0..16 {
        let (x, y) = (i & 3, i >> 2);
        let ctx = above[x] as usize + left[y] as usize;
        let (any, ac) = read_block(bd, &probs[y_type], ctx, first, dq.y, &mut coeffs[i]);
        above[x] = any;
        left[y] = any;
        nz.any |= (any as u32) << i;
        nz.ac |= (ac as u32) << i;
    }
    for i in 16..24 {
        let (base, j) = if i < 20 { (4, i - 16) } else { (6, i - 20) };
        let (x, y) = (base + (j & 1), base + (j >> 1));
        let ctx = above[x] as usize + left[y] as usize;
        let (any, ac) = read_block(bd, &probs[2], ctx, 0, dq.uv, &mut coeffs[i]);
        above[x] = any;
        left[y] = any;
        nz.any |= (any as u32) << i;
        nz.ac |= (ac as u32) << i;
    }
    nz
}

/// A skipped macroblock's contexts: cleared, but Y2's only if the macroblock has a Y2 block.
pub(crate) fn skip_mb_tokens(has_y2: bool, above: &mut TokenCtx, left: &mut TokenCtx) {
    for i in 0..8 {
        above[i] = false;
        left[i] = false;
    }
    if has_y2 {
        above[8] = false;
        left[8] = false;
    }
}
