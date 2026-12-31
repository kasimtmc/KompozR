//! The values' coding: a range coder (of 32-bit code values, its bytes read one at a time) over an adaptive Rice-like
//! model — the 3.99 one (a quotient coded by a fixed table, the remainder by a pivot from the running sum) and the
//! one of 3.95 to 3.98 (a quotient by an older table, the remainder in `k - 1` bits).

/// The range coder's top: values are 31 bits.
const TOP: u32 = 1 << 31;
/// Below this the range is renormalized (a byte read in).
const BOTTOM: u32 = TOP >> 8;

/// The quotient's cumulative frequencies of 3.99 and later (of 65536), and each one's frequency.
const COUNTS_3980: [u32; 22] = [
    0, 19578, 36160, 48417, 56323, 60899, 63265, 64435, 64971, 65232, 65351, 65416, 65447, 65466, 65476, 65482, 65485,
    65488, 65490, 65491, 65492, 65493,
];
const DIFF_3980: [u32; 21] =
    [19578, 16582, 12257, 7906, 4576, 2366, 1170, 536, 261, 119, 65, 31, 19, 10, 6, 3, 3, 2, 1, 1, 1];
/// The same of 3.95 to 3.98.
const COUNTS_3970: [u32; 22] = [
    0, 14824, 28224, 39348, 47855, 53994, 58171, 60926, 62682, 63786, 64463, 64878, 65126, 65276, 65365, 65419, 65450,
    65469, 65480, 65487, 65491, 65493,
];
const DIFF_3970: [u32; 21] =
    [14824, 13400, 11124, 8507, 6139, 4177, 2755, 1756, 1104, 677, 415, 248, 150, 89, 54, 31, 19, 11, 7, 4, 2];

/// The quotient that says its value follows in full.
const ESCAPE: u32 = 63;

/// One channel's model: its parameter `k` and running sum.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rice {
    k: u32,
    ksum: u32,
}

impl Rice {
    pub(crate) fn new() -> Rice {
        Rice { k: 10, ksum: (1 << 10) * 16 }
    }

    fn update(&mut self, x: u32) {
        let lim = if self.k > 0 { 1u32 << (self.k + 4) } else { 0 };
        self.ksum = self.ksum.wrapping_add(x.wrapping_add(1) / 2).wrapping_sub(self.ksum.wrapping_add(16) >> 5);
        if self.ksum < lim {
            self.k -= 1;
        } else if self.ksum >= 1u32 << (self.k + 5) && self.k < 24 {
            self.k += 1;
        }
    }
}

/// The range decoder over a frame's bytes (already in reading order).
pub(crate) struct RangeDecoder<'a> {
    data: &'a [u8],
    pos: usize,
    low: u32,
    range: u32,
    buffer: u32,
    help: u32,
    /// Bytes were wanted past the data's end (the frame is truncated or damaged).
    pub(crate) overrun: bool,
    /// A value no encoder writes was read.
    pub(crate) invalid: bool,
}

impl<'a> RangeDecoder<'a> {
    pub(crate) fn new(data: &'a [u8], pos: usize) -> RangeDecoder<'a> {
        RangeDecoder { data, pos, low: 0, range: 0, buffer: 0, help: 1, overrun: false, invalid: false }
    }

    fn byte(&mut self) -> u32 {
        match self.data.get(self.pos) {
            Some(&b) => {
                self.pos += 1;
                u32::from(b)
            }
            None => {
                self.overrun = true;
                0
            }
        }
    }

    /// Starts decoding at the next byte (whose top 7 bits are the code's first).
    pub(crate) fn start(&mut self) {
        self.buffer = self.byte();
        self.low = self.buffer >> 1;
        self.range = 1 << 7;
    }

    fn normalize(&mut self) {
        while self.range <= BOTTOM {
            self.buffer = (self.buffer << 8) | self.byte();
            self.low = (self.low << 8) | ((self.buffer >> 1) & 0xFF);
            self.range <<= 8;
        }
    }

    /// The cumulative frequency of the next symbol, of a total `total` (1 to 65536).
    fn cul_freq(&mut self, total: u32) -> u32 {
        self.normalize();
        self.help = (self.range / total).max(1);
        self.low / self.help
    }

    fn cul_shift(&mut self, shift: u32) -> u32 {
        self.normalize();
        self.help = (self.range >> shift).max(1);
        self.low / self.help
    }

    fn update(&mut self, width: u32, cumulative: u32) {
        self.low = self.low.wrapping_sub(self.help.wrapping_mul(cumulative));
        self.range = self.help.wrapping_mul(width);
        if self.range == 0 {
            // (only of damaged data: a range of nothing would never renormalize)
            self.invalid = true;
            self.range = 1;
        }
    }

    /// `n` bits (up to 16) coded directly.
    fn bits(&mut self, n: u32) -> u32 {
        let v = self.cul_shift(n);
        self.update(1, v);
        v
    }

    fn symbol(&mut self, counts: &[u32; 22], diff: &[u32; 21]) -> u32 {
        let cf = self.cul_shift(16);
        if cf > 65492 {
            if cf > 65535 {
                self.invalid = true;
                return 0;
            }
            self.update(1, cf);
            return cf + 63 - 65535;
        }
        let mut s = 0;
        while counts[s + 1] <= cf {
            s += 1;
        }
        self.update(diff[s], counts[s]);
        s as u32
    }

    /// A value of 3.99 and later.
    pub(crate) fn value_3990(&mut self, rice: &mut Rice) -> i32 {
        let pivot = (rice.ksum >> 5).max(1);
        let mut overflow = self.symbol(&COUNTS_3980, &DIFF_3980);
        if overflow == ESCAPE {
            overflow = self.bits(16) << 16;
            overflow |= self.bits(16);
        }
        let base = if pivot < 0x10000 {
            let base = self.cul_freq(pivot);
            self.update(1, base);
            base
        } else {
            let mut hi = pivot;
            let mut shift = 0;
            while hi & !0xFFFF != 0 {
                hi >>= 1;
                shift += 1;
            }
            let base_hi = self.cul_freq(hi + 1);
            self.update(1, base_hi);
            let base_lo = self.cul_freq(1 << shift);
            self.update(1, base_lo);
            (base_hi << shift).wrapping_add(base_lo)
        };
        let x = base.wrapping_add(overflow.wrapping_mul(pivot));
        rice.update(x);
        signed(x)
    }

    /// A value of 3.95 to 3.98.
    pub(crate) fn value_3900(&mut self, rice: &mut Rice) -> i32 {
        let mut overflow = self.symbol(&COUNTS_3970, &DIFF_3970);
        let k = if overflow == ESCAPE {
            overflow = 0;
            self.bits(5)
        } else {
            rice.k.saturating_sub(1)
        };
        let mut x = if k <= 16 { self.bits(k) } else { self.bits(16) | (self.bits(k - 16) << 16) };
        x = x.wrapping_add(overflow << k);
        rice.update(x);
        signed(x)
    }
}

/// An unsigned value as the signed one it codes: 0, 1, -1, 2, -2…
fn signed(x: u32) -> i32 {
    ((x >> 1) ^ (x & 1).wrapping_sub(1)).wrapping_add(1) as i32
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_tables_add_up() {
        for (c, d) in [(super::COUNTS_3980, super::DIFF_3980), (super::COUNTS_3970, super::DIFF_3970)] {
            for i in 0..21 {
                assert_eq!(c[i] + d[i], c[i + 1]);
            }
            assert_eq!(c[21], 65493);
        }
        assert_eq!([0, 1, 2, 3, 4].map(super::signed), [0, 1, -1, 2, -2]);
    }
}
