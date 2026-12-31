//! KompozR's own Monkey's Audio (APE) decoder, in Rust, with no C code. It is what KompozR's media engine decodes
//! `.ape` files with on every platform (no platform has a decoder of its own).
//!
//! - [`ApeHeader`]: a file's header (its descriptor and header, or the single header of files before 3.98): its
//!   version, compression level, channels, bits, sample rate and frames.
//! - [`ApeDecoder`]: one frame in (as a demuxer gives it: its sample count, the bytes to skip to it in its first
//!   32-bit word, then the file's bytes), its samples out, as `f32` or as the exact integers, interleaved in WAVE's
//!   order of channels.
//!
//! **What is decoded.** File versions 3.95 to 3.99 (3950 to 3990; 3990 is what every Monkey's Audio from 3.99 to
//! today's writes), every compression level — fast (1000: the adaptive predictor alone), normal (2000: an NN filter
//! of order 16), high (3000: order 64), extra high (4000: orders 256 and 32) and insane (5000: orders 1280, 256 and
//! 16) —, 8-, 16- and 24-bit samples, mono and stereo, frames of silence and pseudo-stereo frames (one channel
//! coded, both the same). The range coder's model of 3.99 and later and the earlier one of 3.95 to 3.98, the NN
//! filters' adaptation before and after 3.98, the single header of the files before 3.98. Every frame's CRC (the
//! CRC-32 of its samples as a WAVE file holds them) is checked: a damaged frame is [`Error::Invalid`], never wrong
//! samples.
//!
//! **What is not.** Versions before 3.95 (3950, from 2002: 3.93 and before predicted differently, and before 3.90
//! coded their values with bit fields rather than a range coder; they are [`Error::Unsupported`]); 32-bit samples
//! and more than two channels (which only the newest Monkey's Audio encoders can write; [`Error::Unsupported`]); a
//! whole file's MD5 (a demuxer's to check, from the file's descriptor).
//!
//! **How it is tested.** No Monkey's Audio encoder is installed here (nor downloaded), so the tests carry one of their
//! own, each stage the inverse of the decoder's (the predictor, the NN filters, the range coder, the frames' CRC,
//! the descriptor, header and seek table): every file it writes is decoded by ffmpeg — an independent decoder —
//! with its CRC check on, and must give back the source PCM bit for bit (so the files are real APE files); then
//! this decoder must give the same samples. Every version from 3950 to 3990, every level, 8, 16 and 24 bits, mono
//! and stereo, signals like music, white noise at full scale, silence, the extremes, frames of many sizes and a short
//! last frame, silent and pseudo-stereo frames among the others. Without ffmpeg the tests pass with a note. Damaged
//! frames (every truncation, flipped bits, random bytes) are errors, never panics.

// Codec code follows the format's indexed notation.
#![allow(clippy::needless_range_loop)]

mod crc;
mod decoder;
mod entropy;
mod filter;
mod header;
mod predictor;

pub use decoder::ApeDecoder;
pub use header::ApeHeader;

/// Why a frame (or a header) could not be decoded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The data ends before the frame (or header) does.
    Truncated,
    /// The data breaks the format's rules, or the frame's CRC doesn't match.
    Invalid(&'static str),
    /// A version or feature this decoder does not decode.
    Unsupported(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Truncated => f.write_str("truncated Monkey's Audio data"),
            Error::Invalid(what) => write!(f, "invalid Monkey's Audio data: {what}"),
            Error::Unsupported(what) => write!(f, "unsupported Monkey's Audio data: {what}"),
        }
    }
}

impl std::error::Error for Error {}
