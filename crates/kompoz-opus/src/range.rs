//! The range decoder of RFC 6716 section 4.1: symbols from the front of a frame's data, raw bits from its end.

/// Bits of resolution of [`RangeDecoder::tell_frac`] (1/8 bit).
pub(crate) const BITRES: u32 = 3;

const SYM_BITS: u32 = 8;
const CODE_BITS: u32 = 32;
const SYM_MAX: u32 = (1 << SYM_BITS) - 1;
const CODE_TOP: u32 = 1 << (CODE_BITS - 1);
const CODE_BOT: u32 = CODE_TOP >> SYM_BITS;
const CODE_EXTRA: u32 = (CODE_BITS - 2) % SYM_BITS + 1;
const UINT_BITS: u32 = 8;
const WINDOW_SIZE: u32 = 32;

/// Number of bits needed to write `x` (0 for 0).
#[inline]
pub(crate) fn ilog(x: u32) -> i32 {
    32 - x.leading_zeros() as i32
}

/// A range decoder over one frame's bytes.
pub(crate) struct RangeDecoder<'a> {
    buf: &'a [u8],
    /// Bytes of `buf` the decoder may read (raw bits come from this end).
    pub(crate) storage: u32,
    end_offs: u32,
    end_window: u32,
    nend_bits: i32,
    pub(crate) nbits_total: i32,
    offs: u32,
    pub(crate) rng: u32,
    val: u32,
    ext: u32,
    rem: i32,
    /// Set when the data asked for an impossible value (the decoder carries on, as libopus does).
    pub(crate) error: bool,
}

impl<'a> RangeDecoder<'a> {
    pub(crate) fn new(buf: &'a [u8]) -> RangeDecoder<'a> {
        let storage = buf.len().min(u32::MAX as usize) as u32;
        let mut d = RangeDecoder {
            buf,
            storage,
            end_offs: 0,
            end_window: 0,
            nend_bits: 0,
            nbits_total: (CODE_BITS + 1 - ((CODE_BITS - CODE_EXTRA) / SYM_BITS) * SYM_BITS) as i32,
            offs: 0,
            rng: 1 << CODE_EXTRA,
            val: 0,
            ext: 0,
            rem: 0,
            error: false,
        };
        d.rem = d.read_byte();
        d.val = d.rng - 1 - (d.rem as u32 >> (SYM_BITS - CODE_EXTRA));
        d.normalize();
        d
    }

    #[inline]
    fn read_byte(&mut self) -> i32 {
        if self.offs < self.storage {
            let b = self.buf[self.offs as usize];
            self.offs += 1;
            b as i32
        } else {
            0
        }
    }

    #[inline]
    fn read_byte_from_end(&mut self) -> u32 {
        if self.end_offs < self.storage {
            self.end_offs += 1;
            self.buf[(self.storage - self.end_offs) as usize] as u32
        } else {
            0
        }
    }

    #[inline]
    fn normalize(&mut self) {
        while self.rng <= CODE_BOT {
            self.nbits_total += SYM_BITS as i32;
            self.rng <<= SYM_BITS;
            let sym = self.rem;
            self.rem = self.read_byte();
            let sym = ((sym << SYM_BITS) | self.rem) >> (SYM_BITS - CODE_EXTRA);
            self.val = ((self.val << SYM_BITS).wrapping_add(SYM_MAX & !(sym as u32))) & (CODE_TOP - 1);
        }
    }

    /// The cumulative frequency of the next symbol out of `ft` (to pass to [`update`](Self::update)).
    #[inline]
    pub(crate) fn decode(&mut self, ft: u32) -> u32 {
        self.ext = self.rng / ft;
        let s = self.val / self.ext;
        ft - (s + 1).min(ft)
    }

    /// [`decode`](Self::decode) with `ft = 1 << bits`.
    #[inline]
    pub(crate) fn decode_bin(&mut self, bits: u32) -> u32 {
        self.ext = self.rng >> bits;
        let s = self.val / self.ext;
        (1u32 << bits) - (s + 1).min(1u32 << bits)
    }

    /// Consumes the symbol whose frequencies are `fl..fh` out of `ft`.
    #[inline]
    pub(crate) fn update(&mut self, fl: u32, fh: u32, ft: u32) {
        let s = self.ext.wrapping_mul(ft - fh);
        self.val = self.val.wrapping_sub(s);
        self.rng = if fl > 0 { self.ext.wrapping_mul(fh - fl) } else { self.rng.wrapping_sub(s) };
        self.normalize();
    }

    /// One bit whose probability of being 1 is `1 / (1 << logp)`.
    #[inline]
    pub(crate) fn bit_logp(&mut self, logp: u32) -> bool {
        let r = self.rng;
        let d = self.val;
        let s = r >> logp;
        let ret = d < s;
        if !ret {
            self.val = d - s;
        }
        self.rng = if ret { s } else { r - s };
        self.normalize();
        ret
    }

    /// A symbol from an "inverse" cumulative table (RFC 6716 4.1.3.3) of `1 << ftb` total.
    #[inline]
    pub(crate) fn icdf(&mut self, icdf: &[u8], ftb: u32) -> usize {
        let mut s = self.rng;
        let d = self.val;
        let r = s >> ftb;
        let mut ret = 0usize;
        let mut t;
        loop {
            t = s;
            // A table always ends with 0, so the loop stops there at the latest.
            s = r.wrapping_mul(*icdf.get(ret).unwrap_or(&0) as u32);
            if d >= s || ret + 1 >= icdf.len() {
                break;
            }
            ret += 1;
        }
        self.val = d.wrapping_sub(s);
        self.rng = t.wrapping_sub(s);
        self.normalize();
        ret
    }

    /// A uniform integer below `ft` (ft > 1).
    pub(crate) fn uint(&mut self, ft: u32) -> u32 {
        debug_assert!(ft > 1);
        let ft1 = ft - 1;
        let mut ftb = ilog(ft1);
        if ftb > UINT_BITS as i32 {
            ftb -= UINT_BITS as i32;
            let ftt = (ft1 >> ftb) + 1;
            let s = self.decode(ftt);
            self.update(s, s + 1, ftt);
            let t = (s << ftb) | self.bits(ftb as u32);
            if t <= ft1 {
                return t;
            }
            self.error = true;
            ft1
        } else {
            let s = self.decode(ft);
            self.update(s, s + 1, ft);
            s
        }
    }

    /// `bits` raw bits (at most 25) from the end of the data.
    pub(crate) fn bits(&mut self, bits: u32) -> u32 {
        let mut window = self.end_window;
        let mut available = self.nend_bits;
        if (available as u32) < bits {
            loop {
                window |= self.read_byte_from_end() << available;
                available += SYM_BITS as i32;
                if available > (WINDOW_SIZE - SYM_BITS) as i32 {
                    break;
                }
            }
        }
        let ret = window & ((1u32 << bits) - 1);
        window = if bits >= 32 { 0 } else { window >> bits };
        available -= bits as i32;
        self.end_window = window;
        self.nend_bits = available;
        self.nbits_total += bits as i32;
        ret
    }

    /// Bits used so far, rounded up.
    #[inline]
    pub(crate) fn tell(&self) -> i32 {
        self.nbits_total - ilog(self.rng)
    }

    /// Bits used so far in 1/8 bits, rounded up.
    pub(crate) fn tell_frac(&self) -> u32 {
        let nbits = (self.nbits_total as u32) << BITRES;
        let mut l = ilog(self.rng) as u32;
        let mut r = self.rng >> (l - 16);
        for _ in 0..BITRES {
            r = (r * r) >> 15;
            let b = r >> 16;
            l = (l << 1) | b;
            r >>= b;
        }
        nbits.wrapping_sub(l)
    }

    /// Shrinks the data the decoder sees by `bytes` at its end (the redundant CELT frame of RFC 6716 4.5.1).
    pub(crate) fn shrink(&mut self, bytes: u32) {
        self.storage = self.storage.saturating_sub(bytes);
    }

    /// Accounts all of the remaining bits as read (CELT's silence flag).
    pub(crate) fn skip_to_end(&mut self, len: u32) {
        let tell = self.tell();
        self.nbits_total += (len * 8) as i32 - tell;
    }
}
