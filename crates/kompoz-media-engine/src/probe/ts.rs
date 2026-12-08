//! MPEG-TS files: their tables and the start of each stream say what they carry, the last times at their end how long
//! they last.

use super::codec::{self, VideoConfig};
use super::input::{Budget, Input};
use super::{FoundVideo, MediaProbe, ProbeOutcome, ProbedSubtitleTrack, Samples, finish_video, measured_rate};
use crate::sound::ts::{Kind, Stream, last_times, micros, scan, since};
use crate::sound::{scan_limit, ts_tracks};
use kompoz_graphics::video::DolbyVisionConfig;
use kompoz_graphics::video::dynamic::{SampleCodec, hdr10plus_in_sample};

/// As Android names the container.
pub const MIME: &str = "video/mp2ts";
/// The end of a file looked into for its last times.
const TAIL: u64 = 1 << 20;
/// How many pictures' times tell the frame rate.
const PICTURES: usize = 24;
/// A length no file has: that of one whose end isn't known.
const ENDLESS: u64 = u64::MAX / 4;

fn sample_codec(stream: &Stream) -> Option<SampleCodec> {
    match stream.mime {
        Some("video/avc") => Some(SampleCodec::H264),
        Some("video/hevc") => Some(SampleCodec::Hevc),
        _ => None,
    }
}

/// Looks into an MPEG-TS file.
pub fn read(input: &mut Input, budget: &Budget) -> ProbeOutcome {
    let mut config = VideoConfig { length_size: 4, ..VideoConfig::default() };
    let mut hdr10plus = false;
    let mut left = PICTURES * 4;
    let found = scan(input, scan_limit(budget), PICTURES, &mut |stream, picture| {
        left = left.saturating_sub(1);
        match (stream.mime, sample_codec(stream)) {
            (_, Some(codec)) => {
                hdr10plus |= hdr10plus_in_sample(picture, codec, 4).is_some();
                if config.size.is_none() {
                    config = codec::decoder_config(stream.mime.unwrap_or_default(), picture);
                }
            }
            (Some("video/mpeg" | "video/mpeg2"), _) => config = codec::mpeg_video(picture),
            // (not read here)
            _ => return true,
        }
        config.size.is_some() || left == 0
    });
    // (no tables: whatever it is, the platform may know)
    let Some(found) = found else { return ProbeOutcome::Unknown };
    let streams = &found.streams;
    let video = streams.iter().find(|s| s.kind == Kind::Video);
    let audio_tracks: Vec<_> = ts_tracks(streams).into_iter().map(|t| t.track).collect();
    if video.is_none() && audio_tracks.is_empty() {
        return ProbeOutcome::Unknown;
    }
    let first = video.and_then(|v| v.first).or_else(|| streams.iter().find_map(|s| s.first));
    let times = found.pictures.iter().map(|t| micros(since(first.unwrap_or(0), *t))).collect();
    let frame_rate = config.frame_rate.or_else(|| measured_rate(times, 1_000));
    let duration_ms = first.filter(|_| input.len() < ENDLESS).and_then(|zero| {
        let pids: Vec<u16> = streams.iter().filter(|s| s.kind != Kind::Text).map(|s| s.pid).collect();
        let ends = last_times(input, found.layout, &pids, zero, TAIL);
        // (each stream ends as its last picture or frame does)
        let end = streams.iter().filter(|s| s.kind != Kind::Text).zip(ends).filter_map(|(s, end)| {
            let lasts = match s.kind {
                Kind::Video => frame_rate.map_or(0, |r| (90_000.0 / r) as i64),
                _ => s.header.map_or(0, |h| (h.duration_us() * 0.09) as i64),
            };
            Some(end? + lasts)
        });
        let start = streams.iter().filter_map(|s| s.first).map(|t| since(zero, t)).min()?;
        Some((micros(end.max()? - start) + 500) / 1000)
    });
    let subtitles = streams.iter().filter(|s| s.kind == Kind::Text);
    let subtitle_tracks = subtitles.map(|s| ProbedSubtitleTrack {
        mime_type: s.mime.map(Into::into),
        language: s.language.clone(),
        ..ProbedSubtitleTrack::default()
    });
    let subtitle_tracks = subtitle_tracks.collect();
    let video = video.map(|s| {
        let (width, height) = config.size.map_or((0, 0), |(w, h)| (w as i32, h as i32));
        let found = FoundVideo {
            mime: s.mime.map(Into::into),
            codec: sample_codec(s),
            width,
            height,
            rotation: 0,
            pixel_aspect: None,
            frame_rate,
            bitrate: None,
            codes: config.codes,
            hdr: None,
            dolby_vision: s.dolby_vision.as_deref().and_then(DolbyVisionConfig::parse),
            dolby_vision_entry: None,
            log: None,
            samples: Samples::new(),
            hdr10plus,
            config,
        };
        finish_video(input, found)
    });
    ProbeOutcome::Known(MediaProbe {
        duration_ms: duration_ms.filter(|ms| *ms > 0),
        mime_type: Some(MIME.into()),
        video,
        audio_tracks,
        subtitle_tracks,
    })
}
