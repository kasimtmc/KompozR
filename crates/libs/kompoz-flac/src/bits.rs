//! An MSB-first bit reader over one frame's bytes, with the Rice decoding of FLAC's residuals.

use crate::Error;

/// Reads bits MSB first. `cache` holds the next `bits` unread bits at its top; the bits below them are either zero
/// or the bits of the bytes that follow (an 8-byte load puts more into the cache than it counts), so a later load
/// ORs the same bits over them.
pub(crate) struct BitReader<'a> {
    data: &'a [u8],
    /// The next byte to load into the cache.
    pos: usize,
    cache: u64,
    bits: u32,
}

impl<'a> BitReader<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        BitReader { data, pos: 0, cache: 0, bits: 0 }
    }

    /// Loads bytes until the cache holds at least 57 bits (or the data ends).
    #[inline]
    fn refill(&mut self) {
        if let Some(next) = self.data.get(self.pos..self.pos + 8) {
            let mut word = [0; 8];
            word.copy_from_slice(next);
            self.cache |= u64::from_be_bytes(word) >> self.bits;
            let n = (63 - self.bits) / 8;
            self.pos += n as usize;
            self.bits += n * 8;
        } else {
            while self.bits <= 56 {
                let Some(&b) = self.data.get(self.pos) else { break };
                self.cache |= (b as u64) << (56 - self.bits);
                self.bits += 8;
                self.pos += 1;
            }
        }
    }

    /// The next `n` (at most 32) bits as an unsigned number.
    #[inline]
    pub(crate) fn read(&mut self, n: u32) -> Result<u32, Error> {
        debug_assert!(n <= 32);
        if self.bits < n {
            self.refill();
            if self.bits < n {
                return Err(Error::Truncated);
            }
        }
        // Two shifts: `n` may be 0.
        let v = (self.cache >> 1) >> (63 - n);
        self.cache <<= n;
        self.bits -= n;
        Ok(v as u32)
    }

    /// The next `n` (at most 64) bits as an unsigned number.
    pub(crate) fn read_u64(&mut self, n: u32) -> Result<u64, Error> {
        if n <= 32 {
            return self.read(n).map(u64::from);
        }
        let hi = self.read(n - 32)? as u64;
        let lo = self.read(32)? as u64;
        Ok(hi << 32 | lo)
    }

    /// The next `n` (1 to 64) bits as a two's complement signed number.
    #[inline]
    pub(crate) fn read_signed(&mut self, n: u32) -> Result<i64, Error> {
        if n == 0 {
            return Ok(0);
        }
        let v = self.read_u64(n)?;
        let s = 64 - n;
        Ok(((v << s) as i64) >> s)
    }

    /// The number of 0 bits before the next 1 bit (which is consumed too).
    #[inline]
    pub(crate) fn read_unary(&mut self) -> Result<u64, Error> {
        let mut q = 0u64;
        loop {
            if self.bits == 0 {
                self.refill();
                if self.bits == 0 {
                    return Err(Error::Truncated);
                }
            }
            let lz = self.cache.leading_zeros();
            if lz < self.bits {
                // lz < 64: two shifts drop the zeros and the 1.
                self.cache = (self.cache << lz) << 1;
                self.bits -= lz + 1;
                return Ok(q + lz as u64);
            }
            q += self.bits as u64;
            self.cache = 0;
            self.bits = 0;
        }
    }

    /// `out.len()` Rice-coded residuals with parameter `k` (at most 30), zigzag-decoded.
    #[inline]
    pub(crate) fn read_rice(&mut self, k: u32, out: &mut [i64]) -> Result<(), Error> {
        // A residual is at most 32 bits: the quotient's limit.
        let max_q = u32::MAX as u64 >> k;
        for o in out {
            if self.bits < 32 {
                self.refill();
            }
            let lz = self.cache.leading_zeros();
            let v = if lz + 1 + k <= self.bits {
                // The whole code is in the cache (nearly always).
                let rest = (self.cache << lz) << 1;
                let r = (rest >> 1) >> (63 - k);
                self.cache = rest << k;
                self.bits -= lz + 1 + k;
                if lz as u64 > max_q {
                    return Err(Error::Invalid("residual out of range"));
                }
                (lz as u64) << k | r
            } else {
                let q = self.read_unary()?;
                let r = self.read(k)? as u64;
                if q > max_q {
                    return Err(Error::Invalid("residual out of range"));
                }
                q << k | r
            };
            *o = (v >> 1) as i64 ^ -((v & 1) as i64);
        }
        Ok(())
    }

    /// Skips to the next byte boundary.
    pub(crate) fn align(&mut self) {
        let drop = self.bits % 8;
        self.cache <<= drop;
        self.bits -= drop;
    }

    /// The number of whole bytes read so far (after [`align`](Self::align)).
    pub(crate) fn byte_pos(&self) -> usize {
        self.pos - (self.bits / 8) as usize
    }
}
