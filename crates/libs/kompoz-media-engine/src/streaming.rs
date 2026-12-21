//! Adaptive streams — HLS, MPEG-DASH, Microsoft Smooth Streaming — described the same way whatever their manifest
//! says it in: a [`Presentation`] of [`StreamTrack`]s (each video variant, audio rendition and text track), each a
//! list of [`Segment`]s after an initialization segment, a live stream's window and how often it is read again, and
//! the manifest's timed events.
//!
//! The formats themselves are the modules' (Nucleus's media-hls, media-dash, media-smoothstreaming:
//! kompoz-media-hls, -dash, -smoothstreaming), each a [`StreamingFormat`] the platform registers as it sets its engine
//! ([`register_streaming_format`]). What reads them:
//! - the web's engine, which plays them through Media Source Extensions from this description (the browsers play
//!   none of them themselves, but Safari HLS);
//! - Linux's, whose GStreamer demuxers play them but don't tell their variants: they come from here (Nucleus's
//!   Linux engine reads the manifest once more for the same reason);
//! - the downloads ([`crate::downloads`]), which store every variant, rendition and segment, and the manifest
//!   rewritten to the stored names;
//! - the bridge ([`crate::bridge`]) serving DASH and Smooth Streaming as HLS on loopback to the engines that play only
//!   HLS (AVFoundation).
//!
//! Times are microseconds of the presentation's timeline (a DASH period's start included, a Smooth stream's
//! timescale converted).

use crate::types::{TimedMetadata, TrackType};
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

/// The most segments a manifest's track lists: its repeat counts and durations expand no further (a day at one
/// second a segment is 86,400). What keeps a manifest of a few bytes from asking for gigabytes.
pub const MAX_SEGMENTS: usize = 200_000;

/// A part of a file: `length` bytes from `offset`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ByteRange {
    pub offset: u64,
    pub length: u64,
}

impl ByteRange {
    /// The HTTP `Range` header's value asking for it.
    pub fn header(&self) -> String {
        format!("bytes={}-{}", self.offset, self.offset + self.length.max(1) - 1)
    }
}

/// One piece of a track: a media segment, or a track's initialization segment.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    /// Absolute (resolved against the manifest's URL).
    pub url: String,
    /// The part of `url` it is; none: all of it.
    pub range: Option<ByteRange>,
    /// When it starts, in µs of the presentation.
    pub start_us: i64,
    /// How long it lasts, in µs (0 for an initialization segment).
    pub duration_us: i64,
    /// Its number in the stream (HLS's media sequence, DASH's `$Number$`): what tells a live stream's new segments
    /// from those already seen.
    pub number: u64,
    /// Its start in the track's own timescale where the format needs it to rebuild the segment (Smooth Streaming's
    /// fragments carry none of their own).
    pub time: Option<u64>,
    /// A discontinuity before it (HLS's `EXT-X-DISCONTINUITY`): timestamps start over.
    pub discontinuity: bool,
    /// How it is encrypted (HLS's `EXT-X-KEY`), if it is.
    pub key: Option<SegmentKey>,
    /// The initialization segment it needs when it isn't its track's (a later DASH period's, HLS's `EXT-X-MAP`
    /// changing mid-playlist).
    pub init: Option<Box<Segment>>,
}

/// How a segment is encrypted (HLS's `EXT-X-KEY`): a player fetches `url` (the key's 16 bytes) and decrypts with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SegmentKey {
    /// `AES-128` (the whole segment, CBC with PKCS#7 padding) or `SAMPLE-AES` (the samples only: DRM-like, played
    /// by the platforms' own HLS only).
    pub method: String,
    pub url: String,
    /// The IV; none: the segment's number, big-endian (HLS's rule).
    pub iv: Option<[u8; 16]>,
}

impl Segment {
    /// A segment of all of `url`.
    pub fn new(url: impl Into<String>, start_us: i64, duration_us: i64, number: u64) -> Segment {
        Segment {
            url: url.into(),
            range: None,
            start_us,
            duration_us,
            number,
            time: None,
            discontinuity: false,
            key: None,
            init: None,
        }
    }

    /// When it ends, in µs.
    pub fn end_us(&self) -> i64 {
        // (a manifest's times, as far as they go)
        self.start_us.saturating_add(self.duration_us)
    }
}

/// How a track's segments are packed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Container {
    /// Fragmented MP4 (CMAF, DASH's ISO BMFF, HLS's fMP4, Smooth Streaming's fragments once rebuilt).
    #[default]
    Mp4,
    /// MPEG-2 transport stream (HLS's classic segments).
    Ts,
    /// WebM (DASH's VP8/VP9/Opus profiles).
    WebM,
    /// WebVTT text.
    WebVtt,
    /// TTML text (DASH's and Smooth Streaming's `stpp`).
    Ttml,
    /// Raw AAC (ADTS) or MP3 frames (HLS's packed audio).
    PackedAudio,
}

impl Container {
    /// What a segment's URL says it is (by its extension), else `fallback`.
    pub fn of_url(url: &str, fallback: Container) -> Container {
        match extension_of(url).as_str() {
            ".ts" | ".tsv" | ".tsa" | ".m2ts" => Container::Ts,
            ".webm" => Container::WebM,
            ".vtt" | ".webvtt" => Container::WebVtt,
            ".ttml" | ".dfxp" | ".xml" => Container::Ttml,
            ".aac" | ".mp3" | ".ac3" | ".ec3" => Container::PackedAudio,
            ".mp4" | ".m4s" | ".m4v" | ".m4a" | ".cmfv" | ".cmfa" | ".mp4a" | ".mp4v" => Container::Mp4,
            _ => fallback,
        }
    }
}

/// One track of a presentation: a video variant, an audio rendition, a text track.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamTrack {
    /// The engine's identifier of the track: `v:<n>`, `a:<n>`, `t:<n>`, numbered by type in the manifest's order.
    pub id: String,
    pub r#type: Option<TrackType>,
    pub label: Option<String>,
    /// A BCP 47 tag.
    pub language: Option<String>,
    pub width: i32,
    pub height: i32,
    /// Its peak bitrate (HLS's `BANDWIDTH`, DASH's `bandwidth`, Smooth Streaming's `Bitrate`), bits per second.
    pub bitrate: u64,
    pub frame_rate: Option<f32>,
    /// RFC 6381 codecs (`avc1.64001f`, `mp4a.40.2`); for a variant of a muxed stream, all of its codecs.
    pub codecs: Option<String>,
    /// The segments' MIME type (`video/mp4`, `audio/mp4`, `text/vtt`).
    pub mime_type: Option<String>,
    pub container: Container,
    /// The manifest says to play it when nothing else is asked (HLS's `DEFAULT=YES`, DASH's main role).
    pub default: bool,
    /// HLS: the rendition group it belongs to (`GROUP-ID`), or the audio group a variant plays with.
    pub group: Option<String>,
    /// HLS: the audio group a variant plays with (`AUDIO`).
    pub audio_group: Option<String>,
    /// HLS: the subtitle group a variant offers (`SUBTITLES`).
    pub text_group: Option<String>,
    /// A variant whose segments carry its audio too (HLS's muxed streams: no separate audio rendition).
    pub muxed_audio: bool,
    /// HLS: the media playlist its segments are listed in, still to be read
    /// ([`StreamingFormat::parse_media`]); none once they are (or for the formats listing them in the manifest).
    pub playlist_url: Option<String>,
    pub init: Option<Segment>,
    pub segments: Vec<Segment>,
    /// A segment index still to read (DASH's `SegmentBase@indexRange`: the file's `sidx`), whose segments it lists
    /// ([`apply_segment_index`]); none once read.
    pub index: Option<Segment>,
    /// The track's own time units per second (Smooth Streaming's `TimeScale`, a DASH representation's): what
    /// [`Segment::time`] counts in.
    pub timescale: u64,
    /// What else the format keeps of the track to rebuild its segments (Smooth Streaming's `FourCC`,
    /// `CodecPrivateData`, `SamplingRate`, …), by the manifest's names.
    pub attributes: BTreeMap<String, String>,
}

impl StreamTrack {
    /// A track `id` of `type`, the rest unknown.
    pub fn new(id: impl Into<String>, r#type: TrackType) -> StreamTrack {
        StreamTrack { id: id.into(), r#type: Some(r#type), timescale: 1_000_000, ..StreamTrack::default() }
    }

    /// Its type (video unless said).
    pub fn kind(&self) -> TrackType {
        self.r#type.unwrap_or(TrackType::VIDEO)
    }

    /// The segment containing `at_us` (or the first after it, in a gap), by index.
    pub fn segment_at(&self, at_us: i64) -> Option<usize> {
        if self.segments.is_empty() {
            return None;
        }
        let i = self.segments.partition_point(|s| s.end_us() <= at_us);
        (i < self.segments.len()).then_some(i)
    }

    /// Where its segments end, in µs (0: none).
    pub fn end_us(&self) -> i64 {
        self.segments.last().map_or(0, Segment::end_us)
    }

    /// Where its segments start, in µs.
    pub fn start_us(&self) -> i64 {
        self.segments.first().map_or(0, |s| s.start_us)
    }

    /// The picture's size as it is shown: `width` × `height` with DASH's sample aspect ratio applied (its `sar`
    /// attribute, kept as the `sar` attribute: an anamorphic `1440x1080` of `sar="4:3"` is shown 1920 × 1080). HLS's
    /// `RESOLUTION` is already the shown size.
    pub fn display_size(&self) -> (i32, i32) {
        let ratio = self.attributes.get("sar").and_then(|sar| {
            let (a, b) = sar.split_once(':')?;
            let (a, b) = (a.trim().parse::<f32>().ok()?, b.trim().parse::<f32>().ok()?);
            (a > 0.0 && b > 0.0).then_some(a / b)
        });
        (crate::engine::display_width(self.width, ratio.unwrap_or(1.0)), self.height)
    }

    /// The track as the player's tracks list it (a video variant at the size it is shown).
    pub fn media_track(&self, selected: bool) -> crate::MediaTrack {
        let (width, height) = self.display_size();
        crate::MediaTrack {
            id: self.id.clone(),
            r#type: self.kind(),
            label: self.label.clone(),
            language: self.language.clone(),
            width,
            height,
            bitrate: self.bitrate.min(i32::MAX as u64) as i32,
            selected,
            playable: true,
            sample_mime_type: self.sample_mime_type(),
        }
    }

    /// Its codec's MIME type (Android's names: [`codec_mime`](crate::codec_mime)): of its codecs the one of its kind,
    /// else a text track's segments' own type (`text/vtt`, `application/ttml+xml`).
    pub fn sample_mime_type(&self) -> Option<String> {
        let kind = self.kind();
        let of_codecs = self.codecs.as_deref().and_then(|c| crate::codec_mime::of_codecs(c, kind));
        let segments = self
            .mime_type
            .as_deref()
            .filter(|m| kind == TrackType::TEXT && matches!(*m, "text/vtt" | "application/ttml+xml"));
        of_codecs.or(segments).map(str::to_string)
    }
}

/// An adaptive stream as its manifest describes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Presentation {
    /// The manifest's URL (after redirects, what its relative URLs were resolved against).
    pub url: String,
    /// A live stream: its manifest changes (read again every [`refresh_us`](Self::refresh_us)) and has no end yet.
    pub live: bool,
    /// Its duration in µs, when it has one (a live stream has none).
    pub duration_us: Option<i64>,
    pub tracks: Vec<StreamTrack>,
    /// Its timed events (DASH's `EventStream`s), in time order.
    pub events: Vec<TimedMetadata>,
    /// How often a live manifest is read again, in µs.
    pub refresh_us: Option<i64>,
    /// How much of a live stream stays available behind its edge, in µs (DASH's `timeShiftBufferDepth`, Smooth
    /// Streaming's `DVRWindowLength`); none: all of what the manifest lists.
    pub window_us: Option<i64>,
    /// How far behind the live edge playback starts, in µs (DASH's `suggestedPresentationDelay`, HLS's three target
    /// durations).
    pub live_delay_us: Option<i64>,
}

impl Presentation {
    /// Its live state updated from a media playlist just read (`info`, a format's
    /// [`parse_media`](StreamingFormat::parse_media)'s): ended (it has its end now), or how often to read it again.
    pub fn apply_media_info(&mut self, info: MediaPlaylistInfo) {
        if info.ended {
            self.live = false;
            self.refresh_us = None;
            let end = self.tracks.iter().filter(|t| t.kind() != TrackType::TEXT).map(StreamTrack::end_us).max();
            self.duration_us = end.filter(|e| *e > 0);
        } else {
            self.live = true;
            let target = info.target_duration_us.max(1_000_000);
            self.refresh_us = Some(self.refresh_us.map_or(target, |r| r.min(target)));
            self.live_delay_us = Some(3 * target);
            self.duration_us = None;
        }
    }

    /// Its tracks of `type`.
    pub fn tracks_of(&self, r#type: TrackType) -> impl Iterator<Item = &StreamTrack> {
        self.tracks.iter().filter(move |t| t.kind() == r#type)
    }

    /// The track `id`.
    pub fn track(&self, id: &str) -> Option<&StreamTrack> {
        self.tracks.iter().find(|t| t.id == id)
    }

    /// The track `id`, to change.
    pub fn track_mut(&mut self, id: &str) -> Option<&mut StreamTrack> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }

    /// What can be played of it, in µs: from the first segment to the last (a live stream's window).
    pub fn range_us(&self) -> Option<(i64, i64)> {
        let listed = self.tracks.iter().filter(|t| !t.segments.is_empty());
        let start = listed.clone().map(StreamTrack::start_us).max()?;
        let end = listed.map(StreamTrack::end_us).min()?;
        (end > start).then_some((start, end))
    }

    /// The player's tracks, the ids in `selected` marked as playing.
    pub fn media_tracks(&self, selected: &[&str]) -> Vec<crate::MediaTrack> {
        self.tracks.iter().map(|t| t.media_track(selected.contains(&t.id.as_str()))).collect()
    }

    /// Numbers the tracks by type in their order (`v:0`, `v:1`, `a:0`, `t:0`, …): the ids the engines report.
    pub fn number_tracks(&mut self) {
        let mut counts = [0usize; 3];
        for track in &mut self.tracks {
            let (slot, prefix) = match track.kind() {
                TrackType::VIDEO => (0, 'v'),
                TrackType::AUDIO => (1, 'a'),
                TrackType::TEXT => (2, 't'),
            };
            track.id = format!("{prefix}:{}", counts[slot]);
            counts[slot] += 1;
        }
    }
}

/// How a stream format stores itself for offline playback: what to fetch, and the manifest rewritten to the names
/// they're stored as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreResource {
    /// Absolute URL to fetch.
    pub url: String,
    /// The name it is stored as, relative to the stored manifest (a path: `QualityLevels(…)/Fragments(…)`).
    pub name: String,
    /// It is a manifest of its own (an HLS media playlist) that names more resources: read with the same format.
    pub manifest: bool,
}

/// What a format plans to store of one manifest: what it references, and its text rewritten to the stored names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorePlan {
    pub resources: Vec<StoreResource>,
    /// The manifest as stored (what references the resources by their stored names).
    pub text: String,
}

/// A streaming format (Nucleus's streaming modules): how its manifests read, and what a player needs to play or
/// store it.
pub trait StreamingFormat: Send + Sync {
    /// Its name in messages (`HLS`).
    fn name(&self) -> &'static str;
    /// Whether `uri` is a manifest of it (by its path: `.m3u8`, `.mpd`, `.ism/Manifest`).
    fn handles(&self, uri: &str) -> bool;
    /// Its manifest's MIME type.
    fn mime_type(&self) -> &'static str;
    /// The manifest `text` read from `url` as a presentation, its tracks numbered ([`Presentation::number_tracks`]);
    /// `now_ms` the wall clock (Unix ms), what a live DASH stream's segments are counted from.
    fn parse(&self, text: &str, url: &str, now_ms: i64) -> Result<Presentation, String>;
    /// HLS: a media playlist `text` read from `url`, its segments set on `track`; whether the playlist has ended
    /// (`EXT-X-ENDLIST`) and its target duration (µs). The other formats list their segments in the manifest.
    fn parse_media(&self, text: &str, url: &str, track: &mut StreamTrack) -> Result<MediaPlaylistInfo, String> {
        let _ = (text, url, track);
        Err(format!("{}: no media playlists", self.name()))
    }
    /// The initialization segment of `track` where the format has none to fetch but tells how to make it (Smooth
    /// Streaming's, from its codec data).
    fn init_segment(&self, track: &StreamTrack) -> Option<Vec<u8>> {
        let _ = track;
        None
    }
    /// A segment of `track` as fetched (`bytes`; `key` its encryption key's bytes when it has one: [`Segment::key`]),
    /// made playable by Media Source Extensions: decrypted, as fragmented MP4 where it isn't (Smooth Streaming's
    /// fragments get the decode time they carry elsewhere, a transport stream is remuxed, with an initialization
    /// segment ahead of its first fragment); as it is otherwise. An error when it can't be.
    fn finish_segment(
        &self,
        track: &StreamTrack,
        segment: &Segment,
        bytes: Vec<u8>,
        key: Option<&[u8]>,
    ) -> Result<Vec<u8>, String> {
        let _ = (track, segment, key);
        Ok(bytes)
    }
    /// What storing the manifest `text` read from `url` takes, and its stored text: each resource it references
    /// stored whole once (a byte range of it read from the stored file, as from the server), named by the format or
    /// by `name` (given the resource's absolute URL and whether it is a manifest: the downloader's names, unique in
    /// the stored media: Nucleus's `p<n>.m3u8`, `r<n><ext>`). A live stream can't be stored: an error.
    fn store_plan(
        &self,
        text: &str,
        url: &str,
        name: &mut dyn FnMut(&str, bool) -> String,
    ) -> Result<StorePlan, String>;
    /// The name the stored copy's manifest is kept as.
    fn stored_manifest_name(&self) -> &'static str;
    /// The manifest `text` (read from `url`) with the video variant `keep` (one of its parsed presentation's) its only
    /// one: what an engine adapting by itself, with no way to be told a variant, plays to keep to it (Windows' Media
    /// Foundation, the manifest served so by its proxy). None when it can't be written so.
    fn keep_variant(&self, text: &str, url: &str, keep: &StreamTrack) -> Option<String> {
        let _ = (text, url, keep);
        None
    }
}

/// What a media playlist told beside its segments.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MediaPlaylistInfo {
    /// It has an end (`EXT-X-ENDLIST`): not live.
    pub ended: bool,
    /// Its target duration, in µs: how often a live one is read again.
    pub target_duration_us: i64,
}

static FORMATS: RwLock<Vec<Arc<dyn StreamingFormat>>> = RwLock::new(Vec::new());

/// Adds a format (the platform's, as it sets its engine; once each: a format already there is not added again).
pub fn register_streaming_format(format: Arc<dyn StreamingFormat>) {
    let mut formats = FORMATS.write().unwrap_or_else(|e| e.into_inner());
    if !formats.iter().any(|f| f.name() == format.name()) {
        formats.push(format);
    }
}

/// The registered format of `uri`, if it is a manifest of one.
pub fn streaming_format_for(uri: &str) -> Option<Arc<dyn StreamingFormat>> {
    FORMATS.read().unwrap_or_else(|e| e.into_inner()).iter().find(|f| f.handles(uri)).cloned()
}

/// The registered format named `name` (`HLS`, `DASH`, `Smooth Streaming`).
pub fn streaming_format(name: &str) -> Option<Arc<dyn StreamingFormat>> {
    FORMATS.read().unwrap_or_else(|e| e.into_inner()).iter().find(|f| f.name() == name).cloned()
}

/// Sets `track`'s segments from its segment index (`bytes`, the `sidx` box [`StreamTrack::index`] names): each
/// reference a byte range of the index's file, following the index (ISO/IEC 14496-12 §8.16.3). `offset_us` is where
/// the track's period starts.
pub fn apply_segment_index(track: &mut StreamTrack, bytes: &[u8], offset_us: i64) -> Result<(), String> {
    let index = track.index.take().ok_or("no segment index to read")?;
    let sidx = crate::mp4::find(bytes, b"sidx").ok_or("no sidx box in the segment index")?;
    let b = sidx.body;
    let be32 = |at: usize| b.get(at..at + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]) as u64);
    let version = *b.first().ok_or("an empty sidx")?;
    let timescale = be32(8).ok_or("a short sidx")?.max(1);
    let (earliest, first_offset, mut at) = if version == 0 {
        (be32(12).ok_or("a short sidx")?, be32(16).ok_or("a short sidx")?, 20)
    } else {
        let hi = |o: usize| Some((be32(o)? << 32) | be32(o + 4)?);
        (hi(12).ok_or("a short sidx")?, hi(20).ok_or("a short sidx")?, 28)
    };
    let count = b.get(at + 2..at + 4).map_or(0, |x| u16::from_be_bytes([x[0], x[1]]) as usize);
    at += 4;
    // References are counted from the first byte after the sidx box, in the index's file.
    let file_offset = index.range.map_or(0, |r| r.offset) + (sidx.offset + sidx.size()) as u64 + first_offset;
    let mut offset = file_offset;
    let mut time = earliest;
    let mut segments = Vec::with_capacity(count);
    for n in 0..count {
        let size = be32(at).ok_or("a short sidx")? & 0x7fff_ffff;
        let duration = be32(at + 4).ok_or("a short sidx")?;
        let mut s = Segment::new(
            index.url.clone(),
            offset_us + (time as i128 * 1_000_000 / timescale as i128) as i64,
            (duration as i128 * 1_000_000 / timescale as i128) as i64,
            n as u64,
        );
        s.range = Some(ByteRange { offset, length: size });
        s.time = Some(time);
        segments.push(s);
        offset += size;
        time += duration;
        at += 12;
    }
    track.segments = segments;
    Ok(())
}

// ---- URLs (what manifests reference, resolved as a browser does) ----

/// `url` without its fragment and query.
pub fn path_of(url: &str) -> &str {
    let end = url.find(['?', '#']).unwrap_or(url.len());
    &url[..end]
}

/// The extension of `url`'s last path segment, dot included and lowercase (`.m4s`), or empty (Nucleus's
/// `extensionOf`: 1 to 5 letters or digits).
pub fn extension_of(url: &str) -> String {
    let path = path_of(url);
    let segment = &path[path.rfind('/').map_or(0, |i| i + 1)..];
    match segment.rfind('.') {
        Some(dot) => {
            let ext = &segment[dot..];
            if (2..=6).contains(&ext.len()) && ext[1..].chars().all(|c| c.is_ascii_alphanumeric()) {
                ext.to_ascii_lowercase()
            } else {
                String::new()
            }
        }
        None => String::new(),
    }
}

/// `reference` resolved against `base` as a browser would (RFC 3986 for the cases manifests use; Nucleus's
/// `resolveUrl`): an absolute URL as it is, `//host/…` with the base's scheme, `/…` on the base's origin, the rest
/// beside the base's last segment, `.` and `..` removed. A path-only base (a page-relative `/media/x.m3u8`) has no
/// origin.
pub fn resolve_url(base: &str, reference: &str) -> String {
    let reference = reference.trim();
    if has_scheme(reference) {
        return reference.to_string();
    }
    let scheme_end = base.find("://");
    let origin = match scheme_end {
        Some(at) => {
            let host_start = at + 3;
            let end = base[host_start..].find(['/', '?', '#']).map_or(base.len(), |i| host_start + i);
            &base[..end]
        }
        None => "",
    };
    if let Some(rest) = reference.strip_prefix("//") {
        return match scheme_end {
            Some(at) => format!("{}//{rest}", &base[..=at]),
            None => reference.to_string(),
        };
    }
    if reference.starts_with('/') {
        return format!("{origin}{}", normalize(reference));
    }
    if reference.is_empty() {
        return base.to_string();
    }
    let base_path = &path_of(base)[origin.len()..];
    let dir = &base_path[..base_path.rfind('/').unwrap_or(0)];
    if reference.starts_with('?') {
        return format!("{origin}{}{reference}", path_of(base).strip_prefix(origin).unwrap_or(""));
    }
    format!("{origin}{}", normalize(&format!("{dir}/{reference}")))
}

fn has_scheme(s: &str) -> bool {
    let Some(colon) = s.find(':') else { return false };
    let scheme = &s[..colon];
    !scheme.is_empty()
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
        // (a Windows drive letter is a path, not a scheme)
        && scheme.len() > 1
}

/// `path` without `.` and `..` segments, its query kept.
fn normalize(path: &str) -> String {
    let (path, query) = match path.find('?') {
        Some(q) => (&path[..q], &path[q..]),
        None => (path, ""),
    };
    let mut out: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    let trailing = if path.ends_with('/') && !out.is_empty() { "/" } else { "" };
    format!("/{}{trailing}{query}", out.join("/"))
}

/// The value of attribute `name` in an HLS attribute list (`NAME=value,OTHER="quoted, value"`), quotes removed.
pub fn attribute_list(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i] == b',' || bytes[i] == b' ') {
            i += 1;
        }
        let key_start = i;
        while i < bytes.len() && bytes[i] != b'=' && bytes[i] != b',' {
            i += 1;
        }
        let key = text[key_start..i].trim().to_string();
        if i >= bytes.len() || bytes[i] == b',' {
            continue;
        }
        i += 1;
        let value = if i < bytes.len() && bytes[i] == b'"' {
            let start = i + 1;
            let end = text[start..].find('"').map_or(text.len(), |e| start + e);
            i = (end + 1).min(text.len());
            text[start..end].to_string()
        } else {
            let start = i;
            while i < bytes.len() && bytes[i] != b',' {
                i += 1;
            }
            text[start..i].trim().to_string()
        };
        if !key.is_empty() {
            out.insert(key, value);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A track's codec as the player lists it: of a muxed variant's codecs the one of its kind, a text track's own type.
    #[test]
    fn tracks_name_their_codecs() {
        let mut muxed = StreamTrack::new("v:0", TrackType::VIDEO);
        muxed.codecs = Some("avc1.64001f,mp4a.40.2".into());
        assert_eq!(muxed.media_track(true).sample_mime_type.as_deref(), Some("video/avc"));
        let mut audio = StreamTrack::new("a:0", TrackType::AUDIO);
        audio.codecs = Some("ec-3".into());
        assert_eq!(audio.media_track(false).sample_mime_type.as_deref(), Some("audio/eac3"));
        let mut text = StreamTrack::new("t:0", TrackType::TEXT);
        text.mime_type = Some("text/vtt".into());
        assert_eq!(text.sample_mime_type().as_deref(), Some("text/vtt"));
        text.mime_type = Some("application/mp4".into());
        text.codecs = Some("stpp.ttml.im1t".into());
        assert_eq!(text.sample_mime_type().as_deref(), Some("application/ttml+xml"));
        assert_eq!(StreamTrack::new("v:1", TrackType::VIDEO).sample_mime_type(), None);
    }

    // Nucleus's OfflineDownloaderTest.resolvesLikeABrowser.
    #[test]
    fn resolves_like_a_browser() {
        let base = "https://cdn.example/a/b/master.m3u8?token=1";
        assert_eq!(resolve_url(base, "v1/index.m3u8"), "https://cdn.example/a/b/v1/index.m3u8");
        assert_eq!(resolve_url(base, "../seg.ts"), "https://cdn.example/a/seg.ts");
        assert_eq!(resolve_url(base, "/root.ts"), "https://cdn.example/root.ts");
        assert_eq!(resolve_url(base, "//other.example/x.ts"), "https://other.example/x.ts");
        assert_eq!(resolve_url(base, "http://abs.example/y.ts"), "http://abs.example/y.ts");
        // A page-relative base (the web runner's fixtures) has no origin.
        assert_eq!(resolve_url("/fixtures/hls.m3u8", "hls-0.m4s"), "/fixtures/hls-0.m4s");
        // Smooth Streaming's paths with parentheses, and a base ending in a directory.
        assert_eq!(
            resolve_url("http://h/a.ism/Manifest", "QualityLevels(1)/Fragments(video=0)"),
            "http://h/a.ism/QualityLevels(1)/Fragments(video=0)"
        );
        assert_eq!(resolve_url("http://h/dir/", "x.m4s"), "http://h/dir/x.m4s");
        assert_eq!(resolve_url("http://h", "x.m4s"), "http://h/x.m4s");
    }

    #[test]
    fn extensions_as_nucleus_reads_them() {
        assert_eq!(extension_of("https://h/a/seg0.M4S?x=1"), ".m4s");
        assert_eq!(extension_of("https://h/a/noext"), "");
        assert_eq!(extension_of("https://h/a.b/c"), "");
        assert_eq!(extension_of("https://h/a/x.toolongext"), "");
        assert_eq!(Container::of_url("http://h/s.ts", Container::Mp4), Container::Ts);
        assert_eq!(Container::of_url("http://h/s", Container::WebM), Container::WebM);
    }

    #[test]
    fn attribute_lists_keep_quoted_commas() {
        let a = attribute_list(r#"BANDWIDTH=1500000,RESOLUTION=640x480,CODECS="avc1.42c01e,mp4a.40.2",AUDIO="aud""#);
        assert_eq!(a["BANDWIDTH"], "1500000");
        assert_eq!(a["RESOLUTION"], "640x480");
        assert_eq!(a["CODECS"], "avc1.42c01e,mp4a.40.2");
        assert_eq!(a["AUDIO"], "aud");
    }

    #[test]
    fn segments_are_found_by_time() {
        let mut t = StreamTrack::new("v:0", TrackType::VIDEO);
        t.segments = (0..3).map(|i| Segment::new(format!("s{i}"), i * 2_000_000, 2_000_000, i as u64)).collect();
        assert_eq!(t.segment_at(0), Some(0));
        assert_eq!(t.segment_at(1_999_999), Some(0));
        assert_eq!(t.segment_at(2_000_000), Some(1));
        assert_eq!(t.segment_at(6_000_000), None);
        assert_eq!(t.end_us(), 6_000_000);
        let mut p = Presentation { tracks: vec![t, StreamTrack::new("x", TrackType::AUDIO)], ..Default::default() };
        p.number_tracks();
        assert_eq!(p.tracks[0].id, "v:0");
        assert_eq!(p.tracks[1].id, "a:0");
        assert_eq!(p.range_us(), Some((0, 6_000_000)));
    }
}
