//! ALAC's adaptive Golomb-Rice coder: each residual's parameter from a running mean of the residuals before it,
//! values past the ninth unary bit escaped to their full width, and runs of zeros where the mean falls low.

use crate::Error;
use crate::bits::Bits;

/// The mean's fixed point (9 fractional bits).
const QB_SHIFT: u32 = 9;
const QB: u32 = 1 << QB_SHIFT;
/// The unary prefix past which a value is escaped.
const MAX_PREFIX: u32 = 9;
/// A run's escaped length's width.
const RUN_BITS: u32 = 16;
/// The mean's ceiling after a large value.
const MEAN_CLAMP: u32 = 0xFFFF;

/// One Golomb code of divisor `m` = 2^k - 1 (k 0 to 31): a unary prefix (at most [`MAX_PREFIX`] ones, the zero after
/// fewer ending it), then k bits, or k - 1 where those hold 0 or 1 (the remainder 0); an escaped value is
/// `escape_bits` bits as they are.
#[inline]
fn golomb(bits: &mut Bits, m: u32, k: u32, escape_bits: u32) -> u32 {
    let ones = (!bits.peek64()).leading_zeros();
    if ones >= MAX_PREFIX {
        bits.skip(MAX_PREFIX as usize);
        return bits.read(escape_bits);
    }
    bits.skip(ones as usize + 1);
    let q = ones.wrapping_mul(m);
    if k == 0 {
        return q;
    }
    let v = (bits.peek64() >> (64 - k)) as u32;
    if v >= 2 {
        bits.skip(k as usize);
        q.wrapping_add(v - 1)
    } else {
        bits.skip(k as usize - 1);
        q
    }
}

/// The coder's tuning for one channel of a frame.
pub(crate) struct Params {
    /// The history multiplier (the cookie's `pb` times the element's factor, over 4).
    pub pb: u32,
    /// The initial history (the cookie's `mb`).
    pub mb: u32,
    /// The parameter limit (the cookie's `kb`).
    pub kb: u32,
}

/// `out.len()` residuals of `width` bits (an escaped one's width) decoded into `out`.
pub(crate) fn decode(bits: &mut Bits, p: &Params, width: u32, out: &mut [i32]) -> Result<(), Error> {
    let n = out.len();
    let wb = if p.kb >= 32 { u32::MAX } else { (1u32 << p.kb) - 1 };
    let mut mb = p.mb;
    let mut zmode = 0u32;
    let mut c = 0;
    while c < n {
        let m = mb >> QB_SHIFT;
        let k = (31 - m.wrapping_add(3).leading_zeros()).min(p.kb);
        let value = golomb(bits, (1u32 << k) - 1, k, width);
        let coded = value.wrapping_add(zmode);
        // (the low bit is the sign)
        out[c] = ((coded >> 1) ^ (coded & 1).wrapping_neg()) as i32;
        c += 1;
        mb = p.pb.wrapping_mul(coded).wrapping_add(mb).wrapping_sub(p.pb.wrapping_mul(mb) >> QB_SHIFT);
        if value > MEAN_CLAMP {
            mb = MEAN_CLAMP;
        }
        zmode = 0;
        if (mb << 2) < QB && c < n {
            // (a run of zeros: its length's parameter from how low the mean is)
            zmode = 1;
            let k = (i64::from(mb.leading_zeros()) - 24 + (i64::from(mb) + 16) / 64).clamp(0, 31) as u32;
            let mz = ((1u32 << k) - 1) & wb;
            let run = golomb(bits, mz, k, RUN_BITS) as usize;
            if run > n - c {
                return Err(Error::Invalid("a run of zeros past the frame"));
            }
            out[c..c + run].fill(0);
            c += run;
            if run >= 65535 {
                zmode = 0;
            }
            mb = 0;
        }
        if bits.overrun() {
            return Err(Error::Truncated);
        }
    }
    Ok(())
}
