//! The codec libraries a program has: those linked ([`codec_library!`](crate::codec_library)) and those added
//! ([`add`]), and which of them decodes a codec.

use crate::sound::{PacketLengths, SoundCodec, SoundDecoder};
use crate::video::{StreamLayout, VideoCodec, VideoDecoder};
use kompoz_video::software::{BitstreamColor, StreamHints};
use std::sync::{Mutex, OnceLock};

/// A codec library: its name, its codecs, and the functions making their decoders. A `static` of its crate's,
/// registered by [`codec_library!`](crate::codec_library) (or [`add`]); the fields a library has nothing for are
/// [`CodecLibrary::NONE`]'s.
#[derive(Clone, Copy, Debug)]
pub struct CodecLibrary {
    /// Its name (`"vpx"`): one library of a name is kept, the first.
    pub name: &'static str,
    /// The video codecs it decodes.
    pub video: &'static [VideoCodec],
    /// Whether it decodes a sound codec.
    pub sound: fn(SoundCodec) -> bool,
    /// A decoder of a video stream of one of its codecs: `config` what the container keeps for it (Matroska's
    /// `CodecPrivate`, MP4's `av1C`: AV1's configuration OBUs; Theora's three headers, Xiph-laced; nothing for VP8
    /// and VP9), `hints` what the container says of the pictures (its frames are shown with them), `threads` how
    /// many it decodes on (0: chosen from the machine).
    pub video_decoder: fn(VideoCodec, &[u8], &StreamHints, usize) -> Result<Box<dyn VideoDecoder>, String>,
    /// A stream's layout and colours as its headers say, without decoding (its configuration and first key frame):
    /// none where it doesn't read them.
    pub video_headers: fn(VideoCodec, &[u8], &[u8]) -> Option<(StreamLayout, BitstreamColor)>,
    /// A decoder of a sound stream of one of its codecs: `config` its configuration (Opus: `OpusHead`; Vorbis: its
    /// three headers Xiph-laced; FLAC: `fLaC` and its metadata blocks; MPEG audio: nothing; (stage 21) ALAC: its
    /// magic cookie; WavPack and DSD: nothing; Monkey's Audio: the file's descriptor and header, from its `MAC `),
    /// `rate` and `channels` as the container says (DSD's rate the bits', each channel's).
    pub sound_decoder: fn(SoundCodec, &[u8], u32, usize) -> Result<Box<dyn SoundDecoder>, String>,
    /// A decoder of a sound stream's bytes as a platform hands them over, not one frame a packet (Windows' FLAC and
    /// MP3 sources); none for a codec whose packets are always framed (its `sound_decoder` serves).
    pub sound_stream: fn(SoundCodec, &[u8], u32, usize) -> Option<Result<Box<dyn SoundDecoder>, String>>,
    /// Its packets' lengths for a stream of `config` where a container doesn't time each (Ogg's).
    pub packet_lengths: fn(SoundCodec, &[u8]) -> Option<Box<dyn PacketLengths>>,
}

fn no_sound(_: SoundCodec) -> bool {
    false
}

fn no_video_decoder(codec: VideoCodec, _: &[u8], _: &StreamHints, _: usize) -> Result<Box<dyn VideoDecoder>, String> {
    Err(format!("{} isn't decoded by this library", codec.mime()))
}

fn no_video_headers(_: VideoCodec, _: &[u8], _: &[u8]) -> Option<(StreamLayout, BitstreamColor)> {
    None
}

fn no_sound_decoder(codec: SoundCodec, _: &[u8], _: u32, _: usize) -> Result<Box<dyn SoundDecoder>, String> {
    Err(format!("{} isn't decoded by this library", codec.mime()))
}

fn no_sound_stream(_: SoundCodec, _: &[u8], _: u32, _: usize) -> Option<Result<Box<dyn SoundDecoder>, String>> {
    None
}

fn no_packet_lengths(_: SoundCodec, _: &[u8]) -> Option<Box<dyn PacketLengths>> {
    None
}

impl CodecLibrary {
    /// A library of no codec: what a library's fields default to (`..CodecLibrary::NONE`).
    pub const NONE: CodecLibrary = CodecLibrary {
        name: "",
        video: &[],
        sound: no_sound,
        video_decoder: no_video_decoder,
        video_headers: no_video_headers,
        sound_decoder: no_sound_decoder,
        sound_stream: no_sound_stream,
        packet_lengths: no_packet_lengths,
    };

    fn decodes_video(&self, codec: VideoCodec) -> bool {
        self.video.contains(&codec)
    }
}

kompoz_platform_sys::linked_section!(
    /// The codec libraries' section.
    mod section: CodecLibrary;
    elf = "kompoz_codecs", macho = "__kompozcodec", pe = ".kpzcdc", wasm = "kompoz_codecs$"
);

/// The libraries linked into the program, read once (what the linker laid out doesn't change).
static LINKED: OnceLock<Vec<&'static CodecLibrary>> = OnceLock::new();

/// The libraries added explicitly, in the order they were.
static ADDED: Mutex<Vec<&'static CodecLibrary>> = Mutex::new(Vec::new());

/// Adds a codec library explicitly (a crate's `KOMPOZ_CODECS`): where the program has no linked section (a static
/// library handed to another linker, a target with none of the object formats), or a test's. One of a name already
/// there is left out. Any thread.
pub fn add(library: &'static CodecLibrary) {
    let mut added = ADDED.lock().unwrap_or_else(|e| e.into_inner());
    if !added.iter().any(|l| l.name == library.name) {
        added.push(library);
    }
}

/// The program's codec libraries: those linked (sorted by name: the linker's order is no order), then those added;
/// one of each name, the first. Any thread.
pub fn libraries() -> Vec<&'static CodecLibrary> {
    let linked = LINKED.get_or_init(|| {
        let mut linked = section::entries();
        linked.sort_by_key(|l| l.name);
        linked
    });
    let mut out: Vec<&'static CodecLibrary> = Vec::with_capacity(linked.len() + 1);
    let added = ADDED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for l in linked.iter().copied().chain(added) {
        if !out.iter().any(|o| o.name == l.name) {
            out.push(l);
        }
    }
    out
}

/// Whether a codec library of the program decodes a video codec.
pub fn decodes_video(codec: VideoCodec) -> bool {
    libraries().iter().any(|l| l.decodes_video(codec))
}

/// Whether a codec library of the program decodes a sound codec (PCM is the engine's own: none does).
pub fn decodes_sound(codec: SoundCodec) -> bool {
    libraries().iter().any(|l| (l.sound)(codec))
}

/// A decoder of a video stream ([`CodecLibrary::video_decoder`]'s) by the first library of its codec; an error where
/// none is linked.
pub fn video_decoder(
    codec: VideoCodec,
    config: &[u8],
    hints: &StreamHints,
    threads: usize,
) -> Result<Box<dyn VideoDecoder>, String> {
    match libraries().into_iter().find(|l| l.decodes_video(codec)) {
        Some(l) => (l.video_decoder)(codec, config, hints, threads),
        None => Err(format!("{} isn't decoded by this program: no codec library of it is linked", codec.mime())),
    }
}

/// A video stream's layout and colours from its headers, by a library of its codec (none: none reads them).
pub fn stream_headers(codec: VideoCodec, config: &[u8], key_frame: &[u8]) -> Option<(StreamLayout, BitstreamColor)> {
    libraries().into_iter().filter(|l| l.decodes_video(codec)).find_map(|l| (l.video_headers)(codec, config, key_frame))
}

/// A decoder of a sound stream ([`CodecLibrary::sound_decoder`]'s) by the first library of its codec.
pub fn sound_decoder(
    codec: SoundCodec,
    config: &[u8],
    rate: u32,
    channels: usize,
) -> Result<Box<dyn SoundDecoder>, String> {
    match libraries().into_iter().find(|l| (l.sound)(codec)) {
        Some(l) => (l.sound_decoder)(codec, config, rate, channels),
        None => Err(format!("{} isn't decoded by this program: no codec library of it is linked", codec.mime())),
    }
}

/// A decoder of a sound stream's bytes as they come ([`CodecLibrary::sound_stream`]'s); none where its codec's
/// library has none (or no library has its codec).
pub fn sound_stream(
    codec: SoundCodec,
    config: &[u8],
    rate: u32,
    channels: usize,
) -> Option<Result<Box<dyn SoundDecoder>, String>> {
    libraries().into_iter().find(|l| (l.sound)(codec)).and_then(|l| (l.sound_stream)(codec, config, rate, channels))
}

/// A sound stream's packet lengths ([`CodecLibrary::packet_lengths`]'s), by a library of its codec.
pub fn packet_lengths(codec: SoundCodec, config: &[u8]) -> Option<Box<dyn PacketLengths>> {
    libraries().into_iter().filter(|l| (l.sound)(codec)).find_map(|l| (l.packet_lengths)(codec, config))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DecodedFrame;

    struct Nothing;

    impl VideoDecoder for Nothing {
        fn decode(&mut self, _: &[u8], _: i64, _: &mut Vec<DecodedFrame>) -> Result<(), String> {
            Ok(())
        }
        fn reset(&mut self) {}
    }

    fn make(_: VideoCodec, _: &[u8], _: &StreamHints, _: usize) -> Result<Box<dyn VideoDecoder>, String> {
        Ok(Box::new(Nothing))
    }

    static THEORA: CodecLibrary =
        CodecLibrary { name: "test-theora", video: &[VideoCodec::Theora], video_decoder: make, ..CodecLibrary::NONE };
    static AGAIN: CodecLibrary = CodecLibrary { name: "test-theora", video: &[VideoCodec::Vp8], ..CodecLibrary::NONE };

    /// A library added explicitly is the program's: its codecs decoded, one of its name kept, the others' codecs
    /// still not; a codec no library has is said so.
    #[test]
    fn an_added_library_decodes_its_codecs_and_no_other() {
        assert!(!decodes_video(VideoCodec::Theora));
        let missing = video_decoder(VideoCodec::Theora, &[], &StreamHints::default(), 0).err().unwrap_or_default();
        assert!(missing.contains("no codec library"), "{missing}");
        add(&THEORA);
        add(&AGAIN);
        assert!(decodes_video(VideoCodec::Theora) && VideoCodec::Theora.decodes());
        assert!(!decodes_video(VideoCodec::Vp8) && !decodes_sound(SoundCodec::Opus));
        assert!(video_decoder(VideoCodec::Theora, &[], &StreamHints::default(), 0).is_ok());
        assert_eq!(libraries().iter().filter(|l| l.name == "test-theora").count(), 1);
        assert!(SoundCodec::Pcm(crate::PcmFormat::ALaw).decodes() && !SoundCodec::Vorbis.decodes());
        assert!(sound_decoder(SoundCodec::Vorbis, &[], 44_100, 2).is_err());
    }
}
