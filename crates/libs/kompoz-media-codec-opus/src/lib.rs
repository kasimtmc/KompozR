//! (stage 20) KompozR's Opus decoder (kompoz-opus) as a codec library of the media engine: linked into a program (the
//! umbrella's `media-codecs-opus`, or this crate added and anchored with
//! [`link_codecs!`](kompoz_media_codec::link_codecs)), its players decode Opus themselves where the platform doesn't
//! (or reads no container of the media), a lost packet concealed. (Ogg's Opus packet lengths are read by the engine
//! from their TOC: no decoder needed.)

use kompoz_media_codec::{CodecLibrary, SoundCodec, SoundDecoder};

kompoz_media_codec::codec_library!(CodecLibrary {
    name: "opus",
    sound: |c| c == SoundCodec::Opus,
    sound_decoder: decoder,
    ..CodecLibrary::NONE
});

/// Registers this library explicitly ([`kompoz_media_codec::add`]): where the program has no linked section.
pub fn register() {
    kompoz_media_codec::add(&KOMPOZ_CODECS);
}

struct Opus(kompoz_opus::OpusDecoder);

/// A decoder of a stream whose `OpusHead` is `config`.
fn decoder(_: SoundCodec, config: &[u8], _: u32, _: usize) -> Result<Box<dyn SoundDecoder>, String> {
    let head = kompoz_opus::OpusHead::parse(config).map_err(|e| format!("Opus header: {e}"))?;
    Ok(Box::new(Opus(kompoz_opus::OpusDecoder::new(&head).map_err(|e| format!("Opus: {e}"))?)))
}

impl SoundDecoder for Opus {
    fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<usize, String> {
        self.0.decode(packet, out).map_err(|e| e.to_string())
    }

    fn conceal(&mut self, frames: usize, out: &mut Vec<f32>) -> Option<usize> {
        self.0.conceal(frames, out).ok()
    }

    fn reset(&mut self) {
        self.0.reset();
    }

    // (Opus is decoded at 48 kHz, whatever rate the stream was made from)
    fn format(&self) -> (u32, usize) {
        (48_000, self.0.channels())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The library is the program's once linked: Opus decoded at 48 kHz, a lost packet concealed; nothing else.
    #[test]
    fn the_linked_library_decodes_opus() {
        assert!(SoundCodec::Opus.decodes() && !SoundCodec::Vorbis.decodes());
        let mut head = b"OpusHead\x01\x02".to_vec();
        head.extend(0u16.to_le_bytes());
        head.extend(44_100u32.to_le_bytes());
        head.extend([0, 0, 0]);
        let mut d = kompoz_media_codec::sound_decoder(SoundCodec::Opus, &head, 44_100, 2).expect("Opus");
        assert_eq!(d.format(), (48_000, 2));
        let mut out = Vec::new();
        assert_eq!(d.conceal(960, &mut out), Some(960));
        assert_eq!(out.len(), 960 * 2);
        assert!(kompoz_media_codec::sound_decoder(SoundCodec::Opus, b"nothing", 48_000, 2).is_err());
    }
}
