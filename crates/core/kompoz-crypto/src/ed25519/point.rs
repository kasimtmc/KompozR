//! The points of edwards25519 (-x² + y² = 1 + d·x²·y²) in extended coordinates (X : Y : Z : T), x = X/Z, y = Y/Z,
//! x·y = T/Z, with RFC 8032 §5.1.4's formulas: its addition is complete (it adds any two points, a point to itself
//! and the identity included), so the constant-time multiplication needs no special case.

use super::field::{Fe, is_canonical};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Point {
    x: Fe,
    y: Fe,
    z: Fe,
    t: Fe,
}

impl Point {
    pub(crate) const IDENTITY: Point = Point { x: Fe::ZERO, y: Fe::ONE, z: Fe::ONE, t: Fe::ZERO };

    /// The base point B (RFC 8032 §5.1: y = 4/5, x positive).
    pub(crate) const BASE: Point = Point {
        x: Fe([1738742601995546, 1146398526822698, 2070867633025821, 562264141797630, 587772402128613]),
        y: Fe([1801439850948184, 1351079888211148, 450359962737049, 900719925474099, 1801439850948198]),
        z: Fe::ONE,
        t: Fe([1841354044333475, 16398895984059, 755974180946558, 900171276175154, 1821297809914039]),
    };

    /// RFC 8032 §5.1.3's decoding, strict: `None` for a y that isn't below p (a non-canonical encoding), for a y
    /// with no x on the curve, and for x = 0 with the sign bit set (the other non-canonical encodings).
    pub(crate) fn decode(bytes: &[u8; 32]) -> Option<Point> {
        if !is_canonical(bytes) {
            return None;
        }
        let sign = bytes[31] >> 7 == 1;
        let y = Fe::from_bytes(bytes);
        let yy = y.square();
        let u = yy.sub(Fe::ONE);
        let v = yy.mul(Fe::D).add(Fe::ONE);
        // x = u·v³·(u·v⁷)^((p-5)/8), a square root of u/v when there is one.
        let v3 = v.square().mul(v);
        let v7 = v3.square().mul(v);
        let mut x = u.mul(v3).mul(u.mul(v7).pow_p58());
        let vxx = v.mul(x.square());
        if vxx.equals(u.neg()) {
            x = x.mul(Fe::SQRT_M1);
        } else if !vxx.equals(u) {
            return None;
        }
        if x.is_zero() && sign {
            return None;
        }
        if x.is_negative() != sign {
            x = x.neg();
        }
        Some(Point { x, y, z: Fe::ONE, t: x.mul(y) })
    }

    /// RFC 8032 §5.1.2's encoding: y, with x's sign in the top bit.
    pub(crate) fn encode(&self) -> [u8; 32] {
        let zinv = self.z.invert();
        let x = self.x.mul(zinv);
        let y = self.y.mul(zinv);
        let mut out = y.to_bytes();
        out[31] |= (x.is_negative() as u8) << 7;
        out
    }

    pub(crate) fn add(&self, q: &Point) -> Point {
        let a = self.y.sub(self.x).mul(q.y.sub(q.x));
        let b = self.y.add(self.x).mul(q.y.add(q.x));
        let c = self.t.mul(Fe::D2).mul(q.t);
        let d = self.z.add(self.z).mul(q.z);
        let (e, f, g, h) = (b.sub(a), d.sub(c), d.add(c), b.add(a));
        Point { x: e.mul(f), y: g.mul(h), z: f.mul(g), t: e.mul(h) }
    }

    pub(crate) fn double(&self) -> Point {
        let a = self.x.square();
        let b = self.y.square();
        let c = self.z.square();
        let c = c.add(c);
        let h = a.add(b);
        let e = h.sub(self.x.add(self.y).square());
        let g = a.sub(b);
        let f = c.add(g);
        Point { x: e.mul(f), y: g.mul(h), z: f.mul(g), t: e.mul(h) }
    }

    pub(crate) fn neg(&self) -> Point {
        Point { x: self.x.neg(), y: self.y, z: self.z, t: self.t.neg() }
    }

    pub(crate) fn is_identity(&self) -> bool {
        self.x.is_zero() && self.y.equals(self.z)
    }

    /// Whether `[8]P` is the identity: P is one of the eight points of small order (the identity among them).
    pub(crate) fn has_small_order(&self) -> bool {
        self.double().double().double().is_identity()
    }

    /// `[scalar]P` for public values (a signature's check): plain double and add, its time telling the scalar.
    pub(crate) fn mul_vartime(&self, scalar: &[u8; 32]) -> Point {
        let mut out = Point::IDENTITY;
        for bit in (0..256).rev() {
            out = out.double();
            if (scalar[bit / 8] >> (bit % 8)) & 1 == 1 {
                out = out.add(self);
            }
        }
        out
    }

    /// `[scalar]P` for a secret scalar, in the same time for every scalar: 4-bit fixed windows over all 256 bits,
    /// each window's multiple taken from a table of the 16 by conditional selects over every entry (no branch and
    /// no memory index on the scalar).
    #[cfg(feature = "sign")]
    pub(crate) fn mul_consttime(&self, scalar: &[u8; 32]) -> Point {
        let mut table = [Point::IDENTITY; 16];
        for i in 1..16 {
            table[i] = table[i - 1].add(self);
        }
        let mut out = Point::IDENTITY;
        for nibble in (0..64).rev() {
            out = out.double().double().double().double();
            let digit = ((scalar[nibble / 2] >> ((nibble % 2) * 4)) & 0x0f) as u64;
            let mut pick = Point::IDENTITY;
            for (j, entry) in table.iter().enumerate() {
                // All ones when j == digit, else zero, from arithmetic alone.
                let equal = ((j as u64 ^ digit).wrapping_sub(1)) >> 63;
                let mask = std::hint::black_box(0u64.wrapping_sub(equal));
                pick = pick.select(entry, mask);
            }
            out = out.add(&pick);
        }
        out
    }

    #[cfg(feature = "sign")]
    fn select(&self, other: &Point, mask: u64) -> Point {
        Point {
            x: self.x.select(other.x, mask),
            y: self.y.select(other.y, mask),
            z: self.z.select(other.z, mask),
            t: self.t.select(other.t, mask),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE_ENCODED: [u8; 32] = {
        let mut b = [0x66; 32];
        b[0] = 0x58;
        b
    };

    #[test]
    fn the_base_point_decodes_to_the_constant() {
        let b = Point::decode(&BASE_ENCODED).unwrap();
        assert_eq!(b.encode(), BASE_ENCODED);
        assert_eq!(Point::BASE.encode(), BASE_ENCODED);
        // On the curve: -x² + y² = 1 + d·x²·y², and T = x·y.
        let (x, y) = (Point::BASE.x, Point::BASE.y);
        let (xx, yy) = (x.square(), y.square());
        assert!(yy.sub(xx).equals(Fe::ONE.add(Fe::D.mul(xx).mul(yy))));
        assert!(Point::BASE.t.equals(x.mul(y)));
    }

    #[test]
    fn group_laws() {
        let b = Point::BASE;
        let two = b.double();
        assert_eq!(two.encode(), b.add(&b).encode());
        assert_eq!(b.add(&Point::IDENTITY).encode(), b.encode());
        assert!(b.add(&b.neg()).is_identity());
        let three = two.add(&b);
        let mut s = [0u8; 32];
        s[0] = 3;
        assert_eq!(b.mul_vartime(&s).encode(), three.encode());
        // [L]B is the identity: B has the prime order L.
        assert!(b.mul_vartime(&super::super::scalar::L_BYTES).is_identity());
        assert!(!b.has_small_order());
        assert!(Point::IDENTITY.has_small_order());
    }

    #[cfg(feature = "sign")]
    #[test]
    fn the_constant_time_multiple_is_the_plain_one() {
        let mut s = [0u8; 32];
        for (i, byte) in s.iter_mut().enumerate() {
            *byte = (i as u8).wrapping_mul(37).wrapping_add(11);
        }
        for scalar in [[0u8; 32], [0xff; 32], s, super::super::scalar::L_BYTES] {
            assert_eq!(Point::BASE.mul_consttime(&scalar).encode(), Point::BASE.mul_vartime(&scalar).encode());
        }
    }
}
