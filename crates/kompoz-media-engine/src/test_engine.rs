//! A scripted engine for tests (Nucleus's `FakeEngine` / `FakeSession`): deterministic, no media and no threads.
//! A test opens media through a state made over it ([`MediaPlaybackState::with_engine`](crate::MediaPlaybackState::with_engine)),
//! reads what each session was told ([`TestSession::commands`]: `play`, `pause`, `seek:5000`, `volume:1.0`, …,
//! written as Nucleus's tests write them) and drives what each reports by hand through its
//! [`listener`](TestSession::listener) — the order and the timing of the events are the test's, as a real engine's
//! are its threads'. Install it as the platform's engine with [`TestEngine::install`] for code that makes its own
//! state ([`create_media_playback_state`](crate::create_media_playback_state), a composable's
//! `remember_video_player_state`).

use crate::engine::{
    ExternalFrame, FrameDecoder, FrameLoader, MediaInfo, PlaybackEngine, PlaybackSession, SessionListener, VideoFrame,
    VideoOutput, set_playback_engine_factory,
};
use crate::types::{PlaybackStats, SeekMode, TrackType};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::sync::Arc;

/// The scripted engine: every session it opened, in order.
#[derive(Default)]
pub struct TestEngine {
    sessions: RefCell<Vec<Rc<TestSession>>>,
    assets: BTreeMap<String, String>,
    panic_on_open: RefCell<Option<String>>,
    cache_cleared: Cell<i32>,
    frames: bool,
    decoder: RefCell<Option<FrameDecoder>>,
    loader: RefCell<Option<FrameLoader>>,
}

impl TestEngine {
    pub fn new() -> Rc<TestEngine> {
        Rc::new(TestEngine::default())
    }

    /// One whose bundled assets are `assets` (file name → URI).
    pub fn with_assets(assets: &[(&str, &str)]) -> Rc<TestEngine> {
        Rc::new(TestEngine {
            assets: assets.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            ..TestEngine::default()
        })
    }

    /// One whose sessions have a [`VideoOutput`] (what a surface draws: the test publishes their frames).
    pub fn with_video() -> Rc<TestEngine> {
        Rc::new(TestEngine { frames: true, ..TestEngine::default() })
    }

    /// Makes it the platform's engine on this thread (each state made from now on opens through it).
    pub fn install(self: &Rc<Self>) {
        let engine = self.clone();
        set_playback_engine_factory(Some(Rc::new(move |_| engine.clone() as Rc<dyn PlaybackEngine>)));
    }

    /// The sessions opened, in order.
    pub fn sessions(&self) -> Vec<Rc<TestSession>> {
        self.sessions.borrow().clone()
    }

    /// The session opened last.
    ///
    /// # Panics
    /// When none was opened.
    pub fn last(&self) -> Rc<TestSession> {
        self.sessions.borrow().last().cloned().expect("no session was opened")
    }

    /// The next opens panic with `message` (none: they don't): an engine failing where it mustn't.
    pub fn panic_on_open(&self, message: Option<&str>) {
        *self.panic_on_open.borrow_mut() = message.map(str::to_string);
    }

    /// How many times its cache was cleared.
    pub fn cache_cleared(&self) -> i32 {
        self.cache_cleared.get()
    }

    /// Decodes thumbnails with `decoder`.
    pub fn set_frame_decoder(&self, decoder: Option<FrameDecoder>) {
        *self.decoder.borrow_mut() = decoder;
    }

    /// Decodes thumbnails asynchronously with `loader` (as the web's engine), ahead of a decoder.
    pub fn set_frame_loader(&self, loader: Option<FrameLoader>) {
        *self.loader.borrow_mut() = loader;
    }
}

impl PlaybackEngine for TestEngine {
    fn open(
        &self,
        uri: &str,
        listener: SessionListener,
        headers: &BTreeMap<String, String>,
    ) -> Rc<dyn PlaybackSession> {
        if let Some(message) = self.panic_on_open.borrow().clone() {
            panic!("{message}");
        }
        let session = Rc::new(TestSession {
            uri: uri.to_string(),
            headers: headers.clone(),
            listener,
            commands: RefCell::new(Vec::new()),
            released: Cell::new(false),
            misused: Cell::new(false),
            position_ms: Cell::new(0),
            seekable_ms: RefCell::new(None),
            displayed_frame_ms: Cell::new(None),
            loops_natively: Cell::new(false),
            queues_next: Cell::new(false),
            seeks_to_key_frames: Cell::new(false),
            stats: Cell::new(PlaybackStats::default()),
            output: self.frames.then(VideoOutput::new),
        });
        self.sessions.borrow_mut().push(session.clone());
        session
    }

    fn asset_uri(&self, file_name: &str) -> Option<String> {
        self.assets.get(file_name).cloned()
    }

    fn clear_cache(&self) {
        self.cache_cleared.set(self.cache_cleared.get() + 1);
    }

    fn frame_decoder(&self) -> Option<FrameDecoder> {
        self.decoder.borrow().clone()
    }

    fn frame_loader(&self) -> Option<FrameLoader> {
        self.loader.borrow().clone()
    }
}

/// A scripted session: what it was told, and what the test makes it report.
pub struct TestSession {
    uri: String,
    headers: BTreeMap<String, String>,
    listener: SessionListener,
    commands: RefCell<Vec<String>>,
    released: Cell<bool>,
    misused: Cell<bool>,
    position_ms: Cell<i64>,
    seekable_ms: RefCell<Option<RangeInclusive<i64>>>,
    displayed_frame_ms: Cell<Option<i64>>,
    loops_natively: Cell<bool>,
    queues_next: Cell<bool>,
    seeks_to_key_frames: Cell<bool>,
    stats: Cell<PlaybackStats>,
    output: Option<VideoOutput>,
}

/// A float as Kotlin writes it (`1.0`, `0.25`): what Nucleus's command logs read.
fn kotlin_float(v: f32) -> String {
    if v.fract() == 0.0 && v.is_finite() { format!("{v:.1}") } else { format!("{v}") }
}

impl TestSession {
    /// The URI it opened.
    pub fn uri(&self) -> String {
        self.uri.clone()
    }
    /// The headers it was given.
    pub fn headers(&self) -> BTreeMap<String, String> {
        self.headers.clone()
    }
    /// Where it reports: what the test calls to make it report.
    pub fn listener(&self) -> SessionListener {
        self.listener.clone()
    }
    /// What it was told, in order.
    pub fn commands(&self) -> Vec<String> {
        self.commands.borrow().clone()
    }
    /// Whether it was released.
    pub fn released(&self) -> bool {
        self.released.get()
    }
    /// Reports it ready: a media of `duration_ms`, `width` × `height`, `video/avc`.
    pub fn ready(&self, duration_ms: i64, width: i32, height: i32) {
        let info = MediaInfo { mime_type: Some("video/avc".into()), ..MediaInfo::new(duration_ms, width, height) };
        self.listener.on_ready(info);
    }
    /// Reports it ready as Nucleus's `ready()` does by default: 10 s, 320 × 240.
    pub fn ready_default(&self) {
        self.ready(10_000, 320, 240);
    }
    pub fn set_position_ms(&self, position_ms: i64) {
        self.position_ms.set(position_ms);
    }
    pub fn set_seekable_ms(&self, window: Option<RangeInclusive<i64>>) {
        *self.seekable_ms.borrow_mut() = window;
    }
    pub fn set_displayed_frame_ms(&self, frame: Option<i64>) {
        self.displayed_frame_ms.set(frame);
    }
    pub fn set_loops_natively(&self, loops: bool) {
        self.loops_natively.set(loops);
    }
    pub fn set_queues_next(&self, queues: bool) {
        self.queues_next.set(queues);
    }
    pub fn set_seeks_to_key_frames(&self, key_frames: bool) {
        self.seeks_to_key_frames.set(key_frames);
    }
    pub fn set_stats(&self, stats: PlaybackStats) {
        self.stats.set(stats);
    }
    /// Shows a frame of `width` × `height`, every pixel `rgba` (a session of [`TestEngine::with_video`]).
    pub fn publish_frame(&self, width: i32, height: i32, rgba: [u8; 4]) {
        if let Some(output) = &self.output {
            let pixels = rgba.repeat((width * height) as usize);
            output.publish(VideoFrame { width, height, rgba: pixels });
        }
    }

    /// Shows a frame the renderer copies from the page's `source` (a session of [`TestEngine::with_video`]; the
    /// web's way).
    pub fn publish_external_frame(&self, width: i32, height: i32, source: u32) {
        if let Some(output) = &self.output {
            output.publish_external(ExternalFrame { width, height, source });
        }
    }

    /// Whether it was told something after its release (what the contract forbids; Nucleus's FakeSession throws).
    pub fn used_after_release(&self) -> bool {
        self.misused.get()
    }

    fn record(&self, command: String) {
        if self.released.get() {
            self.misused.set(true);
            eprintln!("kompoz: media test engine: {command} after release");
        }
        self.commands.borrow_mut().push(command);
    }
}

impl PlaybackSession for TestSession {
    fn play(&self) {
        self.record("play".into());
    }
    fn pause(&self) {
        self.record("pause".into());
    }
    fn seek_to(&self, position_ms: i64) {
        self.record(format!("seek:{position_ms}"));
    }
    fn set_seek_mode(&self, mode: SeekMode) {
        // (recorded only when it isn't the default, as Nucleus's FakeSession records nothing for it: its logs stay
        // those of Nucleus's tests)
        if mode != SeekMode::EXACT {
            self.record(format!("seekMode:{mode:?}"));
        }
    }
    fn seeks_to_key_frames(&self) -> bool {
        self.seeks_to_key_frames.get()
    }
    fn set_volume(&self, volume: f32) {
        self.record(format!("volume:{}", kotlin_float(volume)));
    }
    fn set_rate(&self, rate: f32) {
        self.record(format!("rate:{}", kotlin_float(rate)));
    }
    fn loops_natively(&self) -> bool {
        self.loops_natively.get()
    }
    fn set_looping(&self, looping: bool) {
        self.record(format!("looping:{looping}"));
    }
    fn queues_next(&self) -> bool {
        self.queues_next.get()
    }
    fn queue_next(&self, uri: &str) {
        self.record(format!("queue:{uri}"));
    }
    fn clear_next(&self) {
        self.record("clearNext".into());
    }
    fn select_track(&self, id: &str) {
        self.record(format!("select:{id}"));
    }
    fn clear_track_selection(&self, r#type: TrackType) {
        self.record(format!("clear:{type:?}"));
    }
    fn position_ms(&self) -> i64 {
        self.position_ms.get()
    }
    fn seekable_ms(&self) -> Option<RangeInclusive<i64>> {
        self.seekable_ms.borrow().clone()
    }
    fn displayed_frame_ms(&self) -> Option<i64> {
        self.displayed_frame_ms.get()
    }
    fn stats(&self) -> PlaybackStats {
        self.stats.get()
    }
    fn video_output(&self) -> Option<VideoOutput> {
        self.output.clone()
    }
    fn release(&self) {
        self.released.set(true);
        if let Some(output) = &self.output {
            output.clear();
        }
    }
}

/// A frame decoder for tests: every frame `width` × `height` of one color, the position in its red.
pub fn solid_frame_decoder(width: i32, height: i32) -> FrameDecoder {
    Arc::new(move |_, position_ms, _| {
        let red = (position_ms / 100).clamp(0, 255) as u8;
        Some(VideoFrame { width, height, rgba: [red, 0, 0, 255].repeat((width * height) as usize) })
    })
}
