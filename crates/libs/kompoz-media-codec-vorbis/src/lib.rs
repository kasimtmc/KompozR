//! (stage 20) KompozR's Vorbis decoder (kompoz-vorbis) as a codec library of the media engine: linked into a program
//! (the umbrella's `media-codecs-vorbis`, or this crate added and anchored with
//! [`link_codecs!`](kompoz_media_codec::link_codecs)), its players decode Vorbis themselves where the platform
//! doesn't (or reads no container of the media), and Ogg's Vorbis packets are timed from their block sizes.

use kompoz_media_codec::{CodecLibrary, PacketLengths, SoundCodec, SoundDecoder};
use std::sync::Arc;

kompoz_media_codec::codec_library!(CodecLibrary {
    name: "vorbis",
    sound: |c| c == SoundCodec::Vorbis,
    sound_decoder: decoder,
    packet_lengths: lengths,
    ..CodecLibrary::NONE
});

/// Registers this library explicitly ([`kompoz_media_codec::add`]): where the program has no linked section.
pub fn register() {
    kompoz_media_codec::add(&KOMPOZ_CODECS);
}

struct Vorbis(kompoz_vorbis::VorbisDecoder);

/// A decoder of a stream whose three headers are `config`, Xiph-laced.
fn decoder(_: SoundCodec, config: &[u8], _: u32, _: usize) -> Result<Box<dyn SoundDecoder>, String> {
    let decoder = kompoz_vorbis::VorbisDecoder::from_xiph_laced(config).map_err(|e| format!("Vorbis headers: {e}"))?;
    Ok(Box::new(Vorbis(decoder)))
}

impl SoundDecoder for Vorbis {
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

/// Vorbis's packet lengths: a packet's samples are a quarter of its block and a quarter of the one before
/// (`previous/4 + this/4`), the block sizes read from the packets' modes (the stream's setup header's).
struct Lengths {
    headers: Arc<kompoz_vorbis::VorbisDecoder>,
    last_block: Option<usize>,
}

fn lengths(_: SoundCodec, config: &[u8]) -> Option<Box<dyn PacketLengths>> {
    let headers = kompoz_vorbis::VorbisDecoder::from_xiph_laced(config).ok()?;
    Some(Box::new(Lengths { headers: Arc::new(headers), last_block: None }))
}

impl PacketLengths for Lengths {
    fn length(&mut self, packet: &[u8]) -> Option<i64> {
        let this = self.headers.packet_block_size(packet)?;
        let previous = self.last_block.replace(this);
        previous.map(|p| (p / 4 + this / 4) as i64)
    }

    fn reset(&mut self) {
        self.last_block = None;
    }

    fn fresh(&self) -> Box<dyn PacketLengths> {
        Box::new(Lengths { headers: self.headers.clone(), last_block: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The library is the program's once linked: Vorbis decoded and timed, nothing else; a stream without its
    /// headers refused.
    #[test]
    fn the_linked_library_decodes_vorbis() {
        assert!(SoundCodec::Vorbis.decodes() && !SoundCodec::Flac.decodes());
        let missing = kompoz_media_codec::sound_decoder(SoundCodec::Vorbis, b"\x02", 44_100, 2);
        assert!(missing.err().is_some_and(|e| e.starts_with("Vorbis headers")));
        assert!(kompoz_media_codec::packet_lengths(SoundCodec::Vorbis, b"\x02").is_none());
    }
}
