//! Reconstruction (the specification's 7.9): the inverse DCT, the predictors, the loop filter (7.10) and the
//! frame border the motion vectors may point into.
//!
//! Frames are stored top row first (what a renderer takes), while Theora's coordinates have their origin at the
//! bottom-left: a plane's pixel (x, y) (y upwards) is at `origin + x - y * pitch`, so every procedure here is the
//! specification's, walking rows backwards in memory.

/// The border around each plane, in samples: a motion vector's whole-sample part is at most 15 (luma, half
/// samples) and its rounding away adds one, so 16 covers every predictor (the specification clamps coordinates to
/// the plane; a border of copies of the edge samples is the same).
pub(crate) const PAD: usize = 16;

const C1: i32 = 64277;
const C2: i32 = 60547;
const C3: i32 = 54491;
const C4: i32 = 46341;
const C5: i32 = 36410;
const C6: i32 = 25080;
const C7: i32 = 12785;

/// The 1-D inverse DCT (7.9.3.1), its intermediate values 32-bit, truncated to 16 bits before each multiplication
/// by C4 and at its outputs.
#[inline(always)]
fn idct1d(x: [i32; 8]) -> [i32; 8] {
    let mut t = [0i32; 8];
    t[0] = (C4 * (x[0] + x[4]) as i16 as i32) >> 16;
    t[1] = (C4 * (x[0] - x[4]) as i16 as i32) >> 16;
    t[2] = ((C6 * x[2]) >> 16) - ((C2 * x[6]) >> 16);
    t[3] = ((C2 * x[2]) >> 16) + ((C6 * x[6]) >> 16);
    t[4] = ((C7 * x[1]) >> 16) - ((C1 * x[7]) >> 16);
    t[5] = ((C3 * x[5]) >> 16) - ((C5 * x[3]) >> 16);
    t[6] = ((C5 * x[5]) >> 16) + ((C3 * x[3]) >> 16);
    t[7] = ((C1 * x[1]) >> 16) + ((C7 * x[7]) >> 16);
    let r = t[4] + t[5];
    t[5] = (C4 * (t[4] - t[5]) as i16 as i32) >> 16;
    t[4] = r;
    let r = t[7] + t[6];
    t[6] = (C4 * (t[7] - t[6]) as i16 as i32) >> 16;
    t[7] = r;
    let r = t[0] + t[3];
    t[3] = t[0] - t[3];
    t[0] = r;
    let r = t[1] + t[2];
    t[2] = t[1] - t[2];
    t[1] = r;
    let r = t[6] + t[5];
    t[5] = t[6] - t[5];
    t[6] = r;
    [
        (t[0] + t[7]) as i16 as i32,
        (t[1] + t[6]) as i16 as i32,
        (t[2] + t[5]) as i16 as i32,
        (t[3] + t[4]) as i16 as i32,
        (t[3] - t[4]) as i16 as i32,
        (t[2] - t[5]) as i16 as i32,
        (t[1] - t[6]) as i16 as i32,
        (t[0] - t[7]) as i16 as i32,
    ]
}

/// The 1-D inverse DCT of eight columns at once (`x[k][c]`: input `k` of column `c`), the same arithmetic as
/// [`idct1d`] lane by lane (which the compiler turns into vector instructions).
#[inline(always)]
fn idct1d_columns(x: &[[i32; 8]; 8]) -> [[i32; 8]; 8] {
    type L = [i32; 8];
    let mul = |c: i32, v: L| -> L { v.map(|e| (c * e) >> 16) };
    let mul16 = |c: i32, v: L| -> L { v.map(|e| (c * e as i16 as i32) >> 16) };
    let add = |a: L, b: L| -> L { std::array::from_fn(|i| a[i] + b[i]) };
    let sub = |a: L, b: L| -> L { std::array::from_fn(|i| a[i] - b[i]) };
    let t0 = mul16(C4, add(x[0], x[4]));
    let t1 = mul16(C4, sub(x[0], x[4]));
    let t2 = sub(mul(C6, x[2]), mul(C2, x[6]));
    let t3 = add(mul(C2, x[2]), mul(C6, x[6]));
    let t4 = sub(mul(C7, x[1]), mul(C1, x[7]));
    let t5 = sub(mul(C3, x[5]), mul(C5, x[3]));
    let t6 = add(mul(C5, x[5]), mul(C3, x[3]));
    let t7 = add(mul(C1, x[1]), mul(C7, x[7]));
    let (t4, t5) = (add(t4, t5), mul16(C4, sub(t4, t5)));
    let (t7, t6) = (add(t7, t6), mul16(C4, sub(t7, t6)));
    let (t0, t3) = (add(t0, t3), sub(t0, t3));
    let (t1, t2) = (add(t1, t2), sub(t1, t2));
    let (t6, t5) = (add(t6, t5), sub(t6, t5));
    let out = |v: L| -> L { v.map(|e| e as i16 as i32) };
    [
        out(add(t0, t7)),
        out(add(t1, t6)),
        out(add(t2, t5)),
        out(add(t3, t4)),
        out(sub(t3, t4)),
        out(sub(t2, t5)),
        out(sub(t1, t6)),
        out(sub(t0, t7)),
    ]
}

/// The 2-D inverse DCT (7.9.3.2) of `coeffs` (natural order, row `r` column `c` at `r * 8 + c`, row 0 the
/// bottom one): rows, then columns, then `(x + 8) >> 4`. `rows` bounds the rows that may hold anything but zeros
/// (a zero row's transform is zeros).
pub(crate) fn idct8x8(coeffs: &[i16; 64], rows: usize, out: &mut [i16; 64]) {
    let mut tmp = [[0i32; 8]; 8];
    for r in 0..rows {
        let row: &[i16; 8] = coeffs[r * 8..r * 8 + 8].try_into().unwrap();
        if row.iter().all(|&v| v == 0) {
            continue;
        }
        tmp[r] = idct1d(row.map(|v| v as i32));
    }
    let y = idct1d_columns(&tmp);
    for r in 0..8 {
        for c in 0..8 {
            out[r * 8 + c] = ((y[r][c] + 8) >> 4) as i16;
        }
    }
}

/// Where a block's predictor comes from.
pub(crate) enum Predictor<'a> {
    /// INTRA: 128 everywhere.
    Intra,
    /// A reference frame at one offset (whole samples) or the floor average of two.
    Inter { reference: &'a [u8], first: isize, second: isize },
}

#[inline(always)]
fn clamp255(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

/// Writes a block: predictor plus residual (`residual` None: a DC-only residual of `dc`), clamped, at `at` (the
/// block's bottom-left sample) of a plane whose rows are `pitch` apart.
pub(crate) fn put_block(
    dst: &mut [u8],
    at: usize,
    pitch: usize,
    predictor: &Predictor,
    residual: Option<&[i16; 64]>,
    dc: i16,
) {
    for r in 0..8 {
        let row_at = at - r * pitch;
        let out: &mut [u8; 8] = (&mut dst[row_at..row_at + 8]).try_into().unwrap();
        let res: [i32; 8] = match residual {
            Some(res) => std::array::from_fn(|c| res[r * 8 + c] as i32),
            None => [dc as i32; 8],
        };
        match predictor {
            Predictor::Intra => {
                for c in 0..8 {
                    out[c] = clamp255(128 + res[c]);
                }
            }
            Predictor::Inter { reference, first, second } => {
                let a = (row_at as isize + first) as usize;
                let pa: &[u8; 8] = reference[a..a + 8].try_into().unwrap();
                if first == second {
                    for c in 0..8 {
                        out[c] = clamp255(pa[c] as i32 + res[c]);
                    }
                } else {
                    let b = (row_at as isize + second) as usize;
                    let pb: &[u8; 8] = reference[b..b + 8].try_into().unwrap();
                    for c in 0..8 {
                        out[c] = clamp255(((pa[c] as i32 + pb[c] as i32) >> 1) + res[c]);
                    }
                }
            }
        }
    }
}

/// The loop filter's correction of response `r` (7.10's `lflim(R, L)`): `r` while |r| < L, folding back to 0 at
/// |r| = 2L.
#[inline(always)]
fn limit(r: i32, l: i32) -> i32 {
    let magnitude = r.abs().min((2 * l - r.abs()).max(0));
    if r < 0 { -magnitude } else { magnitude }
}

/// Filters a vertical block edge (across columns) 8 rows high: `first` is the sample two left of the edge on the
/// bottom row; the rows above it come before it in memory.
#[inline(always)]
pub(crate) fn filter_vertical_edge(buf: &mut [u8], first: usize, pitch: usize, l: i32) {
    for line in 0..8 {
        let at = first - line * pitch;
        let p: &mut [u8; 4] = (&mut buf[at..at + 4]).try_into().unwrap();
        let (p0, p1, p2, p3) = (p[0] as i32, p[1] as i32, p[2] as i32, p[3] as i32);
        let f = limit((p0 - 3 * p1 + 3 * p2 - p3 + 4) >> 3, l);
        p[1] = clamp255(p1 + f);
        p[2] = clamp255(p2 - f);
    }
}

/// Filters a horizontal block edge (across rows) 8 columns wide: `first` is the leftmost sample two rows below the
/// edge; the rows above it come before it in memory.
#[inline(always)]
pub(crate) fn filter_horizontal_edge(buf: &mut [u8], first: usize, pitch: usize, l: i32) {
    let top = first - 3 * pitch;
    let region = &mut buf[top..first + 8];
    let (row3, rest) = region.split_at_mut(pitch);
    let (row2, rest) = rest.split_at_mut(pitch);
    let (row1, row0) = rest.split_at_mut(pitch);
    let (r0, r3): (&[u8; 8], &[u8; 8]) = (row0[..8].try_into().unwrap(), row3[..8].try_into().unwrap());
    let r1: &mut [u8; 8] = (&mut row1[..8]).try_into().unwrap();
    let r2: &mut [u8; 8] = (&mut row2[..8]).try_into().unwrap();
    for c in 0..8 {
        let (p0, p1, p2, p3) = (r0[c] as i32, r1[c] as i32, r2[c] as i32, r3[c] as i32);
        let f = limit((p0 - 3 * p1 + 3 * p2 - p3 + 4) >> 3, l);
        r1[c] = clamp255(p1 + f);
        r2[c] = clamp255(p2 - f);
    }
}

/// Fills a plane's border with copies of its edge samples. `offset`: where the padded plane starts; `width` ×
/// `height` its samples (inside a border of [`PAD`]).
pub(crate) fn extend_borders(buf: &mut [u8], offset: usize, pitch: usize, width: usize, height: usize) {
    for y in PAD..PAD + height {
        let row = offset + y * pitch;
        let (left, right) = (buf[row + PAD], buf[row + PAD + width - 1]);
        buf[row..row + PAD].fill(left);
        buf[row + PAD + width..row + 2 * PAD + width].fill(right);
    }
    let span = width + 2 * PAD;
    for y in 0..PAD {
        buf.copy_within(offset + PAD * pitch..offset + PAD * pitch + span, offset + y * pitch);
        let last = offset + (PAD + height - 1) * pitch;
        buf.copy_within(last..last + span, offset + (PAD + height + y) * pitch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dc_only_transform_is_flat() {
        let mut coeffs = [0i16; 64];
        coeffs[0] = 800;
        let mut out = [0i16; 64];
        idct8x8(&coeffs, 8, &mut out);
        assert!(out.iter().all(|&v| v == out[0]));
        // 800 * C4^2 / 2^32 = 400 (less a truncation each pass), then / 16.
        assert_eq!(out[0], 25);
    }

    #[test]
    fn the_loop_filter_limit_folds_back() {
        assert_eq!(limit(0, 4), 0);
        assert_eq!(limit(3, 4), 3);
        assert_eq!(limit(4, 4), 4);
        assert_eq!(limit(5, 4), 3);
        assert_eq!(limit(8, 4), 0);
        assert_eq!(limit(100, 4), 0);
        assert_eq!(limit(-4, 4), -4);
        assert_eq!(limit(-5, 4), -3);
        assert_eq!(limit(-8, 4), 0);
    }

    #[test]
    fn the_column_transform_is_the_row_transform() {
        let mut state = 12345u32;
        for _ in 0..1000 {
            let x: [[i32; 8]; 8] = std::array::from_fn(|_| {
                std::array::from_fn(|_| {
                    state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                    (state >> 16) as i16 as i32
                })
            });
            let y = idct1d_columns(&x);
            for c in 0..8 {
                let column = idct1d(std::array::from_fn(|k| x[k][c]));
                assert_eq!(column, std::array::from_fn(|k| y[k][c]));
            }
        }
    }
}
