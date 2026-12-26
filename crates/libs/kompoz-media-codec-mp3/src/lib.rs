//! (stage 20) KompozR's MPEG audio decoder (kompoz-mp3: MPEG-1, MPEG-2 and MPEG-2.5 Layers I, II and III) as a codec
//! library of the media engine: linked into a program (the umbrella's `media-codecs-mp3`, or this crate added and
//! anchored with [`link_codecs!`](kompoz_media_codec::link_codecs)), its players decode MPEG audio themselves where
//! the platform doesn't (or reads no container of the media) — framed packets, or (stage 18) a stream's bytes as a
//! platform hands them over.

use kompoz_media_codec::{CodecLibrary, SoundCodec, SoundDecoder};

kompoz_media_codec::codec_library!(CodecLibrary {
    name: "mp3",
    sound: |c| matches!(c, SoundCodec::Mpeg { .. }),
    sound_decoder: decoder,
    sound_stream: stream,
    ..CodecLibrary::NONE
});

/// Registers this library explicitly ([`kompoz_media_codec::add`]): where the program has no linked section.
pub fn register() {
    kompoz_media_codec::add(&KOMPOZ_CODECS);
}

struct Mpeg(kompoz_mp3::Mp3Decoder);

// (no configuration: each frame's header says its layer, rate and channels)
fn decoder(_: SoundCodec, _: &[u8], _: u32, _: usize) -> Result<Box<dyn SoundDecoder>, String> {
    Ok(Box::new(Mpeg(kompoz_mp3::Mp3Decoder::new())))
}

impl SoundDecoder for Mpeg {
    fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<usize, String> {
        self.0.decode(packet, out).map_err(|e| e.to_string())
    }

    fn reset(&mut self) {
        self.0.reset();
    }

    // (its last frame's: 0 before the first)
    fn format(&self) -> (u32, usize) {
        (self.0.sample_rate(), self.0.channels())
    }
}

/// (stage 18) MPEG audio read from its bytes as a platform hands them over, many frames a piece (Windows' MP3
/// source gives about a second of frames each sample): the bytes kept until a whole frame is there, each frame then
/// decoded in turn — Layer III's bit reservoir reaches into the frames before, so none may be passed over. A
/// Xing/Info or VBRI frame (the encoder's, at the stream's start) decodes to nothing.
struct MpegStream {
    decoder: kompoz_mp3::Mp3Decoder,
    /// The bytes not decoded yet.
    held: Vec<u8>,
    /// The bytes taken in since a frame was last decoded.
    since_frame: usize,
}

fn stream(_: SoundCodec, _: &[u8], _: u32, _: usize) -> Option<Result<Box<dyn SoundDecoder>, String>> {
    Some(Ok(Box::new(MpegStream { decoder: kompoz_mp3::Mp3Decoder::new(), held: Vec::new(), since_frame: 0 })))
}

impl MpegStream {
    /// How many bytes may come without a frame in them before the stream is taken as no MPEG audio.
    const MAX_WITHOUT_FRAME: usize = 1 << 20;
}

impl SoundDecoder for MpegStream {
    fn decode(&mut self, bytes: &[u8], out: &mut Vec<f32>) -> Result<usize, String> {
        self.held.extend_from_slice(bytes);
        self.since_frame += bytes.len();
        let mut frames = 0;
        let mut at = 0;
        while at + 4 <= self.held.len() {
            let Some(h) = kompoz_mp3::FrameHeader::parse(&self.held[at..]) else {
                at += 1;
                continue;
            };
            let len = match h.frame_len {
                0 => match kompoz_mp3::FrameHeader::free_format_len(&self.held[at..]) {
                    Some(len) => len,
                    None => break,
                },
                len => len,
            };
            if at + len > self.held.len() {
                break;
            }
            let frame = &self.held[at..at + len];
            if kompoz_mp3::VbrInfo::parse(frame).is_none() {
                frames += self.decoder.decode(frame, out).map_err(|e| e.to_string())?;
            }
            at += len;
            self.since_frame = self.held.len() - at;
        }
        self.held.drain(..at);
        if self.since_frame > Self::MAX_WITHOUT_FRAME {
            self.held.clear();
            self.since_frame = 0;
            return Err("no MPEG audio frame in 1 MB".into());
        }
        Ok(frames)
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    /// The library is the program's once linked: every layer of MPEG audio decoded, framed and as bytes; nothing
    /// else; bytes with no frame in them refused after 1 MB.
    #[test]
    fn the_linked_library_decodes_mpeg_audio() {
        assert!(SoundCodec::Mpeg { layer: 1 }.decodes() && SoundCodec::Mpeg { layer: 3 }.decodes());
        assert!(!SoundCodec::Flac.decodes());
        let framed = kompoz_media_codec::sound_decoder(SoundCodec::Mpeg { layer: 3 }, &[], 0, 0).expect("MP3");
        assert_eq!((framed.format().0, framed.takes_bytes()), (0, false));
        let mut bytes =
            kompoz_media_codec::sound_stream(SoundCodec::Mpeg { layer: 2 }, &[], 0, 0).expect("bytes").expect("MP2");
        let mut out = Vec::new();
        assert_eq!(bytes.decode(&vec![0; 1 << 20], &mut out), Ok(0));
        assert!(bytes.decode(&[0; 16], &mut out).is_err());
    }
}
