//! CELT's small tables (RFC 6716 4.3) and the 48 kHz mode's derived ones.

pub(crate) use super::tables_gen::*;

pub(crate) const NB_EBANDS: usize = 21;
pub(crate) const OVERLAP: usize = 120;
pub(crate) const SHORT_MDCT_SIZE: usize = 120;
pub(crate) const MAX_LM: usize = 3;
pub(crate) const PREEMPH: f32 = 27853.0 / 32768.0;

pub(crate) static TF_SELECT_TABLE: [[i8; 8]; 4] = [
    [0, -1, 0, -1, 0, -1, 0, -1],
    [0, -1, 0, -2, 1, 0, 1, -1],
    [0, -2, 0, -3, 2, 0, 1, -1],
    [0, -2, 0, -3, 3, 0, 1, -1],
];
pub(crate) static SPREAD_ICDF: [u8; 4] = [25, 23, 2, 0];
pub(crate) static TRIM_ICDF: [u8; 11] = [126, 124, 119, 109, 87, 41, 19, 9, 4, 2, 0];
pub(crate) static TAPSET_ICDF: [u8; 3] = [2, 1, 0];
pub(crate) static SMALL_ENERGY_ICDF: [u8; 3] = [2, 1, 0];
pub(crate) static PRED_COEF: [f32; 4] = [29440.0 / 32768.0, 26112.0 / 32768.0, 21248.0 / 32768.0, 16384.0 / 32768.0];
pub(crate) static BETA_COEF: [f32; 4] = [30147.0 / 32768.0, 22282.0 / 32768.0, 12124.0 / 32768.0, 6554.0 / 32768.0];
pub(crate) const BETA_INTRA: f32 = 4915.0 / 32768.0;
pub(crate) static LOG2_FRAC_TABLE: [u8; 24] =
    [0, 8, 13, 16, 19, 21, 23, 24, 26, 27, 28, 29, 30, 31, 32, 32, 33, 34, 34, 35, 36, 36, 37, 37];
pub(crate) static ORDERY_TABLE: [usize; 30] =
    [1, 0, 3, 0, 2, 1, 7, 0, 4, 3, 6, 1, 5, 2, 15, 0, 8, 7, 12, 3, 11, 4, 14, 1, 9, 6, 13, 2, 10, 5];
pub(crate) static EXP2_TABLE8: [i32; 8] = [16384, 17866, 19483, 21247, 23170, 25267, 27554, 30048];
pub(crate) static BIT_INTERLEAVE_TABLE: [u32; 16] = [0, 1, 1, 1, 2, 3, 3, 3, 2, 3, 3, 3, 2, 3, 3, 3];
pub(crate) static BIT_DEINTERLEAVE_TABLE: [u32; 16] =
    [0x00, 0x03, 0x0C, 0x0F, 0x30, 0x33, 0x3C, 0x3F, 0xC0, 0xC3, 0xCC, 0xCF, 0xF0, 0xF3, 0xFC, 0xFF];
pub(crate) static COMB_GAINS: [[f32; 3]; 3] = [
    [10048.0 / 32768.0, 7112.0 / 32768.0, 4248.0 / 32768.0],
    [15200.0 / 32768.0, 8784.0 / 32768.0, 0.0],
    [26208.0 / 32768.0, 3280.0 / 32768.0, 0.0],
];

/// The band edges, in MDCT bins of a 2.5 ms frame.
#[inline]
pub(crate) fn eband(i: usize) -> i32 {
    EBAND5MS[i] as i32
}

/// The pulse cache of band `band` at `lm` (`m->cache.bits + m->cache.index[(lm + 1) * nbEBands + band]`).
#[inline]
pub(crate) fn pulse_cache(lm: i32, band: usize) -> &'static [u8] {
    let ix = CACHE_INDEX50[((lm + 1) as usize) * NB_EBANDS + band];
    &CACHE_BITS50[ix.max(0) as usize..]
}

const PVQ_MAX_N: usize = 178;
const PVQ_MAX_K: usize = 260;

/// U(n, k) of the PVQ codebook sizes (RFC 6716 4.3.4.2), saturating at u32::MAX.
pub(crate) struct PvqU {
    t: Vec<u32>,
}

impl PvqU {
    fn build() -> PvqU {
        // Row k (pulses) of n (dimensions): U(n,k) = U(n-1,k) + U(n,k-1) + U(n-1,k-1).
        let w = PVQ_MAX_N + 1;
        let mut t = vec![0u32; (PVQ_MAX_K + 1) * w];
        t[0] = 1;
        for k in 1..=PVQ_MAX_K {
            for n in 1..w {
                let v = (t[k * w + n - 1] as u64) + (t[(k - 1) * w + n] as u64) + (t[(k - 1) * w + n - 1] as u64);
                t[k * w + n] = v.min(u32::MAX as u64) as u32;
            }
        }
        PvqU { t }
    }

    /// U(n, k) (symmetric in its arguments); u32::MAX past the table.
    #[inline]
    pub(crate) fn u(&self, n: usize, k: usize) -> u32 {
        let (lo, hi) = (n.min(k), n.max(k));
        if lo > PVQ_MAX_N || hi > PVQ_MAX_K {
            return u32::MAX;
        }
        self.t[hi * (PVQ_MAX_N + 1) + lo]
    }
}

pub(crate) fn pvq_u() -> &'static PvqU {
    static T: std::sync::OnceLock<PvqU> = std::sync::OnceLock::new();
    T.get_or_init(PvqU::build)
}
