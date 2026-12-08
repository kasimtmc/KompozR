//! Blocks of coefficients made samples: the 8 x 8 inverse DCT, and the reduced ones a scaled-down decode uses.
//!
//! The 8 x 8 one is the integer transform of Loeffler, Ligtenberg and Moschytz as libjpeg's "islow" and stb_image
//! factor it, its constants 12 bits: the same samples on every processor, whichever way it is computed.

use super::simd;

/// A block's samples into `out`, `stride` bytes a row: `nx` x `ny` of them (1, 2, 4 or 8 each way), `end` one past
/// the zigzag position of its last coefficient that isn't zero.
pub(super) fn inverse(block: &[i16; 64], end: usize, nx: usize, ny: usize, out: &mut [u8], stride: usize) {
    if end <= 1 {
        let sample = ((block[0] as i32 + 4 + 1024) >> 3).clamp(0, 255) as u8;
        for row in out.chunks_mut(stride).take(ny) {
            row[..nx].fill(sample);
        }
        return;
    }
    match (nx, ny) {
        // (Up to the 10th position only the first four of each row and column aren't zero.)
        (8, 8) if end <= 10 => simd::inverse_8x8::<true>(block, out, stride),
        (8, 8) => simd::inverse_8x8::<false>(block, out, stride),
        (8, 4) => reduced::<8, 4>(block, out, stride),
        (8, 2) => reduced::<8, 2>(block, out, stride),
        (8, 1) => reduced::<8, 1>(block, out, stride),
        (4, 8) => reduced::<4, 8>(block, out, stride),
        (4, 4) => reduced::<4, 4>(block, out, stride),
        (4, 2) => reduced::<4, 2>(block, out, stride),
        (4, 1) => reduced::<4, 1>(block, out, stride),
        (2, 8) => reduced::<2, 8>(block, out, stride),
        (2, 4) => reduced::<2, 4>(block, out, stride),
        (2, 2) => reduced::<2, 2>(block, out, stride),
        (2, 1) => reduced::<2, 1>(block, out, stride),
        (1, 8) => reduced::<1, 8>(block, out, stride),
        (1, 4) => reduced::<1, 4>(block, out, stride),
        (1, 2) => reduced::<1, 2>(block, out, stride),
        _ => reduced::<1, 1>(block, out, stride),
    }
}

/// How many coefficients from the first on, in zigzag order, an `nx` x `ny` block needs.
pub(super) fn coefficients(nx: usize, ny: usize) -> usize {
    let needed = |&at: &u8| (at as usize % 8) < nx && (at as usize / 8) < ny;
    super::bits::ZIGZAG.iter().rposition(needed).map_or(1, |k| k + 1)
}

/// cos(i pi / 16).
const COS: [f32; 9] =
    [1.0, 0.980_785_25, 0.923_879_5, 0.831_469_6, 0.707_106_77, 0.555_570_24, 0.382_683_43, 0.195_090_32, 0.0];

const fn cosine(i: usize) -> f32 {
    match i % 32 {
        i @ 0..=8 => COS[i],
        i @ 9..=16 => -COS[16 - i],
        i @ 17..=24 => -COS[i - 16],
        i => COS[32 - i],
    }
}

/// What each coefficient of a row adds to each of `N` samples that stand for 8: the average over the 8 / N samples
/// of the full transform each covers. Only the first `N` coefficients are used: what the others would add to such
/// an average is mostly aliasing.
const fn averages<const N: usize>() -> [[f32; N]; N] {
    let mut weights = [[0.0; N]; N];
    let each = 8 / N;
    let mut u = 0;
    while u < N {
        let mut x = 0;
        while x < 8 {
            let scale = if u == 0 { 0.5 * COS[4] } else { 0.5 };
            weights[u][x / each] += scale * cosine((2 * x + 1) * u) / each as f32;
            x += 1;
        }
        u += 1;
    }
    weights
}

struct Averages<const N: usize>;

impl<const N: usize> Averages<N> {
    const WEIGHTS: [[f32; N]; N] = averages::<N>();
}

/// `NX` x `NY` samples, each the average of the 8 / NX x 8 / NY the whole transform has there, from the block's first
/// `NX` x `NY` coefficients. (In floats: without multiply-adds, the same on every processor too.)
#[allow(clippy::needless_range_loop)] // (Plainer by indices.)
fn reduced<const NX: usize, const NY: usize>(block: &[i16; 64], out: &mut [u8], stride: usize) {
    let mut columns = [[0f32; NX]; NY];
    for v in 0..NY {
        let mut row = [0f32; NX];
        for u in 0..NX {
            row[u] = block[v * 8 + u] as f32;
        }
        for y in 0..NY {
            let weight = Averages::<NY>::WEIGHTS[v][y];
            for u in 0..NX {
                columns[y][u] += row[u] * weight;
            }
        }
    }
    for (row, out) in columns.iter().zip(out.chunks_mut(stride)) {
        let mut samples = [128.5f32; NX];
        for u in 0..NX {
            for x in 0..NX {
                samples[x] += row[u] * Averages::<NX>::WEIGHTS[u][x];
            }
        }
        for x in 0..NX {
            out[x] = samples[x] as u8;
        }
    }
}
