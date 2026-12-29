//! KompozR's own cryptography, with no dependency: the hashes and the signatures KompozR's parts check what they
//! download and build with.
//!
//! - [`sha256`] and [`sha512`] (FIPS 180-4): a release's files' checksums (`SHA256SUMS`), Ed25519's hash, the
//!   shaders' versions and the Android bridges' sources' hashes.
//! - [`ed25519`] (RFC 8032): verification, strict (non-canonical encodings, keys and R of small order, S ≥ L all
//!   refused); with the `sign` feature, signing and key generation, in constant time.
//! - [`signify`]: OpenBSD signify's public keys, signatures and (feature `sign`) unencrypted secret keys, read and
//!   written: how an app's updater checks that its release's `SHA256SUMS` is signed by the key in its manifest.
//! - [`sha1`] and [`md5`], for the protocols that name them only (the WebSocket handshake, HTTP Digest
//!   authentication): both are broken for collisions and never trust data here.
//!
//! - [`base64`] (RFC 4648's standard alphabet, padded): signify's lines, the WebSocket handshake's key.
//!
//! The `sign` feature (signing, key generation) is the packager's and the tools'; an app verifies and needs none of
//! it. The `random` feature (the system's randomness, [`random::fill`]; `sign` has it) is also the WebSocket
//! handshake's and its masks'.

pub mod ed25519;
pub mod md5;
pub mod sha1;
pub mod sha256;
pub mod sha512;
pub mod signify;

pub mod base64;
#[cfg(feature = "random")]
pub mod random;
