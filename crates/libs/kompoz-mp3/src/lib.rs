//! KompozR's own MPEG audio decoder, written in Rust from the standards (ISO/IEC 11172-3, MPEG-1 audio, and
//! ISO/IEC 13818-3, MPEG-2's lower sampling frequencies; their patents have expired), with no C code and no other
//! decoder's source in it. It is what a player falls back on where the platform has no MP3 decoder of its own.
//!
//! [`Mp3Decoder`] decodes all three layers at every rate of MPEG-1 (32, 44.1, 48 kHz), MPEG-2 (16, 22.05,
//! 24 kHz) and MPEG-2.5 (8, 11.025, 12 kHz), in mono, stereo, joint stereo and dual channel:
//!
//! - Layer III (MP3): the side information, the bit reservoir across frames, MPEG-1's scalefactors with their
//!   selection information and MPEG-2's (with the intensity-coded right channel's own scheme), Huffman tables 0
//!   to 33 with linbits, requantization with preemphasis and subblock gains, long, short, mixed, start and stop
//!   blocks, mid/side and intensity stereo (MPEG-1's and MPEG-2's rules), alias reduction, the IMDCT with its four
//!   windows and overlap-add, frequency inversion and the polyphase synthesis filterbank.
//! - Layer II: the allocation tables by rate and bitrate (ISO/IEC 11172-3 Tables 3-B.2a to d, ISO/IEC 13818-3
//!   Table B.1), scalefactor selection, sample grouping and the joint stereo bound.
//! - Layer I.
//!
//! Free-format streams (a bitrate the header doesn't name) decode too: [`FrameHeader::free_format_len`] finds a
//! free-format frame's length. Frames with a CRC have it checked: a frame whose CRC doesn't match decodes to
//! silence (its spectrum taken as zero, so the previous frame's tail still fades out through the filterbank), and
//! for Layer III its main data still goes to the bit reservoir for the frames after it. [`VbrInfo`] reads the
//! Xing/Info (with LAME's extension: the encoder's delay and padding, for gapless playback) and VBRI headers.
//! Emphasis is not undone (as other decoders, mpg123 among them, leave it).
//!
//! The decoder works in 32-bit floats; its hot loops (the IMDCT and the filterbank's matrixing and windowing) are
//! written for the compiler to vectorize, with an AVX2 copy chosen at run time on x86-64. Decoding allocates
//! nothing once the output vector has grown to a frame's samples.
//!
//! The tests decode streams made at test time by the installed encoders (LAME for Layer III at every rate,
//! bitrate, VBR and ABR mode and channel mode, with CRCs and in free format; ffmpeg's and TwoLAME's Layer II
//! encoders; a Layer I encoder of the tests' own) and compare the samples with mpg123's decode of the same
//! streams (32-bit float output) by ISO/IEC 11172-4's criterion for a "full accuracy" decoder: the RMS of the
//! difference is below 2^-15 / sqrt(12) of full scale and no sample differs by more than 2^-14 (ours is typically
//! within 1e-7 RMS and 3e-6 at most). Intensity stereo and mixed blocks, which LAME doesn't make, are tested with
//! frames the tests build. Random, truncated and bit-flipped frames must return an error or decode, never panic.
//!
//! Where it comes from: the standards only. The tables are written in the standards' own form (the Huffman codes as
//! Table 3-B.7's `hcod` and `hlen`, the synthesis window as Table 3-B.3's decimals, the bands as Table 3-B.8's and
//! Table B.2's line numbers) and everything else (powers, IMDCT and DCT matrices, windows, the alias butterflies)
//! is computed at first use. MPEG-2.5, which no ISO standard defines, takes the bands its encoders lay (see
//! `layer3.rs`). mpg123 is only run by the tests, to compare its output; no code or table of it, of FFmpeg or of
//! another decoder is in this crate.
//!
//! Where mpg123 departs from the standards, this decoder follows the standards: free-format Layer II at 44.1 and
//! 32 kHz takes allocation table B (mpg123 takes table A, and its output is noise; those streams are checked
//! against their source signal instead), and MPEG-2's intensity stereo takes `2^slen - 1` as a band's illegal
//! position (mpg123 takes 7, as MPEG-1 does; the built frames use 3-bit positions, where the two agree).

// Codec code follows the specification's indexed notation (loops over line, band and channel indices into several
// arrays at once).
#![allow(clippy::needless_range_loop, clippy::too_many_arguments)]

mod bits;
mod crc;
mod header;
mod huffman;
mod layer12;
mod layer3;
mod simd;
mod synth;
mod vbr;

pub use header::{FrameHeader, Mode, Version};
pub use vbr::VbrInfo;

use layer3::Layer3;
use synth::Synth;

/// Why a frame could not be decoded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The data ends before the frame does.
    Truncated,
    /// The data breaks the format's rules.
    Invalid(&'static str),
    /// A feature this decoder does not know.
    Unsupported(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Truncated => f.write_str("truncated frame"),
            Error::Invalid(what) => write!(f, "invalid bitstream: {what}"),
            Error::Unsupported(what) => write!(f, "unsupported bitstream: {what}"),
        }
    }
}

impl std::error::Error for Error {}

/// An MPEG audio decoder (Layers I, II and III; MPEG-1, MPEG-2 and MPEG-2.5): one frame in, PCM samples out.
pub struct Mp3Decoder {
    sample_rate: u32,
    channels: usize,
    synth: [Synth; 2],
    layer3: Box<Layer3>,
    /// Layers I and II's subband samples.
    slots: Box<layer12::Slots>,
}

impl Default for Mp3Decoder {
    fn default() -> Mp3Decoder {
        Mp3Decoder::new()
    }
}

impl Mp3Decoder {
    /// A decoder waiting for its first frame.
    pub fn new() -> Mp3Decoder {
        Mp3Decoder {
            sample_rate: 0,
            channels: 0,
            synth: [Synth::new(), Synth::new()],
            layer3: Box::new(Layer3::new()),
            slots: Box::new([[[0.0; 32]; 36]; 2]),
        }
    }

    /// The sampling rate of the last decoded frame, in Hz (0 before the first).
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The number of channels of the last decoded frame (0 before the first): 1, or 2 for stereo, joint stereo and
    /// dual channel (dual channel's two programs as left and right).
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Decodes one whole frame (its header first; for free format, `packet` is exactly the frame, otherwise bytes
    /// after the header's frame length are ignored), appending its samples to `out` interleaved (left, right),
    /// nominally in -1..1 and not clipped; returns the number of sample frames appended (384, 576 or 1152).
    ///
    /// A Layer III frame whose main data begins in frames the decoder hasn't seen (the first frames after
    /// [`Mp3Decoder::new`] or [`Mp3Decoder::reset`] in the middle of a stream) decodes to silence, without an
    /// error; so does a frame whose CRC doesn't match. A damaged frame returns an error and appends nothing.
    pub fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<usize, Error> {
        if packet.len() < 4 {
            return Err(Error::Truncated);
        }
        let h = FrameHeader::parse(packet).ok_or(Error::Invalid("no frame header"))?;
        let len = if h.frame_len == 0 { packet.len() } else { h.frame_len };
        let frame = packet.get(..len).ok_or(Error::Truncated)?;
        let nch = h.channels as usize;
        let start = out.len();
        out.resize(start + h.samples * nch, 0.0);
        let result = match h.layer {
            3 => self.layer3.decode(&h, frame, &mut self.synth, &mut out[start..]),
            layer => {
                let decoded = if layer == 1 {
                    layer12::decode_layer1(&h, frame, &mut self.slots)
                } else {
                    layer12::decode_layer2(&h, frame, &mut self.slots)
                };
                decoded.map(|crc_ok| {
                    let slots = h.samples / 32;
                    for ch in 0..nch {
                        let s = &mut self.slots[ch][..slots];
                        if !crc_ok {
                            s.iter_mut().for_each(|s| *s = [0.0; 32]);
                        }
                        self.synth[ch].run(s, &mut out[start + ch..], nch);
                    }
                })
            }
        };
        match result {
            Ok(()) => {
                self.sample_rate = h.sample_rate;
                self.channels = nch;
                Ok(h.samples)
            }
            Err(e) => {
                out.truncate(start);
                Err(e)
            }
        }
    }

    /// Forgets everything between frames (after a seek): the bit reservoir and the filterbanks' past samples.
    pub fn reset(&mut self) {
        self.layer3.reset();
        for s in &mut self.synth {
            s.reset();
        }
    }
}
