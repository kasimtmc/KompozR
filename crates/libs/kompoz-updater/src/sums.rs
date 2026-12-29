//! A release's checksums and their signature, `SHA256SUMS` and `SHA256SUMS.sig`, read as kompoz-tool writes them
//! (`kompoz package`, `kompoz release sign`): the same rules as its `release` module, kept identical —
//!
//! - **SHA256SUMS**: `sha256sum`'s format, `<64 hex digits>  <name>` (or ` *<name>`, the binary form) a line, every
//!   line ending in a line break; at most 1 MiB; a name a plain file name (no folder, no line break, no backslash);
//!   no name twice.
//! - **SHA256SUMS.sig**: OpenBSD signify's signature of SHA256SUMS's exact bytes, by the key the manifest names
//!   (`updates.public_key`): checked before SHA256SUMS is read at all. A manifest without a key takes SHA256SUMS
//!   alone.

use crate::state::UpdateError;
use kompoz_crypto::signify::{PublicKey, Signature};
use std::collections::BTreeMap;

/// The checksums' file.
pub(crate) const SUMS: &str = "SHA256SUMS";
/// Its signature's file.
pub(crate) const SIGNATURE: &str = "SHA256SUMS.sig";
/// The largest SHA256SUMS read (kompoz-tool's limit too).
pub(crate) const SUMS_LIMIT: usize = 1 << 20;
/// The largest signature read (signify's comment line, 1024 bytes at most, and its 100-byte record).
pub(crate) const SIGNATURE_LIMIT: usize = 4096;

/// A release's checksums: each file's name and its SHA-256.
pub(crate) type Sums = BTreeMap<String, [u8; 32]>;

/// A name SHA256SUMS can hold: a plain file name, written as it is.
pub(crate) fn check_name(name: &str) -> Result<(), String> {
    let bad = name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(['/', '\\', '\n', '\r', '\0'])
        || name.starts_with(char::is_whitespace);
    if bad { Err(format!("{name:?}: not a file name {SUMS} lists")) } else { Ok(()) }
}

/// SHA256SUMS's text read: `<64 hex digits> <' ' or '*'><name>` a line (`sha256sum`'s text and binary forms), every
/// line ending in a line break, no name twice.
pub(crate) fn parse(text: &str) -> Result<Sums, String> {
    let mut sums = Sums::new();
    let body = text.strip_suffix('\n').ok_or_else(|| {
        if text.is_empty() { format!("{SUMS} is empty") } else { format!("{SUMS}: its last line has no line break") }
    })?;
    for (number, line) in body.split('\n').enumerate() {
        let at = |why: &str| format!("{SUMS} line {}: {why}", number + 1);
        let (hex, rest) = line.split_at_checked(64).ok_or_else(|| at("not `<SHA-256> <name>`"))?;
        let digest = digest_of(hex).ok_or_else(|| at("its SHA-256 isn't 64 hex digits"))?;
        let name = rest
            .strip_prefix("  ")
            .or_else(|| rest.strip_prefix(" *"))
            .ok_or_else(|| at("no two spaces (or ` *`) between the SHA-256 and the name"))?;
        check_name(name).map_err(|e| at(&e))?;
        if sums.insert(name.to_string(), digest).is_some() {
            return Err(at(&format!("{name} is listed twice")));
        }
    }
    Ok(sums)
}

/// 64 hex digits (either case) as the 32 bytes they write.
fn digest_of(hex: &str) -> Option<[u8; 32]> {
    let bytes = hex.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (slot, pair) in out.iter_mut().zip(bytes.chunks(2)) {
        let digit = |b: u8| (b as char).to_digit(16);
        *slot = (digit(pair[0])? << 4 | digit(pair[1])?) as u8;
    }
    Some(out)
}

/// A digest in lowercase hex.
#[cfg(test)]
pub(crate) fn hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// The checksums of a release whose SHA256SUMS is `sums` and whose signature, where it has one, is `signature`:
/// with `key` (the manifest's), the signature required ([`UpdateError::NoSignature`]) and checked over SHA256SUMS's
/// exact bytes before they are read ([`UpdateError::BadSignature`]: not signify's, another key's, not this text's);
/// then SHA256SUMS read (over 1 MiB, not UTF-8, a line not of its format: [`UpdateError::BadRelease`]).
pub(crate) fn verified(sums: &[u8], signature: Option<&[u8]>, key: Option<&str>) -> Result<Sums, UpdateError> {
    if sums.len() > SUMS_LIMIT {
        return Err(UpdateError::BadRelease(format!("{SUMS} is over 1 MiB ({} bytes)", sums.len())));
    }
    if let Some(key) = key {
        let Some(signature) = signature else { return Err(UpdateError::NoSignature) };
        let key = PublicKey::parse(key).map_err(|e| {
            kompoz_platform_sys::system::log(&format!("kompoz-updater: the app's public_key: {e}"));
            UpdateError::BadSignature
        })?;
        let text = std::str::from_utf8(signature).map_err(|_| UpdateError::BadSignature)?;
        let signature = Signature::parse(text).map_err(|_| UpdateError::BadSignature)?;
        key.verify(sums, &signature).map_err(|_| UpdateError::BadSignature)?;
    }
    let text = std::str::from_utf8(sums).map_err(|_| UpdateError::BadRelease(format!("{SUMS} isn't UTF-8")))?;
    parse(text).map_err(UpdateError::BadRelease)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use kompoz_crypto::ed25519::SigningKey;
    use kompoz_crypto::signify::SecretKey;

    /// A key pair of the tests' own: signify's, made from a fixed seed (the second from another).
    pub(crate) fn key(seed: u8) -> SecretKey {
        SecretKey::from_signing_key([seed; 8], SigningKey::from_seed(&[seed; 32]))
    }

    /// `text`'s signify signature file by `key`.
    pub(crate) fn sign(key: &SecretKey, text: &[u8]) -> Vec<u8> {
        key.sign(text).to_file("verify with raf.pub").unwrap().into_bytes()
    }

    const A: &str = "a3b1f5cbd3f0a07e8b2f6d3e1f1c3a5e6b7d8c9e0f1a2b3c4d5e6f708192a3b4";

    #[test]
    fn the_tools_format() {
        let text = format!("{A}  raf-0.2.0-linux-x86_64.AppImage\n{}  raf-0.2.0.apk\n", A.to_uppercase());
        let sums = parse(&text).unwrap();
        assert_eq!(sums.len(), 2);
        assert_eq!(hex(&sums["raf-0.2.0-linux-x86_64.AppImage"]), A);
        assert_eq!(hex(&sums["raf-0.2.0.apk"]), A, "either case");
        // The binary form.
        assert_eq!(parse(&format!("{A} *raf.deb\n")).unwrap().len(), 1);
        for (bad, why) in [
            ("", "is empty"),
            (&format!("{A}  raf.deb") as &str, "no line break"),
            (&format!("{A} raf.deb\n"), "no two spaces"),
            ("3b1f  raf.deb\n", "not `<SHA-256> <name>`"),
            (&format!("{}  raf.deb\n", &A[1..]), "isn't 64 hex digits"),
            (&format!("{}g  raf.deb\n", &A[1..]), "isn't 64 hex digits"),
            (&format!("{A}  dir/raf.deb\n"), "not a file name"),
            (&format!("{A}  ..\n"), "not a file name"),
            (&format!("{A}  a\\b\n"), "not a file name"),
            (&format!("{A}   raf.deb\n"), "not a file name"),
            (&format!("{A}  \n"), "not a file name"),
            (&format!("{A}  raf.deb\n{A}  raf.deb\n"), "listed twice"),
            (&format!("{A}  raf.deb\n\n"), "line 2"),
            (&format!("{A}  raf.deb\r\n"), "not a file name"),
        ] {
            let e = parse(bad).unwrap_err();
            assert!(e.contains(why), "{bad:?}: {e}");
        }
    }

    #[test]
    fn the_signature_is_required_with_a_key_and_checked_first() {
        let sums = format!("{A}  raf-0.2.0-linux-x86_64.deb\n").into_bytes();
        let signer = key(7);
        let public = signer.public_key().to_base64();
        let good = sign(&signer, &sums);
        // Signed by the manifest's key: read.
        assert_eq!(verified(&sums, Some(&good), Some(&public)).unwrap().len(), 1);
        // No key: SHA256SUMS alone, a signature there or not.
        assert!(verified(&sums, None, None).is_ok());
        assert!(verified(&sums, Some(b"anything"), None).is_ok());
        // A key and no signature.
        assert_eq!(verified(&sums, None, Some(&public)).unwrap_err(), UpdateError::NoSignature);
        // Another key's signature, a damaged one, one of other bytes, not a signature.
        let other = sign(&key(9), &sums);
        assert_eq!(verified(&sums, Some(&other), Some(&public)).unwrap_err(), UpdateError::BadSignature);
        let mut damaged = good.clone();
        let at = damaged.len() - 10;
        damaged[at] = if damaged[at] == b'A' { b'B' } else { b'A' };
        assert_eq!(verified(&sums, Some(&damaged), Some(&public)).unwrap_err(), UpdateError::BadSignature);
        let mut changed = sums.clone();
        changed[0] = b'b';
        assert_eq!(verified(&changed, Some(&good), Some(&public)).unwrap_err(), UpdateError::BadSignature);
        assert_eq!(
            verified(&sums, Some(b"untrusted comment: x\n"), Some(&public)).unwrap_err(),
            UpdateError::BadSignature
        );
        assert_eq!(verified(&sums, Some(&[0xff, 0xfe]), Some(&public)).unwrap_err(), UpdateError::BadSignature);
        // The signature checked before SHA256SUMS is read: a bad SHA256SUMS unsigned is BadSignature, signed it is
        // BadRelease.
        let malformed = b"not sums\n".to_vec();
        assert_eq!(verified(&malformed, Some(&good), Some(&public)).unwrap_err(), UpdateError::BadSignature);
        let signed = sign(&signer, &malformed);
        assert!(matches!(verified(&malformed, Some(&signed), Some(&public)), Err(UpdateError::BadRelease(_))));
        // Over 1 MiB, not UTF-8.
        let big = vec![b'a'; SUMS_LIMIT + 1];
        assert!(matches!(verified(&big, None, None), Err(UpdateError::BadRelease(e)) if e.contains("1 MiB")));
        assert!(matches!(verified(&[0xff, b'\n'], None, None), Err(UpdateError::BadRelease(e)) if e.contains("UTF-8")));
        // A key in the app's config that isn't signify's: nothing verifies.
        assert_eq!(verified(&sums, Some(&good), Some("RWQ")).unwrap_err(), UpdateError::BadSignature);
    }
}
