//! KompozR's own ALAC (Apple Lossless Audio Codec) decoder, written in Rust from the format's open description
//! (Apple's ALAC specification of 2011: the magic cookie, the frame's elements, the adaptive Golomb-Rice coder and
//! the adaptive predictor), with no C code. It is what KompozR's media engine decodes ALAC with where the platform
//! doesn't (or reads no container of the file).
//!
//! - [`AlacConfig`]: the stream's magic cookie (`ALACSpecificConfig`) as MP4's `alac` atom, CAF's `kuki` chunk,
//!   QuickTime's `wave`-wrapped atoms or Matroska's `CodecPrivate` hold it.
//! - [`AlacDecoder`]: one packet (one ALAC frame) in, its samples out, as `f32` or as the exact integers, in WAVE's
//!   order of channels. Every bit depth ALAC has (16, 20, 24 and 32), 1 to 8 channels (ALAC's own layouts: mono,
//!   stereo, 3.0, 4.0, 5.0, 5.1, 6.1 and 7.1, its centre-first order turned into WAVE's: FL FR FC LFE BL BR, then
//!   6.1's BC and 7.1's FLC FRC), every element (SCE, CPE and LFE decoded, DSE and FIL passed over, END), partial
//!   frames (fewer samples than the cookie's frame length), escape (uncompressed) elements, the shifted-out low
//!   bytes of 24- and 32-bit streams, mid-side unmixing, the adaptive Golomb-Rice coder with its runs of zeros, and
//!   the adaptive predictor of 1 to 30 coefficients (31: the first-order one; mode 15's two passes). CCE and PCE
//!   elements (which no ALAC encoder writes) are [`Error::Unsupported`].
//!
//! The output is bit-exact with ffmpeg's decoder (and the source). The tests (which make their streams at test time
//! with the installed ffmpeg, and pass with a note without it) compare every sample with the source and with
//! ffmpeg's decode, for streams made by
//! - ffmpeg's ALAC encoder into MP4 (M4A) and CAF: 16 and 24 bits, mono, stereo and 3.0 to 7.1, compression levels
//!   0 to 2, prediction orders 1 to 30, frame sizes from 16 to 16384 samples (and a last, partial frame), rates
//!   from 8 kHz to 384 kHz, music, noise, silence and full-scale extremes;
//! - the tests' own small encoder (into CAF, decoded by ffmpeg too), for what ffmpeg's doesn't write: 20 and 32
//!   bits, escape elements of every depth, shifted-out bytes, mid-side weights, the first-order predictor and mode
//!   15, DSE and FIL elements.
//!
//! Damaged packets (every truncation, flipped bits, random bytes) are errors or samples, never panics, and nothing
//! the stream says allocates more than its cookie's frame length of every channel. On one core of a desktop CPU it
//! decodes CD audio about 400 times faster than real time, 24-bit 96 kHz stereo about 150 times and 24-bit 48 kHz
//! 7.1 about 80 times (a release build; `tests/speed.rs` prints the factor), allocating nothing once its buffers
//! have grown to the largest frame.

// Codec code follows the specification's indexed notation (loops over sample indices into several arrays at once).
#![allow(clippy::needless_range_loop)]

mod bits;
mod config;
mod decoder;
mod predictor;
mod rice;

pub use config::AlacConfig;
pub use decoder::AlacDecoder;

/// Why a packet (or a magic cookie) could not be decoded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The data ends before the frame (or cookie) does.
    Truncated,
    /// The data breaks the format's rules.
    Invalid(&'static str),
    /// A feature this decoder does not know (a cookie's other version, a CCE or PCE element).
    Unsupported(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Truncated => f.write_str("truncated ALAC data"),
            Error::Invalid(what) => write!(f, "invalid ALAC data: {what}"),
            Error::Unsupported(what) => write!(f, "unsupported ALAC data: {what}"),
        }
    }
}

impl std::error::Error for Error {}
