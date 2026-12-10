//! A big-endian bit reader that reads zeros past its data's end (the callers check the position against their
//! own limits, so damaged data never reads outside the slice).

/// Reads bits, most significant first.
pub(crate) struct BitReader<'a> {
    data: &'a [u8],
    /// The position in bits.
    pos: usize,
}

impl<'a> BitReader<'a> {
    /// A reader at the start of `data`.
    #[inline]
    pub(crate) fn new(data: &'a [u8]) -> BitReader<'a> {
        BitReader { data, pos: 0 }
    }

    /// The position in bits.
    #[inline]
    pub(crate) fn pos(&self) -> usize {
        self.pos
    }

    /// Moves to bit `pos`.
    #[inline]
    pub(crate) fn set_pos(&mut self, pos: usize) {
        self.pos = pos;
    }

    /// The data's length in bits.
    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.data.len() * 8
    }

    /// The next `n` bits (at most 32) without moving; zeros past the end.
    #[inline]
    pub(crate) fn peek(&self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let byte = self.pos >> 3;
        let word = if let Some(b) = self.data.get(byte..byte + 8) {
            u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
        } else {
            let mut b = [0u8; 8];
            for (i, v) in b.iter_mut().enumerate() {
                *v = self.data.get(byte.wrapping_add(i)).copied().unwrap_or(0);
            }
            u64::from_be_bytes(b)
        };
        ((word << (self.pos & 7)) >> (64 - n)) as u32
    }

    /// Skips `n` bits.
    #[inline]
    pub(crate) fn skip(&mut self, n: u32) {
        self.pos += n as usize;
    }

    /// Reads `n` bits (at most 32).
    #[inline]
    pub(crate) fn read(&mut self, n: u32) -> u32 {
        let v = self.peek(n);
        self.pos += n as usize;
        v
    }

    /// Reads one bit as a flag.
    #[inline]
    pub(crate) fn flag(&mut self) -> bool {
        self.read(1) != 0
    }
}
