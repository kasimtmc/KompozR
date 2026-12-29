//! Signing (the `sign` feature): RFC 8032 §5.1.5's key from a seed, §5.1.6's deterministic signature.

use super::point::Point;
use super::{Error, PublicKey, SEED_LENGTH, Signature, array, challenge, scalar};
use crate::sha512::Sha512;
use std::fmt;

/// An Ed25519 secret key: its seed, and what RFC 8032 derives from it (the clamped scalar s, the prefix, the public
/// key `A = [s]B`). Its secrets are overwritten with zeros when it is dropped.
#[derive(Clone)]
pub struct SigningKey {
    seed: [u8; 32],
    scalar: [u8; 32],
    prefix: [u8; 32],
    public: PublicKey,
}

impl fmt::Debug for SigningKey {
    /// The public key only: the secrets never go into a log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SigningKey").field("public_key", &self.public).finish_non_exhaustive()
    }
}

impl Drop for SigningKey {
    fn drop(&mut self) {
        for byte in self.seed.iter_mut().chain(self.scalar.iter_mut()).chain(self.prefix.iter_mut()) {
            // A volatile write: kept though nothing reads the bytes again.
            unsafe { std::ptr::write_volatile(byte, 0) };
        }
    }
}

impl SigningKey {
    /// The key of a 32-byte seed (RFC 8032's private key): h = SHA-512(seed), s its first half clamped, the
    /// prefix its second half.
    pub fn from_seed(seed: &[u8; SEED_LENGTH]) -> SigningKey {
        let mut h = Sha512::new();
        h.update(seed);
        let mut digest = h.digest();
        let mut scalar: [u8; 32] = digest[..32].try_into().unwrap();
        scalar[0] &= 248;
        scalar[31] &= 127;
        scalar[31] |= 64;
        let prefix: [u8; 32] = digest[32..].try_into().unwrap();
        for byte in digest.iter_mut() {
            unsafe { std::ptr::write_volatile(byte, 0) };
        }
        let point = Point::BASE.mul_consttime(&scalar);
        // [s]B with s a multiple of 8 below 2^255 and B of prime order is never of small order: from_bytes's check
        // can't fail.
        let public = PublicKey { bytes: point.encode(), point };
        SigningKey { seed: *seed, scalar, prefix, public }
    }

    /// The key of a seed given as a slice (its length checked).
    pub fn from_seed_slice(seed: &[u8]) -> Result<SigningKey, Error> {
        Ok(SigningKey::from_seed(&array::<32>(seed)?))
    }

    /// A new key from the system's randomness: `getrandom(2)` (Linux, Android), `SecRandomCopyBytes` (macOS, iOS),
    /// `BCryptGenRandom` (Windows), `/dev/urandom` (other Unix systems); an error where there is none (the web).
    pub fn generate() -> std::io::Result<SigningKey> {
        let mut seed = [0u8; 32];
        crate::random::fill(&mut seed)?;
        let key = SigningKey::from_seed(&seed);
        for byte in seed.iter_mut() {
            unsafe { std::ptr::write_volatile(byte, 0) };
        }
        Ok(key)
    }

    pub fn seed(&self) -> &[u8; SEED_LENGTH] {
        &self.seed
    }

    pub fn public_key(&self) -> PublicKey {
        self.public
    }

    /// The signature of `message` (RFC 8032 §5.1.6): r = SHA-512(prefix ‖ M) mod L, `R = [r]B`,
    /// k = SHA-512(R ‖ A ‖ M) mod L, S = (r + k·s) mod L.
    pub fn sign(&self, message: &[u8]) -> Signature {
        let mut h = Sha512::new();
        h.update(&self.prefix);
        h.update(message);
        let r = scalar::reduce_wide(&h.digest());
        let big_r = Point::BASE.mul_consttime(&r).encode();
        let k = challenge(&big_r, &self.public.bytes, message);
        let s = scalar::mul_add(&k, &self.scalar, &r);
        let mut bytes = [0u8; 64];
        bytes[..32].copy_from_slice(&big_r);
        bytes[32..].copy_from_slice(&s);
        Signature { bytes }
    }
}
