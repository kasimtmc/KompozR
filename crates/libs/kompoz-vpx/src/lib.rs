//! KompozR's own software decoders for VP8 and VP9, written in Rust from the formats' specifications (RFC 6386
//! for VP8; the VP9 Bitstream & Decoding Process Specification for VP9), with no C code and no other decoder's
//! source in them. They are what a player falls back on where the platform has no VP8/VP9 decoder of its own.
//!
//! - [`Vp8Decoder`]: every VP8 feature (key and inter frames, golden and alt-ref references with sign bias,
//!   segmentation, token partitions (their rows decoded on several threads at once), the normal and simple loop
//!   filters, all four versions' filters), its loop filter on threads beside the decoding. VP8's alpha is a second stream the container carries; decode it with
//!   a second decoder.
//! - [`Vp9Decoder`]: profiles 0 to 3 (8, 10 and 12 bits; 4:2:0, 4:2:2, 4:4:0, 4:4:4), every intra and inter mode,
//!   compound prediction, scaled references, segmentation, the loop filter, tiles (decoded on several threads, and
//!   with threads to spare, superblock rows reconstructed on several at once; the loop filter on threads too),
//!   show_existing_frame, superframes, frame size changes, lossless (WHT) frames.
//!
//! Both turn one compressed frame (a container's packet) into at most one shown [`Frame`]: planar samples in one
//! shared buffer that a GPU video frame takes as they are (no conversion on the CPU).
//!
//! The output is bit-exact with libvpx's decoder: the tests decode streams made by libvpx's encoder through
//! ffmpeg and compare every frame's samples with libvpx's own decode.

// Codec code follows the specifications' indexed notation (loops over sample, block and coefficient indices into
// several arrays at once) and passes a block's many coordinates to its stages.
#![allow(clippy::needless_range_loop, clippy::too_many_arguments)]

mod bool_decoder;
mod frame;
pub mod ivf;
mod simd;
mod vp8;
mod vp9;
mod wavefront;
mod workers;

pub use frame::{ChromaSiting, ColorInfo, ColorSpace, Frame, FrameData, Plane, Rect, Subsampling};
pub use vp8::Vp8Decoder;
pub use vp9::Vp9Decoder;

/// Why a frame could not be decoded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The data ends before the frame does.
    Truncated,
    /// The data breaks the format's rules.
    Invalid(&'static str),
    /// A feature this decoder does not know (a reserved or experimental bitstream).
    Unsupported(&'static str),
    /// An inter frame came before any key frame (or after a reset): there is nothing to predict it from.
    MissingReference,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Truncated => f.write_str("truncated frame"),
            Error::Invalid(what) => write!(f, "invalid bitstream: {what}"),
            Error::Unsupported(what) => write!(f, "unsupported bitstream: {what}"),
            Error::MissingReference => f.write_str("no reference frame (an inter frame before a key frame)"),
        }
    }
}

impl std::error::Error for Error {}

/// A decoder's result for one compressed frame.
pub type Result<T> = std::result::Result<T, Error>;
