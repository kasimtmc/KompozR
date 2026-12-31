//! WavPack's bitstreams: bits taken from each byte's least significant first, bytes in order. Reading past the end
//! gives zeros and marks the stream overrun (a damaged block: its decode is an error).

pub(crate) struct Bits<'a> {
    data: &'a [u8],
    /// The next byte to load.
    at: usize,
    /// Loaded bits, the next one lowest.
    sr: u64,
    /// How many of `sr`'s bits are loaded.
    bc: u32,
    pub(crate) overrun: bool,
}

impl<'a> Bits<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Bits<'a> {
        Bits { data, at: 0, sr: 0, bc: 0, overrun: false }
    }

    /// At least `n` (up to 56) bits loaded, zeros past the end.
    #[inline]
    fn fill(&mut self, n: u32) {
        while self.bc < n {
            let byte = match self.data.get(self.at) {
                Some(&b) => b,
                None => {
                    self.overrun = true;
                    0
                }
            };
            self.at += 1;
            self.sr |= u64::from(byte) << self.bc;
            self.bc += 8;
        }
    }

    #[inline]
    pub(crate) fn bit(&mut self) -> u32 {
        if self.bc == 0 {
            self.fill(1);
        }
        let b = (self.sr & 1) as u32;
        self.sr >>= 1;
        self.bc -= 1;
        b
    }

    /// `n` (0 to 32) bits, the first read lowest.
    #[inline]
    pub(crate) fn bits(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        self.fill(n);
        let v = (self.sr & ((1u64 << n) - 1)) as u32;
        self.sr >>= n;
        self.bc -= n;
        v
    }

    /// How many ones come before the next zero (the zero read too), at most `max` of them (none read after them).
    #[inline]
    pub(crate) fn ones(&mut self, max: u32) -> u32 {
        let mut n = 0;
        while n < max {
            if self.bc == 0 {
                self.fill(8);
            }
            // (the run of ones within what is loaded, at most what is left to count)
            let run = (!self.sr).trailing_zeros().min(self.bc).min(max - n);
            n += run;
            self.sr >>= run;
            self.bc -= run;
            if n == max {
                break;
            }
            if self.bc > 0 {
                // (a zero: read)
                self.sr >>= 1;
                self.bc -= 1;
                return n;
            }
        }
        n
    }

    /// A value of 0 to `max` in as few bits as WavPack codes it: one bit fewer than `max` takes for the values that
    /// need fewer.
    #[inline]
    pub(crate) fn code(&mut self, max: u32) -> u32 {
        if max < 2 {
            return if max == 1 { self.bit() } else { 0 };
        }
        let bits = 32 - max.leading_zeros();
        let extras = ((1u64 << bits) - u64::from(max) - 1) as u32;
        let code = self.bits(bits - 1);
        if code >= extras { (code << 1).wrapping_sub(extras).wrapping_add(self.bit()) } else { code }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_come_lowest_first() {
        let mut b = Bits::new(&[0b1011_0111, 0xff, 0x00]);
        assert_eq!(b.ones(32), 3);
        assert_eq!(b.bits(4), 0b1011);
        assert_eq!(b.ones(4), 4);
        assert_eq!(b.ones(32), 4);
        assert_eq!(b.bits(7), 0);
        assert!(!b.overrun);
        assert_eq!(b.bits(9), 0);
        assert!(b.overrun);
        // (max 5: 3 bits, values 0..2 in 2 bits)
        let mut b = Bits::new(&[0b0000_0010, 0b0000_0111]);
        assert_eq!(b.code(5), 2);
        let mut b = Bits::new(&[0b0000_0111]);
        assert_eq!(b.code(5), 5);
    }
}
