//! OpenBSD signify's key and signature formats (Ed25519), read and written: a public key made by `signify -G` is
//! read here, a signature made here verifies with `signify -V`, and (the `sign` feature) an unencrypted secret key
//! made by `signify -G -n` signs here.
//!
//! Each file is two lines: `untrusted comment: <text>`, then the base64 of a record:
//!
//! | File | Record |
//! |---|---|
//! | public key | `Ed`, the key number (8 bytes), the public key (32) |
//! | signature | `Ed`, the signing key's number (8), the signature (64) |
//! | secret key | `Ed`, `BK` (bcrypt_pbkdf), the KDF rounds (4, big-endian), the salt (16), the checksum (8: the first bytes of the secret's SHA-512), the key number (8), the secret (64: the seed, then the public key) |
//!
//! The key number is random, made with the key: a signature says which key made it, and is refused with
//! [`Error::WrongKey`] when it names another, before any curve arithmetic. Only the comment line is untrusted (it
//! is not signed): it is never read for anything.
//!
//! A secret key encrypted with a passphrase (KDF rounds above 0, signify's default) is refused with
//! [`Error::Encrypted`]: bcrypt_pbkdf isn't here. Such a key is made with `signify -G -n` (no passphrase), and kept
//! in a CI secret, or by kompoz-tool's `kompoz keys generate`.

use crate::ed25519;
use std::fmt;

/// What a file's first line starts with.
pub const COMMENT_HEADER: &str = "untrusted comment: ";
/// The longest first line signify reads (its `COMMENTMAXLEN`), the header included.
pub const COMMENT_MAX_LENGTH: usize = 1024;
/// The Ed25519 algorithm's mark at the start of every record.
const PKALG: &[u8; 2] = b"Ed";
/// bcrypt_pbkdf's mark in a secret key.
#[cfg(feature = "sign")]
const KDFALG: &[u8; 2] = b"BK";

/// A key number's length in bytes.
pub const KEY_NUMBER_LENGTH: usize = 8;

/// Why a signify file or a signature was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not a signify file: no `untrusted comment:` line, a line break missing, not base64, the record's length.
    Format(String),
    /// A record of another algorithm than `Ed` (or, in a secret key, another KDF than `BK`).
    Algorithm,
    /// (secret keys) Encrypted with a passphrase: make it with `signify -G -n` (no passphrase).
    Encrypted,
    /// (secret keys) Its checksum isn't its secret's, or its public half isn't its seed's.
    Checksum,
    /// The signature was made by another key (its key number isn't this key's).
    WrongKey { expected: [u8; KEY_NUMBER_LENGTH], found: [u8; KEY_NUMBER_LENGTH] },
    /// The key or the signature is refused by Ed25519 (or doesn't verify).
    Ed25519(ed25519::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hex = |n: &[u8; 8]| n.iter().map(|b| format!("{b:02x}")).collect::<String>();
        match self {
            Error::Format(what) => write!(f, "not a signify file: {what}"),
            Error::Algorithm => f.write_str("not a signify Ed25519 key or signature"),
            Error::Encrypted => f.write_str(
                "the secret key is encrypted with a passphrase: make one without (`signify -G -n` or `kompoz keys \
                 generate`)",
            ),
            Error::Checksum => f.write_str("the secret key's checksum doesn't match: the key is damaged"),
            Error::WrongKey { expected, found } => {
                write!(f, "signed with another key (key number {}, expected {})", hex(found), hex(expected))
            }
            Error::Ed25519(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<ed25519::Error> for Error {
    fn from(e: ed25519::Error) -> Error {
        Error::Ed25519(e)
    }
}

/// The record of a file's text: either the whole file (`untrusted comment: …` then the base64 line, a final line
/// break or not) or the base64 line alone (as a manifest keeps a public key). Line ends may be CRLF.
fn record(text: &str, length: usize) -> Result<Vec<u8>, Error> {
    let line = if text.starts_with(COMMENT_HEADER) {
        let (comment, rest) = text.split_once('\n').ok_or_else(|| Error::Format("no line after the comment".into()))?;
        if comment.trim_end_matches('\r').len() > COMMENT_MAX_LENGTH {
            return Err(Error::Format("the comment line is longer than 1024 bytes".into()));
        }
        let (line, after) = rest.split_once('\n').unwrap_or((rest, ""));
        if !after.trim().is_empty() {
            return Err(Error::Format("more than two lines".into()));
        }
        line
    } else if text.trim_start().starts_with("untrusted comment:") || text.trim().contains('\n') {
        return Err(Error::Format("the first line must be `untrusted comment: …`".into()));
    } else {
        text
    };
    let bytes = crate::base64::decode(line.trim()).ok_or_else(|| Error::Format("its key line isn't base64".into()))?;
    if bytes.len() != length {
        return Err(Error::Format(format!("{} bytes where {length} were expected", bytes.len())));
    }
    if &bytes[..2] != PKALG {
        return Err(Error::Algorithm);
    }
    Ok(bytes)
}

/// A file's text: the comment line and the record's base64, each ending in a line break.
fn file(comment: &str, record: &[u8]) -> Result<String, Error> {
    if comment.contains(['\n', '\r']) {
        return Err(Error::Format("a comment can't hold a line break".into()));
    }
    if COMMENT_HEADER.len() + comment.len() > COMMENT_MAX_LENGTH {
        return Err(Error::Format("the comment line is longer than 1024 bytes".into()));
    }
    if comment.is_empty() {
        // signify refuses a file whose comment line is the header alone.
        return Err(Error::Format("a comment can't be empty".into()));
    }
    Ok(format!("{COMMENT_HEADER}{comment}\n{}\n", crate::base64::encode(record)))
}

/// A signify public key: its key number and the Ed25519 key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicKey {
    pub key_number: [u8; KEY_NUMBER_LENGTH],
    pub key: ed25519::PublicKey,
}

impl PublicKey {
    /// A public key file's text (`signify -G`'s `.pub`), or its base64 line alone (`RWQ…`, 56 characters); the
    /// Ed25519 key checked strictly ([`ed25519::PublicKey::from_bytes`]).
    pub fn parse(text: &str) -> Result<PublicKey, Error> {
        let r = record(text, 42)?;
        Ok(PublicKey { key_number: r[2..10].try_into().unwrap(), key: ed25519::PublicKey::from_bytes(&r[10..])? })
    }

    /// The base64 line (`RWQ…`): what a manifest's `updates.public_key` holds.
    pub fn to_base64(&self) -> String {
        crate::base64::encode(&self.record())
    }

    /// The file's text, `untrusted comment: <comment>` first (signify's own: `signify public key`).
    pub fn to_file(&self, comment: &str) -> Result<String, Error> {
        file(comment, &self.record())
    }

    fn record(&self) -> Vec<u8> {
        [&PKALG[..], &self.key_number, self.key.as_bytes()].concat()
    }

    /// Whether `signature` is this key's for `message`: its key number this key's ([`Error::WrongKey`] if not),
    /// then Ed25519's strict verification of the message's exact bytes.
    pub fn verify(&self, message: &[u8], signature: &Signature) -> Result<(), Error> {
        if signature.key_number != self.key_number {
            return Err(Error::WrongKey { expected: self.key_number, found: signature.key_number });
        }
        Ok(self.key.verify(message, &signature.signature)?)
    }
}

/// A signify signature (`signify -S`'s `.sig`, of the message's bytes: not embedded, not of a gzip header).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signature {
    pub key_number: [u8; KEY_NUMBER_LENGTH],
    pub signature: ed25519::Signature,
}

impl Signature {
    /// A signature file's text, or its base64 line alone.
    pub fn parse(text: &str) -> Result<Signature, Error> {
        let r = record(text, 74)?;
        Ok(Signature { key_number: r[2..10].try_into().unwrap(), signature: ed25519::Signature::from_bytes(&r[10..])? })
    }

    pub fn to_base64(&self) -> String {
        crate::base64::encode(&self.record())
    }

    /// The file's text, `untrusted comment: <comment>` first (signify's own: `verify with <key>.pub`).
    pub fn to_file(&self, comment: &str) -> Result<String, Error> {
        file(comment, &self.record())
    }

    fn record(&self) -> Vec<u8> {
        [&PKALG[..], &self.key_number, self.signature.as_bytes()].concat()
    }
}

#[cfg(feature = "sign")]
pub use secret::SecretKey;

#[cfg(feature = "sign")]
mod secret {
    use super::{Error, KDFALG, KEY_NUMBER_LENGTH, PKALG, PublicKey, Signature, file, record};
    use crate::ed25519::SigningKey;
    use crate::sha512::sha512;
    use std::fmt;

    /// A signify secret key, unencrypted (`signify -G -n`'s `.sec`): its key number, its salt (kept as read; unused
    /// with no passphrase) and the Ed25519 signing key.
    #[derive(Clone)]
    pub struct SecretKey {
        pub key_number: [u8; KEY_NUMBER_LENGTH],
        salt: [u8; 16],
        key: SigningKey,
    }

    impl fmt::Debug for SecretKey {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_struct("SecretKey").field("key_number", &self.key_number).finish_non_exhaustive()
        }
    }

    impl SecretKey {
        /// A new key pair: the seed, the key number and the salt from the system's randomness.
        pub fn generate() -> std::io::Result<SecretKey> {
            let mut random = [0u8; KEY_NUMBER_LENGTH + 16];
            crate::random::fill(&mut random)?;
            Ok(SecretKey {
                key_number: random[..8].try_into().unwrap(),
                salt: random[8..].try_into().unwrap(),
                key: SigningKey::generate()?,
            })
        }

        /// The key of a signing key and a key number (the salt zero).
        pub fn from_signing_key(key_number: [u8; KEY_NUMBER_LENGTH], key: SigningKey) -> SecretKey {
            SecretKey { key_number, salt: [0; 16], key }
        }

        /// A secret key file's text, or its base64 line alone (as a CI secret may hold it). Refused: an encrypted
        /// key ([`Error::Encrypted`]), a KDF other than bcrypt_pbkdf's mark, a checksum that isn't the secret's or a
        /// public half that isn't the seed's ([`Error::Checksum`]).
        pub fn parse(text: &str) -> Result<SecretKey, Error> {
            let r = record(text, 104)?;
            if &r[2..4] != KDFALG {
                return Err(Error::Algorithm);
            }
            if r[4..8] != [0; 4] {
                return Err(Error::Encrypted);
            }
            let secret = &r[40..104];
            if sha512(secret)[..8] != r[24..32] {
                return Err(Error::Checksum);
            }
            let key = SigningKey::from_seed(secret[..32].try_into().unwrap());
            if key.public_key().as_bytes()[..] != secret[32..] {
                return Err(Error::Checksum);
            }
            Ok(SecretKey { key_number: r[32..40].try_into().unwrap(), salt: r[8..24].try_into().unwrap(), key })
        }

        pub fn signing_key(&self) -> &SigningKey {
            &self.key
        }

        pub fn public_key(&self) -> PublicKey {
            PublicKey { key_number: self.key_number, key: self.key.public_key() }
        }

        /// The signature of `message`'s bytes, with this key's number (as `signify -S` makes it).
        pub fn sign(&self, message: &[u8]) -> Signature {
            Signature { key_number: self.key_number, signature: self.key.sign(message) }
        }

        /// The base64 line (a secret: keep it out of logs and repositories).
        pub fn to_base64(&self) -> String {
            crate::base64::encode(&self.record())
        }

        /// The file's text, `untrusted comment: <comment>` first (signify's own: `signify secret key`).
        pub fn to_file(&self, comment: &str) -> Result<String, Error> {
            file(comment, &self.record())
        }

        fn record(&self) -> Vec<u8> {
            let secret = [&self.key.seed()[..], self.key.public_key().as_bytes()].concat();
            let checksum = sha512(&secret);
            [&PKALG[..], &KDFALG[..], &[0; 4], &self.salt, &checksum[..8], &self.key_number, &secret].concat()
        }
    }
}
