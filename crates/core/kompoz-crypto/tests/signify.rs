//! signify's formats against a fixed key and signature. The expected files were written by a Python script of the
//! tests' own from signify's structures (`struct pubkey`, `struct sig`, `struct enckey`: `Ed`, `BK`, rounds,
//! salt, checksum, key number, key) with OpenSSL's Ed25519 (Python's `cryptography`): an implementation other than
//! this crate's, so these check the formats and the signature both.

use kompoz_crypto::ed25519;
use kompoz_crypto::signify::{Error, PublicKey, Signature};

/// The key's seed (SHA-256 of "kompoz-crypto signify test key"), its key number ("KompozR!") and the salt 0..16.
#[cfg(feature = "sign")]
const SEED: &str = "caee29a9ef2890cb76550875725854d73d77fabbf2ed699bf28522c9e1681785";
const KEY_NUMBER: [u8; 8] = *b"KompozR!";
const PUBLIC: &str = "RWRLb21wb3pSITBUzfOgPfRUU7OSvevBDClncaQ+SsBoYsvq5PBfmrVT";
#[cfg(feature = "sign")]
const SECRET: &str = "RWRCSwAAAAAAAQIDBAUGBwgJCgsMDQ4PTxzYgta+RCdLb21wb3pSIcruKanvKJDLdlUIdXJYVNc9d/q78u1pm/KFIsnhaBeFMFTN86A99FRTs5K968EMKWdxpD5KwGhiy+rk8F+atVM=";
/// The same secret with 42 KDF rounds (a passphrase's), and with a zeroed checksum.
#[cfg(feature = "sign")]
const SECRET_ENCRYPTED: &str = "RWRCSwAAACoAAQIDBAUGBwgJCgsMDQ4PTxzYgta+RCdLb21wb3pSIcruKanvKJDLdlUIdXJYVNc9d/q78u1pm/KFIsnhaBeFMFTN86A99FRTs5K968EMKWdxpD5KwGhiy+rk8F+atVM=";
#[cfg(feature = "sign")]
const SECRET_BAD_CHECKSUM: &str = "RWRCSwAAAAAAAQIDBAUGBwgJCgsMDQ4PAAAAAAAAAABLb21wb3pSIcruKanvKJDLdlUIdXJYVNc9d/q78u1pm/KFIsnhaBeFMFTN86A99FRTs5K968EMKWdxpD5KwGhiy+rk8F+atVM=";
const SIGNATURE: &str =
    "RWRLb21wb3pSIY+Ye4kX3I5DsdD2KdBift8XHy7iCbAdFkghx2+PBEL8+QF+roBVCWzPFxhwdlv4D53sfuxQ/yGB2tGtbREOwQ0=";
/// What the signature is of: a SHA256SUMS.
const MESSAGE: &str = "\
3a7bd3e2360a3d29eea436fcfb7e44c735d117c42d1c1835420b6b9942dd4f1b  raf-0.2.0-linux-x86_64.AppImage
b5bb9d8014a0f9b1d61e21e796d78dccdf1352f23cd32812f4850b878ae4944c  raf-0.2.0-windows-x86_64.zip
";

fn public_file() -> String {
    format!("untrusted comment: signify public key\n{PUBLIC}\n")
}

fn signature_file() -> String {
    format!("untrusted comment: verify with raf.pub\n{SIGNATURE}\n")
}

#[test]
fn a_public_key_reads_from_its_file_and_its_line() {
    let from_file = PublicKey::parse(&public_file()).unwrap();
    let from_line = PublicKey::parse(PUBLIC).unwrap();
    assert_eq!(from_file, from_line);
    assert_eq!(from_file.key_number, KEY_NUMBER);
    assert_eq!(from_file.to_base64(), PUBLIC);
    assert_eq!(from_file.to_file("signify public key").unwrap(), public_file());
    // CRLF line ends and no final line break read the same.
    assert_eq!(PublicKey::parse(&public_file().replace('\n', "\r\n")).unwrap(), from_file);
    assert_eq!(PublicKey::parse(public_file().trim_end()).unwrap(), from_file);
}

#[test]
fn the_signature_verifies() {
    let key = PublicKey::parse(&public_file()).unwrap();
    let sig = Signature::parse(&signature_file()).unwrap();
    assert_eq!(sig.key_number, KEY_NUMBER);
    assert_eq!(sig.to_base64(), SIGNATURE);
    assert_eq!(sig.to_file("verify with raf.pub").unwrap(), signature_file());
    assert_eq!(key.verify(MESSAGE.as_bytes(), &sig), Ok(()));
    // Not for another message: a byte changed, one missing, one more.
    let mut other = MESSAGE.as_bytes().to_vec();
    other[0] ^= 1;
    assert_eq!(key.verify(&other, &sig), Err(Error::Ed25519(ed25519::Error::Mismatch)));
    assert!(key.verify(&MESSAGE.as_bytes()[1..], &sig).is_err());
    assert!(key.verify(format!("{MESSAGE}\n").as_bytes(), &sig).is_err());
}

#[test]
fn a_signature_of_another_key_number_is_refused_first() {
    let key = PublicKey::parse(PUBLIC).unwrap();
    let mut sig = Signature::parse(SIGNATURE).unwrap();
    sig.key_number[7] ^= 1;
    let mut found = KEY_NUMBER;
    found[7] ^= 1;
    assert_eq!(key.verify(MESSAGE.as_bytes(), &sig), Err(Error::WrongKey { expected: KEY_NUMBER, found }));
    assert!(Error::WrongKey { expected: KEY_NUMBER, found }.to_string().contains("another key"));
}

#[test]
fn what_isnt_signify_is_refused() {
    let format = |r: Result<PublicKey, Error>| matches!(r, Err(Error::Format(_)));
    // No comment line, a comment that isn't signify's, a third line, base64 broken, the record's length.
    assert!(format(PublicKey::parse(&format!("# comment\n{PUBLIC}\n"))));
    assert!(format(PublicKey::parse(&format!("untrusted comment:\n{PUBLIC}\n"))));
    assert!(format(PublicKey::parse(&format!("{}more\n", public_file()))));
    assert!(format(PublicKey::parse("untrusted comment: no key")));
    assert!(format(PublicKey::parse(&PUBLIC[..PUBLIC.len() - 4])));
    assert!(format(PublicKey::parse(&format!("{PUBLIC}AAAA"))));
    assert!(format(PublicKey::parse(&PUBLIC.replace('R', "*"))));
    assert!(format(PublicKey::parse(SIGNATURE)));
    assert!(matches!(Signature::parse(PUBLIC), Err(Error::Format(_))));
    // A comment line longer than signify's 1024 bytes.
    assert!(format(PublicKey::parse(&format!("untrusted comment: {}\n{PUBLIC}\n", "x".repeat(1010)))));
    // Another algorithm: the record's first two bytes not `Ed` (`RWR` → `RWV`: "Ee").
    assert_eq!(PublicKey::parse(&PUBLIC.replacen("RWR", "RWV", 1)), Err(Error::Algorithm));
}

#[test]
fn a_weak_key_in_a_signify_file_is_refused() {
    // `Ed`, the key number, and the identity point as the key.
    let mut record = b"Ed".to_vec();
    record.extend_from_slice(&KEY_NUMBER);
    let mut identity = [0u8; 32];
    identity[0] = 1;
    record.extend_from_slice(&identity);
    let line = base64(&record);
    assert_eq!(PublicKey::parse(&line), Err(Error::Ed25519(ed25519::Error::WeakPublicKey)));
}

#[test]
fn comments_are_one_line() {
    let key = PublicKey::parse(PUBLIC).unwrap();
    assert!(matches!(key.to_file("two\nlines"), Err(Error::Format(_))));
    assert!(matches!(key.to_file(&"x".repeat(1010)), Err(Error::Format(_))));
    assert!(matches!(key.to_file(""), Err(Error::Format(_))));
}

/// The tests' own base64 (the standard alphabet, padded), to build records by hand.
fn base64(data: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { A[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

#[cfg(feature = "sign")]
mod sign {
    use super::*;
    use kompoz_crypto::ed25519::SigningKey;
    use kompoz_crypto::signify::SecretKey;

    fn seed() -> [u8; 32] {
        std::array::from_fn(|i| u8::from_str_radix(&SEED[i * 2..i * 2 + 2], 16).unwrap())
    }

    #[test]
    fn the_secret_key_reads_and_signs_as_signify() {
        let file = format!("untrusted comment: signify secret key\n{SECRET}\n");
        let key = SecretKey::parse(&file).unwrap();
        assert_eq!(SecretKey::parse(SECRET).unwrap().to_base64(), SECRET);
        assert_eq!(key.key_number, KEY_NUMBER);
        assert_eq!(key.signing_key().seed(), &seed());
        assert_eq!(key.public_key(), PublicKey::parse(PUBLIC).unwrap());
        assert_eq!(key.to_file("signify secret key").unwrap(), file);
        // Its signature is the fixed one (Ed25519 is deterministic), byte for byte.
        let sig = key.sign(MESSAGE.as_bytes());
        assert_eq!(sig.to_base64(), SIGNATURE);
        assert_eq!(sig.to_file("verify with raf.pub").unwrap(), signature_file());
    }

    #[test]
    fn an_encrypted_or_damaged_secret_key_is_refused() {
        assert_eq!(SecretKey::parse(SECRET_ENCRYPTED).unwrap_err(), Error::Encrypted);
        assert!(Error::Encrypted.to_string().contains("signify -G -n"));
        assert_eq!(SecretKey::parse(SECRET_BAD_CHECKSUM).unwrap_err(), Error::Checksum);
        // A public key or a signature isn't a secret key.
        assert!(matches!(SecretKey::parse(PUBLIC), Err(Error::Format(_))));
        assert!(matches!(SecretKey::parse(SIGNATURE), Err(Error::Format(_))));
    }

    #[test]
    fn a_generated_key_round_trips_and_signs() {
        let key = SecretKey::generate().unwrap();
        let again = SecretKey::parse(&key.to_file("kompoz secret key").unwrap()).unwrap();
        assert_eq!(again.key_number, key.key_number);
        assert_eq!(again.signing_key().seed(), key.signing_key().seed());
        let public = PublicKey::parse(&key.public_key().to_file("kompoz public key").unwrap()).unwrap();
        let sig = Signature::parse(&key.sign(b"SHA256SUMS").to_file("verify with kompoz.pub").unwrap()).unwrap();
        assert_eq!(public.verify(b"SHA256SUMS", &sig), Ok(()));
        // A fixed key from its parts gives the fixed public key.
        let fixed = SecretKey::from_signing_key(KEY_NUMBER, SigningKey::from_seed(&seed()));
        assert_eq!(fixed.public_key().to_base64(), PUBLIC);
        assert!(!format!("{fixed:?}").contains(&SEED[..16]));
    }
}
