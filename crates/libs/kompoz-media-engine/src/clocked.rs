//! (stage 19) An engine for running without a device: what an app's headless tests and the headless platform play
//! with. It "plays" a media on a clock — the UI thread's dispatcher's (`Dispatcher::main`: a test rule's virtual
//! clock, a headless script's frames), the wall clock without one — knowing what it is from KompozR's own header
//! reader ([`probe_uri`](crate::probe::probe_uri): its length, its picture's size, its tracks), never decoding its
//! sound nor needing an output: its position moves while it plays (at its rate), seeks land where asked, the end is
//! reported as it is reached, tracks are listed and selected. Its picture is the media's own frame where KompozR
//! decodes the video (AV1, VP9, VP8, Theora: the frame at the position, on opening, a seek, a pause), otherwise a
//! plain dark frame of the picture's shape — what a surface lays out the same way.
//!
//! What a media is can also be given for a URI no file is behind ([`ClockedEngine::with_media`]: a remote URL in a
//! test). It fetches nothing: an http(s) URL it wasn't given fails as on a device offline, with the network's error
//! (ExoPlayer's `ERROR_CODE_IO_NETWORK_CONNECTION_FAILED`). It is the engine of a KompozR host's thread when no platform
//! started (`make_playback_engine` without a maker set: a kompoz-test rule's), and the headless platform's for the
//! media KompozR doesn't decode.
//!
//! ```ignore
//! let engine = ClockedEngine::new();
//! engine.with_media("https://example.org/a.mp4", ClockedMedia::video(90_000, 1920, 1080));
//! engine.install();
//! ```

use crate::engine::{
    FrameDecoder, MediaInfo, PlaybackEngine, PlaybackSession, SessionErrorKind, SessionListener, VideoFrame,
    VideoOutput, set_playback_engine_factory,
};
use crate::probe::{MediaProbe, ProbeOutcome, probe_uri};
use crate::types::{MediaTrack, SeekMode, TrackType};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

/// What a media is, for a URI the engine can't read ([`ClockedEngine::with_media`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClockedMedia {
    /// Its length in ms (0: unbounded, a live stream).
    pub duration_ms: i64,
    /// Its picture's size as shown (0 × 0: none).
    pub width: i32,
    pub height: i32,
    /// Whether it has sound.
    pub has_audio: bool,
}

impl ClockedMedia {
    /// A video of `duration_ms`, `width` × `height`, with sound.
    pub fn video(duration_ms: i64, width: i32, height: i32) -> ClockedMedia {
        ClockedMedia { duration_ms, width, height, has_audio: true }
    }

    /// A sound of `duration_ms`, without a picture.
    pub fn audio(duration_ms: i64) -> ClockedMedia {
        ClockedMedia { duration_ms, width: 0, height: 0, has_audio: true }
    }

    fn probe(&self) -> MediaProbe {
        let video = (self.width > 0 && self.height > 0).then(|| crate::probe::ProbedVideo {
            width: self.width,
            height: self.height,
            ..Default::default()
        });
        let audio_tracks = if self.has_audio { vec![crate::probe::ProbedAudioTrack::default()] } else { Vec::new() };
        MediaProbe {
            duration_ms: (self.duration_ms > 0).then_some(self.duration_ms),
            video,
            audio_tracks,
            ..MediaProbe::default()
        }
    }
}

/// The engine on a clock (module docs). Clones of its `Rc` are the same engine.
#[derive(Default)]
pub struct ClockedEngine {
    media: RefCell<BTreeMap<String, ClockedMedia>>,
    /// Whether its pictures are the media's own where KompozR decodes them (else dark frames only).
    plain_frames: Cell<bool>,
}

impl ClockedEngine {
    pub fn new() -> Rc<ClockedEngine> {
        Rc::new(ClockedEngine::default())
    }

    /// `uri` is `media` (a URI no file is behind: a remote URL in a test), whatever is or isn't there.
    pub fn with_media(&self, uri: impl Into<String>, media: ClockedMedia) {
        self.media.borrow_mut().insert(uri.into(), media);
    }

    /// Shows dark frames only, never decoding the media's own (an app whose extension renderer mode is off).
    pub fn set_plain_frames(&self, plain: bool) {
        self.plain_frames.set(plain);
    }

    /// Makes it the engine of this thread's states (each made from now on opens through it).
    pub fn install(self: &Rc<Self>) {
        let engine = self.clone();
        set_playback_engine_factory(Some(Rc::new(move |_| engine.clone() as Rc<dyn PlaybackEngine>)));
    }

    /// Whether it plays `uri`: a media it was given, or a local file whose headers KompozR reads.
    pub fn knows(&self, uri: &str, headers: &BTreeMap<String, String>) -> bool {
        self.describe(uri, headers).is_ok()
    }

    /// What `uri` is: what it was given, else the file's header (none: it can't be read, and why).
    fn describe(
        &self,
        uri: &str,
        headers: &BTreeMap<String, String>,
    ) -> Result<MediaProbe, (SessionErrorKind, String)> {
        if let Some(media) = self.media.borrow().get(uri) {
            return Ok(media.probe());
        }
        let Some(path) = crate::http::local_path(uri) else {
            // (it fetches nothing: an http(s) URL fails as on a device offline, ExoPlayer's connection failure)
            if crate::http::is_http(uri) {
                return Err(crate::http::no_network(uri));
            }
            let why = format!("{uri}: the clocked engine plays local files and the media it was given");
            return Err((SessionErrorKind::Source, why));
        };
        // (missing, a folder, refused: ExoPlayer's kinds of a file that doesn't open)
        if let Some(error) = crate::http::local_file_error(&path) {
            return Err(error);
        }
        match probe_uri(uri, headers) {
            ProbeOutcome::Known(probe) => Ok(probe),
            ProbeOutcome::Unreadable => Err((SessionErrorKind::Source, format!("{uri} can't be read"))),
            ProbeOutcome::Unknown => Err((SessionErrorKind::Source, format!("{uri} is no media KompozR reads"))),
        }
    }
}

impl PlaybackEngine for ClockedEngine {
    fn open(
        &self,
        uri: &str,
        listener: SessionListener,
        headers: &BTreeMap<String, String>,
    ) -> Rc<dyn PlaybackSession> {
        let session = ClockedSession::new(uri, listener.clone());
        match self.describe(uri, headers) {
            Ok(probe) => session.opened(&probe, !self.plain_frames.get()),
            Err((kind, why)) => listener.on_error(kind, why),
        }
        session
    }

    fn frame_decoder(&self) -> Option<FrameDecoder> {
        if self.plain_frames.get() {
            return None;
        }
        // (a thumbnail: the file's own frame where KompozR decodes it)
        Some(Arc::new(|uri: &str, position_ms: i64, mode: SeekMode, _: &BTreeMap<String, String>| {
            decoded_frame(uri, position_ms, mode)
        }))
    }
}

/// The frame of a local file at `position_ms` (or its key frame nearest it), where KompozR decodes its video.
fn decoded_frame(uri: &str, position_ms: i64, mode: SeekMode) -> Option<VideoFrame> {
    let path = crate::http::local_path(uri)?;
    let file = std::fs::File::open(path).ok()?;
    crate::software_video::decode_frame(Box::new(file), position_ms.max(0) * 1000, mode)
}

/// The time now, in ns: the UI thread's dispatcher's, else the wall clock's.
fn now_ns() -> i64 {
    if let Some(dispatcher) = kompoz_coroutines::Dispatcher::try_main() {
        return dispatcher.now();
    }
    #[cfg(not(target_family = "wasm"))]
    {
        kompoz_runtime::tls::thread_local! {
            static START: std::time::Instant = std::time::Instant::now();
        }
        START.with(|s| i64::try_from(s.elapsed().as_nanos()).unwrap_or(i64::MAX))
    }
    // (the browser has no clock std reads: the UI thread's dispatcher is always there)
    #[cfg(target_family = "wasm")]
    0
}

/// A session on the clock.
struct ClockedSession {
    uri: String,
    listener: SessionListener,
    duration_ms: Cell<i64>,
    /// Where it was at `anchor_ns`, and whether it has been playing since.
    base_ms: Cell<i64>,
    anchor_ns: Cell<i64>,
    playing: Cell<bool>,
    rate: Cell<f32>,
    ended: Cell<bool>,
    released: Cell<bool>,
    /// The picture's size as shown (0 × 0: none); whether KompozR decodes it.
    size: Cell<(i32, i32)>,
    decodes: Cell<bool>,
    output: RefCell<Option<VideoOutput>>,
    tracks: RefCell<Vec<MediaTrack>>,
}

impl ClockedSession {
    fn new(uri: &str, listener: SessionListener) -> Rc<ClockedSession> {
        Rc::new(ClockedSession {
            uri: uri.to_string(),
            listener,
            duration_ms: Cell::new(0),
            base_ms: Cell::new(0),
            anchor_ns: Cell::new(now_ns()),
            playing: Cell::new(false),
            rate: Cell::new(1.0),
            ended: Cell::new(false),
            released: Cell::new(false),
            size: Cell::new((0, 0)),
            decodes: Cell::new(false),
            output: RefCell::new(None),
            tracks: RefCell::new(Vec::new()),
        })
    }

    /// Ready, as `probe` describes it: its tracks listed, its first frame shown.
    fn opened(&self, probe: &MediaProbe, decoding: bool) {
        let duration = probe.duration_ms.unwrap_or(0).max(0);
        self.duration_ms.set(duration);
        let (width, height) = probe.video.as_ref().map_or((0, 0), |v| (v.width.max(0), v.height.max(0)));
        self.size.set((width, height));
        let video_mime = probe.video.as_ref().and_then(|v| v.mime_type.clone());
        self.decodes.set(decoding && video_mime.as_deref().is_some_and(crate::software_video::decodes_mime));
        if width > 0 && height > 0 {
            *self.output.borrow_mut() = Some(VideoOutput::new());
        }
        let mut tracks = Vec::new();
        if let Some(v) = &probe.video {
            tracks.push(MediaTrack {
                width: v.width,
                height: v.height,
                bitrate: v.bitrate.and_then(|b| i32::try_from(b).ok()).unwrap_or(0),
                selected: true,
                sample_mime_type: v.mime_type.clone(),
                ..MediaTrack::new("video:0", TrackType::VIDEO)
            });
        }
        let default_audio = probe.audio_tracks.iter().position(|a| a.is_default).unwrap_or(0);
        for (i, a) in probe.audio_tracks.iter().enumerate() {
            tracks.push(MediaTrack {
                label: a.label.clone(),
                language: a.language.clone(),
                selected: i == default_audio,
                sample_mime_type: a.mime_type.clone(),
                ..MediaTrack::new(format!("audio:{i}"), TrackType::AUDIO)
            });
        }
        for (i, s) in probe.subtitle_tracks.iter().enumerate() {
            tracks.push(MediaTrack {
                label: s.label.clone(),
                language: s.language.clone(),
                sample_mime_type: s.mime_type.clone(),
                ..MediaTrack::new(format!("text:{i}"), TrackType::TEXT)
            });
        }
        let audio = probe.audio_tracks.get(default_audio);
        let info = MediaInfo {
            duration_ms: duration,
            width,
            height,
            has_video: width > 0 && height > 0,
            has_audio: !probe.audio_tracks.is_empty(),
            title: None,
            mime_type: video_mime.or_else(|| audio.and_then(|a| a.mime_type.clone())),
            bitrate: probe.video.as_ref().and_then(|v| v.bitrate),
            frame_rate: probe.video.as_ref().and_then(|v| v.frame_rate),
            audio_channels: audio.and_then(|a| a.channels),
            audio_sample_rate: audio.and_then(|a| a.sample_rate),
            seekable: true,
        };
        // The tracks before ready, as ExoPlayer's onTracksChanged before STATE_READY.
        if tracks.is_empty() {
            self.listener.on_ready(info);
        } else {
            *self.tracks.borrow_mut() = tracks.clone();
            self.listener.on_tracks_and_ready(tracks, info);
        }
        self.show_frame(0);
    }

    /// Where it is on the clock now.
    fn now_ms(&self) -> i64 {
        let mut at = self.base_ms.get();
        if self.playing.get() {
            let elapsed_ms = (now_ns() - self.anchor_ns.get()).max(0) as f64 / 1e6;
            at += (elapsed_ms * f64::from(self.rate.get())) as i64;
        }
        let duration = self.duration_ms.get();
        if duration > 0 { at.clamp(0, duration) } else { at.max(0) }
    }

    /// Its position kept as it is now, the clock read from here on.
    fn anchor(&self) {
        self.base_ms.set(self.now_ms());
        self.anchor_ns.set(now_ns());
    }

    /// The picture at `position_ms`: the media's own where KompozR decodes it, else a dark frame of its shape.
    fn show_frame(&self, position_ms: i64) {
        let Some(output) = self.output.borrow().clone() else { return };
        if self.decodes.get()
            && let Some(frame) = decoded_frame(&self.uri, position_ms, SeekMode::EXACT)
        {
            output.publish(frame);
            return;
        }
        output.publish(placeholder(self.size.get()));
    }

    /// The end reported once it is reached while playing.
    fn check_end(&self, position_ms: i64) {
        let duration = self.duration_ms.get();
        if self.playing.get() && duration > 0 && position_ms >= duration && !self.ended.get() {
            self.ended.set(true);
            self.base_ms.set(duration);
            self.playing.set(false);
            self.listener.on_ended();
        }
    }
}

/// A dark frame of `size`'s shape: a few pixels, each as wide as the shape asks.
fn placeholder((width, height): (i32, i32)) -> VideoFrame {
    let (w, h) = (16, 16);
    let aspect = if width > 0 && height > 0 { width as f32 / height as f32 } else { 1.0 };
    VideoFrame { width: w, height: h, rgba: [16, 16, 16, 255].repeat((w * h) as usize), pixel_aspect_ratio: aspect }
}

impl PlaybackSession for ClockedSession {
    fn play(&self) {
        if self.released.get() || self.playing.get() {
            return;
        }
        if self.ended.get() {
            // (played again from the end: from the start, as a player does)
            self.ended.set(false);
            self.base_ms.set(0);
        }
        self.anchor_ns.set(now_ns());
        self.playing.set(true);
    }

    fn pause(&self) {
        if self.playing.get() {
            self.anchor();
            self.playing.set(false);
            self.show_frame(self.base_ms.get());
        }
    }

    fn seek_to(&self, position_ms: i64) {
        let duration = self.duration_ms.get();
        let to = if duration > 0 { position_ms.clamp(0, duration) } else { position_ms.max(0) };
        self.base_ms.set(to);
        self.anchor_ns.set(now_ns());
        self.ended.set(false);
        self.show_frame(to);
        self.listener.on_seek_completed(to);
    }

    fn set_volume(&self, _: f32) {}

    fn set_rate(&self, rate: f32) {
        self.anchor();
        self.rate.set(rate.max(0.0));
    }

    fn select_track(&self, id: &str) {
        let mut tracks = self.tracks.borrow_mut();
        let Some(kind) = tracks.iter().find(|t| t.id == id).map(|t| t.r#type) else { return };
        for t in tracks.iter_mut().filter(|t| t.r#type == kind) {
            t.selected = t.id == id;
        }
        self.listener.on_tracks(tracks.clone());
    }

    fn clear_track_selection(&self, r#type: TrackType) {
        let mut tracks = self.tracks.borrow_mut();
        let mut first = true;
        for t in tracks.iter_mut().filter(|t| t.r#type == r#type) {
            // (the engine's own choice: the first picture and sound, no subtitles)
            t.selected = r#type != TrackType::TEXT && first;
            first = false;
        }
        self.listener.on_tracks(tracks.clone());
    }

    fn position_ms(&self) -> i64 {
        let at = self.now_ms();
        self.check_end(at);
        at
    }

    fn displayed_frame_ms(&self) -> Option<i64> {
        (!self.playing.get()).then(|| self.base_ms.get())
    }

    fn video_output(&self) -> Option<VideoOutput> {
        self.output.borrow().clone()
    }

    fn release(&self) {
        self.released.set(true);
        self.playing.set(false);
        if let Some(output) = self.output.borrow_mut().take() {
            output.clear();
        }
    }
}
