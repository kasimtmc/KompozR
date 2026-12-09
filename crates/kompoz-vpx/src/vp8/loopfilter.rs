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

#[inline(always)]
fn u2s(v: u8) -> i32 {
    v as i32 - 128
}

#[inline(always)]
fn s2u(v: i32) -> u8 {
    (s8(v) + 128) as u8
}

/// Reads the eight samples across an edge at `i` (p3 p2 p1 p0 | q0 q1 q2 q3), `step` apart.
#[inline(always)]
fn load(px: &[u8], i: usize, step: usize) -> [i32; 8] {
    [
        px[i - 4 * step] as i32,
        px[i - 3 * step] as i32,
        px[i - 2 * step] as i32,
        px[i - step] as i32,
        px[i] as i32,
        px[i + step] as i32,
        px[i + 2 * step] as i32,
        px[i + 3 * step] as i32,
    ]
}

#[inline(always)]
fn simple_ok(p1: i32, p0: i32, q0: i32, q1: i32, limit: i32) -> bool {
    (p0 - q0).abs() * 2 + ((p1 - q1).abs() >> 1) <= limit
}

#[inline(always)]
fn normal_ok(v: &[i32; 8], edge: i32, interior: i32) -> bool {
    let [p3, p2, p1, p0, q0, q1, q2, q3] = *v;
    simple_ok(p1, p0, q0, q1, edge)
        && (p3 - p2).abs() <= interior
        && (p2 - p1).abs() <= interior
        && (p1 - p0).abs() <= interior
        && (q3 - q2).abs() <= interior
        && (q2 - q1).abs() <= interior
        && (q1 - q0).abs() <= interior
}

/// The common adjustment of p0 and q0 (and p1 and q1 without the outer taps).
#[inline(always)]
fn common(px: &mut [u8], i: usize, step: usize, outer_taps: bool) {
    let p1 = u2s(px[i - 2 * step]);
    let p0 = u2s(px[i - step]);
    let q0 = u2s(px[i]);
    let q1 = u2s(px[i + step]);
    let mut a = 3 * (q0 - p0);
    if outer_taps {
        a += s8(p1 - q1);
    }
    a = s8(a);
    let f1 = s8(a + 4) >> 3;
    let f2 = s8(a + 3) >> 3;
    px[i - step] = s2u(p0 + f2);
    px[i] = s2u(q0 - f1);
    if !outer_taps {
        let a = (f1 + 1) >> 1;
        px[i - 2 * step] = s2u(p1 + a);
        px[i + step] = s2u(q1 - a);
    }
}

#[inline(always)]
fn mb_edge(px: &mut [u8], i: usize, step: usize) {
    let p2 = u2s(px[i - 3 * step]);
    let p1 = u2s(px[i - 2 * step]);
    let p0 = u2s(px[i - step]);
    let q0 = u2s(px[i]);
    let q1 = u2s(px[i + step]);
    let q2 = u2s(px[i + 2 * step]);
    let w = s8(s8(p1 - q1) + 3 * (q0 - p0));
    let a = s8((27 * w + 63) >> 7);
    px[i - step] = s2u(p0 + a);
    px[i] = s2u(q0 - a);
    let a = s8((18 * w + 63) >> 7);
    px[i - 2 * step] = s2u(p1 + a);
    px[i + step] = s2u(q1 - a);
    let a = s8((9 * w + 63) >> 7);
    px[i - 3 * step] = s2u(p2 + a);
    px[i + 2 * step] = s2u(q2 - a);
}

/// Filters `count` positions of a macroblock edge: from `i`, positions `along` apart, samples across the edge
/// `step` apart.
#[inline]
fn filter_mb_edge(px: &mut [u8], mut i: usize, step: usize, along: usize, count: usize, f: &MbFilter) {
    let edge = (f.level as i32 + 2) * 2 + f.interior as i32;
    let interior = f.interior as i32;
    let hev = f.hev_threshold as i32;
    for _ in 0..count {
        let v = load(px, i, step);
        if normal_ok(&v, edge, interior) {
            if (v[2] - v[3]).abs() > hev || (v[5] - v[4]).abs() > hev {
                common(px, i, step, true);
            } else {
                mb_edge(px, i, step);
            }
        }
        i += along;
    }
}

#[inline]
fn filter_subblock_edge(px: &mut [u8], mut i: usize, step: usize, along: usize, count: usize, f: &MbFilter) {
    let edge = f.level as i32 * 2 + f.interior as i32;
    let interior = f.interior as i32;
    let hev = f.hev_threshold as i32;
    for _ in 0..count {
        let v = load(px, i, step);
        if normal_ok(&v, edge, interior) {
            let high_variance = (v[2] - v[3]).abs() > hev || (v[5] - v[4]).abs() > hev;
            common(px, i, step, high_variance);
        }
        i += along;
    }
}

#[inline]
fn filter_simple_edge(px: &mut [u8], mut i: usize, step: usize, along: usize, limit: i32) {
    for _ in 0..16 {
        let p1 = px[i - 2 * step] as i32;
        let p0 = px[i - step] as i32;
        let q0 = px[i] as i32;
        let q1 = px[i + step] as i32;
        if simple_ok(p1, p0, q0, q1, limit) {
            common(px, i, step, true);
        }
        i += along;
    }
}

/// Filters a macroblock's top edge, the rows above it in `above` (four rows, `size` samples each, a halo cell's),
/// the rows below in `px` from `origin` (`stride` apart): on a copy of the eight rows, written back.
#[inline]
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

/// Filters macroblock `mb_x` of a plane's macroblock row (its first row at row `row0` of `px`; `size`: 16 for
/// luma, 8 for chroma) with the normal filter.
pub(crate) fn filter_mb_normal(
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

/// Filters luma macroblock `mb_x` of a macroblock row (its first row at row `row0` of `px`) with the simple filter.
pub(crate) fn filter_mb_simple(px: &mut [u8], stride: usize, mb_x: usize, row0: usize, f: &MbFilter, above: Above) {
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
