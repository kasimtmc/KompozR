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

/// A filter level's limits, scaled to the bit depth (section 8.8.4).
#[derive(Clone, Copy)]
struct Limits {
    limit: i32,
    blimit: i32,
    thresh: i32,
}

impl Limits {
    fn new(lvl: i32, sharpness: u8, bd: u8) -> Limits {
        let shift = if sharpness > 4 {
            2
        } else if sharpness > 0 {
            1
        } else {
            0
        };
        let limit = if sharpness > 0 { (lvl >> shift).clamp(1, 9 - sharpness as i32) } else { (lvl >> shift).max(1) };
        let blimit = 2 * (lvl + 2) + limit;
        let sh = bd - 8;
        Limits { limit: limit << sh, blimit: blimit << sh, thresh: (lvl >> 4) << sh }
    }
}

const LANES: usize = 8;

/// Filters across one edge for up to eight samples along it that share an 8x8 block (so one filter size and
/// strength): sample `lane` of the edge is at `pos + lane * lane_step`, and the samples across the edge are `step`
/// apart. `size` 0 is the 4-tap filter, 1 up to the 8-tap one, 2 up to the 16-tap one (section 8.8.5 onwards).
/// Lane-wise and branch-free within a group, so it compiles to vector code.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn filter_group<T: Pixel>(
    d: &mut [T],
    pos: usize,
    step: usize,
    lane_step: usize,
    lanes: usize,
    size: u8,
    l: &Limits,
    bd: u8,
) {
    // v[8 + k][lane]: sample k after the edge (k < 0: before it).
    let n = if size == 2 { 8 } else { 4 };
    let first = pos - n * step;
    let mut v = [[0i32; LANES]; 16];
    for k in 0..2 * n {
        let row = first + k * step;
        for (lane, x) in v[8 - n + k].iter_mut().enumerate().take(lanes) {
            *x = d[row + lane * lane_step].get();
        }
    }
    let one = 1 << (bd - 8);
    let mut mask = [false; LANES];
    let mut flat = [false; LANES];
    let mut flat2 = [false; LANES];
    let mut hev = [false; LANES];
    for lane in 0..LANES {
        let a = |k: usize| v[k][lane];
        let (p3, p2, p1, p0, q0, q1, q2, q3) = (a(4), a(5), a(6), a(7), a(8), a(9), a(10), a(11));
        mask[lane] = (p3 - p2).abs() <= l.limit
            && (p2 - p1).abs() <= l.limit
            && (p1 - p0).abs() <= l.limit
            && (q1 - q0).abs() <= l.limit
            && (q2 - q1).abs() <= l.limit
            && (q3 - q2).abs() <= l.limit
            && (p0 - q0).abs() * 2 + (p1 - q1).abs() / 2 <= l.blimit;
        flat[lane] = size >= 1
            && (p1 - p0).abs() <= one
            && (q1 - q0).abs() <= one
            && (p2 - p0).abs() <= one
            && (q2 - q0).abs() <= one
            && (p3 - p0).abs() <= one
            && (q3 - q0).abs() <= one;
        flat2[lane] = size == 2
            && (a(12) - q0).abs() <= one
            && (a(13) - q0).abs() <= one
            && (a(14) - q0).abs() <= one
            && (a(15) - q0).abs() <= one
            && (a(3) - p0).abs() <= one
            && (a(2) - p0).abs() <= one
            && (a(1) - p0).abs() <= one
            && (a(0) - p0).abs() <= one;
        hev[lane] = (p1 - p0).abs() > l.thresh || (q1 - q0).abs() > l.thresh;
    }
    let live = &mask[..lanes];
    if !live.iter().any(|&m| m) {
        return;
    }
    // The results, as the samples are unless a filter changes them.
    let mut out = v;
    // The 4-tap filter.
    let lo = -(1 << (bd - 1));
    let hi = (1 << (bd - 1)) - 1;
    let off = 0x80 << (bd - 8);
    for lane in 0..LANES {
        let c = |x: i32| x.clamp(lo, hi);
        let (ps1, ps0, qs0, qs1) = (v[6][lane] - off, v[7][lane] - off, v[8][lane] - off, v[9][lane] - off);
        let h = hev[lane];
        let f = c(if h { c(ps1 - qs1) } else { 0 } + 3 * (qs0 - ps0));
        let f1 = c(f + 4) >> 3;
        let f2 = c(f + 3) >> 3;
        let f3 = if h { 0 } else { (f1 + 1) >> 1 };
        out[8][lane] = c(qs0 - f1) + off;
        out[7][lane] = c(ps0 + f2) + off;
        out[9][lane] = c(qs1 - f3) + off;
        out[6][lane] = c(ps1 + f3) + off;
    }
    // The 8-tap flat filter.
    if size >= 1 && flat[..lanes].iter().zip(live).any(|(&f, &m)| f && m) {
        for lane in 0..LANES {
            if !flat[lane] {
                continue;
            }
            let a = |k: usize| v[k][lane];
            let (p3, p2, p1, p0, q0, q1, q2, q3) = (a(4), a(5), a(6), a(7), a(8), a(9), a(10), a(11));
            out[5][lane] = (3 * p3 + 2 * p2 + p1 + p0 + q0 + 4) >> 3;
            out[6][lane] = (2 * p3 + p2 + 2 * p1 + p0 + q0 + q1 + 4) >> 3;
            out[7][lane] = (p3 + p2 + p1 + 2 * p0 + q0 + q1 + q2 + 4) >> 3;
            out[8][lane] = (p2 + p1 + p0 + 2 * q0 + q1 + q2 + q3 + 4) >> 3;
            out[9][lane] = (p1 + p0 + q0 + 2 * q1 + q2 + 2 * q3 + 4) >> 3;
            out[10][lane] = (p0 + q0 + q1 + 2 * q2 + 3 * q3 + 4) >> 3;
        }
    }
    // The 16-tap flat filter: output i (-7..7) is (v[i] + the sum of v over i-7..=i+7, clamped to the taps) >> 4,
    // rounded; a running sum.
    if size == 2 && flat2[..lanes].iter().zip(&flat[..lanes]).zip(live).any(|((&f2, &f), &m)| f2 && f && m) {
        for lane in 0..LANES {
            if !(flat2[lane] && flat[lane]) {
                continue;
            }
            let at = |k: isize| v[(k.clamp(-8, 7) + 8) as usize][lane];
            let mut sum: i32 = (-14..=0).map(at).sum();
            for i in -7..7isize {
                out[(i + 8) as usize][lane] = (sum + at(i) + 8) >> 4;
                sum += at(i + 8) - at(i - 7);
            }
        }
    }
    // Write back the samples a filter may have changed, in lanes it applies to.
    let (from, to) = if size == 2 {
        (1, 15)
    } else if size == 1 {
        (5, 11)
    } else {
        (6, 10)
    };
    for k in from..to {
        let row = first + (k + n - 8) * step;
        for lane in 0..lanes {
            if mask[lane] {
                d[row + lane * lane_step] = T::put(out[k][lane]);
            }
        }
    }
}

crate::simd::multiversion! {
    /// Filters plane `plane` (`data`, `stride`) of the frame, subsampled by (`ssx`, `ssy`).
    pub(crate) fn filter_plane<T: Pixel>(
        f: &LfFrame,
        data: &mut [T],
        stride: usize,
        plane: usize,
        ssx: usize,
        ssy: usize,
    ) => filter_plane_impl
}

#[inline(always)]
fn filter_plane_impl<T: Pixel>(f: &LfFrame, data: &mut [T], stride: usize, plane: usize, ssx: usize, ssy: usize) {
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
#[inline(always)]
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
            // A 16-wide filter at a subsampled plane's last 8x8 column (row) is cut down to the 8-wide one.
            let last_col = pass == 0 && sx == 1 && x >> 3 == mi_cols - 1;
            let last_row = pass == 1 && sy == 1 && y >> 3 == mi_rows - 1;
            let size = if base == 2 && (last_col || last_row) { 1 } else { base };
            // Strength (section 8.8.4).
            let mode_type = matches!(m.y_mode, 10 | 11 | 13) as usize;
            let lvl = f.lvl[m.segment_id as usize][m.ref_frame[0].max(0) as usize][mode_type] as i32;
            if apply && lvl > 0 {
                let l = Limits::new(lvl, f.sharpness, f.bd);
                let px = x >> sx;
                let py = y >> sy;
                let lanes = group.min(edge_len - i);
                if pass == 0 {
                    filter_group(data, py * stride + px, 1, stride, lanes, size, &l, f.bd);
                } else {
                    filter_group(data, py * stride + px, stride, 1, lanes, size, &l, f.bd);
                }
            }
            i += group;
        }
    }
}
