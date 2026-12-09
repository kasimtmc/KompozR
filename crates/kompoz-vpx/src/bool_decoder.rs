//! The boolean entropy decoder VP8 (RFC 6386 section 7) and VP9 (its spec's section 9.2) share: a binary
//! arithmetic decoder whose probabilities are 8-bit (the chance of a 0, out of 256).
//!
//! The value is kept in a 64-bit window, its top byte the part compared against the split; bytes are shifted in
//! below it as they are needed. Past the end of its data it reads zeros, as both reference decoders do.

/// `NORM[r]`: how far a range of `r` (1..=255) is shifted left to be 128 or more again.
const NORM: [u8; 256] = {
    let mut t = [0u8; 256];
    let mut i = 1;
    while i < 256 {
        let mut n = 0;
        while (i << n) < 128 {
            n += 1;
        }
        t[i] = n;
        i += 1;
    }
    t
};

/// Bits added to `count` when the data has run out, so no refill is tried again (zeros come in instead).
const LOTS_OF_BITS: i32 = 0x4000_0000;

pub(crate) struct BoolDecoder<'a> {
    data: &'a [u8],
    pos: usize,
    value: u64,
    /// The number of valid bits in `value` below its top byte (negative: a refill is due).
    count: i32,
    range: u32,
}

impl<'a> BoolDecoder<'a> {
    pub fn new(data: &'a [u8]) -> BoolDecoder<'a> {
        let mut d = BoolDecoder { data, pos: 0, value: 0, count: -8, range: 255 };
        d.fill();
        d
    }

    #[inline]
    fn fill(&mut self) {
        let mut shift = 64 - 8 - (self.count + 8);
        let rest = &self.data[self.pos..];
        if rest.len() >= 8 && shift >= 0 {
            // A whole word: take as many bytes as fit.
            let word = u64::from_be_bytes(rest[..8].try_into().unwrap());
            let bytes = (shift / 8 + 1) as usize;
            // The top `bytes` bytes of `word`, placed so the first lands at `shift`.
            let take = word >> (64 - 8 * bytes);
            self.value |= take << (shift + 8 - 8 * bytes as i32);
            self.pos += bytes;
            self.count += 8 * bytes as i32;
            return;
        }
        while shift >= 0 {
            if self.pos >= self.data.len() {
                self.count += LOTS_OF_BITS;
                break;
            }
            self.value |= (self.data[self.pos] as u64) << shift;
            self.pos += 1;
            self.count += 8;
            shift -= 8;
        }
    }

    /// A bool whose chance of being 0 is `prob` / 256.
    #[inline(always)]
    pub fn read(&mut self, prob: u8) -> bool {
        let split = 1 + (((self.range - 1) * prob as u32) >> 8);
        if self.count < 0 {
            self.fill();
        }
        let bigsplit = (split as u64) << 56;
        let bit;
        if self.value >= bigsplit {
            self.range -= split;
            self.value -= bigsplit;
            bit = true;
        } else {
            self.range = split;
            bit = false;
        }
        let shift = NORM[self.range as usize];
        self.range <<= shift;
        self.value <<= shift;
        self.count -= shift as i32;
        bit
    }

    /// An evenly likely bool.
    #[inline(always)]
    pub fn read_bit(&mut self) -> bool {
        self.read(128)
    }

    /// An `n`-bit unsigned number, most significant bit first.
    #[inline]
    pub fn read_literal(&mut self, n: u32) -> u32 {
        let mut v = 0;
        for _ in 0..n {
            v = (v << 1) | self.read_bit() as u32;
        }
        v
    }

    /// A value from a tree (RFC 6386 section 8.1): `tree[i]` and `tree[i + 1]` are a node's two branches, a
    /// positive one the index of the next node pair, else minus a leaf's value; node pair `i` uses `probs[i / 2]`.
    #[inline]
    pub fn read_tree(&mut self, tree: &[i8], probs: &[u8]) -> i32 {
        let mut i = 0usize;
        loop {
            let next = tree[i + self.read(probs[i >> 1]) as usize];
            if next <= 0 {
                return -(next as i32);
            }
            i = next as usize;
        }
    }

    /// Whether the data is used up (more than read; for checks of corrupt streams only).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn exhausted(&self) -> bool {
        self.count >= LOTS_OF_BITS / 2 && self.count - LOTS_OF_BITS < 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 6386 section 7.3's encoder, to check the decoder against.
    struct Encoder {
        out: Vec<u8>,
        range: u32,
        bottom: u32,
        bit_count: i32,
    }

    impl Encoder {
        fn new() -> Encoder {
            Encoder { out: Vec::new(), range: 255, bottom: 0, bit_count: 24 }
        }
        fn add_one_to_output(&mut self) {
            let mut i = self.out.len();
            while i > 0 {
                i -= 1;
                if self.out[i] == 255 {
                    self.out[i] = 0;
                } else {
                    self.out[i] += 1;
                    break;
                }
            }
        }
        fn write(&mut self, prob: u8, bit: bool) {
            let split = 1 + (((self.range - 1) * prob as u32) >> 8);
            if bit {
                self.bottom = self.bottom.wrapping_add(split);
                self.range -= split;
            } else {
                self.range = split;
            }
            while self.range < 128 {
                self.range <<= 1;
                if self.bottom & (1 << 31) != 0 {
                    self.add_one_to_output();
                }
                self.bottom <<= 1;
                self.bit_count -= 1;
                if self.bit_count == 0 {
                    self.out.push((self.bottom >> 24) as u8);
                    self.bottom &= (1 << 24) - 1;
                    self.bit_count = 8;
                }
            }
        }
        fn finish(mut self) -> Vec<u8> {
            let mut c = self.bit_count;
            let mut v = self.bottom;
            if v & (1 << (32 - c)) != 0 {
                self.add_one_to_output();
            }
            v <<= c & 7;
            c >>= 3;
            while c > 0 {
                v <<= 8;
                c -= 1;
            }
            c = 4;
            while c > 0 {
                self.out.push((v >> 24) as u8);
                v <<= 8;
                c -= 1;
            }
            self.out
        }
    }

    #[test]
    fn round_trip() {
        let mut seed = 12345u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            seed >> 16
        };
        let items: Vec<(u8, bool)> = (0..20000).map(|_| ((rnd() % 255 + 1) as u8, rnd() % 3 == 0)).collect();
        let mut e = Encoder::new();
        for &(p, b) in &items {
            e.write(p, b);
        }
        let data = e.finish();
        let mut d = BoolDecoder::new(&data);
        for (i, &(p, b)) in items.iter().enumerate() {
            assert_eq!(d.read(p), b, "bool {i}");
        }
    }

    #[test]
    fn norm_table() {
        assert_eq!(NORM[1], 7);
        assert_eq!(NORM[127], 1);
        assert_eq!(NORM[128], 0);
        assert_eq!(NORM[255], 0);
    }
}
