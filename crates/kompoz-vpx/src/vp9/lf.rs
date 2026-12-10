//! VP9's loop filter (spec section 8.8): edges of transform and prediction blocks smoothed, superblock by
//! superblock in raster order, each plane's vertical edges before its horizontal ones.

use super::header::{LoopFilterParams, SEG_LVL_ALT_L, Segmentation};
use super::tile::{BLOCK_16X16, MiInfo, NUM_8X8_HIGH, NUM_8X8_WIDE};
use crate::frame::Pixel;
use crate::wavefront::{AbortOnUnwind, Halo};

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
pub(crate) struct LfFrame {
    pub mi_rows: usize,
    pub mi_cols: usize,
    pub lvl: [[[u8; 2]; 4]; 8],
    /// Each filter level's limits.
    pub limits: [Limits; 64],
    pub bd: u8,
    pub ssx: usize,
    pub ssy: usize,
    /// How many superblock columns a row's filter waits for at a time on the row above (libvpx's sync range).
    pub nsync: usize,
}

impl LfFrame {
    pub fn sb_cols(&self) -> usize {
        self.mi_cols.div_ceil(8)
    }

    /// A superblock's width and height in plane `plane`'s samples.
    fn sb_size(&self, plane: usize) -> (usize, usize) {
        if plane == 0 { (64, 64) } else { (64 >> self.ssx, 64 >> self.ssy) }
    }
}

/// libvpx's `get_sync_range`: how many superblocks a row's filter waits for at a time on the row above.
pub(crate) fn sync_range(width: u32) -> usize {
    match width {
        0..640 => 1,
        640..=1280 => 2,
        1281..=4096 => 4,
        _ => 8,
    }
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
pub(crate) struct Limits {
    limit: i32,
    blimit: i32,
    thresh: i32,
}

impl Limits {
    /// Every level's limits, for a sharpness and bit depth.
    pub fn table(sharpness: u8, bd: u8) -> [Limits; 64] {
        std::array::from_fn(|lvl| Limits::new(lvl as i32, sharpness, bd))
    }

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

/// The most samples along an edge filtered at once: a superblock's side.
const LANES: usize = 64;

/// A lane's filter size when no filter applies there.
const NONE: u8 = 3;

/// The filter of each sample along an edge (`LANES` at most; libvpx builds the same from its per-superblock edge
/// masks): its size (0: 4-tap, 1: up to 8-tap, 2: up to 16-tap, [`NONE`]: not filtered) and its level's limits.
struct EdgeParams {
    size: [u8; LANES],
    limit: [i32; LANES],
    blimit: [i32; LANES],
    thresh: [i32; LANES],
}

impl EdgeParams {
    fn new() -> EdgeParams {
        EdgeParams { size: [NONE; LANES], limit: [0; LANES], blimit: [0; LANES], thresh: [0; LANES] }
    }

    fn set(&mut self, lanes: std::ops::Range<usize>, size: u8, l: &Limits) {
        self.size[lanes.clone()].fill(size);
        self.limit[lanes.clone()].fill(l.limit);
        self.blimit[lanes.clone()].fill(l.blimit);
        self.thresh[lanes].fill(l.thresh);
    }
}

/// The samples an edge's filter reads and writes: `lanes` samples along the edge, and across it, sample `k`
/// (0..2n: n before the edge, then n after it). The kinds below differ in where those samples are: a vertical or a
/// horizontal edge, and whether the samples before it are in other rows (the superblock row above, kept in its
/// [`Halo`]) or another tile column's rows.
trait Edge<T: Pixel> {
    fn load(&self, k: usize, lanes: usize, dst: &mut [i32; LANES]);
    fn store(&mut self, k: usize, lanes: usize, src: &[i32; LANES]);

    /// Loads samples `0..2n` across into `v[8 - n..8 + n]`.
    #[inline(always)]
    fn load_all(&self, n: usize, lanes: usize, v: &mut [[i32; LANES]; 16]) {
        for k in 0..2 * n {
            self.load(k, lanes, &mut v[8 - n + k]);
        }
    }

    /// Stores `out[from..to]` (samples `from + n - 8..` across).
    #[inline(always)]
    fn store_all(&mut self, n: usize, lanes: usize, out: &[[i32; LANES]; 16], from: usize, to: usize) {
        for k in from..to {
            self.store(k + n - 8, lanes, &out[k]);
        }
    }
}

/// A vertical edge: lane `lane` is row `rows[lane]`, sample `k` across is at `col + k` in it.
struct VEdge<'s, 'r, T> {
    rows: &'s mut [&'r mut [T]],
    col: usize,
}

impl<T: Pixel> Edge<T> for VEdge<'_, '_, T> {
    // A row's samples across the edge are side by side: each row is read (written) once, all of them.
    #[inline(always)]
    fn load_all(&self, n: usize, lanes: usize, v: &mut [[i32; LANES]; 16]) {
        for (l, row) in self.rows[..lanes].iter().enumerate() {
            for (k, s) in row[self.col..self.col + 2 * n].iter().enumerate() {
                v[8 - n + k][l] = s.get();
            }
        }
    }

    #[inline(always)]
    fn store_all(&mut self, n: usize, lanes: usize, out: &[[i32; LANES]; 16], from: usize, to: usize) {
        let first = self.col + from + n - 8;
        for (l, row) in self.rows[..lanes].iter_mut().enumerate() {
            for (k, s) in row[first..first + to - from].iter_mut().enumerate() {
                *s = T::put(out[from + k][l]);
            }
        }
    }

    #[inline(always)]
    fn load(&self, k: usize, lanes: usize, dst: &mut [i32; LANES]) {
        for (d, row) in dst.iter_mut().zip(&self.rows[..lanes]) {
            *d = row[self.col + k].get();
        }
    }

    #[inline(always)]
    fn store(&mut self, k: usize, lanes: usize, src: &[i32; LANES]) {
        for (s, row) in src.iter().zip(&mut self.rows[..lanes]) {
            row[self.col + k] = T::put(*s);
        }
    }
}

/// A vertical edge at a tile column's left side: the samples before it end `left`'s rows (the tile column to the
/// left), those after it start `own`'s.
struct VSplit<'s, 'r, T> {
    left: &'s mut [&'r mut [T]],
    own: &'s mut [&'r mut [T]],
    n: usize,
}

impl<T: Pixel> Edge<T> for VSplit<'_, '_, T> {
    #[inline(always)]
    fn load(&self, k: usize, lanes: usize, dst: &mut [i32; LANES]) {
        for lane in 0..lanes {
            let left = &self.left[lane];
            dst[lane] = if k < self.n { left[left.len() - self.n + k] } else { self.own[lane][k - self.n] }.get();
        }
    }

    #[inline(always)]
    fn store(&mut self, k: usize, lanes: usize, src: &[i32; LANES]) {
        for lane in 0..lanes {
            let s = if k < self.n {
                let left = &mut self.left[lane];
                let at = left.len() - self.n + k;
                &mut left[at]
            } else {
                &mut self.own[lane][k - self.n]
            };
            *s = T::put(src[lane]);
        }
    }
}

/// A horizontal edge: sample `k` across is row `rows[k]`, lane `lane` at `col + lane` in it.
struct HEdge<'s, 'r, T> {
    rows: &'s mut [&'r mut [T]],
    col: usize,
}

impl<T: Pixel> Edge<T> for HEdge<'_, '_, T> {
    #[inline(always)]
    fn load(&self, k: usize, lanes: usize, dst: &mut [i32; LANES]) {
        for (d, s) in dst.iter_mut().zip(&self.rows[k][self.col..self.col + lanes]) {
            *d = s.get();
        }
    }

    #[inline(always)]
    fn store(&mut self, k: usize, lanes: usize, src: &[i32; LANES]) {
        for (d, s) in self.rows[k][self.col..self.col + lanes].iter_mut().zip(src) {
            *d = T::put(*s);
        }
    }
}

/// A horizontal edge at a superblock row's top: the rows before it are the row above's last ones (`above`, the
/// halo's eight rows `stride` apart, `n` of them read: samples at `acol`), the rows after it this row's (`own`,
/// samples at `ocol`).
struct HSplit<'s, 'r, T> {
    above: &'s mut [T],
    stride: usize,
    own: &'s mut [&'r mut [T]],
    n: usize,
    acol: usize,
    ocol: usize,
}

impl<T: Pixel> HSplit<'_, '_, T> {
    #[inline(always)]
    fn row(&mut self, k: usize, lanes: usize) -> &mut [T] {
        if k < self.n {
            let at = (8 - self.n + k) * self.stride + self.acol;
            &mut self.above[at..at + lanes]
        } else {
            &mut self.own[k - self.n][self.ocol..self.ocol + lanes]
        }
    }
}

impl<T: Pixel> Edge<T> for HSplit<'_, '_, T> {
    #[inline(always)]
    fn load(&self, k: usize, lanes: usize, dst: &mut [i32; LANES]) {
        let row = if k < self.n {
            let at = (8 - self.n + k) * self.stride + self.acol;
            &self.above[at..at + lanes]
        } else {
            &self.own[k - self.n][self.ocol..self.ocol + lanes]
        };
        for (d, s) in dst.iter_mut().zip(row) {
            *d = s.get();
        }
    }

    #[inline(always)]
    fn store(&mut self, k: usize, lanes: usize, src: &[i32; LANES]) {
        for (d, s) in self.row(k, lanes).iter_mut().zip(src) {
            *d = T::put(*s);
        }
    }
}

/// Filters across one edge, all its `lanes` samples at once, each lane with its own filter size and strength
/// (`p`; section 8.8.5 onwards). It reads `n` samples on each side (8 if a lane has the 16-tap filter, else 4).
/// Lane-wise and branch-free (every filter computed, the lane's chosen), so it compiles to vector code as wide as
/// the target has, as libvpx's SIMD filters across a superblock's edge do.
#[inline(always)]
fn filter_edge<T: Pixel>(e: &mut impl Edge<T>, lanes: usize, p: &EdgeParams, bd: u8) {
    // A subsampled plane's edges are half a superblock long: only their lanes are computed.
    if lanes == LANES {
        filter_lanes::<T, LANES>(e, p, bd)
    } else {
        debug_assert_eq!(lanes, LANES / 2);
        filter_lanes::<T, { LANES / 2 }>(e, p, bd)
    }
}

#[inline(always)]
fn filter_lanes<T: Pixel, const L: usize>(e: &mut impl Edge<T>, p: &EdgeParams, bd: u8) {
    let lanes = L;
    let big = p.size[..lanes].contains(&2);
    let eight = big || p.size[..lanes].contains(&1);
    let n = if big { 8 } else { 4 };
    // v[8 + k][lane]: sample k after the edge (k < 0: before it).
    let mut v = [[0i32; LANES]; 16];
    e.load_all(n, lanes, &mut v);
    let one = 1 << (bd - 8);
    let lo = -(1 << (bd - 1));
    let hi = (1 << (bd - 1)) - 1;
    let off = 0x80 << (bd - 8);
    let mut out = v;
    let mut mask = [false; LANES];
    let mut flat = [false; LANES];
    for l in 0..L {
        let a = |k: usize| v[k][l];
        let (p3, p2, p1, p0, q0, q1, q2, q3) = (a(4), a(5), a(6), a(7), a(8), a(9), a(10), a(11));
        let lim = p.limit[l];
        let m = p.size[l] != NONE
            && (p3 - p2).abs() <= lim
            && (p2 - p1).abs() <= lim
            && (p1 - p0).abs() <= lim
            && (q1 - q0).abs() <= lim
            && (q2 - q1).abs() <= lim
            && (q3 - q2).abs() <= lim
            && (p0 - q0).abs() * 2 + (p1 - q1).abs() / 2 <= p.blimit[l];
        let f = p.size[l] >= 1
            && (p1 - p0).abs() <= one
            && (q1 - q0).abs() <= one
            && (p2 - p0).abs() <= one
            && (q2 - q0).abs() <= one
            && (p3 - p0).abs() <= one
            && (q3 - q0).abs() <= one;
        mask[l] = m;
        flat[l] = f && m;
        // The 4-tap filter (where the lane's filter is not flat).
        let h = (p1 - p0).abs() > p.thresh[l] || (q1 - q0).abs() > p.thresh[l];
        let c = |x: i32| x.clamp(lo, hi);
        let (ps1, ps0, qs0, qs1) = (p1 - off, p0 - off, q0 - off, q1 - off);
        let fv = c(if h { c(ps1 - qs1) } else { 0 } + 3 * (qs0 - ps0));
        let f1 = c(fv + 4) >> 3;
        let f2 = c(fv + 3) >> 3;
        let f3 = if h { 0 } else { (f1 + 1) >> 1 };
        if m {
            out[8][l] = c(qs0 - f1) + off;
            out[7][l] = c(ps0 + f2) + off;
            out[9][l] = c(qs1 - f3) + off;
            out[6][l] = c(ps1 + f3) + off;
        }
    }
    // The 8-tap flat filter.
    if eight {
        for l in 0..L {
            let a = |k: usize| v[k][l];
            let (p3, p2, p1, p0, q0, q1, q2, q3) = (a(4), a(5), a(6), a(7), a(8), a(9), a(10), a(11));
            if flat[l] {
                out[5][l] = (3 * p3 + 2 * p2 + p1 + p0 + q0 + 4) >> 3;
                out[6][l] = (2 * p3 + p2 + 2 * p1 + p0 + q0 + q1 + 4) >> 3;
                out[7][l] = (p3 + p2 + p1 + 2 * p0 + q0 + q1 + q2 + 4) >> 3;
                out[8][l] = (p2 + p1 + p0 + 2 * q0 + q1 + q2 + q3 + 4) >> 3;
                out[9][l] = (p1 + p0 + q0 + 2 * q1 + q2 + 2 * q3 + 4) >> 3;
                out[10][l] = (p0 + q0 + q1 + 2 * q2 + 3 * q3 + 4) >> 3;
            }
        }
    }
    // The 16-tap flat filter: output i (-7..7) is (v[i] + the sum of v over i-7..=i+7, clamped to the taps) >> 4,
    // rounded.
    if big {
        let mut flat2 = [false; LANES];
        for l in 0..L {
            let a = |k: usize| v[k][l];
            let (p0, q0) = (a(7), a(8));
            flat2[l] = flat[l]
                && p.size[l] == 2
                && (a(12) - q0).abs() <= one
                && (a(13) - q0).abs() <= one
                && (a(14) - q0).abs() <= one
                && (a(15) - q0).abs() <= one
                && (a(3) - p0).abs() <= one
                && (a(2) - p0).abs() <= one
                && (a(1) - p0).abs() <= one
                && (a(0) - p0).abs() <= one;
        }
        if flat2.iter().any(|&f| f) {
            let mut sum = [0i32; LANES];
            for k in 0..=7 {
                let w = if k == 0 { 7 } else { 1 };
                for l in 0..L {
                    sum[l] += w * v[k][l];
                }
            }
            // sum = v[-8] * 7 + v[-7] + ... + v[-1] + v[0] (the window of output -7 is -14..=0, its taps below
            // -8 clamped to -8).
            for l in 0..L {
                sum[l] += v[8][l];
            }
            for i in -7..7isize {
                let at = |k: isize| (k.clamp(-8, 7) + 8) as usize;
                for l in 0..L {
                    if flat2[l] {
                        out[at(i)][l] = (sum[l] + v[at(i)][l] + 8) >> 4;
                    }
                    sum[l] += v[at(i + 8)][l] - v[at(i - 7)][l];
                }
            }
        }
    }
    // Write back the samples a filter may have changed (the others are written as they were).
    let (from, to) = if big {
        (1, 15)
    } else if eight {
        (5, 11)
    } else {
        (6, 10)
    };
    e.store_all(n, lanes, &out, from, to);
}

/// One tile column's share of a superblock row (all of its rows, in every plane, and its mode info), handed by
/// the tile column's decoder to the loop filter once the decoder no longer reads it (it has decoded the next
/// superblock row, whose intra prediction sees this row's last samples unfiltered).
pub(crate) struct BandPiece<'a, T> {
    /// Each plane's rows of the superblock row, from sample `x0[plane]` to the tile column's end.
    pub planes: [Vec<&'a mut [T]>; 3],
    pub x0: [usize; 3],
    /// The superblock row's mode-info rows, from column `mi_x0` to the tile column's end.
    pub mi: Vec<&'a [MiInfo]>,
    pub mi_x0: usize,
}

/// A superblock row's halo ([`Halo`]): per superblock column, its last eight rows of luma, then eight of each
/// chroma plane (eight: the most the next row's filter reads above its top edge).
pub(crate) fn new_halo<T: Pixel>(f: &LfFrame) -> Halo<T> {
    Halo::new(f.sb_cols(), halo_offset(f, 3), f.nsync)
}

/// Where plane `plane`'s rows are in a halo cell.
fn halo_offset(f: &LfFrame, plane: usize) -> usize {
    (0..plane).map(|p| 8 * f.sb_size(p).0).sum()
}

/// Copies column `c`'s last rows from the row's pieces into its halo cell.
fn fill<T: Pixel>(halo: &Halo<T>, f: &LfFrame, c: usize, pieces: &[BandPiece<T>], tile_of: &[usize]) {
    let piece = &pieces[tile_of[c]];
    let mut cell = halo.cell(c);
    for p in 0..3 {
        let (w, h) = f.sb_size(p);
        let x = c * w - piece.x0[p];
        let off = halo_offset(f, p);
        for (dst, src) in cell[off..off + 8 * w].chunks_exact_mut(w).zip(&piece.planes[p][h - 8..h]) {
            dst.copy_from_slice(&src[x..x + w]);
        }
    }
}

/// Puts superblock row `k`'s halo back into the frame's planes.
pub(crate) fn write_back<T: Pixel>(
    halo: &Halo<T>,
    f: &LfFrame,
    k: usize,
    planes: &mut [&mut [T]; 3],
    strides: &[usize; 3],
) {
    write_back_with(halo, f, |p, r, x, src| {
        let at = (k * f.sb_size(p).1 + r) * strides[p] + x;
        planes[p][at..at + src.len()].copy_from_slice(src);
    });
}

/// Hands a superblock row's halo back, row by row: `put(plane, row in the superblock row, first column, samples)`.
pub(crate) fn write_back_with<T: Pixel>(halo: &Halo<T>, f: &LfFrame, mut put: impl FnMut(usize, usize, usize, &[T])) {
    for c in 0..halo.cols() {
        let cell = halo.cell(c);
        for p in 0..3 {
            let (w, h) = f.sb_size(p);
            let off = halo_offset(f, p);
            for (r, src) in cell[off..off + 8 * w].chunks_exact(w).enumerate() {
                put(p, h - 8 + r, c * w, src);
            }
        }
    }
}

/// Filters superblock row `k` (every plane), its pieces `pieces` (in column order; `tile_of[c]`: the piece of
/// superblock column `c`): superblock by superblock in raster order, each plane's vertical edges before its
/// horizontal ones (section 8.8). `above`: the row above's halo (its last rows, which this row's top edges filter),
/// waited for column by column; `below`: this row's halo, published for the next row. False if the row above's
/// filter stopped (this row then is not finished).
pub(crate) fn filter_band<T: Pixel>(
    f: &LfFrame,
    k: usize,
    pieces: &mut [BandPiece<T>],
    tile_of: &[usize],
    above: Option<&Halo<T>>,
    below: Option<&Halo<T>>,
) -> bool {
    let _guard = AbortOnUnwind(below);
    let sb_cols = f.sb_cols();
    for c in 0..sb_cols {
        if let Some(a) = above
            && !a.wait_for(c)
        {
            if let Some(b) = below {
                b.abort();
            }
            return false;
        }
        let mut cell = above.map(|a| a.cell(c));
        let (before, rest) = pieces.split_at_mut(tile_of[c]);
        let piece = &mut rest[0];
        let mut left_piece = before.last_mut();
        for p in 0..3 {
            let (w, h) = f.sb_size(p);
            let off = halo_offset(f, p);
            let mut sb = SbPlane {
                rows: &mut piece.planes[p][..h],
                base: c * w - piece.x0[p],
                left: match left_piece.as_deref_mut() {
                    Some(lp) => &mut lp.planes[p][..h],
                    None => &mut [],
                },
                above: match cell.as_deref_mut() {
                    Some(cell) => &mut cell[off..off + 8 * w],
                    None => &mut [],
                },
                width: w,
            };
            filter_sb_plane(f, &mut sb, &piece.mi, piece.mi_x0, p, k * 8, c * 8);
        }
        drop(cell);
        if let Some(b) = below {
            if c >= 1 {
                fill(b, f, c - 1, pieces, tile_of);
            }
            if c == sb_cols - 1 {
                fill(b, f, c, pieces, tile_of);
                b.publish(sb_cols);
            } else {
                b.publish(c);
            }
        }
    }
    true
}

/// One plane of one superblock as the filter reaches it: the rows of its tile column's share of the superblock row
/// (the superblock starting at sample `base` of each), the rows of the tile column to the left (for a superblock
/// at a tile column's start, whose left edge filter reaches into them), and the eight rows above (the halo, rows
/// `width` apart; empty in the top superblock row).
struct SbPlane<'s, 'r, T> {
    rows: &'s mut [&'r mut [T]],
    base: usize,
    left: &'s mut [&'r mut [T]],
    above: &'s mut [T],
    width: usize,
}

crate::simd::multiversion! {
    /// Filters plane `plane` of the superblock at mode-info row `row`, column `col`: its vertical edges, then its
    /// horizontal ones.
    fn filter_sb_plane<T: Pixel>(
        f: &LfFrame,
        sb: &mut SbPlane<'_, '_, T>,
        mi: &[&[MiInfo]],
        mi_x0: usize,
        plane: usize,
        row: usize,
        col: usize,
    ) => filter_sb_plane_impl
}

#[inline(always)]
fn filter_sb_plane_impl<T: Pixel>(
    f: &LfFrame,
    sb: &mut SbPlane<'_, '_, T>,
    mi: &[&[MiInfo]],
    mi_x0: usize,
    plane: usize,
    row: usize,
    col: usize,
) {
    // What the edges need of each 8x8 block's mode info (libvpx's edge mask building), once per superblock.
    let (sx, sy) = if plane == 0 { (0, 0) } else { (f.ssx, f.ssy) };
    let mut cells = [[Cell::default(); 8]; 8];
    for (ry, cells_row) in cells.iter_mut().enumerate().take(f.mi_rows.saturating_sub(row).min(8)) {
        for (rx, cell) in cells_row.iter_mut().enumerate().take(f.mi_cols.saturating_sub(col).min(8)) {
            let m = &mi[(ry >> sy) << sy][col + ((rx >> sx) << sx) - mi_x0];
            let size = m.size;
            let tx = if plane > 0 { uv_tx_size(size, m.tx_size, sx, sy) } else { m.tx_size };
            let w = if sx == 0 { size } else { size.max(BLOCK_16X16) };
            let h = if sy == 0 { size } else { size.max(BLOCK_16X16) };
            let mode_type = matches!(m.y_mode, 10 | 11 | 13) as usize;
            *cell = Cell {
                tx,
                width: 8 * NUM_8X8_WIDE[w as usize],
                height: 8 * NUM_8X8_HIGH[h as usize],
                inner: m.ref_frame[0] <= 0 || !m.skip,
                lvl: f.lvl[m.segment_id as usize][m.ref_frame[0].max(0) as usize][mode_type],
            };
        }
    }
    let mut p = EdgeParams::new();
    for pass in 0..2 {
        filter_superblock(f, sb, &cells, &mut p, plane, pass, row, col);
    }
}

/// What an edge filter needs of a block's mode info.
#[derive(Clone, Copy, Default)]
struct Cell {
    /// Its transform size in this plane.
    tx: u8,
    /// Its width and height in luma samples (at least 16 where the plane is subsampled that way).
    width: u8,
    height: u8,
    /// Whether its transform edges inside are filtered (intra, or with coefficients).
    inner: bool,
    lvl: u8,
}

#[inline(always)]
fn filter_superblock<T: Pixel>(
    f: &LfFrame,
    sb: &mut SbPlane<'_, '_, T>,
    cells: &[[Cell; 8]; 8],
    p: &mut EdgeParams,
    plane: usize,
    pass: usize,
    row: usize,
    col: usize,
) {
    let (sx, sy) = if plane == 0 { (0, 0) } else { (f.ssx, f.ssy) };
    let sub = if pass == 0 { sx } else { sy };
    let edge_len = if pass == 0 { 64 >> sy } else { 64 >> sx };
    // Samples along the edge that share one 8x8 block (in luma units, then in this plane's).
    let group = if pass == 0 { 8 >> sy } else { 8 >> sx };
    let mi_cols = f.mi_cols;
    let mi_rows = f.mi_rows;
    for edge in 0..(16 >> sub) {
        // Each 8x8 block's filter along the edge (libvpx's edge masks and levels), then the whole edge at once.
        p.size.fill(NONE);
        let mut any = false;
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
            let m = &cells[(y >> 3) - row][(x >> 3) - col];
            let tx = m.tx;
            // (Block sizes are powers of two.)
            let block_edge = if pass == 0 { x & (m.width as usize - 1) == 0 } else { y & (m.height as usize - 1) == 0 };
            let tx_edge = if pass == 1 && sx == 1 && mi_cols & 1 == 1 && edge & 1 == 1 && x + 8 >= mi_cols * 8 {
                false
            } else {
                edge % (1 << tx) == 0
            };
            let is32 = edge % 8 == 0;
            let apply = block_edge || (tx_edge && m.inner);
            // Filter size (section 8.8.3).
            let base = if tx == 0 && is32 { 1 } else { tx.min(2) };
            // A 16-wide filter at a subsampled plane's last 8x8 column (row) is cut down to the 8-wide one.
            let last_col = pass == 0 && sx == 1 && x >> 3 == mi_cols - 1;
            let last_row = pass == 1 && sy == 1 && y >> 3 == mi_rows - 1;
            let size = if base == 2 && (last_col || last_row) { 1 } else { base };
            // Strength (section 8.8.4).
            if apply && m.lvl > 0 {
                p.set(i..i + group, size, &f.limits[m.lvl as usize]);
                any = true;
            }
            i += group;
        }
        if !any {
            continue;
        }
        let n = if p.size[..edge_len].contains(&2) { 8 } else { 4 };
        // The edge's position in the superblock, in this plane's samples.
        let at = edge * 4;
        if pass == 0 {
            let rows = &mut sb.rows[..edge_len];
            if sb.base + at >= n {
                filter_edge(&mut VEdge { rows, col: sb.base + at - n }, edge_len, p, f.bd);
            } else {
                // The superblock's left edge, at a tile column's start.
                debug_assert!(at == 0 && sb.base == 0 && !sb.left.is_empty());
                let left = &mut sb.left[..edge_len];
                filter_edge(&mut VSplit { left, own: rows, n }, edge_len, p, f.bd);
            }
        } else if at >= n {
            let rows = &mut sb.rows[at - n..at + n];
            filter_edge(&mut HEdge { rows, col: sb.base }, edge_len, p, f.bd);
        } else {
            // The superblock's top edge: the rows above are the halo's.
            let e = &mut HSplit {
                above: &mut *sb.above,
                stride: sb.width,
                own: &mut sb.rows[..n],
                n,
                acol: 0,
                ocol: sb.base,
            };
            filter_edge(e, edge_len, p, f.bd);
        }
    }
}
