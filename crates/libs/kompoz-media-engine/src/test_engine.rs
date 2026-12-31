//! A scripted engine for tests (Nucleus's `FakeEngine` / `FakeSession`): deterministic, no media and no threads.
//! A test opens media through a state made over it ([`MediaPlaybackState::with_engine`](crate::MediaPlaybackState::with_engine)),
//! reads what each session was told ([`TestSession::commands`]: `play`, `pause`, `seek:5000`, `volume:1.0`, …,
//! written as Nucleus's tests write them) and drives what each reports by hand through its
//! [`listener`](TestSession::listener) — the order and the timing of the events are the test's, as a real engine's
//! are its threads'. Install it as the platform's engine with [`TestEngine::install`] for code that makes its own
//! state ([`create_media_playback_state`](crate::create_media_playback_state), a composable's
//! `remember_video_player_state`).

use crate::audio::AudioTap;
use crate::engine::{
    FrameDecoder, FrameLoader, GpuVideoFrame, MediaInfo, NativeVideoSurface, PlaybackEngine, PlaybackSession,
    SessionListener, VideoFrame, VideoOutput, set_playback_engine_factory,
};
use crate::types::{EqualizerBand, PlaybackStats, SeekMode, TrackType};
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

    /// Makes it this thread's own engine, before the platform's (each state made here from now on opens through it).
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
            crossfades: Cell::new(false),
            seeks_to_key_frames: Cell::new(false),
            stats: Cell::new(PlaybackStats::default()),
            output: self.frames.then(VideoOutput::new),
            skip_silence: RefCell::new(Vec::new()),
            effects: RefCell::new(Vec::new()),
            skips_silence: Cell::new(false),
            output_level_db: Cell::new(None),
            native: RefCell::new(Vec::new()),
            picture_in_picture: Cell::new(false),
            tap: RefCell::new(None),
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
    /// (stage 21) Whether it overlaps two items itself ([`PlaybackSession::set_crossfade`]).
    crossfades: Cell<bool>,
    seeks_to_key_frames: Cell<bool>,
    stats: Cell<PlaybackStats>,
    output: Option<VideoOutput>,
    // The audio settings, apart from the command log (told at every open: Nucleus's logs leave them out).
    skip_silence: RefCell<Vec<bool>>,
    effects: RefCell<Vec<(f32, Vec<EqualizerBand>)>>,
    skips_silence: Cell<bool>,
    output_level_db: Cell<Option<f32>>,
    /// (stage 18) The native surfaces it was told to show its video in, in order.
    native: RefCell<Vec<Option<NativeVideoSurface>>>,
    /// (stage 19) Whether it has a picture-in-picture of its own (opened and closed at once: told back as asked).
    picture_in_picture: Cell<bool>,
    /// (stage 20) The player's tap it was told of, what [`feed_audio`](Self::feed_audio) hands samples to.
    tap: RefCell<Option<Arc<AudioTap>>>,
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
    /// (stage 18) Reports it ready as every engine does a picture stored `stored_width` × `stored_height` and turned
    /// `quarter_turns` clockwise (a phone's portrait clip: its display matrix, its rotation tag): its size as shown,
    /// turned — what the surfaces lay it out by, a native layer's included.
    pub fn ready_turned(&self, duration_ms: i64, stored_width: i32, stored_height: i32, quarter_turns: i32) {
        let (w, h) = if quarter_turns & 1 == 1 { (stored_height, stored_width) } else { (stored_width, stored_height) };
        self.ready(duration_ms, w, h);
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
    /// (stage 21) Whether it says it overlaps two items itself (a crossfade told is recorded as
    /// `crossfade:<ms>:<curve>`; none isn't).
    pub fn set_crossfades(&self, crossfades: bool) {
        self.crossfades.set(crossfades);
    }
    pub fn set_seeks_to_key_frames(&self, key_frames: bool) {
        self.seeks_to_key_frames.set(key_frames);
    }
    pub fn set_stats(&self, stats: PlaybackStats) {
        self.stats.set(stats);
    }
    /// (stage 19) It has a picture-in-picture of its own: asked open or closed, recorded (`pip:true`) and told back.
    pub fn set_picture_in_picture_supported(&self, supported: bool) {
        self.picture_in_picture.set(supported);
    }
    /// Shows a frame of `width` × `height`, every pixel `rgba` (a session of [`TestEngine::with_video`]).
    pub fn publish_frame(&self, width: i32, height: i32, rgba: [u8; 4]) {
        self.publish_frame_of_pixels(width, height, rgba, 1.0);
    }

    /// Shows a frame of `width` × `height` pixels, each `pixel_aspect_ratio` times as wide as high (anamorphic
    /// video), every one `rgba` (a session of [`TestEngine::with_video`]).
    pub fn publish_frame_of_pixels(&self, width: i32, height: i32, rgba: [u8; 4], pixel_aspect_ratio: f32) {
        if let Some(output) = &self.output {
            let pixels = rgba.repeat((width * height) as usize);
            output.publish(VideoFrame { width, height, rgba: pixels, pixel_aspect_ratio });
        }
    }

    /// Shows a decoder's frame the renderer converts on the GPU (a session of [`TestEngine::with_video`]; every
    /// platform engine's way).
    pub fn publish_video_frame(&self, frame: GpuVideoFrame) {
        if let Some(output) = &self.output {
            output.publish_video(std::sync::Arc::new(frame));
        }
    }

    /// Each `set_skip_silence` it was told, in order.
    pub fn skip_silence_calls(&self) -> Vec<bool> {
        self.skip_silence.borrow().clone()
    }
    /// Each `set_audio_effects` it was told (loudness, bands), in order.
    pub fn audio_effects_calls(&self) -> Vec<(f32, Vec<EqualizerBand>)> {
        self.effects.borrow().clone()
    }
    /// Whether it says it skips silences.
    pub fn set_skips_silence(&self, skips: bool) {
        self.skips_silence.set(skips);
    }
    /// The output level it measures (none: it can't).
    pub fn set_output_level_db(&self, level: Option<f32>) {
        self.output_level_db.set(level);
    }

    /// (stage 20) Hands interleaved samples to the player's tap, as an engine does with what it decodes: the first
    /// frame heard when the position is `start_us`. False when it wasn't told of a tap.
    pub fn feed_audio(&self, start_us: i64, rate: u32, channels: usize, samples: &[f32]) -> bool {
        let Some(tap) = self.tap.borrow().clone() else { return false };
        tap.feed_f32(start_us, rate, channels, samples);
        true
    }

    /// (stage 18) The native surfaces it was told to show its video in (none: taken away), in order.
    pub fn native_surfaces(&self) -> Vec<Option<NativeVideoSurface>> {
        self.native.borrow().clone()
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
    fn set_preferred_audio_device(&self, device: Option<&kompoz_audio::AudioDeviceInfo>) -> bool {
        self.record(format!("audioDevice:{}", device.map_or("default".to_string(), |d| d.output_address())));
        true
    }
    fn set_rate(&self, rate: f32) {
        self.record(format!("rate:{}", kotlin_float(rate)));
    }
    fn set_skip_silence(&self, skip: bool) {
        if self.released.get() {
            self.misused.set(true);
        }
        self.skip_silence.borrow_mut().push(skip);
    }
    fn skips_silence(&self) -> bool {
        self.skips_silence.get()
    }
    fn set_audio_effects(&self, loudness_gain_db: f32, bands: &[EqualizerBand]) {
        if self.released.get() {
            self.misused.set(true);
        }
        self.effects.borrow_mut().push((loudness_gain_db, bands.to_vec()));
    }
    fn output_level_db(&self) -> Option<f32> {
        self.output_level_db.get()
    }
    fn set_audio_tap(&self, tap: Arc<AudioTap>) -> bool {
        *self.tap.borrow_mut() = Some(tap);
        true
    }
    fn loops_natively(&self) -> bool {
        self.loops_natively.get()
    }
    fn picture_in_picture_supported(&self) -> bool {
        self.picture_in_picture.get()
    }
    fn set_picture_in_picture(&self, active: bool) {
        self.record(format!("pip:{active}"));
        self.listener.on_picture_in_picture(active);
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
    fn set_crossfade(&self, crossfade: Option<crate::MediaCrossfade>) -> bool {
        match crossfade {
            Some(c) => {
                self.record(format!("crossfade:{}:{:?}", c.duration_ms, c.curve));
                self.crossfades.get()
            }
            None => true,
        }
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
    fn set_native_surface(&self, surface: Option<NativeVideoSurface>) -> bool {
        if self.released.get() {
            self.misused.set(true);
        }
        self.native.borrow_mut().push(surface);
        true
    }
    fn release(&self) {
        self.released.set(true);
        if let Some(output) = &self.output {
            output.clear();
        }
    }
}

/// The sample rate of [`tone_and_silence_wav`].
pub const TONE_WAV_RATE: u32 = 22_050;
/// The level of [`tone_and_silence_wav`]'s tone, in dBFS RMS (an amplitude of 0.25).
pub const TONE_WAV_LEVEL_DB: f32 = -15.05;

/// A WAV file's bytes for the audio effects' and the silences' checks on real engines (16-bit mono PCM at
/// [`TONE_WAV_RATE`]: every platform's engine plays it): 4 s of a 440 Hz tone at [`TONE_WAV_LEVEL_DB`], 3 s of digital
/// silence, 1 s of the tone again — 8 s in all.
pub fn tone_and_silence_wav() -> Vec<u8> {
    let rate = TONE_WAV_RATE;
    let tone = |seconds: f64| {
        (0..(seconds * rate as f64) as usize)
            .map(move |i| (0.25 * 32767.0 * (2.0 * std::f64::consts::PI * 440.0 * i as f64 / rate as f64).sin()) as i16)
    };
    let samples: Vec<i16> = tone(4.0).chain(std::iter::repeat_n(0, 3 * rate as usize)).chain(tone(1.0)).collect();
    let data_len = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // one channel
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&(rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

/// A frame decoder for tests: every frame `width` × `height` of one color, the position in its red (a key frame
/// each second: [`SeekMode::CLOSEST_SYNC`] gives the nearest whole second's).
pub fn solid_frame_decoder(width: i32, height: i32) -> FrameDecoder {
    Arc::new(move |_, position_ms, mode, _| {
        let position_ms =
            if mode == SeekMode::CLOSEST_SYNC { (position_ms + 500).div_euclid(1000) * 1000 } else { position_ms };
        let red = (position_ms / 100).clamp(0, 255) as u8;
        Some(VideoFrame::new(width, height, [red, 0, 0, 255].repeat((width * height) as usize)))
    })
}
