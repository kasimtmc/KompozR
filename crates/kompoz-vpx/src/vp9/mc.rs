//! VP9's block inter prediction (spec section 8.5.2.4): eight-tap sub-sample interpolation from a reference plane,
//! at the reference's own scale, positions past its edges taking the nearest edge sample.

use super::fp::BandSrc;
use super::tables::SUBPEL_FILTERS;
use crate::frame::Pixel;

/// One plane of a reference frame: in one piece (`data`, rows `stride` apart), or, while frame-parallel decoding
/// still reconstructs the reference, in superblock rows as they get finished (`bands`; `data` is then empty).
pub(crate) struct RefPlane<'a, T> {
    pub data: &'a [T],
    pub stride: usize,
    /// The last column and row of the reference's visible samples.
    pub last_x: i32,
    pub last_y: i32,
    pub bands: Option<BandSrc<'a, T>>,
}

/// The first and last rows (of the reference's plane, before clamping to it) that predicting `h` rows from row
/// `y` (in 1/16 sample units), `step_y` sixteenths apart, reads.
#[inline(always)]
pub(crate) fn rows_read(y: i32, step_y: i32, h: usize) -> (i32, i32) {
    let top = (y >> 4) - 3;
    let rows = (((h as i32 - 1) * step_y + 15) >> 4) + 8;
    (top, top + rows.max((((y & 15) + (h as i32 - 1) * step_y) >> 4) + 8) - 1)
}

/// Scratch space for one prediction: the source window when it has to be built, and the horizontal pass.
pub(crate) struct McScratch<T> {
    window: Vec<T>,
    tmp: Vec<i32>,
}

impl<T: Pixel> McScratch<T> {
    pub fn new() -> McScratch<T> {
        McScratch { window: vec![T::default(); 144 * 144], tmp: vec![0; 64 * 144] }
    }
}

crate::simd::multiversion! {
    /// Predicts the `w` x `h` block whose first sample is at (`x`, `y`) in 1/16 sample units of `r` and whose
    /// samples are `step_x`, `step_y` sixteenths apart, into `out` (row stride `w`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn predict<T: Pixel>(
        r: &RefPlane<T>,
        s: &mut McScratch<T>,
        x: i32,
        y: i32,
        step_x: i32,
        step_y: i32,
        w: usize,
        h: usize,
        filter: usize,
        bd: u8,
        out: &mut [u16],
    ) => predict_impl
}

#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn predict_impl<T: Pixel>(
    r: &RefPlane<T>,
    s: &mut McScratch<T>,
    x: i32,
    y: i32,
    step_x: i32,
    step_y: i32,
    w: usize,
    h: usize,
    filter: usize,
    bd: u8,
    out: &mut [u16],
) {
    let max = (1i32 << bd) - 1;
    let kernels = &SUBPEL_FILTERS[filter];
    // The window of source samples the filters read.
    let left = (x >> 4) - 3;
    let right = ((x + (w as i32 - 1) * step_x) >> 4) + 4;
    let (top, bottom) = rows_read(y, step_y, h);
    let rows = (((h as i32 - 1) * step_y + 15) >> 4) + 8;
    let ww = (right - left + 1) as usize;
    let wh = (bottom - top + 1) as usize;
    let (src, stride, base): (&[T], usize, usize) = if let Some(b) = &r.bands {
        b.window(left, top, right, bottom, r.last_x, r.last_y, &mut s.window)
    } else if left >= 0 && top >= 0 && right <= r.last_x && bottom <= r.last_y {
        (r.data, r.stride, top as usize * r.stride + left as usize)
    } else {
        for j in 0..wh {
            let sy = (top + j as i32).clamp(0, r.last_y) as usize * r.stride;
            let dst = &mut s.window[j * ww..j * ww + ww];
            for (i, d) in dst.iter_mut().enumerate() {
                *d = r.data[sy + (left + i as i32).clamp(0, r.last_x) as usize];
            }
        }
        (&s.window, ww, 0)
    };
    let at = |row: usize, col: usize| src[base + row * stride + col].get();
    if step_x == 16 && step_y == 16 {
        let fx = (x & 15) as usize;
        let fy = (y & 15) as usize;
        if fx == 0 && fy == 0 {
            for i in 0..h {
                let row = &src[base + (i + 3) * stride + 3..][..w];
                for (o, v) in out[i * w..(i + 1) * w].iter_mut().zip(row) {
                    *o = v.get() as u16;
                }
            }
        } else if fy == 0 {
            for i in 0..h {
                let row = &src[base + (i + 3) * stride..][..w + 7];
                filter_h(row, &kernels[fx], w, max, |j, v| out[i * w + j] = v as u16);
            }
        } else if fx == 0 {
            let k = &kernels[fy];
            for i in 0..h {
                let mut acc = [64i32; 64];
                for (t, &kt) in k.iter().enumerate() {
                    let row = &src[base + (i + t) * stride + 3..][..w];
                    for (a, v) in acc[..w].iter_mut().zip(row) {
                        *a += kt * v.get();
                    }
                }
                for (o, a) in out[i * w..(i + 1) * w].iter_mut().zip(&acc[..w]) {
                    *o = (a >> 7).clamp(0, max) as u16;
                }
            }
        } else {
            let th = h + 7;
            let tmp = &mut s.tmp;
            for i in 0..th {
                let row = &src[base + i * stride..][..w + 7];
                filter_h(row, &kernels[fx], w, max, |j, v| tmp[i * w + j] = v);
            }
            let k = &kernels[fy];
            for i in 0..h {
                let mut acc = [64i32; 64];
                for (t, &kt) in k.iter().enumerate() {
                    let row = &tmp[(i + t) * w..][..w];
                    for (a, v) in acc[..w].iter_mut().zip(row) {
                        *a += kt * v;
                    }
                }
                for (o, a) in out[i * w..(i + 1) * w].iter_mut().zip(&acc[..w]) {
                    *o = (a >> 7).clamp(0, max) as u16;
                }
            }
        }
        return;
    }
    // Scaled: the spec's process as it is.
    let ih = rows as usize;
    for rr in 0..ih {
        for c in 0..w {
            let p = x + step_x * c as i32;
            let k = &kernels[(p & 15) as usize];
            let col = ((p >> 4) - left - 3) as usize;
            let mut sum = 0;
            for t in 0..8 {
                sum += k[t] * at(rr, col + t);
            }
            s.tmp[rr * w + c] = ((sum + 64) >> 7).clamp(0, max);
        }
    }
    for rr in 0..h {
        let p = (y & 15) + step_y * rr as i32;
        let k = &kernels[(p & 15) as usize];
        let r0 = (p >> 4) as usize;
        for c in 0..w {
            let mut sum = 0;
            for t in 0..8 {
                sum += k[t] * s.tmp[(r0 + t) * w + c];
            }
            out[rr * w + c] = ((sum + 64) >> 7).clamp(0, max) as u16;
        }
    }
}

/// The horizontal 8-tap filter over a row (`row` holds the `w` + 7 samples it reads), each result to `put`.
#[inline(always)]
fn filter_h<T: Pixel>(row: &[T], k: &[i32; 8], w: usize, max: i32, mut put: impl FnMut(usize, i32)) {
    let mut acc = [64i32; 64];
    for (t, &kt) in k.iter().enumerate() {
        for (a, v) in acc[..w].iter_mut().zip(&row[t..t + w]) {
            *a += kt * v.get();
        }
    }
    for (j, a) in acc[..w].iter().enumerate() {
        put(j, (a >> 7).clamp(0, max));
    }
}
