//! (stage 20) Media3's `CompositionPlayer`: a [`Composition`] played as it will be exported — every video sequence a
//! layer, placed and composited, the transitions, the items' and the composition's effects, every sequence's sound
//! mixed with its gains and fades — by the export's own pipeline (the platform's decoders, KompozR's GPU renderer),
//! shown by the video player's [`VideoPlayerSurface`](kompoz_media_player::VideoPlayerSurface): a
//! `CompositionPlayer` is a [`VideoPlayerState`].
//!
//! ```ignore
//! let player = remember_composition_player(|| CompositionPlayer::Builder().set_max_height(720).set_frame_rate(30.0));
//! player.set_composition(composition.clone());     // again at each edit: the position and the decoders kept
//! player.play();
//! VideoPlayerSurface(Rc::new(player.clone()), modifier = Modifier.fill_max_width().aspect_ratio(player.aspect_ratio()));
//! ```
//!
//! - `set_composition` again with an edited composition keeps the position and every decoder of the items that are
//!   the same media and clipping (their effects, speed, volume, placement or transitions changed: no decoder
//!   reopened; a colour slider's drag draws the paused frame again), mixes the sound again from the position where
//!   it changed, and tells the state a new length (Media3's `setComposition` prepares anew).
//! - Paused, the last composited frame stays shown; a seek draws the frame there. Scrubbing
//!   ([`set_scrubbing_mode_enabled`](CompositionPlayer::set_scrubbing_mode_enabled), or the state's seek mode
//!   `SeekMode::CLOSEST_SYNC`): each seek shows the key frame at or before its time; its end, the exact frame.
//! - The pictures are drawn at most [`set_max_height`](CompositionPlayerBuilder::set_max_height) high (720 by
//!   default) at [`set_frame_rate`](CompositionPlayerBuilder::set_frame_rate) (30 by default, 15 on weak devices),
//!   always SDR (HDR video tone mapped; the export keeps HDR). A picture late is dropped: counted in
//!   [`stats`](VideoPlayerState::stats) and told by
//!   [`CompositionPlayerListener::on_dropped_video_frames`] (the device can't keep up).
//! - A media (an upper layer's) whose decoder can't be opened is left out — its item shows nothing and is silent —,
//!   told by [`CompositionPlayerListener::on_media_left_out`]; the preview goes on.
//!
//! Android and Linux (and every platform with an export backend: Windows, macOS) the same way, through
//! kompoz-media-engine's `ExportPlatform` decoders: MediaCodec, GStreamer, Media Foundation, AVFoundation.

use crate::composition::Composition;
use crate::pipeline::{RendererFactory, gpu_renderer};
use crate::preview::Preview;
use crate::transformer::ExportException;
use kompoz_coroutines::{CoroutineScope, Dispatcher};
use kompoz_graphics::Color;
use kompoz_media_engine::engine::{
    MediaInfo, PlaybackEngine, PlaybackSession, SessionErrorKind, SessionListener, VideoOutput,
};
use kompoz_media_engine::export::{ExportPlatform, export_platform};
use kompoz_media_engine::software_video::sound::{
    MediaClock, SoundDevice, SoundDeviceOpener, SoundFeed, SoundFormat, open_sound_device,
};
use kompoz_media_engine::{
    InitialPlayerState, MediaPlaybackState, PlaybackStats, RepeatMode, SeekMode, VideoMetadata, VideoPlayerError,
};
use kompoz_media_player::{DefaultVideoPlayerState, SubtitleTrack, VideoPlayerState};
use kompoz_runtime::{DisposableEffect, SnapshotStateList, kompozable, on_dispose, remember};
use kompoz_text::TextStyle;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::task::Waker;
use std::time::{Duration, Instant};

/// The URI a composition player's state opens: its composition.
const COMPOSITION_URI: &str = "kompoz-composition:";

/// What a [`CompositionPlayer`] tells the app (on the UI thread). KompozR's (Media3 tells the dropped frames through
/// an `AnalyticsListener`, the errors through `Player.Listener`).
///
/// Kotlin: `CompositionPlayer.Listener`
pub trait CompositionPlayerListener {
    /// Pictures were dropped (drawn too late for their time: the device can't keep up — a lower frame rate, fewer
    /// layers): `dropped_frames` over the last `elapsed_ms` (told about each second while it drops, and as it
    /// pauses or ends).
    ///
    /// Kotlin: `onDroppedVideoFrames(droppedFrames: Int, elapsedMs: Long)`
    fn on_dropped_video_frames(&self, dropped_frames: i32, elapsed_ms: i64) {
        let _ = (dropped_frames, elapsed_ms);
    }
    /// A media of the composition couldn't be opened (its file gone, its decoder refused: a device out of hardware
    /// decoders) and is left out — its items show nothing and are silent —; the preview goes on.
    ///
    /// Kotlin: `onMediaLeftOut(uri: String, message: String)`
    fn on_media_left_out(&self, uri: &str, message: &str) {
        let _ = (uri, message);
    }
    /// A composition set couldn't be previewed (its timeline wrong: two items overlapping without a transition), or
    /// the preview failed: the composition before it is kept (none: the state's error says it too).
    ///
    /// Kotlin: `onPlayerError(error: ExportException)`
    fn on_player_error(&self, error: &ExportException) {
        let _ = error;
    }
}

/// What the preview's thread tells the UI thread.
enum Told {
    Dropped(i32, i64),
    LeftOut(String, String),
    Error(ExportException),
}

#[derive(Default)]
struct InboxSlot {
    told: VecDeque<Told>,
    waker: Option<Waker>,
}

/// The preview thread's messages for the player's listeners.
#[derive(Default)]
struct Inbox(Mutex<InboxSlot>);

impl Inbox {
    fn tell(&self, told: Told) {
        let waker = {
            let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
            s.told.push_back(told);
            s.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }
}

/// What the preview's thread is asked.
enum Command {
    SetComposition(Composition),
    Play,
    Pause,
    Seek(i64),
    KeyFrames(bool),
    Volume(f32),
    Redraw,
    Release,
}

/// Between a session (the UI thread) and its preview thread.
struct Control {
    commands: Mutex<VecDeque<Command>>,
    wake: Condvar,
    position_us: AtomicI64,
    rendered: AtomicI64,
    dropped: AtomicI64,
    released: AtomicBool,
    output: VideoOutput,
}

impl Control {
    fn send(&self, command: Command) {
        self.commands.lock().unwrap_or_else(|e| e.into_inner()).push_back(command);
        self.wake.notify_all();
    }
}

/// What a player's preview runs with.
#[derive(Clone)]
struct Config {
    platform: Option<Arc<dyn ExportPlatform>>,
    renderer: RendererFactory,
    sound: Option<SoundDeviceOpener>,
    max_height: i32,
    frame_rate: f32,
}

/// The player's own engine: its state's one source, the composition.
struct CompositionEngine {
    config: Config,
    composition: Rc<RefCell<Option<Composition>>>,
    session: Rc<RefCell<Option<Arc<Control>>>>,
    inbox: Arc<Inbox>,
}

impl PlaybackEngine for CompositionEngine {
    fn open(&self, uri: &str, listener: SessionListener, _: &BTreeMap<String, String>) -> Rc<dyn PlaybackSession> {
        let failed = |why: &str| {
            listener.on_error(SessionErrorKind::Source, why);
            Rc::new(kompoz_media_engine::engine::FailedSession) as Rc<dyn PlaybackSession>
        };
        if uri != COMPOSITION_URI {
            return failed("a CompositionPlayer plays the composition it is given (set_composition), not a URI");
        }
        let Some(composition) = self.composition.borrow().clone() else {
            return failed("no composition set (set_composition)");
        };
        let Some(platform) = self.config.platform.clone().or_else(export_platform) else {
            return failed("this platform has no media export to preview with (`Transformer::is_supported()`)");
        };
        let control = Arc::new(Control {
            commands: Mutex::new(VecDeque::from([Command::SetComposition(composition)])),
            wake: Condvar::new(),
            position_us: AtomicI64::new(0),
            rendered: AtomicI64::new(0),
            dropped: AtomicI64::new(0),
            released: AtomicBool::new(false),
            output: VideoOutput::new(),
        });
        let config = self.config.clone();
        let (ctl, inbox, told) = (control.clone(), self.inbox.clone(), listener.clone());
        let thread = std::thread::Builder::new().name("kompoz-composition-player".into()).spawn(move || {
            let preview = Preview::new(platform, config.renderer.clone(), config.max_height);
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                Worker::new(ctl.clone(), preview, &config, told.clone(), inbox).run()
            }));
            if outcome.is_err() && !ctl.released.load(Ordering::Relaxed) {
                told.on_error(SessionErrorKind::Unknown, "the composition player's preview panicked");
            }
        });
        let thread = match thread {
            Ok(t) => t,
            Err(e) => return failed(&format!("no preview thread: {e}")),
        };
        *self.session.borrow_mut() = Some(control.clone());
        Rc::new(CompositionSession { control, thread: RefCell::new(Some(thread)), key_frames: Cell::new(false) })
    }
}

/// The composition's session: commands to its preview thread.
struct CompositionSession {
    control: Arc<Control>,
    thread: RefCell<Option<std::thread::JoinHandle<()>>>,
    key_frames: Cell<bool>,
}

impl PlaybackSession for CompositionSession {
    fn play(&self) {
        self.control.send(Command::Play);
    }
    fn pause(&self) {
        self.control.send(Command::Pause);
    }
    fn seek_to(&self, position_ms: i64) {
        self.control.send(Command::Seek(position_ms));
    }
    fn set_seek_mode(&self, mode: SeekMode) {
        let key_frames = mode == SeekMode::CLOSEST_SYNC;
        if self.key_frames.replace(key_frames) != key_frames {
            self.control.send(Command::KeyFrames(key_frames));
        }
    }
    fn seeks_to_key_frames(&self) -> bool {
        true
    }
    fn set_volume(&self, volume: f32) {
        self.control.send(Command::Volume(volume));
    }
    fn set_rate(&self, _rate: f32) {}
    fn position_ms(&self) -> i64 {
        self.control.position_us.load(Ordering::Relaxed) / 1000
    }
    fn displayed_frame_ms(&self) -> Option<i64> {
        Some(self.position_ms())
    }
    fn stats(&self) -> PlaybackStats {
        PlaybackStats {
            rendered_frames: self.control.rendered.load(Ordering::Relaxed),
            dropped_frames: self.control.dropped.load(Ordering::Relaxed),
            buffered_ahead_ms: 0,
        }
    }
    fn video_output(&self) -> Option<VideoOutput> {
        Some(self.control.output.clone())
    }
    fn release(&self) {
        if self.control.released.swap(true, Ordering::Relaxed) {
            return;
        }
        self.control.send(Command::Release);
        if let Some(t) = self.thread.borrow_mut().take() {
            let _ = t.join();
        }
        self.control.output.clear();
    }
}

/// The sound being played: its feed and device.
struct Sound {
    format: SoundFormat,
    feed: Arc<SoundFeed>,
    device: Box<dyn SoundDevice>,
    /// The media time of the next sample written.
    written_us: i64,
}

/// The preview's thread: commands taken, pictures drawn on the clock, sound written ahead.
struct Worker {
    ctl: Arc<Control>,
    preview: Preview,
    listener: SessionListener,
    inbox: Arc<Inbox>,
    sound_opener: Option<SoundDeviceOpener>,
    tick_us: f64,
    clock: MediaClock,
    sound: Option<Sound>,
    ready: bool,
    playing: bool,
    position_us: i64,
    last_tick: Option<i64>,
    volume: f32,
    /// Pictures dropped since `since`, not told yet.
    dropped: (i32, Instant),
}

impl Worker {
    fn new(
        ctl: Arc<Control>,
        preview: Preview,
        config: &Config,
        listener: SessionListener,
        inbox: Arc<Inbox>,
    ) -> Worker {
        Worker {
            ctl,
            preview,
            listener,
            inbox,
            sound_opener: config.sound.clone(),
            tick_us: 1_000_000.0 / config.frame_rate.clamp(1.0, 60.0) as f64,
            clock: MediaClock::new(),
            sound: None,
            ready: false,
            playing: false,
            position_us: 0,
            last_tick: None,
            volume: 1.0,
            dropped: (0, Instant::now()),
        }
    }

    fn run(mut self) {
        loop {
            let command = {
                let mut q = self.ctl.commands.lock().unwrap_or_else(|e| e.into_inner());
                if q.is_empty() {
                    q = match self.playing {
                        // (woken by a command, or at the next picture's time)
                        true => {
                            let t = self.clock.position_us();
                            let next = ((t as f64 / self.tick_us).floor() + 1.0) * self.tick_us;
                            let wait = Duration::from_micros(((next - t as f64).max(1000.0)) as u64).min(
                                // (the sound written ahead before it runs out)
                                Duration::from_millis(40),
                            );
                            self.ctl.wake.wait_timeout(q, wait).unwrap_or_else(|e| e.into_inner()).0
                        }
                        false => self.ctl.wake.wait(q).unwrap_or_else(|e| e.into_inner()),
                    };
                }
                q.pop_front()
            };
            match command {
                Some(Command::Release) => break,
                Some(c) => {
                    if let Err(e) = self.handle(c) {
                        self.fail(e);
                        if !self.ready {
                            break;
                        }
                    }
                }
                None => {}
            }
            if self.playing
                && let Err(e) = self.tick()
            {
                self.fail(e);
            }
        }
        self.tell_dropped();
        if let Some(s) = self.sound.as_mut() {
            s.device.set_running(false);
        }
    }

    fn fail(&mut self, e: ExportException) {
        if self.ready {
            // (a preview going: the state hears of it and releases it)
            let kind = match e.error_code {
                ExportException::ERROR_CODE_DECODING_FAILED | ExportException::ERROR_CODE_DECODER_INIT_FAILED => {
                    SessionErrorKind::Codec
                }
                _ => SessionErrorKind::Unknown,
            };
            self.playing = false;
            self.listener.on_error(kind, e.message.clone());
        } else {
            self.listener.on_error(SessionErrorKind::Source, e.message.clone());
        }
        self.inbox.tell(Told::Error(e));
    }

    /// The position now: the clock's while playing.
    fn now_us(&self) -> i64 {
        let total = self.preview.duration_us();
        match self.playing {
            true => self.clock.position_us().clamp(0, total),
            false => self.position_us,
        }
    }

    fn handle(&mut self, command: Command) -> Result<(), ExportException> {
        match command {
            Command::SetComposition(c) => {
                let at = self.now_us();
                let set = self.preview.set_composition(c, at);
                self.tell_left_out();
                let change = match set {
                    Ok(change) => change,
                    Err(e) if self.ready => {
                        // (the composition before it kept)
                        self.inbox.tell(Told::Error(e));
                        return Ok(());
                    }
                    Err(e) => return Err(e),
                };
                let total = self.preview.duration_us();
                let at = at.min(total);
                self.position_us = at;
                self.clock.set_end_us(Some(total));
                self.sound_for(at, change.sound);
                let info = self.info();
                match self.ready {
                    false => {
                        self.ready = true;
                        self.listener.on_ready(info);
                    }
                    true if change.info => self.listener.on_media_info_changed(info),
                    true => {}
                }
                if !self.playing {
                    self.show(at)?;
                }
            }
            Command::Play => {
                if self.ready && !self.playing {
                    let at = match self.position_us >= self.preview.duration_us() {
                        true => 0,
                        false => self.position_us,
                    };
                    if at != self.position_us {
                        self.seek(at)?;
                    }
                    self.playing = true;
                    self.last_tick = None;
                    self.dropped = (0, Instant::now());
                    self.clock.set_position_us(at);
                    self.clock.set_playing(true);
                    self.fill_sound()?;
                    if let Some(s) = self.sound.as_mut() {
                        s.device.set_running(true);
                    }
                }
            }
            Command::Pause => {
                if self.playing {
                    self.position_us = self.now_us();
                    self.stop_clock();
                    self.tell_dropped();
                    // (the frame kept showing the position's: what an edit then draws again)
                    self.show(self.position_us)?;
                }
            }
            Command::Seek(ms) => {
                let at = (ms * 1000).clamp(0, self.preview.duration_us());
                self.seek(at)?;
                self.listener.on_seek_completed(ms.max(0));
            }
            Command::KeyFrames(on) => {
                self.preview.set_key_frames(on);
                if !on && !self.playing {
                    // (the scrub's end: the exact frame)
                    self.preview.release_layers();
                    self.show(self.position_us)?;
                }
            }
            Command::Volume(v) => self.volume = v.clamp(0.0, 1.0),
            Command::Redraw => {
                if !self.playing {
                    self.show(self.position_us)?;
                }
            }
            Command::Release => {}
        }
        self.ctl.position_us.store(self.now_us(), Ordering::Relaxed);
        Ok(())
    }

    fn info(&self) -> MediaInfo {
        let (w, h) = self.preview.video_size();
        let mut info = MediaInfo::new(self.preview.duration_us() / 1000, w, h);
        info.has_audio = self.preview.has_audio();
        info.frame_rate = Some((1_000_000.0 / self.tick_us) as f32);
        info.audio_channels = self.preview.sound_format().map(|f| f.1 as i32);
        info.audio_sample_rate = self.preview.sound_format().map(|f| f.0 as i32);
        info.mime_type = Some("video/mp4".into());
        info
    }

    fn stop_clock(&mut self) {
        self.playing = false;
        self.clock.set_playing(false);
        self.clock.set_position_us(self.position_us);
        if let Some(s) = self.sound.as_mut() {
            s.device.set_running(false);
        }
    }

    /// To `at`: the picture there drawn, the sound from there.
    fn seek(&mut self, at: i64) -> Result<(), ExportException> {
        self.position_us = at;
        self.preview.release_layers();
        self.preview.seek_sound(at)?;
        if let Some(s) = self.sound.as_mut() {
            s.feed.flush(at);
            s.device.flush();
            s.written_us = at;
        }
        self.clock.set_position_us(at);
        self.last_tick = None;
        self.show(at)?;
        if self.playing {
            self.fill_sound()?;
        }
        Ok(())
    }

    /// The sound device for the composition's sound (opened anew where its format changed), its sound from `at` where
    /// it changed (`changed`) or is new.
    fn sound_for(&mut self, at: i64, changed: bool) {
        let format = self.preview.sound_format().map(|(rate, channels)| SoundFormat { rate, channels });
        if self.sound.as_ref().map(|s| s.format) != format {
            if let Some(mut s) = self.sound.take() {
                s.device.set_running(false);
            }
            self.clock.set_feed(None);
            if let Some(format) = format {
                let feed = SoundFeed::new(format, 500);
                let mut device = open_sound_device(format, &feed, self.sound_opener.as_ref());
                feed.flush(at);
                if self.playing {
                    device.set_running(true);
                }
                self.clock.set_feed(Some(feed.clone()));
                self.sound = Some(Sound { format, feed, device, written_us: at });
            }
            return;
        }
        if changed && let Some(s) = self.sound.as_mut() {
            // (what was written ahead was the composition before: dropped, the clock kept where it is heard)
            s.feed.flush(at);
            s.device.flush();
            s.written_us = at;
        }
    }

    /// The sound written about 300 ms ahead of what is heard.
    fn fill_sound(&mut self) -> Result<(), ExportException> {
        let Some(s) = self.sound.as_mut() else { return Ok(()) };
        let (rate, channels) = (s.format.rate as usize, s.format.channels);
        let device_channels = s.feed.format().channels;
        let step = rate / 50;
        while s.feed.queued_frames() + step < rate * 3 / 10 {
            let Some(mut samples) = self.preview.pull_sound(step)? else { break };
            if self.volume < 1.0 {
                samples.iter_mut().for_each(|v| *v *= self.volume);
            }
            if device_channels != channels && device_channels == 1 {
                samples = samples.chunks_exact(channels).map(|f| f.iter().sum::<f32>() / channels as f32).collect();
            }
            s.feed.write(&samples, s.written_us, 1_000_000.0 / rate as f64);
            s.written_us += (step as i64) * 1_000_000 / rate as i64;
        }
        s.device.service();
        Ok(())
    }

    /// While playing: the sound kept ahead, the picture of the clock's tick drawn (those it skipped dropped), the end.
    fn tick(&mut self) -> Result<(), ExportException> {
        self.fill_sound()?;
        let total = self.preview.duration_us();
        let t = self.clock.position_us();
        if t >= total {
            self.position_us = total;
            self.stop_clock();
            self.tell_dropped();
            self.ctl.position_us.store(total, Ordering::Relaxed);
            self.listener.on_ended();
            return Ok(());
        }
        let tick = (t.max(0) as f64 / self.tick_us).floor() as i64;
        if self.last_tick != Some(tick) {
            if let Some(last) = self.last_tick
                && tick > last + 1
            {
                let skipped = tick - last - 1;
                self.ctl.dropped.fetch_add(skipped, Ordering::Relaxed);
                self.dropped.0 += skipped as i32;
            }
            self.last_tick = Some(tick);
            self.show((tick as f64 * self.tick_us).round() as i64)?;
        }
        self.position_us = t;
        self.ctl.position_us.store(t, Ordering::Relaxed);
        if self.dropped.1.elapsed() >= Duration::from_secs(1) {
            self.tell_dropped();
        }
        Ok(())
    }

    /// The picture at `t_us` drawn and shown.
    fn show(&mut self, t_us: i64) -> Result<(), ExportException> {
        let drawn = self.preview.draw(t_us)?;
        self.tell_left_out();
        if let Some(d) = drawn {
            self.ctl.output.publish_video(d.frame);
            self.ctl.rendered.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }

    fn tell_left_out(&mut self) {
        for l in self.preview.take_left_out() {
            self.inbox.tell(Told::LeftOut(l.uri, l.message));
        }
    }

    fn tell_dropped(&mut self) {
        let (n, since) = self.dropped;
        if n > 0 {
            self.inbox.tell(Told::Dropped(n, since.elapsed().as_millis() as i64));
        }
        self.dropped = (0, Instant::now());
    }
}

struct PlayerInner {
    state: DefaultVideoPlayerState,
    composition: Rc<RefCell<Option<Composition>>>,
    session: Rc<RefCell<Option<Arc<Control>>>>,
    listeners: Rc<RefCell<Vec<Rc<dyn CompositionPlayerListener>>>>,
    scrubbing: Cell<Option<bool>>,
    _scope: CoroutineScope,
}

/// Media3's `CompositionPlayer` (see the [module](self)): a composition previewed as it is exported, a
/// [`VideoPlayerState`] a [`VideoPlayerSurface`](kompoz_media_player::VideoPlayerSurface) shows. A class: clones are
/// the same player. Release it when done ([`release`](Self::release)); [`remember_composition_player`] does as its
/// composition goes.
///
/// Kotlin: `CompositionPlayer`
#[derive(Clone)]
pub struct CompositionPlayer(Rc<PlayerInner>);

/// Media3's `CompositionPlayer.Builder`.
pub struct CompositionPlayerBuilder {
    dispatcher: Option<Dispatcher>,
    config: Config,
}

impl CompositionPlayer {
    /// Kotlin: `CompositionPlayer.Builder(context: Context)` (no context: KompozR's platform is the app's).
    #[allow(non_snake_case)]
    pub fn Builder() -> CompositionPlayerBuilder {
        CompositionPlayerBuilder {
            dispatcher: None,
            config: Config { platform: None, renderer: gpu_renderer(), sound: None, max_height: 720, frame_rate: 30.0 },
        }
    }

    /// The composition to play, from its start; set again as it is edited: the position kept, the decoders of the
    /// items whose media and clipping stayed kept, the paused frame drawn again (none set before: it opens, paused).
    ///
    /// Kotlin: `setComposition(composition: Composition)`
    pub fn set_composition(&self, composition: Composition) {
        let first = self.0.session.borrow().as_ref().is_none_or(|c| c.released.load(Ordering::Relaxed));
        self.set(composition, first.then_some(0));
    }

    /// The composition to play from `start_position_ms` (the position moved there, the composition set as
    /// [`set_composition`](Self::set_composition) sets it).
    ///
    /// Kotlin: `setComposition(composition: Composition, startPositionMs: Long)`
    pub fn set_composition_from(&self, composition: Composition, start_position_ms: i64) {
        self.set(composition, Some(start_position_ms.max(0)));
    }

    fn set(&self, composition: Composition, start_ms: Option<i64>) {
        *self.0.composition.borrow_mut() = Some(composition.clone());
        let live = self.0.session.borrow().clone().filter(|c| !c.released.load(Ordering::Relaxed));
        let playback = self.0.state.playback();
        match live {
            Some(control) if playback.has_media() || playback.is_loading() => {
                control.send(Command::SetComposition(composition));
                if let Some(ms) = start_ms {
                    playback.seek_to_millis(ms);
                }
            }
            _ => {
                kompoz_runtime::named_args!(
                    playback.open_uri(COMPOSITION_URI, initializeplayer_state = InitialPlayerState::PAUSE)
                );
                if let Some(ms) = start_ms.filter(|ms| *ms > 0) {
                    playback.seek_to_millis(ms);
                }
            }
        }
    }

    /// The composition set (none before one is).
    pub fn composition(&self) -> Option<Composition> {
        self.0.composition.borrow().clone()
    }

    /// Opens the composition set, where it isn't open (Media3's: `set_composition` already does).
    ///
    /// Kotlin: `prepare()`
    pub fn prepare(&self) {
        let playback = self.0.state.playback();
        if !playback.has_media() && !playback.is_loading() && self.0.composition.borrow().is_some() {
            kompoz_runtime::named_args!(
                playback.open_uri(COMPOSITION_URI, initializeplayer_state = InitialPlayerState::PAUSE)
            );
        }
    }

    /// Seeks to `position_ms` of the composition (Media3's `seekTo(positionMs)`; the state's
    /// [`seek_to`](VideoPlayerState::seek_to) takes the slider's position).
    pub fn seek_to_millis(&self, position_ms: i64) {
        self.0.state.playback().seek_to_millis(position_ms);
    }

    /// The position, ms.
    ///
    /// Kotlin: `getCurrentPosition(): Long`
    pub fn get_current_position(&self) -> i64 {
        self.0.state.playback().position_ms()
    }

    /// The composition's length, ms (0 before it is open).
    ///
    /// Kotlin: `getDuration(): Long`
    pub fn get_duration(&self) -> i64 {
        self.0.state.playback().duration_ms()
    }

    /// Optimized for scrubbing (many seeks, a slider dragged): playback held while it is on, each seek showing the
    /// key frame at or before its time; off, the exact frame at the position, playing again where it played.
    ///
    /// Kotlin: `setScrubbingModeEnabled(scrubbingModeEnabled: Boolean)`
    pub fn set_scrubbing_mode_enabled(&self, scrubbing_mode_enabled: bool) {
        let playback = self.0.state.playback();
        match (self.0.scrubbing.get(), scrubbing_mode_enabled) {
            (None, true) => {
                self.0.scrubbing.set(Some(playback.is_playing()));
                playback.pause();
                playback.set_seek_mode(SeekMode::CLOSEST_SYNC);
            }
            (Some(was_playing), false) => {
                self.0.scrubbing.set(None);
                playback.set_seek_mode(SeekMode::EXACT);
                playback.seek_to_millis(playback.position_ms());
                if was_playing {
                    playback.play();
                }
            }
            _ => {}
        }
    }

    /// Kotlin: `isScrubbingModeEnabled(): Boolean`
    pub fn is_scrubbing_mode_enabled(&self) -> bool {
        self.0.scrubbing.get().is_some()
    }

    /// Draws the frame showing again (Media3's experimental call; `set_composition` already does).
    ///
    /// Kotlin: `experimentalRedrawLastFrame()`
    pub fn experimental_redraw_last_frame(&self) {
        if let Some(c) = self.0.session.borrow().as_ref() {
            c.send(Command::Redraw);
        }
    }

    /// Kotlin: `addListener(listener: CompositionPlayer.Listener)`
    pub fn add_listener(&self, listener: Rc<dyn CompositionPlayerListener>) {
        self.0.listeners.borrow_mut().push(listener);
    }

    /// Kotlin: `removeListener(listener: CompositionPlayer.Listener)`
    pub fn remove_listener(&self, listener: &Rc<dyn CompositionPlayerListener>) {
        self.0.listeners.borrow_mut().retain(|l| !Rc::ptr_eq(l, listener));
    }

    /// Releases the preview (its thread, decoders, renderer, sound): the player mustn't be used afterwards.
    ///
    /// Kotlin: `release()`
    pub fn release(&self) {
        self.0.state.dispose();
        self.0.listeners.borrow_mut().clear();
    }
}

impl CompositionPlayerBuilder {
    /// The dispatcher its state's calls and events run on (Media3's application `Looper`): the UI thread's by
    /// default.
    ///
    /// Kotlin: `setLooper(looper: Looper)`
    pub fn set_looper(mut self, dispatcher: &Dispatcher) -> Self {
        self.dispatcher = Some(dispatcher.clone());
        self
    }
    /// How high the pictures are drawn at most (720 by default; the composition's layout kept, drawn smaller).
    /// KompozR's.
    ///
    /// Kotlin: `setMaxHeight(maxHeight: Int)`
    pub fn set_max_height(mut self, max_height: i32) -> Self {
        self.config.max_height = max_height.max(16);
        self
    }
    /// The pictures drawn a second (30 by default; 15 on a weak device: fewer pictures to make, the rest dropped).
    /// KompozR's.
    ///
    /// Kotlin: `setFrameRate(framesPerSecond: Float)`
    pub fn set_frame_rate(mut self, frames_per_second: f32) -> Self {
        self.config.frame_rate = frames_per_second.clamp(1.0, 60.0);
        self
    }
    /// The platform's decoders the preview opens (the platform's export backend by default; a test's). KompozR's.
    pub fn set_export_platform(mut self, platform: Arc<dyn ExportPlatform>) -> Self {
        self.config.platform = Some(platform);
        self
    }
    /// What draws the pictures (KompozR's GPU renderer by default; a test's). KompozR's.
    pub fn set_frame_renderer(mut self, renderer: RendererFactory) -> Self {
        self.config.renderer = renderer;
        self
    }
    /// Where the sound goes (the platform's sound output by default; a test's, or none heard). Media3's
    /// `setAudioSink`.
    pub fn set_sound_output(mut self, opener: SoundDeviceOpener) -> Self {
        self.config.sound = Some(opener);
        self
    }

    /// The player, its state's calls and events on the dispatcher set (the UI thread's by default).
    ///
    /// Kotlin: `build(): CompositionPlayer`
    pub fn build(self) -> CompositionPlayer {
        let dispatcher = self.dispatcher.unwrap_or_else(Dispatcher::main);
        let composition: Rc<RefCell<Option<Composition>>> = Rc::default();
        let session: Rc<RefCell<Option<Arc<Control>>>> = Rc::default();
        let inbox: Arc<Inbox> = Arc::default();
        let engine = Rc::new(CompositionEngine {
            config: self.config,
            composition: composition.clone(),
            session: session.clone(),
            inbox: inbox.clone(),
        });
        let playback = MediaPlaybackState::with_engine(engine, &dispatcher);
        let listeners: Rc<RefCell<Vec<Rc<dyn CompositionPlayerListener>>>> = Rc::default();
        let scope = CoroutineScope::new(&dispatcher);
        let heard = Rc::downgrade(&listeners);
        scope.launch(async move {
            loop {
                let told = std::future::poll_fn(|cx| {
                    let mut s = inbox.0.lock().unwrap_or_else(|e| e.into_inner());
                    match s.told.pop_front() {
                        Some(t) => std::task::Poll::Ready(t),
                        None => {
                            s.waker = Some(cx.waker().clone());
                            std::task::Poll::Pending
                        }
                    }
                })
                .await;
                let Some(listeners) = heard.upgrade() else { return };
                let listeners = listeners.borrow().clone();
                for l in &listeners {
                    match &told {
                        Told::Dropped(n, ms) => l.on_dropped_video_frames(*n, *ms),
                        Told::LeftOut(uri, why) => l.on_media_left_out(uri, why),
                        Told::Error(e) => l.on_player_error(e),
                    }
                }
            }
        });
        CompositionPlayer(Rc::new(PlayerInner {
            state: DefaultVideoPlayerState::new(playback),
            composition,
            session,
            listeners,
            scrubbing: Cell::new(None),
            _scope: scope,
        }))
    }
}

/// Makes and remembers a [`CompositionPlayer`] (`build` makes its builder, once), released as the composition
/// goes. KompozR's (Media3 has no composables).
///
/// Kotlin: `rememberCompositionPlayer(builder: () -> CompositionPlayer.Builder): CompositionPlayer`
#[kompozable]
pub fn remember_composition_player(builder: impl FnOnce() -> CompositionPlayerBuilder) -> CompositionPlayer {
    let player: Rc<CompositionPlayer> = remember(|| Rc::new(builder().build()));
    let kept = player.clone();
    DisposableEffect(Rc::as_ptr(&player) as usize, move || on_dispose(move || kept.release()));
    (*player).clone()
}

/// The state a [`VideoPlayerSurface`](kompoz_media_player::VideoPlayerSurface) shows: the composition's, through its
/// [`MediaPlaybackState`] (the position, play and pause, seeks, the loop, the volume, the stats). What a media player
/// has and a composition doesn't (URIs, playlists, tracks, subtitles) does nothing; opening a URI fails, saying a
/// composition player plays its composition.
impl VideoPlayerState for CompositionPlayer {
    fn playback(&self) -> MediaPlaybackState {
        self.0.state.playback()
    }
    fn has_media(&self) -> bool {
        self.0.state.has_media()
    }
    fn is_playing(&self) -> bool {
        self.0.state.is_playing()
    }
    fn is_loading(&self) -> bool {
        self.0.state.is_loading()
    }
    fn volume(&self) -> f32 {
        self.0.state.volume()
    }
    fn set_volume(&self, value: f32) {
        self.0.state.set_volume(value);
    }
    fn slider_pos(&self) -> f32 {
        self.0.state.slider_pos()
    }
    fn set_slider_pos(&self, value: f32) {
        self.0.state.set_slider_pos(value);
    }
    fn user_dragging(&self) -> bool {
        self.0.state.user_dragging()
    }
    fn set_user_dragging(&self, value: bool) {
        self.0.state.set_user_dragging(value);
    }
    fn r#loop(&self) -> bool {
        self.0.state.r#loop()
    }
    fn set_loop(&self, value: bool) {
        self.0.state.set_loop(value);
    }
    fn repeat_mode(&self) -> RepeatMode {
        self.0.state.repeat_mode()
    }
    fn set_repeat_mode(&self, value: RepeatMode) {
        self.0.state.set_repeat_mode(value);
    }
    fn playback_speed(&self) -> f32 {
        self.0.state.playback_speed()
    }
    fn set_playback_speed(&self, value: f32) {
        self.0.state.set_playback_speed(value);
    }
    fn stats(&self) -> PlaybackStats {
        self.0.state.stats()
    }
    fn seek_mode(&self) -> SeekMode {
        self.0.state.seek_mode()
    }
    fn set_seek_mode(&self, value: SeekMode) {
        self.0.state.set_seek_mode(value);
    }
    fn on_playback_ended(&self) -> Option<Rc<dyn Fn()>> {
        self.0.state.on_playback_ended()
    }
    fn set_on_playback_ended(&self, callback: Option<Rc<dyn Fn()>>) {
        self.0.state.set_on_playback_ended(callback);
    }
    fn on_restart(&self) -> Option<Rc<dyn Fn()>> {
        self.0.state.on_restart()
    }
    fn set_on_restart(&self, callback: Option<Rc<dyn Fn()>>) {
        self.0.state.set_on_restart(callback);
    }
    fn position_text(&self) -> String {
        self.0.state.position_text()
    }
    fn duration_text(&self) -> String {
        self.0.state.duration_text()
    }
    fn current_time(&self) -> f64 {
        self.0.state.current_time()
    }
    fn duration(&self) -> f64 {
        self.0.state.duration()
    }
    fn is_fullscreen(&self) -> bool {
        self.0.state.is_fullscreen()
    }
    fn set_is_fullscreen(&self, value: bool) {
        self.0.state.set_is_fullscreen(value);
    }
    fn aspect_ratio(&self) -> f32 {
        self.0.state.aspect_ratio()
    }
    fn set_activity(&self, activity: Option<Rc<dyn kompoz_lifecycle::ComponentActivity>>) {
        self.0.state.set_activity(activity);
    }
    fn play(&self) {
        self.0.state.play();
    }
    fn pause(&self) {
        self.0.state.pause();
    }
    fn stop(&self) {
        self.0.state.stop();
    }
    fn seek_to(&self, value: f32) {
        self.0.state.seek_to(value);
    }
    fn toggle_fullscreen(&self) {
        self.0.state.toggle_fullscreen();
    }
    fn open_uri_full(&self, uri: String, initializeplayer_state: InitialPlayerState) {
        self.0.state.open_uri_full(uri, initializeplayer_state);
    }
    fn error(&self) -> Option<VideoPlayerError> {
        self.0.state.error()
    }
    fn clear_error(&self) {
        self.0.state.clear_error();
    }
    fn metadata(&self) -> VideoMetadata {
        self.0.state.metadata()
    }
    fn subtitles_enabled(&self) -> bool {
        self.0.state.subtitles_enabled()
    }
    fn set_subtitles_enabled(&self, value: bool) {
        self.0.state.set_subtitles_enabled(value);
    }
    fn current_subtitle_track(&self) -> Option<SubtitleTrack> {
        self.0.state.current_subtitle_track()
    }
    fn set_current_subtitle_track(&self, value: Option<SubtitleTrack>) {
        self.0.state.set_current_subtitle_track(value);
    }
    fn available_subtitle_tracks(&self) -> SnapshotStateList<SubtitleTrack> {
        self.0.state.available_subtitle_tracks()
    }
    fn subtitle_text_style(&self) -> TextStyle {
        self.0.state.subtitle_text_style()
    }
    fn set_subtitle_text_style(&self, value: TextStyle) {
        self.0.state.set_subtitle_text_style(value);
    }
    fn subtitle_background_color(&self) -> Color {
        self.0.state.subtitle_background_color()
    }
    fn set_subtitle_background_color(&self, value: Color) {
        self.0.state.set_subtitle_background_color(value);
    }
    fn select_subtitle_track(&self, track: Option<SubtitleTrack>) {
        self.0.state.select_subtitle_track(track);
    }
    fn disable_subtitles(&self) {
        self.0.state.disable_subtitles();
    }
    fn dispose(&self) {
        self.release();
    }
}
