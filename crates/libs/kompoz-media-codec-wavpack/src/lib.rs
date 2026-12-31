//! (stage 21) KompozR's WavPack decoder (kompoz-wavpack: WavPack 4 and 5, lossless and hybrid, integers and
//! floats, 1 to 8 channels and more) as a codec library of the media engine: linked into a program (the umbrella's
//! `media-codecs-wavpack`, or this crate added and anchored with [`link_codecs!`](kompoz_media_codec::link_codecs)),
//! its players decode WavPack themselves on every platform (no platform has a decoder of it), a packet the blocks of
//! one sample range, each with its whole header (the engine's demuxer of `.wv` files gives them so), or —
//! Matroska's `A_WAVPACK4`, its `CodecPrivate` the stream's WavPack version — its blocks as Matroska stores them,
//! their headers stripped to the sample count and each block's flags, checksum (and size), made whole here. A hybrid
//! file plays as its lossy part (a `.wvc` correction file isn't read).

use kompoz_media_codec::{CodecLibrary, SoundCodec, SoundDecoder};

kompoz_media_codec::codec_library!(CodecLibrary {
    name: "wavpack",
    sound: |c| c == SoundCodec::WavPack,
    sound_decoder: decoder,
    ..CodecLibrary::NONE
});

/// Registers this library explicitly ([`kompoz_media_codec::add`]): where the program has no linked section.
pub fn register() {
    kompoz_media_codec::add(&KOMPOZ_CODECS);
}

/// The decoder, and the rate and channels the container said (what is known before the first packet).
struct WavPack {
    decoder: kompoz_wavpack::WavPackDecoder,
    rate: u32,
    channels: usize,
    /// Matroska's stream: its WavPack version (its blocks' headers are made whole with it), and the packet so made.
    matroska: Option<(u16, Vec<u8>)>,
}

// (no configuration from a `.wv` file: each block's header and sub-blocks say the stream's format; Matroska's
// `CodecPrivate`: the version, 2 bytes)
fn decoder(_: SoundCodec, config: &[u8], rate: u32, channels: usize) -> Result<Box<dyn SoundDecoder>, String> {
    let matroska = match config {
        [] => None,
        [a, b, ..] => Some((u16::from_le_bytes([*a, *b]), Vec::new())),
        _ => return Err("WavPack in Matroska: a CodecPrivate of one byte".into()),
    };
    Ok(Box::new(WavPack { decoder: kompoz_wavpack::WavPackDecoder::new(), rate, channels, matroska }))
}

/// Matroska's WavPack block (its sample count, then each block's flags and checksum, and its size where the block
/// is one of several: all but a lone block, initial and final at once) made whole: each block's 32-byte `wvpk`
/// header of `version`, its sample index 0 (the decoder reads none), its total unknown.
fn whole_blocks(version: u16, block: &[u8], out: &mut Vec<u8>) -> Result<(), String> {
    let short = || "WavPack in Matroska: a block ends early".to_string();
    let samples = block.get(..4).ok_or_else(short)?;
    let mut at = 4;
    out.clear();
    while at < block.len() {
        let flags = block.get(at..at + 4).ok_or_else(short)?;
        let crc = block.get(at + 4..at + 8).ok_or_else(short)?;
        at += 8;
        let lone = u32::from_le_bytes(flags.try_into().unwrap_or_default()) & 0x1800 == 0x1800;
        let size = if lone {
            block.len() - at
        } else {
            let size = block.get(at..at + 4).ok_or_else(short)?;
            at += 4;
            u32::from_le_bytes(size.try_into().unwrap_or_default()) as usize
        };
        let data = block.get(at..at.checked_add(size).ok_or_else(short)?).ok_or_else(short)?;
        at += size;
        let ck_size = u32::try_from(size + 24).map_err(|_| short())?;
        out.extend(b"wvpk");
        out.extend(ck_size.to_le_bytes());
        out.extend(version.to_le_bytes());
        out.extend([0, 0]);
        out.extend(u32::MAX.to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend(samples);
        out.extend(flags);
        out.extend(crc);
        out.extend(data);
    }
    Ok(())
}

impl SoundDecoder for WavPack {
    fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<usize, String> {
        let packet = match &mut self.matroska {
            Some((version, whole)) => {
                whole_blocks(*version, packet, whole)?;
                &whole[..]
            }
            None => packet,
        };
        let n = self.decoder.decode(packet, out).map_err(|e| e.to_string())?;
        if self.decoder.sample_rate() > 0 {
            (self.rate, self.channels) = (self.decoder.sample_rate(), self.decoder.channels());
        }
        Ok(n)
    }

    fn reset(&mut self) {
        self.decoder.reset();
    }

    fn format(&self) -> (u32, usize) {
        (self.rate, self.channels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The library is the program's once linked: WavPack decoded, its format the container's until a packet says
    /// its own; nothing else.
    #[test]
    fn the_linked_library_decodes_wavpack() {
        assert!(SoundCodec::WavPack.decodes() && !SoundCodec::Ape.decodes());
        let mut d = kompoz_media_codec::sound_decoder(SoundCodec::WavPack, &[], 48_000, 2).expect("WavPack");
        assert_eq!((d.format(), d.takes_bytes()), ((48_000, 2), false));
        let mut out = Vec::new();
        assert!(d.decode(b"wvpk nothing", &mut out).is_err());
        // (Matroska's: a lone block's header made whole; a short one an error)
        let mut whole = Vec::new();
        let block = [&7u32.to_le_bytes()[..], &0x1800u32.to_le_bytes(), &[1, 2, 3, 4], &[9; 6]].concat();
        whole_blocks(0x410, &block, &mut whole).unwrap();
        assert_eq!(whole.len(), 32 + 6);
        assert_eq!(
            (&whole[..4], &whole[4..8], &whole[20..24]),
            (&b"wvpk"[..], &30u32.to_le_bytes()[..], &7u32.to_le_bytes()[..])
        );
        assert!(whole_blocks(0x410, &block[..10], &mut whole).is_err());
        assert!(kompoz_media_codec::sound_decoder(SoundCodec::WavPack, &[0x10], 48_000, 2).is_err());
    }
}
