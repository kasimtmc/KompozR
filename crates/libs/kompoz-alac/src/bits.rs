//! A big-endian bit reader over a packet: reads past its end give zeros (the caller checks [`Bits::overrun`]), so no
//! read panics.

pub(crate) struct Bits<'a> {
    data: &'a [u8],
    /// The position in bits.
    pub(crate) pos: usize,
}

impl<'a> Bits<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Bits<'a> {
        Bits { data, pos: 0 }
    }

    /// The packet's length in bits.
    pub(crate) fn total(&self) -> usize {
        self.data.len() * 8
    }

    /// Whether more was read than the packet holds.
    pub(crate) fn overrun(&self) -> bool {
        self.pos > self.total()
    }

    /// The 64 bits at the position, MSB first (zeros past the end).
    #[inline]
    pub(crate) fn peek64(&self) -> u64 {
        let byte = self.pos >> 3;
        let shift = (self.pos & 7) as u32;
        if let Some(b) = self.data.get(byte..byte + 9) {
            let hi = u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
            return if shift == 0 { hi } else { (hi << shift) | (u64::from(b[8]) >> (8 - shift)) };
        }
        let mut b = [0u8; 9];
        if let Some(rest) = self.data.get(byte..) {
            let n = rest.len().min(9);
            b[..n].copy_from_slice(&rest[..n]);
        }
        let hi = u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
        if shift == 0 { hi } else { (hi << shift) | (u64::from(b[8]) >> (8 - shift)) }
    }

    /// `n` bits (0 to 32) as an unsigned number.
    #[inline]
    pub(crate) fn read(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let v = (self.peek64() >> (64 - n)) as u32;
        self.pos = self.pos.saturating_add(n as usize);
        v
    }

    /// `n` bits (1 to 32) as a signed number.
    pub(crate) fn read_signed(&mut self, n: u32) -> i32 {
        sign_extend(self.read(n) as i32, n)
    }

    pub(crate) fn skip(&mut self, n: usize) {
        self.pos = self.pos.saturating_add(n);
    }

    pub(crate) fn align(&mut self) {
        self.pos = self.pos.saturating_add(7) & !7;
    }
}

/// `v`'s low `bits` (1 to 32) bits as a signed number.
#[inline]
pub(crate) fn sign_extend(v: i32, bits: u32) -> i32 {
    let s = 32 - bits.clamp(1, 32);
    (v << s) >> s
}
