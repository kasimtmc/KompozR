//! VP9's loop filter (spec section 8.8): edges of transform and prediction blocks smoothed, superblock by
//! superblock in raster order, each plane's vertical edges before its horizontal ones.

use super::header::{LoopFilterParams, SEG_LVL_ALT_L, Segmentation};
use super::tile::{BLOCK_16X16, MiInfo, NUM_8X8_HIGH, NUM_8X8_WIDE};
use crate::frame::Pixel;

/// The filter level for each segment, reference frame and mode type (section 8.8.1).
pub(crate) fn level_lookup(lf: &LoopFilterParams, seg: &Segmentation) -> [[[u8; 2]; 4]; 8] {
    let mut t = [[[0u8; 2]; 4]; 8];
    let shift = lf.level >> 5;
    for (s, ts) in t.iter_mut().enumerate() {
        let mut lvl = lf.level as i32;
        if seg.active(s as u8, SEG_LVL_ALT_L) {
            let d = seg.feature_data[s][SEG_LVL_ALT_L];
            lvl = if seg.abs_or_delta_update { d } else { lvl + d };
            lvl = lvl.clamp(0, 63);
        }
        if !lf.delta_enabled {
            *ts = [[lvl as u8; 2]; 4];
        } else {
            let intra = lvl + (lf.ref_deltas[0] << shift);
            ts[0] = [intra.clamp(0, 63) as u8; 2];
            for r in 1..4 {
                for m in 0..2 {
                    let v = lvl + (lf.ref_deltas[r] << shift) + (lf.mode_deltas[m] << shift);
                    ts[r][m] = v.clamp(0, 63) as u8;
                }
            }
        }
    }
    t
}

/// What the filter needs of the frame.
pub(crate) struct LfFrame<'a> {
    pub mi: &'a [MiInfo],
    pub mi_rows: usize,
    pub mi_cols: usize,
    pub lvl: [[[u8; 2]; 4]; 8],
    pub sharpness: u8,
    pub bd: u8,
}

/// The uv transform size of a block (spec get_uv_tx_size).
#[inline]
pub(crate) fn uv_tx_size(size: u8, tx: u8, ssx: usize, ssy: usize) -> u8 {
    if size < 3 {
        return 0;
    }
    let uv = super::tile::plane_block_size(size, ssx, ssy);
    tx.min(super::tile::MAX_TXSIZE[uv as usize])
}

#[inline(always)]
fn filter_sample<T: Pixel>(
    d: &mut [T],
    pos: usize,
    step: usize,
    size: u8,
    limit: i32,
    blimit: i32,
    thresh: i32,
    bd: u8,
) {
    let px = |k: isize| d[(pos as isize + k * step as isize) as usize].get();
    let sh = bd - 8;
    let (q0, q1, q2, q3) = (px(0), px(1), px(2), px(3));
    let (p0, p1, p2, p3) = (px(-1), px(-2), px(-3), px(-4));
    let limit_bd = limit << sh;
    let blimit_bd = blimit << sh;
    if (p3 - p2).abs() > limit_bd
        || (p2 - p1).abs() > limit_bd
        || (p1 - p0).abs() > limit_bd
        || (q1 - q0).abs() > limit_bd
        || (q2 - q1).abs() > limit_bd
        || (q3 - q2).abs() > limit_bd
        || (p0 - q0).abs() * 2 + (p1 - q1).abs() / 2 > blimit_bd
    {
        return;
    }
    let one = 1 << sh;
    let flat = size >= 1
        && (p1 - p0).abs() <= one
        && (q1 - q0).abs() <= one
        && (p2 - p0).abs() <= one
        && (q2 - q0).abs() <= one
        && (p3 - p0).abs() <= one
        && (q3 - q0).abs() <= one;
    if size == 0 || !flat {
        let thresh_bd = thresh << sh;
        let hev = (p1 - p0).abs() > thresh_bd || (q1 - q0).abs() > thresh_bd;
        let lo = -(1 << (bd - 1));
        let hi = (1 << (bd - 1)) - 1;
        let c = |v: i32| v.clamp(lo, hi);
        let off = 0x80 << sh;
        let (ps1, ps0, qs0, qs1) = (p1 - off, p0 - off, q0 - off, q1 - off);
        let mut f = if hev { c(ps1 - qs1) } else { 0 };
        f = c(f + 3 * (qs0 - ps0));
        let f1 = c(f + 4) >> 3;
        let f2 = c(f + 3) >> 3;
        let s = |k: isize, v: i32, d: &mut [T]| d[(pos as isize + k * step as isize) as usize] = T::put(v);
        s(0, c(qs0 - f1) + off, d);
        s(-1, c(ps0 + f2) + off, d);
        if !hev {
            let f = (f1 + 1) >> 1;
            s(1, c(qs1 - f) + off, d);
            s(-2, c(ps1 + f) + off, d);
        }
        return;
    }
    let flat2 = size >= 2 && {
        let mut ok = true;
        for k in 4..8 {
            if (px(k) - q0).abs() > one || (px(-1 - k) - p0).abs() > one {
                ok = false;
                break;
            }
        }
        ok
    };
    let log2 = if flat2 { 4 } else { 3 };
    let n: isize = (1 << (log2 - 1)) - 1;
    let mut v = [0i32; 16];
    for k in -(n + 1)..=n {
        v[(k + 8) as usize] = px(k);
    }
    let mut f = [0i32; 16];
    for i in -n..n {
        let mut t = v[(i + 8) as usize];
        for j in -n..=n {
            let p = (i + j).clamp(-(n + 1), n);
            t += v[(p + 8) as usize];
        }
        f[(i + 8) as usize] = (t + (1 << (log2 - 1))) >> log2;
    }
    for i in -n..n {
        d[(pos as isize + i * step as isize) as usize] = T::put(f[(i + 8) as usize]);
    }
}

/// Filters plane `plane` (`data`, `stride`) of the frame, subsampled by (`ssx`, `ssy`).
pub(crate) fn filter_plane<T: Pixel>(f: &LfFrame, data: &mut [T], stride: usize, plane: usize, ssx: usize, ssy: usize) {
    let (sx, sy) = if plane == 0 { (0, 0) } else { (ssx, ssy) };
    for row in (0..f.mi_rows).step_by(8) {
        for col in (0..f.mi_cols).step_by(8) {
            for pass in 0..2 {
                filter_superblock(f, data, stride, plane, pass, row, col, sx, sy);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn filter_superblock<T: Pixel>(
    f: &LfFrame,
    data: &mut [T],
    stride: usize,
    plane: usize,
    pass: usize,
    row: usize,
    col: usize,
    sx: usize,
    sy: usize,
) {
    let sub = if pass == 0 { sx } else { sy };
    let edge_len = if pass == 0 { 64 >> sy } else { 64 >> sx };
    // Samples along the edge that share one 8x8 block (in luma units, then in this plane's).
    let group = if pass == 0 { 8 >> sy } else { 8 >> sx };
    let mi_cols = f.mi_cols;
    let mi_rows = f.mi_rows;
    for edge in 0..(16 >> sub) {
        let mut i = 0;
        while i < edge_len {
            let (x, y) = if pass == 0 {
                (col * 8 + edge * (4 << sx), row * 8 + (i << sy))
            } else {
                (col * 8 + (i << sx), row * 8 + edge * (4 << sy))
            };
            let on_screen = x < 8 * mi_cols && y < 8 * mi_rows && !(pass == 0 && x == 0) && !(pass == 1 && y == 0);
            if !on_screen {
                i += group;
                continue;
            }
            let loop_col = ((x >> 3) >> sx) << sx;
            let loop_row = ((y >> 3) >> sy) << sy;
            let m = &f.mi[loop_row * mi_cols + loop_col];
            let mi_size = m.size;
            let tx = if plane > 0 { uv_tx_size(mi_size, m.tx_size, sx, sy) } else { m.tx_size };
            let sb_size = if sub == 0 { mi_size } else { mi_size.max(BLOCK_16X16) };
            let is_intra = m.ref_frame[0] <= 0;
            let block_edge = if pass == 0 {
                x % (8 * NUM_8X8_WIDE[sb_size as usize] as usize) == 0
            } else {
                y % (8 * NUM_8X8_HIGH[sb_size as usize] as usize) == 0
            };
            let tx_edge = if pass == 1 && sx == 1 && mi_cols & 1 == 1 && edge & 1 == 1 && x + 8 >= mi_cols * 8 {
                false
            } else {
                edge % (1 << tx) == 0
            };
            let is32 = edge % 8 == 0;
            let apply = block_edge || (tx_edge && (is_intra || !m.skip));
            // Filter size (section 8.8.3).
            let base = if tx == 0 && is32 { 1 } else { tx.min(2) };
            let size = if pass == 0 && sx == 1 && base == 2 && x >> 3 == mi_cols - 1 {
                1
            } else if pass == 1 && sy == 1 && base == 2 && y >> 3 == mi_rows - 1 {
                1
            } else {
                base
            };
            // Strength (section 8.8.4).
            let mode_type = matches!(m.y_mode, 10 | 11 | 13) as usize;
            let lvl = f.lvl[m.segment_id as usize][m.ref_frame[0].max(0) as usize][mode_type] as i32;
            if apply && lvl > 0 {
                let shift = if f.sharpness > 4 {
                    2
                } else if f.sharpness > 0 {
                    1
                } else {
                    0
                };
                let limit = if f.sharpness > 0 {
                    (lvl >> shift).clamp(1, 9 - f.sharpness as i32)
                } else {
                    (lvl >> shift).max(1)
                };
                let blimit = 2 * (lvl + 2) + limit;
                let thresh = lvl >> 4;
                let px = x >> sx;
                let py = y >> sy;
                for k in 0..group.min(edge_len - i) {
                    let (pos, step) =
                        if pass == 0 { ((py + k) * stride + px, 1) } else { (py * stride + px + k, stride) };
                    filter_sample(data, pos, step, size, limit, blimit, thresh, f.bd);
                }
            }
            i += group;
        }
    }
}
