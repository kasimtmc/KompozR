//! (feature `zst`) Zstandard (RFC 8878), KompozR's own: the decoder of every frame zstd writes (but those made with a
//! dictionary), and (feature `write`) an encoder of its own.
//!
//! - [`ZstdDecoder`]: a stream's frames decoded as they are read (skippable frames passed over), each one's content
//!   size and XXH64 checksum checked where it has them, its window limited ([`ZstdDecoder::window_limit`], by
//!   default zstd's own 128 MiB: a frame asking for more is refused rather than given the memory); [`decompress`]
//!   for bytes in memory, its output limited.
//! - [`ZstdEncoder`] (feature `write`): frames of 128 KiB blocks, matches found by hash chains (lazily, from the
//!   level's depth) in a window of 512 KiB (level 1) to 4 MiB (levels 6 to 9), the repeated offsets used, the
//!   literals Huffman-coded and the
//!   sequences FSE-coded with tables of their own (or the predefined ones, or one symbol, where that is smaller), a
//!   block left raw or RLE where coding doesn't pay; a content checksum always. Its ratio and speed against the
//!   reference zstd are in docs/reference/archive.md.

mod bits;
mod decode;
#[cfg(feature = "write")]
mod encode;
mod fse;
mod huff;
mod xxhash;

pub use decode::{DEFAULT_WINDOW_LIMIT, ZstdDecoder, decompress};
#[cfg(feature = "write")]
pub use encode::{ZstdEncoder, compress};

/// A zstd frame's magic number.
pub(crate) const MAGIC: u32 = 0xFD2F_B528;
const SKIPPABLE_MAGIC: u32 = 0x184D_2A50;
const SKIPPABLE_MASK: u32 = 0xFFFF_FFF0;
/// A block's largest decoded size.
const MAX_BLOCK: usize = 128 << 10;

/// Whether `data` starts as a zstd frame does (or a skippable frame).
pub fn is_zstd(data: &[u8]) -> bool {
    data.len() >= 4 && {
        let magic = u32::from_le_bytes(data[..4].try_into().unwrap());
        magic == MAGIC || magic & SKIPPABLE_MASK == SKIPPABLE_MAGIC
    }
}

/// The literal lengths' codes: each one's baseline and its extra bits.
const LL_BASE: [u32; 36] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 28, 32, 40, 48, 64, 128, 256, 512, 1024,
    2048, 4096, 8192, 16384, 32768, 65536,
];
const LL_BITS: [u32; 36] =
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
/// The match lengths' codes: each one's baseline and its extra bits.
const ML_BASE: [u32; 53] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32,
    33, 34, 35, 37, 39, 41, 43, 47, 51, 59, 67, 83, 99, 131, 259, 515, 1027, 2051, 4099, 8195, 16387, 32771, 65539,
];
const ML_BITS: [u32; 53] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2,
    3, 3, 4, 4, 5, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
];
/// The predefined distributions (§3.1.1.3.2.2): literal lengths' and match lengths' at accuracy 6, offsets' at 5.
const LL_DEFAULT: &[i16] =
    &[4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1, 1, 1, 1, -1, -1, -1, -1];
const ML_DEFAULT: &[i16] = &[
    1, 4, 3, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1,
];
const OF_DEFAULT: &[i16] =
    &[1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1];

#[cfg(test)]
mod tests;
