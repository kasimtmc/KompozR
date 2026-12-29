//! What KompozR's Android engines hand Java and say of a decoder's buffers, in plain Rust (built and tested on every
//! host): texts as one `byte[]` of NUL-ended UTF-8 texts (a source's headers), and a hardware frame's description in
//! media3's constants — the NDK's MediaFormat and Media3's `ColorInfo` share them. The MediaCodec engine's and, through
//! kompoz-media-exoplayer, ExoPlayer's engine's.

use kompoz_media_engine::{GpuVideoFrame, HdrMetadata, NativeHandle, VideoBuffer, VideoColor, VideoPixelFormat};
use std::collections::BTreeMap;

/// NUL-ended texts as one `byte[]` (headers: name, value, name, value…; a NUL inside a text becomes a space).
pub fn texts_bytes<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<u8> {
    let mut out = Vec::new();
    for t in texts {
        out.extend(t.bytes().map(|b| if b == 0 { b' ' } else { b }));
        out.push(0);
    }
    out
}

/// The headers as Java takes them (KompozMediaCodecSupport's HTTP reads, ExoPlayer's engine's KompozMediaPlayer).
pub fn headers_bytes(headers: &BTreeMap<String, String>) -> Vec<u8> {
    texts_bytes(headers.iter().flat_map(|(k, v)| [k.as_str(), v.as_str()]))
}

/// The headers [`headers_bytes`] wrote, as pairs (what the core HTTP layer sends).
pub fn headers_of(bytes: &[u8]) -> Vec<(String, String)> {
    let texts: Vec<String> = bytes.split(|b| *b == 0).map(|t| String::from_utf8_lossy(t).into_owned()).collect();
    // (each text NUL-ended: the last split is what follows the last NUL, nothing)
    let texts = &texts[..texts.len().saturating_sub(1)];
    texts.as_chunks::<2>().0.iter().map(|[k, v]| (k.clone(), v.clone())).collect()
}

/// (stage 18) Whether an http(s) media is named as an Ogg video (`.ogv`, its query and fragment aside): what the
/// ExoPlayer engine hands to the MediaCodec engine without reading it first (Media3 reads no Theora).
pub fn named_ogg_video(uri: &str) -> bool {
    let path = uri.split(['?', '#']).next().unwrap_or(uri);
    path.rsplit('.').next().is_some_and(|ext| ext.eq_ignore_ascii_case("ogv"))
}

/// (stage 20) The adaptive stream `uri` names, if it names one (HLS, DASH, Smooth Streaming: a registered format's,
/// else by its path, as their libraries tell them): on Android only ExoPlayer's engine plays them (Media3's modules),
/// so KompozR's MediaCodec engine says so rather than failing to read a manifest as a media.
pub fn adaptive_stream(uri: &str) -> Option<&'static str> {
    if let Some(format) = kompoz_media_engine::streaming::streaming_format_for(uri) {
        return Some(format.name());
    }
    let path = kompoz_media_engine::streaming::path_of(uri).to_ascii_lowercase();
    if path.ends_with(".m3u8") {
        Some("HLS")
    } else if path.ends_with(".mpd") {
        Some("DASH")
    } else if path.contains(".ism/manifest") || path.ends_with(".ism") || path.ends_with(".isml") {
        Some("Smooth Streaming")
    } else {
        None
    }
}

/// What a decoder's hardware buffers are (stage 17 V7), as the player says (media3's `ColorInfo`, the format's
/// rotation, the video size's pixel ratio; the NDK's MediaFormat says them with media3's constants): what each
/// hardware frame is told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoDescription {
    pub color: VideoColor,
    /// 10 bits and more: a P010-like buffer.
    pub high_depth: bool,
    pub quarter_turns: i32,
    pub pixel_ratio: f32,
}

impl Default for VideoDescription {
    fn default() -> VideoDescription {
        VideoDescription { color: VideoColor::BT709, high_depth: false, quarter_turns: 0, pixel_ratio: 1.0 }
    }
}

// media3's C constants.
const COLOR_SPACE_BT709: i32 = 1;
const COLOR_SPACE_BT601: i32 = 2;
const COLOR_SPACE_BT2020: i32 = 6;
const COLOR_RANGE_FULL: i32 = 1;
const COLOR_TRANSFER_LINEAR: i32 = 1;
const COLOR_TRANSFER_ST2084: i32 = 6;
const COLOR_TRANSFER_HLG: i32 = 7;

impl VideoDescription {
    /// From what ExoPlayer's KompozMediaPlayer passes or MediaFormat says (media3's values; `Format.NO_VALUE`, -1,
    /// where unknown): the color space, range, transfer and luma bit depth, the rotation in degrees, the pixel ratio,
    /// the HDR static info (CTA-861.3's 25 bytes as media3 keeps them: a type byte, then little-endian 16-bit values —
    /// the display primaries' and white point's chromaticities in 0.00002 steps, the mastering peak in cd/m², its black
    /// in 0.0001 cd/m², MaxCLL, MaxFALL).
    pub fn of(
        space: i32,
        range: i32,
        transfer: i32,
        bits: i32,
        rotation: i32,
        pixel_ratio: f32,
        hdr: Option<&[u8]>,
    ) -> VideoDescription {
        let (primaries, matrix) = match space {
            COLOR_SPACE_BT709 => (1, 1),
            COLOR_SPACE_BT601 => (6, 6),
            COLOR_SPACE_BT2020 => (9, 9),
            _ => (2, 2),
        };
        let code = match transfer {
            COLOR_TRANSFER_ST2084 => 16,
            COLOR_TRANSFER_HLG => 18,
            COLOR_TRANSFER_LINEAR => 8,
            _ => 1,
        };
        let mut color = VideoColor::from_h273(primaries, code, matrix, range == COLOR_RANGE_FULL, 0);
        if let Some(b) = hdr.filter(|b| b.len() >= 25 && b[0] == 0) {
            let v = |i: usize| u16::from_le_bytes([b[1 + 2 * i], b[2 + 2 * i]]) as f32;
            let xy = |i: usize| (v(i) * 0.00002, v(i + 1) * 0.00002);
            color.hdr = Some(HdrMetadata {
                red: xy(0),
                green: xy(2),
                blue: xy(4),
                white: xy(6),
                max_mastering_luminance: v(8),
                min_mastering_luminance: v(9) * 0.0001,
                max_content_light_level: v(10),
                max_frame_average_light_level: v(11),
            });
        }
        VideoDescription {
            color,
            high_depth: bits >= 10 || (bits <= 0 && color.is_hdr()),
            quarter_turns: if rotation == -1 { 0 } else { (rotation.rem_euclid(360) / 90) % 4 },
            pixel_ratio: if pixel_ratio > 0.0 { pixel_ratio } else { 1.0 },
        }
    }

    /// A hardware frame of `buffer` (`size` big, `crop` its visible part: left, top, right, bottom), `id` its image,
    /// let go of (`held`) when the renderer is done with it.
    pub fn frame(
        &self,
        buffer: usize,
        id: u64,
        size: (i32, i32),
        crop: (i32, i32, i32, i32),
        held: impl Send + 'static,
    ) -> GpuVideoFrame {
        let format = if self.high_depth { VideoPixelFormat::P010 } else { VideoPixelFormat::Nv12 };
        let mut frame = GpuVideoFrame::new(
            size.0,
            size.1,
            format,
            self.color,
            VideoBuffer::AndroidHardwareBuffer { buffer: NativeHandle(buffer), fence: None },
            Some(Box::new(move || drop(held))),
        );
        let (l, t, r, b) = crop;
        let visible = if r > l && b > t { (l, t, r - l, b - t) } else { (0, 0, size.0, size.1) };
        frame.visible = visible;
        frame.buffer_id = Some(buffer as u64);
        let _ = id;
        frame.quarter_turns = self.quarter_turns;
        let shown = ((visible.2 as f32 * self.pixel_ratio).round() as i32, visible.3);
        frame.display_size = if self.quarter_turns & 1 == 1 { (shown.1, shown.0) } else { shown };
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hardware_frame_is_described_as_media3_says() {
        use kompoz_video::{ColorRange, ColorTransfer, VideoBuffer};
        // HDR10: BT.2020, limited, PQ, 10 bits, turned 90°, its static info (CTA-861.3, little-endian)
        let mut info = vec![0u8];
        for v in [35400u16, 14600, 8500, 39850, 6550, 2300, 15635, 16450, 1000, 50, 1000, 400] {
            info.extend_from_slice(&v.to_le_bytes());
        }
        let d = VideoDescription::of(6, 2, 6, 10, 90, 1.0, Some(&info));
        assert_eq!(
            (d.color.transfer, d.color.range, d.high_depth, d.quarter_turns),
            (ColorTransfer::Pq, ColorRange::Limited, true, 1)
        );
        let hdr = d.color.hdr.expect("the static info read");
        assert!((hdr.red.0 - 0.708).abs() < 1e-4 && (hdr.white.1 - 0.329).abs() < 1e-4);
        assert_eq!(
            (hdr.max_mastering_luminance, hdr.max_content_light_level, hdr.max_frame_average_light_level),
            (1000.0, 1000.0, 400.0)
        );
        assert!((hdr.min_mastering_luminance - 0.005).abs() < 1e-6);
        // unknown values: BT.709 SDR, 8 bits, square pixels
        let sdr = VideoDescription::of(-1, -1, -1, -1, -1, -1.0, None);
        assert_eq!(
            (sdr.color.transfer, sdr.high_depth, sdr.quarter_turns, sdr.pixel_ratio),
            (ColorTransfer::Sdr, false, 0, 1.0)
        );
        let sdr = VideoDescription::of(1, 1, 3, 8, 0, 2.0, None);
        assert_eq!((sdr.color.range, sdr.quarter_turns), (ColorRange::Full, 0));
        // the frame: its crop, the pixel ratio widening it, turned
        let f = d.frame(0x1234, 7, (1920, 1088), (0, 0, 1920, 1080), ());
        assert_eq!((f.visible, f.display_size, f.quarter_turns), ((0, 0, 1920, 1080), (1080, 1920), 1));
        assert!(matches!(f.buffer, VideoBuffer::AndroidHardwareBuffer { .. }));
        let f = sdr.frame(1, 1, (100, 50), (0, 0, 0, 0), ());
        assert_eq!((f.visible, f.display_size), ((0, 0, 100, 50), (200, 50)));
    }

    #[test]
    fn adaptive_streams_are_told_by_their_names() {
        assert_eq!(adaptive_stream("https://example.org/live/master.M3U8?token=1"), Some("HLS"));
        assert_eq!(adaptive_stream("https://example.org/vod/stream.mpd#t=3"), Some("DASH"));
        assert_eq!(adaptive_stream("https://example.org/vod/clip.ism/Manifest"), Some("Smooth Streaming"));
        assert_eq!(adaptive_stream("https://example.org/vod/clip.mp4"), None);
        assert_eq!(adaptive_stream("content://media/external/video/media/12"), None);
        assert!(named_ogg_video("https://example.org/media/clip.OGV?token=1#t=3"));
        assert!(!named_ogg_video("https://example.org/media/song.ogg"));
    }

    #[test]
    fn texts_cross_nul_ended() {
        let headers = BTreeMap::from([("Authorization".to_string(), "Bearer x".to_string())]);
        assert_eq!(headers_bytes(&headers), b"Authorization\0Bearer x\0");
        assert_eq!(headers_of(&headers_bytes(&headers)), vec![("Authorization".to_string(), "Bearer x".to_string())]);
        assert_eq!(headers_of(b""), vec![]);
        assert_eq!(texts_bytes(["a\0b"]), b"a b\0");
    }
}
