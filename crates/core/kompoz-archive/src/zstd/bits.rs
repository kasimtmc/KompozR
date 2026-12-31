//! zstd's two bit streams (RFC 8878 §4.1): the forward one of the FSE table descriptions (bits read from each byte's
//! lowest up), and the backward one of the entropy-coded streams (written forward, read from the last bit written
//! back to the first, a 1 bit marking where the last byte's data ends).

/// A forward bit stream: little-endian bits, read from the start.
pub(super) struct ForwardBits<'a> {
    data: &'a [u8],
    /// The next bit's place.
    at: usize,
}

impl<'a> ForwardBits<'a> {
    pub(super) fn new(data: &'a [u8]) -> ForwardBits<'a> {
        ForwardBits { data, at: 0 }
    }

    /// The next `n` bits (at most 16); `None` past the data's end.
    pub(super) fn read(&mut self, n: u32) -> Option<u32> {
        let end = self.at + n as usize;
        if end > self.data.len() * 8 {
            return None;
        }
        let mut value = 0u32;
        for i in 0..n as usize {
            let bit = self.at + i;
            value |= u32::from((self.data[bit / 8] >> (bit % 8)) & 1) << i;
        }
        self.at = end;
        Some(value)
    }

    /// One bit given back (read too many).
    pub(super) fn rewind(&mut self) {
        self.at -= 1;
    }

    /// The bytes read, the last one's unread bits with it.
    pub(super) fn bytes_read(&self) -> usize {
        self.at.div_ceil(8)
    }
}

/// A backward bit stream: read from its last bit written back to its first. Reading past its start gives zeros, and
/// [`BackwardBits::overflowed`] tells it (how the streams' ends are found).
pub(super) struct BackwardBits<'a> {
    data: &'a [u8],
    /// The bit after the next ones to read: bits `[offset - n, offset)` are the next `n`. Negative once past the
    /// start.
    offset: i64,
}

impl<'a> BackwardBits<'a> {
    /// The stream `data` is; `None` if its last byte has no marker bit (or it is empty).
    pub(super) fn new(data: &'a [u8]) -> Option<BackwardBits<'a>> {
        let last = *data.last()?;
        if last == 0 {
            return None;
        }
        let padding = i64::from(last.leading_zeros()) + 1;
        Some(BackwardBits { data, offset: data.len() as i64 * 8 - padding })
    }

    /// The next `n` bits (at most 56), the first read the highest; zeros for those before the start.
    #[inline]
    pub(super) fn read(&mut self, n: u32) -> u64 {
        if n == 0 {
            return 0;
        }
        self.offset -= i64::from(n);
        let (from, bits) = if self.offset < 0 {
            let missing = -self.offset;
            if missing >= i64::from(n) {
                return 0;
            }
            (0usize, n - missing as u32)
        } else {
            (self.offset as usize, n)
        };
        let value = self.bits_at(from, bits);
        if self.offset < 0 { value << (-self.offset) as u32 } else { value }
    }

    /// `n` bits (at most 56) from bit `from` on.
    #[inline]
    fn bits_at(&self, from: usize, n: u32) -> u64 {
        let byte = from / 8;
        let shift = from % 8;
        let mut word = [0u8; 8];
        let end = (byte + 8).min(self.data.len());
        word[..end - byte].copy_from_slice(&self.data[byte..end]);
        (u64::from_le_bytes(word) >> shift) & ((1u64 << n) - 1)
    }

    /// The bits left before the start (negative once past it).
    pub(super) fn left(&self) -> i64 {
        self.offset
    }

    /// Whether more bits were read than the stream has.
    pub(super) fn overflowed(&self) -> bool {
        self.offset < 0
    }
}

#[cfg(feature = "write")]
/// A bit stream written: bits added from the lowest up; a backward stream closed with its marker bit.
pub(super) struct BitWriter {
    out: Vec<u8>,
    acc: u64,
    count: u32,
}

#[cfg(feature = "write")]
impl BitWriter {
    pub(super) fn new() -> BitWriter {
        BitWriter { out: Vec::new(), acc: 0, count: 0 }
    }

    /// `value`'s low `n` bits (at most 32).
    #[inline]
    pub(super) fn add(&mut self, value: u64, n: u32) {
        if n == 0 {
            return;
        }
        self.acc |= (value & ((1u64 << n) - 1)) << self.count;
        self.count += n;
        while self.count >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.count -= 8;
        }
    }

    /// The backward stream: its bits, the marker bit, the last byte padded with zeros.
    pub(super) fn finish(mut self) -> Vec<u8> {
        self.add(1, 1);
        self.finish_forward()
    }

    /// (a forward stream, a table description) Its bits, the last byte padded with zeros, no marker.
    pub(super) fn finish_forward(mut self) -> Vec<u8> {
        if self.count > 0 {
            self.out.push(self.acc as u8);
        }
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backward_streams_read_what_was_written_last_first() {
        let mut w = BitWriter::new();
        w.add(0b101, 3);
        w.add(0x1234, 16);
        w.add(1, 1);
        w.add(0x3F_FFFF, 22);
        let bytes = w.finish();
        let mut r = BackwardBits::new(&bytes).unwrap();
        assert_eq!(r.read(22), 0x3F_FFFF);
        assert_eq!(r.read(1), 1);
        assert_eq!(r.read(16), 0x1234);
        assert_eq!(r.left(), 3);
        assert_eq!(r.read(3), 0b101);
        assert!(!r.overflowed());
        assert_eq!(r.read(2), 0);
        assert!(r.overflowed());
        assert!(BackwardBits::new(&[0x12, 0]).is_none());
    }

    #[test]
    fn reading_past_the_start_fills_with_zeros() {
        // (one byte: its marker at bit 4, its data bits 0..4 = 0b1011)
        let mut r = BackwardBits::new(&[0b0001_1011]).unwrap();
        assert_eq!(r.read(6), 0b1011 << 2);
        assert_eq!(r.left(), -2);
    }

    #[test]
    fn forward_bits_are_little_endian() {
        let mut r = ForwardBits::new(&[0b1010_0110, 0xFF]);
        assert_eq!(r.read(4), Some(0b0110));
        assert_eq!(r.read(6), Some(0b11_1010));
        r.rewind();
        assert_eq!(r.read(1), Some(1));
        assert_eq!(r.bytes_read(), 2);
        assert_eq!(r.read(7), None);
    }
}
