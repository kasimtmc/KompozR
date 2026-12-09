//! VP9's intra prediction (spec section 8.5.1) and reconstruction (8.6.2, 8.7.2): dequantized coefficients through
//! the inverse transforms, added to the prediction.

use super::idct::*;
use crate::frame::Pixel;

/// A column range of one plane, every row of it: what one tile column writes (rows `[x0, x0 + len)` of each row).
pub(crate) struct Stripe<'a, T> {
    pub rows: Vec<&'a mut [T]>,
    pub x0: usize,
}

impl<'a, T> Stripe<'a, T> {
    /// Hands rows `rows` over to the loop filter, their places left empty (any later use of them is a bug, and
    /// panics as one).
    pub fn take_rows(&mut self, rows: std::ops::Range<usize>) -> Vec<&'a mut [T]> {
        self.rows[rows].iter_mut().map(std::mem::take).collect()
    }
}

impl<T: Copy> Stripe<'_, T> {
    #[inline(always)]
    pub fn get(&self, x: usize, y: usize) -> T {
        self.rows[y][x - self.x0]
    }

    #[inline(always)]
    pub fn row_mut(&mut self, x: usize, y: usize, n: usize) -> &mut [T] {
        let x = x - self.x0;
        &mut self.rows[y][x..x + n]
    }
}

// Intra modes.
pub(crate) const DC_PRED: u8 = 0;
pub(crate) const V_PRED: u8 = 1;
pub(crate) const H_PRED: u8 = 2;
pub(crate) const D45_PRED: u8 = 3;
pub(crate) const D135_PRED: u8 = 4;
pub(crate) const D117_PRED: u8 = 5;
#[allow(dead_code)] // Named for the list; the predictor's fallback arm handles it.
pub(crate) const D153_PRED: u8 = 6;
pub(crate) const D207_PRED: u8 = 7;
pub(crate) const D63_PRED: u8 = 8;
pub(crate) const TM_PRED: u8 = 9;

#[inline(always)]
fn avg2(a: i32, b: i32) -> i32 {
    (a + b + 1) >> 1
}

#[inline(always)]
fn avg3(a: i32, b: i32, c: i32) -> i32 {
    (a + 2 * b + c + 2) >> 2
}

/// Where a transform block's prediction may look.
pub(crate) struct IntraEdges {
    pub have_left: bool,
    pub have_above: bool,
    pub not_on_right: bool,
    /// The last column and row inside the frame's 8x8-aligned area, in this plane.
    pub max_x: usize,
    pub max_y: usize,
}

/// Predicts the `4 << tx` square block at (`x`, `y`) of `p` with intra `mode` (section 8.5.1).
pub(crate) fn predict_intra<T: Pixel>(
    p: &mut Stripe<T>,
    x: usize,
    y: usize,
    tx: usize,
    mode: u8,
    e: &IntraEdges,
    bd: u8,
) {
    let size = 4 << tx;
    let base = 1i32 << (bd - 1);
    // above[0] is aboveRow[-1]; above[1 + i] is aboveRow[i].
    let mut above = [0i32; 65];
    let mut left = [0i32; 32];
    let need_above = !matches!(mode, H_PRED | D207_PRED);
    let need_left = !matches!(mode, V_PRED | D45_PRED | D63_PRED);
    if need_above {
        if e.have_above {
            let row = &p.rows[y - 1];
            let x0 = p.x0;
            let lim = e.max_x;
            if x + 2 * size - 1 <= lim {
                let n = if e.not_on_right && tx == 0 { 2 * size } else { size };
                for i in 0..n {
                    above[1 + i] = row[x + i - x0].get();
                }
                for i in n..2 * size {
                    above[1 + i] = above[size];
                }
            } else {
                for i in 0..size {
                    above[1 + i] = row[lim.min(x + i) - x0].get();
                }
                if e.not_on_right && tx == 0 {
                    for i in size..2 * size {
                        above[1 + i] = row[lim.min(x + i) - x0].get();
                    }
                } else {
                    for i in size..2 * size {
                        above[1 + i] = above[size];
                    }
                }
            }
            above[0] = if e.have_left { row[lim.min(x - 1) - x0].get() } else { base + 1 };
        } else {
            above[..=2 * size].fill(base - 1);
        }
    }
    if need_left {
        if e.have_left {
            for i in 0..size {
                left[i] = p.get(x - 1, e.max_y.min(y + i)).get();
            }
        } else {
            left[..size].fill(base + 1);
        }
    }
    let a = |i: isize| above[(i + 1) as usize];
    let max = (1 << bd) - 1;
    match mode {
        V_PRED => {
            for i in 0..size {
                let r = p.row_mut(x, y + i, size);
                for j in 0..size {
                    r[j] = T::put(above[1 + j]);
                }
            }
        }
        H_PRED => {
            for i in 0..size {
                let v = T::put(left[i]);
                p.row_mut(x, y + i, size).fill(v);
            }
        }
        TM_PRED => {
            for i in 0..size {
                let r = p.row_mut(x, y + i, size);
                for j in 0..size {
                    r[j] = T::put((above[1 + j] + left[i] - above[0]).clamp(0, max));
                }
            }
        }
        DC_PRED => {
            let v = match (e.have_left, e.have_above) {
                (true, true) => {
                    let s: i32 = left[..size].iter().sum::<i32>() + above[1..=size].iter().sum::<i32>();
                    (s + size as i32) >> (tx + 3)
                }
                (true, false) => (left[..size].iter().sum::<i32>() + (size as i32 >> 1)) >> (tx + 2),
                (false, true) => (above[1..=size].iter().sum::<i32>() + (size as i32 >> 1)) >> (tx + 2),
                (false, false) => base,
            };
            let v = T::put(v);
            for i in 0..size {
                p.row_mut(x, y + i, size).fill(v);
            }
        }
        _ => {
            let mut pred = [[0i32; 32]; 32];
            let n = size;
            match mode {
                D207_PRED => {
                    for j in 0..n {
                        pred[n - 1][j] = left[n - 1];
                    }
                    for i in 0..n - 1 {
                        pred[i][0] = avg2(left[i], left[i + 1]);
                    }
                    for i in 0..n.saturating_sub(2) {
                        pred[i][1] = avg3(left[i], left[i + 1], left[i + 2]);
                    }
                    pred[n - 2][1] = (left[n - 2] + 3 * left[n - 1] + 2) >> 2;
                    for j in 2..n {
                        for i in (0..n - 1).rev() {
                            pred[i][j] = pred[i + 1][j - 2];
                        }
                    }
                }
                D45_PRED => {
                    for i in 0..n {
                        for j in 0..n {
                            let k = (i + j) as isize;
                            pred[i][j] =
                                if i + j + 2 < 2 * n { avg3(a(k), a(k + 1), a(k + 2)) } else { a(2 * n as isize - 1) };
                        }
                    }
                }
                D63_PRED => {
                    for i in 0..n {
                        for j in 0..n {
                            let k = (i / 2 + j) as isize;
                            pred[i][j] = if i & 1 == 1 { avg3(a(k), a(k + 1), a(k + 2)) } else { avg2(a(k), a(k + 1)) };
                        }
                    }
                }
                D117_PRED => {
                    for j in 0..n {
                        pred[0][j] = avg2(a(j as isize - 1), a(j as isize));
                    }
                    pred[1][0] = avg3(left[0], a(-1), a(0));
                    for j in 1..n {
                        pred[1][j] = avg3(a(j as isize - 2), a(j as isize - 1), a(j as isize));
                    }
                    pred[2][0] = avg3(a(-1), left[0], left[1]);
                    for i in 3..n {
                        pred[i][0] = avg3(left[i - 3], left[i - 2], left[i - 1]);
                    }
                    for i in 2..n {
                        for j in 1..n {
                            pred[i][j] = pred[i - 2][j - 1];
                        }
                    }
                }
                D135_PRED => {
                    pred[0][0] = avg3(left[0], a(-1), a(0));
                    for j in 1..n {
                        pred[0][j] = avg3(a(j as isize - 2), a(j as isize - 1), a(j as isize));
                    }
                    pred[1][0] = avg3(a(-1), left[0], left[1]);
                    for i in 2..n {
                        pred[i][0] = avg3(left[i - 2], left[i - 1], left[i]);
                    }
                    for i in 1..n {
                        for j in 1..n {
                            pred[i][j] = pred[i - 1][j - 1];
                        }
                    }
                }
                _ => {
                    // D153_PRED
                    pred[0][0] = avg2(left[0], a(-1));
                    for i in 1..n {
                        pred[i][0] = avg2(left[i - 1], left[i]);
                    }
                    pred[0][1] = avg3(left[0], a(-1), a(0));
                    pred[1][1] = avg3(a(-1), left[0], left[1]);
                    for i in 2..n {
                        pred[i][1] = avg3(left[i - 2], left[i - 1], left[i]);
                    }
                    for j in 2..n {
                        pred[0][j] = avg3(a(j as isize - 3), a(j as isize - 2), a(j as isize - 1));
                    }
                    for i in 1..n {
                        for j in 2..n {
                            pred[i][j] = pred[i - 1][j - 2];
                        }
                    }
                }
            }
            for i in 0..n {
                let r = p.row_mut(x, y + i, n);
                for j in 0..n {
                    r[j] = T::put(pred[i][j]);
                }
            }
        }
    }
}

// Transform types (rows' transform named second).
pub(crate) const DCT_DCT: u8 = 0;
pub(crate) const ADST_DCT: u8 = 1;
pub(crate) const DCT_ADST: u8 = 2;

const SINPI_1_9: i64 = 5283;
const SINPI_2_9: i64 = 9929;
const SINPI_3_9: i64 = 13377;
const SINPI_4_9: i64 = 15212;

#[inline(always)]
fn r14(v: i64) -> i32 {
    ((v + (1 << 13)) >> 14) as i32
}

#[inline(always)]
fn iadst4(t: &mut [i32; 4]) {
    let (x0, x1, x2, x3) = (t[0] as i64, t[1] as i64, t[2] as i64, t[3] as i64);
    let s0 = SINPI_1_9 * x0;
    let s1 = SINPI_2_9 * x0;
    let s2 = SINPI_3_9 * x1;
    let s3 = SINPI_4_9 * x2;
    let s4 = SINPI_1_9 * x2;
    let s5 = SINPI_2_9 * x3;
    let s6 = SINPI_4_9 * x3;
    let v = (t[0].wrapping_sub(t[2]).wrapping_add(t[3])) as i64;
    let s7 = SINPI_3_9 * v;
    let x0 = s0 + s3 + s5;
    let x1 = s1 - s4 - s6;
    let x2 = s7;
    let x3 = s2;
    *t = [r14(x0 + x3), r14(x1 + x3), r14(x2), r14(x0 + x1 - x3)];
}

#[inline(always)]
fn iwht4(t: &mut [i32; 4], shift: u32) {
    let mut a = t[0] >> shift;
    let mut c = t[1] >> shift;
    let mut d = t[2] >> shift;
    let mut b = t[3] >> shift;
    a = a.wrapping_add(c);
    d = d.wrapping_sub(b);
    let e = (a.wrapping_sub(d)) >> 1;
    b = e.wrapping_sub(b);
    c = e.wrapping_sub(c);
    a = a.wrapping_sub(b);
    d = d.wrapping_add(c);
    *t = [a, b, c, d];
}

macro_rules! tx1d {
    ($n:literal, $dct:ident, $adst:ident, $buf:expr, $adst_on:expr) => {{
        let b: &mut [i32; $n] = $buf;
        if $adst_on { $adst(b) } else { $dct(b) }
    }};
}

#[inline(always)]
fn tx1d(n: usize, adst: bool, v: &mut [i32]) {
    match n {
        4 => tx1d!(4, idct4, iadst4, v.try_into().unwrap(), adst),
        8 => tx1d!(8, idct8, iadst8, v.try_into().unwrap(), adst),
        16 => tx1d!(16, idct16, iadst16, v.try_into().unwrap(), adst),
        _ => idct32(v.try_into().unwrap()),
    }
}

/// Adds the inverse transform of the `n` x `n` coefficients `c` (row-major, dequantized; cleared on return) to the
/// block at (`x`, `y`). `eob` is how many coefficients the scan read (only the first was nonzero if 1).
#[allow(clippy::too_many_arguments)]
pub(crate) fn reconstruct<T: Pixel>(
    p: &mut Stripe<T>,
    x: usize,
    y: usize,
    tx: usize,
    tx_type: u8,
    lossless: bool,
    c: &mut [i32],
    eob: usize,
    bd: u8,
) {
    let n = 4 << tx;
    let max = (1 << bd) - 1;
    if lossless {
        let mut out = [[0i32; 4]; 4];
        for i in 0..4 {
            let mut t: [i32; 4] = c[i * 4..i * 4 + 4].try_into().unwrap();
            iwht4(&mut t, 2);
            out[i] = t;
        }
        for j in 0..4 {
            let mut t = [out[0][j], out[1][j], out[2][j], out[3][j]];
            iwht4(&mut t, 0);
            for i in 0..4 {
                let px = &mut p.row_mut(x + j, y + i, 1)[0];
                *px = T::put((px.get() + t[i]).clamp(0, max));
            }
        }
        c[..16].fill(0);
        return;
    }
    let shift = if tx == 0 {
        4
    } else if tx == 1 {
        5
    } else {
        6
    };
    if eob == 1 && tx_type == DCT_DCT {
        // Only the DC: every output is the same.
        let v = r14(c[0] as i64 * 11585);
        let v = r14(v as i64 * 11585);
        let v = (v + (1 << (shift - 1))) >> shift;
        c[0] = 0;
        for i in 0..n {
            for px in p.row_mut(x, y + i, n) {
                *px = T::put((px.get() + v).clamp(0, max));
            }
        }
        return;
    }
    let row_adst = tx_type == DCT_ADST || tx_type == 3;
    let col_adst = tx_type == ADST_DCT || tx_type == 3;
    // Rows (all-zero rows stay zero).
    for i in 0..n {
        let row = &mut c[i * n..i * n + n];
        if row.iter().any(|&v| v != 0) {
            tx1d(n, row_adst, row);
        }
    }
    // Columns, then rounding and adding.
    let mut col = [0i32; 32];
    let mut out = [[0i32; 32]; 32];
    for j in 0..n {
        for i in 0..n {
            col[i] = c[i * n + j];
        }
        tx1d(n, col_adst, &mut col[..n]);
        for i in 0..n {
            out[i][j] = col[i].wrapping_add(1 << (shift - 1)) >> shift;
        }
    }
    for i in 0..n {
        let r = p.row_mut(x, y + i, n);
        for j in 0..n {
            r[j] = T::put((r[j].get() + out[i][j]).clamp(0, max));
        }
    }
    c[..n * n].fill(0);
}
