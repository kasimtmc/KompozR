//! Prediction and reconstruction (RFC 6386 sections 12, 14 and 18): intra predictors, the inverse WHT and DCT,
//! and motion-compensated prediction with the six-tap or bilinear filters.

use super::modes::*;

/// The inverse Walsh-Hadamard transform of the Y2 block: the 16 Y blocks' DC values.
pub(crate) fn inverse_wht(input: &[i16; 16]) -> [i16; 16] {
    let mut tmp = [0i32; 16];
    for i in 0..4 {
        let ip = |k: usize| input[i + k] as i32;
        let a1 = ip(0) + ip(12);
        let b1 = ip(4) + ip(8);
        let c1 = ip(4) - ip(8);
        let d1 = ip(0) - ip(12);
        tmp[i] = a1 + b1;
        tmp[4 + i] = c1 + d1;
        tmp[8 + i] = a1 - b1;
        tmp[12 + i] = d1 - c1;
    }
    let mut out = [0i16; 16];
    for i in 0..4 {
        // The first pass's results are 16-bit, as the reference decoder keeps them.
        let ip = |k: usize| tmp[4 * i + k] as i16 as i32;
        let a1 = ip(0) + ip(3);
        let b1 = ip(1) + ip(2);
        let c1 = ip(1) - ip(2);
        let d1 = ip(0) - ip(3);
        out[4 * i] = ((a1 + b1 + 3) >> 3) as i16;
        out[4 * i + 1] = ((c1 + d1 + 3) >> 3) as i16;
        out[4 * i + 2] = ((a1 - b1 + 3) >> 3) as i16;
        out[4 * i + 3] = ((d1 - c1 + 3) >> 3) as i16;
    }
    out
}

const COS_PI8_SQRT2_MINUS1: i32 = 20091;
const SIN_PI8_SQRT2: i32 = 35468;

#[inline(always)]
fn clamp255(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

/// Adds the inverse DCT of `coeffs` to the 4x4 block at `dst[pos..]`.
#[inline]
pub(crate) fn idct_add(coeffs: &[i16; 16], dst: &mut [u8], pos: usize, stride: usize) {
    let mut tmp = [0i16; 16];
    for i in 0..4 {
        let ip = |k: usize| coeffs[i + k] as i32;
        let a1 = ip(0) + ip(8);
        let b1 = ip(0) - ip(8);
        let temp1 = (ip(4) * SIN_PI8_SQRT2) >> 16;
        let temp2 = ip(12) + ((ip(12) * COS_PI8_SQRT2_MINUS1) >> 16);
        let c1 = temp1 - temp2;
        let temp1 = ip(4) + ((ip(4) * COS_PI8_SQRT2_MINUS1) >> 16);
        let temp2 = (ip(12) * SIN_PI8_SQRT2) >> 16;
        let d1 = temp1 + temp2;
        tmp[i] = (a1 + d1) as i16;
        tmp[12 + i] = (a1 - d1) as i16;
        tmp[4 + i] = (b1 + c1) as i16;
        tmp[8 + i] = (b1 - c1) as i16;
    }
    for i in 0..4 {
        let ip = |k: usize| tmp[4 * i + k] as i32;
        let a1 = ip(0) + ip(2);
        let b1 = ip(0) - ip(2);
        let temp1 = (ip(1) * SIN_PI8_SQRT2) >> 16;
        let temp2 = ip(3) + ((ip(3) * COS_PI8_SQRT2_MINUS1) >> 16);
        let c1 = temp1 - temp2;
        let temp1 = ip(1) + ((ip(1) * COS_PI8_SQRT2_MINUS1) >> 16);
        let temp2 = (ip(3) * SIN_PI8_SQRT2) >> 16;
        let d1 = temp1 + temp2;
        let row = &mut dst[pos + i * stride..pos + i * stride + 4];
        row[0] = clamp255(row[0] as i32 + ((a1 + d1 + 4) >> 3));
        row[3] = clamp255(row[3] as i32 + ((a1 - d1 + 4) >> 3));
        row[1] = clamp255(row[1] as i32 + ((b1 + c1 + 4) >> 3));
        row[2] = clamp255(row[2] as i32 + ((b1 - c1 + 4) >> 3));
    }
}

/// Adds a DC-only block's inverse DCT (one value) to the 4x4 block at `dst[pos..]`.
#[inline]
pub(crate) fn idct_dc_add(dc: i16, dst: &mut [u8], pos: usize, stride: usize) {
    let a = (dc as i32 + 4) >> 3;
    for i in 0..4 {
        for v in &mut dst[pos + i * stride..pos + i * stride + 4] {
            *v = clamp255(*v as i32 + a);
        }
    }
}

/// A block's prediction edges: `above[0]` the above-left sample, `above[1..]` the row above (and above-right),
/// `left` the column on the left.
pub(crate) struct Edges<'a> {
    pub above: &'a [u8],
    pub left: &'a [u8],
}

/// The 16x16 or 8x8 predictors (DC, V, H, TM), into `dst` (`n` x `n` at `pos`, row pitch `stride`).
/// `have_above` / `have_left`: whether those edges are inside the frame (DC's average uses only those).
pub(crate) fn predict_mb(
    mode: u8,
    n: usize,
    e: &Edges,
    have_above: bool,
    have_left: bool,
    dst: &mut [u8],
    pos: usize,
    stride: usize,
) {
    let above = &e.above[1..1 + n];
    let left = &e.left[..n];
    match mode {
        DC_PRED => {
            let shift = if n == 16 { 3 } else { 2 };
            let mut sum = 0u32;
            let mut count_shift = shift;
            if have_above {
                sum += above.iter().map(|&v| v as u32).sum::<u32>();
                count_shift += 1;
            }
            if have_left {
                sum += left.iter().map(|&v| v as u32).sum::<u32>();
                count_shift += 1;
            }
            let dc =
                if have_above || have_left { ((sum + (1 << (count_shift - 1))) >> count_shift) as u8 } else { 128 };
            for y in 0..n {
                dst[pos + y * stride..pos + y * stride + n].fill(dc);
            }
        }
        V_PRED => {
            for y in 0..n {
                dst[pos + y * stride..pos + y * stride + n].copy_from_slice(above);
            }
        }
        H_PRED => {
            for y in 0..n {
                dst[pos + y * stride..pos + y * stride + n].fill(left[y]);
            }
        }
        _ => {
            let p = e.above[0] as i32;
            for y in 0..n {
                let l = left[y] as i32 - p;
                let row = &mut dst[pos + y * stride..pos + y * stride + n];
                for x in 0..n {
                    row[x] = clamp255(l + above[x] as i32);
                }
            }
        }
    }
}

/// A 4x4 subblock predictor of B_PRED: `a` holds the above-left sample then 8 above (4 above, 4 above-right),
/// `l` the 4 left ones.
pub(crate) fn predict_subblock(mode: u8, a: &[u8; 9], l: &[u8; 4], dst: &mut [u8], pos: usize, stride: usize) {
    let p = a[0] as i32;
    let ab = |i: usize| a[1 + i] as i32;
    let lf = |i: usize| l[i] as i32;
    let mut b = [[0u8; 4]; 4];
    let avg3 = |x: i32, y: i32, z: i32| ((x + 2 * y + z + 2) >> 2) as u8;
    let avg2 = |x: i32, y: i32| ((x + y + 1) >> 1) as u8;
    match mode {
        B_DC_PRED => {
            let mut sum = 4;
            for i in 0..4 {
                sum += ab(i) + lf(i);
            }
            b = [[(sum >> 3) as u8; 4]; 4];
        }
        B_TM_PRED => {
            for (y, row) in b.iter_mut().enumerate() {
                for (x, v) in row.iter_mut().enumerate() {
                    *v = clamp255(lf(y) + ab(x) - p);
                }
            }
        }
        B_VE_PRED => {
            let row = [
                avg3(p, ab(0), ab(1)),
                avg3(ab(0), ab(1), ab(2)),
                avg3(ab(1), ab(2), ab(3)),
                avg3(ab(2), ab(3), ab(4)),
            ];
            b = [row; 4];
        }
        B_HE_PRED => {
            b[0] = [avg3(p, lf(0), lf(1)); 4];
            b[1] = [avg3(lf(0), lf(1), lf(2)); 4];
            b[2] = [avg3(lf(1), lf(2), lf(3)); 4];
            b[3] = [avg3(lf(2), lf(3), lf(3)); 4];
        }
        B_LD_PRED => {
            for (y, row) in b.iter_mut().enumerate() {
                for (x, v) in row.iter_mut().enumerate() {
                    let i = x + y;
                    *v = if i < 6 { avg3(ab(i), ab(i + 1), ab(i + 2)) } else { avg3(ab(6), ab(7), ab(7)) };
                }
            }
        }
        B_RD_PRED => {
            // The edge from bottom-left to top-right: l[3], l[2], l[1], l[0], p, a[0..4].
            let e = [lf(3), lf(2), lf(1), lf(0), p, ab(0), ab(1), ab(2), ab(3)];
            for (y, row) in b.iter_mut().enumerate() {
                for (x, v) in row.iter_mut().enumerate() {
                    let i = 3 - y + x;
                    *v = avg3(e[i], e[i + 1], e[i + 2]);
                }
            }
        }
        B_VR_PRED => {
            b[0] = [avg2(p, ab(0)), avg2(ab(0), ab(1)), avg2(ab(1), ab(2)), avg2(ab(2), ab(3))];
            b[1] = [avg3(lf(0), p, ab(0)), avg3(p, ab(0), ab(1)), avg3(ab(0), ab(1), ab(2)), avg3(ab(1), ab(2), ab(3))];
            b[2] = [avg3(lf(1), lf(0), p), b[0][0], b[0][1], b[0][2]];
            b[3] = [avg3(lf(2), lf(1), lf(0)), b[1][0], b[1][1], b[1][2]];
        }
        B_VL_PRED => {
            b[0] = [avg2(ab(0), ab(1)), avg2(ab(1), ab(2)), avg2(ab(2), ab(3)), avg2(ab(3), ab(4))];
            b[1] = [
                avg3(ab(0), ab(1), ab(2)),
                avg3(ab(1), ab(2), ab(3)),
                avg3(ab(2), ab(3), ab(4)),
                avg3(ab(3), ab(4), ab(5)),
            ];
            b[2] = [b[0][1], b[0][2], b[0][3], avg3(ab(4), ab(5), ab(6))];
            b[3] = [b[1][1], b[1][2], b[1][3], avg3(ab(5), ab(6), ab(7))];
        }
        B_HD_PRED => {
            b[0] = [avg2(lf(0), p), avg3(lf(0), p, ab(0)), avg3(p, ab(0), ab(1)), avg3(ab(0), ab(1), ab(2))];
            b[1] = [avg2(lf(1), lf(0)), avg3(lf(1), lf(0), p), b[0][0], b[0][1]];
            b[2] = [avg2(lf(2), lf(1)), avg3(lf(2), lf(1), lf(0)), b[1][0], b[1][1]];
            b[3] = [avg2(lf(3), lf(2)), avg3(lf(3), lf(2), lf(1)), b[2][0], b[2][1]];
        }
        _ => {
            // B_HU_PRED.
            b[0] = [avg2(lf(0), lf(1)), avg3(lf(0), lf(1), lf(2)), avg2(lf(1), lf(2)), avg3(lf(1), lf(2), lf(3))];
            b[1] = [b[0][2], b[0][3], avg2(lf(2), lf(3)), avg3(lf(2), lf(3), lf(3))];
            b[2] = [b[1][2], b[1][3], l[3], l[3]];
            b[3] = [l[3]; 4];
        }
    }
    for (y, row) in b.iter().enumerate() {
        dst[pos + y * stride..pos + y * stride + 4].copy_from_slice(row);
    }
}

/// A reference plane: its samples, pitch and decoded size (the macroblock-aligned one; beyond it the edge samples
/// repeat without end).
pub(crate) struct RefPlane<'a> {
    pub data: &'a [u8],
    pub stride: usize,
    pub width: usize,
    pub height: usize,
}

/// Predicts the `w` x `h` block at (`x`, `y`) of a plane from `r`, displaced by `mv` (eighth pixels; luma's always
/// even), into `dst` at `pos`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn predict_inter(
    r: &RefPlane,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    mv: Mv,
    filters: &[[i32; 6]; 8],
    dst: &mut [u8],
    pos: usize,
    dst_stride: usize,
) {
    let mx = (mv.x & 7) as usize;
    let my = (mv.y & 7) as usize;
    let x0 = x as isize + (mv.x as isize >> 3) - 2;
    let y0 = y as isize + (mv.y as isize >> 3) - 2;
    let (bw, bh) = (w + 5, h + 5);
    // The source block with two samples before and three after (the six taps' reach), taken from the plane or
    // built with its edges repeated.
    let mut emu = [0u8; 21 * 21];
    let (src, src_stride, base) = if x0 >= 0 && y0 >= 0 && x0 as usize + bw <= r.width && y0 as usize + bh <= r.height {
        (r.data, r.stride, y0 as usize * r.stride + x0 as usize)
    } else {
        for j in 0..bh {
            let sy = (y0 + j as isize).clamp(0, r.height as isize - 1) as usize;
            let row = &r.data[sy * r.stride..sy * r.stride + r.width];
            for i in 0..bw {
                let sx = (x0 + i as isize).clamp(0, r.width as isize - 1) as usize;
                emu[j * 21 + i] = row[sx];
            }
        }
        (&emu[..], 21, 0)
    };
    let origin = base + 2 * src_stride + 2;
    if mx == 0 && my == 0 {
        for j in 0..h {
            dst[pos + j * dst_stride..pos + j * dst_stride + w]
                .copy_from_slice(&src[origin + j * src_stride..origin + j * src_stride + w]);
        }
        return;
    }
    let fx = &filters[mx];
    let fy = &filters[my];
    if my == 0 {
        for j in 0..h {
            let s = origin + j * src_stride;
            for i in 0..w {
                let t = &src[s + i - 2..s + i + 4];
                dst[pos + j * dst_stride + i] = filter6(t, fx);
            }
        }
        return;
    }
    if mx == 0 {
        for j in 0..h {
            for i in 0..w {
                let s = origin + j * src_stride + i;
                let t = [
                    src[s - 2 * src_stride],
                    src[s - src_stride],
                    src[s],
                    src[s + src_stride],
                    src[s + 2 * src_stride],
                    src[s + 3 * src_stride],
                ];
                dst[pos + j * dst_stride + i] = filter6(&t, fy);
            }
        }
        return;
    }
    // Two passes: horizontally over h + 5 rows (clamped to 8 bits), then vertically.
    let mut tmp = [0u8; 16 * 21];
    for j in 0..h + 5 {
        let s = base + j * src_stride + 2;
        for i in 0..w {
            tmp[j * 16 + i] = filter6(&src[s + i - 2..s + i + 4], fx);
        }
    }
    for j in 0..h {
        for i in 0..w {
            let s = (j + 2) * 16 + i;
            let t = [tmp[s - 32], tmp[s - 16], tmp[s], tmp[s + 16], tmp[s + 32], tmp[s + 48]];
            dst[pos + j * dst_stride + i] = filter6(&t, fy);
        }
    }
}

#[inline(always)]
fn filter6(t: &[u8], f: &[i32; 6]) -> u8 {
    let v = t[0] as i32 * f[0]
        + t[1] as i32 * f[1]
        + t[2] as i32 * f[2]
        + t[3] as i32 * f[3]
        + t[4] as i32 * f[4]
        + t[5] as i32 * f[5]
        + 64;
    clamp255(v >> 7)
}
