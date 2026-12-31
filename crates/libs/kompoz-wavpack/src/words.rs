//! WavPack's entropy coding of the residuals ("words"): an adaptive Golomb-like code over three running medians per
//! channel, with runs of zeros coded at once when the medians are small, and — in hybrid mode — each value sent only
//! to within an error limit that follows the stream's bitrate (and, with `HYBRID_BITRATE`, the signal's level).

use crate::bits::Bits;
use crate::header::{HYBRID_BALANCE, HYBRID_BITRATE, HYBRID_FLAG, MONO_DATA};
use crate::tables::{exp2s, log2};

/// Ones counted in unary before the count is sent in a longer form.
const LIMIT_ONES: u32 = 16;
/// The slow level's averaging: 2^SLS samples.
const SLS: u32 = 8;
const SLO: u32 = 1 << (SLS - 1);

/// One channel's coding state.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Channel {
    pub(crate) median: [u32; 3],
    pub(crate) slow_level: u32,
    pub(crate) error_limit: u32,
    pub(crate) bitrate_acc: u32,
    pub(crate) bitrate_delta: u32,
}

/// The coding state of a block (both channels' and what is held between words).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Words {
    pub(crate) c: [Channel; 2],
    holding_one: u32,
    holding_zero: bool,
    zeros_acc: u32,
}

fn get_med(c: &Channel, n: usize) -> u32 {
    (c.median[n] >> 4) + 1
}

fn inc_med(c: &mut Channel, n: usize) {
    let div = [128u32, 64, 32][n];
    c.median[n] = c.median[n].wrapping_add(c.median[n].wrapping_add(div) / div * 5);
}

fn dec_med(c: &mut Channel, n: usize) {
    let div = [128u32, 64, 32][n];
    c.median[n] = c.median[n].wrapping_sub(c.median[n].wrapping_add(div - 2) / div * 2);
}

/// A count sent in the long form: the number of its bits in unary (at most 32), then those bits below the top one.
fn long_count(bits: &mut Bits<'_>) -> Option<u32> {
    let cbits = bits.ones(33);
    if cbits == 33 {
        return None;
    }
    if cbits < 2 {
        return Some(cbits);
    }
    let mut value = 0u32;
    let mut mask = 1u32;
    for _ in 1..cbits {
        if bits.bit() != 0 {
            value |= mask;
        }
        mask <<= 1;
    }
    Some(value | mask)
}

impl Words {
    /// The hybrid error limits for the next sample, from the bitrate accumulators (and the slow levels).
    fn update_error_limit(&mut self, flags: u32) {
        let c = &mut self.c;
        c[0].bitrate_acc = c[0].bitrate_acc.wrapping_add(c[0].bitrate_delta);
        let mut bitrate_0 = (c[0].bitrate_acc >> 16) as i32;
        let limit = |slow: u32, bitrate: i32| {
            let slow_log = (slow.wrapping_add(SLO) >> SLS) as i32;
            if slow_log - bitrate > -0x100 { exp2s(slow_log - bitrate + 0x100) as u32 } else { 0 }
        };
        if flags & MONO_DATA != 0 {
            c[0].error_limit =
                if flags & HYBRID_BITRATE != 0 { limit(c[0].slow_level, bitrate_0) } else { exp2s(bitrate_0) as u32 };
            return;
        }
        c[1].bitrate_acc = c[1].bitrate_acc.wrapping_add(c[1].bitrate_delta);
        let mut bitrate_1 = (c[1].bitrate_acc >> 16) as i32;
        if flags & HYBRID_BITRATE != 0 {
            if flags & HYBRID_BALANCE != 0 {
                let slow_log_0 = (c[0].slow_level.wrapping_add(SLO) >> SLS) as i32;
                let slow_log_1 = (c[1].slow_level.wrapping_add(SLO) >> SLS) as i32;
                let balance = (slow_log_1 - slow_log_0 + bitrate_1 + 1) >> 1;
                if balance > bitrate_0 {
                    bitrate_1 = bitrate_0 * 2;
                    bitrate_0 = 0;
                } else if -balance > bitrate_0 {
                    bitrate_0 *= 2;
                    bitrate_1 = 0;
                } else {
                    bitrate_1 = bitrate_0 + balance;
                    bitrate_0 -= balance;
                }
            }
            c[0].error_limit = limit(c[0].slow_level, bitrate_0);
            c[1].error_limit = limit(c[1].slow_level, bitrate_1);
        } else {
            c[0].error_limit = exp2s(bitrate_0) as u32;
            c[1].error_limit = exp2s(bitrate_1) as u32;
        }
    }

    /// The next residual of channel `chan` (0 or 1); none where the stream breaks the code's rules.
    pub(crate) fn word(&mut self, bits: &mut Bits<'_>, chan: usize, flags: u32) -> Option<i32> {
        if self.c[0].median[0] & !1 == 0 && !self.holding_zero && self.holding_one == 0 && self.c[1].median[0] & !1 == 0
        {
            let zero = |w: &mut Words| {
                let c = &mut w.c[chan];
                c.slow_level = c.slow_level.wrapping_sub(c.slow_level.wrapping_add(SLO) >> SLS);
            };
            if self.zeros_acc > 0 {
                self.zeros_acc -= 1;
                if self.zeros_acc > 0 {
                    zero(self);
                    return Some(0);
                }
            } else {
                self.zeros_acc = long_count(bits)?;
                if self.zeros_acc > 0 {
                    zero(self);
                    self.c[0].median = [0; 3];
                    self.c[1].median = [0; 3];
                    return Some(0);
                }
            }
        }

        let mut ones_count;
        if self.holding_zero {
            ones_count = 0;
            self.holding_zero = false;
        } else {
            ones_count = bits.ones(LIMIT_ONES + 1);
            if ones_count >= LIMIT_ONES {
                if ones_count == LIMIT_ONES + 1 {
                    return None;
                }
                ones_count = long_count(bits)?.wrapping_add(LIMIT_ONES);
            }
            if self.holding_one != 0 {
                self.holding_one = ones_count & 1;
                ones_count = (ones_count >> 1) + 1;
            } else {
                self.holding_one = ones_count & 1;
                ones_count >>= 1;
            }
            self.holding_zero = self.holding_one == 0;
        }

        if flags & HYBRID_FLAG != 0 && chan == 0 {
            self.update_error_limit(flags);
        }

        let c = &mut self.c[chan];
        let (mut low, mut high);
        if ones_count == 0 {
            low = 0;
            high = get_med(c, 0) - 1;
            dec_med(c, 0);
        } else {
            low = get_med(c, 0);
            inc_med(c, 0);
            if ones_count == 1 {
                high = low.wrapping_add(get_med(c, 1)).wrapping_sub(1);
                dec_med(c, 1);
            } else {
                low = low.wrapping_add(get_med(c, 1));
                inc_med(c, 1);
                if ones_count == 2 {
                    high = low.wrapping_add(get_med(c, 2)).wrapping_sub(1);
                    dec_med(c, 2);
                } else {
                    low = low.wrapping_add((ones_count - 2).wrapping_mul(get_med(c, 2)));
                    high = low.wrapping_add(get_med(c, 2)).wrapping_sub(1);
                    inc_med(c, 2);
                }
            }
        }
        low &= 0x7fff_ffff;
        high &= 0x7fff_ffff;
        if low > high {
            high = low;
        }
        let mut mid = (high + low + 1) >> 1;
        if c.error_limit == 0 {
            mid = bits.code(high - low) + low;
        } else {
            while high - low > c.error_limit {
                if bits.bit() != 0 {
                    low = mid;
                } else {
                    high = mid - 1;
                }
                mid = (high + low + 1) >> 1;
            }
        }
        let sign = bits.bit();
        if flags & HYBRID_BITRATE != 0 {
            c.slow_level = c.slow_level.wrapping_sub(c.slow_level.wrapping_add(SLO) >> SLS);
            c.slow_level = c.slow_level.wrapping_add(log2(mid) as u32);
        }
        Some(if sign != 0 { !(mid as i32) } else { mid as i32 })
    }
}
