//! (stage 21) KompozR's ALAC decoder (kompoz-alac: Apple Lossless, 16 to 32 bits, 1 to 8 channels) as a codec
//! library of the media engine: linked into a program (the umbrella's `media-codecs-alac`, or this crate added and
//! anchored with [`link_codecs!`](kompoz_media_codec::link_codecs)), its players decode ALAC themselves where the
//! platform doesn't (or reads no container of the file: CAF, Matroska), one frame a packet, from the stream's magic
//! cookie (MP4's `alac` atom, CAF's `kuki` chunk, Matroska's `CodecPrivate`).

use kompoz_media_codec::{CodecLibrary, SoundCodec, SoundDecoder};

kompoz_media_codec::codec_library!(CodecLibrary {
    name: "alac",
    sound: |c| c == SoundCodec::Alac,
    sound_decoder: decoder,
    ..CodecLibrary::NONE
});

/// Registers this library explicitly ([`kompoz_media_codec::add`]): where the program has no linked section.
pub fn register() {
    kompoz_media_codec::add(&KOMPOZ_CODECS);
}

struct Alac(kompoz_alac::AlacDecoder);

fn decoder(_: SoundCodec, config: &[u8], _: u32, _: usize) -> Result<Box<dyn SoundDecoder>, String> {
    let config = kompoz_alac::AlacConfig::parse(config).map_err(|e| format!("ALAC magic cookie: {e}"))?;
    Ok(Box::new(Alac(kompoz_alac::AlacDecoder::new(&config))))
}

impl SoundDecoder for Alac {
    fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<usize, String> {
        self.0.decode(packet, out).map_err(|e| e.to_string())
    }

    fn reset(&mut self) {
        self.0.reset();
    }

    fn format(&self) -> (u32, usize) {
        (self.0.sample_rate(), self.0.channels())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cookie of 16-bit stereo at 44.1 kHz, frames of 4096.
    fn cookie() -> Vec<u8> {
        let mut c = 4096u32.to_be_bytes().to_vec();
        c.extend([0, 16, 40, 10, 14, 2]);
        c.extend(255u16.to_be_bytes());
        c.extend(0u32.to_be_bytes());
        c.extend(0u32.to_be_bytes());
        c.extend(44_100u32.to_be_bytes());
        c
    }

    /// The library is the program's once linked: ALAC decoded from its cookie, nothing else.
    #[test]
    fn the_linked_library_decodes_alac() {
        assert!(SoundCodec::Alac.decodes() && !SoundCodec::Flac.decodes());
        let d = kompoz_media_codec::sound_decoder(SoundCodec::Alac, &cookie(), 0, 0).expect("ALAC");
        assert_eq!((d.format(), d.takes_bytes()), ((44_100, 2), false));
        assert!(kompoz_media_codec::sound_decoder(SoundCodec::Alac, b"nothing", 0, 0).is_err());
    }
}
