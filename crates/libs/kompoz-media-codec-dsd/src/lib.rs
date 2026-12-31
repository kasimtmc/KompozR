//! (stage 21) KompozR's DSD to PCM conversion (kompoz-dsd: DSD64 to DSD512, a linear-phase multistage FIR filter
//! flat to 40 kHz, 120 dB down from 68 kHz) as a codec library of the media engine: linked into a program (the
//! umbrella's `media-codecs-dsd`, or this crate added and anchored with
//! [`link_codecs!`](kompoz_media_codec::link_codecs)), its players play DSD (DSF and DSDIFF files, read by the
//! engine's demuxers) on every platform as PCM: at 176.4 kHz (192 kHz for DSD of 48 kHz's multiples), or — with
//! [`set_pcm_rate`] — 88.2 / 96 kHz, flat to 30 kHz. The DSD's full scale is the PCM's: SACD's 0 dB is −6 dBFS.

use kompoz_media_codec::{CodecLibrary, SoundCodec, SoundDecoder};
use std::sync::atomic::{AtomicBool, Ordering};

/// The PCM rates DSD is converted to (kompoz-dsd's).
pub use kompoz_dsd::PcmRate;

kompoz_media_codec::codec_library!(CodecLibrary {
    name: "dsd",
    sound: |c| c == SoundCodec::Dsd,
    sound_decoder: decoder,
    ..CodecLibrary::NONE
});

/// Registers this library explicitly ([`kompoz_media_codec::add`]): where the program has no linked section.
pub fn register() {
    kompoz_media_codec::add(&KOMPOZ_CODECS);
}

/// Whether DSD is converted to the lower rate ([`PcmRate::Standard`]).
static STANDARD: AtomicBool = AtomicBool::new(false);

/// The PCM rate the DSD streams opened from now on are converted to ([`PcmRate::High`] unless set: 176.4 or 192
/// kHz). Any thread.
pub fn set_pcm_rate(rate: PcmRate) {
    STANDARD.store(rate == PcmRate::Standard, Ordering::Relaxed);
}

/// The PCM rate DSD streams are converted to.
pub fn pcm_rate() -> PcmRate {
    if STANDARD.load(Ordering::Relaxed) { PcmRate::Standard } else { PcmRate::High }
}

struct Dsd(kompoz_dsd::DsdToPcm);

// (no configuration: the container's rate, the bits', and its channels)
fn decoder(_: SoundCodec, _: &[u8], rate: u32, channels: usize) -> Result<Box<dyn SoundDecoder>, String> {
    let converter = kompoz_dsd::DsdToPcm::new(rate, channels, pcm_rate()).map_err(|e| e.to_string())?;
    Ok(Box::new(Dsd(converter)))
}

impl SoundDecoder for Dsd {
    fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<usize, String> {
        Ok(self.0.convert(packet, out))
    }

    fn reset(&mut self) {
        self.0.reset();
    }

    fn format(&self) -> (u32, usize) {
        (self.0.pcm_rate(), self.0.channels())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The library is the program's once linked: DSD converted at the rate set, a rate it doesn't convert an error.
    #[test]
    fn the_linked_library_converts_dsd() {
        assert!(SoundCodec::Dsd.decodes() && !SoundCodec::WavPack.decodes());
        let mut d = kompoz_media_codec::sound_decoder(SoundCodec::Dsd, &[], 2_822_400, 2).expect("DSD64");
        assert_eq!((d.format(), d.takes_bytes()), ((176_400, 2), false));
        let mut out = Vec::new();
        // (DSD64 to 176.4 kHz: a frame every two bytes of a channel)
        assert_eq!(d.decode(&[0x69; 64], &mut out), Ok(16));
        set_pcm_rate(PcmRate::Standard);
        let d = kompoz_media_codec::sound_decoder(SoundCodec::Dsd, &[], 6_144_000, 1).expect("DSD128 of 48 kHz");
        assert_eq!(d.format(), (96_000, 1));
        set_pcm_rate(PcmRate::High);
        assert!(kompoz_media_codec::sound_decoder(SoundCodec::Dsd, &[], 44_100, 2).is_err());
    }
}
