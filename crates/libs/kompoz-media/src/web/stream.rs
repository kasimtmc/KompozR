//! (stage 17 V6a) KompozR's own player of adaptive streams on the web — HLS, MPEG-DASH and Smooth Streaming, read by
//! kompoz-media-engine's formats (kompoz-media-hls, -dash, -smoothstreaming) — feeding the session's `<video>`
//! through Media Source Extensions: what hls.js and dash.js do for Nucleus's web modules (the user chose KompozR's own
//! parsers over those libraries: nothing of them downloaded or bundled). No browser plays DASH or Smooth Streaming,
//! and only Safari plays HLS; this plays all three the same way wherever there are Media Source Extensions (the
//! element plays an `.m3u8` itself where there are none).
//!
//! - **Buffers**: one `SourceBuffer` for the picture (a variant: its own sound too when muxed) and one for a separate
//!   audio rendition, each fed its segments in order up to 30 s ahead of the position (from where the position is
//!   when it left what is buffered: a seek), an initialization segment before the first of a track (Smooth
//!   Streaming's made from its manifest; a transport stream remuxed into fragmented MP4 with one ahead of it; AES-128
//!   segments decrypted with their key). A full buffer (the browser's quota) drops what is 10 s behind.
//! - **Adaptation**: the throughput each segment came at (a moving average) picks the best variant fitting 80 % of
//!   it; a variant chosen ([`Stream::select`]) is the only one fetched (what is buffered of another past the position
//!   dropped), the adaptive choice back when the selection is cleared.
//! - **Tracks**: the manifest's variants (`v:`), audio renditions (`a:`) and text tracks (`t:`), the playing ones
//!   marked; a text track chosen shows its WebVTT cues (HLS's segments, DASH's file) at their times.
//! - **Live**: the manifest (HLS: the playing tracks' playlists) read again as often as it says, the element's
//!   seekable window set to what it lists, playback started its delay behind the edge.
//! - **Timed metadata**: a DASH manifest's events, and the `emsg` boxes of the segments (DASH's in-band events,
//!   HLS's timed ID3 — a transport stream's carried on by the remuxer as such), delivered as playback crosses them.
//! - **Headers** on every request (manifests, segments, keys), as Nucleus's players send them; a stored download
//!   (kompoz-media-engine's `MediaDownloads`, the web's Cache Storage) read from the cache instead of the network.
//! - **Errors**: an HTTP status from a server (4xx is final: no retries) is the source's, no answer the network's (a
//!   segment tried three times first), a codec the browser takes no buffer for the codec's.

use kompoz_media_engine::streaming::{Container, StreamTrack};
use kompoz_media_engine::{ID3_SCHEME, TimedMetadata, TrackType};

/// How far ahead of the position segments are fetched, in µs.
pub(crate) const AHEAD_US: i64 = 30_000_000;
/// What a fetch job brought: its status, the milliseconds it took, the URL answered and the body (media.js's
/// `streamFetch`).
pub(crate) fn parse_fetch(bytes: &[u8]) -> Option<(u16, u32, String, &[u8])> {
    let status = u16::from_le_bytes(bytes.get(0..2)?.try_into().ok()?);
    let ms = u32::from_le_bytes(bytes.get(2..6)?.try_into().ok()?);
    let length = u16::from_le_bytes(bytes.get(6..8)?.try_into().ok()?) as usize;
    let url = String::from_utf8_lossy(bytes.get(8..8 + length)?).into_owned();
    Some((status, ms, url, bytes.get(8 + length..)?))
}

/// A WebVTT cue: its times (ms) and text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cue {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

fn vtt_time(t: &str) -> Option<i64> {
    let t = t.trim();
    let (clock, frac) = t.split_once('.').unwrap_or((t, "0"));
    let parts: Vec<i64> = clock.split(':').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let seconds = match parts.as_slice() {
        [h, m, s] => h * 3600 + m * 60 + s,
        [m, s] => m * 60 + s,
        _ => return None,
    };
    let ms: i64 = format!("{frac:0<3}")[..3].parse().ok()?;
    Some(seconds * 1000 + ms)
}

/// The cues of a WebVTT file (or segment), their times moved by its `X-TIMESTAMP-MAP` (HLS: its `MPEGTS` clock
/// against its `LOCAL` time, `ts_offset_ms` the stream's own timestamps' origin) and by `offset_ms`.
pub(crate) fn parse_vtt(text: &str, offset_ms: i64) -> Vec<Cue> {
    let text = text.replace("\r\n", "\n");
    let mut shift = offset_ms;
    if let Some(line) = text.lines().find(|l| l.starts_with("X-TIMESTAMP-MAP=")) {
        let mut mpegts = 0i64;
        let mut local = 0i64;
        for part in line["X-TIMESTAMP-MAP=".len()..].split(',') {
            if let Some(v) = part.strip_prefix("MPEGTS:") {
                mpegts = v.trim().parse().unwrap_or(0);
            } else if let Some(v) = part.strip_prefix("LOCAL:") {
                local = vtt_time(v).unwrap_or(0);
            }
        }
        // (the segment's transport stream clock: an fMP4 stream's own timeline starts at 0, so the map only says
        // where the cues' clock was against its own: kept when it isn't the usual 10 s origin)
        if mpegts > 0 {
            shift += mpegts / 90 - local - 10_000.min(mpegts / 90);
        }
    }
    let mut cues = Vec::new();
    for block in text.split("\n\n") {
        let lines: Vec<&str> = block.lines().collect();
        let Some(at) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let (a, b) = lines[at].split_once("-->").unwrap_or(("", ""));
        let b = b.split_whitespace().next().unwrap_or("");
        let (Some(start), Some(end)) = (vtt_time(a), vtt_time(b)) else { continue };
        let body: Vec<&str> = lines[at + 1..].to_vec();
        if body.is_empty() {
            continue;
        }
        cues.push(Cue { start_ms: start + shift, end_ms: end + shift, text: body.join("\n") });
    }
    cues
}

/// The cues showing at `ms`, in order.
pub(crate) fn active_cues(cues: &[Cue], ms: i64) -> Vec<String> {
    cues.iter().filter(|c| c.start_ms <= ms && ms < c.end_ms).map(|c| c.text.clone()).collect()
}

/// The variant to fetch next: the chosen one, else the best of `bitrates` fitting 80 % of the throughput measured
/// (the lowest when none fits).
pub(crate) fn choose_variant(bitrates: &[u64], estimate_bps: f64, cap: Option<usize>) -> usize {
    if let Some(c) = cap.filter(|c| *c < bitrates.len()) {
        return c;
    }
    let budget = estimate_bps * 0.8;
    let mut best: Option<(usize, u64)> = None;
    for (i, &b) in bitrates.iter().enumerate() {
        if (b as f64) <= budget && best.is_none_or(|(_, bb)| b > bb) {
            best = Some((i, b));
        }
    }
    best.map(|(i, _)| i).unwrap_or_else(|| bitrates.iter().enumerate().min_by_key(|(_, b)| **b).map_or(0, |(i, _)| i))
}

/// The timed metadata an `emsg` of a segment starting at `segment_start_us` tells: an ID3 tag's text frames (each
/// one), another scheme's message as text.
pub(crate) fn metadata_of(e: &kompoz_media_engine::mp4::Emsg, segment_start_us: i64) -> Vec<TimedMetadata> {
    let scale = i64::from(e.timescale.max(1));
    let at_ms = if e.relative {
        segment_start_us / 1000 + e.presentation_time as i64 * 1000 / scale
    } else {
        (e.presentation_time as i128 * 1000 / scale as i128) as i64
    };
    let duration_ms = if e.duration == u32::MAX { 0 } else { i64::from(e.duration) * 1000 / scale };
    let id3 = e.scheme_id_uri == kompoz_media_engine::mp4::ID3_EMSG_SCHEME || e.message.starts_with(b"ID3");
    if id3 {
        return kompoz_media_engine::mp4::id3_text_frames(&e.message)
            .into_iter()
            .map(|(frame, info, text)| TimedMetadata {
                scheme_id_uri: ID3_SCHEME.into(),
                value: frame,
                id: info,
                data: text,
                presentation_time_ms: at_ms,
                duration_ms,
            })
            .collect();
    }
    vec![TimedMetadata {
        scheme_id_uri: e.scheme_id_uri.clone(),
        value: e.value.clone(),
        id: e.id.to_string(),
        data: String::from_utf8_lossy(&e.message).into_owned(),
        presentation_time_ms: at_ms,
        duration_ms,
    }]
}

/// (stage 18) The video codec an RFC 6381 codec string names (`vp09.…`, `av01.…`, `vp8`), where KompozR has a decoder of
/// it: what its player decodes itself of a stream the browser's buffers don't take.
pub(crate) fn our_codec(codecs: &str) -> Option<kompoz_media_engine::software_video::VideoCodec> {
    use kompoz_media_engine::software_video::VideoCodec;
    codecs.split(',').map(|c| c.trim().to_ascii_lowercase()).find_map(|c| {
        let codec = match c.split('.').next().unwrap_or("") {
            "av01" => VideoCodec::Av1,
            "vp09" | "vp9" => VideoCodec::Vp9,
            "vp08" | "vp8" => VideoCodec::Vp8,
            "theora" => VideoCodec::Theora,
            _ => return None,
        };
        codec.decodes().then_some(codec)
    })
}

/// (stage 18) Whether codecs the browser's buffers don't take now may be taken later: H.264, whose decoder a browser
/// may install after the page started — Firefox without the system's codecs downloads its OpenH264 plugin into a fresh
/// profile some 20 s after it started, and until then nothing tells it is coming (`isTypeSupported`,
/// `MediaCapabilities.decodingInfo` and WebCodecs' `isConfigSupported` all answer no; no event tells the change).
pub(crate) fn may_come_later(codecs: &str) -> bool {
    codecs.split(',').any(|c| matches!(c.trim().to_ascii_lowercase().split('.').next(), Some("avc1" | "avc3")))
}

/// (stage 18) How long a stream waits for the browser to take such a codec (asked again every 250 ms), ms.
pub(crate) const LATER_CODEC_WAIT_MS: i64 = 60_000;

/// The MIME type a buffer of `track`'s segments is made for, with `codecs` (fragmented MP4 whatever the container
/// fetched: transport streams and Smooth Streaming's fragments are made so).
pub(crate) fn buffer_mime(track: &StreamTrack, codecs: &str) -> String {
    let kind = match (track.kind(), track.container) {
        (_, Container::WebM) if track.kind() == TrackType::AUDIO => "audio/webm",
        (_, Container::WebM) => "video/webm",
        (TrackType::AUDIO, _) => "audio/mp4",
        _ => "video/mp4",
    };
    format!("{kind}; codecs=\"{codecs}\"")
}

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub(crate) use page::{Manifest, Stream};

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod page {
    use super::*;
    use crate::web::player::page::job;
    use crate::web::software::StreamPicture;
    use crate::web::sys;
    use kompoz_coroutines::{CoroutineContext, CoroutineScope, Dispatcher, delay_ms};
    use kompoz_media_engine::streaming::{Presentation, Segment, StreamingFormat, apply_segment_index};
    use kompoz_media_engine::{ExtensionRendererMode, SessionErrorKind, SessionListener, VideoOutput};
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::rc::Rc;
    use std::sync::Arc;

    /// A failure: its kind and message (the session's error).
    type Failure = (SessionErrorKind, String);

    /// A segment fetched for a lane, ready to append.
    struct Fetched {
        track: StreamTrack,
        init_key: String,
        start_us: i64,
        end_us: i64,
        data: Vec<u8>,
    }

    /// One buffer of the element: what it plays and what was appended to it.
    struct Lane {
        /// The `SourceBuffer`'s index, once made.
        buffer: Option<u32>,
        /// The codecs it was made for.
        codecs: String,
        /// The initialization segment appended last (its URL and range, or the track's id when made here).
        init: Option<String>,
        /// What was appended: (start µs, end µs, track id), for the track playing at a time.
        appended: Vec<(i64, i64, String)>,
        /// It has its last segment (a stream with an end).
        ended: bool,
        /// Failures in a row of its next segment (the network's).
        tries: u32,
        /// (stage 18, the video lane) Its segments fed to KompozR's decoding worker, not a buffer of the element's.
        ours: bool,
    }

    impl Lane {
        fn new() -> Lane {
            Lane {
                buffer: None,
                codecs: String::new(),
                init: None,
                appended: Vec::new(),
                ended: false,
                tries: 0,
                ours: false,
            }
        }

        /// Where what was appended ends, µs.
        fn appended_end(&self) -> i64 {
            self.appended.iter().map(|a| a.1).max().unwrap_or(0)
        }
    }

    struct Inner {
        handle: u32,
        listener: SessionListener,
        format: Arc<dyn StreamingFormat>,
        /// The manifest's URL (a stored download's: its key in Cache Storage).
        url: String,
        /// The request headers, a line each (`name<TAB>value`).
        headers: String,
        /// Read from the downloads' Cache Storage.
        cached: bool,
        audio_only: bool,
        p: RefCell<Presentation>,
        video: RefCell<Lane>,
        audio: RefCell<Lane>,
        /// The variant chosen (an index among the video tracks), none: adaptive.
        cap: Cell<Option<usize>>,
        /// The audio rendition chosen (its id), none: the default.
        audio_choice: RefCell<Option<String>>,
        /// The text track shown (its id) and its cues.
        text: RefCell<Option<(String, Vec<Cue>)>>,
        reported_cues: RefCell<Vec<String>>,
        /// The throughput measured, bits per second.
        estimate: Cell<f64>,
        /// The events (the manifest's and the segments'), delivered as playback crosses them.
        events: RefCell<Vec<TimedMetadata>>,
        events_from: Cell<i64>,
        /// Keys of encrypted segments, by URL.
        keys: RefCell<HashMap<String, Vec<u8>>>,
        reported_tracks: RefCell<Vec<kompoz_media_engine::MediaTrack>>,
        released: Cell<bool>,
        ended_told: Cell<bool>,
        /// (stage 18) Whether KompozR decodes the stream's video (a codec the browser's buffers don't take, or any it
        /// decodes): the mode, the surface it shows on.
        mode: ExtensionRendererMode,
        output: Option<VideoOutput>,
        /// The picture KompozR decodes, once it does (the session's slot: its loop shows it).
        picture: Rc<RefCell<Option<Rc<StreamPicture>>>>,
        /// The initialization segments fed with each segment of the picture's (the worker reads each alone), by key.
        inits: RefCell<HashMap<String, Vec<u8>>>,
        /// The element's time at the last turn (a jump back — a loop — has the picture seek too), µs.
        last_at: Cell<i64>,
        /// The browser's buffers take no codec of the stream's sound (a Linux Firefox without AAC): its picture plays
        /// alone, its sound tracks listed as not playable (the engines' rule, `unplayable_sound`).
        no_sound: Cell<bool>,
    }

    /// Where a stream's manifest is: its URL (a stored download's key where `cached`: read from Cache Storage), the
    /// headers' lines its requests carry, and its format.
    pub(crate) struct Manifest<'a> {
        pub url: &'a str,
        pub headers: &'a str,
        pub cached: bool,
        pub format: Arc<dyn StreamingFormat>,
    }

    /// One stream played in an element.
    pub(crate) struct Stream {
        inner: Rc<Inner>,
        scope: CoroutineScope,
    }

    impl Stream {
        /// Starts playing `manifest`'s stream in the element `handle`, its events to `listener`.
        pub(crate) fn start(
            handle: u32,
            manifest: Manifest<'_>,
            audio_only: bool,
            listener: SessionListener,
            mode: ExtensionRendererMode,
            output: Option<VideoOutput>,
            picture: Rc<RefCell<Option<Rc<StreamPicture>>>>,
        ) -> Stream {
            let Manifest { url, headers, cached, format } = manifest;
            let inner = Rc::new(Inner {
                handle,
                listener,
                format,
                url: url.to_string(),
                headers: headers.to_string(),
                cached,
                audio_only,
                p: RefCell::new(Presentation::default()),
                video: RefCell::new(Lane::new()),
                audio: RefCell::new(Lane::new()),
                cap: Cell::new(None),
                audio_choice: RefCell::new(None),
                text: RefCell::new(None),
                reported_cues: RefCell::new(Vec::new()),
                estimate: Cell::new(1_000_000.0),
                events: RefCell::new(Vec::new()),
                events_from: Cell::new(-1),
                keys: RefCell::new(HashMap::new()),
                reported_tracks: RefCell::new(Vec::new()),
                released: Cell::new(false),
                ended_told: Cell::new(false),
                mode: if audio_only { ExtensionRendererMode::OFF } else { mode },
                output,
                picture,
                inits: RefCell::new(HashMap::new()),
                last_at: Cell::new(0),
                no_sound: Cell::new(false),
            });
            let scope = CoroutineScope::new_supervisor(&Dispatcher::main(), CoroutineContext::new());
            let run = inner.clone();
            scope.launch(async move {
                if let Err((kind, message)) = run.run().await
                    && !run.released.get()
                {
                    run.listener.on_error(kind, message);
                }
            });
            Stream { inner, scope }
        }

        /// Plays the track `id`: a variant (only it fetched from now on), an audio rendition, a text track.
        pub(crate) fn select(&self, id: &str) {
            let i = &self.inner;
            let p = i.p.borrow();
            let Some(track) = p.track(id) else { return };
            match track.kind() {
                TrackType::VIDEO => {
                    let index = p.tracks_of(TrackType::VIDEO).position(|t| t.id == id);
                    drop(p);
                    i.cap.set(index);
                    let me = i.clone();
                    self.scope.launch(async move { me.drop_ahead(true).await });
                }
                TrackType::AUDIO => {
                    drop(p);
                    *i.audio_choice.borrow_mut() = Some(id.to_string());
                    let me = i.clone();
                    self.scope.launch(async move { me.drop_ahead(false).await });
                }
                TrackType::TEXT => {
                    drop(p);
                    *i.text.borrow_mut() = Some((id.to_string(), Vec::new()));
                    let load = i.clone();
                    let id = id.to_string();
                    self.scope.launch(async move { load.load_text(&id).await });
                }
            }
            i.report_tracks();
        }

        /// Back to the player's own choice of `type`: adaptive video, the default audio, no text.
        pub(crate) fn clear(&self, r#type: TrackType) {
            let i = &self.inner;
            match r#type {
                TrackType::VIDEO => {
                    i.cap.set(None);
                }
                TrackType::AUDIO => {
                    if i.audio_choice.borrow_mut().take().is_some() {
                        let me = i.clone();
                        self.scope.launch(async move { me.drop_ahead(false).await });
                    }
                }
                TrackType::TEXT => {
                    *i.text.borrow_mut() = None;
                    i.reported_cues.borrow_mut().clear();
                    i.listener.on_cues(Vec::new());
                }
            }
            i.report_tracks();
        }

        /// Stops loading (the element is dropped by its session).
        pub(crate) fn release(&self) {
            self.inner.released.set(true);
            self.scope.cancel();
            self.inner.picture.borrow_mut().take();
        }

        /// (stage 18) The app's seek to `ms` (the element seeks itself): the picture KompozR decodes there too, its
        /// segments fed again from there.
        pub(crate) fn seeked(&self, ms: i64, exact: bool) {
            self.inner.picture_seek(ms * 1000, exact);
        }
    }

    /// A fetched segment's codecs: as its initialization segment says, else as the manifest does.
    fn codecs_of(f: &Fetched) -> String {
        let found = kompoz_media_engine::mp4::codecs_of_init(&f.data).join(",");
        if found.is_empty() { f.track.codecs.clone().unwrap_or_default() } else { found }
    }

    /// Whether the browser's buffers take a fetched segment's codecs.
    fn buffers_take(f: &Fetched) -> bool {
        sys::mse_supported(&buffer_mime(&f.track, &codecs_of(f)))
    }

    impl Inner {
        /// `url` (relative to the manifest's when a stored download's key) fetched, `range` of it: its status, the
        /// URL answered and the body. A failure is the network's (nothing answered).
        async fn fetch(&self, url: &str, range: Option<(u64, u64)>) -> Result<(u16, String, Vec<u8>), Failure> {
            let (from, to) = range.map_or((-1.0, -1.0), |(a, b)| (a as f64, b as f64));
            let (url, headers, cached) = (url.to_string(), self.headers.clone(), self.cached);
            let bytes = job(|id| {
                sys::stream_fetch(id, &url, &headers, from, to, cached);
                true
            })
            .await
            .ok_or_else(|| (SessionErrorKind::Network, format!("{url}: the server cannot be reached")))?;
            let (status, ms, answered, body) =
                parse_fetch(&bytes).ok_or((SessionErrorKind::Unknown, "a fetch the page answered wrongly".into()))?;
            if body.len() > 32 * 1024 {
                // (a moving average of the throughput, from segments big enough to tell)
                let bps = body.len() as f64 * 8.0 * 1000.0 / f64::from(ms.max(1));
                self.estimate.set(self.estimate.get() * 0.7 + bps * 0.3);
            }
            Ok((status, answered, body.to_vec()))
        }

        /// `url`'s body, an HTTP error status the source's failure.
        async fn fetch_ok(&self, url: &str, range: Option<(u64, u64)>) -> Result<(String, Vec<u8>), Failure> {
            let (status, answered, body) = self.fetch(url, range).await?;
            if !(200..300).contains(&status) {
                return Err((SessionErrorKind::Source, format!("{} HTTP {status} for {url}", self.format.name())));
            }
            Ok((answered, body))
        }

        fn now_ms() -> i64 {
            kompoz_runtime::clock::current_time_millis()
        }

        /// The manifest read (again): its tracks' segments; an HLS stream's playing tracks' playlists.
        async fn read_manifest(&self) -> Result<(), Failure> {
            let (answered, body) = self.fetch_ok(&self.url, None).await?;
            let text = String::from_utf8_lossy(&body).into_owned();
            let mut fresh =
                self.format.parse(&text, &answered, Self::now_ms()).map_err(|e| (SessionErrorKind::Source, e))?;
            // (an HLS media playlist's segments read before are kept: they're read again on their own)
            let old = self.p.borrow().clone();
            for t in fresh.tracks.iter_mut() {
                if let Some(o) = old.track(&t.id)
                    && t.playlist_url.is_some()
                    && !o.segments.is_empty()
                {
                    t.segments = o.segments.clone();
                    t.init = o.init.clone();
                }
            }
            let events = fresh.events.clone();
            *self.p.borrow_mut() = fresh;
            {
                let mut known = self.events.borrow_mut();
                for e in events {
                    if !known.contains(&e) {
                        known.push(e);
                    }
                }
            }
            Ok(())
        }

        /// `id`'s segments listed: its HLS playlist read (again, `refresh` for a live one), its segment index read.
        async fn ensure_segments(&self, id: &str, refresh: bool) -> Result<(), Failure> {
            let (playlist, index, listed) = {
                let p = self.p.borrow();
                let Some(t) = p.track(id) else { return Ok(()) };
                (
                    t.playlist_url.clone().or_else(|| t.attributes.get("playlist").cloned()),
                    t.index.clone(),
                    !t.segments.is_empty(),
                )
            };
            if let Some(url) = playlist.filter(|_| refresh || !listed) {
                let (answered, body) = self.fetch_ok(&url, None).await?;
                let text = String::from_utf8_lossy(&body).into_owned();
                let mut p = self.p.borrow_mut();
                let Some(t) = p.track_mut(id) else { return Ok(()) };
                let info = self.format.parse_media(&text, &answered, t).map_err(|e| (SessionErrorKind::Source, e))?;
                // (kept to read again: parsing clears it)
                t.attributes.insert("playlist".into(), url);
                p.apply_media_info(info);
            }
            if let Some(index) = index {
                let range = index.range.map(|r| (r.offset, r.offset + r.length.max(1) - 1));
                let (_, body) = self.fetch_ok(&index.url, range).await?;
                let mut p = self.p.borrow_mut();
                if let Some(t) = p.track_mut(id) {
                    let offset = t.attributes.get("indexOffsetUs").and_then(|o| o.parse().ok()).unwrap_or(0);
                    apply_segment_index(t, &body, offset)
                        .map_err(|e| (SessionErrorKind::Source, format!("DASH: {e}")))?;
                }
            }
            Ok(())
        }

        /// The video track to fetch next (its id), none for a stream without pictures.
        fn video_choice(&self) -> Option<String> {
            let p = self.p.borrow();
            let variants: Vec<&StreamTrack> = p.tracks_of(TrackType::VIDEO).collect();
            if variants.is_empty() {
                // (an audio-only stream's variants are its audio renditions, played in the audio lane)
                return None;
            }
            let bitrates: Vec<u64> = variants.iter().map(|t| t.bitrate).collect();
            Some(variants[choose_variant(&bitrates, self.estimate.get(), self.cap.get())].id.clone())
        }

        /// The audio rendition to fetch next: none when the variant carries its sound (or there is none apart).
        fn audio_choice(&self, video: Option<&str>) -> Option<String> {
            let p = self.p.borrow();
            let variant = video.and_then(|v| p.track(v));
            if variant.is_some_and(|v| v.muxed_audio) {
                return None;
            }
            let group = variant.and_then(|v| v.audio_group.clone());
            let audio: Vec<&StreamTrack> =
                p.tracks_of(TrackType::AUDIO).filter(|a| group.is_none() || a.group == group).collect();
            if let Some(chosen) = self.audio_choice.borrow().as_ref()
                && audio.iter().any(|a| &a.id == chosen)
            {
                return Some(chosen.clone());
            }
            audio.iter().find(|a| a.default).or(audio.first()).map(|a| a.id.clone())
        }

        /// What is buffered of `lane` from the position on: its end (the position when it isn't in a buffered
        /// range: a seek), in µs.
        fn buffered_end(&self, lane: &Lane, at_us: i64) -> i64 {
            if lane.ours {
                // (what was fed from the position on, its segments one after another)
                let mut end = at_us;
                let mut spans: Vec<(i64, i64)> = lane.appended.iter().map(|a| (a.0, a.1)).collect();
                spans.sort();
                for (a, b) in spans {
                    if a <= end + 50_000 && b > end {
                        end = b;
                    }
                }
                return end;
            }
            let Some(buffer) = lane.buffer else { return at_us };
            let at_ms = at_us as f64 / 1000.0;
            sys::mse_buffered(self.handle, buffer)
                .into_iter()
                .find(|(a, b)| *a <= at_ms + 300.0 && at_ms <= *b)
                .map_or(at_us, |(_, b)| (b * 1000.0) as i64)
        }

        /// Fetches and appends `lane`'s next segment of `track` from `from_us` on; whether one was appended (none:
        /// the track has no more, for now or for good).
        async fn feed(&self, video: bool, track_id: &str, from_us: i64) -> Result<bool, Failure> {
            match self.fetch_segment(video, track_id, from_us).await? {
                Some(fetched) => {
                    self.push(video, fetched).await?;
                    Ok(true)
                }
                None => Ok(false),
            }
        }

        /// `lane`'s next segment of `track` from `from_us` on, fetched and made playable (with the initialization
        /// segment it needs ahead); none when the track has no more, for now or for good.
        async fn fetch_segment(&self, video: bool, track_id: &str, from_us: i64) -> Result<Option<Fetched>, Failure> {
            let (track, segment) = {
                let p = self.p.borrow();
                let Some(t) = p.track(track_id) else { return Ok(None) };
                let Some(i) = t.segments.iter().position(|s| s.end_us() > from_us + 50_000) else { return Ok(None) };
                (t.clone(), t.segments[i].clone())
            };
            let lane_cell = if video { &self.video } else { &self.audio };
            // The initialization segment, when this track's (or this segment's) isn't the one appended last.
            let init = segment.init.as_deref().or(track.init.as_ref());
            let init_key = init.map_or_else(|| format!("made:{}", track.id), |i| format!("{}@{:?}", i.url, i.range));
            let mut data: Vec<u8> = Vec::new();
            let ours = video && lane_cell.borrow().ours;
            let needs_init = ours || lane_cell.borrow().init.as_deref() != Some(&init_key);
            let known = if ours { self.inits.borrow().get(&init_key).cloned() } else { None };
            if let Some(known) = known {
                data.extend(known);
            } else if needs_init {
                match init {
                    Some(i) => {
                        let range = i.range.map(|r| (r.offset, r.offset + r.length.max(1) - 1));
                        data.extend(self.fetch_ok(&i.url, range).await?.1);
                    }
                    None => {
                        if let Some(made) = self.format.init_segment(&track) {
                            data.extend(made);
                        }
                    }
                }
            }
            let range = segment.range.map(|r| (r.offset, r.offset + r.length.max(1) - 1));
            let (status, _, body) = self.fetch(&segment.url, range).await?;
            if !(200..300).contains(&status) {
                return Err((
                    SessionErrorKind::Source,
                    format!("{} HTTP {status} for {}", self.format.name(), segment.url),
                ));
            }
            let key = match &segment.key {
                Some(k) if k.method == "AES-128" => Some(self.key(&k.url).await?),
                _ => None,
            };
            let finished = self
                .format
                .finish_segment(&track, &segment, body, key.as_deref())
                .map_err(|e| (SessionErrorKind::Codec, e))?;
            for e in kompoz_media_engine::mp4::emsgs(&finished) {
                let mut known = self.events.borrow_mut();
                for m in metadata_of(&e, segment.start_us) {
                    if !known.contains(&m) {
                        known.push(m);
                    }
                }
            }
            // (a video lane's initialization segment kept: KompozR's decoding worker reads each segment with it)
            if video && !data.is_empty() && !self.inits.borrow().contains_key(&init_key) {
                self.inits.borrow_mut().insert(init_key.clone(), data.clone());
            }
            data.extend(finished);
            Ok(Some(Fetched { track, init_key, start_us: segment.start_us, end_us: segment.end_us(), data }))
        }

        /// A fetched segment appended to its lane's buffer (made for its codecs when it isn't yet).
        async fn push(&self, video: bool, fetched: Fetched) -> Result<(), Failure> {
            let Fetched { track, init_key, start_us, end_us, data } = fetched;
            let lane_cell = if video { &self.video } else { &self.audio };
            if video && lane_cell.borrow().ours {
                let Some(picture) = self.picture.borrow().clone() else { return Ok(()) };
                sys::remote_feed(picture.handle(), &data, false);
                let mut lane = lane_cell.borrow_mut();
                lane.init = Some(init_key);
                lane.appended.push((start_us, end_us, track.id.clone()));
                if lane.appended.len() > 400 {
                    lane.appended.drain(..100);
                }
                return Ok(());
            }
            let buffer = self.buffer_for(video, &track, &data)?;
            match self.append(buffer, &data).await {
                0 => {}
                1 => {
                    // (full: what is 10 s behind the position goes, the segment again next time)
                    let behind = sys::media_time(self.handle) - 10_000.0;
                    if behind > 0.0 {
                        let handle = self.handle;
                        job(|id| {
                            sys::mse_remove(id, handle, buffer, 0.0, behind);
                            true
                        })
                        .await;
                    }
                    return Ok(());
                }
                _ => {
                    return Err((
                        SessionErrorKind::Codec,
                        format!(
                            "the browser couldn't play {}'s {} segment",
                            self.format.name(),
                            track.codecs.clone().unwrap_or_default()
                        ),
                    ));
                }
            }
            let mut lane = lane_cell.borrow_mut();
            lane.init = Some(init_key);
            lane.appended.push((start_us, end_us, track.id.clone()));
            if lane.appended.len() > 400 {
                lane.appended.drain(..100);
            }
            Ok(())
        }

        /// (stage 18) Whether KompozR decodes the video lane (its first segment `data`, the initialization segment
        /// ahead): a codec it decodes the browser's buffers don't take (or any it decodes, as the mode prefers), with
        /// the decoding worker there. Its picture made then, the lane fed to it; a failure where neither can.
        async fn choose_video(&self, track: &StreamTrack, data: &[u8]) -> Result<(), Failure> {
            let found = kompoz_media_engine::mp4::codecs_of_init(data).join(",");
            let codecs = if found.is_empty() { track.codecs.clone().unwrap_or_default() } else { found };
            let mime = buffer_mime(track, &codecs);
            let browser = sys::mse_supported(&mime);
            // (a variant carrying its sound — a transport stream's — stays the element's where the browser takes it:
            // KompozR's player would lose its sound)
            let ours = our_codec(&codecs)
                .is_some_and(|c| self.mode.uses_ours(browser || track.muxed_audio, c.decodes()))
                && (!track.muxed_audio || !browser);
            let Some(output) = self.output.clone().filter(|_| ours) else { return Ok(()) };
            let forced = super::super::software::forced_decoder(
                kompoz_runtime::environment::var("KOMPOZ_WEB_VIDEO_DECODER").as_deref(),
            );
            let force = match forced {
                Some(super::super::software::Decoder::Wasm) => 1,
                Some(super::super::software::Decoder::WebCodecs) => 2,
                None => 0,
            };
            let handle = sys::remote_new(sys::RemoteSource::Fed, force, 0);
            if handle == 0 {
                return if browser {
                    Ok(())
                } else {
                    Err((
                        SessionErrorKind::Codec,
                        format!("the browser plays no {mime}, and has no worker to decode it"),
                    ))
                };
            }
            // (the first segment fed: the worker reads its codec, and asks WebCodecs)
            sys::remote_feed(handle, data, false);
            let mut path = None;
            let mut state = None;
            for _ in 0..4000 {
                state = sys::remote_state(handle);
                match state {
                    None => delay_ms(5).await,
                    Some(1) => {
                        path = Some(super::super::software::Decoder::Wasm);
                        break;
                    }
                    Some(2) => {
                        path = Some(super::super::software::Decoder::WebCodecs);
                        break;
                    }
                    Some(_) => break,
                }
            }
            let Some(path) = path else {
                kompoz_platform_sys::system::log(&format!(
                    "kompoz: media: the decoding worker {} {}'s {codecs}{}",
                    if state.is_none() { "didn't answer in 20 s for" } else { "can't decode" },
                    self.format.name(),
                    if browser { ": the browser's buffers play it" } else { "" },
                ));
                sys::remote_drop(handle);
                return if browser {
                    Ok(())
                } else {
                    Err((SessionErrorKind::Codec, format!("neither the browser nor KompozR decodes {codecs}")))
                };
            };
            let duration_us = self.p.borrow().duration_us.unwrap_or(0);
            let sound = !self.audio_only && !self.no_sound.get() && self.audio_choice(Some(&track.id)).is_some();
            let picture = Rc::new(StreamPicture::new(
                handle,
                path,
                self.handle,
                sound,
                output,
                self.listener.clone(),
                duration_us,
            ));
            kompoz_platform_sys::system::log(&format!(
                "kompoz: media: {}'s {codecs} decoded by {} in the decoding worker (the browser's buffers {})",
                self.format.name(),
                match path {
                    super::super::software::Decoder::Wasm => "KompozR's decoders",
                    super::super::software::Decoder::WebCodecs => "WebCodecs",
                },
                if browser { "take it too" } else { "don't take it" },
            ));
            *self.picture.borrow_mut() = Some(picture);
            let mut lane = self.video.borrow_mut();
            lane.ours = true;
            lane.codecs = codecs;
            Ok(())
        }

        /// (stage 18) Waits until the browser's buffers take `f`'s codecs ([`may_come_later`]), at most
        /// [`LATER_CODEC_WAIT_MS`], the browser asked again every 250 ms (or until the stream is let go).
        async fn wait_for_codec(&self, f: &Fetched) {
            let mime = buffer_mime(&f.track, &codecs_of(f));
            kompoz_platform_sys::system::log(&format!(
                "kompoz: media: the browser's buffers take no {mime} yet (a decoder it may install later: Firefox's \
                 OpenH264): waiting for it, up to {} s",
                LATER_CODEC_WAIT_MS / 1000
            ));
            let start = Self::now_ms();
            while Self::now_ms() - start < LATER_CODEC_WAIT_MS && !self.released.get() {
                delay_ms(250).await;
                if sys::mse_supported(&mime) {
                    kompoz_platform_sys::system::log(&format!(
                        "kompoz: media: the browser's buffers take {mime} after {} ms",
                        Self::now_ms() - start
                    ));
                    return;
                }
            }
        }

        /// (stage 18) The picture KompozR decodes to `us`: the worker forgets what it was fed, the lane is fed again
        /// from there.
        fn picture_seek(&self, us: i64, exact: bool) {
            let Some(picture) = self.picture.borrow().clone() else { return };
            picture.seek_to(us, exact);
            let mut lane = self.video.borrow_mut();
            lane.appended.clear();
            lane.ended = false;
            self.last_at.set(us);
        }

        /// The key at `url` (16 bytes), fetched once.
        async fn key(&self, url: &str) -> Result<Vec<u8>, Failure> {
            if let Some(k) = self.keys.borrow().get(url) {
                return Ok(k.clone());
            }
            let (_, body) = self.fetch_ok(url, None).await?;
            self.keys.borrow_mut().insert(url.to_string(), body.clone());
            Ok(body)
        }

        /// The lane's buffer, made now for the codecs the manifest names (or `data`'s initialization segment says).
        fn buffer_for(&self, video: bool, track: &StreamTrack, data: &[u8]) -> Result<u32, Failure> {
            let lane_cell = if video { &self.video } else { &self.audio };
            let found = kompoz_media_engine::mp4::codecs_of_init(data).join(",");
            let codecs = if found.is_empty() { track.codecs.clone().unwrap_or_default() } else { found };
            let mime = buffer_mime(track, &codecs);
            let mut lane = lane_cell.borrow_mut();
            if let Some(b) = lane.buffer {
                if !codecs.is_empty() && codecs != lane.codecs {
                    // (another codec of the same kind: a variant of another profile, an audio rendition of another)
                    sys::mse_change(self.handle, b, &mime);
                    lane.codecs = codecs;
                }
                return Ok(b);
            }
            if !sys::mse_supported(&mime) {
                return Err((SessionErrorKind::Codec, format!("the browser plays no {mime}")));
            }
            let b = sys::mse_add(self.handle, &mime)
                .ok_or_else(|| (SessionErrorKind::Codec, format!("the browser made no buffer for {mime}")))?;
            lane.buffer = Some(b);
            lane.codecs = codecs;
            Ok(b)
        }

        async fn append(&self, buffer: u32, data: &[u8]) -> u8 {
            let handle = self.handle;
            job(|id| {
                sys::mse_append(id, handle, buffer, data);
                true
            })
            .await
            .and_then(|r| r.first().copied())
            .unwrap_or(2)
        }

        /// What is buffered past the position (and a little) of the picture's lane (or the sound's) dropped: a
        /// choice takes effect at once.
        async fn drop_ahead(self: Rc<Self>, video: bool) {
            let lane = if video { &self.video } else { &self.audio };
            let Some(buffer) = lane.borrow().buffer else { return };
            let from = sys::media_time(self.handle) + 300.0;
            let handle = self.handle;
            {
                let mut l = lane.borrow_mut();
                l.init = None;
                l.ended = false;
                l.appended.retain(|(a, _, _)| (*a as f64) < from * 1000.0);
            }
            if self.released.get() {
                return;
            }
            job(|id| {
                sys::mse_remove(id, handle, buffer, from, -1.0);
                true
            })
            .await;
        }

        /// The text track `id`'s cues loaded (all of its segments: WebVTT is small).
        async fn load_text(self: Rc<Self>, id: &str) {
            if self.ensure_segments(id, false).await.is_err() {
                return;
            }
            let segments: Vec<Segment> = self.p.borrow().track(id).map(|t| t.segments.clone()).unwrap_or_default();
            let mut cues = Vec::new();
            for s in segments {
                let range = s.range.map(|r| (r.offset, r.offset + r.length.max(1) - 1));
                if let Ok((_, body)) = self.fetch_ok(&s.url, range).await {
                    cues.extend(parse_vtt(&String::from_utf8_lossy(&body), 0));
                }
            }
            if let Some((shown, list)) = self.text.borrow_mut().as_mut()
                && shown == id
            {
                *list = cues;
            }
        }

        /// The tracks told when they changed: the variant playing (what was appended at the position), the audio
        /// rendition fetched, the text shown.
        fn report_tracks(&self) {
            self.report_tracks_playing(None);
        }

        /// The tracks told when they changed, the variant `playing` the one playing where given (else as
        /// [`Inner::report_tracks`] finds it).
        fn report_tracks_playing(&self, playing: Option<String>) {
            let at = (sys::media_time(self.handle) * 1000.0) as i64;
            let playing_video = playing
                .or_else(|| {
                    let lane = self.video.borrow();
                    lane.appended
                        .iter()
                        .rev()
                        .find(|(a, b, _)| *a <= at + 50_000 && at < *b)
                        .or(lane.appended.last())
                        .map(|(_, _, id)| id.clone())
                })
                .or_else(|| self.video_choice());
            let audio = self.audio_choice(playing_video.as_deref());
            let text = self.text.borrow().as_ref().map(|(id, _)| id.clone());
            let mut selected: Vec<&str> = Vec::new();
            if let Some(v) = &playing_video {
                selected.push(v);
            }
            if let Some(a) = &audio {
                selected.push(a);
            }
            if let Some(t) = &text {
                selected.push(t);
            }
            let mut tracks = self.p.borrow().media_tracks(&selected);
            if self.no_sound.get() {
                for t in tracks.iter_mut().filter(|t| t.r#type == TrackType::AUDIO) {
                    t.playable = false;
                    t.selected = false;
                }
            }
            if *self.reported_tracks.borrow() != tracks {
                *self.reported_tracks.borrow_mut() = tracks.clone();
                self.listener.on_tracks(tracks);
            }
        }

        /// The cues showing and the events crossed, told.
        fn tell(&self) {
            let ms = sys::media_time(self.handle) as i64;
            if let Some((_, cues)) = self.text.borrow().as_ref() {
                let now = active_cues(cues, ms);
                if *self.reported_cues.borrow() != now {
                    *self.reported_cues.borrow_mut() = now.clone();
                    self.listener.on_cues(now);
                }
            }
            let from = self.events_from.get();
            self.events_from.set(ms);
            if ms < from {
                // (back: a seek starts it over where it lands)
                return;
            }
            let due: Vec<TimedMetadata> = self
                .events
                .borrow()
                .iter()
                .filter(|e| e.presentation_time_ms > from && e.presentation_time_ms <= ms)
                .cloned()
                .collect();
            for e in due {
                self.listener.on_timed_metadata(e);
            }
        }

        async fn run(self: &Rc<Self>) -> Result<(), Failure> {
            self.read_manifest().await?;
            let first_video = self.video_choice().filter(|_| !self.audio_only || self.audio_choice(None).is_none());
            if let Some(v) = &first_video {
                self.ensure_segments(v, false).await?;
            }
            let first_audio = self.audio_choice(first_video.as_deref());
            if let Some(a) = &first_audio {
                self.ensure_segments(a, false).await?;
            }
            // The tracks told before anything is fed or appended — before the element (or the picture KompozR
            // decodes) can get ready —, as ExoPlayer's onTracksChanged comes before STATE_READY: the manifest's, the
            // first variant and rendition chosen (told again as they change).
            self.report_tracks_playing(first_video.clone());
            let handle = self.handle;
            let opened = job(|id| {
                sys::mse_open(id, handle);
                true
            })
            .await;
            if opened.as_deref() != Some(&[1]) {
                return Err((SessionErrorKind::Unknown, "the browser has no Media Source Extensions".into()));
            }
            let live = self.p.borrow().live;
            if live {
                sys::mse_duration(handle, -1.0);
            } else if let Some(d) = self.p.borrow().duration_us {
                sys::mse_duration(handle, d as f64 / 1000.0);
            }
            // Every buffer made before anything is appended (a MediaSource takes no buffer once one has media): the first
            // segment of each lane fetched, its codecs known, then appended.
            let start_us = {
                let p = self.p.borrow();
                match (p.live, p.range_us()) {
                    (true, Some((a, b))) => (b - p.live_delay_us.unwrap_or(6_000_000)).max(a),
                    _ => p.range_us().map_or(0, |r| r.0),
                }
            };
            let mut fetched: Vec<(bool, Fetched)> = Vec::new();
            for (video, id) in [(true, first_video.clone()), (false, first_audio.clone())] {
                if let Some(id) = id
                    && let Some(f) = self.fetch_segment(video, &id, start_us).await?
                {
                    fetched.push((video, f));
                }
            }
            // (a codec the browser may take later — H.264 while Firefox installs its decoder —: waited for, a while)
            for (_, f) in &fetched {
                if !buffers_take(f) && may_come_later(&codecs_of(f)) {
                    self.wait_for_codec(f).await;
                }
            }
            // (a sound the browser's buffers take no codec of, in a stream with a picture: the picture plays alone)
            let pictured = fetched.iter().any(|(video, _)| *video);
            if let Some(i) = fetched.iter().position(|(video, f)| !video && pictured && !buffers_take(f)) {
                let (_, f) = fetched.remove(i);
                kompoz_platform_sys::system::log(&format!(
                    "kompoz: media: the browser plays no {}: {}'s picture plays without its sound",
                    buffer_mime(&f.track, &codecs_of(&f)),
                    self.format.name()
                ));
                self.no_sound.set(true);
            }
            let mut first: Vec<(bool, Fetched)> = Vec::new();
            for (video, f) in fetched {
                if video {
                    self.choose_video(&f.track, &f.data).await?;
                }
                if !(video && self.video.borrow().ours) {
                    self.buffer_for(video, &f.track, &f.data)?;
                }
                first.push((video, f));
            }
            for (video, f) in first {
                if video && self.video.borrow().ours {
                    // (fed already, to know the codec)
                    let mut lane = self.video.borrow_mut();
                    lane.init = Some(f.init_key.clone());
                    lane.appended.push((f.start_us, f.end_us, f.track.id.clone()));
                    continue;
                }
                self.push(video, f).await?;
            }
            self.report_tracks();
            let mut refreshed = kompoz_runtime::clock::current_time_millis();
            let mut placed = false;
            loop {
                if self.released.get() {
                    return Ok(());
                }
                // (stage 18: a picture KompozR decodes without the element's sound has its own clock)
                let own_clock = self.picture.borrow().as_ref().filter(|p| !p.sound()).map(|p| p.position_us());
                let at_us = own_clock.unwrap_or_else(|| (sys::media_time(handle) * 1000.0) as i64);
                // (stage 18) The element's time back (its loop: no seek of the app's): the picture KompozR decodes too.
                if self.video.borrow().ours
                    && self.picture.borrow().as_ref().is_some_and(|p| p.sound())
                    && at_us + 500_000 < self.last_at.get()
                {
                    self.picture_seek(at_us, false);
                }
                self.last_at.set(at_us);
                let live = self.p.borrow().live;
                // A live stream read again as often as it says.
                if live {
                    let every = self.p.borrow().refresh_us.unwrap_or(2_000_000) / 1000;
                    if Self::now_ms() - refreshed >= every {
                        refreshed = Self::now_ms();
                        if self.format.name() == "HLS" {
                            let playing: Vec<String> =
                                [self.video_choice(), self.audio_choice(self.video_choice().as_deref())]
                                    .into_iter()
                                    .flatten()
                                    .collect();
                            for id in playing {
                                self.ensure_segments(&id, true).await?;
                            }
                        } else {
                            self.read_manifest().await?;
                        }
                        self.video.borrow_mut().ended = false;
                        self.audio.borrow_mut().ended = false;
                    }
                    if let Some((a, b)) = self.p.borrow().range_us() {
                        sys::mse_live(handle, a as f64 / 1000.0, b as f64 / 1000.0);
                    }
                }
                // The lane with less ahead fed first.
                let video = self.video_choice().filter(|_| !self.audio_only || self.audio_choice(None).is_none());
                // (no sound fed once the element failed to play it: the picture KompozR shows goes on alone)
                let audio = self.audio_choice(video.as_deref()).filter(|_| {
                    !self.no_sound.get() && !self.picture.borrow().as_ref().is_some_and(|p| p.sound_lost())
                });
                let start_us = if !placed && live {
                    let p = self.p.borrow();
                    p.range_us().map_or(at_us, |(a, b)| (b - p.live_delay_us.unwrap_or(6_000_000)).max(a))
                } else {
                    at_us
                };
                let mut lanes: Vec<(bool, String, i64)> = Vec::new();
                if let Some(v) = &video {
                    self.ensure_segments(v, false).await?;
                    let end = self.buffered_end(&self.video.borrow(), start_us);
                    if !self.video.borrow().ended && end - start_us < AHEAD_US {
                        lanes.push((true, v.clone(), end));
                    }
                }
                if let Some(a) = &audio {
                    self.ensure_segments(a, false).await?;
                    let end = self.buffered_end(&self.audio.borrow(), start_us);
                    if !self.audio.borrow().ended && end - start_us < AHEAD_US {
                        lanes.push((false, a.clone(), end));
                    }
                }
                lanes.sort_by_key(|l| l.2);
                if let Some((is_video, id, from)) = lanes.into_iter().next() {
                    match self.feed(is_video, &id, from).await {
                        // (the sound's segment the element failed as it failed to play it: no longer fed, the picture
                        // KompozR shows going on)
                        Err(_) if !is_video && self.picture.borrow().as_ref().is_some_and(|p| p.sound_lost()) => {}
                        Ok(true) => {
                            let lane = if is_video { &self.video } else { &self.audio };
                            lane.borrow_mut().tries = 0;
                        }
                        Ok(false) => {
                            // (nothing more to fetch for now: a wait, not a turn of the loop at once)
                            let lane = if is_video { &self.video } else { &self.audio };
                            lane.borrow_mut().ended = true;
                            if is_video
                                && !live
                                && self.video.borrow().ours
                                && let Some(p) = self.picture.borrow().as_ref()
                            {
                                sys::remote_feed(p.handle(), &[], true);
                            }
                            delay_ms(100).await;
                        }
                        Err((SessionErrorKind::Network, why)) => {
                            let lane = if is_video { &self.video } else { &self.audio };
                            let tries = {
                                let mut l = lane.borrow_mut();
                                l.tries += 1;
                                l.tries
                            };
                            if tries >= 3 {
                                return Err((SessionErrorKind::Network, why));
                            }
                            delay_ms(500).await;
                        }
                        Err(other) => return Err(other),
                    }
                    if !placed {
                        // Playback placed where the first segments are: a live stream's delay behind its edge, a
                        // stream whose picture starts a little after 0.
                        let first = [
                            self.video.borrow().appended.first().map(|a| a.0),
                            self.audio.borrow().appended.first().map(|a| a.0),
                        ]
                        .into_iter()
                        .flatten()
                        .max();
                        if let Some(first) = first
                            && (live || first > at_us)
                        {
                            sys::media_set(handle, 5, first.max(start_us) as f64 / 1000.0);
                        }
                        placed = first.is_some();
                    }
                } else {
                    // Nothing to fetch now: the end told once both lanes have their last segment.
                    let all_ended = video.is_none_or(|_| self.video.borrow().ended)
                        && audio.is_none_or(|_| self.audio.borrow().ended);
                    if all_ended && !live && !self.ended_told.get() {
                        self.ended_told.set(true);
                        sys::mse_end(handle);
                    }
                    delay_ms(100).await;
                }
                // A seek to where nothing is buffered (dropped since: the quota) fetches again, and tells the end again.
                let unbuffered = |lane: &RefCell<Lane>| {
                    let l = lane.borrow();
                    l.ended && l.buffer.is_some() && self.buffered_end(&l, at_us) == at_us && at_us < l.appended_end()
                };
                if unbuffered(&self.video) || unbuffered(&self.audio) {
                    self.ended_told.set(false);
                    self.video.borrow_mut().ended = false;
                    self.audio.borrow_mut().ended = false;
                }
                self.report_tracks();
                self.tell();
            }
        }
    }

    impl Drop for Stream {
        fn drop(&mut self) {
            self.release();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn h264_may_come_later() {
        assert!(may_come_later("avc1.42c00d"));
        assert!(may_come_later("mp4a.40.2, AVC3.640028"));
        assert!(!may_come_later("vp09.00.10.08,mp4a.40.2"));
        assert!(!may_come_later("hvc1.1.6.L93.B0"));
        assert!(!may_come_later(""));
    }

    #[test]
    fn fetch_results_read_as_web_js_writes_them() {
        let mut bytes = vec![206, 0, 40, 0, 0, 0, 3, 0];
        bytes.extend_from_slice(b"u/xBODY");
        assert_eq!(parse_fetch(&bytes), Some((206, 40, "u/x".to_string(), &b"BODY"[..])));
        assert_eq!(parse_fetch(&[1, 2]), None);
    }

    #[test]
    fn the_codecs_kompozr_decodes_of_a_stream() {
        use kompoz_media_engine::software_video::VideoCodec;
        assert_eq!(our_codec("vp09.00.10.08"), Some(VideoCodec::Vp9));
        assert_eq!(our_codec("mp4a.40.2, av01.0.00M.08"), Some(VideoCodec::Av1));
        assert_eq!(our_codec("avc1.42c00d,mp4a.40.2"), None);
        assert_eq!(our_codec("hvc1.2.4.L120.B0"), None);
    }

    #[test]
    fn webvtt_cues_read() {
        let text = "WEBVTT\n\n00:00.500 --> 00:01.500\nMerhaba\n\n00:02.000 --> 00:02.800 align:start\nDünya\niki\n";
        let cues = parse_vtt(text, 0);
        assert_eq!(
            cues,
            [
                Cue { start_ms: 500, end_ms: 1500, text: "Merhaba".into() },
                Cue { start_ms: 2000, end_ms: 2800, text: "Dünya\niki".into() }
            ]
        );
        assert_eq!(active_cues(&cues, 1000), ["Merhaba"]);
        assert!(active_cues(&cues, 1500).is_empty());
        let shifted = parse_vtt("WEBVTT\n\n01:00:00.000 --> 01:00:01.000\nx\n", 100);
        assert_eq!(shifted[0].start_ms, 3_600_100);
    }

    #[test]
    fn variants_fit_the_throughput() {
        let rates = [180_000, 400_000, 1_200_000];
        assert_eq!(choose_variant(&rates, 600_000.0, None), 1);
        assert_eq!(choose_variant(&rates, 10_000_000.0, None), 2);
        assert_eq!(choose_variant(&rates, 100_000.0, None), 0, "the lowest when none fits");
        assert_eq!(choose_variant(&rates, 10_000_000.0, Some(0)), 0, "a chosen one caps it");
    }

    #[test]
    fn segment_events_are_timed_metadata() {
        use kompoz_media_engine::mp4::{Emsg, ID3_EMSG_SCHEME};
        let mut tag = b"ID3\x04\x00\x00\x00\x00\x00\x0f".to_vec();
        tag.extend_from_slice(b"TIT2\x00\x00\x00\x05\x00\x00\x03Song");
        let id3 = Emsg {
            scheme_id_uri: ID3_EMSG_SCHEME.into(),
            timescale: 90_000,
            presentation_time: 180_000,
            message: tag,
            ..Emsg::default()
        };
        let m = metadata_of(&id3, 0);
        assert_eq!(
            (m[0].scheme_id_uri.as_str(), m[0].value.as_str(), m[0].data.as_str(), m[0].presentation_time_ms),
            (ID3_SCHEME, "TIT2", "Song", 2000)
        );
        let dash = Emsg {
            scheme_id_uri: "urn:x".into(),
            value: "v".into(),
            timescale: 1000,
            presentation_time: 500,
            relative: true,
            duration: 100,
            id: 7,
            message: b"hi".to_vec(),
        };
        let m = metadata_of(&dash, 4_000_000);
        assert_eq!(
            (m[0].id.as_str(), m[0].data.as_str(), m[0].presentation_time_ms, m[0].duration_ms),
            ("7", "hi", 4500, 100)
        );
    }
}
