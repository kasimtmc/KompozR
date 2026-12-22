//! Direct3D 11's compiled shaders kept between runs, the part of it that is the same on every system (its keys, its
//! file's data, what makes that stale), tested everywhere; d3d11's shader module compiles (on Windows only).
//!
//! The data, inside the pipeline cache's file (`KPZPIPE2`, whole or not at all: [`super::write_pipeline_cache`]):
//! `KZD3DBC2`, the context (8 bytes, little-endian), then entries of a key (8 bytes), the bytecode's size (4 bytes)
//! and the bytecode (DXBC). An entry's key is its HLSL's hash, entry point, profile and constants ([`key`]); the
//! context is what else makes the bytecode: KompozR's version, the compiler's build and the compile flags
//! ([`context`]). A file of another context is stale: none of its entries is taken (each a miss, compiled again) and
//! the file is written again with this run's alone (it doesn't grow with each update). A file not whole, an entry
//! cut short or one that isn't a whole DXBC container: missed, compiled again.

use super::{fnv1a, fnv1a_from};
use std::collections::HashMap;

/// The data's start (2: the context after it).
const MAGIC: &[u8; 8] = b"KZD3DBC2";

/// What else than an entry's key makes its bytecode: KompozR's version (its HLSL rewritten otherwise, its compile
/// calls changed), the compiler's build ([`image_identity`] of `d3dcompiler_47.dll`: Windows updates it) and the
/// compile flags.
pub fn context(kompoz_version: &str, compiler: u64, flags: u32) -> u64 {
    let mut hash = fnv1a(kompoz_version.as_bytes());
    hash = fnv1a_from(hash, b"\0");
    hash = fnv1a_from(hash, &compiler.to_le_bytes());
    fnv1a_from(hash, &flags.to_le_bytes())
}

/// An entry point's bytecode's key: its HLSL source, entry point, profile ("vs_5_0", "ps_5_0") and specialization
/// constants (the macros `KOMPOZ_CONSTANT_<i>`).
pub fn key(hlsl: &str, entry: &str, profile: &str, constants: &[i32]) -> u64 {
    let mut key = fnv1a(hlsl.as_bytes());
    for part in [entry.as_bytes(), b"\0", profile.as_bytes(), b"\0"] {
        key = fnv1a_from(key, part);
    }
    for c in constants {
        key = fnv1a_from(key, &c.to_le_bytes());
    }
    key
}

/// What a cache's data held for this context.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kept {
    /// No data, or not a cache's (a file not whole has no data: [`super::read_pipeline_cache`]).
    Nothing,
    /// Another context's: none taken.
    Stale,
    /// Entries taken, and how many were dropped (cut short, not DXBC).
    Entries { taken: usize, dropped: usize },
}

/// The entries `data` keeps for `context`.
pub fn decode(data: &[u8], context: u64) -> (HashMap<u64, Vec<u8>>, Kept) {
    let mut entries = HashMap::new();
    let Some(rest) = data.strip_prefix(MAGIC.as_slice()) else { return (entries, Kept::Nothing) };
    let Some((kept, mut rest)) = rest.split_first_chunk::<8>() else { return (entries, Kept::Nothing) };
    if u64::from_le_bytes(*kept) != context {
        return (entries, Kept::Stale);
    }
    let mut dropped = 0;
    while !rest.is_empty() {
        let Some((key, after)) = rest.split_first_chunk::<8>() else { break };
        let Some((len, after)) = after.split_first_chunk::<4>() else { break };
        let len = u32::from_le_bytes(*len) as usize;
        let Some((code, after)) = after.split_at_checked(len) else { break };
        if is_dxbc(code) {
            entries.insert(u64::from_le_bytes(*key), code.to_vec());
        } else {
            dropped += 1;
        }
        rest = after;
    }
    if !rest.is_empty() {
        dropped += 1; // (an entry cut short, and what came after it)
    }
    let taken = entries.len();
    (entries, Kept::Entries { taken, dropped })
}

/// The data keeping `entries` for `context` (in the keys' order: the same entries, the same data).
pub fn encode(context: u64, entries: &HashMap<u64, Vec<u8>>) -> Vec<u8> {
    let mut keys: Vec<&u64> = entries.keys().collect();
    keys.sort();
    let mut data = MAGIC.to_vec();
    data.extend_from_slice(&context.to_le_bytes());
    for key in keys {
        let code = &entries[key];
        data.extend_from_slice(&key.to_le_bytes());
        data.extend_from_slice(&(code.len() as u32).to_le_bytes());
        data.extend_from_slice(code);
    }
    data
}

/// Whether `code` is a whole DXBC container: `DXBC`, a checksum (16 bytes), its version (4), its size (4: all of it),
/// its parts' count (4).
pub fn is_dxbc(code: &[u8]) -> bool {
    code.len() >= 32
        && code.starts_with(b"DXBC")
        && u32::from_le_bytes(code[24..28].try_into().unwrap()) as usize == code.len()
}

/// A Windows library's build, from its headers (a PE image's first bytes: the DOS header, at `e_lfanew` the PE
/// signature, the COFF header, the optional header): its machine, time stamp (a hash of its contents in Windows'
/// reproducible builds), image size and checksum, hashed. None if they aren't a PE image's.
pub fn image_identity(header: &[u8]) -> Option<u64> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(header.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(header.get(at..at + 4)?.try_into().ok()?));
    if !header.starts_with(b"MZ") {
        return None;
    }
    let pe = u32_at(0x3c)? as usize;
    if header.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let (coff, optional) = (pe + 4, pe + 24);
    // (PE32 or PE32+: the size and checksum are at the same offsets in both.)
    if !matches!(u16_at(optional)?, 0x10b | 0x20b) {
        return None;
    }
    let mut hash = fnv1a(&u16_at(coff)?.to_le_bytes());
    for value in [u32_at(coff + 4)?, u32_at(optional + 56)?, u32_at(optional + 64)?] {
        hash = fnv1a_from(hash, &value.to_le_bytes());
    }
    Some(hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A DXBC container of `len` bytes (its header only: what [`is_dxbc`] reads).
    fn dxbc(len: usize, fill: u8) -> Vec<u8> {
        let mut code = vec![fill; len];
        code[..4].copy_from_slice(b"DXBC");
        code[20..24].copy_from_slice(&1u32.to_le_bytes());
        code[24..28].copy_from_slice(&(len as u32).to_le_bytes());
        code
    }

    #[test]
    fn keys_change_with_everything_that_makes_the_bytecode() {
        let base = key("float4 vs() {}", "vs", "vs_5_0", &[1, 2]);
        assert_eq!(base, key("float4 vs() {}", "vs", "vs_5_0", &[1, 2]));
        let others = [
            key("float4 vs() { }", "vs", "vs_5_0", &[1, 2]),
            key("float4 vs() {}", "fs", "vs_5_0", &[1, 2]),
            key("float4 vs() {}", "vs", "ps_5_0", &[1, 2]),
            key("float4 vs() {}", "vs", "vs_5_0", &[1, 3]),
            key("float4 vs() {}", "vs", "vs_5_0", &[1]),
            // (The entry and profile apart: "vs" "_5_0" isn't "vs_" "5_0".)
            key("float4 vs() {}", "vs_", "5_0", &[1, 2]),
        ];
        assert!(others.iter().all(|&k| k != base));
        let context = context("0.3.0", 7, 4);
        assert_eq!(context, super::context("0.3.0", 7, 4));
        for other in [super::context("0.3.1", 7, 4), super::context("0.3.0", 8, 4), super::context("0.3.0", 7, 0)] {
            assert_ne!(other, context);
        }
    }

    #[test]
    fn entries_are_kept_for_their_context() {
        let entries = HashMap::from([(3, dxbc(40, 0xaa)), (1, dxbc(32, 0xbb)), (2, dxbc(64, 0xcc))]);
        let data = encode(9, &entries);
        assert_eq!(data, encode(9, &entries.clone()));
        assert_eq!(decode(&data, 9), (entries, Kept::Entries { taken: 3, dropped: 0 }));
        // Another KompozR, compiler or flags: stale, nothing taken.
        assert_eq!(decode(&data, 10), (HashMap::new(), Kept::Stale));
        // Not a cache's: nothing (another format's, the first one's without a context, none).
        for other in [&b"KZD3DBC1"[..], b"KZD3DBC2", b"", &data[..12]] {
            assert_eq!(decode(other, 9).1, Kept::Nothing, "{other:?}");
        }
        let (none, kept) = decode(&encode(9, &HashMap::new()), 9);
        assert!(none.is_empty() && kept == Kept::Entries { taken: 0, dropped: 0 });
    }

    #[test]
    fn corrupt_entries_are_misses() {
        let entries = HashMap::from([(1, dxbc(32, 1)), (2, dxbc(48, 2))]);
        let data = encode(5, &entries);
        // Cut short anywhere in the second entry: the first kept, the second missed.
        let second = 16 + 12 + 32;
        for end in second + 1..data.len() {
            let (taken, kept) = decode(&data[..end], 5);
            assert_eq!(taken, HashMap::from([(1, dxbc(32, 1))]), "{end}");
            assert_eq!(kept, Kept::Entries { taken: 1, dropped: 1 });
        }
        // Not DXBC, or its size not its container's: missed, the others kept.
        for at in [second + 12, second + 12 + 24] {
            let mut bad = data.clone();
            bad[at] ^= 1;
            assert_eq!(decode(&bad, 5), (HashMap::from([(1, dxbc(32, 1))]), Kept::Entries { taken: 1, dropped: 1 }));
        }
        assert!(is_dxbc(&dxbc(32, 0)) && !is_dxbc(&dxbc(32, 0)[..31]) && !is_dxbc(&[0; 32]));
    }

    #[test]
    fn libraries_are_told_apart_by_their_headers() {
        // A PE32+ image's headers: the DOS header pointing at 0x80, the signature, the COFF header, the optional header.
        let mut header = vec![0u8; 0x200];
        header[..2].copy_from_slice(b"MZ");
        header[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        header[0x80..0x84].copy_from_slice(b"PE\0\0");
        header[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes()); // x86-64
        header[0x88..0x8c].copy_from_slice(&0x1234_5678u32.to_le_bytes()); // time stamp
        header[0x98..0x9a].copy_from_slice(&0x20bu16.to_le_bytes()); // PE32+
        header[0x98 + 56..0x98 + 60].copy_from_slice(&0x41_0000u32.to_le_bytes()); // image size
        header[0x98 + 64..0x98 + 68].copy_from_slice(&0x42_1a2bu32.to_le_bytes()); // checksum
        let identity = image_identity(&header).expect("a PE image");
        assert_eq!(image_identity(&header), Some(identity));
        for at in [0x84, 0x88, 0x98 + 56, 0x98 + 64] {
            let mut other = header.clone();
            other[at] ^= 1;
            assert_ne!(image_identity(&other), Some(identity), "byte {at:#x}");
        }
        // PE32 too; not a PE image (no MZ, no signature, another optional header, cut short): none.
        let mut pe32 = header.clone();
        pe32[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
        assert!(image_identity(&pe32).is_some());
        for (at, value) in [(0, b'X'), (0x81, b'X'), (0x99, 0x03)] {
            let mut other = header.clone();
            other[at] = value;
            assert_eq!(image_identity(&other), None, "byte {at:#x}");
        }
        assert_eq!(image_identity(&header[..0x98 + 66]), None);
    }
}
