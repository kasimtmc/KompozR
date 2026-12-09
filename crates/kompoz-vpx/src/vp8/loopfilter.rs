//! The loop filter (RFC 6386 section 15): the normal filter (macroblock and subblock edges, luma and chroma) and
//! the simple one (luma only).

/// One macroblock's filter parameters.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct MbFilter {
    /// The filter level (0: not filtered).
    pub level: u8,
    pub interior: u8,
    pub hev_threshold: u8,
    /// Whether its inner (subblock) edges are filtered.
    pub inner: bool,
}

#[inline(always)]
fn s8(v: i32) -> i32 {
    v.clamp(-128, 127)
}

/// The most positions along an edge filtered at once: a macroblock's side.
const LANES: usize = 16;

/// The eight samples across an edge (p3 p2 p1 p0 | q0 q1 q2 q3) at each of `count` positions: `v[k][lane]`,
/// signed (the sample minus 128). Position `lane` is at `i + lane * along`, the samples across `step` apart.
struct Lanes {
    v: [[i32; LANES]; 8],
}

impl Lanes {
    #[inline(always)]
    fn load(px: &[u8], i: usize, step: usize, along: usize, count: usize) -> Lanes {
        let mut v = [[0i32; LANES]; 8];
        let first = i - 4 * step;
        if step == 1 {
            // Each position's samples side by side in a row.
            for l in 0..count {
                let at = first + l * along;
                for (k, s) in px[at..at + 8].iter().enumerate() {
                    v[k][l] = *s as i32 - 128;
                }
            }
        } else {
            // Each sample index's positions side by side in a row.
            for (k, vk) in v.iter_mut().enumerate() {
                let at = first + k * step;
                for (d, s) in vk.iter_mut().zip(&px[at..at + count]) {
                    *d = *s as i32 - 128;
                }
            }
        }
        Lanes { v }
    }

    /// Writes back samples `from..to` across.
    #[inline(always)]
    fn store(&self, px: &mut [u8], i: usize, step: usize, along: usize, count: usize, from: usize, to: usize) {
        let first = i - 4 * step;
        if step == 1 {
            for l in 0..count {
                let at = first + l * along;
                for (k, d) in px[at + from..at + to].iter_mut().enumerate() {
                    *d = (self.v[from + k][l] + 128) as u8;
                }
            }
        } else {
            for k in from..to {
                let at = first + k * step;
                for (d, s) in px[at..at + count].iter_mut().zip(&self.v[k]) {
                    *d = (*s + 128) as u8;
                }
            }
        }
    }
}

/// Whether the edge is filtered at a position (the normal filter's limits; `edge` the limit across the edge).
#[inline(always)]
fn normal_ok(p3: i32, p2: i32, p1: i32, p0: i32, q0: i32, q1: i32, q2: i32, q3: i32, edge: i32, interior: i32) -> bool {
    (p0 - q0).abs() * 2 + ((p1 - q1).abs() >> 1) <= edge
        && (p3 - p2).abs() <= interior
        && (p2 - p1).abs() <= interior
        && (p1 - p0).abs() <= interior
        && (q3 - q2).abs() <= interior
        && (q2 - q1).abs() <= interior
        && (q1 - q0).abs() <= interior
}

/// Filters `count` positions of a macroblock edge: from `i`, positions `along` apart, samples across the edge
/// `step` apart. All positions at once, lane-wise and branch-free (every filter computed, the position's chosen),
/// so it compiles to vector code, as libvpx's SIMD filters do.
#[inline(always)]
fn filter_mb_edge(px: &mut [u8], i: usize, step: usize, along: usize, count: usize, f: &MbFilter) {
    let edge = (f.level as i32 + 2) * 2 + f.interior as i32;
    let interior = f.interior as i32;
    let hev_t = f.hev_threshold as i32;
    let mut s = Lanes::load(px, i, step, along, count);
    let v = s.v;
    for l in 0..LANES {
        let [p3, p2, p1, p0, q0, q1, q2, q3] = std::array::from_fn(|k| v[k][l]);
        let ok = normal_ok(p3, p2, p1, p0, q0, q1, q2, q3, edge, interior);
        let hev = (p1 - p0).abs() > hev_t || (q1 - q0).abs() > hev_t;
        let w = s8(s8(p1 - q1) + 3 * (q0 - p0));
        // High edge variance: only p0 and q0 change.
        let f1 = s8(w + 4) >> 3;
        let f2 = s8(w + 3) >> 3;
        // Otherwise the macroblock filter: three samples on each side.
        let a0 = s8((27 * w + 63) >> 7);
        let a1 = s8((18 * w + 63) >> 7);
        let a2 = s8((9 * w + 63) >> 7);
        let (np2, np1, np0, nq0, nq1, nq2) = if hev {
            (p2, p1, s8(p0 + f2), s8(q0 - f1), q1, q2)
        } else {
            (s8(p2 + a2), s8(p1 + a1), s8(p0 + a0), s8(q0 - a0), s8(q1 - a1), s8(q2 - a2))
        };
        if ok {
            s.v[1][l] = np2;
            s.v[2][l] = np1;
            s.v[3][l] = np0;
            s.v[4][l] = nq0;
            s.v[5][l] = nq1;
            s.v[6][l] = nq2;
        }
    }
    s.store(px, i, step, along, count, 1, 7);
}

#[inline(always)]
fn filter_subblock_edge(px: &mut [u8], i: usize, step: usize, along: usize, count: usize, f: &MbFilter) {
    let edge = f.level as i32 * 2 + f.interior as i32;
    let interior = f.interior as i32;
    let hev_t = f.hev_threshold as i32;
    let mut s = Lanes::load(px, i, step, along, count);
    let v = s.v;
    for l in 0..LANES {
        let [p3, p2, p1, p0, q0, q1, q2, q3] = std::array::from_fn(|k| v[k][l]);
        let ok = normal_ok(p3, p2, p1, p0, q0, q1, q2, q3, edge, interior);
        let hev = (p1 - p0).abs() > hev_t || (q1 - q0).abs() > hev_t;
        let a = s8(if hev { s8(p1 - q1) } else { 0 } + 3 * (q0 - p0));
        let f1 = s8(a + 4) >> 3;
        let f2 = s8(a + 3) >> 3;
        let a = if hev { 0 } else { (f1 + 1) >> 1 };
        if ok {
            s.v[2][l] = s8(p1 + a);
            s.v[3][l] = s8(p0 + f2);
            s.v[4][l] = s8(q0 - f1);
            s.v[5][l] = s8(q1 - a);
        }
    }
    s.store(px, i, step, along, count, 2, 6);
}

#[inline(always)]
fn filter_simple_edge(px: &mut [u8], i: usize, step: usize, along: usize, limit: i32) {
    let mut s = Lanes::load(px, i, step, along, 16);
    let v = s.v;
    for l in 0..LANES {
        let (p1, p0, q0, q1) = (v[2][l], v[3][l], v[4][l], v[5][l]);
        let ok = (p0 - q0).abs() * 2 + ((p1 - q1).abs() >> 1) <= limit;
        let a = s8(s8(p1 - q1) + 3 * (q0 - p0));
        let f1 = s8(a + 4) >> 3;
        let f2 = s8(a + 3) >> 3;
        if ok {
            s.v[3][l] = s8(p0 + f2);
            s.v[4][l] = s8(q0 - f1);
        }
    }
    s.store(px, i, step, along, 16, 3, 5);
}

/// Filters a macroblock's top edge, the rows above it in `above` (four rows, `size` samples each, a halo cell's),
/// the rows below in `px` from `origin` (`stride` apart): on a copy of the eight rows, written back.
#[inline(always)]
fn top_edge(px: &mut [u8], stride: usize, origin: usize, size: usize, above: &mut [u8], filter: impl Fn(&mut [u8])) {
    let mut t = [0u8; 8 * 16];
    let t = &mut t[..8 * size];
    t[..4 * size].copy_from_slice(above);
    for r in 0..4 {
        t[(4 + r) * size..(5 + r) * size].copy_from_slice(&px[origin + r * stride..origin + r * stride + size]);
    }
    filter(t);
    above.copy_from_slice(&t[..4 * size]);
    for r in 0..4 {
        px[origin + r * stride..origin + r * stride + size].copy_from_slice(&t[(4 + r) * size..(5 + r) * size]);
    }
}

/// Where the rows above a macroblock row are, for its top edges.
pub(crate) enum Above<'a> {
    /// The frame's top row: no top edges.
    None,
    /// In the same samples, right above.
    InPlace,
    /// The last four rows of the macroblock above, apart (a halo cell's).
    Apart(&'a mut [u8]),
}

#[inline(always)]
fn filter_mb_normal_impl(
    px: &mut [u8],
    stride: usize,
    mb_x: usize,
    row0: usize,
    size: usize,
    f: &MbFilter,
    above: Above,
) {
    let origin = row0 * stride + mb_x * size;
    if mb_x > 0 {
        filter_mb_edge(px, origin, 1, stride, size, f);
    }
    if f.inner {
        let mut x = 4;
        while x < size {
            filter_subblock_edge(px, origin + x, 1, stride, size, f);
            x += 4;
        }
    }
    match above {
        Above::None => {}
        Above::InPlace => filter_mb_edge(px, origin, stride, 1, size, f),
        Above::Apart(above) => {
            top_edge(px, stride, origin, size, above, |t| filter_mb_edge(t, 4 * size, size, 1, size, f))
        }
    }
    if f.inner {
        let mut y = 4;
        while y < size {
            filter_subblock_edge(px, origin + y * stride, stride, 1, size, f);
            y += 4;
        }
    }
}

#[inline(always)]
fn filter_mb_simple_impl(px: &mut [u8], stride: usize, mb_x: usize, row0: usize, f: &MbFilter, above: Above) {
    let origin = row0 * stride + mb_x * 16;
    let mb_limit = (f.level as i32 + 2) * 2 + f.interior as i32;
    let b_limit = f.level as i32 * 2 + f.interior as i32;
    if mb_x > 0 {
        filter_simple_edge(px, origin, 1, stride, mb_limit);
    }
    if f.inner {
        for x in [4, 8, 12] {
            filter_simple_edge(px, origin + x, 1, stride, b_limit);
        }
    }
    match above {
        Above::None => {}
        Above::InPlace => filter_simple_edge(px, origin, stride, 1, mb_limit),
        Above::Apart(above) => top_edge(px, stride, origin, 16, above, |t| filter_simple_edge(t, 64, 16, 1, mb_limit)),
    }
    if f.inner {
        for y in [4, 8, 12] {
            filter_simple_edge(px, origin + y * stride, stride, 1, b_limit);
        }
    }
}

crate::simd::multiversion! {
    /// Filters macroblock `mb_x` of a plane's macroblock row (its first row at row `row0` of `px`; `size`: 16 for
    /// luma, 8 for chroma) with the normal filter.
    pub(crate) fn filter_mb_normal(
        px: &mut [u8],
        stride: usize,
        mb_x: usize,
        row0: usize,
        size: usize,
        f: &MbFilter,
        above: Above<'_>,
    ) => filter_mb_normal_impl
}

crate::simd::multiversion! {
    /// Filters luma macroblock `mb_x` of a macroblock row (its first row at row `row0` of `px`) with the simple
    /// filter.
    pub(crate) fn filter_mb_simple(
        px: &mut [u8],
        stride: usize,
        mb_x: usize,
        row0: usize,
        f: &MbFilter,
        above: Above<'_>,
    ) => filter_mb_simple_impl
}
