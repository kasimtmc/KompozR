//! Ed25519: RFC 8032 §7.1's vectors, AWS-LC's malleability and non-canonical key cases (copied, `data/aws_lc.rs`,
//! ISC), and cases of our own: every small-order point and its non-canonical encodings, S = L, S = L + 1, S ≥ 2^253,
//! a flipped bit in each part, truncated and over-long inputs; with the `sign` feature, signing (the vectors'
//! signatures made again) and random messages signed and verified.

#[path = "data/aws_lc.rs"]
mod aws_lc;

use kompoz_crypto::ed25519::{Error, PublicKey, Signature, verify};

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect()
}

/// RFC 8032 §7.1's Ed25519 tests: (seed, public key, message, signature). TEST 1 is aws-lc-rs's copy; TEST 2,
/// TEST 3 and TEST SHA(abc) are written from the RFC (not in the local sources) and were checked against OpenSSL's
/// Ed25519 (Python's `cryptography`) when they were added.
const RFC_8032: [(&str, &str, &str, &str); 4] = [
    (aws_lc::TEST1_SEED, aws_lc::TEST1_PUBLIC, "", aws_lc::TEST1_SIGNATURE),
    (
        "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb",
        "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c",
        "72",
        "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da\
         085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00",
    ),
    (
        "c5aa8df43f9f837bedb7442f31dcb7b166d38535076f094b85ce3a2e0b4458f7",
        "fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025",
        "af82",
        "6291d657deec24024827e69c3abe01a30ce548a284743a445e3680d7db5ac3ac\
         18ff9b538d16f290ae67f760984dc6594a7c15e9716ed28dc027beceea1ec40a",
    ),
    (
        "833fe62409237b9d62ec77587520911e9a759cec1d19755b7da901b96dca3d42",
        "ec172b93ad5e563bf4932c70e1245034c35467ef2efd4d64ebf819683467e2bf",
        "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a\
         2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
        "dc2a4459e7369633a52b1bf277839a00201009a3efbf3ecb69bea2186c26b589\
         09351fc9ac90b3ecfdfbc7c66431e0303dca179c138ac17ad9bef1177331a704",
    ),
];

/// L, the group's order, little-endian.
const L: [u8; 32] = [
    0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde, 0x14, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10,
];

/// The eight points of small order, canonically encoded (each with its order), and the non-canonical encodings of
/// them that a 255-bit y allows (y + p for y < 19, x = 0 with the sign bit set). Found by multiplying random points
/// by L in Python, plain affine arithmetic.
const SMALL_ORDER: [(&str, u32); 8] = [
    ("0100000000000000000000000000000000000000000000000000000000000000", 1),
    ("ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f", 2),
    ("0000000000000000000000000000000000000000000000000000000000000000", 4),
    ("0000000000000000000000000000000000000000000000000000000000000080", 4),
    ("26e8958fc2b227b045c3f489f2ef98f0d5dfac05d3c63339b13802886d53fc05", 8),
    ("26e8958fc2b227b045c3f489f2ef98f0d5dfac05d3c63339b13802886d53fc85", 8),
    ("c7176a703d4dd84fba3c0b760d10670f2a2053fa2c39ccc64ec7fd7792ac037a", 8),
    ("c7176a703d4dd84fba3c0b760d10670f2a2053fa2c39ccc64ec7fd7792ac03fa", 8),
];
const SMALL_ORDER_NON_CANONICAL: [&str; 6] = [
    "0100000000000000000000000000000000000000000000000000000000000080",
    "ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
    "edffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
    "edffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
    "eeffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
    "eeffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
];

fn key(hex: &str) -> PublicKey {
    PublicKey::from_bytes(&bytes(hex)).unwrap()
}

fn signature(hex: &str) -> Signature {
    Signature::from_bytes(&bytes(hex)).unwrap()
}

/// a + b for little-endian 256-bit numbers (the tests' S + L).
fn add(a: &[u8], b: &[u8; 32]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let mut carry = 0u16;
    for i in 0..32 {
        let v = a[i] as u16 + b[i] as u16 + carry;
        out[i] = v as u8;
        carry = v >> 8;
    }
    assert_eq!(carry, 0);
    out
}

fn with_s(sig: &[u8], s: &[u8; 32]) -> Signature {
    let mut b = sig.to_vec();
    b[32..].copy_from_slice(s);
    Signature::from_bytes(&b).unwrap()
}

#[test]
fn rfc_8032s_vectors_verify() {
    for (_, public, message, sig) in RFC_8032 {
        assert_eq!(verify(&key(public), &bytes(message), &signature(sig)), Ok(()), "{public}");
        assert_eq!(key(public).to_bytes().to_vec(), bytes(public));
    }
}

#[test]
fn a_flipped_bit_anywhere_is_refused() {
    for (_, public, message, sig) in RFC_8032 {
        let (public, message, sig) = (bytes(public), bytes(message), bytes(sig));
        for bit in 0..512 {
            let mut s = sig.clone();
            s[bit / 8] ^= 1 << (bit % 8);
            let s = Signature::from_bytes(&s).unwrap();
            assert!(verify(&key_bytes(&public), &message, &s).is_err(), "signature bit {bit}");
        }
        for bit in 0..256 {
            let mut k = public.clone();
            k[bit / 8] ^= 1 << (bit % 8);
            // Either not a key at all, or a key this signature isn't of.
            if let Ok(k) = PublicKey::from_bytes(&k) {
                assert!(verify(&k, &message, &Signature::from_bytes(&sig).unwrap()).is_err(), "key bit {bit}");
            }
        }
        for bit in 0..message.len().max(1) * 8 {
            let mut m = message.clone();
            if m.is_empty() {
                m.push(0);
            }
            m[bit / 8] ^= 1 << (bit % 8);
            assert_eq!(
                verify(&key_bytes(&public), &m, &Signature::from_bytes(&sig).unwrap()),
                Err(Error::Mismatch),
                "message bit {bit}"
            );
        }
    }
}

fn key_bytes(b: &[u8]) -> PublicKey {
    PublicKey::from_bytes(b).unwrap()
}

#[test]
fn s_must_be_below_l() {
    // AWS-LC's: a signature whose S is above L.
    let k = PublicKey::from_bytes(&aws_lc::MALLEABLE_PUBLIC).unwrap();
    let s = Signature::from_bytes(&aws_lc::MALLEABLE_SIGNATURE).unwrap();
    assert_eq!(verify(&k, &aws_lc::MALLEABLE_MESSAGE, &s), Err(Error::NonCanonicalS));
    // Its boundary cases: S just below L verifies, S just above L (L added) doesn't.
    let k = PublicKey::from_bytes(&aws_lc::BOUNDARY_PUBLIC).unwrap();
    let valid = Signature::from_bytes(&aws_lc::VALID_SIGNATURE).unwrap();
    assert_eq!(verify(&k, &aws_lc::VALID_MESSAGE, &valid), Ok(()));
    let invalid = Signature::from_bytes(&aws_lc::INVALID_SIGNATURE).unwrap();
    assert_eq!(verify(&k, &aws_lc::INVALID_MESSAGE, &invalid), Err(Error::NonCanonicalS));

    // Ours: each RFC signature with S + L (the same equation holds: refused for S alone), S = L, S = L + 1, and
    // S with the bits above 2^253 set.
    for (_, public, message, sig) in RFC_8032 {
        let (k, m, sig) = (key(public), bytes(message), bytes(sig));
        assert_eq!(verify(&k, &m, &with_s(&sig, &add(&sig[32..], &L))), Err(Error::NonCanonicalS));
        assert_eq!(verify(&k, &m, &with_s(&sig, &L)), Err(Error::NonCanonicalS));
        let mut one = [0u8; 32];
        one[0] = 1;
        assert_eq!(verify(&k, &m, &with_s(&sig, &add(&L, &one))), Err(Error::NonCanonicalS));
        for top in [0x20u8, 0x40, 0x80, 0xe0] {
            let mut s: [u8; 32] = sig[32..].try_into().unwrap();
            s[31] |= top;
            assert_eq!(verify(&k, &m, &with_s(&sig, &s)), Err(Error::NonCanonicalS), "{top:#x}");
        }
    }
}

#[test]
fn non_canonical_public_keys_are_refused() {
    // AWS-LC's: the identity with the sign bit, y = 1 + p, y = p (RFC 8032 §5.1.3); its signature (R = identity,
    // S = 0) of "test" for the identity key verifies in AWS-LC, which takes the identity as a key. Here the
    // identity is refused as a key itself (small order), so none of the four verifies.
    assert_eq!(PublicKey::from_bytes(&aws_lc::IDENTITY_SIGN_BIT), Err(Error::InvalidPublicKey));
    assert_eq!(PublicKey::from_bytes(&aws_lc::Y_EQ_ONE_PLUS_P), Err(Error::InvalidPublicKey));
    assert_eq!(PublicKey::from_bytes(&aws_lc::Y_EQ_P), Err(Error::InvalidPublicKey));
    assert_eq!(PublicKey::from_bytes(&aws_lc::IDENTITY), Err(Error::WeakPublicKey));
    // The signature is well formed as bytes; its R is the identity (small order) as well.
    let identity_signature = Signature::from_bytes(&aws_lc::IDENTITY_SIGNATURE).unwrap();
    assert_eq!(verify(&key(RFC_8032[0].1), aws_lc::IDENTITY_MESSAGE, &identity_signature), Err(Error::InvalidR));

    // Ours: a point of large order (y = 3) written with y + p.
    assert_eq!(
        PublicKey::from_bytes(&bytes("f0ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f")),
        Err(Error::InvalidPublicKey)
    );
    assert!(PublicKey::from_bytes(&bytes("0300000000000000000000000000000000000000000000000000000000000000")).is_ok());
    // A y with no point (y = 2).
    assert_eq!(
        PublicKey::from_bytes(&bytes("0200000000000000000000000000000000000000000000000000000000000000")),
        Err(Error::InvalidPublicKey)
    );
}

#[test]
fn small_order_points_are_refused_as_keys_and_as_r() {
    let (_, public, message, sig) = RFC_8032[1];
    let (k, m, sig) = (key(public), bytes(message), bytes(sig));
    for (point, _order) in SMALL_ORDER {
        assert_eq!(PublicKey::from_bytes(&bytes(point)), Err(Error::WeakPublicKey), "{point}");
        let mut s = sig.clone();
        s[..32].copy_from_slice(&bytes(point));
        assert_eq!(verify(&k, &m, &Signature::from_bytes(&s).unwrap()), Err(Error::InvalidR), "R = {point}");
        // R = a small-order point and S = 0: the cofactorless equation can't hold for a key of large order, and R
        // is refused before it is tried.
        let mut s = [0u8; 64];
        s[..32].copy_from_slice(&bytes(point));
        assert_eq!(verify(&k, &m, &Signature::from_bytes(&s).unwrap()), Err(Error::InvalidR));
    }
    for point in SMALL_ORDER_NON_CANONICAL {
        assert_eq!(PublicKey::from_bytes(&bytes(point)), Err(Error::InvalidPublicKey), "{point}");
        let mut s = sig.clone();
        s[..32].copy_from_slice(&bytes(point));
        assert_eq!(verify(&k, &m, &Signature::from_bytes(&s).unwrap()), Err(Error::InvalidR), "R = {point}");
    }
}

#[test]
fn a_non_canonical_r_is_refused() {
    // R written non-canonically (y + p, for the point of large order whose y is 3): refused before the equation.
    let (_, public, message, sig) = RFC_8032[0];
    let (k, m, mut sig) = (key(public), bytes(message), bytes(sig));
    sig[..32].copy_from_slice(&bytes("f0ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f"));
    assert_eq!(verify(&k, &m, &Signature::from_bytes(&sig).unwrap()), Err(Error::InvalidR));
}

#[test]
fn lengths_are_checked() {
    for len in [0, 31, 33, 64] {
        assert_eq!(PublicKey::from_bytes(&vec![1; len]), Err(Error::Length { expected: 32, found: len }));
    }
    for len in [0, 32, 63, 65, 128] {
        assert_eq!(Signature::from_bytes(&vec![1; len]), Err(Error::Length { expected: 64, found: len }));
    }
    // Truncated and over-long messages are other messages.
    let (_, public, message, sig) = RFC_8032[2];
    let (k, m, sig) = (key(public), bytes(message), signature(sig));
    assert_eq!(verify(&k, &m[..1], &sig), Err(Error::Mismatch));
    assert_eq!(verify(&k, &[&m[..], &[0]].concat(), &sig), Err(Error::Mismatch));
}

#[test]
fn errors_say_what_was_wrong() {
    assert_eq!(Error::Length { expected: 32, found: 3 }.to_string(), "3 bytes where 32 were expected");
    assert!(Error::NonCanonicalS.to_string().contains("below the group order"));
}

#[cfg(feature = "sign")]
mod sign {
    use super::*;
    use kompoz_crypto::ed25519::SigningKey;

    #[test]
    fn signing_makes_the_vectors_signatures() {
        for (seed, public, message, sig) in RFC_8032 {
            let k = SigningKey::from_seed_slice(&bytes(seed)).unwrap();
            assert_eq!(k.public_key().to_bytes().to_vec(), bytes(public));
            assert_eq!(k.sign(&bytes(message)).to_bytes().to_vec(), bytes(sig), "{seed}");
        }
        // AWS-LC's boundary key from its seed.
        let k = SigningKey::from_seed_slice(&bytes(aws_lc::BOUNDARY_SEED)).unwrap();
        assert_eq!(k.public_key().to_bytes(), aws_lc::BOUNDARY_PUBLIC);
        assert_eq!(k.sign(&aws_lc::VALID_MESSAGE).to_bytes(), aws_lc::VALID_SIGNATURE);
    }

    #[test]
    fn random_messages_signed_and_verified() {
        // A small xorshift for the messages; the keys from the system's randomness.
        let mut state = 0x2545f4914f6cdd1du64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for round in 0..24 {
            let key = SigningKey::generate().unwrap();
            let len = (next() % 300) as usize;
            let message: Vec<u8> = (0..len).map(|_| next() as u8).collect();
            let sig = key.sign(&message);
            assert_eq!(key.public_key().verify(&message, &sig), Ok(()), "round {round}");
            // Deterministic: the same signature again; another key's verification fails.
            assert_eq!(key.sign(&message), sig);
            let other = SigningKey::generate().unwrap();
            assert_eq!(other.public_key().verify(&message, &sig), Err(Error::Mismatch));
        }
    }

    #[test]
    fn the_debug_form_hides_the_secret() {
        let k = SigningKey::from_seed(&[7; 32]);
        let text = format!("{k:?}");
        assert!(text.contains("public_key"));
        assert!(!text.contains(&"07".repeat(32)));
        assert!(!text.contains(&"7, ".repeat(8)));
        assert_eq!(k.seed(), &[7; 32]);
    }
}
