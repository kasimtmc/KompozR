//! KompozR's own WavPack decoder, written in Rust from the format's description (WavPack 4 and 5 blocks), with no C
//! code and no other decoder's source in it (its fixed-point logarithm tables computed from their formulas, a test
//! holding them to it). It is what KompozR's media engine decodes WavPack with on every platform.
//!
//! - [`WavPackDecoder`]: one packet — the blocks of one sample range, from its initial block to its final one, each
//!   with its 32-byte header — in, its samples out, interleaved in the channel mask's order (WAVE's), as `f32` or as
//!   the exact integers. Lossless blocks of every mode (`-f`, `-h`, `-hh`, `-x1` to `-x6`: every decorrelation
//!   term — 1 to 8, 17 and 18, and the cross-channel -1 to -3 —, their weights and saved samples, joint stereo,
//!   "false stereo" blocks whose two channels are one), 8, 16, 24 and 32-bit integers (bits always zero shifted
//!   out; WavPack's 32-bit extension: its sent, zero, one and duplicated bits, the extended bitstream), 32-bit
//!   floats (their exponents, shifted and sent bits, zeros and exceptions), 1 to 4096 channels in blocks of one or
//!   two, any sample rate (the 15 the flags name, and `ID_SAMPLE_RATE`'s). Hybrid blocks — a `.wv` file made with
//!   `-b` — are decoded as WavPack decodes them without their correction file: each residual to within its error
//!   limit, which follows the stream's bitrate (and the signal's level with `HYBRID_BITRATE`, balanced between the
//!   channels with `HYBRID_BALANCE`), the result clipped to its width. Each block's checksum of its samples (and of
//!   its extended samples) is checked, and WavPack 5's checksum of the block's bytes where it has one: a damaged
//!   block is [`Error::Invalid`], never wrong samples.
//! - [`BlockHeader`]: a block's header on its own, for demuxers finding blocks in a `.wv` file (or rebuilding them
//!   from Matroska's); [`stream_info`]: what a packet says of its stream (rate, channels and their mask, bits,
//!   kind, length).
//!
//! Not decoded: a hybrid stream's correction file (`.wvc`: the residuals' remainders that make it lossless) — a
//! hybrid `.wv` plays as its lossy part, as it does wherever the `.wvc` isn't beside it —, and WavPack 5's DSD
//! blocks (`DSD_FLAG`: [`Error::Unsupported`]); WavPack 3 and older (before blocks were `wvpk` chunks) aren't
//! WavPack 4's format at all.
//!
//! The output is bit-exact with libwavpack's. The tests (which make their streams at test time with the installed
//! tools, and pass with a note without them) compare every sample with `wvunpack`'s decode and, for lossless
//! streams, with the source, for streams made by
//! - libwavpack's `wavpack`: `-f`, the default, `-h`, `-hh`, `-x1` to `-x6`, `-j0` and `-j1`, block sizes (and
//!   `--merge-blocks`), 8, 16, 24 and 32-bit integers (32-bit at full width and with zero, one and duplicated low
//!   bits), 32-bit floats, 1 to 8 channels with their masks, rates the flags name and others; hybrid at 2.5, 3, 4,
//!   8 and 24 bits a sample and at kilobits a second, with `-c` (its `.wvc` set aside), noise shaping (`-s`,
//!   `--use-dns`) and `-x`;
//! - ffmpeg's WavPack encoder, at its compression levels.
//!
//! Damaged blocks (every truncation, flipped bits, random bytes behind valid headers) are errors, never panics.
//! Decoding runs about 350 times faster than real time for CD audio on one core of a desktop CPU, 60 to 80 times for
//! 24-bit high-resolution and 5.1 streams of `-hh` (a release build; `tests/speed.rs` prints the factor).
//!
//! One known difference from libwavpack: a hybrid `.wv` made with `-c` and decoded without its `.wvc` can have a
//! block where libwavpack's decode differs from what the encoder reconstructed (`wvunpack` reports a checksum error
//! there); ours gives the encoder's reconstruction, which the block's checksum confirms.

// Codec code follows the format's indexed notation.
#![allow(clippy::needless_range_loop)]

mod bits;
mod block;
mod decoder;
mod header;
mod tables;
mod words;

pub use decoder::{StreamInfo, WavPackDecoder, stream_info};
pub use header::BlockHeader;

/// Why a packet could not be decoded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The data ends before the packet (or a block) does.
    Truncated,
    /// The data breaks the format's rules, or a checksum doesn't match.
    Invalid(&'static str),
    /// A feature this decoder does not decode (DSD blocks, another stream version).
    Unsupported(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Truncated => f.write_str("truncated WavPack data"),
            Error::Invalid(what) => write!(f, "invalid WavPack data: {what}"),
            Error::Unsupported(what) => write!(f, "unsupported WavPack data: {what}"),
        }
    }
}

impl std::error::Error for Error {}
