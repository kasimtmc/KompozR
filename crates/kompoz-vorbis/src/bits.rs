//! Vorbis's bit packing: values are read least significant bit first, from the first byte on.

/// A reader over one packet. Reading past the end gives `None` and leaves the reader at the end, so every later
/// read fails too (the "end of packet" condition of the specification).
pub(crate) struct BitReader<'a> {
    data: &'a [u8],
    /// The position in bits.
    pos: usize,
}

impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8]) -> BitReader<'a> {
        BitReader { data, pos: 0 }
    }

    /// The bits not read yet.
    #[inline]
    pub fn bits_left(&self) -> usize {
        self.data.len() * 8 - self.pos
    }

    /// The next 32 bits (the first in the lowest bit), zeros past the end; nothing is consumed.
    #[inline]
    pub fn peek32(&self) -> u32 {
        let byte = self.pos >> 3;
        let shift = self.pos & 7;
        let word = match self.data.get(byte..byte + 8) {
            Some(b) => u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]),
            None => {
                let mut b = [0u8; 8];
                let tail = self.data.get(byte..).unwrap_or(&[]);
                b[..tail.len()].copy_from_slice(tail);
                u64::from_le_bytes(b)
            }
        };
        (word >> shift) as u32
    }

    /// Skips `n` bits the caller knows are there.
    #[inline]
    pub fn consume(&mut self, n: u32) {
        self.pos = (self.pos + n as usize).min(self.data.len() * 8);
    }

    /// Marks the packet as read to its end.
    #[inline]
    pub fn set_end(&mut self) {
        self.pos = self.data.len() * 8;
    }

    /// Reads an `n`-bit unsigned value (`n` up to 32).
    #[inline]
    pub fn read(&mut self, n: u32) -> Option<u32> {
        if n == 0 {
            return Some(0);
        }
        if n as usize > self.bits_left() {
            self.set_end();
            return None;
        }
        let v = self.peek32() & (u32::MAX >> (32 - n));
        self.pos += n as usize;
        Some(v)
    }

    /// Reads one bit as a flag.
    #[inline]
    pub fn flag(&mut self) -> Option<bool> {
        self.read(1).map(|b| b != 0)
    }
}

/// The number of bits needed to write `x` (the specification's `ilog`): 0 for 0, 1 for 1, 2 for 2 and 3, ...
#[inline]
pub(crate) fn ilog(x: u32) -> u32 {
    32 - x.leading_zeros()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lsb_first() {
        let data = [0b1010_1100u8, 0xff, 0x01];
        let mut r = BitReader::new(&data);
        assert_eq!(r.read(2), Some(0));
        assert_eq!(r.read(3), Some(0b011));
        assert_eq!(r.read(3), Some(0b101));
        assert_eq!(r.read(9), Some(0x1ff));
        assert_eq!(r.read(7), Some(0));
        assert_eq!(r.read(1), None);
        assert_eq!(r.read(0), Some(0));
        assert_eq!(ilog(0), 0);
        assert_eq!(ilog(1), 1);
        assert_eq!(ilog(7), 3);
        assert_eq!(ilog(8), 4);
    }
}
