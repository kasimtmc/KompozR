//! What Android's own media engine (stage 17 V8: `mediacodec`, the NDK's MediaExtractor + MediaCodec + AAudio, no
//! ExoPlayer) decides and reads in plain Rust, built and tested on every host: a track's format (MediaFormat's keys,
//! read into [`TrackFormat`]) as the contract's [`MediaTrack`] and [`MediaInfo`], its colours as V7's
//! [`VideoDescription`](super::wire::VideoDescription) (MediaFormat's colour constants are media3's), Dolby
//! Vision's decoder choice, an in-stream subtitle sample's text, the audio output's timeline (which media time the
//! frame being heard is), and a camera's log encoding named in an MP4's metadata boxes.

use super::wire::VideoDescription;
use kompoz_media_engine::engine::MediaInfo;
use kompoz_media_engine::sound::{ContainerSound, DTS_EXPRESS, SoundContainer, SoundTrack};
use kompoz_media_engine::{
    ColorTransfer, DolbyVisionConfig, DynamicRange, MediaProbe, MediaTrack, ProbedAudioTrack, ProbedSubtitleTrack,
    ProbedVideo, TrackType, YCbCrMatrix,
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
    /// "track-id": the container's number for it, where the extractor tells (MP4's does).
    pub track_id: Option<i32>,
    /// The size of the NAL units' length prefix (an `avcC`/`hvcC` record's), 4 unless said.
    pub nal_length_size: usize,
    /// "csd-0": its codec's configuration.
    pub configuration: Option<Vec<u8>>,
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

pub use kompoz_media_engine::bcp47;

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
    track.sample_mime_type = Some(format.mime.clone()).filter(|m| !m.is_empty());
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

/// Where the indices of the tracks the engine reads from the container itself start (the contract's `a:1000`, `t:1000`…;
/// MediaExtractor's tracks are below).
pub const CONTAINER_TRACK: usize = 1000;

/// What a sound track's MIME type names, however an extractor spells it: tracks of one kind are told apart by their
/// order alone.
fn sound_kind(mime: &str) -> &str {
    match mime {
        "audio/mpeg" | "audio/mpeg-L1" | "audio/mpeg-L2" => "audio/mpeg",
        "audio/mp4a-latm" | "audio/aac" | "audio/aac-adts" => "audio/mp4a-latm",
        _ if mime.starts_with("audio/eac3") => "audio/eac3",
        _ if mime.starts_with("audio/") && mime.contains("dts") => "audio/vnd.dts",
        _ => mime,
    }
}

/// (stage 18 B) A media's sound tracks, in the container's order: each one's index (the extractor's, or from
/// [`CONTAINER_TRACK`] on that of the container's track the engine reads itself) and what it really is. MediaExtractor
/// leaves out Matroska's AC-3, E-AC-3 and DTS, MPEG-TS's DTS and all but one of a transport stream's tracks, and takes
/// MP4's DTS under the generic `mp4a` entry for AAC.
pub fn sound_tracks(formats: &[TrackFormat], sound: Option<&ContainerSound>) -> Vec<(usize, TrackFormat)> {
    let is_sound = |i: &usize| track_kind(&formats[*i].mime) == Some(TrackType::AUDIO);
    let mut left: Vec<usize> = (0..formats.len()).filter(is_sound).collect();
    let Some(sound) = sound else { return left.into_iter().map(|i| (i, formats[i].clone())).collect() };
    let container = sound.container();
    let tracks = &sound.tracks;
    fn kind(t: &SoundTrack) -> Option<&str> {
        t.track.mime_type.as_deref().map(sound_kind)
    }
    let mut pairs: Vec<Option<usize>> = vec![None; tracks.len()];
    let mut pair = |n: usize, i: Option<usize>, left: &mut Vec<usize>| {
        pairs[n] = pairs[n].or(i);
        left.retain(|l| Some(*l) != i);
    };
    let numbered = container == SoundContainer::Mp4 && formats.iter().any(|f| f.track_id.is_some());
    if numbered {
        // (a codec the extractor doesn't know is a track of no kind: its samples can be read all the same)
        for (n, t) in tracks.iter().enumerate() {
            let this = |f: &TrackFormat| f.track_id.is_some_and(|id| i64::from(id) == t.id as i64);
            let other = |f: &TrackFormat| matches!(track_kind(&f.mime), Some(TrackType::VIDEO | TrackType::TEXT));
            pair(n, formats.iter().position(|f| this(f) && !other(f)), &mut left);
        }
    } else if container != SoundContainer::MpegTs && left.len() == tracks.len() {
        for (n, i) in left.clone().into_iter().enumerate() {
            pair(n, Some(i), &mut left);
        }
    } else {
        for (n, t) in tracks.iter().enumerate() {
            let same = |i: &&usize| Some(sound_kind(&formats[**i].mime)) == kind(t);
            // (which of a transport stream's tracks of one kind the extractor took isn't told: the engine reads them)
            let several =
                container == SoundContainer::MpegTs && tracks.iter().filter(|o| kind(o) == kind(t)).count() > 1;
            if several && t.coding.is_some() {
                let theirs: Vec<usize> = left.iter().filter(same).copied().collect();
                left.retain(|l| !theirs.contains(l));
            } else if let Some(i) = left.iter().find(same).copied() {
                pair(n, Some(i), &mut left);
            }
        }
        // (a codec only the extractor can name)
        for (n, _) in tracks.iter().enumerate().filter(|t| kind(t.1).is_none()) {
            pair(n, left.first().copied(), &mut left);
        }
    }
    let mut out: Vec<(usize, TrackFormat)> = Vec::new();
    for (n, t) in tracks.iter().enumerate() {
        let mut f = pairs[n].map_or_else(TrackFormat::default, |i| formats[i].clone());
        // (MP4's object type over the extractor's word: what has AC-3 or DTS in it is no AAC)
        let told = matches!(kind(t), Some("audio/ac3" | "audio/eac3" | "audio/vnd.dts"));
        let wrong = told && container == SoundContainer::Mp4 && kind(t) != Some(sound_kind(&f.mime));
        if wrong || track_kind(&f.mime) != Some(TrackType::AUDIO) {
            f.mime = t.track.mime_type.clone().unwrap_or_else(|| "audio/unknown".into());
        }
        f.language = f.language.filter(|l| bcp47(l).is_some()).or(t.track.language.clone());
        f.title = f.title.or(t.track.label.clone());
        f.channels = f.channels.or(t.track.channels);
        f.sample_rate = f.sample_rate.or(t.track.sample_rate);
        f.is_default = t.track.is_default;
        out.push((pairs[n].unwrap_or(CONTAINER_TRACK + n), f));
    }
    out.extend(left.into_iter().map(|i| (i, formats[i].clone())));
    out
}

/// The decoder a sound track gets.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundDecoder {
    pub mime: String,
    /// It plays DTS-HD's core alone: it is given nothing else.
    pub core_only: bool,
}

/// How the sound track `index` of `format` is decoded, none where it can't be: `has_decoder(mime)` says whether the
/// device decodes a MIME type.
pub fn sound_decoder(
    index: usize,
    format: &TrackFormat,
    sound: Option<&ContainerSound>,
    has_decoder: impl Fn(&str) -> bool,
) -> Option<SoundDecoder> {
    if let Some(n) = index.checked_sub(CONTAINER_TRACK) {
        sound?
            .tracks
            .get(n)
            .filter(|t| t.coding.is_some() && sound.is_some_and(|s| s.container() != SoundContainer::Mp4))?;
    }
    let with = |mime: &str, core_only: bool| has_decoder(mime).then(|| SoundDecoder { mime: mime.into(), core_only });
    with(&format.mime, false).or_else(|| match format.mime.as_str() {
        "audio/vnd.dts.hd" => with("audio/vnd.dts", true),
        DTS_EXPRESS => with("audio/vnd.dts.hd", false),
        _ => None,
    })
}

/// The sound track played unless another is chosen: the first of those that can be that the media marks as its
/// default, else the first that can.
pub fn default_sound(tracks: &[(usize, TrackFormat)], plays: impl Fn(usize, &TrackFormat) -> bool) -> Option<usize> {
    let playable = || tracks.iter().filter(|t| plays(t.0, &t.1));
    playable().find(|t| t.1.is_default).or_else(|| playable().next()).map(|t| t.0)
}

/// Sound of more than two channels (Android's order: front left and right, centre, low, back left and right, side left
/// and right) mixed into two, as ITU-R BS.775 does, quiet enough never to clip; the low channel left out.
pub fn mix_to_stereo(samples: &[f32], channels: usize, out: &mut Vec<f32>) {
    const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;
    // (how much of each channel goes left and right)
    let gains: &[(f32, f32)] = match channels {
        3 => &[(1.0, 0.0), (0.0, 1.0), (HALF, HALF)],
        4 => &[(1.0, 0.0), (0.0, 1.0), (HALF, 0.0), (0.0, HALF)],
        5 => &[(1.0, 0.0), (0.0, 1.0), (HALF, HALF), (HALF, 0.0), (0.0, HALF)],
        6 => &[(1.0, 0.0), (0.0, 1.0), (HALF, HALF), (0.0, 0.0), (HALF, 0.0), (0.0, HALF)],
        7 => &[(1.0, 0.0), (0.0, 1.0), (HALF, HALF), (0.0, 0.0), (HALF, 0.0), (0.0, HALF), (0.5, 0.5)],
        _ => &[(1.0, 0.0), (0.0, 1.0), (HALF, HALF), (0.0, 0.0), (HALF, 0.0), (0.0, HALF), (HALF, 0.0), (0.0, HALF)],
    };
    let whole: f32 = gains.iter().map(|g| g.0).sum();
    for frame in samples.chunks_exact(channels.max(1)) {
        let (l, r) = frame.iter().zip(gains).fold((0.0, 0.0), |(l, r), (s, g)| (l + s * g.0, r + s * g.1));
        out.extend([l / whole, r / whole]);
    }
}

/// What the extractor says of a media, for `probe_media` (none without a track it knows): `container` the file's MIME
/// type.
pub fn media_probe(formats: &[TrackFormat], container: Option<String>) -> Option<MediaProbe> {
    let of = |kind: TrackType| formats.iter().filter(move |f| track_kind(&f.mime) == Some(kind));
    let video = of(TrackType::VIDEO).next().map(|f| {
        let (width, height) = f.display_size();
        let color = f.video_description(0).color;
        let mut v = ProbedVideo {
            width,
            height,
            rotation: f.rotation.rem_euclid(360) / 90 * 90,
            frame_rate: f.frame_rate.filter(|r| *r > 0.0),
            mime_type: Some(f.mime.clone()),
            bitrate: f.bitrate.filter(|b| *b > 0).map(i64::from),
            dynamic_range: match color.transfer {
                ColorTransfer::Hlg => DynamicRange::Hlg,
                ColorTransfer::Pq => DynamicRange::Hdr10,
                _ => DynamicRange::Sdr,
            },
            color,
            ..ProbedVideo::default()
        };
        v.complete_from(f.configuration.as_deref().unwrap_or_default(), f.color_transfer.is_some());
        if let Some(dv) = f.dolby_vision() {
            v.dynamic_range =
                DynamicRange::DolbyVision { profile: dv.profile.into(), compatibility_id: dv.bl_compatibility.into() };
        }
        v
    });
    let one = of(TrackType::AUDIO).count() == 1;
    let audio_tracks: Vec<_> = of(TrackType::AUDIO)
        .map(|f| ProbedAudioTrack {
            mime_type: Some(f.mime.clone()),
            channels: f.channels.filter(|c| *c > 0),
            sample_rate: f.sample_rate.filter(|r| *r > 0),
            language: f.language.as_deref().and_then(bcp47),
            label: f.title.clone(),
            is_default: f.is_default || one,
        })
        .collect();
    // (captions too, which the engine's player leaves out)
    let text = formats.iter().filter(|f| is_text(&f.mime) || f.mime.starts_with("text/"));
    let subtitle_tracks: Vec<_> = text
        .map(|f| ProbedSubtitleTrack {
            mime_type: Some(f.mime.clone()),
            language: f.language.as_deref().and_then(bcp47),
            label: f.title.clone(),
            is_default: f.is_default,
        })
        .collect();
    if video.is_none() && audio_tracks.is_empty() && subtitle_tracks.is_empty() {
        return None;
    }
    let duration_us = formats.iter().filter_map(|f| f.duration_us).max().filter(|us| *us > 0);
    Some(MediaProbe {
        duration_ms: duration_us.map(|us| (us + 500) / 1000),
        mime_type: container,
        video,
        audio_tracks,
        subtitle_tracks,
    })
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
    // (the decision every engine makes: kompoz-graphics' DolbyVisionConfig::decide)
    match dv.decide(has_decoder("video/dolby-vision"), &has_decoder) {
        Ok(None) => VideoDecoderChoice::Mime { mime: "video/dolby-vision".into(), colors: None },
        Ok(Some(colors)) => {
            VideoDecoderChoice::Mime { mime: dv.base_mime().unwrap_or("video/hevc").into(), colors: Some(colors) }
        }
        Err(why) => VideoDecoderChoice::Unsupported(why),
    }
}

/// What a device decoder must support to decode a video track, as MediaCodecList says it
/// (MediaCodecInfo.CodecProfileLevel's profiles).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceProfiles {
    /// Any decoder of the MIME type (the track's profile and depth unknown, or every decoder of the type plays them).
    Any,
    /// A decoder listing one of these profiles (or listing none: it says nothing of them).
    OneOf(Vec<i32>),
    /// None: no profile of Android's names it (AV1's High and Professional, 12-bit AV1).
    Unnamed,
}

// MediaCodecInfo.CodecProfileLevel's AV1 and VP9 profiles.
const AV1_MAIN8: i32 = 0x1;
const AV1_MAIN10: i32 = 0x2;
const AV1_MAIN10_HDR10: i32 = 0x1000;
const AV1_MAIN10_HDR10_PLUS: i32 = 0x2000;
const VP9_PROFILE1: i32 = 0x2;
const VP9_PROFILE2: i32 = 0x4;
const VP9_PROFILE3: i32 = 0x8;
const VP9_PROFILE2_HDR: i32 = 0x1000;
const VP9_PROFILE3_HDR: i32 = 0x2000;
const VP9_PROFILE2_HDR10_PLUS: i32 = 0x4000;
const VP9_PROFILE3_HDR10_PLUS: i32 = 0x8000;
// (and HEVC's Main 10 profiles)
const HEVC_MAIN10: i32 = 0x2;
const HEVC_MAIN10_HDR10: i32 = 0x1000;
const HEVC_MAIN10_HDR10_PLUS: i32 = 0x2000;

/// (stage 18) Whether `format`'s pictures have more than 8 bits, as its transfer (PQ, HLG) or its codec's
/// configuration or profile says (AV1's `av1C` or profile, VP9's profile 2 or 3, HEVC's Main 10): a device decoder
/// then hands 10-bit frames (P010), which an image reader of 8-bit YUV refuses — an SDR 10-bit AV1 gave no frame
/// where the frames are read in memory.
pub fn high_depth(format: &TrackFormat) -> bool {
    if matches!(format.color_transfer, Some(6 | 7)) {
        return true;
    }
    match (format.mime.as_str(), device_profiles(format)) {
        ("video/av01", DeviceProfiles::OneOf(profiles)) => !profiles.contains(&AV1_MAIN8),
        ("video/x-vnd.on2.vp9", DeviceProfiles::OneOf(profiles)) => !profiles.contains(&VP9_PROFILE1),
        ("video/hevc", _) => matches!(format.profile, Some(HEVC_MAIN10 | HEVC_MAIN10_HDR10 | HEVC_MAIN10_HDR10_PLUS)),
        _ => false,
    }
}

/// The profiles a device decoder of `format`'s MIME type must list to decode it: AV1's from its `av1C` (csd-0: the
/// sequence's profile and depth), else the extractor's profile; VP9's from the extractor's profile, else its
/// `vpcC` (MP4) or Matroska's CodecPrivate (its profile feature). A decoder of a higher profile decodes the lower
/// ones (Main10 decodes 8 bits; VP9's profile 3 decodes 2's and 1's).
pub fn device_profiles(format: &TrackFormat) -> DeviceProfiles {
    const AV1_10_BIT: [i32; 3] = [AV1_MAIN10, AV1_MAIN10_HDR10, AV1_MAIN10_HDR10_PLUS];
    match format.mime.as_str() {
        "video/av01" => {
            let av1c = format.configuration.as_deref().filter(|c| c.len() >= 4 && c[0] & 0x80 != 0);
            if let Some(c) = av1c {
                let (profile, high, twelve) = (c[1] >> 5, c[2] & 0x40 != 0, c[2] & 0x20 != 0);
                return match (profile, high, twelve) {
                    (0, false, _) => DeviceProfiles::OneOf([&[AV1_MAIN8][..], &AV1_10_BIT].concat()),
                    (0, true, false) => DeviceProfiles::OneOf(AV1_10_BIT.to_vec()),
                    _ => DeviceProfiles::Unnamed,
                };
            }
            match format.profile {
                Some(AV1_MAIN8) => DeviceProfiles::OneOf([&[AV1_MAIN8][..], &AV1_10_BIT].concat()),
                Some(p) if AV1_10_BIT.contains(&p) => DeviceProfiles::OneOf(AV1_10_BIT.to_vec()),
                _ => DeviceProfiles::Any,
            }
        }
        "video/x-vnd.on2.vp9" => {
            let profile = match format.profile {
                Some(1) => Some(0),
                Some(VP9_PROFILE1) => Some(1),
                Some(VP9_PROFILE2 | VP9_PROFILE2_HDR | VP9_PROFILE2_HDR10_PLUS) => Some(2),
                Some(VP9_PROFILE3 | VP9_PROFILE3_HDR | VP9_PROFILE3_HDR10_PLUS) => Some(3),
                _ => format.configuration.as_deref().and_then(vp9_profile_in),
            };
            let three = [VP9_PROFILE3, VP9_PROFILE3_HDR, VP9_PROFILE3_HDR10_PLUS];
            let two = [VP9_PROFILE2, VP9_PROFILE2_HDR, VP9_PROFILE2_HDR10_PLUS];
            match profile {
                Some(1) => DeviceProfiles::OneOf([&[VP9_PROFILE1][..], &three].concat()),
                Some(2) => DeviceProfiles::OneOf([two, three].concat()),
                Some(3) => DeviceProfiles::OneOf(three.to_vec()),
                _ => DeviceProfiles::Any,
            }
        }
        _ => DeviceProfiles::Any,
    }
}

/// VP9's profile in its configuration: MP4's `vpcC` (version 1, no flags: then the profile), else Matroska's
/// CodecPrivate (features of an id, a length and a value: the profile's id is 1).
fn vp9_profile_in(c: &[u8]) -> Option<u8> {
    if c.len() >= 8 && c[0] == 1 && c[1..4] == [0, 0, 0] {
        return Some(c[4]).filter(|p| *p <= 3);
    }
    let mut at = 0;
    let mut profile = None;
    while at + 2 <= c.len() {
        let (id, len) = (c[at], c[at + 1] as usize);
        if !(1..=4).contains(&id) || len != 1 || at + 3 > c.len() {
            return None;
        }
        if id == 1 {
            profile = Some(c[at + 2]).filter(|p| *p <= 3);
        }
        at += 3;
    }
    profile
}

/// Whether the device decodes `format`'s video, `has_decoder(mime)` saying whether it has a decoder of a MIME type
/// and `has_profile(mime, profiles)` whether one of them lists one of the profiles (or lists none).
pub fn device_decodes(
    format: &TrackFormat,
    has_decoder: impl Fn(&str) -> bool,
    has_profile: impl Fn(&str, &[i32]) -> bool,
) -> bool {
    has_decoder(&format.mime)
        && match device_profiles(format) {
            DeviceProfiles::Any => true,
            DeviceProfiles::OneOf(profiles) => has_profile(&format.mime, &profiles),
            DeviceProfiles::Unnamed => false,
        }
}

/// How a video track plays: by a decoder of the device's (its MIME type, the colours its frames are taken as), by
/// KompozR's own decoder (stage 18: AV1, VP9, VP8 and Theora, as the extension renderer mode says), or not at all.
#[derive(Clone, Debug, PartialEq)]
pub enum VideoPath {
    Device(VideoDecoderChoice),
    Ours(kompoz_media_engine::software_video::VideoCodec),
    Unsupported(String),
}

/// The path of `format`'s video under `mode` (the session's [`ExtensionRendererMode`]): a video KompozR decodes
/// goes to its decoder or the device's as `uses_ours` decides — with the device's decoder known to take its profile
/// and depth —, else is refused (OFF, no device decoder); anything else as [`video_decoder`] says.
///
/// [`ExtensionRendererMode`]: kompoz_media_engine::ExtensionRendererMode
pub fn video_path(
    format: &TrackFormat,
    mode: kompoz_media_engine::ExtensionRendererMode,
    has_decoder: impl Fn(&str) -> bool,
    has_profile: impl Fn(&str, &[i32]) -> bool,
) -> VideoPath {
    use kompoz_media_engine::software_video::{VideoCodec, uses_ours};
    let Some(codec) = VideoCodec::of_mime(&format.mime) else {
        return match video_decoder(format, has_decoder) {
            VideoDecoderChoice::Unsupported(why) => VideoPath::Unsupported(why),
            choice => VideoPath::Device(choice),
        };
    };
    let device = device_decodes(format, &has_decoder, has_profile);
    if uses_ours(mode, &format.mime, device) {
        VideoPath::Ours(codec)
    } else if device {
        VideoPath::Device(VideoDecoderChoice::Mime { mime: format.mime.clone(), colors: None })
    } else if codec.decodes() {
        VideoPath::Unsupported(format!(
            "no decoder for {} on this device (KompozR's own is off: ExtensionRendererMode.OFF)",
            format.mime
        ))
    } else {
        VideoPath::Unsupported(format!("no decoder for {} on this device", format.mime))
    }
}

/// Whether a video track on `path` plays: KompozR's decoder decodes it, or the device has the decoder chosen.
pub fn video_playable(path: &VideoPath, has_decoder: impl Fn(&str) -> bool) -> bool {
    match path {
        VideoPath::Ours(_) => true,
        VideoPath::Device(VideoDecoderChoice::Mime { mime, .. }) => has_decoder(mime),
        VideoPath::Device(VideoDecoderChoice::Unsupported(_)) | VideoPath::Unsupported(_) => false,
    }
}

/// What the container says of the picture as KompozR's decoders take it: its colours (MediaFormat's constants,
/// media3's: H.273's code points where they are said), HDR10's static metadata, the pixels' shape and the turn.
pub fn stream_hints(format: &TrackFormat) -> kompoz_media_engine::software_video::StreamHints {
    let (primaries, matrix) = match format.color_standard {
        Some(1) => (1, 1),
        Some(2) => (5, 5),
        Some(4) => (6, 6),
        Some(6) => (9, 9),
        _ => (2, 2),
    };
    let transfer = match format.color_transfer {
        Some(1) => 8,
        Some(3) => 1,
        Some(6) => 16,
        Some(7) => 18,
        _ => 2,
    };
    let rotation = format.rotation.rem_euclid(360);
    kompoz_media_engine::software_video::StreamHints {
        h273: Some((primaries, transfer, matrix)).filter(|c| *c != (2, 2, 2)),
        hdr: format.video_description(10).color.hdr,
        pixel_aspect: format.sar.filter(|(w, h)| *w > 0 && *h > 0 && w != h).map(|(w, h)| (w as u32, h as u32)),
        quarter_turns: rotation / 90,
        ..Default::default()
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
/// its speed, or silence (the media time standing still) — and (stage 21) to the playlist's item they are of (a
/// gapless join: the next item's frames follow the last one's in the same stream).
#[derive(Debug, Default)]
pub struct AudioTimeline {
    /// (first frame's running index, its media time in µs, frames, media µs per frame: 0 for silence, its item)
    pieces: VecDeque<(i64, i64, i64, f64, u64)>,
    handed: i64,
}

impl AudioTimeline {
    /// `frames` handed to the output, the first being media time `media_us`, each covering `us_per_frame` of media
    /// (`speed / rate`; 0: silence, nothing of the media), of the first item.
    pub fn hand(&mut self, frames: i64, media_us: i64, us_per_frame: f64) {
        self.hand_of(frames, media_us, us_per_frame, 0);
    }

    /// (stage 21) As [`hand`](Self::hand), the frames of `item` (the output's count of items joined).
    pub fn hand_of(&mut self, frames: i64, media_us: i64, us_per_frame: f64, item: u64) {
        if frames <= 0 {
            return;
        }
        if let Some(last) = self.pieces.back_mut() {
            // (continuing the last piece: one piece)
            let end = last.1 + (last.2 as f64 * last.3) as i64;
            if last.4 == item
                && (last.3 - us_per_frame).abs() < 1e-9
                && (us_per_frame == 0.0 || (end - media_us).abs() <= 1)
            {
                last.2 += frames;
                self.handed += frames;
                return;
            }
        }
        self.pieces.push_back((self.handed, media_us, frames, us_per_frame, item));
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

    /// (stage 21) The item the frame of running index `frame` is of (none before anything was handed).
    pub fn item(&self, frame: i64) -> Option<u64> {
        let first = self.pieces.front()?;
        Some(self.pieces.iter().rev().find(|p| p.0 <= frame).unwrap_or(first).4)
    }

    /// Everything forgotten (a seek, a flush); the running count goes on.
    pub fn clear(&mut self) {
        self.pieces.clear();
    }
}

/// (stage 21) What of a sound track's decoded samples is its sound, sample-exactly: its encoder's delay (the frames
/// before its first, as the file says — LAME's or Xing's header, MP4's iTunSMPB or edit list, as MediaExtractor
/// reads them: `encoder-delay`) dropped as it is decoded from its start, its padding (`encoder-padding`: the frames
/// after its last) held back until the end comes and dropped then, and what is past the time its container says it
/// ends (Ogg's last granule, as KompozR's demuxer reads it) dropped — what a gapless join of a playlist's items needs
/// (the decoders are given neither key: they would drop them too).
#[derive(Debug, Default)]
pub struct GaplessTrim {
    delay: u64,
    /// Frames still to drop (from the track's start only).
    skip: u64,
    /// Frames held back (the padding).
    pad: usize,
    end_us: Option<i64>,
    held: Vec<f32>,
    /// The media time of the first frame held.
    held_us: i64,
}

impl GaplessTrim {
    /// A track's trim: its encoder delay and padding (frames), where its sound ends (µs), if known.
    pub fn new(delay: u64, padding: u64, end_us: Option<i64>) -> GaplessTrim {
        GaplessTrim { delay, skip: delay, pad: padding as usize, end_us, held: Vec::new(), held_us: 0 }
    }

    /// Whether it drops anything at the start (the delay is the frames there, by count, rather than a seek's target
    /// by time).
    pub fn skips(&self) -> bool {
        self.skip > 0
    }

    /// Played again from the start (`from_start`: the delay before what is decoded again) or from elsewhere (a seek:
    /// none); what was held dropped.
    pub fn restart(&mut self, from_start: bool) {
        self.skip = if from_start { self.delay } else { 0 };
        self.held.clear();
    }

    /// `samples` decoded (`channels` a frame, the first at media time `pts`, `rate` a second) become what of them
    /// is heard now, returned with the time of its first frame.
    pub fn take(&mut self, samples: &mut Vec<f32>, pts: i64, channels: usize, rate: u32) -> i64 {
        let c = channels.max(1);
        let us = |frames: usize| (frames as f64 * 1_000_000.0 / f64::from(rate.max(1))) as i64;
        let mut pts = pts;
        if self.skip > 0 {
            let n = (self.skip as usize).min(samples.len() / c);
            samples.drain(..n * c);
            self.skip -= n as u64;
            pts += us(n);
        }
        if self.pad > 0 {
            // (the frames held go first; the last `pad` of all are held again)
            if !self.held.is_empty() {
                let mut all = std::mem::take(&mut self.held);
                all.append(samples);
                *samples = all;
                pts = self.held_us;
            }
            let keep = (samples.len() / c).saturating_sub(self.pad);
            self.held = samples.split_off(keep * c);
            self.held_us = pts + us(keep);
        }
        if let Some(end) = self.end_us {
            let frames = samples.len() / c;
            let left = if end <= pts {
                0
            } else {
                (((end - pts) as f64 * f64::from(rate) / 1e6).round() as usize).min(frames)
            };
            samples.truncate(left * c);
        }
        pts
    }
}

/// The frames an audio output was handed that haven't been heard yet, from what it tells (its frames written and
/// read, its timestamps) — kept between looks.
///
/// By its timestamp where it can be believed: written less presented (the timestamp's frame moved on to now). Not
/// believed: a frame standing still (less than half the frames its time went on by) while playing, one presented
/// past what the device has read (beyond its read bursts: 50 ms) or a second behind it, or one more than a tenth of
/// a second off the pipeline learned before. Then: written less read, and what of the device's pipeline (between its
/// reading and the speaker) hasn't been heard since its last read (the reads go in bursts; at the end of the sound
/// the pipeline plays out). The pipeline is learned from the timestamps believed (smoothed), else 50 ms.
///
/// (Android's AAudio, on a Xiaomi phone with Android 16, gives no timestamp for the rest of a stream after a flush,
/// and at times one whose frame stands still with a fresh time while the device reads on.)
#[derive(Debug, Default)]
pub struct UnheardAudio {
    pipeline: Option<i64>,
    /// The last timestamp taken (frame, time ns) and whether it moved on as it should.
    last: Option<(i64, i64)>,
    moving: bool,
    /// The frames read when last looked at, and when they were (ns).
    read: Option<(i64, i64)>,
}

impl UnheardAudio {
    /// The frames unheard now (`now_ns`, the timestamp's clock), `written` and `read` by the device at `rate`, its
    /// `timestamp` (frame, time ns) if it gave one.
    pub fn frames(
        &mut self,
        written: i64,
        read: i64,
        timestamp: Option<(i64, i64)>,
        now_ns: i64,
        playing: bool,
        rate: u32,
    ) -> i64 {
        let rate = i64::from(rate);
        let per_ns = |ns: i64| ns.max(0) * rate / 1_000_000_000;
        if self.read.is_none_or(|(r, _)| r != read) {
            self.read = Some((read, now_ns));
        }
        if let Some((frame, time)) = timestamp {
            match self.last {
                Some((f0, t0)) if time > t0 => {
                    if playing {
                        self.moving = (frame - f0) * 2 >= per_ns(time - t0);
                    }
                    self.last = Some((frame, time));
                }
                Some(_) => {}
                None => {
                    self.moving = true;
                    self.last = Some((frame, time));
                }
            }
            let presented = frame + if playing { per_ns(now_ns - time) } else { 0 };
            let gap = read - presented;
            let agrees = self.moving
                && (-rate / 20..=rate).contains(&gap)
                && self.pipeline.is_none_or(|p| (gap - p).abs() <= rate / 10);
            if agrees {
                let gap = gap.max(0);
                self.pipeline = Some(self.pipeline.map_or(gap, |p| (p * 7 + gap) / 8));
                return (written - presented).max(0);
            }
        }
        let since_read = match self.read {
            Some((_, at)) if playing => now_ns - at,
            _ => 0,
        };
        (written - read).max(0) + (self.pipeline.unwrap_or(rate / 20) - per_ns(since_read)).max(0)
    }

    /// The stream flushed: its timestamps start anew (the pipeline is the device's, kept).
    pub fn flushed(&mut self) {
        self.last = None;
    }

    /// Another stream (another device): everything learned anew.
    pub fn reset(&mut self) {
        *self = UnheardAudio::default();
    }
}

/// (stage 17 V9: shared by every engine, in kompoz-graphics' container reading)
pub use kompoz_video::container::log_curve_in_mp4;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unheard_audio_comes_from_the_reads_once_the_timestamps_stop() {
        const MS: i64 = 1_000_000;
        let mut u = UnheardAudio::default();
        // (before any timestamp: all that was written, and 50 ms)
        assert_eq!(u.frames(4800, 0, None, 0, true, 48_000), 4800 + 2400);
        // A timestamp: written less presented (moved on to now), and the device's pipeline learned from it.
        assert_eq!(u.frames(20_000, 15_000, Some((8_000, 100 * MS)), 100 * MS, true, 48_000), 12_000);
        assert_eq!(u.pipeline, Some(7_000));
        assert_eq!(u.frames(20_000, 15_000, Some((8_000, 100 * MS)), 110 * MS, true, 48_000), 11_520);
        // None (after a flush): written less read, and the pipeline — less what played since the last read.
        u.flushed();
        let p = u.pipeline.unwrap();
        assert_eq!(u.frames(30_000, 27_000, None, 200 * MS, true, 48_000), 3_000 + p);
        assert_eq!(u.frames(30_000, 27_000, None, 250 * MS, true, 48_000), 3_000 + p - 2_400);
        // At the end of the sound: all read, then the pipeline heard out.
        assert_eq!(u.frames(30_000, 30_000, None, 300 * MS, true, 48_000), p);
        assert_eq!(u.frames(30_000, 30_000, None, 2_000 * MS, true, 48_000), 0);
        // A timestamp whose frame stands still while its time goes on: not believed, even close to the pipeline.
        let mut u = UnheardAudio::default();
        assert_eq!(u.frames(20_000, 15_000, Some((8_000, 100 * MS)), 100 * MS, true, 48_000), 12_000);
        let p = u.pipeline.unwrap();
        assert_eq!(u.frames(22_000, 16_000, Some((8_000, 120 * MS)), 120 * MS, true, 48_000), 6_000 + p);
        assert_eq!(u.pipeline, Some(p));
        // One far off the pipeline: not believed either.
        let mut u = UnheardAudio::default();
        u.frames(20_000, 15_000, Some((8_000, 100 * MS)), 100 * MS, true, 48_000);
        assert_eq!(u.frames(40_000, 38_000, Some((20_000, 200 * MS)), 200 * MS, true, 48_000), 2_000 + 7_000);
        // (paused: nothing moves on)
        assert_eq!(u.frames(40_000, 38_000, None, 900 * MS, false, 48_000), 2_000 + 7_000);
    }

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
        assert_eq!(t.sample_mime_type.as_deref(), Some("audio/mp4a-latm"));
        assert_eq!(
            (bcp47("fre").as_deref(), bcp47("und"), bcp47("pt-br").as_deref()),
            (Some("fr"), None, Some("pt-BR"))
        );
        assert_eq!(parse_track_id("a:2"), Some((TrackType::AUDIO, 2)));
        assert_eq!(parse_track_id("x:2"), None);
        assert!(media_track(0, &TrackFormat { mime: "application/octet-stream".into(), ..format }, false).is_none());
        assert_eq!(track_kind("text/3gpp-tt"), Some(TrackType::TEXT));
    }

    fn format(mime: &str, track_id: Option<i32>) -> TrackFormat {
        TrackFormat { mime: mime.into(), track_id, ..TrackFormat::default() }
    }

    /// A Matroska file with nothing but sound tracks of these codecs, the second in Turkish.
    fn matroska(codecs: &[&str]) -> ContainerSound {
        let element = |id: &[u8], body: &[u8]| [id, &[0x40 | (body.len() >> 8) as u8, body.len() as u8], body].concat();
        let track = |(n, codec): (usize, &&str)| {
            let language: &[u8] = if n == 1 { b"tur" } else { b"eng" };
            let default = element(&[0x88], &[u8::from(n == 1)]);
            let parts = [element(&[0xD7], &[n as u8 + 1]), element(&[0x83], &[2]), element(&[0x86], codec.as_bytes())];
            element(&[0xAE], &[parts.concat(), element(&[0x22, 0xB5, 0x9C], language), default].concat())
        };
        let tracks: Vec<u8> = codecs.iter().enumerate().flat_map(track).collect();
        let segment = element(&[0x18, 0x53, 0x80, 0x67], &element(&[0x16, 0x54, 0xAE, 0x6B], &tracks));
        let file = [element(&[0x1A, 0x45, 0xDF, 0xA3], &[]), segment].concat();
        let mut bytes = kompoz_video::container::Bytes(&file);
        kompoz_media_engine::sound::container_sound(&mut bytes, kompoz_media_engine::probe::Budget::LOCAL).unwrap()
    }

    /// clip.mp4's two sound tracks (2 and 3), the first one's object type made DTS's.
    fn mp4() -> ContainerSound {
        let mut file = include_bytes!("../../../kompoz-media/tests/media/clip.mp4").to_vec();
        let esds = file.windows(4).position(|w| w == b"esds").unwrap();
        let at = esds + file[esds..].windows(2).position(|w| w == [0x40, 0x15]).unwrap();
        file[at] = 0xA9;
        let mut bytes = kompoz_video::container::Bytes(&file);
        kompoz_media_engine::sound::container_sound(&mut bytes, kompoz_media_engine::probe::Budget::LOCAL).unwrap()
    }

    fn told(tracks: &[(usize, TrackFormat)]) -> Vec<(usize, &str)> {
        tracks.iter().map(|t| (t.0, t.1.mime.as_str())).collect()
    }

    #[test]
    fn sound_the_extractor_leaves_out_is_the_containers() {
        // Matroska: AC-3 and DTS aren't listed, AAC is; ACM's codec is the extractor's to name.
        let sound = matroska(&["A_AC3", "A_AAC", "A_DTS", "A_MS/ACM"]);
        let formats = [format("video/avc", None), format("audio/mp4a-latm", None), format("audio/g711-mlaw", None)];
        let tracks = sound_tracks(&formats, Some(&sound));
        let expected = [(1000, "audio/ac3"), (1, "audio/mp4a-latm"), (1002, "audio/vnd.dts"), (2, "audio/g711-mlaw")];
        assert_eq!(told(&tracks), expected);
        assert_eq!((tracks[1].1.language.as_deref(), tracks[1].1.is_default), (Some("tr"), true));
        // All listed: in the file's order, whatever they are called.
        let formats = [format("audio/ac3", None), format("audio/dts", None)];
        assert_eq!(
            told(&sound_tracks(&formats, Some(&matroska(&["A_AC3", "A_DTS"])))),
            [(0, "audio/ac3"), (1, "audio/dts")]
        );
        // No container read: as the extractor says.
        assert_eq!(told(&sound_tracks(&formats, None)), [(0, "audio/ac3"), (1, "audio/dts")]);
    }

    #[test]
    fn mp4s_dts_isnt_taken_for_aac() {
        let sound = mp4();
        let ids: Vec<i32> = sound.tracks.iter().map(|t| t.id as i32).collect();
        let expected = [(2, "audio/vnd.dts"), (1, "audio/mp4a-latm")];
        // (told by the tracks' numbers, whatever order the extractor lists them in)
        let aac = |id| format("audio/mp4a-latm", id);
        let formats = [format("video/avc", Some(99)), aac(Some(ids[1])), aac(Some(ids[0]))];
        assert_eq!(told(&sound_tracks(&formats, Some(&sound))), expected);
        // An extractor that lists it as nothing it knows.
        let unknown = [formats[0].clone(), formats[1].clone(), format("application/octet-stream", Some(ids[0]))];
        assert_eq!(told(&sound_tracks(&unknown, Some(&sound))), expected);
        // Without numbers: by their order.
        let formats = [format("video/avc", None), aac(None), aac(None)];
        assert_eq!(told(&sound_tracks(&formats, Some(&sound))), [(1, "audio/vnd.dts"), (2, "audio/mp4a-latm")]);
    }

    #[test]
    fn a_sound_track_plays_where_the_device_decodes_it() {
        let sound = matroska(&["A_DTS/LOSSLESS", "A_EAC3", "A_DTS/EXPRESS", "A_QUICKTIME"]);
        let tracks = sound_tracks(&[], Some(&sound));
        let of = |n: usize, has: &[&str]| sound_decoder(tracks[n].0, &tracks[n].1, Some(&sound), |m| has.contains(&m));
        let decoder = |mime: &str, core_only| Some(SoundDecoder { mime: mime.into(), core_only });
        assert_eq!(of(0, &["audio/vnd.dts.hd", "audio/vnd.dts"]), decoder("audio/vnd.dts.hd", false));
        assert_eq!(of(0, &["audio/vnd.dts"]), decoder("audio/vnd.dts", true));
        assert_eq!((of(0, &[]), of(1, &["audio/ac3"])), (None, None));
        assert_eq!(of(1, &["audio/eac3"]), decoder("audio/eac3", false));
        // (Express has no core)
        assert_eq!((of(2, &["audio/vnd.dts"]), of(3, &["audio/unknown"])), (None, None));
        assert_eq!(of(2, &["audio/vnd.dts.hd"]), decoder("audio/vnd.dts.hd", false));
        // The default one is played if it can be, else the first that can.
        let plays = |has: &'static [&'static str]| {
            let sound = &sound;
            move |i: usize, f: &TrackFormat| sound_decoder(i, f, Some(sound), |m| has.contains(&m)).is_some()
        };
        assert_eq!(default_sound(&tracks, plays(&["audio/vnd.dts", "audio/eac3"])), Some(1001));
        assert_eq!(default_sound(&tracks, plays(&["audio/vnd.dts"])), Some(1000));
        assert_eq!(default_sound(&tracks, plays(&[])), None);
    }

    #[test]
    fn surround_sound_is_mixed_into_two_channels() {
        let mixed = |frame: &[f32]| {
            let mut out = Vec::new();
            mix_to_stereo(frame, frame.len(), &mut out);
            out
        };
        // The centre is heard on both sides, the left on the left; all at full is no more than full.
        let centre = mixed(&[0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
        assert!(centre[0] > 0.25 && centre[0] == centre[1]);
        assert!(matches!(mixed(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0])[..], [l, 0.0] if l > 0.4));
        for channels in 3..=8 {
            assert!(mixed(&vec![1.0; channels]).iter().all(|s| (0.99..=1.001).contains(s)), "{channels}");
        }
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
    fn a_probe_is_made_of_the_extractors_tracks() {
        let video = TrackFormat {
            mime: "video/hevc".into(),
            width: 1920,
            height: 1080,
            rotation: 90,
            duration_us: Some(5_000_000),
            color_standard: Some(6),
            color_transfer: Some(7),
            color_range: Some(2),
            ..TrackFormat::default()
        };
        let audio = TrackFormat {
            mime: "audio/mp4a-latm".into(),
            language: Some("tur".into()),
            channels: Some(6),
            sample_rate: Some(48_000),
            duration_us: Some(5_020_400),
            ..TrackFormat::default()
        };
        let captions = TrackFormat { mime: "text/cea-608".into(), ..TrackFormat::default() };
        let probe = media_probe(&[audio.clone(), video, captions], Some("video/mp2ts".into())).unwrap();
        assert_eq!((probe.duration_ms, probe.mime_type.as_deref()), (Some(5020), Some("video/mp2ts")));
        let v = probe.video.unwrap();
        assert_eq!((v.width, v.height, v.rotation, v.dynamic_range), (1080, 1920, 90, DynamicRange::Hlg));
        let a = &probe.audio_tracks[0];
        assert_eq!((a.language.as_deref(), a.channels, a.is_default), (Some("tr"), Some(6), true));
        assert_eq!(probe.subtitle_tracks.len(), 1);
        let other = TrackFormat { mime: "application/octet-stream".into(), ..audio };
        assert_eq!(media_probe(&[other], None), None);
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
    fn the_audio_timeline_tells_which_item_is_heard() {
        let mut t = AudioTimeline::default();
        assert_eq!(t.item(0), None);
        let per = 1_000_000.0 / 48_000.0;
        t.hand_of(4800, 9_900_000, per, 0);
        // (the next item's frames from its start: a piece of their own, though the time goes on from no end)
        t.hand_of(4800, 0, per, 1);
        assert_eq!(t.item(4799), Some(0));
        assert_eq!(t.item(4800), Some(1));
        assert_eq!(t.media_us(4800 + 480), Some(10_000));
        t.hand_of(10, 100_000, 0.0, 1);
        assert_eq!(t.item(20_000), Some(1));
    }

    #[test]
    fn a_tracks_delay_and_padding_are_dropped_sample_exactly() {
        // (stereo at 1 kHz: a frame a millisecond; 3 frames of delay, 2 of padding, decoded 4 frames at a time)
        let mut trim = GaplessTrim::new(3, 2, None);
        assert!(trim.skips());
        let frames = |from: i32, n: i32| (from..from + n).flat_map(|f| [f as f32, -f as f32]).collect::<Vec<f32>>();
        let mut heard = Vec::new();
        let mut times = Vec::new();
        for i in 0..3 {
            let mut s = frames(i * 4, 4);
            let pts = trim.take(&mut s, i64::from(i) * 4000, 2, 1000);
            if !s.is_empty() {
                times.push(pts);
            }
            heard.extend(s);
        }
        // (12 frames decoded: 3 dropped first, 2 held at the end — the track's 7 frames, 3 to 9)
        assert_eq!(heard, frames(3, 7));
        assert_eq!(times, vec![3000, 6000]);
        // A seek: no delay before what follows, the padding still held.
        trim.restart(false);
        assert!(!trim.skips());
        let mut s = frames(20, 4);
        assert_eq!(trim.take(&mut s, 20_000, 2, 1000), 20_000);
        assert_eq!(s, frames(20, 2));
        // From the start again: the delay dropped again.
        trim.restart(true);
        let mut s = frames(0, 6);
        assert_eq!(trim.take(&mut s, 0, 2, 1000), 3000);
        assert_eq!(s, frames(3, 1));
        // Where the container says the sound ends: nothing past it.
        let mut trim = GaplessTrim::new(0, 0, Some(5_500));
        let mut s = frames(0, 8);
        assert_eq!(trim.take(&mut s, 0, 2, 1000), 0);
        assert_eq!(s, frames(0, 6));
        let mut s = frames(8, 4);
        trim.take(&mut s, 8000, 2, 1000);
        assert!(s.is_empty());
    }

    // (stage 18) Which decoder a video KompozR decodes gets, by the mode and what the device's decoders list.
    fn av1(high_bitdepth: bool, profile: u8) -> TrackFormat {
        let depth = if high_bitdepth { 0x40 } else { 0 };
        TrackFormat {
            mime: "video/av01".into(),
            configuration: Some(vec![0x81, profile << 5 | 8, depth, 0, 0x0a, 0x0b]),
            ..TrackFormat::default()
        }
    }

    #[test]
    fn device_profiles_come_from_av1c_and_vp9_configurations() {
        assert_eq!(
            device_profiles(&av1(false, 0)),
            DeviceProfiles::OneOf(vec![AV1_MAIN8, AV1_MAIN10, AV1_MAIN10_HDR10, AV1_MAIN10_HDR10_PLUS])
        );
        assert_eq!(
            device_profiles(&av1(true, 0)),
            DeviceProfiles::OneOf(vec![AV1_MAIN10, AV1_MAIN10_HDR10, AV1_MAIN10_HDR10_PLUS])
        );
        // (High: 4:4:4; no Android profile names it)
        assert_eq!(device_profiles(&av1(false, 1)), DeviceProfiles::Unnamed);
        // (no av1C: the extractor's profile, else any decoder)
        let said = TrackFormat { mime: "video/av01".into(), profile: Some(AV1_MAIN10), ..TrackFormat::default() };
        assert_eq!(
            device_profiles(&said),
            DeviceProfiles::OneOf(vec![AV1_MAIN10, AV1_MAIN10_HDR10, AV1_MAIN10_HDR10_PLUS])
        );
        let unsaid = TrackFormat { mime: "video/av01".into(), ..TrackFormat::default() };
        assert_eq!(device_profiles(&unsaid), DeviceProfiles::Any);
        let vp9 = |profile: Option<i32>, config: Option<Vec<u8>>| TrackFormat {
            mime: "video/x-vnd.on2.vp9".into(),
            profile,
            configuration: config,
            ..TrackFormat::default()
        };
        let two = vec![
            VP9_PROFILE2,
            VP9_PROFILE2_HDR,
            VP9_PROFILE2_HDR10_PLUS,
            VP9_PROFILE3,
            VP9_PROFILE3_HDR,
            VP9_PROFILE3_HDR10_PLUS,
        ];
        assert_eq!(device_profiles(&vp9(Some(VP9_PROFILE2_HDR), None)), DeviceProfiles::OneOf(two.clone()));
        assert_eq!(device_profiles(&vp9(Some(1), None)), DeviceProfiles::Any);
        // (Matroska's CodecPrivate: profile 2, level 31, 10 bits; MP4's vpcC: profile 2)
        assert_eq!(
            device_profiles(&vp9(None, Some(vec![1, 1, 2, 2, 1, 31, 3, 1, 10]))),
            DeviceProfiles::OneOf(two.clone())
        );
        assert_eq!(
            device_profiles(&vp9(None, Some(vec![1, 0, 0, 0, 2, 31, 0xa2, 1, 16, 9]))),
            DeviceProfiles::OneOf(two)
        );
        assert_eq!(device_profiles(&vp9(None, Some(vec![9, 9, 9]))), DeviceProfiles::Any);
        let vp8 = TrackFormat { mime: "video/x-vnd.on2.vp8".into(), ..TrackFormat::default() };
        assert_eq!(device_profiles(&vp8), DeviceProfiles::Any);
    }

    #[test]
    fn the_depth_comes_from_the_transfer_the_configuration_and_the_profile() {
        // (AV1: av1C's high_bitdepth, else the extractor's profile; an SDR 10-bit one too)
        assert!(high_depth(&av1(true, 0)));
        assert!(!high_depth(&av1(false, 0)));
        let said = |mime: &str, profile| TrackFormat { mime: mime.into(), profile, ..TrackFormat::default() };
        assert!(high_depth(&said("video/av01", Some(AV1_MAIN10))));
        assert!(!high_depth(&said("video/av01", Some(AV1_MAIN8))));
        assert!(!high_depth(&said("video/av01", None)));
        // (VP9: profiles 2 and 3; 1 is 8-bit 4:4:4 — its constant AV1's Main 10's)
        assert!(high_depth(&said("video/x-vnd.on2.vp9", Some(VP9_PROFILE2))));
        assert!(high_depth(&said("video/x-vnd.on2.vp9", Some(VP9_PROFILE3_HDR))));
        assert!(!high_depth(&said("video/x-vnd.on2.vp9", Some(VP9_PROFILE1))));
        assert!(!high_depth(&said("video/x-vnd.on2.vp9", Some(1))));
        let matroska_p2 = TrackFormat {
            mime: "video/x-vnd.on2.vp9".into(),
            configuration: Some(vec![1, 1, 2, 2, 1, 31, 3, 1, 10]),
            ..TrackFormat::default()
        };
        assert!(high_depth(&matroska_p2));
        // (HEVC: Main 10; Main is 8-bit)
        assert!(high_depth(&said("video/hevc", Some(HEVC_MAIN10))));
        assert!(!high_depth(&said("video/hevc", Some(0x1))));
        assert!(!high_depth(&said("video/avc", Some(HEVC_MAIN10))));
        // (PQ or HLG: 10-bit whatever else is said)
        let hlg = TrackFormat { mime: "video/avc".into(), color_transfer: Some(7), ..TrackFormat::default() };
        assert!(high_depth(&hlg));
    }

    #[test]
    fn the_mode_and_the_devices_decoders_choose_the_path() {
        use kompoz_media_engine::ExtensionRendererMode::{OFF, ON, PREFER};
        use kompoz_media_engine::software_video::VideoCodec;
        let ten_bit = av1(true, 0);
        // (a device whose AV1 decoder is Main 8 alone)
        let has = |m: &str| m == "video/av01" || m == "video/avc";
        let main8 = |_: &str, p: &[i32]| p.contains(&AV1_MAIN8);
        let main10 = |_: &str, p: &[i32]| p.contains(&AV1_MAIN10);
        assert!(!device_decodes(&ten_bit, has, main8));
        assert!(device_decodes(&ten_bit, has, main10));
        assert!(device_decodes(&av1(false, 0), has, main8));
        assert_eq!(video_path(&ten_bit, ON, has, main8), VideoPath::Ours(VideoCodec::Av1));
        assert_eq!(video_path(&ten_bit, PREFER, has, main10), VideoPath::Ours(VideoCodec::Av1));
        let device = VideoPath::Device(VideoDecoderChoice::Mime { mime: "video/av01".into(), colors: None });
        assert_eq!(video_path(&ten_bit, ON, has, main10), device);
        assert_eq!(video_path(&ten_bit, OFF, has, main10), device);
        let off = video_path(&ten_bit, OFF, has, main8);
        assert!(matches!(&off, VideoPath::Unsupported(why) if why.contains("ExtensionRendererMode.OFF")), "{off:?}");
        // (no decoder of the type at all)
        let none = |_: &str| false;
        let theora = TrackFormat { mime: "video/theora".into(), ..TrackFormat::default() };
        assert_eq!(video_path(&theora, ON, none, main8), VideoPath::Ours(VideoCodec::Theora));
        assert!(matches!(video_path(&theora, OFF, none, main8), VideoPath::Unsupported(_)));
        // (anything else: the device's, as before)
        let avc = TrackFormat { mime: "video/avc".into(), ..TrackFormat::default() };
        let avc_device = VideoPath::Device(VideoDecoderChoice::Mime { mime: "video/avc".into(), colors: None });
        assert_eq!(video_path(&avc, PREFER, has, main8), avc_device);
        let hevc = TrackFormat { mime: "video/hevc".into(), ..TrackFormat::default() };
        let hevc_path = video_path(&hevc, ON, has, main8);
        assert!(!video_playable(&hevc_path, has));
        assert!(video_playable(&avc_device, has));
        assert!(video_playable(&video_path(&ten_bit, ON, has, main8), has));
        assert!(!video_playable(&off, has));
    }

    #[test]
    fn stream_hints_carry_the_containers_colours_shape_and_turn() {
        let format = TrackFormat {
            mime: "video/x-vnd.on2.vp9".into(),
            color_standard: Some(6),
            color_transfer: Some(6),
            sar: Some((4, 3)),
            rotation: 270,
            ..TrackFormat::default()
        };
        let hints = stream_hints(&format);
        assert_eq!(hints.h273, Some((9, 16, 9)));
        assert_eq!(hints.pixel_aspect, Some((4, 3)));
        assert_eq!(hints.quarter_turns, 3);
        let plain = stream_hints(&TrackFormat { sar: Some((1, 1)), ..TrackFormat::default() });
        assert_eq!((plain.h273, plain.pixel_aspect, plain.quarter_turns), (None, None, 0));
    }
}
