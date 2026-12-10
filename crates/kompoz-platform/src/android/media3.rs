//! What the media engine on Android (`media_player`: Media3's ExoPlayer through KompozMediaPlayer) decides and reads
//! in plain Rust, built and tested on every host: ExoPlayer's error codes in the contract's four kinds, a frame-exact
//! seek's target, and what KompozMediaPlayer's natives pass (the media's description, its tracks, cues and timed
//! metadata: numbers in a `long[]`, texts as one `byte[]` of NUL-ended UTF-8 texts) turned into the contract's types;
//! and the downloads KompozMediaDownloads lists (stage 17 V6a), in the same texts.

use kompoz_media_engine::downloads::{DownloadState, MediaDownload};
use kompoz_media_engine::engine::{MediaInfo, SessionErrorKind, VideoFrame};
use kompoz_media_engine::{
    GpuVideoFrame, HdrMetadata, ID3_SCHEME, MediaTrack, NativeHandle, TimedMetadata, TrackType, VideoBuffer,
    VideoColor, VideoPixelFormat,
};
use std::collections::BTreeMap;

/// The kind of a PlaybackException's error code (androidx.media3.common.PlaybackException's `ERROR_CODE_*`), as
/// Nucleus's Android engine classifies them: what can't be read or parsed is the source's; what the connection did,
/// the network's; what no decoder plays, the codec's.
pub fn classify(code: i32) -> SessionErrorKind {
    match code {
        // IO_INVALID_HTTP_CONTENT_TYPE, IO_BAD_HTTP_STATUS, IO_FILE_NOT_FOUND, IO_NO_PERMISSION,
        // IO_READ_POSITION_OUT_OF_RANGE; PARSING_CONTAINER_MALFORMED, PARSING_MANIFEST_MALFORMED,
        // PARSING_CONTAINER_UNSUPPORTED, PARSING_MANIFEST_UNSUPPORTED
        2003..=2006 | 2008 | 3001..=3004 => SessionErrorKind::Source,
        // IO_NETWORK_CONNECTION_FAILED, IO_NETWORK_CONNECTION_TIMEOUT, IO_CLEARTEXT_NOT_PERMITTED
        2001 | 2002 | 2007 => SessionErrorKind::Network,
        // DECODER_INIT_FAILED, DECODER_QUERY_FAILED, DECODING_FAILED, DECODING_FORMAT_EXCEEDS_CAPABILITIES,
        // DECODING_FORMAT_UNSUPPORTED
        4001..=4005 => SessionErrorKind::Codec,
        _ => SessionErrorKind::Unknown,
    }
}

/// Where ExoPlayer is to seek for the frame containing `position_ms` to show (the contract's exact seek):
/// ExoPlayer shows the first frame at or after a seek's position, so it aims 1 ms before the start of that frame
/// (`fps` the video's frame rate; unknown, 0: the position itself).
pub fn frame_aligned_target(position_ms: i64, fps: f32) -> i64 {
    if fps <= 0.0 || !fps.is_finite() {
        return position_ms;
    }
    let fps = fps as f64;
    let frame = (position_ms as f64 * fps / 1000.0 + 1e-6).floor();
    if frame <= 0.0 {
        return 0;
    }
    let start = (frame * 1000.0 / fps).floor() as i64;
    (start - 1).max(0)
}

/// The pitch for a playback rate: 1 when the pitch is kept (time-stretched), else shifted with the speed.
pub fn pitch(rate: f32, preserves: bool) -> f32 {
    if preserves { 1.0 } else { rate }
}

/// (stage 18) The extension renderer mode as Media3's DefaultRenderersFactory numbers it (EXTENSION_RENDERER_MODE_OFF 0,
/// ON 1, PREFER 2): where KompozVideoRenderer goes among ExoPlayer's video renderers.
pub fn extension_renderer_mode(mode: kompoz_media_engine::ExtensionRendererMode) -> i32 {
    use kompoz_media_engine::ExtensionRendererMode::{OFF, ON, PREFER};
    match mode {
        OFF => 0,
        ON => 1,
        PREFER => 2,
    }
}

/// (stage 18) Whether an http(s) media is named as an Ogg video (`.ogv`, its query and fragment aside): what the
/// ExoPlayer engine hands to the MediaCodec engine without reading it first (Media3 reads no Theora).
pub fn named_ogg_video(uri: &str) -> bool {
    let path = uri.split(['?', '#']).next().unwrap_or(uri);
    path.rsplit('.').next().is_some_and(|ext| ext.eq_ignore_ascii_case("ogv"))
}

/// KompozMediaPlayer's code of a track type (0 audio, 1 video, 2 text).
pub fn track_type_code(r#type: TrackType) -> i32 {
    match r#type {
        TrackType::AUDIO => 0,
        TrackType::VIDEO => 1,
        TrackType::TEXT => 2,
    }
}

/// A track id ("group:track", the indices of ExoPlayer's current tracks) as its two indices.
pub fn track_indices(id: &str) -> Option<(i32, i32)> {
    let (group, track) = id.split_once(':')?;
    Some((group.parse().ok()?, track.parse().ok()?))
}

/// NUL-ended texts as one `byte[]` (headers: name, value, name, value…; a NUL inside a text becomes a space).
pub fn texts_bytes<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<u8> {
    let mut out = Vec::new();
    for t in texts {
        out.extend(t.bytes().map(|b| if b == 0 { b' ' } else { b }));
        out.push(0);
    }
    out
}

/// The headers as KompozMediaPlayer takes them.
pub fn headers_bytes(headers: &BTreeMap<String, String>) -> Vec<u8> {
    texts_bytes(headers.iter().flat_map(|(k, v)| [k.as_str(), v.as_str()]))
}

/// One `byte[]` of NUL-ended texts as the texts.
pub fn texts(bytes: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = bytes.split(|&b| b == 0).map(|t| String::from_utf8_lossy(t).into_owned()).collect();
    // (each text ends with a NUL: what follows the last is nothing)
    out.pop();
    out
}

/// The tracks KompozMediaPlayer reports: ten texts each — id, type (0 audio, 1 video, 2 text), label, language,
/// width, height, bitrate, selected (1/0), playable (1/0), the codec's MIME type (media3's `sampleMimeType`); an
/// empty label, language or MIME type is none.
pub fn tracks(bytes: &[u8]) -> Vec<MediaTrack> {
    let fields = texts(bytes);
    let (chunks, _) = fields.as_chunks::<10>();
    chunks
        .iter()
        .filter_map(|f| {
            let r#type = match f[1].as_str() {
                "0" => TrackType::AUDIO,
                "1" => TrackType::VIDEO,
                "2" => TrackType::TEXT,
                _ => return None,
            };
            let text = |s: &String| (!s.is_empty()).then(|| s.clone());
            Some(MediaTrack {
                id: f[0].clone(),
                r#type,
                label: text(&f[2]),
                language: text(&f[3]),
                width: f[4].parse().unwrap_or(0),
                height: f[5].parse().unwrap_or(0),
                bitrate: f[6].parse().unwrap_or(0),
                selected: f[7] == "1",
                playable: f[8] == "1",
                sample_mime_type: text(&f[9]),
            })
        })
        .collect()
}

/// The downloads KompozMediaDownloads lists: five texts each — uri, state (0 queued, 1 downloading, 2 paused,
/// 3 completed, 4 failed), bytes stored, bytes in all (-1: unknown), error (empty: none).
pub fn downloads(bytes: &[u8]) -> Vec<MediaDownload> {
    let fields = texts(bytes);
    let (chunks, _) = fields.as_chunks::<5>();
    chunks
        .iter()
        .filter_map(|f| {
            let state = match f[1].as_str() {
                "0" => DownloadState::QUEUED,
                "1" => DownloadState::DOWNLOADING,
                "2" => DownloadState::PAUSED,
                "3" => DownloadState::COMPLETED,
                "4" => DownloadState::FAILED,
                _ => return None,
            };
            Some(MediaDownload {
                uri: f[0].clone(),
                state,
                bytes_downloaded: f[2].parse().unwrap_or(0),
                total_bytes: f[3].parse().unwrap_or(-1),
                error: (!f[4].is_empty()).then(|| f[4].clone()),
            })
        })
        .collect()
}

/// The media's description: `[duration, width, height, hasVideo, hasAudio, bitrate, channels, sampleRate,
/// frameRate × 1000]` (-1: unknown), its title and MIME type apart (none: unknown).
pub fn media_info(numbers: &[i64], title: Option<String>, mime_type: Option<String>) -> MediaInfo {
    let n = |i: usize| numbers.get(i).copied().unwrap_or(-1);
    let known = |v: i64| (v > 0).then_some(v);
    MediaInfo {
        duration_ms: n(0).max(0),
        width: n(1).max(0) as i32,
        height: n(2).max(0) as i32,
        has_video: n(3) == 1,
        has_audio: n(4) == 1,
        title: title.filter(|t| !t.is_empty()),
        mime_type: mime_type.filter(|m| !m.is_empty()),
        bitrate: known(n(5)),
        frame_rate: known(n(8)).map(|r| r as f32 / 1000.0),
        audio_channels: known(n(6)).map(|c| c as i32),
        audio_sample_rate: known(n(7)).map(|r| r as i32),
    }
}

/// A timed metadata event: its texts scheme, value, id, data (an empty scheme: an ID3 frame's), when it starts and
/// how long it lasts.
pub fn timed_metadata(bytes: &[u8], presentation_time_ms: i64, duration_ms: i64) -> Option<TimedMetadata> {
    let mut f = texts(bytes).into_iter();
    let scheme = f.next()?;
    Some(TimedMetadata {
        scheme_id_uri: if scheme.is_empty() { ID3_SCHEME.to_string() } else { scheme },
        value: f.next().unwrap_or_default(),
        id: f.next().unwrap_or_default(),
        data: f.next().unwrap_or_default(),
        presentation_time_ms,
        duration_ms: duration_ms.max(0),
    })
}

/// What a decoder's hardware buffers are (stage 17 V7), as the player says (media3's `ColorInfo`, the format's
/// rotation, the video size's pixel ratio): what each hardware frame is told.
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
    /// From what KompozMediaPlayer passes (media3's values; `Format.NO_VALUE`, -1, where unknown): the color space,
    /// range, transfer and luma bit depth, the rotation in degrees, the pixel ratio, the HDR static info (CTA-861.3's
    /// 25 bytes as media3 keeps them: a type byte, then little-endian 16-bit values — the display primaries' and white
    /// point's chromaticities in 0.00002 steps, the mastering peak in cd/m², its black in 0.0001 cd/m², MaxCLL,
    /// MaxFALL).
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

/// An image's rows (`stride` bytes apart, RGBA) as a frame of `width × height` (none: a size its bytes don't hold).
/// The pixels are opaque (the GL thread writes alpha 1): straight and premultiplied alike.
pub fn frame_of_rows(data: &[u8], width: i32, height: i32, stride: i32) -> Option<VideoFrame> {
    let (w, h, stride) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?, usize::try_from(stride).ok()?);
    if w == 0 || h == 0 || stride < w * 4 || data.len() < stride * (h - 1) + w * 4 {
        return None;
    }
    let mut rgba = vec![0u8; w * h * 4];
    for (y, row) in rgba.chunks_exact_mut(w * 4).enumerate() {
        row.copy_from_slice(&data[y * stride..y * stride + w * 4]);
    }
    Some(VideoFrame::new(width, height, rgba))
}

/// A thumbnail as KompozMediaPlayer gives it (`[width, height]` then straight ARGB pixels) as a frame.
pub fn frame_of_argb(ints: &[i32]) -> Option<VideoFrame> {
    let (&width, &height) = (ints.first()?, ints.get(1)?);
    let pixels = ints.get(2..)?;
    if width <= 0 || height <= 0 || pixels.len() < width as usize * height as usize {
        return None;
    }
    let rgba = pixels[..width as usize * height as usize]
        .iter()
        .flat_map(|&p| {
            let [a, r, g, b] = (p as u32).to_be_bytes();
            [r, g, b, a]
        })
        .collect();
    Some(VideoFrame::new(width, height, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_fall_in_the_contracts_kinds() {
        assert_eq!(classify(2005), SessionErrorKind::Source); // file not found
        assert_eq!(classify(2004), SessionErrorKind::Source); // bad HTTP status
        assert_eq!(classify(3003), SessionErrorKind::Source); // container unsupported
        assert_eq!(classify(2001), SessionErrorKind::Network);
        assert_eq!(classify(2007), SessionErrorKind::Network); // cleartext not permitted
        assert_eq!(classify(4003), SessionErrorKind::Codec);
        assert_eq!(classify(4005), SessionErrorKind::Codec);
        assert_eq!(classify(4006), SessionErrorKind::Unknown); // resources reclaimed
        assert_eq!(classify(1000), SessionErrorKind::Unknown);
        assert_eq!(classify(2000), SessionErrorKind::Unknown);
    }

    #[test]
    fn an_exact_seek_aims_just_before_its_frame() {
        // 30 fps: 1000 ms is frame 30's start (1000 ms): aimed at 999
        assert_eq!(frame_aligned_target(1000, 30.0), 999);
        // 1010 ms is still frame 30
        assert_eq!(frame_aligned_target(1010, 30.0), 999);
        // 1034 ms is frame 31 (1033.33…): aimed at 1032
        assert_eq!(frame_aligned_target(1034, 30.0), 1032);
        // the first frame: the start itself
        assert_eq!(frame_aligned_target(20, 30.0), 0);
        assert_eq!(frame_aligned_target(0, 25.0), 0);
        // 25 fps: 2000 ms is frame 50 (2000): 1999
        assert_eq!(frame_aligned_target(2000, 25.0), 1999);
        // an unknown frame rate: the position
        assert_eq!(frame_aligned_target(1234, 0.0), 1234);
        assert_eq!(frame_aligned_target(1234, f32::NAN), 1234);
    }

    #[test]
    fn a_hardware_frame_is_described_as_media3_says() {
        use kompoz_graphics::video::{ColorRange, ColorTransfer, VideoBuffer};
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
    fn the_pitch_follows_the_speed_unless_kept() {
        assert_eq!(pitch(2.0, true), 1.0);
        assert_eq!(pitch(2.0, false), 2.0);
    }

    #[test]
    fn track_ids_are_exoplayers_indices() {
        assert_eq!(track_indices("1:0"), Some((1, 0)));
        assert_eq!(track_indices("12:3"), Some((12, 3)));
        assert_eq!(track_indices("x:1"), None);
        assert_eq!(track_indices("3"), None);
        assert_eq!(track_type_code(TrackType::TEXT), 2);
    }

    #[test]
    fn texts_cross_nul_ended() {
        assert_eq!(texts(b"a\0bc\0\0"), ["a", "bc", ""]);
        assert!(texts(b"").is_empty());
        let headers = BTreeMap::from([("Authorization".to_string(), "Bearer x".to_string())]);
        assert_eq!(headers_bytes(&headers), b"Authorization\0Bearer x\0");
        assert_eq!(texts_bytes(["a\0b"]), b"a b\0");
    }

    #[test]
    fn tracks_come_ten_texts_each() {
        let bytes = b"1:0\x000\x00\x00en\x000\x000\x0080000\x001\x001\x00audio/mp4a-latm\x00\
                      1:1\x000\x00Commentary\x00fr\x000\x000\x000\x000\x000\x00audio/vnd.dts\x00\
                      0:0\x001\x00\x00\x00480\x00270\x00\x001\x001\x00video/hevc\x00\
                      9:9\x007\x00\x00\x000\x000\x000\x000\x001\x00\x00";
        let t = tracks(bytes);
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].id, "1:0");
        assert_eq!(t[0].r#type, TrackType::AUDIO);
        assert_eq!(t[0].label, None);
        assert_eq!(t[0].language.as_deref(), Some("en"));
        assert_eq!(t[0].bitrate, 80000);
        assert!(t[0].selected);
        assert_eq!(t[1].label.as_deref(), Some("Commentary"));
        assert!(!t[1].selected && !t[1].playable && t[0].playable);
        assert_eq!((t[2].r#type, t[2].width, t[2].height, t[2].bitrate), (TrackType::VIDEO, 480, 270, 0));
        let mimes: Vec<Option<&str>> = t.iter().map(|t| t.sample_mime_type.as_deref()).collect();
        assert_eq!(mimes, [Some("audio/mp4a-latm"), Some("audio/vnd.dts"), Some("video/hevc")]);
        // (an empty MIME type is none)
        let unknown = tracks(b"0:0\x000\x00\x00\x000\x000\x000\x001\x001\x00\x00");
        assert_eq!(unknown[0].sample_mime_type, None);
    }

    /// ExoPlayer plays a sound-only media whose sound no decoder plays silent: the native side's ready is the
    /// MediaCodec engine's error instead (the same rule), a film with such sound plays.
    #[test]
    fn sound_no_decoder_plays_is_an_error_without_a_picture() {
        let dts = b"0:0\x000\x00\x00\x000\x000\x000\x000\x000\x00audio/vnd.dts\x00";
        let mut film = b"0:0\x001\x00\x00\x001920\x001080\x000\x001\x001\x00video/avc\x00".to_vec();
        film.extend_from_slice(b"1:0\x000\x00\x00\x000\x000\x000\x000\x000\x00audio/vnd.dts\x00");
        let sound_only = media_info(&[5000, 0, 0, 0, 0], None, None);
        let message = kompoz_media_engine::unplayable_sound(&tracks(dts), sound_only.has_video).expect("an error");
        assert!(message.starts_with("format not supported") && message.contains("audio/vnd.dts"), "{message}");
        let with_picture = media_info(&[5000, 1920, 1080, 1, 0], None, None);
        assert_eq!(kompoz_media_engine::unplayable_sound(&tracks(&film), with_picture.has_video), None);
        // (opened for its sound only, the film's sound is all there is)
        let audio_only = media_info(&[5000, 0, 0, 0, 0], None, None);
        assert!(kompoz_media_engine::unplayable_sound(&tracks(&film), audio_only.has_video).is_some());
    }

    #[test]
    fn downloads_come_five_texts_each() {
        let bytes = b"http://h/a.m3u8\x001\x001200\x00-1\x00\x00\
                      http://h/b.mpd\x003\x00900\x00900\x00\x00\
                      http://h/c.ism/Manifest\x002\x0010\x00-1\x00\x00\
                      http://h/d.m3u8\x004\x000\x00-1\x00HLS needs :kompoz-media-hls\x00\
                      http://h/e\x009\x000\x000\x00\x00";
        let d = downloads(bytes);
        assert_eq!(d.len(), 4);
        assert_eq!(
            (d[0].uri.as_str(), d[0].state, d[0].bytes_downloaded, d[0].total_bytes),
            ("http://h/a.m3u8", DownloadState::DOWNLOADING, 1200, -1)
        );
        assert_eq!(d[0].progress(), None);
        assert_eq!((d[1].state, d[1].progress()), (DownloadState::COMPLETED, Some(1.0)));
        assert_eq!(d[2].state, DownloadState::PAUSED);
        assert_eq!((d[3].state, d[3].error.as_deref()), (DownloadState::FAILED, Some("HLS needs :kompoz-media-hls")));
        assert_eq!(d[0].error, None);
        assert!(downloads(b"").is_empty());
    }

    #[test]
    fn the_media_is_described_by_numbers_and_two_texts() {
        let info = media_info(&[4010, 480, 270, 1, 1, -1, 2, 48000, 30000], Some("Top".into()), Some("".into()));
        assert_eq!(info.duration_ms, 4010);
        assert_eq!((info.width, info.height, info.has_video, info.has_audio), (480, 270, true, true));
        assert_eq!(info.title.as_deref(), Some("Top"));
        assert_eq!(info.mime_type, None);
        assert_eq!(info.bitrate, None);
        assert_eq!(info.frame_rate, Some(30.0));
        assert_eq!((info.audio_channels, info.audio_sample_rate), (Some(2), Some(48000)));
        let live = media_info(&[0, 0, 0, 0, 1], None, None);
        assert_eq!((live.duration_ms, live.has_video, live.frame_rate), (0, false, None));
    }

    #[test]
    fn timed_metadata_names_id3_frames() {
        let m = timed_metadata(b"\0TXXX\0title\0Kompoz\0", 1500, -1).unwrap();
        assert_eq!(m.scheme_id_uri, ID3_SCHEME);
        assert_eq!((m.value.as_str(), m.id.as_str(), m.data.as_str()), ("TXXX", "title", "Kompoz"));
        assert_eq!((m.presentation_time_ms, m.duration_ms), (1500, 0));
        let e = timed_metadata(b"urn:scte:scte35:2014:xml+bin\x001\x0042\x00cue\x00", 10, 500).unwrap();
        assert_eq!(
            (e.scheme_id_uri.as_str(), e.id.as_str(), e.duration_ms),
            ("urn:scte:scte35:2014:xml+bin", "42", 500)
        );
        assert!(timed_metadata(b"", 0, 0).is_none());
    }

    #[test]
    fn frames_are_read_row_by_row() {
        // 2 × 2, rows 12 bytes apart (4 of padding)
        let data: Vec<u8> = (0..24).collect();
        let f = frame_of_rows(&data, 2, 2, 12).unwrap();
        assert_eq!(f.rgba, [0, 1, 2, 3, 4, 5, 6, 7, 12, 13, 14, 15, 16, 17, 18, 19]);
        assert!(frame_of_rows(&data, 4, 2, 12).is_none());
        assert!(frame_of_rows(&data, 0, 2, 12).is_none());
        let t = frame_of_argb(&[1, 1, 0x80ff0010u32 as i32]).unwrap();
        assert_eq!(t.rgba, [0xff, 0x00, 0x10, 0x80]);
        assert!(frame_of_argb(&[2, 2, 0]).is_none());
    }

    #[test]
    fn the_extension_renderer_mode_is_media3s_number_and_ogg_video_is_told_by_its_name() {
        use kompoz_media_engine::ExtensionRendererMode::{OFF, ON, PREFER};
        assert_eq!([OFF, ON, PREFER].map(extension_renderer_mode), [0, 1, 2]);
        assert!(named_ogg_video("https://example.org/media/clip.OGV?token=1#t=3"));
        assert!(!named_ogg_video("https://example.org/media/song.ogg"));
        assert!(!named_ogg_video("https://example.org/ogv/clip.mp4"));
    }
}
