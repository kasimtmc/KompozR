//! (stage 20) KompozR's FLAC decoder (kompoz-flac) as a codec library of the media engine: linked into a program (the
//! umbrella's `media-codecs-flac`, or this crate added and anchored with
//! [`link_codecs!`](kompoz_media_codec::link_codecs)), its players decode FLAC themselves where the platform doesn't
//! (or reads no container of the media) — framed packets, or (stage 18) a stream's bytes as a platform hands them
//! over —, and Ogg's FLAC packets are timed from their frames' headers.

use kompoz_media_codec::{CodecLibrary, PacketLengths, SoundCodec, SoundDecoder};

kompoz_media_codec::codec_library!(CodecLibrary {
    name: "flac",
    sound: |c| c == SoundCodec::Flac,
    sound_decoder: decoder,
    sound_stream: stream,
    packet_lengths: lengths,
    ..CodecLibrary::NONE
});

/// Registers this library explicitly ([`kompoz_media_codec::add`]): where the program has no linked section.
pub fn register() {
    kompoz_media_codec::add(&KOMPOZ_CODECS);
}

/// The stream's STREAMINFO from its configuration (`fLaC` and its metadata blocks).
fn stream_info(config: &[u8]) -> Result<kompoz_flac::StreamInfo, String> {
    let (meta, _) = kompoz_flac::Metadata::parse_native(config).map_err(|e| format!("FLAC metadata: {e}"))?;
    Ok(meta.stream_info)
}

struct Flac(kompoz_flac::FlacDecoder);

fn decoder(_: SoundCodec, config: &[u8], _: u32, _: usize) -> Result<Box<dyn SoundDecoder>, String> {
    Ok(Box::new(Flac(kompoz_flac::FlacDecoder::new(&stream_info(config)?))))
}

impl SoundDecoder for Flac {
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

/// (stage 18) A FLAC stream read from its bytes as a platform hands them over without framing them (Windows' FLAC
/// source gives the file's bytes in pieces of its own size, its metadata blocks first): the bytes kept until a whole
/// frame is there, each frame then decoded. The stream's own STREAMINFO is read where its `fLaC` comes; the one the
/// decoder was made with (of the type's rate, channels and bits) serves until then.
struct FlacStream {
    decoder: kompoz_flac::FlacDecoder,
    /// The bytes not decoded yet.
    held: Vec<u8>,
    /// Past the metadata blocks (or none were there).
    framed: bool,
    /// The bytes taken in since a frame was last decoded (those passed over looking for one, and those held).
    since_frame: usize,
}

fn stream(_: SoundCodec, config: &[u8], _: u32, _: usize) -> Option<Result<Box<dyn SoundDecoder>, String>> {
    Some(stream_info(config).map(|info| {
        let decoder = kompoz_flac::FlacDecoder::new(&info);
        Box::new(FlacStream { decoder, held: Vec::new(), framed: false, since_frame: 0 }) as Box<dyn SoundDecoder>
    }))
}

impl FlacStream {
    /// How many bytes may come without a frame in them before the stream is taken as no FLAC (a damaged one): RFC
    /// 9639's largest frame and some.
    const MAX_WITHOUT_FRAME: usize = 4 << 20;
}

impl SoundDecoder for FlacStream {
    /// `bytes` taken in; every whole frame decoded into `out`; the sample frames decoded.
    fn decode(&mut self, bytes: &[u8], out: &mut Vec<f32>) -> Result<usize, String> {
        self.held.extend_from_slice(bytes);
        self.since_frame += bytes.len();
        if !self.framed {
            if self.held.len() >= 4 && self.held[..4] != *b"fLaC" {
                self.framed = true;
            } else {
                match kompoz_flac::Metadata::parse_native(&self.held) {
                    Ok((meta, used)) => {
                        self.decoder = kompoz_flac::FlacDecoder::new(&meta.stream_info);
                        self.held.drain(..used);
                        self.framed = true;
                    }
                    Err(kompoz_flac::Error::Truncated) => return Ok(0),
                    Err(e) => return Err(format!("FLAC metadata: {e}")),
                }
            }
        }
        let mut frames = 0;
        let mut at = 0;
        loop {
            // (a frame starts with its sync code: what comes before one isn't a frame's)
            let Some(start) = (at..self.held.len().saturating_sub(1))
                .find(|&i| self.held[i] == 0xFF && self.held[i + 1] & 0xFE == 0xF8)
            else {
                at = self.held.len().saturating_sub(1);
                break;
            };
            at = start;
            match self.decoder.frame_len(&self.held[at..]) {
                Ok(Some(len)) => {
                    frames += self.decoder.decode(&self.held[at..at + len], out).map_err(|e| e.to_string())?;
                    at += len;
                    self.since_frame = self.held.len() - at;
                }
                Ok(None) => break,
                // (a sync code that isn't a frame's: looked for again past it)
                Err(_) => at += 1,
            }
        }
        self.held.drain(..at);
        if self.since_frame > Self::MAX_WITHOUT_FRAME {
            // (what is held goes too: the next bytes start afresh, and the error is said once per 4 MB)
            self.held.clear();
            self.since_frame = 0;
            return Err("no FLAC frame in 4 MB".into());
        }
        Ok(frames)
    }

    /// After a seek: the bytes held belong to where the stream was.
    fn reset(&mut self) {
        self.held.clear();
        self.since_frame = 0;
        self.decoder.reset();
    }

    fn format(&self) -> (u32, usize) {
        (self.decoder.sample_rate(), self.decoder.channels())
    }

    fn takes_bytes(&self) -> bool {
        true
    }
}

/// FLAC's packet lengths: each frame's header says its block size (the stream's STREAMINFO where it refers to it).
struct Lengths(kompoz_flac::StreamInfo);

fn lengths(_: SoundCodec, config: &[u8]) -> Option<Box<dyn PacketLengths>> {
    Some(Box::new(Lengths(stream_info(config).ok()?)))
}

impl PacketLengths for Lengths {
    fn length(&mut self, packet: &[u8]) -> Option<i64> {
        kompoz_flac::FrameHeader::parse(packet, Some(&self.0)).map(|h| i64::from(h.block_size))
    }

    fn fresh(&self) -> Box<dyn PacketLengths> {
        Box::new(Lengths(self.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A configuration of a STREAMINFO of `rate`, `channels` and 16 bits.
    fn config(rate: u64, channels: u64) -> Vec<u8> {
        let mut c = b"fLaC\x80\x00\x00\x22".to_vec();
        c.extend(4096u16.to_be_bytes());
        c.extend(4096u16.to_be_bytes());
        c.extend([0; 6]);
        c.extend((rate << 44 | ((channels - 1) << 41) | (15 << 36)).to_be_bytes());
        c.extend([0; 16]);
        c
    }

    /// The library is the program's once linked: FLAC decoded framed and as bytes, timed; nothing else.
    #[test]
    fn the_linked_library_decodes_flac() {
        assert!(SoundCodec::Flac.decodes() && !SoundCodec::Opus.decodes());
        let framed = kompoz_media_codec::sound_decoder(SoundCodec::Flac, &config(44_100, 2), 0, 0).expect("FLAC");
        assert_eq!((framed.format(), framed.takes_bytes()), ((44_100, 2), false));
        let mut bytes = kompoz_media_codec::sound_stream(SoundCodec::Flac, &config(8_000, 1), 0, 0)
            .expect("a stream decoder")
            .expect("FLAC");
        assert!(bytes.takes_bytes());
        // (the stream's own metadata, then nothing whole yet)
        let mut out = Vec::new();
        assert_eq!(bytes.decode(&config(48_000, 2), &mut out), Ok(0));
        assert_eq!(bytes.format(), (48_000, 2));
        assert!(kompoz_media_codec::packet_lengths(SoundCodec::Flac, &config(44_100, 2)).is_some());
        assert!(kompoz_media_codec::sound_decoder(SoundCodec::Flac, b"nothing", 0, 0).is_err());
    }
}
