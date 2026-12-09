//! VP9's loop filter (spec section 8.8): edges of transform and prediction blocks smoothed, superblock by
//! superblock in raster order, each plane's vertical edges before its horizontal ones.

use std::sync::{Condvar, Mutex};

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
pub(crate) struct LfFrame {
    pub mi_rows: usize,
    pub mi_cols: usize,
    pub lvl: [[[u8; 2]; 4]; 8],
    pub sharpness: u8,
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

/// The samples one edge filter call reads and writes: `lanes` samples along the edge (at most eight, sharing an
/// 8x8 block), and across it, sample `k` (0..2n: n before the edge, then n after it). The kinds below differ in
/// where those samples are: a vertical or a horizontal edge, and whether the samples before it are in other rows
/// (the superblock row above, kept in its [`Halo`]) or another tile column's rows.
trait Edge<T: Pixel> {
    fn load(&self, k: usize, lanes: usize, dst: &mut [i32; LANES]);
    fn store(&mut self, k: usize, lanes: usize, src: &[i32; LANES], mask: &[bool; LANES]);
}

/// A vertical edge: lane `lane` is row `rows[lane]`, sample `k` across is at `col + k` in it.
struct VEdge<'s, 'r, T> {
    rows: &'s mut [&'r mut [T]],
    col: usize,
}

impl<T: Pixel> Edge<T> for VEdge<'_, '_, T> {
    #[inline(always)]
    fn load(&self, k: usize, lanes: usize, dst: &mut [i32; LANES]) {
        for (d, row) in dst.iter_mut().zip(&self.rows[..lanes]) {
            *d = row[self.col + k].get();
        }
    }

    #[inline(always)]
    fn store(&mut self, k: usize, lanes: usize, src: &[i32; LANES], mask: &[bool; LANES]) {
        for (lane, row) in self.rows[..lanes].iter_mut().enumerate() {
            if mask[lane] {
                row[self.col + k] = T::put(src[lane]);
            }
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
    fn store(&mut self, k: usize, lanes: usize, src: &[i32; LANES], mask: &[bool; LANES]) {
        for lane in 0..lanes {
            if mask[lane] {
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
    fn store(&mut self, k: usize, lanes: usize, src: &[i32; LANES], mask: &[bool; LANES]) {
        for (lane, s) in self.rows[k][self.col..self.col + lanes].iter_mut().enumerate() {
            if mask[lane] {
                *s = T::put(src[lane]);
            }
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
    fn store(&mut self, k: usize, lanes: usize, src: &[i32; LANES], mask: &[bool; LANES]) {
        for (lane, s) in self.row(k, lanes).iter_mut().enumerate() {
            if mask[lane] {
                *s = T::put(src[lane]);
            }
        }
    }
}

/// Filters across one edge for up to eight samples along it that share an 8x8 block (so one filter size and
/// strength). `size` 0 is the 4-tap filter, 1 up to the 8-tap one, 2 up to the 16-tap one (section 8.8.5
/// onwards); it reads `n` samples on each side (8 for `size` 2, else 4). Lane-wise and branch-free within a group,
/// so it compiles to vector code.
#[inline(always)]
fn filter_group<T: Pixel>(e: &mut impl Edge<T>, lanes: usize, size: u8, l: &Limits, bd: u8) {
    // v[8 + k][lane]: sample k after the edge (k < 0: before it).
    let n = if size == 2 { 8 } else { 4 };
    let mut v = [[0i32; LANES]; 16];
    for k in 0..2 * n {
        e.load(k, lanes, &mut v[8 - n + k]);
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
    for m in &mut mask[lanes..] {
        *m = false;
    }
    if !mask.iter().any(|&m| m) {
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
    if size >= 1 && flat.iter().zip(&mask).any(|(&f, &m)| f && m) {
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
    if size == 2 && flat2.iter().zip(&flat).zip(&mask).any(|((&f2, &f), &m)| f2 && f && m) {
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
        e.store(k + n - 8, lanes, &out[k], &mask);
    }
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

/// The last eight rows of every plane of a superblock row (`n` is up to eight: the most the next row's filter
/// reads above its top edge), as the row's filter leaves them, kept apart for the next row's filter. The row's
/// filter is done with a superblock column's last rows once it has filtered the next superblock (whose left edge
/// filter reaches eight samples back), and then publishes them here, `cells[column]`; the next row's filter waits
/// for that, filters its top edges into the copy, and the frame gets the copies back at the end
/// ([`Halo::write_back`]). This is how two rows are filtered at once, a wavefront as libvpx's (the row below at
/// most at the superblock behind the one the row above has finished), with each row's samples owned by one thread.
pub(crate) struct Halo<T> {
    /// Columns published, and whether the row's filter stopped (it panicked) and never will publish the rest.
    state: Mutex<(usize, bool)>,
    cv: Condvar,
    /// Per superblock column: eight rows of luma, then eight of each chroma plane.
    cells: Vec<Mutex<Vec<T>>>,
}

impl<T: Pixel> Halo<T> {
    pub fn new(f: &LfFrame) -> Halo<T> {
        let len: usize = (0..3).map(|p| 8 * f.sb_size(p).0).sum();
        Halo {
            state: Mutex::new((0, false)),
            cv: Condvar::new(),
            cells: (0..f.sb_cols()).map(|_| Mutex::new(vec![T::default(); len])).collect(),
        }
    }

    /// Where plane `plane`'s rows are in a cell.
    fn offset(f: &LfFrame, plane: usize) -> usize {
        (0..plane).map(|p| 8 * f.sb_size(p).0).sum()
    }

    /// Waits until columns `..target` are published; false if they never will be.
    fn wait(&self, target: usize) -> bool {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        while s.0 < target && !s.1 {
            s = self.cv.wait(s).unwrap_or_else(|e| e.into_inner());
        }
        s.0 >= target
    }

    /// Copies column `c`'s last rows from the row's pieces into its cell.
    fn fill(&self, f: &LfFrame, c: usize, pieces: &[BandPiece<T>], tile_of: &[usize]) {
        let piece = &pieces[tile_of[c]];
        let mut cell = self.cells[c].lock().unwrap_or_else(|e| e.into_inner());
        for p in 0..3 {
            let (w, h) = f.sb_size(p);
            let x = c * w - piece.x0[p];
            let off = Self::offset(f, p);
            for (dst, src) in cell[off..off + 8 * w].chunks_exact_mut(w).zip(&piece.planes[p][h - 8..h]) {
                dst.copy_from_slice(&src[x..x + w]);
            }
        }
    }

    /// Columns `..done` are published.
    fn publish(&self, f: &LfFrame, done: usize) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.0 = done;
        if done.is_multiple_of(f.nsync) || done == f.sb_cols() {
            self.cv.notify_all();
        }
    }

    fn abort(&self) {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).1 = true;
        self.cv.notify_all();
    }

    /// Puts the rows back into superblock row `k` of the frame's planes.
    pub fn write_back(&self, f: &LfFrame, k: usize, planes: &mut [&mut [T]; 3], strides: &[usize; 3]) {
        for (c, cell) in self.cells.iter().enumerate() {
            let cell = cell.lock().unwrap_or_else(|e| e.into_inner());
            for p in 0..3 {
                let (w, h) = f.sb_size(p);
                let off = Self::offset(f, p);
                for (r, src) in cell[off..off + 8 * w].chunks_exact(w).enumerate() {
                    let at = (k * h + h - 8 + r) * strides[p] + c * w;
                    planes[p][at..at + w].copy_from_slice(src);
                }
            }
        }
    }
}

/// Marks a halo as never to be published if the thread filling it unwinds (so the next row's filter stops
/// waiting for it).
struct AbortOnUnwind<'h, T: Pixel>(Option<&'h Halo<T>>);

impl<T: Pixel> Drop for AbortOnUnwind<'_, T> {
    fn drop(&mut self) {
        if std::thread::panicking()
            && let Some(h) = self.0
        {
            h.abort();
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
            && c.is_multiple_of(f.nsync)
            && !a.wait((c + f.nsync).min(sb_cols))
        {
            if let Some(b) = below {
                b.abort();
            }
            return false;
        }
        let mut cell = above.map(|a| a.cells[c].lock().unwrap_or_else(|e| e.into_inner()));
        let (before, rest) = pieces.split_at_mut(tile_of[c]);
        let piece = &mut rest[0];
        let mut left_piece = before.last_mut();
        for p in 0..3 {
            let (w, h) = f.sb_size(p);
            let off = Halo::<T>::offset(f, p);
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
                b.fill(f, c - 1, pieces, tile_of);
            }
            if c == sb_cols - 1 {
                b.fill(f, c, pieces, tile_of);
                b.publish(f, sb_cols);
            } else {
                b.publish(f, c);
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
    for pass in 0..2 {
        filter_superblock(f, sb, mi, mi_x0, plane, pass, row, col);
    }
}

#[inline(always)]
fn filter_superblock<T: Pixel>(
    f: &LfFrame,
    sb: &mut SbPlane<'_, '_, T>,
    mi: &[&[MiInfo]],
    mi_x0: usize,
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
            let m = &mi[loop_row - row][loop_col - mi_x0];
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
                // The edge's position in the superblock, in this plane's samples.
                let lx = (x >> sx) - ((col * 8) >> sx);
                let ly = (y >> sy) - ((row * 8) >> sy);
                let lanes = group.min(edge_len - i);
                let n = if size == 2 { 8 } else { 4 };
                if pass == 0 {
                    let rows = &mut sb.rows[ly..ly + lanes];
                    if sb.base + lx >= n {
                        filter_group(&mut VEdge { rows, col: sb.base + lx - n }, lanes, size, &l, f.bd);
                    } else {
                        // The superblock's left edge, at a tile column's start.
                        debug_assert!(lx == 0 && sb.base == 0 && !sb.left.is_empty());
                        let left = &mut sb.left[ly..ly + lanes];
                        filter_group(&mut VSplit { left, own: rows, n }, lanes, size, &l, f.bd);
                    }
                } else if ly >= n {
                    let rows = &mut sb.rows[ly - n..ly + n];
                    filter_group(&mut HEdge { rows, col: sb.base + lx }, lanes, size, &l, f.bd);
                } else {
                    // The superblock's top edge: the rows above are the halo's.
                    let e = &mut HSplit {
                        above: &mut *sb.above,
                        stride: sb.width,
                        own: &mut sb.rows[..n],
                        n,
                        acol: lx,
                        ocol: sb.base + lx,
                    };
                    filter_group(e, lanes, size, &l, f.bd);
                }
            }
            i += group;
        }
    }
}
