//! The bit reader: Theora packs its fields most significant bit first (the specification's chapter 5). Reads past
//! a packet's end give zero bits, as the specification allows for frame data (an encoder may drop trailing zeros);
//! the header parsers check [`BitReader::past_end`] themselves.

pub(crate) struct BitReader<'a> {
    data: &'a [u8],
    /// The next byte to load into `window`.
    pos: usize,
    /// The next bits, most significant first; `avail` of them are valid.
    window: u64,
    avail: u32,
}

impl<'a> BitReader<'a> {
    pub(crate) fn new(data: &'a [u8]) -> BitReader<'a> {
        let mut reader = BitReader { data, pos: 0, window: 0, avail: 0 };
        reader.refill();
        reader
    }

    /// Fills the window to at least 57 bits (zeros past the end).
    #[inline(always)]
    fn refill(&mut self) {
        if self.avail > 56 {
            return;
        }
        if let Some(bytes) = self.data.get(self.pos..self.pos + 8) {
            let next = u64::from_be_bytes(bytes.try_into().unwrap());
            // Whole bytes only; the part of the next byte that also lands in the window is the same data, so
            // loading it again later (an OR of the same bits) changes nothing.
            self.window |= next >> self.avail;
            let take = (64 - self.avail) / 8;
            self.pos += take as usize;
            self.avail += take * 8;
        } else {
            while self.avail <= 56 {
                let byte = self.data.get(self.pos).copied().unwrap_or(0);
                self.pos += 1;
                self.window |= (byte as u64) << (56 - self.avail);
                self.avail += 8;
            }
        }
    }

    /// The next `n` bits (at most 32) without consuming them.
    #[inline(always)]
    pub(crate) fn peek(&mut self, n: u32) -> u32 {
        debug_assert!(n <= 32);
        if self.avail < n {
            self.refill();
        }
        if n == 0 { 0 } else { (self.window >> (64 - n)) as u32 }
    }

    /// Consumes `n` bits (at most 32) already seen through [`Self::peek`].
    #[inline(always)]
    pub(crate) fn skip(&mut self, n: u32) {
        debug_assert!(n <= self.avail);
        if n > 0 {
            self.window <<= n;
            self.avail -= n;
        }
    }

    /// Reads `n` bits (at most 32) as an unsigned value.
    #[inline(always)]
    pub(crate) fn read(&mut self, n: u32) -> u32 {
        let value = self.peek(n);
        self.skip(n);
        value
    }

    #[inline(always)]
    pub(crate) fn read_bit(&mut self) -> bool {
        self.read(1) != 0
    }

    /// The bits consumed so far.
    pub(crate) fn bits_read(&self) -> usize {
        self.pos * 8 - self.avail as usize
    }

    /// Whether more bits were read than the packet has.
    pub(crate) fn past_end(&self) -> bool {
        self.bits_read() > self.data.len() * 8
    }
}

/// The number of bits needed to write `value` (the specification's `ilog`: 0 for 0).
pub(crate) fn ilog(value: u32) -> u32 {
    32 - value.leading_zeros()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_msb_first_and_zeros_past_the_end() {
        let data = [0b1010_0000, 0xff, 0x01, 0x80, 1, 2, 3, 4, 5, 6, 7, 8, 9];
        let mut r = BitReader::new(&data);
        assert_eq!(r.read(1), 1);
        assert_eq!(r.read(2), 0b01);
        assert_eq!(r.read(5), 0);
        assert_eq!(r.read(8), 0xff);
        assert_eq!(r.read(16), 0x0180);
        assert_eq!(r.read(32), 0x0102_0304);
        assert_eq!(r.read(32), 0x0506_0708);
        assert_eq!(r.read(8), 9);
        assert!(!r.past_end());
        assert_eq!(r.read(32), 0);
        assert!(r.past_end());
        assert_eq!(ilog(0), 0);
        assert_eq!(ilog(1), 1);
        assert_eq!(ilog(62), 6);
        assert_eq!(ilog(383), 9);
    }
}
