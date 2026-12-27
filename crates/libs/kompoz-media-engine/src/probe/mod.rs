//! What a media is, without playing it ([`probe_media`]): its length, its container, its picture's size, codec and
//! colours, its audio and subtitle tracks — what a gallery or a file list shows of each file.
//!
//! One reader of KompozR's own for MP4/QuickTime, Matroska/WebM, MPEG-TS and (stage 19) AVI, MPEG program streams,
//! FLV and ASF, the same on every platform ([`probe_source`]): it reads the containers' headers (a transport or program
//! stream's start and end), little of the file (over HTTP every read is a range request). A local Ogg, FLAC, MP3, WAV
//! or IVF file is read by KompozR's own demuxer (stage 19: [`probe_uri`]). What it doesn't know (an adaptive stream,
//! those over HTTP…) is asked of the platform: Android's MediaExtractor, elsewhere a paused, silent session of the
//! platform's engine.

mod asf;
mod avi;
pub(crate) mod codec;
mod flv;
mod fourcc;
mod input;
mod language;
pub(crate) mod matroska;
pub(crate) mod mp4;
mod ps;
mod session;
mod sources;
mod ts;

pub use input::Budget;
pub(crate) use input::Input;
pub use language::bcp47;
pub use matroska::measured_rate;
pub(crate) use matroska::sound as matroska_sound;
pub(crate) use mp4::sound as mp4_sound;
pub use sources::{Fetched, probe_http, probe_uri};

use crate::downloads::{MediaDownloads, playable_uri};
use crate::engine::{EngineConfig, display_width, make_playback_engine};
use crate::sound::SoundContainer;
use crate::types::{AudioMode, InterruptionMode};
use codec::{Codes, VideoConfig};
use kompoz_coroutines::with_background;
use kompoz_runtime::KotlinProperties;
use kompoz_runtime::kt::KtMap;
use kompoz_video::container::{ByteSource, apply_colors};
use kompoz_video::dynamic::{SampleCodec, hdr10plus_in_sample};
use kompoz_video::{
    ColorPrimaries, ColorTransfer, DolbyVisionConfig, DolbyVisionPlayback, HdrMetadata, LogCurve, VideoColor,
    YCbCrMatrix,
};
use std::collections::BTreeMap;
use std::fmt;

/// What a media is ([`probe_media`]).
///
/// Kotlin: `MediaProbe`
#[derive(Clone, Debug, Default, PartialEq, KotlinProperties)]
pub struct MediaProbe {
    /// Its length in milliseconds; none when unknown or unbounded (a live stream).
    pub duration_ms: Option<i64>,
    /// Its container's MIME type (`video/mp4`, `video/quicktime`, `video/webm`, `audio/mp4`, …), where it is known.
    pub mime_type: Option<String>,
    /// Its picture, if it has one (of several video tracks, the one a player shows).
    pub video: Option<ProbedVideo>,
    /// Its audio tracks, in the file's order.
    pub audio_tracks: Vec<ProbedAudioTrack>,
    /// The subtitle tracks it carries, in the file's order.
    pub subtitle_tracks: Vec<ProbedSubtitleTrack>,
}

/// A media's picture ([`MediaProbe::video`]).
///
/// Kotlin: `ProbedVideo`
#[derive(Clone, Debug, Default, PartialEq, KotlinProperties)]
pub struct ProbedVideo {
    /// Its width as it is shown: turned as the file says, its pixels' aspect ratio applied.
    pub width: i32,
    /// Its height as it is shown.
    pub height: i32,
    /// How many degrees clockwise the stored picture is turned to be shown: 0, 90, 180 or 270 (`width` and `height`
    /// are turned already).
    pub rotation: i32,
    /// Its frames a second: their average over the file where it can be told.
    pub frame_rate: Option<f32>,
    /// Its codec's MIME type, as Android names them (`video/avc`, `video/hevc`, `video/av01`, `video/x-vnd.on2.vp9`,
    /// …); `video/dolby-vision` only for a Dolby Vision stream no other decoder shows right.
    pub mime_type: Option<String>,
    /// Its RFC 6381 codec string (`avc1.640028`, `hvc1.2.4.L153.b0`), where it can be told.
    pub codecs: Option<String>,
    /// Its average bitrate in bits per second, where it can be told.
    pub bitrate: Option<i64>,
    /// The bits of its samples: 8, 10, 12.
    pub bit_depth: Option<i32>,
    /// What light it can show: SDR, or which HDR.
    pub dynamic_range: DynamicRange,
    /// How its values are colours (what the file doesn't say taken as players do: by its height).
    pub color: VideoColor,
    /// The log encoding its camera's metadata names.
    pub log_curve: Option<LogCurve>,
}

/// An audio track of a media ([`MediaProbe::audio_tracks`]).
///
/// Kotlin: `ProbedAudioTrack`
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, KotlinProperties)]
pub struct ProbedAudioTrack {
    /// Its codec's MIME type, as Android names them (`audio/mp4a-latm` for AAC, `audio/opus`, `audio/mpeg`, …).
    pub mime_type: Option<String>,
    pub channels: Option<i32>,
    /// In Hz.
    pub sample_rate: Option<i32>,
    /// A BCP 47 tag, when the media gives one.
    pub language: Option<String>,
    /// The name the media gives it, when it gives one.
    pub label: Option<String>,
    /// Whether the media marks it as played unless another is chosen.
    pub is_default: bool,
}

/// A subtitle track a media carries ([`MediaProbe::subtitle_tracks`]).
///
/// Kotlin: `ProbedSubtitleTrack`
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, KotlinProperties)]
pub struct ProbedSubtitleTrack {
    /// Its format's MIME type (`application/x-subrip`, `text/vtt`, `text/3gpp-tt`, `text/x-ssa`, …).
    pub mime_type: Option<String>,
    /// A BCP 47 tag, when the media gives one.
    pub language: Option<String>,
    /// The name the media gives it, when it gives one.
    pub label: Option<String>,
    /// Whether the media marks it as shown unless another is chosen.
    pub is_default: bool,
}

/// What light a video can show ([`ProbedVideo::dynamic_range`]).
///
/// Kotlin: `DynamicRange`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DynamicRange {
    /// Standard dynamic range (a camera's log footage too: [`ProbedVideo::log_curve`]).
    #[default]
    Sdr,
    /// Hybrid log-gamma.
    Hlg,
    /// PQ (SMPTE ST 2084), with static metadata or none.
    Hdr10,
    /// HDR10 whose frames carry dynamic metadata (SMPTE ST 2094-40).
    Hdr10Plus,
    /// Dolby Vision: its profile (5, 7, 8, 9, 10…) and what its base layer is to a decoder that isn't Dolby's
    /// (0: nothing, 1: HDR10, 2: SDR, 4: HLG, 6: Blu-ray's HDR10).
    ///
    /// Kotlin: `DynamicRange.DolbyVision(profile: Int, compatibilityId: Int)`
    DolbyVision { profile: i32, compatibility_id: i32 },
}

impl DynamicRange {
    /// Whether it is any HDR.
    pub fn is_hdr(&self) -> bool {
        !matches!(self, DynamicRange::Sdr | DynamicRange::DolbyVision { compatibility_id: 2, .. })
    }
}

impl fmt::Display for DynamicRange {
    /// Kotlin's `toString`: an entry's name, `DolbyVision(profile=8, compatibilityId=1)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DynamicRange::DolbyVision { profile, compatibility_id } => {
                write!(f, "DolbyVision(profile={profile}, compatibilityId={compatibility_id})")
            }
            other => write!(f, "{other:?}"),
        }
    }
}

/// [`DynamicRange::DolbyVision`] as Kotlin's `is` / `as` give it (`if (range is DynamicRange.DolbyVision)
/// range.profile`).
///
/// Kotlin: `DynamicRange.DolbyVision`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DynamicRangeDolbyVision {
    profile: i32,
    compatibility_id: i32,
}

impl DynamicRangeDolbyVision {
    /// Its profile.
    pub fn profile(&self) -> i32 {
        self.profile
    }

    /// What its base layer is to a decoder that isn't Dolby's.
    pub fn compatibility_id(&self) -> i32 {
        self.compatibility_id
    }
}

/// Kotlin's `range is DynamicRange.DolbyVision`.
impl kompoz_runtime::kt::KtAs<DynamicRangeDolbyVision> for DynamicRange {
    fn kt_as_safe(&self) -> Option<DynamicRangeDolbyVision> {
        match *self {
            DynamicRange::DolbyVision { profile, compatibility_id } => {
                Some(DynamicRangeDolbyVision { profile, compatibility_id })
            }
            _ => None,
        }
    }
}

/// What looking into a media came to.
// (one is made per probe and taken apart at once: a box would save nothing)
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum ProbeOutcome {
    /// What it is.
    Known(MediaProbe),
    /// It can't be read (missing, refused, cut short, not a media).
    Unreadable,
    /// Not of a kind this way of looking knows: the next one is tried.
    Unknown,
}

/// What `uri` is, without playing it, or none when it can't be read: its length, its container, its picture (size as
/// shown, frame rate, codec, bit depth, dynamic range, colours, a camera's log), its audio and subtitle tracks.
/// `headers` go with its HTTP requests (Kotlin's map). It takes what a player opens: a path, a `file:` URI, an
/// http(s) URL; on Android a `content://` URI, `fd:N` and `asset:///` too, whichever engine plays there.
///
/// The UI thread never waits for it. MP4/QuickTime, Matroska/WebM, MPEG-TS, AVI, MPEG program stream, FLV and ASF files
/// are read by KompozR itself, the same on every platform, their headers alone (a transport or program stream's start
/// and end); local Ogg, FLAC, MP3, WAV and IVF files by KompozR's own demuxer; other media (adaptive streams, those over
/// HTTP…) are asked of the platform, which may tell less: Android's MediaExtractor, elsewhere a paused, silent session
/// of the platform's engine (one at a time on a thread, given up after 15 seconds).
///
/// (stage 20) It may be called from any thread: a coroutine on the UI thread, or a thread of the app's own polling it
/// with an executor of its own — the platform's engine is the process's (a session it opens runs where its engine's
/// sessions live: ExoPlayer's on Java's main thread), its time limits then the wall clock's. Called on such a thread
/// before the platform started, only what KompozR reads itself is told (no engine yet: logged once).
///
/// Kotlin: `probeMedia(uri: String, headers: Map<String, String> = emptyMap()): MediaProbe?`
#[kompoz_runtime::named]
pub async fn probe_media(
    uri: impl Into<String>,
    #[default(KtMap::new())] headers: KtMap<String, String>,
) -> Option<MediaProbe> {
    let asked = uri.into();
    // (one downloaded is read from the device, as it is played: its copy, or through the engine that keeps it)
    let uri = playable_uri(&asked);
    let headers: BTreeMap<String, String> = headers.into_iter().collect();
    // (a session that never plays: other apps' sound goes on)
    let audio_mode = AudioMode { interruption_mode: InterruptionMode::MixWithOthers, ..AudioMode::default() };
    let config = EngineConfig { audio_mode, ..EngineConfig::default() };
    let engine = make_playback_engine(&config);
    let outcome = match engine.media_probe_loader() {
        // (the web's: no thread to block, the page fetches)
        Some(loader) => loader(&uri, &headers).await,
        None => {
            let prober = engine.media_prober();
            let (uri, headers) = (uri.clone(), headers.clone());
            with_background(move || match prober {
                Some(prober) => prober(&uri, &headers),
                None => probe_uri(&uri, &headers),
            })
            .await
        }
    };
    match outcome {
        ProbeOutcome::Known(probe) if lacks(&probe) && engine.plays() => {
            Some(completed(probe, session::probe(engine, config, uri, headers).await))
        }
        ProbeOutcome::Known(probe) => Some(probe),
        ProbeOutcome::Unreadable if !MediaDownloads::is_stored(&asked) => None,
        _ if engine.plays() => session::probe(engine, config, uri, headers).await,
        _ => None,
    }
}

/// Whether an MPEG-TS or program stream file (stage 19: an AVI, FLV or ASF one too) doesn't say what the platform may
/// know: its picture's size (a codec not read here), how long it lasts (a server without ranges).
#[doc(hidden)]
pub fn lacks(probe: &MediaProbe) -> bool {
    let unsized_picture = probe.video.as_ref().is_some_and(|v| v.width <= 0);
    let partial = [ts::MIME, ps::MIME, avi::MIME, flv::MIME, asf::MIME];
    probe.mime_type.as_deref().is_some_and(|m| partial.contains(&m)) && (unsized_picture || probe.duration_ms.is_none())
}

/// `probe` with what only the `platform` knew.
#[doc(hidden)]
pub fn completed(mut probe: MediaProbe, platform: Option<MediaProbe>) -> MediaProbe {
    let Some(platform) = platform else { return probe };
    probe.duration_ms = probe.duration_ms.or(platform.duration_ms);
    if let (Some(v), Some(mut known)) = (&mut probe.video, platform.video)
        && v.width <= 0
    {
        known.mime_type = v.mime_type.take().or(known.mime_type);
        known.frame_rate = v.frame_rate.or(known.frame_rate);
        *v = known;
    }
    probe
}

/// What kind of file `input` is, of those KompozR reads itself.
pub(crate) fn container(input: &mut Input) -> Option<SoundContainer> {
    let magic = input.read(0, 12);
    if magic.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some(SoundContainer::Matroska);
    }
    if matches!(magic.get(4..8)?, b"ftyp" | b"moov" | b"mdat" | b"free" | b"wide" | b"skip" | b"pnot") {
        return Some(SoundContainer::Mp4);
    }
    crate::sound::ts::layout(&input.read(0, 1020)).map(|_| SoundContainer::MpegTs)
}

/// Looks into an MP4/QuickTime, Matroska/WebM, MPEG-TS, AVI, MPEG program stream, FLV or ASF file, spending no more
/// than `budget` ([`ProbeOutcome::Unknown`] for other files).
pub fn probe_source(source: &mut dyn ByteSource, budget: Budget) -> ProbeOutcome {
    let mut input = Input::new(source, budget);
    match container(&mut input) {
        Some(SoundContainer::Matroska) => matroska::read(&mut input),
        Some(SoundContainer::Mp4) => mp4::read(&mut input),
        Some(SoundContainer::MpegTs) => ts::read(&mut input, &budget),
        None => {
            let head = input.read(0, 16);
            match head.as_slice() {
                h if h.len() < 8 => ProbeOutcome::Unreadable,
                [b'R', b'I', b'F', b'F', _, _, _, _, b'A', b'V', b'I', b' ', ..] => avi::read(&mut input),
                [0, 0, 1, 0xBA, ..] => ps::read(&mut input),
                [b'F', b'L', b'V', 1, ..] => flv::read(&mut input),
                h if h == asf::HEADER => asf::read(&mut input),
                _ => ProbeOutcome::Unknown,
            }
        }
    }
}

/// (stage 19) What KompozR's own demuxer read of a file, as a probe tells it.
pub(crate) fn of_demuxed(d: &crate::software_video::demux::Demuxed) -> MediaProbe {
    use crate::types::TrackType;
    let listed = |id: u64| d.tracks.iter().find(|t| t.id == id);
    let video = d.video.as_ref().map(|v| {
        let (width, height) = v.display_size();
        let mime = listed(v.id).and_then(|t| t.mime.clone()).or_else(|| v.codec.map(|c| c.mime().to_string()));
        ProbedVideo {
            width,
            height,
            rotation: v.hints.quarter_turns.rem_euclid(4) * 90,
            frame_rate: v.frame_rate,
            mime_type: mime,
            ..ProbedVideo::default()
        }
    });
    let audio_tracks = d
        .tracks
        .iter()
        .filter(|t| t.kind == TrackType::AUDIO)
        .map(|t| {
            let sound = d.sound.iter().find(|s| s.id == t.id);
            ProbedAudioTrack {
                mime_type: t.mime.clone(),
                channels: sound.map(|s| s.channels as i32).filter(|c| *c > 0),
                sample_rate: sound.and_then(|s| i32::try_from(s.rate).ok()).filter(|r| *r > 0),
                language: t.language.clone(),
                label: t.label.clone(),
                is_default: t.default,
            }
        })
        .collect();
    let subtitle_tracks = d
        .tracks
        .iter()
        .filter(|t| t.kind == TrackType::TEXT)
        .map(|t| ProbedSubtitleTrack {
            mime_type: t.mime.clone(),
            language: t.language.clone(),
            label: t.label.clone(),
            is_default: t.default,
        })
        .collect();
    let mime = if video.is_some() { d.container.mime(d.webm) } else { d.container.sound_mime(d.webm) };
    MediaProbe {
        duration_ms: (d.duration_us > 0).then_some((d.duration_us + 500) / 1000),
        mime_type: Some(mime.into()),
        video,
        audio_tracks,
        subtitle_tracks,
    }
}

/// (stage 19) A picture of which a container says only its codec, size and frame rate (AVI's, a program stream's,
/// FLV's, ASF's): its colours as players take them by its height.
fn plain_video(input: &mut Input, mime: Option<&str>, width: i32, height: i32, frame_rate: Option<f32>) -> ProbedVideo {
    let found = FoundVideo {
        mime: mime.map(Into::into),
        codec: None,
        config: VideoConfig::default(),
        width,
        height,
        rotation: 0,
        pixel_aspect: None,
        frame_rate: frame_rate.filter(|r| r.is_finite() && *r > 0.0),
        bitrate: None,
        codes: Codes::default(),
        hdr: None,
        dolby_vision: None,
        dolby_vision_entry: None,
        log: None,
        samples: Samples::new(),
        hdr10plus: false,
    };
    finish_video(input, found)
}

impl DynamicRange {
    /// What `color` shows (Dolby Vision and HDR10+ aren't told by it).
    fn of(color: &VideoColor) -> DynamicRange {
        match color.transfer {
            ColorTransfer::Hlg => DynamicRange::Hlg,
            ColorTransfer::Pq | ColorTransfer::Linear => DynamicRange::Hdr10,
            ColorTransfer::Sdr | ColorTransfer::Curve(_) | ColorTransfer::Log(_) => DynamicRange::Sdr,
        }
    }
}

impl ProbedVideo {
    /// What a decoder's configuration (Android's `csd-0`, for this video's `mime_type`) says of what isn't known yet:
    /// the codec string, the bit depth, the frame rate, and its colours unless `colors_known`.
    #[doc(hidden)]
    pub fn complete_from(&mut self, config: &[u8], colors_known: bool) {
        let said = codec::decoder_config(self.mime_type.as_deref().unwrap_or_default(), config);
        self.codecs = self.codecs.take().or(said.codecs);
        self.bit_depth = self.bit_depth.or(said.bit_depth);
        self.frame_rate = self.frame_rate.or(said.frame_rate);
        if !colors_known && said.size.is_some() {
            let code = |c: Option<u8>| c.unwrap_or(2);
            let stored = said.size.map_or(0, |s| s.1 as i32);
            let c = said.codes;
            let full = c.full_range.unwrap_or(false);
            self.color = VideoColor::from_h273(code(c.primaries), code(c.transfer), code(c.matrix), full, stored);
            self.dynamic_range = DynamicRange::of(&self.color);
        }
    }
}

/// Samples in the file: where each is, its size.
type Samples = Vec<(u64, u32)>;

/// How much of a sample is read for what comes before its picture.
const SAMPLE_HEAD: u64 = 64 * 1024;

/// What a container says of its video track.
struct FoundVideo {
    mime: Option<String>,
    codec: Option<SampleCodec>,
    config: VideoConfig,
    /// Its size as stored.
    width: i32,
    height: i32,
    rotation: i32,
    pixel_aspect: Option<f64>,
    frame_rate: Option<f32>,
    bitrate: Option<i64>,
    codes: Codes,
    hdr: Option<HdrMetadata>,
    dolby_vision: Option<DolbyVisionConfig>,
    /// Its sample entry where that is Dolby Vision's own (`dvh1`…).
    dolby_vision_entry: Option<String>,
    log: Option<LogCurve>,
    /// Its first samples (none where they can't be looked into).
    samples: Samples,
    /// HDR10+ found beside the samples.
    hdr10plus: bool,
}

/// The video as it is told: what the container doesn't say from the codec's configuration, then from the first
/// samples.
fn finish_video(input: &mut Input, mut v: FoundVideo) -> ProbedVideo {
    if let Some(codec) = v.codec
        && v.config.size.is_none()
        && let Some(&(at, size)) = v.samples.first()
    {
        let sample = input.read(at, u64::from(size).min(SAMPLE_HEAD));
        codec::read_sample_parameters(&sample, codec, &mut v.config);
    }
    if (v.width <= 0 || v.height <= 0)
        && let Some((w, h)) = v.config.size
    {
        (v.width, v.height) = (w as i32, h as i32);
    }
    let codes = v.codes.or(v.config.codes);
    let code = |c: Option<u8>| c.unwrap_or(2);
    let mut color = VideoColor::from_h273(
        code(codes.primaries),
        code(codes.transfer),
        code(codes.matrix),
        codes.full_range.unwrap_or(false),
        v.height,
    );
    color.hdr = v.hdr;
    // (Dolby Vision that doesn't say: its base layer's colours, PQ's where only Dolby's decoders read it)
    let mut dolby_only = false;
    if let Some(dv) = v.dolby_vision {
        let base = match dv.playback(false) {
            DolbyVisionPlayback::BaseLayer { transfer, primaries, matrix, .. } => (transfer, primaries, matrix),
            _ => {
                dolby_only = true;
                (ColorTransfer::Pq, ColorPrimaries::Bt2020, YCbCrMatrix::Bt2020)
            }
        };
        if codes.transfer.is_none() {
            apply_colors(&mut color, Some(base), None);
        }
    }
    apply_colors(&mut color, None, v.log);
    let dynamic_range = match (v.dolby_vision, color.transfer) {
        (Some(dv), _) => {
            DynamicRange::DolbyVision { profile: dv.profile.into(), compatibility_id: dv.bl_compatibility.into() }
        }
        (None, ColorTransfer::Hlg) => DynamicRange::Hlg,
        (None, ColorTransfer::Pq) => {
            let in_samples = |codec| {
                v.samples.iter().take(3).any(|&(at, size)| {
                    let sample = input.read(at, u64::from(size).min(SAMPLE_HEAD));
                    hdr10plus_in_sample(&sample, codec, v.config.length_size).is_some()
                })
            };
            let plus = v.hdr10plus || v.codec.is_some_and(in_samples);
            if plus { DynamicRange::Hdr10Plus } else { DynamicRange::Hdr10 }
        }
        _ => DynamicRange::Sdr,
    };
    let (mut mime_type, mut codecs) = (v.mime, v.config.codecs);
    if let Some(dv) = v.dolby_vision
        && (dolby_only || v.dolby_vision_entry.is_some())
    {
        let entry = v.dolby_vision_entry.as_deref().unwrap_or(match v.codec {
            Some(SampleCodec::H264) => "dva1",
            Some(SampleCodec::Av1) => "dav1",
            _ => "dvh1",
        });
        mime_type = Some("video/dolby-vision".into());
        codecs = Some(format!("{entry}.{:02}.{:02}", dv.profile, dv.level));
    }
    let (w, h) = v.config.pixel_aspect.unwrap_or((1, 1));
    let aspect = v.pixel_aspect.unwrap_or(f64::from(w) / f64::from(h));
    // (a shape no video has is damage)
    let aspect = if (0.01..=100.0).contains(&aspect) { aspect } else { 1.0 };
    let shown = (display_width(v.width, aspect as f32), v.height);
    let (width, height) = if v.rotation % 180 == 90 { (shown.1, shown.0) } else { shown };
    ProbedVideo {
        width,
        height,
        rotation: v.rotation,
        frame_rate: v.frame_rate.or(v.config.frame_rate),
        mime_type,
        codecs,
        bitrate: v.bitrate,
        bit_depth: v.config.bit_depth,
        dynamic_range,
        color,
        log_curve: v.log,
    }
}

/// `duration` ticks of a clock of `timescale` a second, in ms.
fn millis(duration: u64, timescale: u32) -> Option<i64> {
    let scale = u128::from(timescale);
    (scale > 0).then(|| i64::try_from((u128::from(duration) * 1000 + scale / 2) / scale).ok())?
}

/// A text a file keeps (its ending NULs left out; none when empty).
pub(crate) fn text(b: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(b);
    let text = text.trim_matches('\0').trim();
    (!text.is_empty()).then(|| text.to_string())
}

#[cfg(test)]
mod tests;
