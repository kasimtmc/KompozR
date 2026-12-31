//! (stage 18) Where macOS's engine leaves a picture to KompozR's own decoders (kompoz-media-engine's
//! `software_video`) — plain Rust, tested on every host:
//!
//! - **Containers AVFoundation doesn't open** (Matroska and WebM, Ogg, IVF): told by their first bytes (a local
//!   file) or their extension (a URL), played by KompozR's own engine, the picture alone (AVFoundation has no
//!   demuxer for them, so neither their sound).
//! - **Pictures VideoToolbox doesn't decode** in what AVFoundation opens (MP4, QuickTime): VP8 and Theora never; VP9
//!   and AV1 where `VTIsHardwareDecodeSupported` says the Mac has no decoder for the codec (Apple decodes them in
//!   hardware only: AV1 from M3 and A17 Pro, VP9 on the Macs whose media engine has it), or the stream's profile is
//!   beyond what that hardware decodes (VP9 profiles 1 and 3: 4:2:2 and 4:4:4; AV1's High and Professional
//!   profiles and 12 bits). AVPlayer still plays the sound and keeps the clock; KompozR's decoder shows the
//!   picture against it.
//!
//! - **Sounds AudioToolbox doesn't decode** in what AVFoundation opens (MP4, QuickTime, MP3, FLAC, WAV files):
//!   Vorbis always (Apple has no Vorbis decoder), Opus, FLAC and MPEG audio where the Mac's AudioToolbox lists no
//!   decoder of them (`kAudioFormatProperty_Decoders`), all of them with `PREFER`. The whole file is played by
//!   KompozR's own engine, its sound on Core Audio's output, when that engine plays all of it: a file without a
//!   picture (or an audio-only player's), or one whose picture KompozR decodes too (VP9, AV1, VP8 in MP4). A file
//!   whose picture is AVFoundation's alone (H.264, HEVC) stays AVPlayer's, its sound track listed not playable:
//!   AVPlayer's picture can't follow a clock of KompozR's sound (it keeps its own, from its audio renderer; an
//!   `AVSampleBufferRenderSynchronizer` driving our sound and its picture would be a second player built of
//!   AVFoundation's parts, which AVPlayer's streaming, HLS and picture-in-picture don't run on), and an
//!   `MTAudioProcessingTap` only sees what AVFoundation already decoded.
//!
//! Why the hardware query rather than trying a decompression session: VideoToolbox's VP9 and AV1 decoders are the
//! hardware's (no software fallback is registered for AVFoundation), and `VTIsHardwareDecodeSupported` answers from
//! the system's registry without making a session or needing a sample; what a session refuses beyond that (a
//! profile) is told from the stream's own configuration here.

use kompoz_media_engine::ExtensionRendererMode;
use kompoz_media_engine::TrackType;
use kompoz_media_engine::software_video::VideoCodec;
use kompoz_media_engine::software_video::demux::Demuxed;
use kompoz_media_engine::software_video::sound::SoundCodec;
use kompoz_video::container::ByteSource;

/// Whether a file of these first bytes (a local file's; empty when unknown) and extension is one AVFoundation
/// doesn't open and KompozR's own engine does: Matroska / WebM (EBML), Ogg, IVF; (stage 21) WavPack's, Monkey's
/// Audio's, DSF and DSDIFF (AIFF and CAF are AVFoundation's own).
pub(crate) fn foreign_container(head: &[u8], extension: &str) -> bool {
    use kompoz_media_engine::software_video::demux::{Container, sound_container};
    if matches!(
        sound_container(head, extension),
        Some(Container::WavPack | Container::Ape | Container::Dsf | Container::Dff)
    ) {
        return true;
    }
    if head.len() >= 4 {
        return head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) || head.starts_with(b"OggS") || head.starts_with(b"DKIF");
    }
    matches!(
        extension.to_ascii_lowercase().as_str(),
        "webm" | "mkv" | "mk3d" | "mka" | "ogv" | "ogg" | "oga" | "ogx" | "opus" | "ivf"
    )
}

/// What a video stream needs of a decoder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Needs {
    /// The codec's profile (VP9 0-3; AV1 0 Main, 1 High, 2 Professional).
    pub profile: u8,
    /// 12-bit samples (AV1's `twelve_bit`).
    pub twelve_bit: bool,
}

/// What a stream needs, from its container's configuration (MP4's `av1C`) or its first frame (VP9's uncompressed
/// header).
pub(crate) fn needs_of(codec: VideoCodec, config: &[u8], first_frame: &[u8]) -> Needs {
    match codec {
        // (av1C: marker and version; seq_profile (3 bits) and level; tier, high_bitdepth, twelve_bit, …)
        VideoCodec::Av1 if config.len() >= 3 && config[0] & 0x80 != 0 => {
            Needs { profile: config[1] >> 5, twelve_bit: config[2] & 0x20 != 0 }
        }
        // (frame marker 10, profile_low_bit, profile_high_bit)
        VideoCodec::Vp9 => match first_frame.first() {
            Some(&b) if b >> 6 == 0b10 => Needs { profile: ((b >> 5) & 1) | (((b >> 4) & 1) << 1), twelve_bit: false },
            _ => Needs::default(),
        },
        _ => Needs::default(),
    }
}

/// Whether the system decodes a stream of `codec` needing `needs`, `hardware` saying whether VideoToolbox has a
/// hardware decoder for a codec.
pub(crate) fn system_decodes(codec: VideoCodec, needs: Needs, hardware: impl Fn(VideoCodec) -> bool) -> bool {
    match codec {
        // (the hardware's VP9: profiles 0 and 2, 4:2:0 at 8 and 10 bits)
        VideoCodec::Vp9 => hardware(codec) && matches!(needs.profile, 0 | 2),
        // (the hardware's AV1: Main profile, 8 and 10 bits)
        VideoCodec::Av1 => hardware(codec) && needs.profile == 0 && !needs.twelve_bit,
        VideoCodec::Vp8 | VideoCodec::Theora => false,
    }
}

/// Whether KompozR's decoder shows the picture of a video track of `codec` (none: one KompozR doesn't decode, left
/// to AVFoundation) under `mode`.
pub(crate) fn ours(
    mode: ExtensionRendererMode,
    codec: Option<VideoCodec>,
    needs: Needs,
    hardware: impl Fn(VideoCodec) -> bool,
) -> bool {
    let Some(codec) = codec else { return false };
    mode.uses_ours(system_decodes(codec, needs, hardware), codec.decodes())
}

/// Whether a video track is listed `playable`: KompozR's decoder shows it, or the system decodes it (a codec
/// KompozR doesn't know is AVFoundation's to say: listed playable, as before).
pub(crate) fn playable(
    mode: ExtensionRendererMode,
    codec: Option<VideoCodec>,
    needs: Needs,
    hardware: impl Fn(VideoCodec) -> bool + Copy,
) -> bool {
    match codec {
        None => true,
        Some(c) => system_decodes(c, needs, hardware) || ours(mode, codec, needs, hardware),
    }
}

/// The sound track a file plays unless another is chosen: the one its container marks as the default, else its
/// first, and its codec where KompozR knows it.
fn played_sound(info: &Demuxed) -> Option<Option<SoundCodec>> {
    let listed = || info.tracks.iter().filter(|t| t.kind == TrackType::AUDIO);
    let track = listed().find(|t| t.default).or_else(|| listed().next())?;
    Some(info.sound.iter().find(|s| s.id == track.id).and_then(|s| s.codec))
}

/// Whether a file AVFoundation opens is played by KompozR's own engine for its sound (module docs): its sound's
/// codec is ours to decode under `mode` (`system`: whether AudioToolbox decodes a codec), and that engine plays its
/// picture too (none, or an `audio_only` player's, or one KompozR decodes).
pub(crate) fn own_engine_for_sound(
    info: &Demuxed,
    mode: ExtensionRendererMode,
    audio_only: bool,
    system: impl Fn(SoundCodec) -> bool,
) -> bool {
    let Some(Some(codec)) = played_sound(info) else { return false };
    if matches!(codec, SoundCodec::Pcm(_)) || !mode.uses_ours(system(codec), codec.decodes()) {
        return false;
    }
    let pictures = info.tracks.iter().filter(|t| t.kind == TrackType::VIDEO).count();
    audio_only
        || pictures == 0
        || (pictures == 1 && info.video.as_ref().and_then(|v| v.codec).is_some_and(VideoCodec::decodes))
}

/// Whether an audio track of `mime` (none: unknown) that AVPlayer plays is listed playable: AudioToolbox decodes it
/// (a codec KompozR doesn't know is AVFoundation's to say: playable, as before).
pub(crate) fn sound_playable(mime: Option<&str>, system: impl Fn(SoundCodec) -> bool) -> bool {
    match mime.and_then(SoundCodec::of_mime) {
        None | Some(SoundCodec::Pcm(_)) => true,
        Some(c) => system(c),
    }
}

/// A file KompozR's demuxer reads: a local one, or an HTTP(S) one by ranges through the media modules' HTTP client
/// (NSURLSession on macOS), `headers` with each request.
pub(crate) fn byte_source(
    uri: &str,
    headers: &std::collections::BTreeMap<String, String>,
) -> Option<Box<dyn ByteSource + Send>> {
    if let Some(path) = kompoz_media_engine::http::local_path(uri) {
        return Some(Box::new(std::fs::File::open(path).ok()?));
    }
    if !(uri.starts_with("http://") || uri.starts_with("https://")) {
        return None;
    }
    let client = kompoz_media_engine::http::media_http()?;
    let headers: Vec<(String, String)> = headers.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    let first = client.get(uri, &headers, Some((0, Some(RANGE - 1)))).ok().filter(|r| r.ok())?;
    let len = first.total_length.unwrap_or(first.body.len() as u64);
    Some(Box::new(HttpRanges { url: uri.into(), headers, len, blocks: vec![(0, first.body)] }))
}

/// How much of an HTTP file a request fetches.
const RANGE: u64 = 1 << 20;

/// An HTTP file read by ranges, the last few kept.
struct HttpRanges {
    url: String,
    headers: Vec<(String, String)>,
    len: u64,
    blocks: Vec<(u64, Vec<u8>)>,
}

impl HttpRanges {
    fn block(&mut self, index: u64) -> Option<&[u8]> {
        if let Some(i) = self.blocks.iter().position(|b| b.0 == index) {
            let b = self.blocks.remove(i);
            self.blocks.push(b);
        } else {
            let first = index * RANGE;
            let last = (first + RANGE).min(self.len).checked_sub(1)?;
            let client = kompoz_media_engine::http::media_http()?;
            let r = client.get(&self.url, &self.headers, Some((first, Some(last)))).ok().filter(|r| r.ok())?;
            if self.blocks.len() >= 8 {
                self.blocks.remove(0);
            }
            self.blocks.push((index, r.body));
        }
        self.blocks.last().map(|b| b.1.as_slice())
    }
}

impl ByteSource for HttpRanges {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
        let mut n = 0;
        while n < buf.len() && at + (n as u64) < self.len {
            let pos = at + n as u64;
            let Some(block) = self.block(pos / RANGE) else { break };
            let Some(rest) = block.get((pos % RANGE) as usize..).filter(|r| !r.is_empty()) else { break };
            let k = rest.len().min(buf.len() - n);
            buf[n..n + k].copy_from_slice(&rest[..k]);
            n += k;
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ExtensionRendererMode::*;

    #[test]
    fn containers_avfoundation_doesnt_open_are_told_apart() {
        assert!(foreign_container(&[0x1A, 0x45, 0xDF, 0xA3, 1], "mp4"));
        assert!(foreign_container(b"OggS\0\x02", ""));
        assert!(foreign_container(b"DKIF\0\0", ""));
        assert!(!foreign_container(b"\0\0\0\x20ftypisom", "webm"));
        assert!(foreign_container(b"", "WebM"));
        assert!(foreign_container(b"", "ogv"));
        assert!(!foreign_container(b"", "mp4"));
        assert!(!foreign_container(b"", "m3u8"));
        // (stage 21)
        assert!(foreign_container(b"wvpk\x20\0\0\0\x10\x04\0\0\0\0\0\0", ""));
        assert!(foreign_container(b"ID3\x04\0\0\0\0\0\x10", "ape") && foreign_container(b"", "dsf"));
        assert!(!foreign_container(b"FORM\0\0\0\0AIFFCOMM", "aiff") && !foreign_container(b"", "caf"));
    }

    #[test]
    fn the_stream_says_what_it_needs() {
        // (av1C: Main 10-bit; High; Professional 12-bit)
        assert_eq!(needs_of(VideoCodec::Av1, &[0x81, 0x08, 0x4C, 0], &[]), Needs { profile: 0, twelve_bit: false });
        assert_eq!(needs_of(VideoCodec::Av1, &[0x81, 0x28, 0x00, 0], &[]).profile, 1);
        assert_eq!(needs_of(VideoCodec::Av1, &[0x81, 0x48, 0x60, 0], &[]), Needs { profile: 2, twelve_bit: true });
        // (VP9: 10 profile_low profile_high …)
        assert_eq!(needs_of(VideoCodec::Vp9, &[], &[0b1000_0010]).profile, 0);
        assert_eq!(needs_of(VideoCodec::Vp9, &[], &[0b1010_0010]).profile, 1);
        assert_eq!(needs_of(VideoCodec::Vp9, &[], &[0b1001_0010]).profile, 2);
        assert_eq!(needs_of(VideoCodec::Vp9, &[], &[0b1011_0000]).profile, 3);
    }

    #[test]
    fn the_mode_and_the_mac_choose_the_decoder() {
        let none = |_: VideoCodec| false;
        let all = |_: VideoCodec| true;
        let main = Needs::default();
        // (an Intel Mac or M1/M2: no AV1 hardware: ours, unless off)
        assert!(ours(ON, Some(VideoCodec::Av1), main, none));
        assert!(!ours(OFF, Some(VideoCodec::Av1), main, none));
        // (an M3: AV1 Main is the system's; High profile and 12-bit ours; PREFER always ours)
        assert!(!ours(ON, Some(VideoCodec::Av1), main, all));
        assert!(ours(ON, Some(VideoCodec::Av1), Needs { profile: 1, twelve_bit: false }, all));
        assert!(ours(ON, Some(VideoCodec::Av1), Needs { profile: 0, twelve_bit: true }, all));
        assert!(ours(PREFER, Some(VideoCodec::Av1), main, all));
        // (VP9 4:4:4 even with VP9 hardware; VP8 always)
        assert!(ours(ON, Some(VideoCodec::Vp9), Needs { profile: 1, twelve_bit: false }, all));
        assert!(!ours(ON, Some(VideoCodec::Vp9), Needs { profile: 2, twelve_bit: false }, all));
        assert!(ours(ON, Some(VideoCodec::Vp8), main, all));
        // (H.264 and the like: AVFoundation's)
        assert!(!ours(PREFER, None, main, none));
        assert!(playable(ON, Some(VideoCodec::Av1), main, none));
        assert!(!playable(OFF, Some(VideoCodec::Av1), main, none));
        assert!(playable(OFF, Some(VideoCodec::Av1), main, all));
        assert!(playable(OFF, None, main, none));
    }

    fn file(video: Option<VideoCodec>, sound: Option<SoundCodec>) -> Demuxed {
        use kompoz_media_engine::software_video::demux::{Container, DemuxedTrack, SoundStream, VideoStream};
        let track = |id, kind| DemuxedTrack {
            id,
            kind,
            mime: None,
            language: None,
            label: None,
            width: 0,
            height: 0,
            default: false,
        };
        let mut tracks = vec![track(2, TrackType::AUDIO)];
        let mut stream = None;
        if let Some(codec) = video {
            tracks.insert(0, track(1, TrackType::VIDEO));
            stream = Some(VideoStream { id: 1, codec: Some(codec), ..VideoStream::default() });
        }
        Demuxed {
            container: Container::Mp4,
            webm: false,
            tracks,
            video: stream,
            sound: vec![SoundStream {
                id: 2,
                codec: sound,
                config: Vec::new(),
                rate: 48_000,
                channels: 2,
                end_us: None,
            }],
            duration_us: 0,
        }
    }

    #[test]
    fn sounds_avfoundation_doesnt_decode_go_to_kompozr() {
        let apple = |c: SoundCodec| !matches!(c, SoundCodec::Vorbis);
        let vorbis = Some(SoundCodec::Vorbis);
        // (Vorbis in MP4 without a picture, or with one KompozR decodes: ours; never with OFF)
        assert!(own_engine_for_sound(&file(None, vorbis), ON, false, apple));
        assert!(own_engine_for_sound(&file(Some(VideoCodec::Vp9), vorbis), ON, false, apple));
        assert!(!own_engine_for_sound(&file(None, vorbis), OFF, false, apple));
        // (H.264's picture is AVFoundation's: AVPlayer's, unless the player is audio-only)
        let h264 = |mut f: Demuxed| {
            f.video.as_mut().unwrap().codec = None;
            f
        };
        assert!(!own_engine_for_sound(&h264(file(Some(VideoCodec::Vp9), vorbis)), ON, false, apple));
        assert!(own_engine_for_sound(&h264(file(Some(VideoCodec::Vp9), vorbis)), ON, true, apple));
        // (Opus AudioToolbox decodes: AVPlayer's, unless PREFER; AAC and PCM: AVPlayer's)
        assert!(!own_engine_for_sound(&file(None, Some(SoundCodec::Opus)), ON, false, apple));
        assert!(own_engine_for_sound(&file(None, Some(SoundCodec::Opus)), PREFER, false, apple));
        assert!(!own_engine_for_sound(&file(None, None), PREFER, false, apple));
        let pcm = SoundCodec::of_mime("audio/raw");
        assert!(!own_engine_for_sound(&file(None, pcm), PREFER, false, apple));
        // (the track AVPlayer plays: playable where AudioToolbox decodes it)
        assert!(!sound_playable(Some("audio/vorbis"), apple));
        assert!(sound_playable(Some("audio/opus"), apple));
        assert!(sound_playable(Some("audio/mp4a-latm"), apple));
        assert!(sound_playable(None, apple));
    }
}
