//! KompozR's own DSD to PCM conversion, in Rust, with no C code: what KompozR's media engine plays DSD (DSF and
//! DSDIFF files, SACD's 1-bit audio) with on every platform.
//!
//! [`DsdToPcm`] takes DSD's bits — bytes of eight, the earliest bit the most significant (DSDIFF's order;
//! [`reverse_bits`] turns DSF's, the least significant first, into it), interleaved byte by byte across 1 to 8
//! channels — at DSD64 to DSD512 of either family (2.8224, 5.6448, 11.2896 and 22.5792 MHz; 3.072 to 24.576 MHz),
//! and gives PCM as `f32` at one of two rates ([`PcmRate`]): four times the family's base rate (176.4 or 192 kHz,
//! the default) or twice it (88.2 or 96 kHz).
//!
//! **The filter.** A linear-phase multistage FIR decimator, every stage a lowpass designed by the window method
//! with a Kaiser window (Kaiser's formulas for its length and β) for a stopband 120 dB down and a passband ripple
//! as small (10^-6), computed in `f64` when the converter is made, its gain at 0 Hz exactly 1:
//!
//! 1. on the bits, an FIR decimating by 8 (an output a byte), applied through tables of a byte's eight taps (one
//!    lookup and add a byte of history: DSD64's 96 taps are 12 lookups an output);
//! 2. then FIRs halving the rate, down to the output's;
//! 3. the last one flat to the passband's edge — 40 kHz for 176.4 / 192 kHz, 30 kHz for 88.2 / 96 kHz — and 120 dB
//!    down from 68 kHz (176.4 / 192) or from the output's Nyquist frequency (88.2 / 96: nothing folds at all);
//!    every stage before it 120 dB down wherever its output would fold into what the later stages keep.
//!
//! So the PCM is flat (within 0.001 dB) to 40 or 30 kHz, and what DSD's noise shaping pushes above it (the 1-bit
//! signal's noise, rising past 25 kHz to nearly full scale near 1 MHz) is gone: 120 dB down from 68 kHz on, and
//! nothing of it folded into the audio. [`DsdToPcm::stage_taps`] says each stage's length (DSD64 to 176.4 kHz:
//! 96 taps on the bits, 100 at 352.8 kHz), [`DsdToPcm::response_db`] the whole conversion's response, and
//! [`DsdToPcm::delay_frames`] its delay (0.2 to 0.35 ms: linear phase, the same at every frequency; not
//! compensated). The 1-bit signal's full scale is the PCM's (a bit of 1 is +1.0): SACD's reference level, 50 %
//! modulation, is −6 dBFS, which leaves the 6 dB above it that SACD allows headroom, nothing clipped.
//!
//! The tests convert DSF and DSDIFF files made at test time by this machine's SoX (its `sdm` modulator; they pass
//! with a note without it): a tone comes out at its level within 0.01 dB, the audio band's noise and distortion
//! at the modulator's own floor (100 dB below it at DSD64, 124 dB at DSD128; ffmpeg's conversion of the same files:
//! 100 and 115 dB), and DSF's and DSDIFF's of the same signal the same PCM. On one core of a desktop CPU a release
//! build converts stereo DSD64 about 75 times faster than real time and DSD128 about 45 times (`tests/speed.rs`
//! prints the factor), allocating nothing once its buffers have grown to the largest piece.

mod convert;
mod filter;

pub use convert::DsdToPcm;

/// The PCM rate DSD is converted to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PcmRate {
    /// Four times the DSD family's base rate: 176.4 kHz (DSD of 44.1 kHz's multiples) or 192 kHz (of 48 kHz's).
    /// Flat to 40 kHz.
    #[default]
    High,
    /// Twice the base rate: 88.2 or 96 kHz. Flat to 30 kHz.
    Standard,
}

/// Why a converter can't be made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// A rate or channel count this doesn't convert.
    Unsupported(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unsupported(what) => write!(f, "unsupported DSD: only {what}"),
        }
    }
}

impl std::error::Error for Error {}

/// Each byte's bits reversed: DSF's order (the earliest bit the least significant) to DSDIFF's, and back.
pub fn reverse_bits(bytes: &mut [u8]) {
    for b in bytes {
        *b = b.reverse_bits();
    }
}
