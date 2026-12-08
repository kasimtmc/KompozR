//! What Android's own media engine (stage 17 V8: `mediacodec`, the NDK's MediaExtractor + MediaCodec + AAudio, no
//! ExoPlayer) decides and reads in plain Rust, built and tested on every host: a track's format (MediaFormat's keys,
//! read into [`TrackFormat`]) as the contract's [`MediaTrack`] and [`MediaInfo`], its colours as V7's
//! [`VideoDescription`](super::media3::VideoDescription) (MediaFormat's colour constants are media3's), Dolby
//! Vision's decoder choice, an in-stream subtitle sample's text, the audio output's timeline (which media time the
//! frame being heard is), and a camera's log encoding named in an MP4's metadata boxes.

use super::media3::VideoDescription;
use kompoz_media_engine::engine::MediaInfo;
use kompoz_media_engine::{
    ColorTransfer, DolbyVisionConfig, DolbyVisionPlayback, LogCurve, MediaTrack, TrackType, YCbCrMatrix,
};
use std::collections::VecDeque;

/// A track's MediaFormat, its keys read (none where the format hasn't the key).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackFormat {
    pub mime: String,
    pub language: Option<String>,
    pub title: Option<String>,
    pub duration_us: Option<i64>,
    pub width: i32,
    pub height: i32,
    pub frame_rate: Option<f32>,
    pub bitrate: Option<i32>,
    pub channels: Option<i32>,
    pub sample_rate: Option<i32>,
    pub rotation: i32,
    /// "sar-width"/"sar-height": the pixels' aspect ratio.
    pub sar: Option<(i32, i32)>,
    pub color_standard: Option<i32>,
    pub color_range: Option<i32>,
    pub color_transfer: Option<i32>,
    pub hdr_static_info: Option<Vec<u8>>,
    /// MediaCodecInfo.CodecProfileLevel's profile (Dolby Vision's a bit flag).
    pub profile: Option<i32>,
    /// "csd-2" of a Dolby Vision track: its dvcC/dvvC record.
    pub dolby_vision_record: Option<Vec<u8>>,
    pub is_default: bool,
    /// The size of the NAL units' length prefix (an `avcC`/`hvcC` record's), 4 unless said.
    pub nal_length_size: usize,
}

/// What kind of track a MIME type is.
pub fn track_kind(mime: &str) -> Option<TrackType> {
    if mime.starts_with("video/") {
        Some(TrackType::VIDEO)
    } else if mime.starts_with("audio/") {
        Some(TrackType::AUDIO)
    } else if is_text(mime) {
        Some(TrackType::TEXT)
    } else {
        None
    }
}

/// Subtitle formats whose samples are texts this engine reads (WebVTT, SubRip, ASS/SSA, 3GPP timed text).
pub fn is_text(mime: &str) -> bool {
    matches!(mime, "text/vtt" | "application/x-subrip" | "text/x-ssa" | "text/x-ass" | "text/3gpp-tt" | "text/plain")
}

/// The contract's id of the extractor's track `index` of `kind` (`v:3`, `a:1`, `t:2`).
pub fn track_id(kind: TrackType, index: usize) -> String {
    let prefix = match kind {
        TrackType::VIDEO => 'v',
        TrackType::AUDIO => 'a',
        TrackType::TEXT => 't',
    };
    format!("{prefix}:{index}")
}

/// The extractor's track index and kind an id names.
pub fn parse_track_id(id: &str) -> Option<(TrackType, usize)> {
    let (kind, index) = id.split_once(':')?;
    let kind = match kind {
        "v" => TrackType::VIDEO,
        "a" => TrackType::AUDIO,
        "t" => TrackType::TEXT,
        _ => return None,
    };
    Some((kind, index.parse().ok()?))
}

/// A container's language (ISO 639-2, as MP4 and Matroska keep it: `fre`, `fra`, `tur`) as BCP 47 says it, its
/// shortest form (`fr`, `tr`: what ExoPlayer's tracks give); none for undetermined.
pub fn bcp47(language: &str) -> Option<String> {
    let l = language.trim().to_ascii_lowercase();
    if l.is_empty() || l == "und" || l == "mis" || l == "zxx" {
        return None;
    }
    const PAIRS: [(&str, &str); 56] = [
        ("eng", "en"),
        ("fre", "fr"),
        ("fra", "fr"),
        ("tur", "tr"),
        ("ger", "de"),
        ("deu", "de"),
        ("spa", "es"),
        ("ita", "it"),
        ("por", "pt"),
        ("rus", "ru"),
        ("jpn", "ja"),
        ("kor", "ko"),
        ("chi", "zh"),
        ("zho", "zh"),
        ("ara", "ar"),
        ("hin", "hi"),
        ("dut", "nl"),
        ("nld", "nl"),
        ("swe", "sv"),
        ("nor", "no"),
        ("dan", "da"),
        ("fin", "fi"),
        ("pol", "pl"),
        ("cze", "cs"),
        ("ces", "cs"),
        ("gre", "el"),
        ("ell", "el"),
        ("heb", "he"),
        ("hun", "hu"),
        ("ind", "id"),
        ("tha", "th"),
        ("vie", "vi"),
        ("ukr", "uk"),
        ("rum", "ro"),
        ("ron", "ro"),
        ("bul", "bg"),
        ("hrv", "hr"),
        ("srp", "sr"),
        ("slo", "sk"),
        ("slk", "sk"),
        ("slv", "sl"),
        ("per", "fa"),
        ("fas", "fa"),
        ("may", "ms"),
        ("msa", "ms"),
        ("cat", "ca"),
        ("baq", "eu"),
        ("eus", "eu"),
        ("glg", "gl"),
        ("ice", "is"),
        ("isl", "is"),
        ("aze", "az"),
        ("kur", "ku"),
        ("ben", "bn"),
        ("urd", "ur"),
        ("tam", "ta"),
    ];
    let (head, rest) = l.split_once(['-', '_']).map_or((l.as_str(), None), |(h, r)| (h, Some(r)));
    let head = PAIRS.iter().find(|(three, _)| *three == head).map_or(head, |(_, two)| two);
    Some(match rest {
        Some(r) => format!("{head}-{}", r.to_ascii_uppercase()),
        None => head.to_string(),
    })
}

/// The track `index` as the contract lists it.
pub fn media_track(index: usize, format: &TrackFormat, selected: bool) -> Option<MediaTrack> {
    let kind = track_kind(&format.mime)?;
    let mut track = MediaTrack::new(track_id(kind, index), kind);
    track.label = format.title.clone();
    track.language = format.language.as_deref().and_then(bcp47);
    if kind == TrackType::VIDEO {
        track.width = format.width;
        track.height = format.height;
    }
    track.bitrate = format.bitrate.unwrap_or(0);
    track.selected = selected;
    Some(track)
}

impl TrackFormat {
    /// The pixels' aspect ratio (1: square).
    pub fn pixel_ratio(&self) -> f32 {
        match self.sar {
            Some((w, h)) if w > 0 && h > 0 => w as f32 / h as f32,
            _ => 1.0,
        }
    }

    /// The picture's size as shown: its pixels' aspect applied, turned.
    pub fn display_size(&self) -> (i32, i32) {
        let w = kompoz_media_engine::engine::display_width(self.width, self.pixel_ratio());
        if (self.rotation / 90) % 2 == 1 { (self.height, w) } else { (w, self.height) }
    }

    /// Its colours (MediaFormat's KEY_COLOR_* and KEY_HDR_STATIC_INFO, the same constants and bytes as media3's
    /// ColorInfo), `bits` the decoder's depth, its turn and pixels.
    pub fn video_description(&self, bits: i32) -> VideoDescription {
        VideoDescription::of(
            self.color_standard.unwrap_or(-1),
            self.color_range.unwrap_or(-1),
            self.color_transfer.unwrap_or(-1),
            bits,
            self.rotation,
            self.pixel_ratio(),
            self.hdr_static_info.as_deref(),
        )
    }

    /// Dolby Vision's configuration (its record, else its profile), if the track is Dolby Vision's.
    pub fn dolby_vision(&self) -> Option<DolbyVisionConfig> {
        if self.mime != "video/dolby-vision" {
            return None;
        }
        self.dolby_vision_record
            .as_deref()
            .and_then(DolbyVisionConfig::parse)
            .or_else(|| self.profile.and_then(DolbyVisionConfig::from_media_codec_profile))
    }
}

/// The decoder a video track gets: its MIME type and the colours its frames are taken as (none: as the decoder's
/// output format says), or why it can't play.
#[derive(Clone, Debug, PartialEq)]
pub enum VideoDecoderChoice {
    Mime { mime: String, colors: Option<(ColorTransfer, kompoz_media_engine::ColorPrimaries, YCbCrMatrix)> },
    Unsupported(String),
}

/// How `format` is decoded, `has_decoder(mime)` saying whether the device decodes a MIME type: Dolby Vision by its
/// decoder, else its base layer in the base's colours (or refused: profile 5), anything else by its own MIME type.
pub fn video_decoder(format: &TrackFormat, has_decoder: impl Fn(&str) -> bool) -> VideoDecoderChoice {
    let Some(dv) = format.dolby_vision() else {
        return VideoDecoderChoice::Mime { mime: format.mime.clone(), colors: None };
    };
    match dv.playback(has_decoder("video/dolby-vision")) {
        DolbyVisionPlayback::DolbyVisionDecoder => {
            VideoDecoderChoice::Mime { mime: "video/dolby-vision".into(), colors: None }
        }
        DolbyVisionPlayback::BaseLayer { mime, transfer, primaries, matrix } if has_decoder(mime) => {
            VideoDecoderChoice::Mime { mime: mime.into(), colors: Some((transfer, primaries, matrix)) }
        }
        DolbyVisionPlayback::BaseLayer { mime, .. } => {
            VideoDecoderChoice::Unsupported(format!("no {mime} decoder for this Dolby Vision stream's base layer"))
        }
        DolbyVisionPlayback::Unsupported(why) => VideoDecoderChoice::Unsupported(why.into()),
    }
}

/// The media's description for the contract, from its tracks' formats (the selected video's and audio's).
pub fn media_info(
    video: Option<&TrackFormat>,
    audio: Option<&TrackFormat>,
    container_mime: Option<String>,
) -> MediaInfo {
    let duration_us = [video, audio].iter().flatten().filter_map(|f| f.duration_us).max().unwrap_or(0);
    let (width, height) = video.map_or((0, 0), TrackFormat::display_size);
    let mut info = MediaInfo::new(duration_us / 1000, width, height);
    info.has_video = video.is_some() && width > 0;
    info.has_audio = audio.is_some();
    info.mime_type = container_mime.or_else(|| video.or(audio).map(|f| f.mime.clone()));
    info.title = video.or(audio).and_then(|f| f.title.clone());
    let bitrate: i64 = [video, audio].iter().flatten().filter_map(|f| f.bitrate).map(i64::from).sum();
    info.bitrate = (bitrate > 0).then_some(bitrate);
    info.frame_rate = video.and_then(|f| f.frame_rate).filter(|r| *r > 0.0);
    info.audio_channels = audio.and_then(|f| f.channels);
    info.audio_sample_rate = audio.and_then(|f| f.sample_rate);
    info
}

/// A subtitle sample's text (MKV/MP4's in-stream subtitles as MediaExtractor gives them), none when empty.
pub fn cue_text(mime: &str, sample: &[u8]) -> Option<String> {
    let text = match mime {
        // 3GPP timed text: a 16-bit length, the UTF-8 text, then style boxes.
        "text/3gpp-tt" => {
            let len = u16::from_be_bytes([*sample.first()?, *sample.get(1)?]) as usize;
            String::from_utf8_lossy(sample.get(2..2 + len)?).into_owned()
        }
        // Matroska's ASS/SSA blocks: ReadOrder, Layer, Style, Name, MarginL, MarginR, MarginV, Effect, Text.
        "text/x-ssa" | "text/x-ass" => {
            let line = String::from_utf8_lossy(sample);
            let text = line.splitn(9, ',').nth(8).unwrap_or(&line).to_string();
            kompoz_media_engine::ass_plain_text(&text)
        }
        // WebVTT cue payloads and SubRip texts: plain lines (tags as they are, as SRT's are shown).
        _ => String::from_utf8_lossy(sample).trim_end_matches('\0').to_string(),
    };
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// Which media time the audio output is playing: the frames handed to the output (by their running count since the
/// stream started) mapped back to media times, piece by piece as they were handed — a piece of decoded audio at
/// its speed, or silence (the media time standing still).
#[derive(Debug, Default)]
pub struct AudioTimeline {
    /// (first frame's running index, its media time in µs, frames, media µs per frame: 0 for silence)
    pieces: VecDeque<(i64, i64, i64, f64)>,
    handed: i64,
}

impl AudioTimeline {
    /// `frames` handed to the output, the first being media time `media_us`, each covering `us_per_frame` of media
    /// (`speed / rate`; 0: silence, nothing of the media).
    pub fn hand(&mut self, frames: i64, media_us: i64, us_per_frame: f64) {
        if frames <= 0 {
            return;
        }
        if let Some(last) = self.pieces.back_mut() {
            // (continuing the last piece: one piece)
            let end = last.1 + (last.2 as f64 * last.3) as i64;
            if (last.3 - us_per_frame).abs() < 1e-9 && (us_per_frame == 0.0 || (end - media_us).abs() <= 1) {
                last.2 += frames;
                self.handed += frames;
                return;
            }
        }
        self.pieces.push_back((self.handed, media_us, frames, us_per_frame));
        self.handed += frames;
        while self.pieces.len() > 256 {
            self.pieces.pop_front();
        }
    }

    /// `frames` handed that aren't any media time (silence before the first piece): counted, nothing mapped.
    pub fn skip(&mut self, frames: i64) {
        self.handed += frames.max(0);
    }

    /// Frames handed so far.
    pub fn handed(&self) -> i64 {
        self.handed
    }

    /// The media time of the frame of running index `frame` (the one being heard), none before anything was
    /// handed; past the end: the end.
    pub fn media_us(&self, frame: i64) -> Option<i64> {
        let first = self.pieces.front()?;
        if frame < first.0 {
            return Some(first.1);
        }
        let piece = self.pieces.iter().rev().find(|p| p.0 <= frame)?;
        let into = (frame - piece.0).min(piece.2);
        Some(piece.1 + (into as f64 * piece.3) as i64)
    }

    /// Everything forgotten (a seek, a flush); the running count goes on.
    pub fn clear(&mut self) {
        self.pieces.clear();
    }
}

/// A camera's log encoding named in an MP4/MOV file's metadata (the `udta`, `meta`, `uuid` and `XMP_` boxes of the
/// file, its `moov` and tracks: where Sony's XAVC XML, Panasonic's, Canon's and phones' camera keys are), read from
/// the file's leading bytes and its last ones (`moov` comes first or last). Only metadata boxes are looked into:
/// coded pictures could hold any bytes.
pub fn log_curve_in_mp4(head: &[u8], tail: &[u8]) -> Option<LogCurve> {
    let mut found = Vec::new();
    collect_metadata(head, 0, &mut found);
    // (the tail: from the first box header that parses — `moov` at the end of a file written in one pass)
    if let Some(at) = tail.windows(4).position(|w| w == b"moov").filter(|&p| p >= 4) {
        collect_metadata(&tail[at - 4..], 0, &mut found);
    }
    LogCurve::detect(&found)
}

fn collect_metadata(data: &[u8], depth: usize, out: &mut Vec<u8>) {
    let mut at = 0;
    while at + 8 <= data.len() && depth < 6 {
        let size32 = u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize;
        let kind = &data[at + 4..at + 8];
        let (header, size) = match size32 {
            1 if at + 16 <= data.len() => {
                (16, u64::from_be_bytes(data[at + 8..at + 16].try_into().unwrap_or([0; 8])) as usize)
            }
            0 => (8, data.len() - at),
            n => (8, n),
        };
        if size < header {
            return;
        }
        let end = (at + size).min(data.len());
        let body = &data[(at + header).min(end)..end];
        match kind {
            b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" | b"edts" => collect_metadata(body, depth + 1, out),
            b"udta" | b"meta" | b"uuid" | b"XMP_" | b"keys" | b"ilst" => {
                out.extend_from_slice(&body[..body.len().min(256 * 1024)]);
                out.push(0);
            }
            _ => {}
        }
        if end >= data.len() || size == 0 {
            return;
        }
        at = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_are_listed_with_ids_the_engine_reads_back() {
        let format = TrackFormat {
            mime: "audio/mp4a-latm".into(),
            language: Some("tur".into()),
            bitrate: Some(128_000),
            ..TrackFormat::default()
        };
        let t = media_track(2, &format, true).unwrap();
        assert_eq!(
            (t.id.as_str(), t.r#type, t.language.as_deref(), t.selected),
            ("a:2", TrackType::AUDIO, Some("tr"), true)
        );
        assert_eq!(
            (bcp47("fre").as_deref(), bcp47("und"), bcp47("pt-br").as_deref()),
            (Some("fr"), None, Some("pt-BR"))
        );
        assert_eq!(parse_track_id("a:2"), Some((TrackType::AUDIO, 2)));
        assert_eq!(parse_track_id("x:2"), None);
        assert!(media_track(0, &TrackFormat { mime: "application/octet-stream".into(), ..format }, false).is_none());
        assert_eq!(track_kind("text/3gpp-tt"), Some(TrackType::TEXT));
    }

    #[test]
    fn the_media_is_described_turned_and_with_its_pixels_shape() {
        let video = TrackFormat {
            mime: "video/avc".into(),
            width: 1440,
            height: 1080,
            sar: Some((4, 3)),
            rotation: 90,
            duration_us: Some(5_000_000),
            frame_rate: Some(25.0),
            ..TrackFormat::default()
        };
        let audio = TrackFormat {
            mime: "audio/opus".into(),
            channels: Some(2),
            sample_rate: Some(48_000),
            duration_us: Some(5_020_000),
            ..TrackFormat::default()
        };
        let info = media_info(Some(&video), Some(&audio), None);
        assert_eq!((info.width, info.height, info.duration_ms), (1080, 1920, 5020));
        assert_eq!((info.audio_channels, info.frame_rate), (Some(2), Some(25.0)));
        let hdr = TrackFormat { color_standard: Some(6), color_transfer: Some(6), color_range: Some(2), ..video };
        let d = hdr.video_description(10);
        assert_eq!((d.color.transfer, d.quarter_turns, d.high_depth), (ColorTransfer::Pq, 1, true));
    }

    #[test]
    fn dolby_vision_goes_to_its_decoder_or_its_base_layer_or_is_refused() {
        let bits: u16 = (8 << 9) | (6 << 3) | 4 | 1;
        let p8 = TrackFormat {
            mime: "video/dolby-vision".into(),
            dolby_vision_record: Some(vec![1, 0, (bits >> 8) as u8, bits as u8, 1 << 4]),
            ..TrackFormat::default()
        };
        assert_eq!(
            video_decoder(&p8, |m| m == "video/dolby-vision"),
            VideoDecoderChoice::Mime { mime: "video/dolby-vision".into(), colors: None }
        );
        assert!(matches!(
            video_decoder(&p8, |m| m == "video/hevc"),
            VideoDecoderChoice::Mime { ref mime, colors: Some((ColorTransfer::Pq, _, _)) } if mime == "video/hevc"
        ));
        let bits5: u16 = (5 << 9) | (6 << 3) | 4 | 1;
        let p5 =
            TrackFormat { dolby_vision_record: Some(vec![1, 0, (bits5 >> 8) as u8, bits5 as u8, 0]), ..p8.clone() };
        assert!(matches!(video_decoder(&p5, |m| m == "video/hevc"), VideoDecoderChoice::Unsupported(_)));
        let hevc = TrackFormat { mime: "video/hevc".into(), ..TrackFormat::default() };
        assert_eq!(
            video_decoder(&hevc, |_| true),
            VideoDecoderChoice::Mime { mime: "video/hevc".into(), colors: None }
        );
    }

    #[test]
    fn subtitle_samples_are_read_as_text() {
        assert_eq!(cue_text("text/3gpp-tt", b"\x00\x02hi\x00\x00\x00\x08styl").as_deref(), Some("hi"));
        assert_eq!(cue_text("text/x-ssa", b"3,0,Default,,0,0,0,,{\\i1}Hi,\\Nthere").as_deref(), Some("Hi,\nthere"));
        assert_eq!(cue_text("application/x-subrip", b"Line one\nLine two").as_deref(), Some("Line one\nLine two"));
        assert_eq!(cue_text("text/vtt", b"  "), None);
    }

    #[test]
    fn the_audio_timeline_maps_heard_frames_to_media_time() {
        let mut t = AudioTimeline::default();
        assert_eq!(t.media_us(0), None);
        // 48 kHz: 4800 frames from 1 s at 1x, then 4800 at 2x, then silence.
        let per = 1_000_000.0 / 48_000.0;
        t.hand(4800, 1_000_000, per);
        t.hand(4800, 1_100_000, 2.0 * per);
        t.hand(480, 0, 0.0);
        assert_eq!(t.media_us(2400), Some(1_050_000));
        assert_eq!(t.media_us(4800 + 2400), Some(1_200_000));
        assert_eq!(t.media_us(9600 + 100), Some(0));
        assert_eq!(t.handed(), 10_080);
        t.clear();
        t.hand(10, 5_000_000, per);
        assert_eq!(t.media_us(10_080), Some(5_000_000));
    }

    #[test]
    fn a_log_encoding_is_found_only_in_metadata_boxes() {
        let boxed = |kind: &[u8], body: &[u8]| {
            let mut b = ((body.len() + 8) as u32).to_be_bytes().to_vec();
            b.extend_from_slice(kind);
            b.extend_from_slice(body);
            b
        };
        let xml = boxed(b"meta", b"<NonRealTimeMeta><CaptureGammaEquation value=\"s-log3-cine\"/>");
        let moov = boxed(b"moov", &[boxed(b"mvhd", &[0; 20]), boxed(b"udta", &xml)].concat());
        let file = [boxed(b"ftyp", b"XAVC"), moov.clone(), boxed(b"mdat", b"v-log in the pictures")].concat();
        assert_eq!(log_curve_in_mp4(&file, &[]), Some(LogCurve::SLog3));
        // (log named only in the coded data: not log)
        let plain = [boxed(b"ftyp", b"isom"), boxed(b"mdat", b"v-log s-log3")].concat();
        assert_eq!(log_curve_in_mp4(&plain, &[]), None);
        // (moov at the end)
        assert_eq!(log_curve_in_mp4(&plain, &moov), Some(LogCurve::SLog3));
    }
}
