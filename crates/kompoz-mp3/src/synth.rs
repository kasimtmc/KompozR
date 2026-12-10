//! The polyphase synthesis filterbank (ISO/IEC 11172-3 2.4.3.2 / Annex A Figure A.2): 32 subband samples in, 32
//! PCM samples out, through a 32-point DCT (the matrixing's 64 values have only 32 distinct ones) into a 1024-value
//! FIFO, windowed by the standard's 512-tap window D (Table 3-B.3).

use std::sync::OnceLock;

use crate::simd::multiversion;

/// The window D's first 257 coefficients, in units of 2^-16 (the standard gives them to 9 decimals: exactly these
/// integers over 65536). The rest follow from the prototype filter's symmetry: `D[512 - i] = -D[i]`, except where
/// `i` is a multiple of 64 (`D[512 - i] = D[i]`).
#[rustfmt::skip]
const WINDOW_HALF: [i32; 257] = [
    0, -1, -1, -1, -1, -1, -1, -2, -2, -2, -2, -3, -3, -4, -4, -5,
    -5, -6, -7, -7, -8, -9, -10, -11, -13, -14, -16, -17, -19, -21, -24, -26,
    -29, -31, -35, -38, -41, -45, -49, -53, -58, -63, -68, -73, -79, -85, -91, -97,
    -104, -111, -117, -125, -132, -139, -147, -154, -161, -169, -176, -183, -190, -196, -202, -208,
    213, 218, 222, 225, 227, 228, 228, 227, 224, 221, 215, 208, 200, 189, 177, 163,
    146, 127, 106, 83, 57, 29, -2, -36, -72, -111, -153, -197, -244, -294, -347, -401,
    -459, -519, -581, -645, -711, -779, -848, -919, -991, -1064, -1137, -1210, -1283, -1356, -1428, -1498,
    -1567, -1634, -1698, -1759, -1817, -1870, -1919, -1962, -2001, -2032, -2057, -2075, -2085, -2087, -2080, -2063,
    2037, 2000, 1952, 1893, 1822, 1739, 1644, 1535, 1414, 1280, 1131, 970, 794, 605, 402, 185,
    -45, -288, -545, -814, -1095, -1388, -1692, -2006, -2330, -2663, -3004, -3351, -3705, -4063, -4425, -4788,
    -5153, -5517, -5879, -6237, -6589, -6935, -7271, -7597, -7910, -8209, -8491, -8755, -8998, -9219, -9416, -9585,
    -9727, -9838, -9916, -9959, -9966, -9935, -9863, -9750, -9592, -9389, -9139, -8840, -8492, -8092, -7640, -7134,
    6574, 5959, 5288, 4561, 3776, 2935, 2037, 1082, 70, -998, -2122, -3300, -4533, -5818, -7154, -8540,
    -9975, -11455, -12980, -14548, -16155, -17799, -19478, -21189, -22929, -24694, -26482, -28289, -30112, -31947, -33791, -35640,
    -37489, -39336, -41176, -43006, -44821, -46617, -48390, -50137, -51853, -53534, -55178, -56778, -58333, -59838, -61289, -62684,
    -64019, -65290, -66494, -67629, -68692, -69679, -70590, -71420, -72169, -72835, -73415, -73908, -74313, -74630, -74856, -74992,
    75038,
];

/// The filterbank's constant tables.
struct Tables {
    /// The window D, all 512 coefficients.
    window: [f32; 512],
    /// The DCT's matrix: row `k` holds `cos(pi * j * (2k + 1) / 64)` for `j` in 0..32.
    dct: [[f32; 32]; 32],
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut window = [0f32; 512];
        for i in 0..=256 {
            window[i] = WINDOW_HALF[i] as f32 / 65536.0;
        }
        for i in 1..256 {
            let d = WINDOW_HALF[i] as f32 / 65536.0;
            window[512 - i] = if i % 64 == 0 { d } else { -d };
        }
        let mut dct = [[0f32; 32]; 32];
        for (k, row) in dct.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = (std::f64::consts::PI * j as f64 * (2 * k + 1) as f64 / 64.0).cos() as f32;
            }
        }
        Tables { window, dct }
    })
}

/// One channel's filterbank state: the FIFO of the last 16 matrixed vectors.
#[derive(Clone)]
pub(crate) struct Synth {
    /// The FIFO as a ring: the newest vector at `v[pos..pos + 64]`, the one before it at `pos + 64`, and so on.
    v: [f32; 1024],
    pos: usize,
}

impl Synth {
    pub(crate) fn new() -> Synth {
        Synth { v: [0.0; 1024], pos: 0 }
    }

    /// Forgets the past samples.
    pub(crate) fn reset(&mut self) {
        self.v = [0.0; 1024];
        self.pos = 0;
    }

    /// Turns `slots` (each 32 subband samples, in time order) into PCM samples written to `out` every `stride`
    /// values (the channel's place among interleaved channels).
    pub(crate) fn run(&mut self, slots: &[[f32; 32]], out: &mut [f32], stride: usize) {
        let t = tables();
        for (n, s) in slots.iter().enumerate() {
            let mut pcm = [0f32; 32];
            self.pos = (self.pos + 1024 - 64) & 1023;
            slot(&mut self.v, self.pos, s, &mut pcm, &t.dct, &t.window);
            for (j, &p) in pcm.iter().enumerate() {
                if let Some(o) = out.get_mut((n * 32 + j) * stride) {
                    *o = p;
                }
            }
        }
    }
}

multiversion! {
    /// One slot: the matrixing into the FIFO's newest vector at `pos`, then the windowing into 32 PCM samples.
    fn slot(v: &mut [f32; 1024], pos: usize, s: &[f32; 32], pcm: &mut [f32; 32], dct: &[[f32; 32]; 32], window: &[f32; 512]) => slot_impl
}

#[inline(always)]
fn slot_impl(
    v: &mut [f32; 1024],
    pos: usize,
    s: &[f32; 32],
    pcm: &mut [f32; 32],
    dct: &[[f32; 32]; 32],
    window: &[f32; 512],
) {
    // C[j] = sum over k of S[k] cos(pi j (2k + 1) / 64).
    let mut c = [0f32; 32];
    for (k, row) in dct.iter().enumerate() {
        let sk = s[k];
        for j in 0..32 {
            c[j] += sk * row[j];
        }
    }
    // The matrixed vector V[i] = cos((16 + i)(2k + 1) pi / 64) summed over k: C[16 + i] for i < 16, 0 at 16,
    // -C[48 - i] for 17..=48, -C[i - 48] above.
    let vec: &mut [f32; 64] = (&mut v[pos..pos + 64]).try_into().unwrap();
    vec[..16].copy_from_slice(&c[16..]);
    vec[16] = 0.0;
    for i in 17..=48 {
        vec[i] = -c[48 - i];
    }
    for i in 49..64 {
        vec[i] = -c[i - 48];
    }
    // out[j] = sum over i of V'[128i + j] D[64i + j] + V'[128i + 96 + j] D[64i + 32 + j] (V' the FIFO, newest first).
    let mut acc = [0f32; 32];
    for i in 0..8 {
        let a = (pos + i * 128) & 1023;
        let b = (pos + i * 128 + 96) & 1023;
        let va: &[f32; 32] = v[a..a + 32].try_into().unwrap();
        let vb: &[f32; 32] = v[b..b + 32].try_into().unwrap();
        let da: &[f32; 32] = window[64 * i..64 * i + 32].try_into().unwrap();
        let db: &[f32; 32] = window[64 * i + 32..64 * i + 64].try_into().unwrap();
        for j in 0..32 {
            acc[j] += va[j] * da[j] + vb[j] * db[j];
        }
    }
    *pcm = acc;
}
