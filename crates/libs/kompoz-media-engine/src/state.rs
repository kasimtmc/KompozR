//! Playback of one media source at a time, with no UI (Nucleus's `MediaPlaybackState`): the transport, the
//! position, the playlist, the tracks, errors and metadata shared by the video player (kompoz-media-player) and the
//! audio player. Every behaviour is here, once, and the platform only supplies a [`PlaybackEngine`]: that is what
//! keeps the players identical on every platform (Nucleus's "Contract", each rule of which is implemented below).
//!
//! A state lives on the UI thread, as every state of KompozR does. Each public call updates what you read at once
//! (`is_playing()` is true as soon as `play()` returns) and queues its engine command on the state's serialized
//! queue, where the engine's events are handled too, in the order they happened; one coroutine of the host's
//! dispatcher runs that queue (Nucleus's serial dispatcher). A storm of calls therefore costs a few engine calls,
//! and the latest intent always wins. The callbacks (`on_playback_ended`, `on_error`, …) run on the UI thread, as
//! coroutines of the state.

use crate::engine::{
    EngineConfig, Job, MediaInfo, NativeVideoSurface, PlaybackEngine, PlaybackSession, SerialQueue, SessionErrorKind,
    SessionEvent, SessionListener, VideoOutput, make_playback_engine,
};
use crate::metadata::VideoMetadata;
use crate::play_order::PlayOrder;
use crate::types::{
    AndroidEngine, AudioMode, CacheConfig, CrossfadeCurve, EqualizerBand, ExtensionRendererMode, InitialPlayerState,
    MAX_EQUALIZER_GAIN_DB, MAX_LOUDNESS_GAIN_DB, MediaCrossfade, MediaItem, MediaTrack, PlaybackStats, PlayerTrace,
    RepeatMode, SeekMode, TimedMetadata, TrackType, VideoPlayerError,
};
#[cfg(feature = "filekit")]
use crate::util::PlatformFileUri;
use crate::util::{TaggedLogger, format_time};
use kompoz_coroutines::{CoroutineContext, CoroutineScope, Dispatcher, Job as CoroutineJob, delay_ms};
#[cfg(feature = "filekit")]
use kompoz_filekit::PlatformFile;
use kompoz_runtime::{MutableState, mutable_state_of};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

const LOG: TaggedLogger = TaggedLogger::new("VideoPlayer");

/// How often the position is read from the engine while a media is open, in milliseconds.
pub const POSITION_TICK_MS: i64 = 100;

/// How long before the end of an item the next one is opened (and, with a [`MediaCrossfade`], before its overlap
/// starts): queued in the engine's session for a gapless join where it queues, else opened in a session of its own
/// for a near-gapless switch.
pub const PRELOAD_MS: i64 = 3_000;

/// (stage 21) How often the volumes of a crossfade the player does itself (an engine that can't overlap two items)
/// change, in milliseconds.
const FADE_STEP_MS: u64 = 20;

/// [`MediaPlaybackState::previous`] goes to the previous item within this much of the current one.
pub const PREVIOUS_RESTARTS_AFTER_MS: i64 = 3_000;

/// Slowest supported [`playback_speed`](MediaPlaybackState::playback_speed). The player's interface's companion has
/// it too (Nucleus's `VideoPlayerState.MIN_PLAYBACK_SPEED`).
///
/// Kotlin: `VideoPlayerState.MIN_PLAYBACK_SPEED`
pub const MIN_PLAYBACK_SPEED: f32 = 0.25;

/// Fastest supported [`playback_speed`](MediaPlaybackState::playback_speed). The player's interface's companion has
/// it too (Nucleus's `VideoPlayerState.MAX_PLAYBACK_SPEED`).
///
/// Kotlin: `VideoPlayerState.MAX_PLAYBACK_SPEED`
pub const MAX_PLAYBACK_SPEED: f32 = 2.0;

const SLIDER_MAX: f32 = 1000.0;
const MILLIS: f64 = 1000.0;
const NO_SEEK: i64 = -1;
/// 3 s of ticks: how long an unanswered seek may hold the position back.
const SEEK_HOLD_TICKS: i32 = 30;
/// Reads after a pause before the position freezes: 200 ms.
const PAUSE_SETTLE_TICKS: i32 = 2;
const UNSET: f32 = -1.0;

/// The next item, opened paused ahead of the end of the current one so the switch is near gapless; swapped in at
/// the end, dropped when the next item changes.
struct Prepared {
    index: i32,
    session: Rc<dyn PlaybackSession>,
    listener: u64,
    /// Queued in the current session (it [queues](PlaybackSession::queues_next)) rather than a session of its own.
    queued: bool,
    info: Option<MediaInfo>,
    /// The tracks it reported while it waited (an engine tells them once, as the media opens: Nucleus drops them
    /// here, and its item came up with none until the engine told them again, which GStreamer's doesn't).
    tracks: Option<Vec<MediaTrack>>,
}

/// (stage 21) The item ending while the next one fades in, where the engine can't overlap them itself: its session
/// played on, its volume faded down along the curve, its events ignored, released at the overlap's end.
struct FadingOut {
    session: Rc<dyn PlaybackSession>,
    /// Where in it the overlap started, and how long it lasts (ms).
    from_ms: i64,
    len_ms: i64,
    curve: CrossfadeCurve,
    job: Option<CoroutineJob>,
}

type Callback0 = Option<Rc<dyn Fn()>>;
type Callback1<T> = Option<Rc<dyn Fn(T)>>;

struct Inner {
    engine: Rc<dyn PlaybackEngine>,
    scope: CoroutineScope,
    serial: Arc<SerialQueue>,
    posts: RefCell<HashMap<u64, Box<dyn FnOnce(&Rc<Inner>)>>>,
    next_post: Cell<u64>,
    tick_ms: i64,
    disposed: Cell<bool>,
    stopped: Cell<bool>,

    // ---- Intent: written by the public calls and by engine events ----
    want_playing: Cell<bool>,
    /// Target (ms) of the latest seek not yet applied, or `NO_SEEK`.
    pending_seek: Cell<i64>,
    reconcile_queued: Cell<bool>,
    /// (stage 20) The current item's session released by [`stop`](MediaPlaybackState::stop) (a media that can't be
    /// sought in, or one still opening: Media3's `STATE_IDLE` after `ExoPlayer.stop()`): the item and the playlist
    /// kept, no engine session, the events of the released one ignored; [`play`](MediaPlaybackState::play) opens it
    /// anew from its start (Media3's `prepare()`), any other open forgets it.
    released_by_stop: Cell<bool>,

    // ---- Engine side: only touched on the serialized queue ----
    session: RefCell<Option<Rc<dyn PlaybackSession>>>,
    /// (stage 17 V7) The surface of the system's own the video is shown in, if any (each session told as it opens).
    native_surface: Cell<Option<NativeVideoSurface>>,
    /// (stage 17 V8) The colour transform of every session's frames.
    color_transform: RefCell<kompoz_video::ColorTransform>,
    /// (stage 18) The video effects' look, and the effects themselves for the surface (kompoz-media-effect's
    /// `VideoEffects`, held here without this crate knowing them).
    video_look: RefCell<Option<kompoz_video::VideoLook>>,
    video_effects: RefCell<Option<Rc<dyn std::any::Any>>>,
    /// (stage 20) The sound heard, for a spectrum: handed to each session as it opens (kept only while observed).
    audio_tap: Arc<crate::audio::AudioTap>,
    /// The listener of the current session (its events are the current one's).
    session_listener: Cell<u64>,
    ready: Cell<bool>,
    ended: Cell<bool>,
    applied_playing: Cell<bool>,
    applied_volume: Cell<f32>,
    /// (stage 21) The device the session was told of (a session starts on the default: `Some(None)`), and whether
    /// it plays there.
    applied_audio_device: RefCell<Option<Option<kompoz_audio::AudioDeviceInfo>>>,
    audio_device_routed: Cell<bool>,
    applied_rate: Cell<f32>,
    applied_seek_mode: Cell<Option<SeekMode>>,
    applied_preserves_pitch: Cell<Option<bool>>,
    applied_skip_silence: Cell<Option<bool>>,
    applied_effects: RefCell<Option<(f32, Vec<EqualizerBand>)>>,
    applied_looping: Cell<bool>,
    /// (stage 21) The crossfade the session was told (none: not yet), whether it overlaps the items itself, the
    /// item fading out where the player does it, and the gain of the one fading in.
    applied_crossfade: Cell<Option<Option<MediaCrossfade>>>,
    engine_crossfades: Cell<bool>,
    fading_out: RefCell<Option<FadingOut>>,
    fade_in_gain: Cell<f32>,
    engine_duration_ms: Cell<i64>,
    /// A live stream's seekable window (positions); none otherwise.
    live_window: Cell<Option<(i64, i64)>>,
    /// Ticks left before a seek that got no answer stops holding the position back, 0 with no seek in flight.
    /// Engines may answer a burst of seeks with one completion, so one completion ends them all.
    seek_hold_ticks: Cell<i32>,
    /// Where the latest seek was asked to land, published as is when it completes.
    seek_target_ms: Cell<i64>,
    /// Ticks during which the position is still read after a pause, so the frozen value is the engine's settled one.
    pause_settle_ticks: Cell<i32>,
    ticker: RefCell<Option<CoroutineJob>>,
    prepared: RefCell<Option<Prepared>>,

    // ---- Playlist ----
    queue: RefCell<PlayOrder>,
    /// Bumped by every open a public call asks for: from then on the events of the sessions opened before are
    /// ignored, even those already queued behind the request.
    open_request: Cell<u64>,
    /// The last `open_request` the serialized queue took up.
    served_request: Cell<u64>,

    // ---- Observable ----
    has_media: MutableState<bool>,
    is_playing: MutableState<bool>,
    is_loading: MutableState<bool>,
    error: MutableState<Option<VideoPlayerError>>,
    current_time: MutableState<f64>,
    duration: MutableState<f64>,
    metadata: VideoMetadata,
    video_output: MutableState<Option<VideoOutput>>,
    video_width: MutableState<i32>,
    video_height: MutableState<i32>,
    /// (stage 19) The session's video in the system's picture-in-picture window.
    picture_in_picture: MutableState<bool>,
    slider_pos: MutableState<f32>,
    user_dragging: MutableState<bool>,
    repeat: MutableState<RepeatMode>,
    playlist: MutableState<Vec<MediaItem>>,
    current_index: MutableState<i32>,
    shuffle: MutableState<bool>,
    tracks: MutableState<Vec<MediaTrack>>,
    cues: MutableState<Vec<String>>,
    volume: MutableState<f32>,
    /// (stage 21) The output device the app prefers (Media3's `setPreferredAudioDevice`).
    preferred_audio_device: MutableState<Option<kompoz_audio::AudioDeviceInfo>>,
    speed: MutableState<f32>,
    preserves_pitch: MutableState<bool>,
    skip_silence: MutableState<bool>,
    crossfade: MutableState<Option<MediaCrossfade>>,
    loudness: MutableState<f32>,
    equalizer: MutableState<Vec<EqualizerBand>>,
    seek_mode: MutableState<SeekMode>,
    is_live: MutableState<bool>,
    /// (stage 20) Whether the media can be sought in (the engine's [`MediaInfo::seekable`]).
    seekable: MutableState<bool>,
    seekable_start_ms: MutableState<i64>,
    seekable_end_ms: MutableState<i64>,

    on_playback_ended: RefCell<Callback0>,
    on_restart: RefCell<Callback0>,
    on_error: RefCell<Callback1<VideoPlayerError>>,
    on_item_changed: RefCell<Callback1<i32>>,
    on_timed_metadata: RefCell<Callback1<TimedMetadata>>,
    trace_observer: RefCell<Callback1<PlayerTrace>>,
    last_traced: RefCell<Option<PlayerTrace>>,
}

/// Playback of one media source at a time, with no UI (Nucleus's `MediaPlaybackState`): see the module's
/// documentation. [`create_media_playback_state`] makes the platform's; a state of another engine is
/// [`with_engine`](MediaPlaybackState::with_engine)'s. A class: clones are the same state. Dispose of it when done
/// ([`dispose`](MediaPlaybackState::dispose)): a composition's `remember…` does.
///
/// Kotlin: `MediaPlaybackState`
#[derive(Clone)]
pub struct MediaPlaybackState(Rc<Inner>);

impl PartialEq for MediaPlaybackState {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for MediaPlaybackState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MediaPlaybackState")
            .field("has_media", &self.0.has_media.peek())
            .field("is_playing", &self.0.is_playing.peek())
            .field("current_index", &self.0.current_index.peek())
            .finish()
    }
}

/// Creates the platform's [`MediaPlaybackState`] on the UI thread (Nucleus's `createMediaPlaybackState`): GStreamer
/// on Linux (the other platforms' engines are coming; until then opening a media there fails, saying so).
/// `audio_mode`: how the audio mixes with other apps' (mobile); `cache_config`: on-disk caching of streamed media
/// (Android and iOS); `audio_only`: the sound of any media without decoding its picture (an audio player:
/// `video_width()` stays 0 and no video track plays); `android_engine`: which engine plays on Android
/// ([`AndroidEngine`]: ExoPlayer or KompozR's own MediaCodec engine; ignored elsewhere); `extension_renderer_mode`:
/// whether KompozR's own video decoders (AV1, VP9, VP8, Theora) play a picture ([`ExtensionRendererMode`]: where
/// the platform has no decoder for it, the default; never; or first, as Media3's extension renderer modes).
///
/// Kotlin: `createMediaPlaybackState(audioMode: AudioMode = AudioMode(), cacheConfig: CacheConfig = CacheConfig(), audioOnly: Boolean = false, androidEngine: AndroidEngine = AndroidEngine.Auto, extensionRendererMode: ExtensionRendererMode = ExtensionRendererMode.ON): MediaPlaybackState`
#[kompoz_runtime::named]
pub fn create_media_playback_state(
    #[default(AudioMode::default())] audio_mode: AudioMode,
    #[default(CacheConfig::default())] cache_config: CacheConfig,
    #[default(false)] audio_only: bool,
    #[default(AndroidEngine::Auto)] android_engine: AndroidEngine,
    #[default(ExtensionRendererMode::ON)] extension_renderer_mode: ExtensionRendererMode,
) -> MediaPlaybackState {
    let engine = make_playback_engine(&EngineConfig {
        audio_mode,
        cache_config,
        audio_only,
        android_engine,
        extension_renderer_mode,
    });
    MediaPlaybackState::with_engine(engine, &Dispatcher::main())
}

impl MediaPlaybackState {
    /// A state over `engine`, its serialized queue and its position's ticks run by `dispatcher` (the host's: what
    /// [`create_media_playback_state`] uses; a test's own, its clock driven by the test).
    pub fn with_engine(engine: Rc<dyn PlaybackEngine>, dispatcher: &Dispatcher) -> MediaPlaybackState {
        MediaPlaybackState::with_engine_and_tick(engine, dispatcher, POSITION_TICK_MS)
    }

    /// The same, the position read every `tick_ms` rather than every [`POSITION_TICK_MS`].
    pub fn with_engine_and_tick(
        engine: Rc<dyn PlaybackEngine>,
        dispatcher: &Dispatcher,
        tick_ms: i64,
    ) -> MediaPlaybackState {
        let inner = Rc::new(Inner {
            engine,
            scope: CoroutineScope::new_supervisor(dispatcher, CoroutineContext::new()),
            serial: Arc::new(SerialQueue::default()),
            posts: RefCell::new(HashMap::new()),
            next_post: Cell::new(1),
            tick_ms,
            disposed: Cell::new(false),
            stopped: Cell::new(false),
            want_playing: Cell::new(false),
            pending_seek: Cell::new(NO_SEEK),
            reconcile_queued: Cell::new(false),
            released_by_stop: Cell::new(false),
            session: RefCell::new(None),
            native_surface: Cell::new(None),
            color_transform: RefCell::new(kompoz_video::ColorTransform::None),
            video_look: RefCell::new(None),
            video_effects: RefCell::new(None),
            audio_tap: crate::audio::AudioTap::new(),
            session_listener: Cell::new(0),
            ready: Cell::new(false),
            ended: Cell::new(false),
            applied_playing: Cell::new(false),
            applied_volume: Cell::new(UNSET),
            applied_audio_device: RefCell::new(Some(None)),
            audio_device_routed: Cell::new(false),
            applied_rate: Cell::new(UNSET),
            applied_seek_mode: Cell::new(None),
            applied_preserves_pitch: Cell::new(None),
            applied_skip_silence: Cell::new(None),
            applied_effects: RefCell::new(None),
            applied_looping: Cell::new(false),
            applied_crossfade: Cell::new(None),
            engine_crossfades: Cell::new(false),
            fading_out: RefCell::new(None),
            fade_in_gain: Cell::new(1.0),
            engine_duration_ms: Cell::new(0),
            live_window: Cell::new(None),
            seek_hold_ticks: Cell::new(0),
            seek_target_ms: Cell::new(0),
            pause_settle_ticks: Cell::new(0),
            ticker: RefCell::new(None),
            prepared: RefCell::new(None),
            queue: RefCell::new(PlayOrder::new()),
            open_request: Cell::new(0),
            served_request: Cell::new(0),
            has_media: mutable_state_of(false),
            is_playing: mutable_state_of(false),
            is_loading: mutable_state_of(false),
            error: mutable_state_of(None),
            current_time: mutable_state_of(0.0),
            duration: mutable_state_of(0.0),
            metadata: VideoMetadata::default(),
            video_output: mutable_state_of(None),
            video_width: mutable_state_of(0),
            video_height: mutable_state_of(0),
            picture_in_picture: mutable_state_of(false),
            slider_pos: mutable_state_of(0.0),
            user_dragging: mutable_state_of(false),
            repeat: mutable_state_of(RepeatMode::OFF),
            playlist: mutable_state_of(Vec::new()),
            current_index: mutable_state_of(-1),
            shuffle: mutable_state_of(false),
            tracks: mutable_state_of(Vec::new()),
            cues: mutable_state_of(Vec::new()),
            volume: mutable_state_of(1.0),
            preferred_audio_device: mutable_state_of(None),
            speed: mutable_state_of(1.0),
            preserves_pitch: mutable_state_of(true),
            skip_silence: mutable_state_of(false),
            crossfade: mutable_state_of(None),
            loudness: mutable_state_of(0.0),
            equalizer: mutable_state_of(Vec::new()),
            seek_mode: mutable_state_of(SeekMode::EXACT),
            is_live: mutable_state_of(false),
            seekable: mutable_state_of(false),
            seekable_start_ms: mutable_state_of(0),
            seekable_end_ms: mutable_state_of(0),
            on_playback_ended: RefCell::new(None),
            on_restart: RefCell::new(None),
            on_error: RefCell::new(None),
            on_item_changed: RefCell::new(None),
            on_timed_metadata: RefCell::new(None),
            trace_observer: RefCell::new(None),
            last_traced: RefCell::new(None),
        });
        // The serialized queue: the state's own calls and its sessions' events, one at a time, in order.
        let (weak, serial) = (Rc::downgrade(&inner), inner.serial.clone());
        inner.scope.launch(async move {
            loop {
                let job = std::future::poll_fn(|cx| serial.poll_next(cx.waker())).await;
                let Some(inner) = weak.upgrade() else { return };
                inner.run_job(job);
                inner.flush_trace();
                if inner.stopped.get() {
                    inner.posts.borrow_mut().clear();
                    inner.scope.cancel();
                    return;
                }
            }
        });
        MediaPlaybackState(inner)
    }

    // ---- Observable state ----

    /// Whether a media is open and playable.
    pub fn has_media(&self) -> bool {
        self.0.has_media.get()
    }
    /// Whether it plays (true as soon as `play()` returns with a media open).
    pub fn is_playing(&self) -> bool {
        self.0.is_playing.get()
    }
    /// Whether a media is opening, or playback waits for data.
    pub fn is_loading(&self) -> bool {
        self.0.is_loading.get()
    }
    /// What went wrong last, until [`clear_error`](Self::clear_error) or the next open.
    pub fn error(&self) -> Option<VideoPlayerError> {
        self.0.error.get()
    }
    /// The position, in seconds.
    pub fn current_time(&self) -> f64 {
        self.0.current_time.get()
    }
    /// The duration, in seconds; 0 until the media is open, or when unknown (live streams).
    pub fn duration(&self) -> f64 {
        self.0.duration.get()
    }
    /// What is known of the media (updated in place).
    pub fn metadata(&self) -> VideoMetadata {
        self.0.metadata.clone()
    }
    /// (stage 17 V7) Shows the video in `surface`, a surface of the system's own (a SurfaceView's: media3's
    /// PlayerSurface of SURFACE_TYPE_SURFACE_VIEW), this session and the next ones; none: frames to the output again.
    /// Whether the engine shows it there (false: the frames keep going to the output).
    pub fn set_native_video_surface(&self, surface: Option<NativeVideoSurface>) -> bool {
        self.0.native_surface.set(surface);
        self.0.session().is_some_and(|s| s.set_native_surface(surface)) || surface.is_none()
    }

    /// (stage 17 V8) Converts the video's colours on every platform (the renderer's LUT stage): log footage made
    /// viewable ([`ColorTransform::ToDisplay`](kompoz_video::ColorTransform::ToDisplay): the curve said or
    /// the one detected from the media's metadata), a `.cube` LUT, or both; [`ColorTransform::None`]: as the
    /// video's colour tags say (log footage shown as log). This session and the next ones.
    ///
    /// [`ColorTransform::None`]: kompoz_video::ColorTransform::None
    pub fn set_color_transform(&self, transform: kompoz_video::ColorTransform) {
        if let Some(output) = self.0.video_output.get() {
            output.set_color_transform(transform.clone());
        }
        *self.0.color_transform.borrow_mut() = transform;
    }

    /// (stage 18) The video effects its surface draws the frames through (ExoPlayer's `setVideoEffects`, from
    /// kompoz-media-player's `VideoPlayerState::set_video_effects`): `look`, their colours, applied by the output
    /// after the colour transform; `effects`, what the surface draws them with (none: as they are). This session and
    /// the next ones.
    pub fn set_video_effects(&self, look: Option<kompoz_video::VideoLook>, effects: Option<Rc<dyn std::any::Any>>) {
        *self.0.video_effects.borrow_mut() = effects;
        *self.0.video_look.borrow_mut() = look.clone();
        if let Some(output) = self.0.video_output.get() {
            output.set_look(look);
            output.show_again();
        }
    }

    /// The video effects set (see [`set_video_effects`](MediaPlaybackState::set_video_effects)).
    pub fn video_effects(&self) -> Option<Rc<dyn std::any::Any>> {
        self.0.video_effects.borrow().clone()
    }

    /// The colour transform of the video.
    pub fn color_transform(&self) -> kompoz_video::ColorTransform {
        self.0.color_transform.borrow().clone()
    }

    /// (stage 17 V8) The camera log encoding the media's metadata says (its frames' transfer), as its last frame
    /// said; none for other video.
    pub fn detected_log_curve(&self) -> Option<kompoz_video::LogCurve> {
        match self.0.video_output.get()?.video_color()?.transfer {
            kompoz_video::ColorTransfer::Log(curve) => Some(curve),
            _ => None,
        }
    }

    /// Where the current session's frames go, for the video player's surface; none without a session or a picture
    /// (Nucleus's `@InternalMediaPlayerApi videoOutput`).
    pub fn video_output(&self) -> Option<VideoOutput> {
        self.0.video_output.get()
    }
    /// The video's width in pixels, as displayed (turned); 0 without video.
    pub fn video_width(&self) -> i32 {
        self.0.video_width.get()
    }
    /// The video's height in pixels, as displayed (turned); 0 without video.
    pub fn video_height(&self) -> i32 {
        self.0.video_height.get()
    }
    /// (stage 19) Whether the current session's video can go alone into the system's picture-in-picture window
    /// (macOS's AVKit, a browser's `<video>` one; see [`PlaybackSession::picture_in_picture_supported`]).
    pub fn picture_in_picture_supported(&self) -> bool {
        self.0.session().is_some_and(|s| s.picture_in_picture_supported())
    }
    /// Whether the current session's video is in the system's picture-in-picture window.
    pub fn is_in_picture_in_picture(&self) -> bool {
        self.0.picture_in_picture.get()
    }
    /// The current session's video into the system's picture-in-picture window, or out of it: whether there is a
    /// session that has one to ask (it may still refuse; [`is_in_picture_in_picture`](Self::is_in_picture_in_picture)
    /// says as it opens).
    pub fn set_picture_in_picture(&self, active: bool) -> bool {
        match self.0.session().filter(|s| s.picture_in_picture_supported()) {
            Some(s) => {
                s.set_picture_in_picture(active);
                true
            }
            None => false,
        }
    }
    /// The position as a slider's value, 0 to 1000 (the whole duration; a live stream's window).
    pub fn slider_pos(&self) -> f32 {
        self.0.slider_pos.get()
    }
    /// Moves the slider (what a drag shows before it seeks: [`seek_start`](Self::seek_start)).
    pub fn set_slider_pos(&self, value: f32) {
        self.0.slider_pos.set(value);
    }
    /// Whether the user drags the slider: the position isn't published meanwhile.
    pub fn user_dragging(&self) -> bool {
        self.0.user_dragging.get()
    }
    pub fn set_user_dragging(&self, value: bool) {
        self.0.user_dragging.set(value);
    }
    /// What happens at the end of an item; [`RepeatMode::ONE`] is [`loop`](Self::r#loop).
    pub fn repeat_mode(&self) -> RepeatMode {
        self.0.repeat.get()
    }
    pub fn set_repeat_mode(&self, value: RepeatMode) {
        self.0.repeat.set(value);
        self.0.post(|i| i.drop_prepared());
        self.0.request_reconcile();
    }
    /// Whether the current item starts over at its end (`repeat_mode() == RepeatMode::ONE`).
    ///
    /// Kotlin: `loop`
    pub fn r#loop(&self) -> bool {
        self.0.repeat.get() == RepeatMode::ONE
    }
    /// Kotlin: `loop = value`
    pub fn set_loop(&self, value: bool) {
        let current = self.0.repeat.peek();
        let mode = if value {
            RepeatMode::ONE
        } else if current == RepeatMode::ONE {
            RepeatMode::OFF
        } else {
            current
        };
        self.set_repeat_mode(mode);
    }
    /// The items [`set_playlist`](Self::set_playlist) gave; one item after [`open_uri`](Self::open_uri).
    pub fn playlist(&self) -> Vec<MediaItem> {
        self.0.playlist.get()
    }
    /// Index in the playlist of the item playing, or -1 with no playlist.
    pub fn current_index(&self) -> i32 {
        self.0.current_index.get()
    }
    /// Whether the playlist plays in a random order, each item once per pass, from the current one.
    pub fn shuffle(&self) -> bool {
        self.0.shuffle.get()
    }
    /// Shuffles the playlist from the current item; off, back to the playlist's order from it.
    pub fn set_shuffle(&self, value: bool) {
        if self.0.shuffle.peek() == value {
            return;
        }
        self.0.shuffle.set(value);
        self.0.queue.borrow_mut().reorder(value);
        self.0.post(|i| i.drop_prepared());
    }
    /// The tracks of the media playing: audio languages, video variants, subtitles.
    pub fn tracks(&self) -> Vec<MediaTrack> {
        self.0.tracks.get()
    }
    /// The text of the selected subtitle track ([`TrackType::TEXT`]) showing now; empty otherwise.
    pub fn cues(&self) -> Vec<String> {
        self.0.cues.get()
    }
    /// Whether [`next`](Self::next) has an item to go to.
    pub fn has_next(&self) -> bool {
        let index = self.0.current_index.get();
        self.0.next_index(index) >= 0
    }
    /// The output gain, 0 (silent) to 1.
    pub fn volume(&self) -> f32 {
        self.0.volume.get()
    }
    /// Sets the gain, clamped to 0..1.
    pub fn set_volume(&self, value: f32) {
        self.0.volume.set(value.clamp(0.0, 1.0));
        self.0.request_reconcile();
    }
    /// (stage 21) The output device the sound is sent to (Media3's `setPreferredAudioDevice`; none: the platform's
    /// default, followed as it changes — the default). Kept across opens. A device that goes (unplugged) leaves the
    /// sound on the default until it is back. Where an engine can't choose a device (Windows' Media Foundation
    /// engine: docs/limits.md), the sound stays on the default: [`is_audio_device_routed`](Self::is_audio_device_routed)
    /// says so.
    pub fn set_preferred_audio_device(&self, device: Option<kompoz_audio::AudioDeviceInfo>) {
        self.0.preferred_audio_device.set(device);
        self.0.request_reconcile();
    }
    /// The output device preferred ([`set_preferred_audio_device`](Self::set_preferred_audio_device)).
    pub fn preferred_audio_device(&self) -> Option<kompoz_audio::AudioDeviceInfo> {
        self.0.preferred_audio_device.get()
    }
    /// (KompozR's) Whether the session plays to the preferred device (false: none is preferred, or the engine can't
    /// choose one).
    pub fn is_audio_device_routed(&self) -> bool {
        self.0.audio_device_routed.get()
    }
    /// The playback rate.
    pub fn playback_speed(&self) -> f32 {
        self.0.speed.get()
    }
    /// Sets the rate, clamped to [`MIN_PLAYBACK_SPEED`]..[`MAX_PLAYBACK_SPEED`].
    pub fn set_playback_speed(&self, value: f32) {
        self.0.speed.set(value.clamp(MIN_PLAYBACK_SPEED, MAX_PLAYBACK_SPEED));
        self.0.request_reconcile();
    }
    /// Whether a speed other than 1 keeps the pitch (the default: voices stay natural) or shifts it with the speed,
    /// as a tape would. Kept across opens.
    pub fn preserves_pitch(&self) -> bool {
        self.0.preserves_pitch.get()
    }
    pub fn set_preserves_pitch(&self, value: bool) {
        self.0.preserves_pitch.set(value);
        self.0.request_reconcile();
    }
    /// Whether silent passages are skipped (podcasts, lectures): off by default, kept across opens. ExoPlayer's own on
    /// Android; elsewhere the position jumps over silences of 450 ms and more (played fast where none is seen ahead:
    /// the web, macOS) — see docs/limits.md.
    pub fn skip_silence(&self) -> bool {
        self.0.skip_silence.get()
    }
    pub fn set_skip_silence(&self, value: bool) {
        self.0.skip_silence.set(value);
        self.0.request_reconcile();
    }
    /// (stage 21) Whether a playlist's items overlap ([`MediaCrossfade`]: the next one fading in over the current one's
    /// last `duration_ms`, along its curve) — none, the default: they are joined back to back, gaplessly where the
    /// engine can. KompozR's own engine (KompozR's decoders') mixes the two items' samples itself; elsewhere (Android's
    /// engines, GStreamer, Media Foundation, AVFoundation) the player overlaps two sessions, their volumes faded every
    /// 20 ms. The item changes
    /// ([`current_index`](Self::current_index), `on_item_changed`) as the next one starts to be heard: at the
    /// overlap's start. Kept across opens.
    ///
    /// Kotlin: `crossfade`
    pub fn crossfade(&self) -> Option<MediaCrossfade> {
        self.0.crossfade.get()
    }
    /// Kotlin: `crossfade = value`
    pub fn set_crossfade(&self, value: Option<MediaCrossfade>) {
        self.0.crossfade.set(value.filter(|c| c.overlap_us().is_some()));
        self.0.post(|i| i.drop_prepared());
        self.0.request_reconcile();
    }
    /// A gain added after decoding, in dB (0, the default, to [`MAX_LOUDNESS_GAIN_DB`]): quiet media made louder,
    /// beyond the volume's 1. Kept across opens. Every engine's own processing (kompoz-media-engine's `audio`; a
    /// WebAudio `GainNode` on the web, where a media of another origin needs CORS).
    pub fn loudness_gain_db(&self) -> f32 {
        self.0.loudness.get()
    }
    pub fn set_loudness_gain_db(&self, value: f32) {
        self.0.loudness.set(value.clamp(0.0, MAX_LOUDNESS_GAIN_DB));
        self.0.request_reconcile();
    }
    /// The equalizer: one peaking filter per band (gains clamped to ±[`MAX_EQUALIZER_GAIN_DB`]); empty, the default,
    /// is flat. Kept across opens.
    pub fn equalizer(&self) -> Vec<EqualizerBand> {
        self.0.equalizer.get()
    }
    pub fn set_equalizer(&self, value: Vec<EqualizerBand>) {
        let clamped = value
            .into_iter()
            .map(|b| EqualizerBand { gain_db: b.gain_db.clamp(-MAX_EQUALIZER_GAIN_DB, MAX_EQUALIZER_GAIN_DB), ..b })
            .collect();
        self.0.equalizer.set(clamped);
        self.0.request_reconcile();
    }
    /// The RMS level of the audio output after the effects, in dBFS; none where it can't be measured (Nucleus's
    /// `@InternalMediaPlayerApi outputLevelDb`).
    pub fn output_level_db(&self) -> Option<f32> {
        let session = self.0.session.borrow().clone();
        session.and_then(|s| s.output_level_db())
    }
    /// (stage 20) The sound this player plays, kept by the time it is heard at while it is observed
    /// ([`AudioTap::observe`](crate::audio::AudioTap::observe)): what kompoz-audio-spectrum analyses. The same tap for
    /// every media the player opens.
    pub fn audio_tap(&self) -> Arc<crate::audio::AudioTap> {
        self.0.audio_tap.clone()
    }
    /// (stage 20) The sound heard now: the last `out.len()` samples (mixed to mono, oldest first) and their rate —
    /// what the listener hears at this moment, the output's latency accounted for —; none when nothing is heard (no
    /// media, not decoded there yet), the engine can't give its sound, or the tap isn't observed
    /// ([`audio_tap`](Self::audio_tap)).
    pub fn heard_audio(&self, out: &mut [f32]) -> Option<u32> {
        let session = self.0.session.borrow().clone()?;
        if let Some(rate) = session.heard_audio(out) {
            return Some(rate);
        }
        self.0.audio_tap.heard(session.heard_time_us()?, out)
    }
    /// How seeks land: [`SeekMode::EXACT`] (the frame containing the target, the default) or
    /// [`SeekMode::CLOSEST_SYNC`] (the closest key frame: faster, the position then moves to it). Kept across opens.
    pub fn seek_mode(&self) -> SeekMode {
        self.0.seek_mode.get()
    }
    pub fn set_seek_mode(&self, value: SeekMode) {
        self.0.seek_mode.set(value);
        self.0.request_reconcile();
    }
    /// The position as a player writes it: `MM:SS`, or `HH:MM:SS` from an hour on.
    pub fn position_text(&self) -> String {
        format_time(self.current_time())
    }
    /// The duration as a player writes it.
    pub fn duration_text(&self) -> String {
        format_time(self.duration())
    }
    /// The position in milliseconds.
    pub fn position_ms(&self) -> i64 {
        (self.current_time() * MILLIS).round() as i64
    }
    /// The duration in milliseconds; 0 until the media is open, or when unknown (live streams).
    pub fn duration_ms(&self) -> i64 {
        (self.duration() * MILLIS).round() as i64
    }
    /// Whether the media is a live stream (no end; duration 0).
    pub fn is_live(&self) -> bool {
        self.0.is_live.get()
    }
    /// (stage 20) Whether the media can be sought in (Media3's `isCurrentMediaItemSeekable`): false until it is open,
    /// and for a stream read as it arrives (a live stream served as one progressive file: no length, no byte ranges),
    /// which [`seek_to`](Self::seek_to) and [`seek_to_millis`](Self::seek_to_millis) leave where it is.
    pub fn is_seekable(&self) -> bool {
        self.0.seekable.get()
    }
    /// Start of a live stream's seekable window (its DVR window), in ms; 0 otherwise.
    pub fn seekable_start_ms(&self) -> i64 {
        self.0.seekable_start_ms.get()
    }
    /// End of a live stream's seekable window (the live edge), in ms; 0 otherwise.
    pub fn seekable_end_ms(&self) -> i64 {
        self.0.seekable_end_ms.get()
    }
    /// Frames shown and dropped, and media buffered ahead, since the media opened: a snapshot read from the engine
    /// at each call (not a state: poll it). Zero without a media.
    pub fn stats(&self) -> PlaybackStats {
        let session = self.0.session.borrow().clone();
        session.map(|s| s.stats()).unwrap_or_default()
    }

    // ---- Callbacks ----

    /// Called when the end of the media is reached without looping, on the UI thread.
    pub fn on_playback_ended(&self) -> Option<Rc<dyn Fn()>> {
        self.0.on_playback_ended.borrow().clone()
    }
    pub fn set_on_playback_ended(&self, callback: Option<Rc<dyn Fn()>>) {
        *self.0.on_playback_ended.borrow_mut() = callback;
    }
    /// Called when a loop starts the media over, on the UI thread.
    pub fn on_restart(&self) -> Option<Rc<dyn Fn()>> {
        self.0.on_restart.borrow().clone()
    }
    pub fn set_on_restart(&self, callback: Option<Rc<dyn Fn()>>) {
        *self.0.on_restart.borrow_mut() = callback;
    }
    /// Called with each [`error`](Self::error) once it is set (with the final state), on the UI thread.
    pub fn on_error(&self) -> Option<Rc<dyn Fn(VideoPlayerError)>> {
        self.0.on_error.borrow().clone()
    }
    pub fn set_on_error(&self, callback: Option<Rc<dyn Fn(VideoPlayerError)>>) {
        *self.0.on_error.borrow_mut() = callback;
    }
    /// Called with [`current_index`](Self::current_index) when another item of the playlist starts, on the UI thread.
    pub fn on_item_changed(&self) -> Option<Rc<dyn Fn(i32)>> {
        self.0.on_item_changed.borrow().clone()
    }
    pub fn set_on_item_changed(&self, callback: Option<Rc<dyn Fn(i32)>>) {
        *self.0.on_item_changed.borrow_mut() = callback;
    }
    /// Called when playback reaches a timed metadata event of the stream, on the UI thread.
    pub fn on_timed_metadata(&self) -> Option<Rc<dyn Fn(TimedMetadata)>> {
        self.0.on_timed_metadata.borrow().clone()
    }
    pub fn set_on_timed_metadata(&self, callback: Option<Rc<dyn Fn(TimedMetadata)>>) {
        *self.0.on_timed_metadata.borrow_mut() = callback;
    }
    /// What receives every change of the discrete state ([`PlayerTrace::State`]) and every end, restart and item
    /// change, once each, as each step of the serialized queue settles (Nucleus's `@InternalMediaPlayerApi
    /// traceObserver`: for the conformance runners).
    pub fn trace_observer(&self) -> Option<Rc<dyn Fn(PlayerTrace)>> {
        self.0.trace_observer.borrow().clone()
    }
    pub fn set_trace_observer(&self, observer: Option<Rc<dyn Fn(PlayerTrace)>>) {
        *self.0.trace_observer.borrow_mut() = observer;
    }

    // ---- Tracks ----

    /// Plays `track`: that audio language, that video variant (no longer adaptive: see
    /// [`clear_track_selection`](Self::clear_track_selection)), those subtitles ([`cues`](Self::cues)). One that can't
    /// be played ([`MediaTrack::playable`]) isn't selected: what plays goes on.
    pub fn select_track(&self, track: &MediaTrack) {
        if self.0.disposed.get() || !track.playable {
            return;
        }
        let id = track.id.clone();
        self.0.post(move |i| {
            if let Some(s) = i.ready_session() {
                s.select_track(&id);
            }
        });
    }

    /// Back to the engine's choice for `type`: adaptive video, the default audio, no subtitles.
    pub fn clear_track_selection(&self, r#type: TrackType) {
        if self.0.disposed.get() {
            return;
        }
        if r#type == TrackType::TEXT {
            self.0.cues.set(Vec::new());
        }
        self.0.post(move |i| {
            if let Some(s) = i.ready_session() {
                s.clear_track_selection(r#type);
            }
        });
    }
}

#[kompoz_runtime::named]
impl MediaPlaybackState {
    // ---- Sources ----

    /// Opens `uri` (a URL, a file path or a `file:` URI), playing at once or paused at its start.
    ///
    /// Kotlin: `openUri(uri: String, initializeplayerState: InitialPlayerState = InitialPlayerState.PLAY)`
    pub fn open_uri(
        &self,
        uri: impl Into<String>,
        #[default(InitialPlayerState::PLAY)] initializeplayer_state: InitialPlayerState,
    ) {
        kompoz_runtime::named_args!(self.set_playlist(
            vec![MediaItem::new(uri)],
            start_index = 0,
            initializeplayer_state = initializeplayer_state
        ));
    }

    /// Opens `uri`, sending `headers` with every HTTP request for it (see [`MediaItem::headers`]).
    ///
    /// Kotlin: `openUri(uri: String, headers: Map<String, String>, initializeplayerState: InitialPlayerState = InitialPlayerState.PLAY)`
    pub fn open_uri_with_headers(
        &self,
        uri: impl Into<String>,
        headers: impl IntoIterator<Item = (String, String)>,
        #[default(InitialPlayerState::PLAY)] initializeplayer_state: InitialPlayerState,
    ) {
        let item = MediaItem { headers: headers.into_iter().collect(), ..MediaItem::new(uri) };
        kompoz_runtime::named_args!(self.set_playlist(
            vec![item],
            start_index = 0,
            initializeplayer_state = initializeplayer_state
        ));
    }

    /// Replaces the playlist with `items` and opens the one at `start_index`, playing at once or paused at its start.
    /// Each item then follows the previous one at its end (see [`repeat_mode`](Self::repeat_mode),
    /// [`shuffle`](Self::shuffle)); the next one is prepared ahead, so the switch is near gapless.
    ///
    /// Kotlin: `setPlaylist(items: List<MediaItem>, startIndex: Int = 0, initializeplayerState: InitialPlayerState = InitialPlayerState.PLAY)`
    pub fn set_playlist(
        &self,
        items: Vec<MediaItem>,
        #[default(0)] start_index: i32,
        #[default(InitialPlayerState::PLAY)] initializeplayer_state: InitialPlayerState,
    ) {
        let i = &self.0;
        if i.disposed.get() || items.is_empty() {
            return;
        }
        let start = start_index.clamp(0, items.len() as i32 - 1);
        i.queue.borrow_mut().set(items.clone(), start, i.shuffle.peek());
        i.playlist.set(items);
        i.want_playing.set(initializeplayer_state == InitialPlayerState::PLAY);
        i.open_index(start);
    }

    /// Opens a local file picked with FileKit. (stage 20) Where the app has FileKit (the crate's `filekit` feature,
    /// the umbrella's `filekit` library beside `media`).
    ///
    /// Kotlin: `openFile(file: PlatformFile, initializeplayerState: InitialPlayerState = InitialPlayerState.PLAY)`
    #[cfg(feature = "filekit")]
    pub fn open_file(
        &self,
        file: &PlatformFile,
        #[default(InitialPlayerState::PLAY)] initializeplayer_state: InitialPlayerState,
    ) {
        kompoz_runtime::named_args!(self.open_uri(file.get_uri(), initializeplayer_state = initializeplayer_state));
    }

    /// Opens a file bundled with the application (Android's `assets/`, the iOS app bundle).
    ///
    /// # Panics
    /// Where the platform has no bundled assets (Nucleus throws `UnsupportedOperationException`).
    ///
    /// Kotlin: `openAsset(fileName: String, initializeplayerState: InitialPlayerState = InitialPlayerState.PLAY)`
    pub fn open_asset(
        &self,
        file_name: &str,
        #[default(InitialPlayerState::PLAY)] initializeplayer_state: InitialPlayerState,
    ) {
        let Some(uri) = self.0.engine.asset_uri(file_name) else {
            panic!("openAsset is not supported on this platform");
        };
        kompoz_runtime::named_args!(self.open_uri(uri, initializeplayer_state = initializeplayer_state));
    }
}

impl MediaPlaybackState {
    /// Goes to the next item ([`shuffle`](Self::shuffle) and [`repeat_mode`](Self::repeat_mode) apply); nothing when
    /// there is none.
    pub fn next(&self) {
        let i = &self.0;
        if i.disposed.get() {
            return;
        }
        let next = i.next_index(i.index());
        if next >= 0 {
            i.open_index(next);
        }
    }

    /// Goes back to the previous item within the first [`PREVIOUS_RESTARTS_AFTER_MS`] of the current one, and to the
    /// start of the current one after that (or when it is the first).
    pub fn previous(&self) {
        let i = &self.0;
        if i.disposed.get() || i.index() < 0 {
            return;
        }
        let previous = i.previous_index(i.index());
        if previous < 0 || self.position_ms() > PREVIOUS_RESTARTS_AFTER_MS {
            self.seek_to_millis(0);
        } else {
            i.open_index(previous);
        }
    }

    /// Opens the item at `index` of the playlist, playing or paused as it was.
    pub fn skip_to(&self, index: i32) {
        let i = &self.0;
        let len = i.queue.borrow().items.len() as i32;
        if i.disposed.get() || index < 0 || index >= len {
            return;
        }
        i.open_index(index);
    }

    // ---- Transport ----

    /// Starts or resumes playback (from the start once the end was reached). (stage 20) After a
    /// [`stop`](Self::stop) that released the media (one that can't be sought in, or one still opening), the current
    /// item is opened anew from its start — a live stream's live edge, on a new connection —, loading meanwhile, as
    /// Media3's `prepare()` after `stop()`.
    pub fn play(&self) {
        let i = &self.0;
        if i.disposed.get() {
            return;
        }
        i.want_playing.set(true);
        if i.released_by_stop.get() {
            i.open_index(i.index());
            return;
        }
        if i.has_media.peek() {
            i.is_playing.set(true);
        }
        i.request_reconcile();
    }

    /// Pauses playback; the position then names the frame on screen.
    pub fn pause(&self) {
        let i = &self.0;
        if i.disposed.get() {
            return;
        }
        i.want_playing.set(false);
        i.is_playing.set(false);
        i.request_reconcile();
    }

    /// Pauses and goes back to the start. (stage 20) A media that can't be sought in
    /// ([`is_seekable`](Self::is_seekable) false: a live stream served as one progressive file) has no start to go
    /// back to: its session is released instead, as Media3's `ExoPlayer.stop()` releases the media and its loading,
    /// so its connection closes at once (the server's producer told so) — the same for a media still opening
    /// ([`is_loading`](Self::is_loading) before [`has_media`](Self::has_media)), whose seekability isn't known yet.
    /// The current item and the playlist stay ([`has_media`](Self::has_media) as it was, the position 0, not
    /// playing, no tracks), and [`play`](Self::play) opens it anew from its start (a live stream's live
    /// edge). A seekable media keeps its session: paused at its start, its first frame shown, played again at once.
    pub fn stop(&self) {
        let i = &self.0;
        if i.disposed.get() {
            return;
        }
        i.want_playing.set(false);
        i.is_playing.set(false);
        let opening = !i.has_media.peek() && i.is_loading.peek();
        if (i.has_media.peek() && !i.seekable.peek()) || opening {
            i.release_for_stop();
            return;
        }
        if i.has_media.peek() {
            i.slider_pos.set(0.0);
            i.current_time.set(0.0);
            i.pending_seek.set(0);
        }
        i.request_reconcile();
    }

    /// Seeks to `value`, a slider position between 0 and 1000 (the whole duration; a live stream's window).
    pub fn seek_to(&self, value: f32) {
        let i = &self.0;
        if i.disposed.get() || !i.has_media.peek() {
            return;
        }
        // (stage 20: an unseekable media isn't sought in: Media3's isCurrentMediaItemSeekable false)
        if !i.seekable.peek() {
            return;
        }
        let v = value.clamp(0.0, SLIDER_MAX);
        if i.engine_duration_ms.get() <= 0 {
            // A live stream seeks within its window (the slider spans it); without one, not at all.
            if let Some((first, last)) = i.live_window.get() {
                self.seek_to_millis(first + ((last - first) as f64 * v as f64 / SLIDER_MAX as f64).round() as i64);
            }
            return;
        }
        i.slider_pos.set(v);
        // In f64 and rounded: an f32 product truncated falls a millisecond short of a frame start (60 000 ms ×
        // 8.333333 / 1000 → 499, not 500).
        let target = (i.engine_duration_ms.get() as f64 * v as f64 / SLIDER_MAX as f64).round() as i64;
        // The position is that target from now on, the one the completed seek publishes again: it doesn't move
        // when the engine answers.
        i.current_time.set(target as f64 / MILLIS);
        i.pending_seek.set(target);
        i.request_reconcile();
    }

    /// Seeks to `position_ms`, clamped to the duration (a live stream's window).
    pub fn seek_to_millis(&self, position_ms: i64) {
        let i = &self.0;
        if i.disposed.get() || !i.has_media.peek() {
            return;
        }
        if !i.seekable.peek() {
            return;
        }
        if i.engine_duration_ms.get() <= 0 {
            let Some((first, last)) = i.live_window.get() else { return };
            let target = position_ms.clamp(first, last);
            i.current_time.set(target as f64 / MILLIS);
            i.slider_pos.set(window_slider(target, (first, last)));
            i.pending_seek.set(target);
            i.request_reconcile();
            return;
        }
        let total = i.engine_duration_ms.get();
        let target = position_ms.clamp(0, total.max(0));
        i.current_time.set(target as f64 / MILLIS);
        i.slider_pos.set(if total > 0 {
            (target as f32 / total as f32 * SLIDER_MAX).clamp(0.0, SLIDER_MAX)
        } else {
            0.0
        });
        i.pending_seek.set(target);
        i.request_reconcile();
    }

    /// Starts a user's seek (a slider's drag): moves the slider only, until [`seek_finished`](Self::seek_finished).
    pub fn seek_start(&self, value: f32) {
        self.0.user_dragging.set(true);
        self.0.slider_pos.set(value);
    }

    /// Seeks where a [`seek_start`](Self::seek_start)'s drag left the slider.
    pub fn seek_finished(&self) {
        self.seek_to(self.0.slider_pos.peek());
        self.0.user_dragging.set(false);
    }

    /// Plays from the start, from any state (the end included).
    pub fn restart(&self) {
        self.seek_to(0.0);
        self.play();
    }

    /// Clears [`error`](Self::error).
    pub fn clear_error(&self) {
        self.0.error.set(None);
    }

    /// Empties the platform's media cache, where it has one (Android, iOS).
    pub fn clear_cache(&self) {
        self.0.engine.clear_cache();
    }

    /// Releases the engine and every resource: the state must not be used afterwards. The release runs on the
    /// serialized queue after the commands queued before it (none of them reaches a released session), and nothing
    /// is handled after it.
    pub fn dispose(&self) {
        let i = &self.0;
        if i.disposed.replace(true) {
            return;
        }
        i.is_playing.set(false);
        i.post(|i| {
            i.drop_prepared();
            i.close_session();
            i.stopped.set(true);
            i.serial.close();
        });
    }
}

impl Drop for Inner {
    /// The last handle gone (disposed of or not): the engine is released now — the serialized queue that would
    /// have done it goes with the state (its coroutine holds the state weakly, as nothing else must keep it).
    fn drop(&mut self) {
        if !self.stopped.get() {
            self.disposed.set(true);
            self.drop_prepared();
            self.close_session();
            self.stopped.set(true);
            self.serial.close();
        }
    }
}

impl Inner {
    // ---- The serialized queue ----

    fn post(self: &Rc<Self>, f: impl FnOnce(&Rc<Inner>) + 'static) {
        if self.stopped.get() {
            return;
        }
        let id = self.next_post.get();
        self.next_post.set(id + 1);
        self.posts.borrow_mut().insert(id, Box::new(f));
        self.serial.push(Job::Post(id));
    }

    fn run_job(self: &Rc<Self>, job: Job) {
        match job {
            Job::Post(id) => {
                let f = self.posts.borrow_mut().remove(&id);
                if let Some(f) = f {
                    f(self);
                }
            }
            Job::Event { listener, generation, event } => self.handle_event(listener, generation, event),
        }
    }

    /// Runs `callback` as a coroutine of the state (on the UI thread, after the step under way).
    fn call_back(self: &Rc<Self>, callback: impl FnOnce() + 'static) {
        self.scope.launch(async move { callback() });
    }

    /// Emits the discrete state if it changed: at the end of each step of the serialized queue, so the trace is one
    /// entry per settled state, never a half-applied one.
    fn flush_trace(&self) {
        let Some(observer) = self.trace_observer.borrow().clone() else { return };
        // An open asked for and not taken up yet is loading, whatever of its reset the state shows already.
        let state = if self.served_request.get() != self.open_request.get() {
            PlayerTrace::State { has_media: false, is_loading: true, is_playing: false, error: None }
        } else {
            PlayerTrace::State {
                has_media: self.has_media.peek(),
                is_loading: self.is_loading.peek(),
                is_playing: self.is_playing.peek(),
                error: self.error.peek(),
            }
        };
        if self.last_traced.borrow().as_ref() != Some(&state) {
            *self.last_traced.borrow_mut() = Some(state.clone());
            observer(state);
        }
    }

    fn trace_event(&self, event: PlayerTrace) {
        self.flush_trace();
        let observer = self.trace_observer.borrow().clone();
        if let Some(observer) = observer {
            observer(event);
        }
    }

    fn index(&self) -> i32 {
        self.queue.borrow().index
    }

    fn set_index(&self, index: i32) {
        self.queue.borrow_mut().index = index;
    }

    fn next_index(&self, from: i32) -> i32 {
        self.queue.borrow().next(from, self.repeat.peek())
    }

    fn previous_index(&self, from: i32) -> i32 {
        self.queue.borrow().previous(from, self.repeat.peek())
    }

    fn item(&self, index: i32) -> Option<MediaItem> {
        self.queue.borrow().items.get(index as usize).cloned()
    }

    fn session(&self) -> Option<Rc<dyn PlaybackSession>> {
        self.session.borrow().clone()
    }

    fn ready_session(&self) -> Option<Rc<dyn PlaybackSession>> {
        if self.ready.get() { self.session() } else { None }
    }

    fn open_index(self: &Rc<Self>, target: i32) {
        let Some(item) = self.item(target) else { return };
        self.released_by_stop.set(false);
        self.set_index(target);
        self.current_index.set(target);
        self.open_request.set(self.open_request.get() + 1);
        self.reset_for_open();
        self.pending_seek.set(NO_SEEK);
        let request = self.open_request.get();
        self.post(move |i| {
            i.served_request.set(request);
            i.drop_prepared();
            i.open_on_serial(&item);
        });
    }

    fn reset_for_open(&self) {
        self.error.set(None);
        self.is_loading.set(true);
        self.has_media.set(false);
        self.is_playing.set(false);
        self.slider_pos.set(0.0);
        self.current_time.set(0.0);
        self.duration.set(0.0);
        self.video_width.set(0);
        self.video_height.set(0);
        self.tracks.set(Vec::new());
        self.cues.set(Vec::new());
        self.is_live.set(false);
        self.seekable.set(false);
        self.seekable_start_ms.set(0);
        self.seekable_end_ms.set(0);
        self.metadata.clear();
    }

    fn new_listener(&self) -> SessionListener {
        SessionListener::new(self.open_request.get(), self.serial.clone())
    }

    fn open_on_serial(self: &Rc<Self>, item: &MediaItem) {
        self.close_session();
        let listener = self.new_listener();
        let id = listener.id();
        let opened = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.engine.open(&item.uri, listener, &item.headers)
        }));
        match opened {
            Ok(session) => {
                // (a new media: what the tap kept is none of what is heard next)
                self.audio_tap.clear();
                session.set_audio_tap(self.audio_tap.clone());
                self.video_output.set(session.video_output());
                if let Some(output) = session.video_output() {
                    output.set_color_transform(self.color_transform.borrow().clone());
                    output.set_look(self.video_look.borrow().clone());
                }
                if let Some(surface) = self.native_surface.get() {
                    session.set_native_surface(Some(surface));
                }
                *self.session.borrow_mut() = Some(session);
                self.session_listener.set(id);
                self.start_ticker();
            }
            Err(panic) => {
                let message = panic_message(&panic);
                LOG.e(|| format!("open({}) panicked: {message}", item.uri));
                self.fail(SessionErrorKind::Unknown, message);
            }
        }
    }

    fn start_ticker(self: &Rc<Self>) {
        let weak: Weak<Inner> = Rc::downgrade(self);
        let tick = self.tick_ms.max(1) as u64;
        let job = self.scope.launch(async move {
            loop {
                delay_ms(tick).await;
                let Some(inner) = weak.upgrade() else { return };
                if !inner.tick() {
                    return;
                }
            }
        });
        *self.ticker.borrow_mut() = Some(job);
    }

    fn drop_prepared(&self) {
        let Some(p) = self.prepared.borrow_mut().take() else { return };
        if p.queued {
            p.session.clear_next();
        } else {
            p.session.release();
        }
    }

    /// Opens the next item paused, ahead of the end of the current one.
    fn prepare_next(self: &Rc<Self>) {
        // (Looping the item: it is its own next one.)
        if self.repeat.peek() == RepeatMode::ONE || self.prepared.borrow().is_some() {
            return;
        }
        let index = self.index();
        let next = self.next_index(index);
        if next < 0 || next == index {
            return;
        }
        let Some(current) = self.session() else { return };
        let (Some(next_item), current_item) = (self.item(next), self.item(index)) else { return };
        // (stage 21) A crossfade the engine doesn't do: the player overlaps two sessions, the next one its own.
        let own_fade = self.crossfade.peek().is_some() && !self.engine_crossfades.get();
        // Queued in the current session only with the same headers: its requests share them.
        if !own_fade && current.queues_next() && Some(&next_item.headers) == current_item.as_ref().map(|c| &c.headers) {
            // The engine goes on into it by itself, gaplessly.
            current.queue_next(&next_item.uri);
            *self.prepared.borrow_mut() = Some(Prepared {
                index: next,
                session: current,
                listener: self.session_listener.get(),
                queued: true,
                info: None,
                tracks: None,
            });
            return;
        }
        let listener = self.new_listener();
        let id = listener.id();
        let opened = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.engine.open(&next_item.uri, listener, &next_item.headers)
        }));
        match opened {
            Ok(session) => {
                session.set_audio_tap(self.audio_tap.clone());
                // (stage 21) Its sound opened on the device preferred, as the item before it is heard on
                if let Some(device) = self.preferred_audio_device.peek() {
                    session.set_preferred_audio_device(Some(&device));
                }
                *self.prepared.borrow_mut() =
                    Some(Prepared { index: next, session, listener: id, queued: false, info: None, tracks: None });
            }
            Err(panic) => LOG.w(|| format!("preparing item {next} panicked: {}", panic_message(&panic))),
        }
    }

    /// Moves to item `next` at the end of the current one: swaps the prepared session in when it is that item (ready
    /// already: no loading state in between), opens it otherwise.
    fn advance_to(self: &Rc<Self>, next: i32) {
        let taken = {
            let mut prepared = self.prepared.borrow_mut();
            if prepared.as_ref().is_some_and(|p| p.index == next && !p.queued) { prepared.take() } else { None }
        };
        if taken.is_none() {
            self.drop_prepared();
        }
        self.close_session();
        self.set_index(next);
        self.current_index.set(next);
        self.slider_pos.set(0.0);
        self.current_time.set(0.0);
        self.want_playing.set(true);
        match taken {
            None => {
                self.reset_for_open();
                if let Some(item) = self.item(next) {
                    self.open_on_serial(&item);
                }
            }
            Some(p) => self.swap_in(p),
        }
        self.trace_event(PlayerTrace::ItemChanged { index: next });
        self.item_changed(next);
    }

    /// The prepared session `p` made the current one (ready already: no loading state in between).
    fn swap_in(self: &Rc<Self>, p: Prepared) {
        self.video_output.set(p.session.video_output());
        if let Some(output) = p.session.video_output() {
            output.set_color_transform(self.color_transform.borrow().clone());
            output.set_look(self.video_look.borrow().clone());
        }
        if let Some(surface) = self.native_surface.get() {
            p.session.set_native_surface(Some(surface));
        }
        *self.session.borrow_mut() = Some(p.session);
        self.session_listener.set(p.listener);
        self.start_ticker();
        // (the previous item's tracks and cues aren't this one's)
        self.tracks.set(p.tracks.unwrap_or_default());
        self.cues.set(Vec::new());
        match p.info {
            Some(info) => {
                self.metadata.clear();
                self.ready(&info);
            }
            None => self.reset_for_open(),
        }
    }

    /// (stage 21) Starts a crossfade of the player's own: the current item goes on as it fades out (from `from_ms`,
    /// over `len_ms`), the prepared next one becomes the current one, fading in.
    fn start_fade(self: &Rc<Self>, from_ms: i64, len_ms: i64) {
        let Some(p) = self.prepared.borrow_mut().take() else { return };
        let Some(ending) = self.session.borrow_mut().take() else {
            p.session.release();
            return;
        };
        let next = p.index;
        let curve = self.crossfade.peek().map(|c| c.curve).unwrap_or_default();
        self.close_session();
        self.set_index(next);
        self.current_index.set(next);
        self.slider_pos.set(0.0);
        self.current_time.set(0.0);
        self.want_playing.set(true);
        self.fade_in_gain.set(0.0);
        let weak: Weak<Inner> = Rc::downgrade(self);
        let job = self.scope.launch(async move {
            loop {
                delay_ms(FADE_STEP_MS).await;
                let Some(inner) = weak.upgrade() else { return };
                if !inner.fade_step() {
                    return;
                }
            }
        });
        *self.fading_out.borrow_mut() = Some(FadingOut { session: ending, from_ms, len_ms, curve, job: Some(job) });
        self.swap_in(p);
        self.trace_event(PlayerTrace::ItemChanged { index: next });
        self.item_changed(next);
    }

    /// (stage 21) One step of the player's own crossfade: the two volumes along the curve, by where the item fading
    /// out is; false once it is over (that item released, the other at its full volume).
    fn fade_step(self: &Rc<Self>) -> bool {
        let x = {
            let fading = self.fading_out.borrow();
            let Some(f) = fading.as_ref() else { return false };
            let x = (f.session.position_ms() - f.from_ms) as f64 / f.len_ms.max(1) as f64;
            if x < 1.0 {
                let (out_gain, in_gain) = f.curve.gains(x);
                f.session.set_volume(self.volume.peek() * out_gain);
                self.fade_in_gain.set(in_gain);
            }
            x
        };
        if x >= 1.0 {
            self.end_fade();
        }
        if let Some(s) = self.session()
            && self.ready.get()
        {
            let volume = self.volume.peek() * self.fade_in_gain.get();
            if self.applied_volume.get() != volume {
                s.set_volume(volume);
                self.applied_volume.set(volume);
            }
        }
        x < 1.0
    }

    /// (stage 21) The player's own crossfade over: the item fading out released, the one fading in at its volume.
    fn end_fade(&self) {
        self.fade_in_gain.set(1.0);
        let Some(f) = self.fading_out.borrow_mut().take() else { return };
        if let Some(job) = f.job {
            job.cancel();
        }
        f.session.release();
    }

    fn item_changed(self: &Rc<Self>, index: i32) {
        if let Some(cb) = self.on_item_changed.borrow().clone() {
            self.call_back(move || cb(index));
        }
    }

    /// (stage 20) [`stop`](MediaPlaybackState::stop)'s release of the current session (and of the next item
    /// prepared): what is read says so at once, the engine is released on the serialized queue, after the commands
    /// queued before; the released session's events still queued are ignored from now on.
    fn release_for_stop(self: &Rc<Self>) {
        self.released_by_stop.set(true);
        self.pending_seek.set(NO_SEEK);
        self.is_loading.set(false);
        self.slider_pos.set(0.0);
        self.current_time.set(0.0);
        self.tracks.set(Vec::new());
        self.cues.set(Vec::new());
        self.post(|i| {
            // (a play() since: its open, queued after this, closes what this would)
            if i.released_by_stop.get() {
                i.drop_prepared();
                i.close_session();
            }
        });
    }

    fn close_session(&self) {
        self.picture_in_picture.set(false);
        if let Some(job) = self.ticker.borrow_mut().take() {
            job.cancel();
        }
        let session = self.session.borrow_mut().take();
        if let Some(s) = session {
            s.release();
        }
        self.session_listener.set(0);
        self.video_output.set(None);
        self.ready.set(false);
        self.ended.set(false);
        self.applied_playing.set(false);
        self.applied_volume.set(UNSET);
        *self.applied_audio_device.borrow_mut() = Some(None);
        self.audio_device_routed.set(false);
        self.applied_rate.set(UNSET);
        self.applied_seek_mode.set(None);
        self.applied_preserves_pitch.set(None);
        self.applied_skip_silence.set(None);
        *self.applied_effects.borrow_mut() = None;
        self.applied_looping.set(false);
        self.applied_crossfade.set(None);
        self.end_fade();
        self.engine_duration_ms.set(0);
        self.live_window.set(None);
        self.seek_hold_ticks.set(0);
    }

    // ---- Transport ----
    //
    // Public calls only record the intent and ask for a reconcile; the serialized queue applies the difference
    // between the intent and what the engine was told.

    fn request_reconcile(self: &Rc<Self>) {
        if self.reconcile_queued.replace(true) {
            return;
        }
        self.post(|i| i.reconcile());
    }

    /// Brings the engine to the intent: the settings, then pause, then the seek, then play.
    fn reconcile(self: &Rc<Self>) {
        self.reconcile_queued.set(false);
        let Some(s) = self.session() else { return };
        if !self.ready.get() {
            return;
        }
        let crossfade = self.crossfade.peek();
        if self.applied_crossfade.get() != Some(crossfade) {
            self.engine_crossfades.set(s.set_crossfade(crossfade) && crossfade.is_some());
            self.applied_crossfade.set(Some(crossfade));
        }
        let volume = self.volume.peek() * self.fade_in_gain.get();
        if let Some(f) = self.fading_out.borrow().as_ref()
            && self.applied_volume.get() != volume
        {
            let x = (f.session.position_ms() - f.from_ms) as f64 / f.len_ms.max(1) as f64;
            f.session.set_volume(self.volume.peek() * f.curve.gains(x).0);
        }
        if self.applied_volume.get() != volume {
            s.set_volume(volume);
            self.applied_volume.set(volume);
        }
        let device = self.preferred_audio_device.peek();
        if self.applied_audio_device.borrow().as_ref() != Some(&device) {
            let routed = s.set_preferred_audio_device(device.as_ref());
            self.audio_device_routed.set(routed && device.is_some());
            // (stage 21: the item fading out of a crossfade of the player's own moves with it)
            if let Some(f) = self.fading_out.borrow().as_ref() {
                f.session.set_preferred_audio_device(device.as_ref());
            }
            *self.applied_audio_device.borrow_mut() = Some(device);
        }
        let rate = self.speed.peek();
        if self.applied_rate.get() != rate {
            s.set_rate(rate);
            self.applied_rate.set(rate);
        }
        let pitch = self.preserves_pitch.peek();
        if self.applied_preserves_pitch.get() != Some(pitch) {
            s.set_preserves_pitch(pitch);
            self.applied_preserves_pitch.set(Some(pitch));
        }
        let skip = self.skip_silence.peek();
        if self.applied_skip_silence.get() != Some(skip) {
            s.set_skip_silence(skip);
            self.applied_skip_silence.set(Some(skip));
        }
        let effects = (self.loudness.peek(), self.equalizer.peek());
        if self.applied_effects.borrow().as_ref() != Some(&effects) {
            s.set_audio_effects(effects.0, &effects.1);
            *self.applied_effects.borrow_mut() = Some(effects);
        }
        let mode = self.seek_mode.peek();
        if self.applied_seek_mode.get() != Some(mode) {
            s.set_seek_mode(mode);
            self.applied_seek_mode.set(Some(mode));
        }
        let looping = self.repeat.peek() == RepeatMode::ONE;
        if s.loops_natively() && self.applied_looping.get() != looping {
            s.set_looping(looping);
            self.applied_looping.set(looping);
        }
        let play = self.want_playing.get();
        if !play && self.applied_playing.get() {
            if let Some(f) = self.fading_out.borrow().as_ref() {
                f.session.pause();
            }
            s.pause();
            self.applied_playing.set(false);
            self.pause_settle_ticks.set(PAUSE_SETTLE_TICKS);
        }
        let seek = self.pending_seek.replace(NO_SEEK);
        if seek != NO_SEEK && (self.engine_duration_ms.get() > 0 || self.live_window.get().is_some()) {
            self.ended.set(false);
            self.seek_on_serial(seek);
        }
        if play && !self.applied_playing.get() {
            if self.ended.replace(false) {
                self.seek_on_serial(0);
                self.slider_pos.set(0.0);
                self.current_time.set(0.0);
            }
            if let Some(f) = self.fading_out.borrow().as_ref() {
                f.session.play();
            }
            s.play();
            self.applied_playing.set(true);
        }
        self.is_playing.set(self.applied_playing.get());
    }

    fn seek_on_serial(&self, position_ms: i64) {
        let Some(s) = self.session() else { return };
        // (stage 21: a seek during a crossfade of the player's own is one in the item fading in: the other gone)
        if self.fading_out.borrow().is_some() {
            self.end_fade();
            let volume = self.volume.peek();
            s.set_volume(volume);
            self.applied_volume.set(volume);
        }
        self.seek_hold_ticks.set(SEEK_HOLD_TICKS);
        self.pause_settle_ticks.set(0);
        let target = match self.live_window.get() {
            Some((first, last)) if self.engine_duration_ms.get() <= 0 => position_ms.clamp(first, last),
            _ => position_ms.clamp(0, self.engine_duration_ms.get().max(0)),
        };
        self.seek_target_ms.set(target);
        s.seek_to(target);
    }

    // ---- Engine events ----

    fn is_current(&self, listener: u64, generation: u64) -> bool {
        !self.disposed.get()
            && !self.released_by_stop.get()
            && generation == self.open_request.get()
            && listener != 0
            && listener == self.session_listener.get()
    }

    fn is_prepared(&self, listener: u64, generation: u64) -> bool {
        !self.disposed.get()
            && !self.released_by_stop.get()
            && generation == self.open_request.get()
            && self.prepared.borrow().as_ref().is_some_and(|p| !p.queued && p.listener == listener)
    }

    fn handle_event(self: &Rc<Self>, listener: u64, generation: u64, event: SessionEvent) {
        match event {
            SessionEvent::Ready(info) => {
                if self.is_prepared(listener, generation)
                    && let Some(p) = self.prepared.borrow_mut().as_mut()
                {
                    p.info = Some(info.clone());
                }
                if self.is_current(listener, generation) {
                    self.ready(&info);
                }
            }
            SessionEvent::Error(kind, message) => {
                // A next item that fails while prepared is opened again at its turn, and reports its error then.
                if self.is_prepared(listener, generation) {
                    self.drop_prepared();
                }
                if self.is_current(listener, generation) {
                    self.fail(kind, message);
                }
            }
            SessionEvent::Tracks(tracks) if self.is_prepared(listener, generation) => {
                if let Some(p) = self.prepared.borrow_mut().as_mut() {
                    p.tracks = Some(tracks);
                }
            }
            _ if !self.is_current(listener, generation) => {}
            SessionEvent::ItemTransition(info) => self.item_transition(&info),
            SessionEvent::MediaInfoChanged(info) => {
                if self.ready.get() {
                    self.apply_info(&info);
                    self.publish_position((self.current_time.peek() * MILLIS).round() as i64);
                }
            }
            SessionEvent::Tracks(tracks) => self.tracks.set(tracks),
            SessionEvent::Cues(cues) => self.cues.set(cues),
            SessionEvent::TimedMetadata(metadata) => {
                if let Some(cb) = self.on_timed_metadata.borrow().clone() {
                    self.call_back(move || cb(metadata));
                }
            }
            SessionEvent::Buffering(buffering) => {
                if self.ready.get() {
                    self.is_loading.set(buffering);
                }
            }
            SessionEvent::SeekCompleted(position_ms) => {
                // The contract's position after a seek is the one asked for, to the millisecond: engines land
                // within a frame of it and report that differently. A newer seek still waiting to be applied owns the
                // position: publishing this one would move the slider back to a target the user already left.
                if self.pending_seek.get() != NO_SEEK {
                    return;
                }
                self.seek_hold_ticks.set(0);
                // A key-frame seek lands where the key frame is: that is the position.
                let key_frame = self.applied_seek_mode.get() == Some(SeekMode::CLOSEST_SYNC)
                    && self.session().is_some_and(|s| s.seeks_to_key_frames());
                if !self.user_dragging.peek() {
                    self.publish_position(if key_frame { position_ms } else { self.seek_target_ms.get() });
                }
            }
            SessionEvent::Ended => self.ended(),
            SessionEvent::Looped => self.looped(),
            SessionEvent::PausedByEngine => {
                if !self.ready.get() || self.ended.get() {
                    return;
                }
                self.want_playing.set(false);
                self.applied_playing.set(false);
                self.is_playing.set(false);
            }
            SessionEvent::VideoSize(width, height) => self.video_size(width, height),
            SessionEvent::PictureInPicture(active) => self.picture_in_picture.set(active),
        }
    }

    fn ready(self: &Rc<Self>, info: &MediaInfo) {
        if self.ready.replace(true) {
            return;
        }
        self.apply_info(info);
        if self.engine_duration_ms.get() <= 0
            && let Some(s) = self.session()
        {
            self.update_live_window(&*s);
        }
        // Applied before the media is published: a reader that sees it ready sees its playing state with it (an
        // open with PLAY is playing at once).
        self.reconcile();
        self.is_loading.set(false);
        self.has_media.set(true);
    }

    /// The engine went on into the item it had queued, in the same session: no loading in between.
    fn item_transition(self: &Rc<Self>, info: &MediaInfo) {
        let queued = self.prepared.borrow().as_ref().filter(|p| p.queued).map(|p| p.index);
        let next = queued.unwrap_or_else(|| self.next_index(self.index()));
        *self.prepared.borrow_mut() = None;
        if next < 0 {
            return;
        }
        self.set_index(next);
        self.current_index.set(next);
        self.ended.set(false);
        self.seek_hold_ticks.set(0);
        self.pause_settle_ticks.set(0);
        self.metadata.clear();
        self.apply_info(info);
        self.publish_position(0);
        self.trace_event(PlayerTrace::ItemChanged { index: next });
        self.item_changed(next);
    }

    fn apply_info(&self, info: &MediaInfo) {
        let duration = info.duration_ms.max(0);
        self.engine_duration_ms.set(duration);
        self.seekable.set(info.seekable);
        self.duration.set(duration as f64 / MILLIS);
        let m = &self.metadata;
        m.set_title(info.title.clone());
        m.set_duration((duration > 0).then_some(duration));
        m.set_mime_type(info.mime_type.clone());
        m.set_bitrate(info.bitrate);
        m.set_frame_rate(info.frame_rate);
        m.set_audio_channels(info.audio_channels);
        m.set_audio_sample_rate(info.audio_sample_rate);
        self.video_size(info.width, info.height);
    }

    fn video_size(&self, width: i32, height: i32) {
        self.metadata.set_width((width > 0).then_some(width));
        self.metadata.set_height((height > 0).then_some(height));
        self.video_width.set(width.max(0));
        self.video_height.set(height.max(0));
    }

    /// A native loop wrapped: the same bookkeeping as the seek-back loop, without the seek.
    fn looped(self: &Rc<Self>) {
        if !self.ready.get() {
            return;
        }
        self.seek_hold_ticks.set(0);
        self.publish_position(0);
        self.trace_event(PlayerTrace::Restarted);
        if let Some(cb) = self.on_restart.borrow().clone() {
            self.call_back(move || cb());
        }
    }

    fn ended(self: &Rc<Self>) {
        if !self.ready.get() || self.ended.get() {
            return;
        }
        let looping = self.repeat.peek() == RepeatMode::ONE;
        let index = self.index();
        let next = if looping { -1 } else { self.next_index(index) };
        if next >= 0 && next != index {
            self.advance_to(next);
            return;
        }
        if looping || next == index {
            self.seek_on_serial(0);
            if let Some(s) = self.session() {
                s.play();
            }
            self.slider_pos.set(0.0);
            self.current_time.set(0.0);
            self.want_playing.set(true);
            self.applied_playing.set(true);
            self.is_playing.set(true);
            self.trace_event(PlayerTrace::Restarted);
            if let Some(cb) = self.on_restart.borrow().clone() {
                self.call_back(move || cb());
            }
        } else {
            self.ended.set(true);
            self.want_playing.set(false);
            if let Some(s) = self.session() {
                s.pause();
            }
            self.applied_playing.set(false);
            self.is_playing.set(false);
            self.slider_pos.set(SLIDER_MAX);
            self.current_time.set(self.duration.peek());
            self.trace_event(PlayerTrace::Ended);
            if let Some(cb) = self.on_playback_ended.borrow().clone() {
                self.call_back(move || cb());
            }
        }
    }

    fn fail(self: &Rc<Self>, kind: SessionErrorKind, message: String) {
        LOG.w(|| format!("playback error ({kind:?}): {message}"));
        self.close_session();
        self.want_playing.set(false);
        // The other states first: whoever sees the error sees the final state with it.
        self.is_loading.set(false);
        self.is_playing.set(false);
        self.has_media.set(false);
        let failure = match kind {
            SessionErrorKind::Source => VideoPlayerError::SourceError { message },
            SessionErrorKind::Network => VideoPlayerError::NetworkError { message },
            SessionErrorKind::Codec => VideoPlayerError::CodecError { message },
            SessionErrorKind::Unknown => VideoPlayerError::UnknownError { message },
        };
        self.error.set(Some(failure.clone()));
        if let Some(cb) = self.on_error.borrow().clone() {
            self.call_back(move || cb(failure));
        }
    }

    // ---- Position ----

    /// One tick of the position; false once there is no session (the ticker stops).
    fn tick(self: &Rc<Self>) -> bool {
        // (released by stop(): the position stays at its 0 until the release on the queue stops the ticker)
        if self.released_by_stop.get() {
            return false;
        }
        let Some(s) = self.session() else { return false };
        if self.seek_hold_ticks.get() > 0 {
            self.seek_hold_ticks.set(self.seek_hold_ticks.get() - 1);
        } else if !self.ready.get() || self.ended.get() || self.user_dragging.peek() {
        } else if self.applied_playing.get() {
            if self.engine_duration_ms.get() <= 0 {
                self.update_live_window(&*s);
            }
            let position = s.position_ms();
            self.publish_position(position);
            let duration = self.engine_duration_ms.get();
            let overlap_ms = self.crossfade.peek().and_then(|c| c.overlap_us()).map_or(0, |us| us / 1000);
            if duration > 0 && duration - position <= PRELOAD_MS + overlap_ms {
                self.prepare_next();
            }
            // (stage 21: the player's own crossfade, the next item ready in its session)
            if overlap_ms > 0
                && !self.engine_crossfades.get()
                && duration > 0
                && duration - position <= overlap_ms
                && self.fading_out.borrow().is_none()
                && self.prepared.borrow().as_ref().is_some_and(|p| !p.queued && p.info.is_some())
            {
                self.start_fade(duration - overlap_ms.min(duration), overlap_ms.min(duration));
                return true;
            }
        } else if self.pause_settle_ticks.get() > 0 {
            self.pause_settle_ticks.set(self.pause_settle_ticks.get() - 1);
            // Paused, the position is the frame on screen: they must name the same frame.
            self.publish_position(s.displayed_frame_ms().unwrap_or_else(|| s.position_ms()));
        }
        true
    }

    /// A live stream's window, as the engine has it now.
    fn update_live_window(&self, s: &dyn PlaybackSession) {
        let window = s.seekable_ms().filter(|w| w.end() > w.start()).map(|w| (*w.start(), *w.end()));
        self.live_window.set(window);
        self.is_live.set(true);
        self.seekable_start_ms.set(window.map_or(0, |w| w.0));
        self.seekable_end_ms.set(window.map_or(0, |w| w.1));
    }

    fn publish_position(&self, position_ms: i64) {
        let duration = self.engine_duration_ms.get();
        if duration <= 0
            && let Some(window) = self.live_window.get()
        {
            self.current_time.set(position_ms as f64 / MILLIS);
            self.slider_pos.set(window_slider(position_ms, window));
            return;
        }
        let pos = position_ms.clamp(0, if duration > 0 { duration } else { i64::MAX });
        self.current_time.set(pos as f64 / MILLIS);
        self.slider_pos.set(if duration > 0 {
            (pos as f32 / duration as f32 * SLIDER_MAX).clamp(0.0, SLIDER_MAX)
        } else {
            0.0
        });
    }
}

fn window_slider(position_ms: i64, (first, last): (i64, i64)) -> f32 {
    ((position_ms - first) as f32 / (last - first) as f32 * SLIDER_MAX).clamp(0.0, SLIDER_MAX)
}

fn panic_message(panic: &Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = panic.downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = panic.downcast_ref::<String>() {
        s.clone()
    } else {
        "the engine failed to open the media".to_string()
    }
}
