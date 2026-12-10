//! KompozR's own FLAC decoder, written in Rust from the format's specification (RFC 9639), with no C code and no
//! other decoder's source in it (its MD5 from RFC 1321's description, the constants checked by a test against the
//! RFC's formula; its CRC tables computed from the polynomials). It is what KompozR's media engine decodes FLAC with on every platform.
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
//! The output is bit-exact with libFLAC's. The tests (which make their streams at test time with the installed
//! tools, and pass with a note without them) compare every sample with `flac -d`'s decode, with the source and
//! with STREAMINFO's MD5, for streams made by
//! - libFLAC's `flac`: presets -0 to -8, 32nd-order LPC at the highest precision, block sizes from 16 to 65535
//!   (odd ones too), 1 to 8 channels, 4, 8, 12, 16, 20, 24 and 32 bits, sample rates from 1 Hz to 705600 Hz (those
//!   the header codes, those in its 8- and 16-bit fields, those only STREAMINFO says), silence, white noise,
//!   VERBATIM and FIXED forced, wasted bits, every stereo mode, Ogg FLAC;
//! - ffmpeg's FLAC encoder: compression levels 0 to 12, every LPC type, every stereo mode, 32 bits;
//! - the tests' own small encoder, for what neither encoder writes: escaped Rice partitions (raw widths 0 to 31),
//!   LPC of every order with coefficient precisions 1 to 15 and every shift, 33-bit side channels at the 32-bit
//!   extremes, wasted bits (up to 31) in every subframe type, every header coding of block size and sample rate,
//!   coded numbers up to 36 bits, variable block sizes (libFLAC's own frames re-framed too);
//! - and FLAC copied by ffmpeg into Matroska (CodecPrivate) and MP4 (`dfLa`, the frames found with
//!   [`FlacDecoder::frame_len`]).
//!
//! Damaged frames (every truncation, every single flipped bit, random bytes, and random subframes behind valid
//! headers with the CRC-16 made right) are errors, never panics or wrong samples passed off as good. Decoding runs
//! several hundred to a couple of thousand times faster than real time on one core of a desktop CPU (a release
//! build; `tests/speed.rs` prints the factor), allocating nothing once its buffers have grown to the largest block.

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
