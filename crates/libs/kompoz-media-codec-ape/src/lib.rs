//! (stage 21) KompozR's Monkey's Audio decoder (kompoz-ape: versions 3.95 to 3.99, every compression level, 8, 16
//! and 24 bits) as a codec library of the media engine: linked into a program (the umbrella's `media-codecs-ape`, or
//! this crate added and anchored with [`link_codecs!`](kompoz_media_codec::link_codecs)), its players decode APE
//! themselves on every platform (no platform has a decoder of it), its configuration the file's descriptor and
//! header (from its `MAC `), a packet a frame as the engine's demuxer frames it.

use kompoz_media_codec::{CodecLibrary, SoundCodec, SoundDecoder};

kompoz_media_codec::codec_library!(CodecLibrary {
    name: "ape",
    sound: |c| c == SoundCodec::Ape,
    sound_decoder: decoder,
    ..CodecLibrary::NONE
});

/// Registers this library explicitly ([`kompoz_media_codec::add`]): where the program has no linked section.
pub fn register() {
    kompoz_media_codec::add(&KOMPOZ_CODECS);
}

struct Ape(kompoz_ape::ApeDecoder);

fn decoder(_: SoundCodec, config: &[u8], _: u32, _: usize) -> Result<Box<dyn SoundDecoder>, String> {
    let decoder = kompoz_ape::ApeDecoder::new(config).map_err(|e| format!("Monkey's Audio header: {e}"))?;
    Ok(Box::new(Ape(decoder)))
}

impl SoundDecoder for Ape {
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

    /// A 3.99 file's descriptor and header: 16-bit stereo at 44.1 kHz, compression 2000.
    fn config() -> Vec<u8> {
        let mut c = b"MAC ".to_vec();
        c.extend(3990u16.to_le_bytes());
        c.extend(0u16.to_le_bytes());
        c.extend(52u32.to_le_bytes()); // (the descriptor's bytes)
        c.extend(24u32.to_le_bytes()); // (the header's)
        c.extend([0; 4 * 4]); // (seek table, WAV header, frame data (low, high))
        c.extend([0; 4]); // (terminating data)
        c.extend([0; 16]); // (MD5)
        c.extend(2000u16.to_le_bytes());
        c.extend(0u16.to_le_bytes());
        c.extend(73_728u32.to_le_bytes());
        c.extend(100u32.to_le_bytes());
        c.extend(1u32.to_le_bytes());
        c.extend(16u16.to_le_bytes());
        c.extend(2u16.to_le_bytes());
        c.extend(44_100u32.to_le_bytes());
        c
    }

    /// The library is the program's once linked: APE decoded from its header, nothing else.
    #[test]
    fn the_linked_library_decodes_ape() {
        assert!(SoundCodec::Ape.decodes() && !SoundCodec::Alac.decodes());
        let d = kompoz_media_codec::sound_decoder(SoundCodec::Ape, &config(), 0, 0).expect("APE");
        assert_eq!((d.format(), d.takes_bytes()), ((44_100, 2), false));
        assert!(kompoz_media_codec::sound_decoder(SoundCodec::Ape, b"nothing", 0, 0).is_err());
    }
}
