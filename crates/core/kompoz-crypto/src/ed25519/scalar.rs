//! Scalars mod L = 2^252 + 27742317777372353535851937790883648493, the base point's order, as 32 little-endian
//! bytes.
//!
//! A number is reduced bit by bit from its top (r = 2r + bit, less L when that is at least L): plain, the same
//! time for every value (the subtraction is kept or not by a mask), and quick enough for the three reductions a
//! signature takes.

/// L, little-endian.
#[cfg(test)]
pub(crate) const L_BYTES: [u8; 32] = [
    0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde, 0x14, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10,
];
const L: [u64; 4] = [0x5812631a5cf5d3ed, 0x14def9dea2f79cd6, 0, 0x1000000000000000];

fn words(bytes: &[u8]) -> Vec<u64> {
    bytes.as_chunks::<8>().0.iter().map(|&c| u64::from_le_bytes(c)).collect()
}

fn to_bytes(r: [u64; 4]) -> [u8; 32] {
    let mut out = [0; 32];
    for (i, w) in r.iter().enumerate() {
        out[i * 8..i * 8 + 8].copy_from_slice(&w.to_le_bytes());
    }
    out
}

/// Whether the 32 bytes are below L (a signature's S must be: RFC 8032 §5.1.7).
pub(crate) fn is_canonical(bytes: &[u8; 32]) -> bool {
    let s = words(bytes);
    for i in (0..4).rev() {
        if s[i] != L[i] {
            return s[i] < L[i];
        }
    }
    false
}

/// The number whose little-endian 64-bit words are `x` (most significant last), mod L.
fn reduce_words(x: &[u64]) -> [u8; 32] {
    let mut r = [0u64; 4];
    for bit in (0..x.len() * 64).rev() {
        // r = 2r + bit: below 2L < 2^254, so it fits.
        let b = (x[bit / 64] >> (bit % 64)) & 1;
        r = [r[0] << 1 | b, r[1] << 1 | r[0] >> 63, r[2] << 1 | r[1] >> 63, r[3] << 1 | r[2] >> 63];
        // r - L, kept when it didn't borrow (r ≥ L).
        let mut d = [0u64; 4];
        let mut borrow = 0u64;
        for i in 0..4 {
            let (v, b1) = r[i].overflowing_sub(L[i]);
            let (v, b2) = v.overflowing_sub(borrow);
            d[i] = v;
            borrow = (b1 | b2) as u64;
        }
        let keep = std::hint::black_box(borrow.wrapping_sub(1)); // all ones without a borrow
        for i in 0..4 {
            r[i] ^= (r[i] ^ d[i]) & keep;
        }
    }
    to_bytes(r)
}

/// A 512-bit number (a SHA-512 digest, little-endian) mod L.
pub(crate) fn reduce_wide(bytes: &[u8; 64]) -> [u8; 32] {
    reduce_words(&words(bytes))
}

/// (a·b + c) mod L, for 256-bit a, b and c: a signature's S = r + k·s.
#[cfg(feature = "sign")]
pub(crate) fn mul_add(a: &[u8; 32], b: &[u8; 32], c: &[u8; 32]) -> [u8; 32] {
    let (a, b, c) = (words(a), words(b), words(c));
    // The 512-bit product, schoolbook, then c added; a, b below 2^255 keep it below 2^512.
    let mut x = [0u64; 8];
    for i in 0..4 {
        let mut carry = 0u128;
        for j in 0..4 {
            let t = (a[i] as u128) * (b[j] as u128) + x[i + j] as u128 + carry;
            x[i + j] = t as u64;
            carry = t >> 64;
        }
        x[i + 4] = carry as u64;
    }
    let mut carry = 0u128;
    for (i, w) in x.iter_mut().enumerate() {
        let t = *w as u128 + if i < 4 { c[i] as u128 } else { 0 } + carry;
        *w = t as u64;
        carry = t >> 64;
    }
    reduce_words(&x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_and_its_neighbours() {
        assert!(!is_canonical(&L_BYTES));
        let mut below = L_BYTES;
        below[0] -= 1;
        assert!(is_canonical(&below));
        let mut above = L_BYTES;
        above[0] += 1;
        assert!(!is_canonical(&above));
        assert!(is_canonical(&[0; 32]));
        assert!(!is_canonical(&[0xff; 32]));
        // L mod L = 0, (L - 1) mod L = L - 1.
        let mut wide = [0u8; 64];
        wide[..32].copy_from_slice(&L_BYTES);
        assert_eq!(reduce_wide(&wide), [0; 32]);
        wide[..32].copy_from_slice(&below);
        assert_eq!(reduce_wide(&wide), below);
        // 2^512 - 1 mod L, as Python's `(2**512 - 1) % L` gives it.
        assert_eq!(hex(&reduce_wide(&[0xff; 64])), "000f9c44e31106a447938568a71b0ed065bef517d273ecce3d9a307c1b419903");
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[cfg(feature = "sign")]
    #[test]
    fn mul_add_is_mod_l() {
        let mut one = [0u8; 32];
        one[0] = 1;
        let mut below = L_BYTES;
        below[0] -= 1; // L - 1 = -1
        // (-1)·(-1) + 0 = 1; (-1)·1 + 1 = 0.
        assert_eq!(mul_add(&below, &below, &[0; 32]), one);
        assert_eq!(mul_add(&below, &one, &one), [0; 32]);
        // A 255-bit factor, as a clamped secret scalar is: (a·b + c) mod L as Python's `(a * b + c) % L` gives it.
        let mut a = [0xffu8; 32];
        a[31] = 0x7f;
        let b: [u8; 32] = std::array::from_fn(|i| i as u8 + 1);
        assert_eq!(
            hex(&mul_add(&a, &b, &[0xab; 32])),
            "6727ec57c5251aadfda5497b580fa3758e98319b79028b0471c9a306e7cc630b"
        );
    }
}
