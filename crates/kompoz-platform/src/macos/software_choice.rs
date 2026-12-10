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
//! Why the hardware query rather than trying a decompression session: VideoToolbox's VP9 and AV1 decoders are the
//! hardware's (no software fallback is registered for AVFoundation), and `VTIsHardwareDecodeSupported` answers from
//! the system's registry without making a session or needing a sample; what a session refuses beyond that (a
//! profile) is told from the stream's own configuration here.

use kompoz_graphics::video::container::ByteSource;
use kompoz_media_engine::ExtensionRendererMode;
use kompoz_media_engine::software_video::VideoCodec;

/// Whether a file of these first bytes (a local file's; empty when unknown) and extension is one AVFoundation
/// doesn't open and KompozR's own engine does: Matroska / WebM (EBML), Ogg, IVF.
pub(crate) fn foreign_container(head: &[u8], extension: &str) -> bool {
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
}
