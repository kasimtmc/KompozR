//! KompozR's own FLAC decoder, written in Rust from the format's specification (RFC 9639), with no C code and no
//! other decoder's source in it. It is what KompozR's media engine decodes FLAC with on every platform.
//!
//! - [`FlacDecoder`]: one frame (header to CRC-16) in, its samples out, as `f32` or as the exact integers. Every
//!   subframe type (CONSTANT, VERBATIM, FIXED of orders 0 to 4, LPC of orders 1 to 32 at any coefficient
//!   precision and shift), wasted bits, Rice partitions with 4- and 5-bit parameters and escaped partitions, every
//!   channel assignment (1 to 8 independent channels, left/side, right/side, mid/side), 4 to 32 bits per sample
//!   (64-bit arithmetic throughout: a 32-bit stream's side channel has 33 bits), fixed and variable block sizes,
//!   every sample rate (those the header codes, and those only STREAMINFO can say). The frame header's CRC-8 and
//!   the frame's CRC-16 are checked: a damaged frame is [`Error::Invalid`], never wrong samples.
//! - [`Metadata`]: STREAMINFO, the seek table and the Vorbis comments, from a native file's start (or Matroska's
//!   CodecPrivate, which is the same), an MP4 `dfLa` box or Ogg FLAC's header packets.
//! - [`FrameHeader`]: a frame header on its own, for demuxers finding frames in a native file (and
//!   [`FlacDecoder::frame_len`] for a frame's length).
//! - [`Md5`]: the signature STREAMINFO holds, to check a whole decode with.
//!
//! The output is bit-exact with libFLAC's: the tests encode signals with the installed `flac` (presets -0 to -8,
//! 32nd-order LPC at the highest precision, block sizes from 16 to 65535, 1 to 8 channels, 4 to 32 bits, sample
//! rates from 1 Hz to 655350 Hz, silence, noise, wasted bits, Ogg FLAC) and ffmpeg's FLAC encoder (every
//! compression level, LPC type and stereo mode), and compare every sample with `flac -d`'s decode, the source and
//! STREAMINFO's MD5. Damaged frames (random bytes, truncations, flipped bits) are errors, never panics.

// Codec code follows the specification's indexed notation (loops over sample indices into several arrays at once).
#![allow(clippy::needless_range_loop)]

mod bits;
mod crc;
mod decoder;
mod frame;
mod lpc;
mod md5;
mod metadata;

pub use decoder::FlacDecoder;
pub use frame::FrameHeader;
pub use md5::Md5;
pub use metadata::{Metadata, SeekPoint, StreamInfo};

/// Why a frame (or metadata) could not be decoded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The data ends before the frame (or block) does.
    Truncated,
    /// The data breaks the format's rules, or a checksum doesn't match.
    Invalid(&'static str),
    /// A feature this decoder does not know (a container mapping's other version).
    Unsupported(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Truncated => f.write_str("truncated FLAC data"),
            Error::Invalid(what) => write!(f, "invalid FLAC data: {what}"),
            Error::Unsupported(what) => write!(f, "unsupported FLAC data: {what}"),
        }
    }
}

impl std::error::Error for Error {}
