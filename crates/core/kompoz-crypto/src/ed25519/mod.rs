//! Ed25519 (RFC 8032 §5.1, "pure" Ed25519: no context, no pre-hash), with strict verification.
//!
//! [`verify`] (and [`PublicKey::verify`]) accepts a signature only when RFC 8032 §5.1.7 does and nothing about it
//! could make another implementation decide otherwise, as libsodium's and ed25519-dalek's strict verification:
//! - the public key is a canonical encoding (its y below p; x = 0 with the sign bit set refused) of a point that
//!   isn't of small order (none of the eight points P with `[8]P = 0`, the identity among them: such a key makes
//!   signatures that verify for many messages);
//! - the signature's R is a canonical encoding of a point not of small order, and its S is below L (an S + L would be
//!   a second signature of the same message);
//! - the cofactorless equation holds: `[S]B = R + [k]A`, `k = SHA-512(R ‖ A ‖ M) mod L` (computed as the encoding of
//!   `[S]B - [k]A` compared with R's bytes).
//!
//! With the `sign` feature, `SigningKey` signs (RFC 8032 §5.1.6, deterministic: the same message, the same
//! signature) and makes keys from the system's randomness (`SigningKey::generate`). Signing runs in the same time
//! for every key and message of a length: the secret scalar's multiple of B by fixed windows and conditional selects
//! (the point module), its reductions mod L by masks (the scalar module).
//!
//! The field (radix 2^51, `u128` products) is in the field module, the points in extended coordinates in the point
//! module.

mod field;
mod point;
mod scalar;

use crate::sha512::Sha512;
use point::Point;
use std::fmt;

/// A public key's length in bytes.
pub const PUBLIC_KEY_LENGTH: usize = 32;
/// A signature's length in bytes: R (32) then S (32).
pub const SIGNATURE_LENGTH: usize = 64;
/// A secret key's seed's length in bytes (RFC 8032's 32-byte private key).
pub const SEED_LENGTH: usize = 32;

/// Why a key or a signature was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The bytes aren't a key's (32) or a signature's (64) length.
    Length { expected: usize, found: usize },
    /// The public key isn't a canonical encoding of a curve point (y ≥ p, no x for its y, or x = 0 with the sign
    /// bit set).
    InvalidPublicKey,
    /// The public key is a point of small order (one of the eight; the identity among them).
    WeakPublicKey,
    /// The signature's R isn't a canonical encoding of a point, or is one of small order.
    InvalidR,
    /// The signature's S isn't below L.
    NonCanonicalS,
    /// Well formed, and not made by this key for this message.
    Mismatch,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Length { expected, found } => write!(f, "{found} bytes where {expected} were expected"),
            Error::InvalidPublicKey => f.write_str("the public key isn't a canonical encoding of a curve point"),
            Error::WeakPublicKey => f.write_str("the public key is a point of small order"),
            Error::InvalidR => f.write_str("the signature's R isn't a canonical point of large order"),
            Error::NonCanonicalS => f.write_str("the signature's S isn't below the group order"),
            Error::Mismatch => f.write_str("the signature doesn't verify with this key for this message"),
        }
    }
}

impl std::error::Error for Error {}

fn array<const N: usize>(bytes: &[u8]) -> Result<[u8; N], Error> {
    bytes.try_into().map_err(|_| Error::Length { expected: N, found: bytes.len() })
}

/// An Ed25519 public key, checked when made: canonical, on the curve, not of small order.
#[derive(Clone, Copy)]
pub struct PublicKey {
    bytes: [u8; 32],
    point: Point,
}

impl PartialEq for PublicKey {
    fn eq(&self, other: &PublicKey) -> bool {
        self.bytes == other.bytes
    }
}

impl Eq for PublicKey {}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PublicKey(")?;
        for b in self.bytes {
            write!(f, "{b:02x}")?;
        }
        write!(f, ")")
    }
}

impl PublicKey {
    /// The key from its 32 bytes (RFC 8032 §5.1.5's encoding), strictly: a non-canonical encoding (y ≥ p, x = 0
    /// with the sign bit set), a y with no point, and a point of small order (the identity included) are refused.
    pub fn from_bytes(bytes: &[u8]) -> Result<PublicKey, Error> {
        let bytes = array::<32>(bytes)?;
        let point = Point::decode(&bytes).ok_or(Error::InvalidPublicKey)?;
        if point.has_small_order() {
            return Err(Error::WeakPublicKey);
        }
        Ok(PublicKey { bytes, point })
    }

    pub fn to_bytes(&self) -> [u8; 32] {
        self.bytes
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.bytes
    }

    /// Whether `signature` is this key's for `message` (RFC 8032 §5.1.7, strict: the module's documentation).
    pub fn verify(&self, message: &[u8], signature: &Signature) -> Result<(), Error> {
        let r = &signature.r_bytes();
        let s = &signature.s_bytes();
        if !scalar::is_canonical(s) {
            return Err(Error::NonCanonicalS);
        }
        match Point::decode(r) {
            Some(point) if !point.has_small_order() => {}
            _ => return Err(Error::InvalidR),
        }
        let k = challenge(r, &self.bytes, message);
        // [S]B - [k]A, encoded, must be R's bytes (R is canonical: equal bytes are the equal point).
        let check = Point::BASE.mul_vartime(s).add(&self.point.neg().mul_vartime(&k));
        if check.encode() == *r { Ok(()) } else { Err(Error::Mismatch) }
    }
}

/// k = SHA-512(R ‖ A ‖ M) mod L.
fn challenge(r: &[u8; 32], a: &[u8; 32], message: &[u8]) -> [u8; 32] {
    let mut h = Sha512::new();
    h.update(r);
    h.update(a);
    h.update(message);
    scalar::reduce_wide(&h.digest())
}

/// An Ed25519 signature: R's encoding, then S, as RFC 8032 writes them. Its parts are checked by verification.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Signature {
    bytes: [u8; 64],
}

impl fmt::Debug for Signature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Signature(")?;
        for b in self.bytes {
            write!(f, "{b:02x}")?;
        }
        write!(f, ")")
    }
}

impl Signature {
    /// The signature from its 64 bytes (only the length is checked here; [`PublicKey::verify`] checks the rest).
    pub fn from_bytes(bytes: &[u8]) -> Result<Signature, Error> {
        Ok(Signature { bytes: array::<64>(bytes)? })
    }

    pub fn to_bytes(&self) -> [u8; 64] {
        self.bytes
    }

    pub fn as_bytes(&self) -> &[u8; 64] {
        &self.bytes
    }

    fn r_bytes(&self) -> [u8; 32] {
        self.bytes[..32].try_into().unwrap()
    }

    fn s_bytes(&self) -> [u8; 32] {
        self.bytes[32..].try_into().unwrap()
    }
}

/// Whether `signature` is `public_key`'s for `message`: [`PublicKey::verify`].
pub fn verify(public_key: &PublicKey, message: &[u8], signature: &Signature) -> Result<(), Error> {
    public_key.verify(message, signature)
}

#[cfg(feature = "sign")]
mod sign;
#[cfg(feature = "sign")]
pub use sign::SigningKey;
