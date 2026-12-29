//! The field of Curve25519's coordinates, the integers mod p = 2^255 - 19, in radix 2^51: five limbs of 51 bits
//! (each held in a `u64`, a little more between reductions), their products in `u128`.
//!
//! Every operation runs in the same time whatever the values (no branch or index on them): the signing key's
//! multiples go through here. Only [`Fe::pow`]'s exponents steer branches, and they are the field's constants.

const MASK: u64 = (1 << 51) - 1;

/// An element of GF(2^255 - 19): five limbs, `value = Σ limb[i] · 2^(51·i)`, not necessarily reduced.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fe(pub(crate) [u64; 5]);

impl Fe {
    pub(crate) const ZERO: Fe = Fe([0; 5]);
    pub(crate) const ONE: Fe = Fe([1, 0, 0, 0, 0]);
    /// d = -121665/121666, the curve's constant (RFC 8032 §5.1).
    pub(crate) const D: Fe =
        Fe([929955233495203, 466365720129213, 1662059464998953, 2033849074728123, 1442794654840575]);
    /// 2·d, the extended coordinates' addition takes it.
    pub(crate) const D2: Fe =
        Fe([1859910466990425, 932731440258426, 1072319116312658, 1815898335770999, 633789495995903]);
    /// A square root of -1: 2^((p-1)/4).
    pub(crate) const SQRT_M1: Fe =
        Fe([1718705420411056, 234908883556509, 2233514472574048, 2117202627021982, 765476049583133]);

    /// The 255 low bits of `bytes`, little-endian (the top bit is the caller's: a point's sign).
    pub(crate) fn from_bytes(bytes: &[u8; 32]) -> Fe {
        let load = |i: usize| u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
        Fe([
            load(0) & MASK,
            (load(6) >> 3) & MASK,
            (load(12) >> 6) & MASK,
            (load(19) >> 1) & MASK,
            (load(24) >> 12) & MASK,
        ])
    }

    /// The canonical encoding: the value reduced below p, little-endian, its top bit clear.
    pub(crate) fn to_bytes(self) -> [u8; 32] {
        let mut l = self.carry().0;
        // The value is now below 2^255 + a little: q = 1 exactly when it is at least p (value + 19 ≥ 2^255).
        let mut q = (l[0] + 19) >> 51;
        q = (l[1] + q) >> 51;
        q = (l[2] + q) >> 51;
        q = (l[3] + q) >> 51;
        q = (l[4] + q) >> 51;
        l[0] += 19 * q;
        l[1] += l[0] >> 51;
        l[0] &= MASK;
        l[2] += l[1] >> 51;
        l[1] &= MASK;
        l[3] += l[2] >> 51;
        l[2] &= MASK;
        l[4] += l[3] >> 51;
        l[3] &= MASK;
        l[4] &= MASK; // the carry out of the top is the 2^255 that q's p took away
        let words = [l[0] | l[1] << 51, l[1] >> 13 | l[2] << 38, l[2] >> 26 | l[3] << 25, l[3] >> 39 | l[4] << 12];
        let mut out = [0; 32];
        for (i, w) in words.iter().enumerate() {
            out[i * 8..i * 8 + 8].copy_from_slice(&w.to_le_bytes());
        }
        out
    }

    /// Each limb back to 51 bits, the top's carry folded into the bottom (2^255 = 19).
    fn carry(self) -> Fe {
        let mut l = self.0;
        let c0 = l[0] >> 51;
        let c1 = l[1] >> 51;
        let c2 = l[2] >> 51;
        let c3 = l[3] >> 51;
        let c4 = l[4] >> 51;
        l[0] &= MASK;
        l[1] &= MASK;
        l[2] &= MASK;
        l[3] &= MASK;
        l[4] &= MASK;
        l[0] += c4 * 19;
        l[1] += c0;
        l[2] += c1;
        l[3] += c2;
        l[4] += c3;
        Fe(l)
    }

    pub(crate) fn add(self, other: Fe) -> Fe {
        let (a, b) = (self.0, other.0);
        Fe([a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3], a[4] + b[4]]).carry()
    }

    pub(crate) fn sub(self, other: Fe) -> Fe {
        // 16·p added first, so that no limb goes below zero (each of `other`'s is below 2^54).
        let (a, b) = (self.0, other.0);
        Fe([
            (a[0] + 36028797018963664) - b[0],
            (a[1] + 36028797018963952) - b[1],
            (a[2] + 36028797018963952) - b[2],
            (a[3] + 36028797018963952) - b[3],
            (a[4] + 36028797018963952) - b[4],
        ])
        .carry()
    }

    pub(crate) fn neg(self) -> Fe {
        Fe::ZERO.sub(self)
    }

    pub(crate) fn mul(self, other: Fe) -> Fe {
        let m = |x: u64, y: u64| (x as u128) * (y as u128);
        let (a, b) = (self.0, other.0);
        let (b1, b2, b3, b4) = (b[1] * 19, b[2] * 19, b[3] * 19, b[4] * 19);
        let c0 = m(a[0], b[0]) + m(a[4], b1) + m(a[3], b2) + m(a[2], b3) + m(a[1], b4);
        let mut c1 = m(a[1], b[0]) + m(a[0], b[1]) + m(a[4], b2) + m(a[3], b3) + m(a[2], b4);
        let mut c2 = m(a[2], b[0]) + m(a[1], b[1]) + m(a[0], b[2]) + m(a[4], b3) + m(a[3], b4);
        let mut c3 = m(a[3], b[0]) + m(a[2], b[1]) + m(a[1], b[2]) + m(a[0], b[3]) + m(a[4], b4);
        let mut c4 = m(a[4], b[0]) + m(a[3], b[1]) + m(a[2], b[2]) + m(a[1], b[3]) + m(a[0], b[4]);
        c1 += c0 >> 51;
        c2 += c1 >> 51;
        c3 += c2 >> 51;
        c4 += c3 >> 51;
        let mut l =
            [(c0 as u64) & MASK, (c1 as u64) & MASK, (c2 as u64) & MASK, (c3 as u64) & MASK, (c4 as u64) & MASK];
        l[0] += ((c4 >> 51) as u64) * 19;
        l[1] += l[0] >> 51;
        l[0] &= MASK;
        Fe(l)
    }

    pub(crate) fn square(self) -> Fe {
        self.mul(self)
    }

    /// `self` to the power `exponent` (little-endian bytes): square and multiply, its branches on the exponent alone.
    fn pow(self, exponent: &[u8; 32]) -> Fe {
        let mut out = Fe::ONE;
        for bit in (0..256).rev() {
            out = out.square();
            if (exponent[bit / 8] >> (bit % 8)) & 1 == 1 {
                out = out.mul(self);
            }
        }
        out
    }

    /// 1/self (0 for 0): self^(p-2).
    pub(crate) fn invert(self) -> Fe {
        let mut e = [0xff; 32];
        e[0] = 0xeb; // p - 2 = 2^255 - 21
        e[31] = 0x7f;
        self.pow(&e)
    }

    /// self^((p-5)/8) = self^(2^252 - 3), the square root's exponent.
    pub(crate) fn pow_p58(self) -> Fe {
        let mut e = [0xff; 32];
        e[0] = 0xfd;
        e[31] = 0x0f;
        self.pow(&e)
    }

    /// The canonical encoding's low bit: x's sign in a point's encoding.
    pub(crate) fn is_negative(self) -> bool {
        self.to_bytes()[0] & 1 == 1
    }

    pub(crate) fn is_zero(self) -> bool {
        self.to_bytes() == [0; 32]
    }

    pub(crate) fn equals(self, other: Fe) -> bool {
        self.to_bytes() == other.to_bytes()
    }

    /// `other` where `mask` is all ones, `self` where it is zero, in the same time either way.
    #[cfg(any(test, feature = "sign"))]
    pub(crate) fn select(self, other: Fe, mask: u64) -> Fe {
        let mut l = self.0;
        for (a, b) in l.iter_mut().zip(other.0) {
            *a ^= (*a ^ b) & mask;
        }
        Fe(l)
    }
}

/// Whether the 32 bytes are below p (a canonical field element: the top bit is ignored, as a point's sign).
pub(crate) fn is_canonical(bytes: &[u8; 32]) -> bool {
    // p = 2^255 - 19: ed ff … ff 7f. Above it are only the values whose low byte is ≥ 0xed and whose other bits
    // are all ones.
    let mut top = *bytes;
    top[31] &= 0x7f;
    !(top[0] >= 0xed && top[1..31].iter().all(|&b| b == 0xff) && top[31] == 0x7f)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fe(n: u64) -> Fe {
        Fe([n, 0, 0, 0, 0])
    }

    #[test]
    fn the_constants_are_what_they_say() {
        // d·121666 = -121665
        assert!(Fe::D.mul(fe(121666)).equals(fe(121665).neg()));
        assert!(Fe::D2.equals(Fe::D.add(Fe::D)));
        assert!(Fe::SQRT_M1.square().equals(Fe::ONE.neg()));
    }

    #[test]
    fn arithmetic() {
        let a = Fe::from_bytes(&[0x5a; 32]);
        let b = Fe::from_bytes(&[0xc3; 32]);
        assert!(a.mul(a.invert()).equals(Fe::ONE));
        assert!(a.sub(b).add(b).equals(a));
        assert!(a.add(a.neg()).is_zero());
        assert!(a.mul(b).equals(b.mul(a)));
        assert!(Fe::ZERO.invert().is_zero());
        // p itself and p + 1 are 0 and 1.
        let mut p = [0xff; 32];
        p[0] = 0xed;
        p[31] = 0x7f;
        assert!(Fe::from_bytes(&p).is_zero());
        p[0] = 0xee;
        assert!(Fe::from_bytes(&p).equals(Fe::ONE));
        // Reduced encodings round-trip; 2^255 - 20 (p - 1) is canonical, p and above are not.
        let mut b = [0xff; 32];
        b[31] = 0x7f;
        b[0] = 0xec;
        assert!(is_canonical(&b));
        assert_eq!(Fe::from_bytes(&b).to_bytes(), b);
        for low in [0xed, 0xee, 0xff] {
            b[0] = low;
            assert!(!is_canonical(&b));
        }
        assert!(is_canonical(&[0; 32]));
    }

    #[test]
    fn select_picks_by_its_mask() {
        let (a, b) = (fe(3), fe(7));
        assert!(a.select(b, 0).equals(a));
        assert!(a.select(b, u64::MAX).equals(b));
    }
}
