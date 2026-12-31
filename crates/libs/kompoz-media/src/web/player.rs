//! The media player's engine on the web (Nucleus's webMain `WebPlaybackEngine`): an HTML `<video>` (an `<audio>`
//! for an audio player) per session, never in the page, its frames copied into the app's WebGPU content by the GPU
//! itself — the session hands the surface its element (a [`GpuVideoFrame`] of `VideoBuffer::Web`), the renderer copies what the element shows
//! as it draws it (`copyExternalImageToTexture`; where a browser's copy takes no `<video>`, Firefox's, through a 2D
//! canvas of the element's): the decoder's picture never comes into the module's memory, and it is drawn as any
//! content is (clipped, scaled, the subtitles and the overlay over it).
//!
//! - **Sources**: a URL as it is (http(s), `blob:`, `data:`, one relative to the page); the app's own files through
//!   blob URLs — a resource's URI is already one (kompoz-resources' `Res.getUri` on the web), FileKit's picked files
//!   (`content://kompoz/picked/…`) and the files the platform keeps (dropped, pasted, embedded with
//!   `kompoz_platform::web::embed_assets`: [`open_asset`](kompoz_media_engine::MediaPlaybackState::open_asset)
//!   names one) are made blobs of their bytes. A media of another origin is asked for with CORS (`crossOrigin`), so
//!   that its picture can be drawn; a server that doesn't allow it is asked again without, and the media plays, but
//!   the browser forbids the page to read its picture (none is drawn; its sound plays).
//! - **Headers**: an element sends none of the app's: a media with headers is fetched whole with them first (a CORS
//!   request: the server must allow them), then played from a blob URL. The browser's own headers (Cookie, Referer,
//!   User-Agent, Range…) can't be set.
//! - **Tracks**: the element's lists where the browser has them — its text tracks everywhere (in-band and their
//!   cues), audio and video tracks where the browser exposes them (Safari; Chrome and Firefox keep them behind a
//!   flag). A text track's cues come as the media's cues, its metadata tracks' as timed metadata.
//! - **Seeks**: exact, or to the key frame nearest ([`SeekMode::CLOSEST_SYNC`]) where the browser has
//!   `HTMLMediaElement.fastSeek` (Firefox, Safari). A live stream's window is the element's seekable ranges.
//! - **Rate** with the pitch kept or not (`preservesPitch`), volume, a gapless loop (the element's own).
//! - **Audio effects** (Nucleus's WebAudio graph): the element's sound through peaking `BiquadFilterNode`s (the
//!   equalizer), a `GainNode` (the loudness) and an `AnalyserNode` (the output level); **silences skipped** by playing
//!   them 4× faster (the element can't look ahead to jump over them), told by an analyser of the source. Not for a
//!   media of another origin its server doesn't allow with CORS (WebAudio would silence it): it keeps its sound.
//! - **Stats**: `getVideoPlaybackQuality`'s frames, the buffered range ahead of the position; the frame on screen
//!   (`requestVideoFrameCallback`'s media time) where the browser tells it.
//! - **Errors** by the element's `MediaError` codes: network, decode (a codec), source not supported — which the
//!   spec also gives a server that can't be reached, told apart by a probe of the URL.
//! - **Side files** (an external subtitle track's): fetched by the page (a blob's, a relative URL, another origin's
//!   with CORS), the app's own read from it.
//! - **Thumbnails**: an element of their own, sought, drawn into a canvas fitted to the size asked for (a media of
//!   another origin needs CORS).
//!
//! What an element does comes back as the page's `media` records (media.js's), handed here by the loop
//! ([`record`]); the loop asks for new frames at each animation frame ([`tick`]).

use kompoz_media_engine::{EqualizerBand, MediaInfo, MediaTrack, SessionErrorKind, TimedMetadata, TrackType};

/// What a `media` record told (media.js's, for the element of a handle).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MediaRecord {
    Ready(MediaInfo),
    Buffering(bool),
    Seeked(i64),
    Looped,
    Ended,
    Resize(i32, i32),
    PausedByBrowser,
    /// (stage 19) The element in the browser's picture-in-picture window, or out of it.
    PictureInPicture(bool),
    Error(SessionErrorKind, String),
    Tracks(Vec<MediaTrack>),
    Cues(Vec<String>),
    Metadata(TimedMetadata),
    /// A work of the module's (a thumbnail, a fetch) is done: what it brought waits under its id.
    Done,
}

/// A record's fields (`what`, then the rest, decoded) as what it tells; none for one it doesn't know.
pub(crate) fn parse_record(what: &str, fields: &[String]) -> Option<MediaRecord> {
    let field = |i: usize| fields.get(i).map(String::as_str).unwrap_or("");
    let int = |i: usize| field(i).parse::<i64>().ok();
    Some(match what {
        "ready" => {
            // (duration ms, 0 when unknown or unbounded; width; height; whether it has sound: 1, 0, or unknown)
            let (w, h) = (int(1).unwrap_or(0) as i32, int(2).unwrap_or(0) as i32);
            let mut info = MediaInfo::new(int(0).unwrap_or(0).max(0), w, h);
            info.has_audio = field(3) != "0";
            info.mime_type = Some(field(4).to_string()).filter(|m| !m.is_empty());
            MediaRecord::Ready(info)
        }
        "buffering" => MediaRecord::Buffering(field(0) == "1"),
        "seeked" => MediaRecord::Seeked(int(0)?),
        "looped" => MediaRecord::Looped,
        "ended" => MediaRecord::Ended,
        "resize" => MediaRecord::Resize(int(0)? as i32, int(1)? as i32),
        "paused" => MediaRecord::PausedByBrowser,
        "pip" => MediaRecord::PictureInPicture(field(0) == "1"),
        "error" => {
            let (kind, message) = error_of(int(0).unwrap_or(-1), field(1) != "0", field(2));
            MediaRecord::Error(kind, message)
        }
        "tracks" => MediaRecord::Tracks(parse_tracks(field(0))),
        "cues" => MediaRecord::Cues(parse_cues(field(0))),
        "metadata" => MediaRecord::Metadata(TimedMetadata {
            scheme_id_uri: match field(0) {
                // (WebKit's DataCue type for ID3 frames)
                "org.id3" | "com.apple.quicktime.HLS" => kompoz_media_engine::ID3_SCHEME.to_string(),
                scheme => scheme.to_string(),
            },
            value: field(1).to_string(),
            id: field(2).to_string(),
            data: field(3).to_string(),
            presentation_time_ms: int(4).unwrap_or(0),
            duration_ms: int(5).unwrap_or(0).max(0),
        }),
        "done" => MediaRecord::Done,
        _ => return None,
    })
}

/// What failed, by what media.js says: a `MediaError` code (1 aborted, 2 network, 3 decode, 4 source not supported,
/// `reachable` telling a server that answered from one that didn't, as the spec gives both code 4 — a source of
/// the page's own, a blob's or a Media Source's, is always reachable), an HTTP status of a fetch with headers
/// (100 + it), or 0 for a fetch nothing answered; the browser's message added. A code 4 whose message names a
/// decoder (Firefox's "Failed to init decoder": a codec it has no working decoder for) is the codec's.
pub(crate) fn error_of(code: i64, reachable: bool, message: &str) -> (SessionErrorKind, String) {
    let with = |text: String| if message.is_empty() { text } else { format!("{text}: {message}") };
    match code {
        0 => (SessionErrorKind::Network, with("the server cannot be reached".into())),
        2 => (SessionErrorKind::Network, with("MediaError 2 (network)".into())),
        3 => (SessionErrorKind::Codec, with("MediaError 3 (decode)".into())),
        4 if reachable && message.to_ascii_lowercase().contains("decoder") => {
            (SessionErrorKind::Codec, with("MediaError 4 (no decoder for it)".into()))
        }
        4 if reachable => (SessionErrorKind::Source, with("MediaError 4 (source not supported)".into())),
        4 => (SessionErrorKind::Network, with("MediaError 4: the server cannot be reached".into())),
        100..=699 => (SessionErrorKind::Source, with(format!("HTTP {}", code - 100))),
        _ => (SessionErrorKind::Unknown, with(format!("MediaError {code}"))),
    }
}

/// (stage 18) The codecs an MP4's (or a QuickTime file's) index names (RFC 6381: `avc1.42c00d`, `mp4a.40.2`), its
/// `moov` box read where `src` has it whole (a file's first and last MiB: an index at its start or at its end); none
/// for another container.
pub(crate) fn mp4_codecs(src: &mut dyn kompoz_video::container::ByteSource) -> Vec<String> {
    let len = src.len();
    let mut at = 0u64;
    while at + 8 <= len {
        let mut head = [0u8; 16];
        let n = src.read_at(at, &mut head);
        if n < 8 {
            break;
        }
        let size = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) {
            1 if n >= 16 => u64::from_be_bytes(head[8..16].try_into().expect("8 bytes")),
            0 => len - at,
            size => u64::from(size),
        };
        if size < 8 {
            break;
        }
        if &head[4..8] == b"moov" {
            if size > 64 << 20 {
                break;
            }
            let mut moov = vec![0u8; size as usize];
            if src.read_at(at, &mut moov) as u64 != size {
                break;
            }
            return kompoz_media_engine::mp4::codecs_of_init(&moov);
        }
        at += size;
    }
    Vec::new()
}

/// Tracks as media.js writes them (Nucleus's `decodeStreamTracks`): one a line, fields between tabs — `<v|a|t>:<index>`,
/// label, language, width, height, bitrate, selected (`1`).
pub(crate) fn parse_tracks(encoded: &str) -> Vec<MediaTrack> {
    encoded
        .lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 7 {
                return None;
            }
            let r#type = match f[0].split(':').next()? {
                "v" => TrackType::VIDEO,
                "a" => TrackType::AUDIO,
                "t" => TrackType::TEXT,
                _ => return None,
            };
            let text = |s: &str| (!s.is_empty()).then(|| s.to_string());
            Some(MediaTrack {
                id: f[0].to_string(),
                r#type,
                label: text(f[1]),
                language: text(f[2]),
                width: f[3].parse().unwrap_or(0),
                height: f[4].parse().unwrap_or(0),
                bitrate: f[5].parse().unwrap_or(0),
                selected: f[6] == "1",
                playable: true,
                // (a media element's tracks don't tell their codecs; an adaptive stream's do: media_stream.rs)
                sample_mime_type: None,
            })
        })
        .collect()
}

/// Cues as media.js writes them (the active cues' texts, split by U+0001), each as plain text: WebVTT's tags (`<b>`,
/// `<v Speaker>`, `<00:01.000>`) gone, its character references read.
pub(crate) fn parse_cues(encoded: &str) -> Vec<String> {
    if encoded.is_empty() {
        return Vec::new();
    }
    encoded.split('\u{1}').map(cue_text).filter(|c| !c.is_empty()).collect()
}

fn cue_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        if c == '<'
            && let Some(end) = rest.find('>')
        {
            rest = &rest[end + 1..];
            continue;
        }
        if c == '&' {
            let entity = [("&amp;", '&'), ("&lt;", '<'), ("&gt;", '>'), ("&nbsp;", '\u{a0}'), ("&lrm;", '\u{200e}')]
                .into_iter()
                .chain([("&rlm;", '\u{200f}')])
                .find(|(name, _)| rest.starts_with(name));
            if let Some((name, ch)) = entity {
                out.push(ch);
                rest = &rest[name.len()..];
                continue;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out.trim().to_string()
}

/// `start end` (ms) as media.js writes the element's seekable range; none when it has none.
pub(crate) fn parse_range(text: &str) -> Option<std::ops::RangeInclusive<i64>> {
    let (a, b) = text.split_once(' ')?;
    let (a, b) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
    (a.is_finite() && b.is_finite() && b > a && a >= 0.0).then(|| a.round() as i64..=b.round() as i64)
}

/// `total dropped ahead_ms` as media.js writes the element's stats: frames shown and dropped, ms buffered ahead.
pub(crate) fn parse_stats(text: &str) -> kompoz_media_engine::PlaybackStats {
    let mut n = text.split(' ').map(|v| v.parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.0).max(0.0));
    let (total, dropped, ahead) = (n.next().unwrap_or(0.0), n.next().unwrap_or(0.0), n.next().unwrap_or(0.0));
    kompoz_media_engine::PlaybackStats {
        rendered_frames: (total - dropped).max(0.0) as i64,
        dropped_frames: dropped as i64,
        buffered_ahead_ms: ahead.round() as i64,
    }
}

/// Where a session's media comes from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Source {
    /// A URL the element loads itself (relative ones to the page).
    Url(String),
    /// A file FileKit picked (its URI), played from its bytes.
    Picked(String),
    /// A file the platform keeps (its path: dropped, pasted, an asset embedded), played from its bytes.
    Kept(String),
    /// Nothing the page can read: why.
    Unreadable(String),
}

/// Where `uri` is: `kept` tells whether the platform keeps a file of a path.
pub(crate) fn source_of(uri: &str, kept: impl Fn(&str) -> bool) -> Source {
    if uri.starts_with(kompoz_platform::backend::web::PICKED) {
        return Source::Picked(uri.to_string());
    }
    if let Some(path) = uri.strip_prefix("file://") {
        let path = kompoz_platform::backend::web::decoded(path);
        return if kept(&path) {
            Source::Kept(path)
        } else {
            Source::Unreadable(format!("{uri}: the page has no files (a picked or bundled file plays)"))
        };
    }
    let scheme = uri
        .split_once(':')
        .map(|(s, _)| s)
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')));
    if scheme.is_none() && kept(uri) {
        return Source::Kept(uri.to_string());
    }
    Source::Url(uri.to_string())
}

/// The MIME type of a file by its name's extension (a blob's type: the browser sniffs the media anyway).
pub(crate) fn mime_of(name: &str) -> &'static str {
    let name = name.split(['?', '#']).next().unwrap_or(name);
    match name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).as_deref() {
        Some("mp4" | "m4v") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mkv") => "video/x-matroska",
        Some("ogv") => "video/ogg",
        Some("mov") => "video/quicktime",
        Some("mp3") => "audio/mpeg",
        Some("m4a" | "aac") => "audio/mp4",
        Some("oga" | "ogg" | "opus") => "audio/ogg",
        Some("wav") => "audio/wav",
        Some("flac") => "audio/flac",
        Some("weba") => "audio/webm",
        _ => "",
    }
}

/// A media file's first and last MiB as the page fetched them.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct FetchedEnds {
    /// The file's length (what was read of it, where the server didn't tell: `told`).
    pub len: u64,
    pub told: bool,
    /// Whether the server gives ranges.
    pub ranged: bool,
    pub head: Vec<u8>,
    /// (empty: the head is all there is, or all that could be had)
    pub tail: Vec<u8>,
}

/// media.js's `mediaProbe` answer: the file's length (8 bytes, little-endian as all), the head's length (4), flags (4: 1
/// ranges given, 2 the length told), the head, the tail.
pub(crate) fn parse_probe(b: &[u8]) -> Option<FetchedEnds> {
    let number = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let len = u64::from_le_bytes(b.get(..8)?.try_into().ok()?);
    let (head, flags) = (number(8)? as usize, number(12)?);
    let (head, tail) = b.get(16..)?.split_at_checked(head)?;
    Some(FetchedEnds { len, told: flags & 2 != 0, ranged: flags & 1 != 0, head: head.to_vec(), tail: tail.to_vec() })
}

/// Headers as media.js reads them: a `name\tvalue` line each.
pub(crate) fn header_lines(headers: &std::collections::BTreeMap<String, String>) -> String {
    let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
    headers.iter().map(|(n, v)| format!("{}\t{}", clean(n), clean(v))).collect::<Vec<_>>().join("\n")
}

/// Equalizer bands as media.js reads them: `hz,dB` each, `;` between.
pub(crate) fn bands_text(bands: &[EqualizerBand]) -> String {
    bands.iter().map(|b| format!("{},{}", b.frequency_hz, b.gain_db)).collect::<Vec<_>>().join(";")
}

/// The id media.js's lists have for a kind of track (0 video, 1 audio, 2 text).
pub(crate) fn kind_number(r#type: TrackType) -> u32 {
    match r#type {
        TrackType::VIDEO => 0,
        TrackType::AUDIO => 1,
        TrackType::TEXT => 2,
    }
}

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub(crate) use page::{install, record, tick};

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub(super) mod page {
    use super::{
        FetchedEnds, MediaRecord, Source, bands_text, header_lines, kind_number, mime_of, parse_range, parse_record,
        parse_stats,
    };
    use crate::web::software::{self, Decoder, RemoteOrigin, SharedBytes, Soft, StreamPicture};
    use crate::web::stream::{Manifest, Stream};
    use crate::web::sys;
    use kompoz_media_engine::audio::AudioTap;
    use kompoz_media_engine::engine::{FailedSession, MediaProbeLoader};
    use kompoz_media_engine::probe::{Budget, Fetched, ProbeOutcome, probe_source};
    use kompoz_media_engine::software_video::demux::VideoDemuxer;
    use kompoz_media_engine::software_video::{CodedSource, SourceNext};
    use kompoz_media_engine::{
        EngineConfig, EqualizerBand, ExtensionRendererMode, Fetcher, FrameLoader, GpuVideoFrame, PlaybackEngine,
        PlaybackSession, PlaybackStats, SeekMode, SessionErrorKind, SessionListener, TrackType, VideoFrame,
        VideoOutput, set_platform_playback_engine_factory,
    };
    use kompoz_platform::backend::web as backend;
    use kompoz_video::container::Bytes;
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, HashMap};
    use std::future::Future;
    use std::ops::RangeInclusive;
    use std::pin::Pin;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::task::{Poll, Waker};

    /// What a session's records go to, by its element's handle.
    struct Live {
        listener: SessionListener,
        output: Option<VideoOutput>,
        /// Whether it plays (asked to, and not paused by the browser since): frames are looked for at each turn.
        playing: Rc<Cell<bool>>,
        /// (stage 17 V9) The log encoding its container's metadata names (its frames' transfer).
        log: Rc<Cell<Option<kompoz_media_engine::LogCurve>>>,
        /// (stage 18) Whether KompozR decodes its picture.
        ours: Rc<Ours>,
    }

    /// (stage 18) Whether KompozR decodes a session's picture (see media_software): what it is decided from, the
    /// element's records held while it is, the decoding once it does.
    struct Ours {
        mode: ExtensionRendererMode,
        /// The file: a URL with its headers' lines, or its bytes.
        origin: RefCell<Origin>,
        /// The element's records held while it is decided (none: not deciding).
        held: RefCell<Option<Vec<(String, Vec<String>)>>>,
        /// Whether the element's failure to decode had the file tried.
        tried: Cell<bool>,
        /// (stage 18) Whether its failure had a codec the browser may take later waited for.
        waited: Cell<bool>,
        soft: RefCell<Option<Rc<Soft>>>,
        /// An adaptive stream's picture KompozR decodes (media_stream's player makes it).
        picture: Rc<RefCell<Option<Rc<StreamPicture>>>>,
        /// Reading what the file is (its colours, its video), and deciding.
        scope: RefCell<Option<kompoz_coroutines::CoroutineScope>>,
        /// (stage 18) The URL and headers' lines the element is given once it is decided (the mode preferring
        /// KompozR's decoders: none read before).
        deferred: RefCell<Option<(String, String)>>,
        /// What the app asked of the session (for a decoding started later).
        rate: Cell<f32>,
        /// (stage 18) The volume (of the sound KompozR plays, once it does).
        volume: Cell<f32>,
        looping: Cell<bool>,
        to_key: Cell<bool>,
        /// (stage 20) The player's tap (for the sound KompozR plays, once it does).
        tap: RefCell<Option<Arc<AudioTap>>>,
    }

    enum Origin {
        Url(String, String),
        Bytes(Arc<Vec<u8>>),
        /// (a stored download, by its key in Cache Storage)
        Cached(String),
        None,
    }

    impl Ours {
        fn new(mode: ExtensionRendererMode) -> Ours {
            Ours {
                mode,
                origin: RefCell::new(Origin::None),
                held: RefCell::new(None),
                tried: Cell::new(false),
                waited: Cell::new(false),
                soft: RefCell::new(None),
                picture: Rc::new(RefCell::new(None)),
                deferred: RefCell::new(None),
                scope: RefCell::new(None),
                rate: Cell::new(1.0),
                volume: Cell::new(1.0),
                looping: Cell::new(false),
                to_key: Cell::new(false),
                tap: RefCell::new(None),
            }
        }

        fn soft(&self) -> Option<Rc<Soft>> {
            self.soft.borrow().clone()
        }

        fn picture(&self) -> Option<Rc<StreamPicture>> {
            self.picture.borrow().clone()
        }

        /// Runs `work` in the session's scope (made the first time).
        fn launch(&self, work: impl Future<Output = ()> + 'static) {
            let mut scope = self.scope.borrow_mut();
            let scope = scope.get_or_insert_with(|| {
                kompoz_coroutines::CoroutineScope::new_supervisor(
                    &kompoz_coroutines::Dispatcher::main(),
                    kompoz_coroutines::CoroutineContext::new(),
                )
            });
            scope.launch(work);
        }
    }

    /// Whether an element's `error` record tells a media it couldn't decode (`MediaError` 3, or 4 from a server that
    /// answered: a container or codec it doesn't play).
    fn failed_to_decode(fields: &[String]) -> bool {
        match fields.first().map(String::as_str) {
            Some("3") => true,
            Some("4") => fields.get(1).is_some_and(|r| r != "0"),
            _ => false,
        }
    }

    /// (stage 18) Whether a thumbnail of a file (its bytes) is KompozR's decoders' first: its video one they decode
    /// that the browser's elements don't play (or the mode prefers them).
    fn thumbnail_by_ours(mode: ExtensionRendererMode, bytes: &Arc<Vec<u8>>) -> bool {
        if mode == ExtensionRendererMode::OFF {
            return false;
        }
        let Some(mut demuxer) = VideoDemuxer::open(Box::new(SharedBytes(bytes.clone()))) else { return false };
        let info = demuxer.info().clone();
        let Some(stream) = info.video.as_ref() else { return false };
        let Some(codec) = stream.codec else { return false };
        let first = match demuxer.next() {
            SourceNext::Frame(f) => f.data,
            _ => Vec::new(),
        };
        let codecs = software::codec_string(codec, &stream.config, &first);
        let plays = software::element_types(info.container, info.webm, codec, codecs.as_deref())
            .iter()
            .any(|t| sys::media_can_play(t));
        software::uses_ours(mode, Some(codec), plays)
    }

    /// (stage 18) Decides whether KompozR decodes the picture of the session of element `handle` (`ends`: its URL's
    /// first and last MiB, where it is one, `length` the file's length where the server told it; `failed`: the
    /// element failed to decode it), and starts it if so; the element's records held meanwhile then go where they
    /// belong.
    async fn decide(
        handle: u32,
        ends: Option<kompoz_video::container::HeadAndTail>,
        length: Option<u64>,
        failed: bool,
    ) {
        let mode = LIVE.with(|l| l.borrow().get(&handle).map(|l| l.ours.mode));
        let ours_decodes =
            mode.is_some_and(|m| m != ExtensionRendererMode::OFF) && try_ours(handle, ends, length, failed).await;
        if !ours_decodes {
            // (the element's: it reads ahead as it does — its source given now where it waited)
            sys::media_preload(handle, true);
            let deferred = LIVE.with(|l| l.borrow().get(&handle).and_then(|l| l.ours.deferred.borrow_mut().take()));
            if let Some((url, headers)) = deferred {
                sys::media_source(handle, &url, &headers);
            }
        }
        // (stage 18) The element failed a codec the browser may take later (H.264 while Firefox installs its
        // decoder): played again once it does, its failure not told
        let again = !ours_decodes && failed && codec_comes_later(handle).await;
        release_held(handle, again);
    }

    /// The element's records held while it was decided go where they belong (its failure dropped where it plays its
    /// source `again`).
    fn release_held(handle: u32, again: bool) {
        let Some(ours) = LIVE.with(|l| l.borrow().get(&handle).map(|l| l.ours.clone())) else { return };
        let held = ours.held.borrow_mut().take().unwrap_or_default();
        for (what, fields) in held {
            if again && what == "error" {
                continue;
            }
            record(handle, &what, &fields);
        }
    }

    /// (stage 18) Whether the file the element of `handle` failed is of codecs the browser takes no more than now but
    /// may take later ([`may_come_later`](super::super::stream::may_come_later): H.264, whose decoder a
    /// fresh Firefox profile installs some 20 s after it started): waits for it (the browser asked again every
    /// 250 ms, at most [`LATER_CODEC_WAIT_MS`](super::super::stream::LATER_CODEC_WAIT_MS)), then has the element
    /// play its source again, from where it was. False where it isn't such a file, or the codecs didn't come.
    async fn codec_comes_later(handle: u32) -> bool {
        use super::super::stream::{LATER_CODEC_WAIT_MS, may_come_later};
        let Some(ours) = LIVE.with(|l| l.borrow().get(&handle).map(|l| l.ours.clone())) else { return false };
        // (once: a failure after the source was played again is told)
        if ours.waited.replace(true) {
            return false;
        }
        let origin = match &*ours.origin.borrow() {
            Origin::Url(url, headers) => Origin::Url(url.clone(), headers.clone()),
            Origin::Bytes(b) => Origin::Bytes(b.clone()),
            Origin::Cached(key) => Origin::Cached(key.clone()),
            Origin::None => return false,
        };
        let codecs = match &origin {
            Origin::Bytes(b) => super::mp4_codecs(&mut kompoz_video::container::Bytes(b)),
            _ => match probe_ends(&origin).await {
                Some((mut ends, _)) => super::mp4_codecs(&mut ends),
                None => return false,
            },
        }
        .join(",");
        if !may_come_later(&codecs) {
            return false;
        }
        let kind = format!("video/mp4; codecs=\"{codecs}\"");
        if sys::media_can_play(&kind) {
            return false;
        }
        kompoz_platform_sys::system::log(&format!(
            "kompoz: media: the browser plays no {kind} yet (a decoder it may install later: Firefox's OpenH264): \
             waiting for it, up to {} s",
            LATER_CODEC_WAIT_MS / 1000
        ));
        let now = kompoz_runtime::clock::current_time_millis;
        let start = now();
        while now() - start < LATER_CODEC_WAIT_MS {
            kompoz_coroutines::delay_ms(250).await;
            if LIVE.with(|l| !l.borrow().contains_key(&handle)) {
                return false;
            }
            if sys::media_can_play(&kind) {
                kompoz_platform_sys::system::log(&format!(
                    "kompoz: media: the browser plays {kind} after {} ms: the element plays its source again",
                    now() - start
                ));
                sys::media_retry(handle);
                return true;
            }
        }
        false
    }

    /// A file's first and last MiB as media.js's `mediaProbe` (or, of a stored download, `mediaCachedRead`) reads
    /// them: the parts, and the file's length where it is told.
    async fn probe_ends(origin: &Origin) -> Option<(kompoz_video::container::HeadAndTail, Option<u64>)> {
        let got = match origin {
            Origin::Url(url, headers) => {
                job(|id| {
                    sys::media_probe(id, url, headers);
                    true
                })
                .await
            }
            Origin::Cached(key) => {
                job(|id| {
                    sys::media_cached_read(id, key, false);
                    true
                })
                .await
            }
            _ => None,
        }?;
        let got = super::parse_probe(&got)?;
        let length = got.told.then_some(got.len);
        Some((kompoz_video::container::HeadAndTail { head: got.head, tail: got.tail, len: got.len }, length))
    }

    /// A file's whole bytes: a URL's fetched with its headers, a stored download's read from Cache Storage.
    async fn whole(origin: &Origin) -> Option<Arc<Vec<u8>>> {
        match origin {
            Origin::Bytes(b) => Some(b.clone()),
            Origin::Url(url, headers) => job(|id| {
                sys::media_fetch_with(id, url, headers);
                true
            })
            .await
            .map(Arc::new),
            Origin::Cached(key) => job(|id| {
                sys::media_cached_read(id, key, true);
                true
            })
            .await
            .map(Arc::new),
            Origin::None => None,
        }
    }

    /// Where the decoding worker reads a session's file (`length`: as its probe told).
    fn remote_origin(origin: &Origin, length: Option<u64>) -> Option<RemoteOrigin> {
        match origin {
            Origin::Url(url, headers) => {
                Some(RemoteOrigin::Url { url: url.clone(), headers: headers.clone(), length: length.unwrap_or(0) })
            }
            Origin::Bytes(b) => Some(RemoteOrigin::Bytes(b.clone())),
            Origin::Cached(key) => Some(RemoteOrigin::Cached(key.clone())),
            Origin::None => None,
        }
    }

    /// Whether KompozR decodes it now (see [`decide`]).
    async fn try_ours(
        handle: u32,
        mut ends: Option<kompoz_video::container::HeadAndTail>,
        mut length: Option<u64>,
        failed: bool,
    ) -> bool {
        let live = |handle: u32| {
            LIVE.with(|l| {
                l.borrow()
                    .get(&handle)
                    .map(|l| (l.listener.clone(), l.output.clone(), l.playing.clone(), l.ours.clone()))
            })
        };
        let Some((_, output, _, ours)) = live(handle) else { return false };
        let origin = match &*ours.origin.borrow() {
            Origin::Url(url, headers) => Origin::Url(url.clone(), headers.clone()),
            Origin::Bytes(b) => Origin::Bytes(b.clone()),
            Origin::Cached(key) => Origin::Cached(key.clone()),
            Origin::None => Origin::None,
        };
        // (what the file is: from its bytes, else its first and last MiB — read now where they weren't —; the
        // whole file where those don't say (an MP4 whose index is in its middle) and the element failed)
        let mut bytes = match &origin {
            Origin::Bytes(b) => Some(b.clone()),
            _ => None,
        };
        if bytes.is_none()
            && ends.is_none()
            && let Some((e, l)) = probe_ends(&origin).await
        {
            ends = Some(e);
            length = l;
        }
        let mut demuxer = match (&bytes, ends) {
            (Some(b), _) => VideoDemuxer::open(Box::new(SharedBytes(b.clone()))),
            (None, Some(ends)) => VideoDemuxer::open(Box::new(ends)),
            (None, None) => None,
        };
        if demuxer.is_none() && failed && bytes.is_none() {
            bytes = whole(&origin).await;
            demuxer = bytes.as_ref().and_then(|b| VideoDemuxer::open(Box::new(SharedBytes(b.clone()))));
        }
        let Some(mut demuxer) = demuxer else { return false };
        // (looked into: a failure of the element's later is told as it is)
        ours.tried.set(true);
        let info = demuxer.info().clone();
        // (stage 18) The sound alone (a file without video, an audio-only player): KompozR's where the browser can't
        // play it
        if output.is_none() || info.video.is_none() {
            let Some(sound) = info.sound.iter().find(|s| s.codec.is_some_and(|c| c.decodes())) else { return false };
            let codec = sound.codec.expect("a codec");
            let browser_plays = !failed
                && software::sound_types(info.container, info.webm, codec).iter().any(|t| sys::media_can_play(t));
            if !ours.mode.uses_ours(browser_plays, true) {
                return false;
            }
            // (decoded in the decoding worker, the file read there by ranges; on the page's thread only from bytes the
            // module holds, where the page has no worker)
            let track = sound.id;
            let remote = match remote_origin(&origin, length) {
                Some(o) => software::open_remote_sound(&o, track).await,
                None => None,
            };
            if remote.is_none() && bytes.is_none() {
                return false;
            }
            let Some((listener, output, playing, ours)) = live(handle) else {
                if let Some(h) = remote {
                    sys::remote_drop(h);
                }
                return false;
            };
            let state = (playing.get(), ours.rate.get(), ours.looping.get(), ours.to_key.get());
            let output = output.unwrap_or_else(VideoOutput::new);
            let Some(soft) = software::start_sound(remote, bytes, info, handle, state, output, listener) else {
                return false;
            };
            kompoz_platform_sys::system::log(&format!("kompoz: media: its sound ({}) KompozR's alone", codec.mime()));
            soft.set_volume(ours.volume.get());
            if let Some(tap) = ours.tap.borrow().clone() {
                soft.set_audio_tap(tap);
            }
            *ours.soft.borrow_mut() = Some(Rc::new(soft));
            sys::request_frame();
            return true;
        }
        let Some(stream) = info.video.clone() else { return false };
        let Some(codec) = stream.codec else { return false };
        // (its first key frame: VP9's profile and depth)
        let mut first = Vec::new();
        for _ in 0..8 {
            match demuxer.next() {
                SourceNext::Frame(f) if f.key => {
                    first = f.data;
                    break;
                }
                SourceNext::Frame(_) => continue,
                _ => break,
            }
        }
        let codecs = software::codec_string(codec, &stream.config, &first);
        let browser_plays = !failed
            && software::element_types(info.container, info.webm, codec, codecs.as_deref())
                .iter()
                .any(|t| sys::media_can_play(t));
        if !software::uses_ours(ours.mode, Some(codec), browser_plays) {
            return false;
        }
        // (WebCodecs where the browser has a decoder of it, else KompozR's: KOMPOZ_WEB_VIDEO_DECODER picks)
        let forced = software::forced_decoder(kompoz_runtime::environment::var("KOMPOZ_WEB_VIDEO_DECODER").as_deref());
        // (the decoding worker first: the file read there by ranges, decoded off the page's thread)
        let remote_origin = remote_origin(&origin, length);
        let remote = match &remote_origin {
            Some(o) => software::open_remote(o, forced).await,
            None => None,
        };
        // (no worker: on the page's thread, from the whole file)
        let mut decoder = remote.map_or(Decoder::Wasm, |r| r.1);
        if remote.is_none() {
            if bytes.is_none() {
                bytes = whole(&origin).await;
            }
            if bytes.is_none() {
                return false;
            }
            decoder = match &codecs {
                Some(c) if forced != Some(Decoder::Wasm) => {
                    let (w, h) = (stream.width.max(1) as u32, stream.height.max(1) as u32);
                    let supported = job(|id| {
                        sys::codecs_supported(id, c, w, h);
                        true
                    })
                    .await
                    .is_some();
                    if supported { Decoder::WebCodecs } else { Decoder::Wasm }
                }
                _ => Decoder::Wasm,
            };
        }
        // (released meanwhile: nothing)
        let Some((listener, Some(output), playing, ours)) = live(handle) else {
            if let Some((h, _)) = remote {
                sys::remote_drop(h);
            }
            return false;
        };
        let state = (playing.get(), ours.rate.get(), ours.looping.get(), ours.to_key.get());
        // (an element waiting for its source: given it for the sound, where there is one)
        if let Some((url, headers)) = ours.deferred.borrow_mut().take()
            && info.tracks.iter().any(|t| t.kind == TrackType::AUDIO)
        {
            sys::media_source(handle, &url, &headers);
        }
        let Some(soft) =
            software::start(bytes, remote_origin, remote, info, decoder, codecs, handle, state, output, listener)
        else {
            return false;
        };
        soft.set_volume(ours.volume.get());
        if let Some(tap) = ours.tap.borrow().clone() {
            soft.set_audio_tap(tap);
        }
        *ours.soft.borrow_mut() = Some(Rc::new(soft));
        sys::request_frame();
        true
    }

    /// A work of the page's for the module (a thumbnail decoded, a file fetched): what it brought once it is done
    /// (none: it failed), and who waits for it.
    #[derive(Default)]
    struct Job {
        result: Option<Option<Vec<u8>>>,
        waker: Option<Waker>,
    }

    kompoz_runtime::tls::thread_local! {
        static LIVE: RefCell<HashMap<u32, Live>> = RefCell::new(HashMap::new());
        static JOBS: RefCell<HashMap<u32, Rc<RefCell<Job>>>> = RefCell::new(HashMap::new());
        static NEXT_JOB: Cell<u32> = const { Cell::new(1) };
    }

    /// A work of the page's started by `start` (given its id; false: it couldn't start, failed at once): what it
    /// brings, once it is done.
    pub(in crate::web) async fn job(start: impl FnOnce(u32) -> bool) -> Option<Vec<u8>> {
        let id = NEXT_JOB.with(|n| {
            let id = n.get();
            n.set(id.wrapping_add(1).max(1));
            id
        });
        let slot = Rc::new(RefCell::new(Job::default()));
        JOBS.with(|j| j.borrow_mut().insert(id, slot.clone()));
        if !start(id) {
            JOBS.with(|j| j.borrow_mut().remove(&id));
            return None;
        }
        std::future::poll_fn(move |cx| {
            let mut j = slot.borrow_mut();
            match j.result.take() {
                Some(result) => Poll::Ready(result),
                None => {
                    j.waker = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        })
        .await
    }

    /// `url`'s body, fetched by the page (the subtitles' files: a blob's, a relative URL, another origin's with
    /// CORS); the files the app holds read from it.
    fn fetch(url: &str) -> Pin<Box<dyn Future<Output = Option<Vec<u8>>>>> {
        let url = url.to_string();
        Box::pin(async move {
            match super::source_of(&url, |p| backend::read_file(p).is_some()) {
                Source::Url(url) => {
                    job(|id| {
                        sys::media_fetch(id, &url);
                        true
                    })
                    .await
                }
                Source::Picked(uri) => backend::picked_bytes(&uri).map(|b| b.to_vec()),
                Source::Kept(path) => backend::read_file(&path),
                Source::Unreadable(_) => None,
            }
        })
    }

    /// The web's engine, set as the platform starts (the page has one thread: its frames and probes are loaded
    /// asynchronously there).
    pub(crate) fn install() {
        set_platform_playback_engine_factory(Some(Arc::new(|config: &EngineConfig| {
            Rc::new(WebEngine { audio_only: config.audio_only, mode: config.extension_renderer_mode })
                as Rc<dyn PlaybackEngine>
        })));
    }

    /// A `media` record of the element `handle`'s (or of thumbnail `handle`'s), to its session.
    pub(crate) fn record(handle: u32, what: &str, fields: &[String]) {
        let Some(told) = parse_record(what, fields) else { return };
        if told == MediaRecord::Done {
            let job = JOBS.with(|j| j.borrow_mut().remove(&handle));
            if let Some(job) = job {
                let waker = {
                    let mut j = job.borrow_mut();
                    j.result = Some(sys::media_job_take(handle));
                    j.waker.take()
                };
                if let Some(w) = waker {
                    w.wake();
                }
            }
            return;
        }
        let Some((listener, output, playing, log, ours)) = LIVE.with(|l| {
            l.borrow()
                .get(&handle)
                .map(|l| (l.listener.clone(), l.output.clone(), l.playing.clone(), l.log.get(), l.ours.clone()))
        }) else {
            return;
        };
        // (stage 18) While it is decided whether KompozR decodes the picture: held; once it does: the sound's.
        if let Some(held) = ours.held.borrow_mut().as_mut() {
            held.push((what.to_string(), fields.to_vec()));
            return;
        }
        if let Some(soft) = ours.soft() {
            return soft.record(told);
        }
        // (a media the element couldn't decode: tried by KompozR's decoders before the failure is told)
        if what == "error" && failed_to_decode(fields) && !matches!(*ours.origin.borrow(), Origin::None) {
            if !ours.tried.replace(true) {
                *ours.held.borrow_mut() = Some(vec![(what.to_string(), fields.to_vec())]);
                ours.launch(decide(handle, None, None, true));
                return;
            }
            // (stage 18) Its codecs may be the browser's later (KompozR's decoders already looked into it)
            if !ours.waited.get() {
                *ours.held.borrow_mut() = Some(vec![(what.to_string(), fields.to_vec())]);
                ours.launch(async move {
                    let again = codec_comes_later(handle).await;
                    release_held(handle, again);
                });
                return;
            }
        }
        // (stage 18) A stream's picture KompozR decodes: its size, not the element's (it has only the sound's buffer)
        let picture = ours.picture();
        match told {
            // (the element failed to play the stream's sound: what it tells of its playback is no longer the
            // session's — the picture KompozR shows goes on alone)
            MediaRecord::Error(..)
            | MediaRecord::PausedByBrowser
            | MediaRecord::Ended
            | MediaRecord::Buffering(_)
            | MediaRecord::Seeked(_)
            | MediaRecord::Looped
                if picture.as_ref().is_some_and(|p| p.sound_lost()) => {}
            MediaRecord::Ready(mut info) if picture.is_some() => {
                if let Some(p) = &picture {
                    p.element_ready();
                }
                if let Some((w, h)) = picture.as_ref().and_then(|p| p.size()) {
                    (info.width, info.height) = (w, h);
                }
                info.has_video = true;
                listener.on_ready(info);
            }
            MediaRecord::Resize(..) if picture.is_some() => {}
            MediaRecord::Ready(info) => {
                if let Some(output) = &output
                    && let Some((w, h)) = sys::media_frame(handle)
                {
                    output.publish_video(element_frame(w, h, handle, log));
                }
                listener.on_ready(info);
            }
            MediaRecord::Buffering(on) => listener.on_buffering(on),
            MediaRecord::Seeked(ms) => listener.on_seek_completed(ms),
            MediaRecord::Looped => listener.on_looped(),
            MediaRecord::Ended => {
                playing.set(false);
                listener.on_ended();
            }
            MediaRecord::Resize(w, h) => listener.on_video_size(w, h),
            MediaRecord::PictureInPicture(active) => listener.on_picture_in_picture(active),
            MediaRecord::PausedByBrowser => {
                playing.set(false);
                listener.on_paused_by_engine();
            }
            // (the element fails to play the sound of a stream whose picture KompozR shows — a browser with no sound
            // output —: the picture goes on alone, on a clock of its own)
            MediaRecord::Error(_, message) if picture.as_ref().is_some_and(|p| p.sound()) => {
                kompoz_platform_sys::system::log(&format!(
                    "kompoz: media: the element plays no sound ({message}): the stream's picture goes on alone"
                ));
                if let Some(p) = &picture {
                    playing.set(p.lose_sound(ours.rate.get(), ours.looping.get()));
                }
            }
            MediaRecord::Error(kind, message) => {
                playing.set(false);
                listener.on_error(kind, message);
            }
            MediaRecord::Tracks(tracks) => listener.on_tracks(tracks),
            MediaRecord::Cues(cues) => listener.on_cues(cues),
            MediaRecord::Metadata(metadata) => listener.on_timed_metadata(metadata),
            MediaRecord::Done => {}
        }
    }

    /// The frame an element shows (`w` × `h` as displayed), for the renderer to copy on the GPU: RGB as the page
    /// gives it (WebGPU's `copyExternalImageToTexture` converts the element's frame).
    fn element_frame(
        w: i32,
        h: i32,
        handle: u32,
        log: Option<kompoz_media_engine::LogCurve>,
    ) -> std::sync::Arc<GpuVideoFrame> {
        // (an HDR element's — WebCodecs says its transfer —: copied by the browser into half floats for an HDR canvas,
        // its values past SDR white kept; the copy is RGB already, the transfer only tells the renderer it is HDR;
        // stage 17 V9: SDR log footage's code values, its transfer the log its container names — a colour transform
        // goes through video.slang's LUT stage after the browser's copy)
        let transfer = match (sys::media_color(handle), log) {
            (2, _) => kompoz_media_engine::ColorTransfer::Pq,
            (3, _) => kompoz_media_engine::ColorTransfer::Hlg,
            (_, Some(curve)) => kompoz_media_engine::ColorTransfer::Log(curve),
            _ => kompoz_media_engine::ColorTransfer::Sdr,
        };
        std::sync::Arc::new(GpuVideoFrame::new(
            w,
            h,
            kompoz_media_engine::VideoPixelFormat::Rgba8,
            kompoz_media_engine::VideoColor {
                range: kompoz_media_engine::ColorRange::Full,
                transfer,
                ..Default::default()
            },
            kompoz_media_engine::VideoBuffer::Web { source: handle },
            None,
        ))
    }

    /// At a turn of the loop: each element that may show another frame hands it to its surface (copied by the
    /// renderer as it draws); whether any plays (the loop then turns at each animation frame: a video's frames).
    pub(crate) fn tick() -> bool {
        type Each = (
            u32,
            Option<VideoOutput>,
            bool,
            Option<kompoz_media_engine::LogCurve>,
            Option<Rc<Soft>>,
            Option<Rc<StreamPicture>>,
        );
        let live: Vec<Each> = LIVE.with(|l| {
            l.borrow()
                .iter()
                .map(|(h, l)| (*h, l.output.clone(), l.playing.get(), l.log.get(), l.ours.soft(), l.ours.picture()))
                .collect()
        });
        let mut any = false;
        // (stage 18) The sessions of KompozR's own engine an app made (`SoftwareEngine`), decoding in the loop.
        kompoz_media_engine::software_video::pump(std::time::Duration::from_millis(8));
        for (handle, output, playing, log, soft, picture) in live {
            // (stage 18) A picture KompozR decodes: its work of the turn, its frames shown by it)
            if let Some(soft) = soft {
                any |= soft.tick();
                continue;
            }
            if let Some(picture) = picture {
                any |= picture.tick() | playing;
                continue;
            }
            any |= playing;
            if let Some(output) = output
                && let Some((w, h)) = sys::media_frame(handle)
            {
                output.publish_video(element_frame(w, h, handle, log));
            }
        }
        any
    }

    struct WebEngine {
        audio_only: bool,
        /// (stage 18) Whether KompozR's decoders show a picture the browser doesn't decode (or any they decode).
        mode: ExtensionRendererMode,
    }

    impl WebEngine {
        /// (stage 18) Decides from a file's bytes whether KompozR decodes its picture (the element's records held
        /// meanwhile).
        fn decide_bytes(&self, handle: u32, ours: &Ours, bytes: Vec<u8>) {
            *ours.held.borrow_mut() = Some(Vec::new());
            *ours.origin.borrow_mut() = Origin::Bytes(Arc::new(bytes));
            ours.launch(decide(handle, None, None, false));
        }
    }

    impl PlaybackEngine for WebEngine {
        fn open(
            &self,
            uri: &str,
            listener: SessionListener,
            headers: &BTreeMap<String, String>,
        ) -> Rc<dyn PlaybackSession> {
            let handle = sys::media_new(self.audio_only);
            if handle == 0 {
                listener.on_error(SessionErrorKind::Unknown, "the page can't make a media element");
                return Rc::new(FailedSession);
            }
            let output = (!self.audio_only).then(VideoOutput::new);
            let playing = Rc::new(Cell::new(false));
            let log = Rc::new(Cell::new(None));
            let ours = Rc::new(Ours::new(self.mode));
            LIVE.with(|l| {
                l.borrow_mut().insert(
                    handle,
                    Live {
                        listener: listener.clone(),
                        output: output.clone(),
                        playing: playing.clone(),
                        log: log.clone(),
                        ours: ours.clone(),
                    },
                )
            });
            let session = Rc::new(WebSession {
                handle: Cell::new(handle),
                output,
                playing,
                fast_seeks: Cell::new(false),
                stream: RefCell::new(None),
                ours: ours.clone(),
            });
            // (stage 18) Whether KompozR decodes the picture is decided from the file (its records held meanwhile).
            let decides = ours.mode != ExtensionRendererMode::OFF;
            // (stage 17 V6a) A stored download plays from Cache Storage: a stream by KompozR's player, a file by the
            // element.
            if let Some((key, is_stream)) = crate::web::downloads::stored(uri) {
                match kompoz_media_engine::streaming::streaming_format_for(uri).filter(|_| is_stream) {
                    Some(format) => {
                        let stream = Stream::start(
                            handle,
                            Manifest { url: &key, headers: "", cached: true, format },
                            self.audio_only,
                            listener,
                            ours.mode,
                            session.output.clone(),
                            ours.picture.clone(),
                        );
                        *session.stream.borrow_mut() = Some(stream);
                    }
                    None => {
                        sys::media_cached(handle, &key, mime_of(uri));
                        // (stage 18) Its colours and whether KompozR decodes its picture, read from Cache Storage (the
                        // decoding worker reads it there by ranges, offline as the element does).
                        if !self.audio_only {
                            let (listener, log) = (listener.clone(), log.clone());
                            let origin = Origin::Cached(key.clone());
                            // (kept whatever the mode: a codec the browser takes later plays it again, see decide)
                            *ours.origin.borrow_mut() = Origin::Cached(key.clone());
                            if decides {
                                *ours.held.borrow_mut() = Some(Vec::new());
                            }
                            ours.launch(async move {
                                let mut found = probe_ends(&origin).await;
                                if let Some((ends, _)) = found.as_mut() {
                                    container_colour(ends, &listener, &log);
                                }
                                if decides {
                                    let (ends, length) = found.map_or((None, None), |(e, l)| (Some(e), l));
                                    decide(handle, ends, length, false).await;
                                }
                            });
                        }
                    }
                }
                return session;
            }
            match super::source_of(uri, |p| backend::read_file(p).is_some()) {
                // (stage 17 V6a) HLS, DASH and Smooth Streaming by KompozR's own player over Media Source Extensions
                // (where the browser has them: else the element plays what it can, Safari's HLS). Whatever codecs its
                // buffers take: each lane asks for its own (a browser without H.264 — a Linux Firefox without its
                // codecs — still plays a VP9 stream, or one whose picture KompozR decodes).
                Source::Url(url)
                    if kompoz_media_engine::streaming::streaming_format_for(&url).is_some() && sys::mse_available() =>
                {
                    let format = kompoz_media_engine::streaming::streaming_format_for(&url).expect("just found");
                    let lines = header_lines(headers);
                    let stream = Stream::start(
                        handle,
                        Manifest { url: &url, headers: &lines, cached: false, format },
                        self.audio_only,
                        listener,
                        ours.mode,
                        session.output.clone(),
                        ours.picture.clone(),
                    );
                    *session.stream.borrow_mut() = Some(stream);
                }
                Source::Url(url) => {
                    // (stage 18) While it is decided whether KompozR decodes the picture (its decoding worker then
                    // reads the file by ranges), the element reads no more than its metadata; where the mode prefers
                    // KompozR's decoders, nothing (its source given once it is decided: the sound's, or all of it)
                    if decides && !self.audio_only {
                        sys::media_preload(handle, false);
                    }
                    if decides && !self.audio_only && ours.mode == ExtensionRendererMode::PREFER {
                        *ours.deferred.borrow_mut() = Some((url.clone(), header_lines(headers)));
                    } else {
                        sys::media_source(handle, &url, &header_lines(headers));
                    }
                    // (kept whatever the mode: a codec the browser takes later plays it again, see decide)
                    *ours.origin.borrow_mut() = Origin::Url(url.clone(), header_lines(headers));
                    if !self.audio_only || decides {
                        let audio_only = self.audio_only;
                        // (stage 17 V9) What its container says of its colours, read from its fetched head and tail;
                        // (stage 18) and whether KompozR decodes its picture.
                        let (headers, listener, log) = (header_lines(headers), listener.clone(), log.clone());
                        if decides {
                            *ours.held.borrow_mut() = Some(Vec::new());
                        }
                        ours.launch(async move {
                            let got = job(|id| {
                                sys::media_probe(id, &url, &headers);
                                true
                            })
                            .await;
                            let got = got.as_deref().and_then(super::parse_probe);
                            let length = got.as_ref().and_then(|g| g.told.then_some(g.len));
                            let mut ends = got.map(|got| kompoz_video::container::HeadAndTail {
                                head: got.head,
                                tail: got.tail,
                                len: got.len,
                            });
                            if let Some(source) = ends.as_mut()
                                && !audio_only
                            {
                                container_colour(source, &listener, &log);
                            }
                            if decides {
                                decide(handle, ends, length, false).await;
                            }
                        });
                    }
                }
                Source::Picked(uri) => match backend::picked_bytes(&uri) {
                    Some(bytes) => {
                        if !self.audio_only {
                            container_colour(&mut kompoz_video::container::Bytes(&bytes), &listener, &log);
                        }
                        sys::media_bytes(handle, &bytes, mime_of(&uri));
                        if decides {
                            self.decide_bytes(handle, &ours, bytes.to_vec());
                        } else {
                            *ours.origin.borrow_mut() = Origin::Bytes(Arc::new(bytes.to_vec()));
                        }
                    }
                    None => listener.on_error(SessionErrorKind::Source, format!("{uri}: no such picked file")),
                },
                Source::Kept(path) => match backend::read_file(&path) {
                    Some(bytes) => {
                        if !self.audio_only {
                            container_colour(&mut kompoz_video::container::Bytes(&bytes), &listener, &log);
                        }
                        sys::media_bytes(handle, &bytes, mime_of(&path));
                        if decides {
                            self.decide_bytes(handle, &ours, bytes);
                        } else {
                            *ours.origin.borrow_mut() = Origin::Bytes(Arc::new(bytes));
                        }
                    }
                    None => listener.on_error(SessionErrorKind::Source, format!("{path}: no such file")),
                },
                Source::Unreadable(why) => listener.on_error(SessionErrorKind::Source, why),
            }
            session
        }

        /// A file the platform keeps by that path (an asset embedded with `embed_assets`, a file dropped): its path,
        /// which [`open`](Self::open) plays from its bytes.
        fn asset_uri(&self, file_name: &str) -> Option<String> {
            backend::read_file(file_name).is_some().then(|| file_name.to_string())
        }

        /// A thumbnail: decoded by an element of its own, drawn into a canvas; (stage 18) by KompozR's decoders
        /// where the browser doesn't decode the video (the element failed, or the file's bytes say so) or the mode
        /// prefers them. (Stage 20) [`SeekMode::CLOSEST_SYNC`]: the element sought with `fastSeek` (a key frame near
        /// the time, where the browser has it), KompozR's decoders to the key frame nearest.
        fn frame_loader(&self) -> Option<FrameLoader> {
            let mode = self.mode;
            Some(Rc::new(
                move |uri: &str, position_ms, seek: SeekMode, max_size, headers: &BTreeMap<String, String>| {
                    let (uri, headers) = (uri.to_string(), header_lines(headers));
                    let (ms, max) = (position_ms.max(0) as f64, max_size.max(1) as u32);
                    let sync = seek == SeekMode::CLOSEST_SYNC;
                    Box::pin(async move {
                        let source = super::source_of(&uri, |p| backend::read_file(p).is_some());
                        let known = match &source {
                            Source::Picked(picked) => backend::picked_bytes(picked).map(|b| Arc::new(b.to_vec())),
                            Source::Kept(path) => backend::read_file(path).map(Arc::new),
                            _ => None,
                        };
                        let us = position_ms.max(0) * 1000;
                        // (stage 18) KompozR's decoders: in the decoding worker (a URL read there by ranges), else on the
                        // page's thread from the whole file
                        let ours = |origin: RemoteOrigin| async move {
                            let by_worker = job(|id| {
                                sys::remote_thumbnail(id, origin.source(), us, max, sync);
                                true
                            })
                            .await
                            .and_then(rgba_frame);
                            if by_worker.is_some() {
                                return by_worker;
                            }
                            let bytes = match &origin {
                                RemoteOrigin::Bytes(b) => b.clone(),
                                RemoteOrigin::Url { url, headers, .. } => {
                                    whole(&Origin::Url(url.clone(), headers.clone())).await?
                                }
                                RemoteOrigin::Cached(key) => whole(&Origin::Cached(key.clone())).await?,
                            };
                            software::decode_thumbnail(bytes, us, seek, max as i32)
                        };
                        if let Some(b) = &known
                            && thumbnail_by_ours(mode, b)
                            && let Some(frame) = ours(RemoteOrigin::Bytes(b.clone())).await
                        {
                            return Some(frame);
                        }
                        let by_element = async {
                            let bytes = |b: &[u8], name: &str| {
                                let (b, mime) = (b.to_vec(), mime_of(name));
                                move |id| {
                                    sys::media_thumbnail_bytes(id, &b, mime, ms, max, sync);
                                    true
                                }
                            };
                            let found = match &source {
                                Source::Url(url) => {
                                    job(|id| {
                                        sys::media_thumbnail(id, url, ms, max, &headers, sync);
                                        true
                                    })
                                    .await
                                }
                                Source::Picked(name) | Source::Kept(name) => match &known {
                                    Some(b) => job(bytes(b, name)).await,
                                    None => None,
                                },
                                Source::Unreadable(_) => None,
                            }?;
                            rgba_frame(found)
                        };
                        if let Some(frame) = by_element.await {
                            return Some(frame);
                        }
                        if mode == ExtensionRendererMode::OFF {
                            return None;
                        }
                        // (the element couldn't: KompozR's decoders)
                        let origin = match (&source, known) {
                            (_, Some(b)) => RemoteOrigin::Bytes(b),
                            (Source::Url(url), None) => {
                                RemoteOrigin::Url { url: url.clone(), headers: headers.clone(), length: 0 }
                            }
                            _ => return None,
                        };
                        ours(origin).await
                    }) as Pin<Box<dyn Future<Output = Option<VideoFrame>>>>
                },
            ))
        }

        fn media_probe_loader(&self) -> Option<MediaProbeLoader> {
            Some(Rc::new(|uri: &str, headers: &BTreeMap<String, String>| {
                Box::pin(probe(uri.to_string(), header_lines(headers))) as Pin<Box<dyn Future<Output = ProbeOutcome>>>
            }))
        }

        fn fetcher(&self) -> Option<Fetcher> {
            Some(Rc::new(fetch))
        }
    }

    /// A thumbnail's bytes as media.js gives them: its width and height (4 bytes each), then RGBA.
    fn rgba_frame(found: Vec<u8>) -> Option<VideoFrame> {
        let head = |at: usize| Some(u32::from_le_bytes(found.get(at..at + 4)?.try_into().ok()?));
        let (w, h) = (head(0)?, head(4)?);
        let rgba = found.get(8..)?.to_vec();
        (w > 0 && h > 0 && rgba.len() >= (w * h * 4) as usize).then_some(VideoFrame::new(w as i32, h as i32, rgba))
    }

    /// `probe_media`: the files the app holds read from their bytes, a URL from the parts the page fetches. What the
    /// page can't fetch or tell (another origin's without CORS) a media element may open.
    async fn probe(uri: String, headers: String) -> ProbeOutcome {
        let of_bytes = |b: &[u8]| probe_source(&mut Bytes(b), Budget::LOCAL);
        if let Some((key, is_stream)) = crate::web::downloads::stored(&uri) {
            return if is_stream { ProbeOutcome::Unknown } else { probe_parts(&key, "", true, None).await };
        }
        match super::source_of(&uri, |p| backend::read_file(p).is_some()) {
            Source::Url(url) if kompoz_media_engine::streaming::streaming_format_for(&url).is_some() => {
                ProbeOutcome::Unknown
            }
            Source::Url(url) => {
                let got = job(|id| {
                    sys::media_probe(id, &url, &headers);
                    true
                })
                .await;
                match got.as_deref().and_then(super::parse_probe) {
                    Some(ends) => probe_parts(&url, &headers, false, Some(ends)).await,
                    None => ProbeOutcome::Unknown,
                }
            }
            Source::Picked(picked) => backend::picked_bytes(&picked).map_or(ProbeOutcome::Unreadable, |b| of_bytes(&b)),
            Source::Kept(path) => backend::read_file(&path).map_or(ProbeOutcome::Unreadable, |b| of_bytes(&b)),
            Source::Unreadable(_) => ProbeOutcome::Unreadable,
        }
    }

    /// Looks into a URL (or a stored download's key: `cached`) from its `ends`, fetching the parts found missing.
    async fn probe_parts(url: &str, headers: &str, cached: bool, ends: Option<FetchedEnds>) -> ProbeOutcome {
        /// The parts fetched, and the most of them.
        const PART: u64 = 256 * 1024;
        const PARTS: u32 = 24;
        // (a length not told: found where a part comes back empty)
        let (mut file, ranged) = match ends {
            Some(e) => {
                let len = if e.told || !e.ranged { e.len } else { u64::MAX / 2 };
                let tail_at = len.saturating_sub(e.tail.len() as u64);
                (Fetched::new(len, vec![(0, e.head), (tail_at, e.tail)]), e.ranged)
            }
            None => (Fetched::new(u64::MAX / 2, Vec::new()), true),
        };
        let mut parts = 0;
        loop {
            let outcome = probe_source(&mut file, Budget::REMOTE);
            let missing = file.missing().filter(|_| ranged && parts < PARTS && outcome != ProbeOutcome::Unknown);
            let Some(at) = missing else {
                // (a length the page was told wrongly, or parts it couldn't have: the element may know)
                return if outcome == ProbeOutcome::Unreadable { ProbeOutcome::Unknown } else { outcome };
            };
            parts += 1;
            let (from, to) = (at as f64, at.saturating_add(PART - 1) as f64);
            let got = job(|id| {
                sys::stream_fetch(id, url, headers, from, to, cached);
                true
            })
            .await;
            match got.as_deref().and_then(crate::web::stream::parse_fetch) {
                Some((206, _, _, body)) if !body.is_empty() => file.add(at, body.to_vec()),
                _ => file.end_at(at),
            }
        }
    }

    /// One `<video>` of the page's.
    struct WebSession {
        /// The element's handle; 0 once released.
        handle: Cell<u32>,
        output: Option<VideoOutput>,
        playing: Rc<Cell<bool>>,
        fast_seeks: Cell<bool>,
        /// (stage 17 V6a) KompozR's player of an adaptive stream feeding the element, if it plays one.
        stream: RefCell<Option<Stream>>,
        /// (stage 17 V9, stage 18) Reading what the file is (its colours, its video), and KompozR's decoding of its
        /// picture where it decodes it.
        ours: Rc<Ours>,
    }

    /// (stage 17 V9) What a file's container says of its colours, for the element playing it: a camera's log (its
    /// frames' transfer), Dolby Vision as every engine decides it — the browser's Dolby Vision decoder (`canPlayType`
    /// of the stream's `dvh1`/`dvav`/`dav1` codec), else its base layer where the browser plays that codec (the
    /// browser converts its colours itself), profile 5 refused —. HDR10+ isn't read: the browser gives no frame's
    /// metadata (nor applies it), and copies the element's frames as RGB.
    fn container_colour(
        source: &mut dyn kompoz_video::container::ByteSource,
        listener: &SessionListener,
        log: &Cell<Option<kompoz_media_engine::LogCurve>>,
    ) {
        let found = kompoz_video::container::probe(source);
        log.set(found.log);
        let Some(dv) = found.dolby_vision else { return };
        let codec = match dv.base_mime() {
            Some("video/avc") => "dvav",
            Some("video/av01") => "dav1",
            _ => "dvh1",
        };
        let dv_codec = format!("video/mp4; codecs=\"{codec}.{:02}.{:02}\"", dv.profile, dv.level.max(1));
        let base = |mime: &str| {
            sys::media_can_play(match mime {
                "video/avc" => "video/mp4; codecs=\"avc1.640028\"",
                "video/av01" => "video/mp4; codecs=\"av01.0.08M.10\"",
                _ => "video/mp4; codecs=\"hvc1.2.4.L120.B0\"",
            })
        };
        if let Err(why) = dv.decide(sys::media_can_play(&dv_codec), base) {
            listener.on_error(SessionErrorKind::Codec, why);
        }
    }

    impl WebSession {
        /// The element's handle, unless released.
        fn element(&self) -> Option<u32> {
            Some(self.handle.get()).filter(|h| *h != 0)
        }

        /// (stage 18) KompozR's decoding of the picture, if it decodes it.
        fn soft(&self) -> Option<Rc<Soft>> {
            self.element()?;
            self.ours.soft()
        }

        /// The element, where it plays the sound (not while KompozR shows a picture of a media whose sound it
        /// doesn't play).
        fn sound(&self) -> Option<u32> {
            let h = self.element()?;
            match (self.ours.soft(), self.picture()) {
                (Some(soft), _) if !soft.sound() => None,
                (_, Some(p)) if !p.sound() => None,
                _ => Some(h),
            }
        }

        /// (stage 18) An adaptive stream's picture KompozR decodes, if it does.
        fn picture(&self) -> Option<Rc<StreamPicture>> {
            self.element()?;
            self.ours.picture()
        }

        /// (stage 18) That picture where it has no sound of the element's: its clock the session's.
        fn silent_picture(&self) -> Option<Rc<StreamPicture>> {
            self.picture().filter(|p| !p.sound())
        }
    }

    impl PlaybackSession for WebSession {
        /// (stage 19) The browser's picture-in-picture of the element, where it has one and the element shows the
        /// picture (not one KompozR decodes: the element has only its sound then).
        fn picture_in_picture_supported(&self) -> bool {
            let Some(h) = self.element() else { return false };
            self.soft().is_none() && self.picture().is_none() && sys::media_pip_supported(h)
        }

        fn set_picture_in_picture(&self, active: bool) {
            if let Some(h) = self.element() {
                sys::media_pip(h, active);
            }
        }

        /// (stage 17 V7) A native layer under the canvas: the element itself shown there (the browser composites
        /// its picture; nothing copied into the canvas), none: its frames copied again.
        fn set_native_surface(&self, surface: Option<kompoz_media_engine::NativeVideoSurface>) -> bool {
            let Some(h) = self.element() else { return false };
            // (stage 18: a picture KompozR decodes is drawn into the canvas)
            if self.soft().is_some() || self.picture().is_some() {
                return false;
            }
            match surface {
                Some(kompoz_media_engine::NativeVideoSurface::Web { element }) => sys::media_layer(h, element),
                None => {
                    sys::media_layer(h, 0);
                    sys::request_frame();
                    true
                }
                Some(_) => false,
            }
        }

        fn play(&self) {
            if let Some(soft) = self.soft() {
                self.playing.set(true);
                return soft.play();
            }
            if let Some(p) = self.silent_picture() {
                self.playing.set(true);
                return p.play();
            }
            // (the element plays the sound of a picture KompozR shows: asked of the picture too, should it fail)
            if let Some(p) = self.picture() {
                p.asked_to_play(true);
            }
            if let Some(h) = self.element() {
                self.playing.set(true);
                sys::media_play(h);
                // (frames from the next animation frame on)
                sys::request_frame();
            }
        }
        fn pause(&self) {
            if let Some(soft) = self.soft() {
                self.playing.set(false);
                return soft.pause();
            }
            if let Some(p) = self.silent_picture() {
                self.playing.set(false);
                return p.pause();
            }
            if let Some(p) = self.picture() {
                p.asked_to_play(false);
            }
            if let Some(h) = self.element() {
                self.playing.set(false);
                sys::media_pause(h);
            }
        }
        fn seek_to(&self, position_ms: i64) {
            if let Some(soft) = self.soft() {
                return soft.seek_to(position_ms);
            }
            // (stage 18) A stream's picture KompozR decodes seeks with the element (to the key frame before, where
            // the app asks for it), alone where it has no sound.
            if self.picture().is_some()
                && let Some(stream) = self.stream.borrow().as_ref()
            {
                stream.seeked(position_ms, !self.ours.to_key.get());
                if self.silent_picture().is_some() {
                    return;
                }
            }
            if let Some(h) = self.element() {
                sys::media_seek(h, position_ms as f64, self.fast_seeks.get());
            }
        }
        fn set_seek_mode(&self, mode: SeekMode) {
            // (stage 18: KompozR's decoding seeks to key frames)
            self.ours.to_key.set(mode == SeekMode::CLOSEST_SYNC);
            if let Some(soft) = self.soft() {
                soft.set_seek_to_key(mode == SeekMode::CLOSEST_SYNC);
            }
            self.fast_seeks.set(mode == SeekMode::CLOSEST_SYNC && self.element().is_some_and(sys::media_fast_seek));
        }
        fn seeks_to_key_frames(&self) -> bool {
            self.soft().is_some() || self.silent_picture().is_some() || self.element().is_some_and(sys::media_fast_seek)
        }
        fn set_preferred_audio_device(&self, device: Option<&kompoz_media_engine::AudioDeviceInfo>) -> bool {
            let sink = device.map(kompoz_media_engine::AudioDeviceInfo::output_address).filter(|s| s != "default");
            if let Some(h) = self.element() {
                sys::media_sink(h, sink.as_deref().unwrap_or(""));
            }
            // (the sound KompozR plays where the element plays none: its context opened again on it)
            if let Some(soft) = self.soft() {
                soft.set_audio_device(sink);
            }
            true
        }
        fn set_volume(&self, volume: f32) {
            self.ours.volume.set(volume);
            if let Some(h) = self.sound() {
                sys::media_set(h, 0, volume as f64);
            }
            // (stage 18: the sound KompozR plays where the element plays none)
            if let Some(soft) = self.soft() {
                soft.set_volume(volume);
            }
        }
        fn set_rate(&self, rate: f32) {
            self.ours.rate.set(rate);
            if let Some(soft) = self.soft() {
                return soft.set_rate(rate);
            }
            if let Some(p) = self.silent_picture() {
                return p.set_rate(rate);
            }
            if let Some(h) = self.element() {
                sys::media_set(h, 1, rate as f64);
            }
        }
        fn set_preserves_pitch(&self, preserves: bool) {
            if let Some(h) = self.element() {
                sys::media_set(h, 3, preserves as u32 as f64);
            }
        }
        /// Played fast (4×) rather than jumped over: the element can't look ahead (see media.js's `mediaSilence`).
        fn set_skip_silence(&self, skip: bool) {
            if let Some(h) = self.element() {
                sys::media_set(h, 4, skip as u32 as f64);
            }
        }
        fn skips_silence(&self) -> bool {
            true
        }
        fn set_audio_effects(&self, loudness_gain_db: f32, bands: &[EqualizerBand]) {
            if let Some(h) = self.element() {
                sys::media_effects(h, loudness_gain_db as f64, &bands_text(bands));
            }
        }
        fn output_level_db(&self) -> Option<f32> {
            sys::media_level(self.element()?)
        }
        /// (stage 20) The sound KompozR plays feeds it; the element's is read from its WebAudio graph
        /// (`heard_audio`).
        fn set_audio_tap(&self, tap: Arc<AudioTap>) -> bool {
            if let Some(soft) = self.ours.soft.borrow().as_ref() {
                soft.set_audio_tap(tap.clone());
            }
            *self.ours.tap.borrow_mut() = Some(tap);
            true
        }
        /// (stage 20) The sound the element plays as its WebAudio graph's analyser has it now (the graph made for it
        /// the first time: a media of another origin without CORS gets none, as for the effects); the sound KompozR
        /// plays, from the tap.
        fn heard_audio(&self, out: &mut [f32]) -> Option<u32> {
            sys::media_heard(self.sound()?, out)
        }
        fn loops_natively(&self) -> bool {
            true
        }
        fn set_looping(&self, looping: bool) {
            self.ours.looping.set(looping);
            if let Some(soft) = self.soft() {
                return soft.set_looping(looping);
            }
            if let Some(p) = self.silent_picture() {
                p.set_looping(looping);
            }
            if let Some(h) = self.element() {
                sys::media_set(h, 2, looping as u32 as f64);
            }
        }
        fn select_track(&self, id: &str) {
            if let Some(stream) = self.stream.borrow().as_ref() {
                return stream.select(id);
            }
            // (stage 18: the tracks are the demuxer's then, the video one shown; the sound the element's choice)
            if self.soft().is_some() {
                return;
            }
            if let Some(h) = self.element() {
                sys::media_select(h, id);
            }
        }
        fn clear_track_selection(&self, r#type: TrackType) {
            if let Some(stream) = self.stream.borrow().as_ref() {
                return stream.clear(r#type);
            }
            if self.soft().is_some() {
                return;
            }
            if let Some(h) = self.element() {
                sys::media_clear(h, kind_number(r#type));
            }
        }
        fn position_ms(&self) -> i64 {
            if let Some(soft) = self.soft() {
                return soft.position_ms();
            }
            if let Some(p) = self.silent_picture() {
                return p.position_us() / 1000;
            }
            self.element().map_or(0, |h| sys::media_time(h).max(0.0) as i64)
        }
        fn seekable_ms(&self) -> Option<RangeInclusive<i64>> {
            if self.soft().is_some() {
                return None;
            }
            parse_range(&sys::media_info(self.element()?, 1))
        }
        fn displayed_frame_ms(&self) -> Option<i64> {
            if let Some(soft) = self.soft() {
                return soft.displayed_frame_ms();
            }
            if let Some(p) = self.picture() {
                return p.displayed_frame_ms();
            }
            let ms = sys::media_displayed(self.element()?);
            (ms >= 0.0).then(|| ms.ceil() as i64)
        }
        fn stats(&self) -> PlaybackStats {
            if let Some(soft) = self.soft() {
                return soft.stats();
            }
            if let Some(p) = self.picture() {
                return p.stats();
            }
            self.element().map(|h| parse_stats(&sys::media_info(h, 0))).unwrap_or_default()
        }
        fn video_output(&self) -> Option<VideoOutput> {
            self.output.clone()
        }
        fn release(&self) {
            let Some(h) = self.element() else { return };
            if let Some(scope) = self.ours.scope.borrow_mut().take() {
                scope.cancel();
            }
            if let Some(soft) = self.ours.soft.borrow_mut().take() {
                soft.release();
            }
            self.ours.held.borrow_mut().take();
            if let Some(stream) = self.stream.borrow_mut().take() {
                stream.release();
            }
            self.ours.picture.borrow_mut().take();
            self.handle.set(0);
            self.playing.set(false);
            LIVE.with(|l| l.borrow_mut().remove(&h));
            // (the picture first: nothing copies from the element once its handle is let go of)
            if let Some(output) = &self.output {
                output.clear();
            }
            sys::media_drop(h);
        }
    }

    impl Drop for WebSession {
        fn drop(&mut self) {
            self.release();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_say_what_the_element_did() {
        let f = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let Some(MediaRecord::Ready(info)) = parse_record("ready", &f(&["4011", "480", "270", "1", ""])) else {
            panic!("ready")
        };
        assert_eq!(
            (info.duration_ms, info.width, info.height, info.has_video, info.has_audio),
            (4011, 480, 270, true, true)
        );
        // (a live stream's: no duration; an audio file's: no picture; no sound told)
        let Some(MediaRecord::Ready(live)) = parse_record("ready", &f(&["0", "0", "0", "0", "audio/mpeg"])) else {
            panic!("ready")
        };
        assert!(!live.has_video && !live.has_audio && live.duration_ms == 0);
        assert_eq!(live.mime_type.as_deref(), Some("audio/mpeg"));
        assert_eq!(parse_record("buffering", &f(&["1"])), Some(MediaRecord::Buffering(true)));
        assert_eq!(parse_record("seeked", &f(&["1500"])), Some(MediaRecord::Seeked(1500)));
        assert_eq!(parse_record("resize", &f(&["640", "360"])), Some(MediaRecord::Resize(640, 360)));
        assert_eq!(parse_record("paused", &[]), Some(MediaRecord::PausedByBrowser));
        assert_eq!(parse_record("seeked", &[]), None);
        assert_eq!(parse_record("what", &[]), None);
        let Some(MediaRecord::Metadata(m)) =
            parse_record("metadata", &f(&["org.id3", "TXXX", "7", "merhaba", "2000", "-1"]))
        else {
            panic!("metadata")
        };
        assert_eq!(
            (m.scheme_id_uri.as_str(), m.value.as_str(), m.id.as_str()),
            (kompoz_media_engine::ID3_SCHEME, "TXXX", "7")
        );
        assert_eq!((m.data.as_str(), m.presentation_time_ms, m.duration_ms), ("merhaba", 2000, 0));
    }

    #[test]
    fn an_mp4s_codecs_from_its_index_at_its_start_or_its_end() {
        use kompoz_video::container::{Bytes, HeadAndTail};
        let file = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/media/clip.mp4")).expect("clip.mp4");
        let codecs = mp4_codecs(&mut Bytes(&file));
        assert!(codecs.iter().any(|c| c.starts_with("avc1.")), "{codecs:?}");
        assert!(codecs.iter().any(|c| c.starts_with("mp4a.40.")), "{codecs:?}");
        assert!(crate::web::stream::may_come_later(&codecs.join(",")));
        // (its top boxes, moved: the index after the media, read from the file's last part)
        let mut top = Vec::new();
        let mut at = 0;
        while at + 8 <= file.len() {
            let size = u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
            top.push(&file[at..at + size]);
            at += size;
        }
        let moov = top.iter().position(|b| &b[4..8] == b"moov").expect("a moov");
        let moved: Vec<u8> = top
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != moov)
            .flat_map(|(_, b)| b.iter())
            .chain(top[moov])
            .copied()
            .collect();
        let tail = top[moov].len() + 16;
        let mut ends = HeadAndTail {
            head: moved[..64].to_vec(),
            tail: moved[moved.len() - tail..].to_vec(),
            len: moved.len() as u64,
        };
        assert_eq!(mp4_codecs(&mut ends), codecs);
        // (an index neither part holds whole, another container: none)
        let mut short = HeadAndTail {
            head: moved[..64].to_vec(),
            tail: moved[moved.len() - 100..].to_vec(),
            len: moved.len() as u64,
        };
        assert!(mp4_codecs(&mut short).is_empty());
        assert!(mp4_codecs(&mut Bytes(b"\x1a\x45\xdf\xa3 a Matroska file")).is_empty());
    }

    #[test]
    fn errors_fall_in_their_kinds() {
        assert_eq!(error_of(2, true, "").0, SessionErrorKind::Network);
        assert_eq!(error_of(3, true, "VP9").0, SessionErrorKind::Codec);
        assert_eq!(error_of(3, true, "VP9").1, "MediaError 3 (decode): VP9");
        // (code 4: a server that answered is the source's fault; one that didn't, the network's)
        assert_eq!(error_of(4, true, "").0, SessionErrorKind::Source);
        assert_eq!(error_of(4, false, "").0, SessionErrorKind::Network);
        // (a decoder that couldn't be made — Firefox's message — is the codec's)
        assert_eq!(
            error_of(4, true, "Failed to init decoder"),
            (SessionErrorKind::Codec, "MediaError 4 (no decoder for it): Failed to init decoder".to_string())
        );
        assert_eq!(error_of(4, true, "DEMUXER_ERROR_NO_SUPPORTED_STREAMS").0, SessionErrorKind::Source);
        // (as media.js tells a source of the page's own — a Media Source's, a blob's —: answered)
        let (kind, message) = match parse_record("error", &["4".into(), "1".into(), "Failed to init decoder".into()]) {
            Some(MediaRecord::Error(kind, message)) => (kind, message),
            other => panic!("{other:?}"),
        };
        assert_eq!(kind, SessionErrorKind::Codec);
        assert!(!message.contains("cannot be reached"), "{message}");
        assert_eq!(error_of(403 + 100, true, ""), (SessionErrorKind::Source, "HTTP 403".to_string()));
        assert_eq!(error_of(0, false, "").0, SessionErrorKind::Network);
        assert_eq!(error_of(1, true, "").0, SessionErrorKind::Unknown);
    }

    #[test]
    fn tracks_and_cues_as_web_js_writes_them() {
        let tracks =
            parse_tracks("t:0\tEnglish\ten\t0\t0\t0\t1\na:1\t\ttr\t0\t0\t128000\t0\nv:0\tHD\t\t1280\t720\t0\t1\nbad");
        assert_eq!(tracks.len(), 3);
        assert_eq!(
            (tracks[0].r#type, tracks[0].label.as_deref(), tracks[0].selected),
            (TrackType::TEXT, Some("English"), true)
        );
        assert_eq!(
            (tracks[1].r#type, tracks[1].label.as_deref(), tracks[1].language.as_deref()),
            (TrackType::AUDIO, None, Some("tr"))
        );
        assert_eq!(tracks[1].bitrate, 128000);
        assert_eq!((tracks[2].width, tracks[2].height), (1280, 720));
        assert_eq!(parse_cues(""), Vec::<String>::new());
        assert_eq!(
            parse_cues("<v Ali>Merhaba</v> &amp; <b>dünya</b>\u{1}<00:00:01.000>iki &lt;3"),
            ["Merhaba & dünya", "iki <3"]
        );
    }

    #[test]
    fn ranges_and_stats_as_web_js_writes_them() {
        assert_eq!(parse_range("1000 61000"), Some(1000..=61000));
        assert_eq!(parse_range(""), None);
        assert_eq!(parse_range("5000 5000"), None);
        let s = parse_stats("120 3 1500.4");
        assert_eq!((s.rendered_frames, s.dropped_frames, s.buffered_ahead_ms), (117, 3, 1500));
        assert_eq!(parse_stats(""), kompoz_media_engine::PlaybackStats::default());
    }

    #[test]
    fn sources_are_urls_or_the_apps_own_files() {
        let kept = |p: &str| p == "video/a.webm" || p == "/drop/1/b.mp4";
        assert_eq!(source_of("https://x.org/a.mp4", kept), Source::Url("https://x.org/a.mp4".into()));
        assert_eq!(source_of("blob:http://127.0.0.1/1", kept), Source::Url("blob:http://127.0.0.1/1".into()));
        assert_eq!(source_of("video/a.webm", kept), Source::Kept("video/a.webm".into()));
        assert_eq!(source_of("video/b.webm", kept), Source::Url("video/b.webm".into()), "relative to the page");
        assert_eq!(source_of("file:///drop/1/b.mp4", kept), Source::Kept("/drop/1/b.mp4".into()));
        assert!(matches!(source_of("file:///home/a.mp4", kept), Source::Unreadable(_)));
        let picked = format!("{}3/klip.mkv", kompoz_platform::backend::web::PICKED);
        assert_eq!(source_of(&picked, kept), Source::Picked(picked.clone()));
        assert_eq!(mime_of("klip.MKV"), "video/x-matroska");
        assert_eq!(mime_of("https://x.org/a.mp4?t=1"), "video/mp4");
        assert_eq!(mime_of("a"), "");
    }

    #[test]
    fn headers_go_a_line_each() {
        let mut h = std::collections::BTreeMap::new();
        h.insert("Authorization".to_string(), "Bearer x".to_string());
        h.insert("X-Bad".to_string(), "a\tb\nc".to_string());
        assert_eq!(header_lines(&h), "Authorization\tBearer x\nX-Bad\ta b c");
        assert_eq!(kind_number(TrackType::TEXT), 2);
    }

    #[test]
    fn bands_go_as_hertz_and_decibels() {
        let bands =
            [EqualizerBand { frequency_hz: 60.0, gain_db: -3.5 }, EqualizerBand { frequency_hz: 1000.0, gain_db: 6.0 }];
        assert_eq!(bands_text(&bands), "60,-3.5;1000,6");
        assert_eq!(bands_text(&[]), "");
    }
}
