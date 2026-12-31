//! KompozR's audio player: the API of Nucleus's audio-player (dev.nucleusframework's `AudioPlayer`), sound played
//! with the platform's own decoders over kompoz-media-engine's playback — the same engines as the video player's
//! (GStreamer on Linux, Media3 on Android, Media Foundation on Windows, AVFoundation on macOS, an `<audio>`-like
//! `<video>` on the web), asked for the sound only (`create_media_playback_state(audio_only = true)`), so the same
//! sources open and behave the same way to the millisecond. MP3, AAC (M4A), WAV and FLAC play everywhere (where the
//! system has the decoder: Linux's GStreamer plugins).
//!
//! ```ignore
//! let player = AudioPlayer::new(AudioMode::default(), CacheConfig::default());
//! player.play_url("https://example.com/track.mp3", false);
//! // …
//! player.release();
//! ```
//!
//! In a composition, [`remember_audio_player_live_state`] makes and remembers one, released with the composition,
//! and reads its state (the caller recomposes as it plays).
//!
//! The player lives on the UI thread, as every KompozR state does (Nucleus's is callable from any thread: its
//! states are snapshot states guarded by its own serialized context; KompozR's states are the UI thread's).

#![allow(non_snake_case)]

use kompoz_media_engine::{
    AudioMode, CacheConfig, InitialPlayerState, MediaItem, MediaPlaybackState, MediaTrack, RepeatMode,
    VideoPlayerError, create_media_playback_state,
};
use kompoz_runtime::{DisposableEffect, kompozable, on_dispose, remember_keyed};
use std::fmt;
use std::rc::Rc;

/// What an [`AudioPlayer`] is doing (Nucleus's `AudioPlayerState`).
///
/// Kotlin: `AudioPlayerState`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(clippy::upper_case_acronyms)]
pub enum AudioPlayerState {
    /// Playing.
    PLAYING,
    /// Media is loaded and stands still: paused, stopped, or at its end.
    PAUSED,
    /// Opening the media, or waiting for data.
    BUFFERING,
    /// No media: never opened, failed, or released.
    IDLE,
}

impl fmt::Display for AudioPlayerState {
    /// Kotlin's `toString` of an enum entry: its name.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// Receives an [`AudioPlayer`]'s failures (Nucleus's fun interface `ErrorListener`).
///
/// Kotlin: `ErrorListener`
pub trait ErrorListener {
    /// Playback failed; `message` says why.
    fn on_error(&self, message: Option<String>);
}

/// Kotlin's SAM conversion: a lambda `{ message -> … }` is an `ErrorListener`.
impl<F: Fn(Option<String>)> ErrorListener for F {
    fn on_error(&self, message: Option<String>) {
        self(message)
    }
}

/// Plays audio with the platform's own decoders (Nucleus's `AudioPlayer`): see the crate's documentation. A class:
/// clones are the same player. Release it when done ([`release`](Self::release)); in a composition
/// [`remember_audio_player_live_state`] does.
///
/// The state reads ([`state`](Self::state), [`position_ms`](Self::position_ms), …) are snapshot states: a
/// composition reading them recomposes as they change.
///
/// Kotlin: `AudioPlayer`
#[derive(Clone)]
pub struct AudioPlayer {
    playback: MediaPlaybackState,
}

impl PartialEq for AudioPlayer {
    fn eq(&self, other: &Self) -> bool {
        self.playback == other.playback
    }
}

impl fmt::Debug for AudioPlayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AudioPlayer").field("state", &self.state()).finish()
    }
}

/// Kotlin's constructor: the platform's engine, the sound only.
///
/// Kotlin: `AudioPlayer(audioMode: AudioMode = AudioMode(), cacheConfig: CacheConfig = CacheConfig())`
#[kompoz_runtime::named(type)]
pub fn AudioPlayer(
    #[default(AudioMode::default())] audio_mode: AudioMode,
    #[default(CacheConfig::default())] cache_config: CacheConfig,
) -> AudioPlayer {
    AudioPlayer::new(audio_mode, cache_config)
}

impl AudioPlayer {
    /// A player on the platform's engine, asked for the sound only.
    pub fn new(audio_mode: AudioMode, cache_config: CacheConfig) -> AudioPlayer {
        let playback = kompoz_runtime::named_args!(create_media_playback_state(
            audio_mode = audio_mode,
            cache_config = cache_config,
            audio_only = true
        ));
        AudioPlayer { playback }
    }

    /// A player of `playback` (another engine's: a test's, a conformance runner's).
    pub fn with_playback(playback: MediaPlaybackState) -> AudioPlayer {
        AudioPlayer { playback }
    }

    /// The playback this player drives (Nucleus's `@InternalMediaPlayerApi` `playback`: for KompozR's own modules —
    /// a media session of it — and conformance runners).
    pub fn playback(&self) -> MediaPlaybackState {
        self.playback.clone()
    }

    /// What the player is doing now.
    pub fn state(&self) -> AudioPlayerState {
        let p = &self.playback;
        if p.is_loading() {
            AudioPlayerState::BUFFERING
        } else if p.is_playing() {
            AudioPlayerState::PLAYING
        } else if p.has_media() {
            AudioPlayerState::PAUSED
        } else {
            AudioPlayerState::IDLE
        }
    }

    /// Whether the media is playing (or about to, once its data arrives).
    pub fn is_playing(&self) -> bool {
        self.playback.is_playing()
    }

    /// Position in milliseconds; 0 without media.
    pub fn position_ms(&self) -> i64 {
        self.playback.position_ms()
    }

    /// Duration in milliseconds; 0 without media, or when unknown (live streams).
    pub fn duration_ms(&self) -> i64 {
        self.playback.duration_ms()
    }

    /// The last failure, until the next [`play_url`](Self::play_url).
    pub fn error(&self) -> Option<VideoPlayerError> {
        self.playback.error()
    }

    /// Output gain, `0..=1` ([`set_volume`](Self::set_volume)).
    pub fn volume(&self) -> f32 {
        self.playback.volume()
    }

    /// Playback rate, `0.25..=2` ([`set_rate`](Self::set_rate)).
    pub fn rate(&self) -> f32 {
        self.playback.playback_speed()
    }

    /// Whether the media restarts from the beginning at its end.
    pub fn r#loop(&self) -> bool {
        self.playback.r#loop()
    }

    pub fn set_loop(&self, value: bool) {
        self.playback.set_loop(value);
    }

    /// The items [`play_items`](Self::play_items) gave; one item after [`play_url`](Self::play_url).
    pub fn playlist(&self) -> Vec<MediaItem> {
        self.playback.playlist()
    }

    /// Index in [`playlist`](Self::playlist) of the item playing, or -1.
    pub fn current_index(&self) -> i32 {
        self.playback.current_index()
    }

    /// What happens at the end of an item.
    pub fn repeat_mode(&self) -> RepeatMode {
        self.playback.repeat_mode()
    }

    pub fn set_repeat_mode(&self, value: RepeatMode) {
        self.playback.set_repeat_mode(value);
    }

    /// Plays the playlist in a random order, each item once per pass.
    pub fn shuffle(&self) -> bool {
        self.playback.shuffle()
    }

    pub fn set_shuffle(&self, value: bool) {
        self.playback.set_shuffle(value);
    }

    /// Called with [`current_index`](Self::current_index) when another item starts, on the UI thread.
    pub fn on_item_changed(&self) -> Option<Rc<dyn Fn(i32)>> {
        self.playback.on_item_changed()
    }

    pub fn set_on_item_changed(&self, value: Option<Rc<dyn Fn(i32)>>) {
        self.playback.set_on_item_changed(value);
    }

    /// Whether the media is a live stream (a radio): no duration, [`seek_to`](Self::seek_to) within its window only.
    pub fn is_live(&self) -> bool {
        self.playback.is_live()
    }

    /// The media's tracks; an audio player selects among the audio ones.
    pub fn tracks(&self) -> Vec<MediaTrack> {
        self.playback.tracks()
    }

    /// Plays `track` (an audio language of the media).
    pub fn select_track(&self, track: &MediaTrack) {
        self.playback.select_track(track);
    }

    /// Goes to the next item.
    pub fn next(&self) {
        self.playback.next();
    }

    /// Goes back to the previous item in its first seconds, to the start of the current one after.
    pub fn previous(&self) {
        self.playback.previous();
    }

    /// Opens the item at `index` of the playlist.
    pub fn skip_to(&self, index: i32) {
        self.playback.skip_to(index);
    }

    /// Resumes playback (from the start once the end was reached).
    ///
    /// Kotlin: `play()`
    pub fn play(&self) {
        self.playback.play();
    }

    /// Pauses, keeping the position.
    pub fn pause(&self) {
        self.playback.pause();
    }

    /// Pauses and goes back to the start. (stage 20) A stream that can't be sought in (a live stream served as one
    /// progressive file) or one still opening is released instead — its connection closed at once, as Media3's
    /// `ExoPlayer.stop()` —, the item kept, and [`play`](Self::play) opens it anew from its start (its live edge).
    pub fn stop(&self) {
        self.playback.stop();
    }

    /// Seeks to `time` milliseconds, clamped to the duration.
    pub fn seek_to(&self, time: i64) {
        self.playback.seek_to_millis(time);
    }

    /// Sets the output gain, clamped to `0..=1`; it does not change the system volume.
    pub fn set_volume(&self, volume: f32) {
        self.playback.set_volume(volume);
    }

    /// (stage 21) Sends the sound to `device` (none: the system's default, followed as it changes), Media3's
    /// `setPreferredAudioDevice`; the devices are kompoz-audio's `AudioManager.getDevices`.
    pub fn set_preferred_audio_device(&self, device: Option<kompoz_media_engine::AudioDeviceInfo>) {
        self.playback.set_preferred_audio_device(device);
    }

    /// The output device preferred, if one is.
    pub fn preferred_audio_device(&self) -> Option<kompoz_media_engine::AudioDeviceInfo> {
        self.playback.preferred_audio_device()
    }

    /// Sets the playback rate, clamped to `0.25..=2`.
    pub fn set_rate(&self, rate: f32) {
        self.playback.set_playback_speed(rate);
    }

    /// Position in milliseconds, or none without media.
    pub fn current_position(&self) -> Option<i64> {
        self.playback.has_media().then(|| self.position_ms())
    }

    /// Duration in milliseconds, or none without media or when unknown.
    pub fn current_duration(&self) -> Option<i64> {
        let d = self.duration_ms();
        (self.playback.has_media() && d > 0).then_some(d)
    }

    /// The current [`state`](Self::state).
    pub fn current_player_state(&self) -> AudioPlayerState {
        self.state()
    }

    /// The current [`volume`](Self::volume).
    pub fn current_volume(&self) -> f32 {
        self.volume()
    }

    /// Receives every failure from now on (on the UI thread); none stops.
    ///
    /// Kotlin: `setOnErrorListener(listener: ErrorListener?)`
    pub fn set_on_error_listener(&self, listener: Option<Rc<dyn ErrorListener>>) {
        self.playback.set_on_error(listener.map(|l| {
            Rc::new(move |e: VideoPlayerError| l.on_error(Some(e.message()))) as Rc<dyn Fn(VideoPlayerError)>
        }));
    }

    /// Releases the player's engine; the player must not be used afterwards.
    pub fn release(&self) {
        self.playback.dispose();
    }
}

#[kompoz_runtime::named]
impl AudioPlayer {
    /// Opens `url` and plays it from the start: an `http(s)` URL, a file path, a `file:` URI, or a resource's URI
    /// (`Res.getUri("files/track.mp3")`). `loop`: restart from the beginning at the end, until
    /// [`stop`](Self::stop) or the next URL played.
    ///
    /// Kotlin: `play(url: String, loop: Boolean = false)`
    pub fn play_url(&self, url: impl Into<String>, #[default(false)] r#loop: bool) {
        // Open first: the state is then "loading" when the loop change is applied, so no stale state of the
        // previous source is published in between.
        kompoz_runtime::named_args!(self.playback.open_uri(url, initializeplayer_state = InitialPlayerState::PLAY));
        self.playback.set_loop(r#loop);
    }

    /// Plays `items` from `start_index`, each after the previous one, prepared ahead for a near-gapless switch.
    ///
    /// Kotlin: `play(items: List<MediaItem>, startIndex: Int = 0)`
    pub fn play_items(&self, items: Vec<MediaItem>, #[default(0)] start_index: i32) {
        kompoz_runtime::named_args!(self.playback.set_playlist(
            items,
            start_index = start_index,
            initializeplayer_state = InitialPlayerState::PLAY
        ));
    }
}

/// A snapshot of an [`AudioPlayer`], for display (Nucleus's `ComposeAudioPlayerLiveState`).
///
/// Kotlin: `ComposeAudioPlayerLiveState(player: AudioPlayer, state: AudioPlayerState, volume: Float, position: Long, duration: Long)`
#[derive(Clone, Debug, PartialEq, kompoz_runtime::KotlinProperties)]
pub struct ComposeAudioPlayerLiveState {
    pub player: AudioPlayer,
    pub state: AudioPlayerState,
    pub volume: f32,
    pub position: i64,
    pub duration: i64,
}

/// Makes and remembers an [`AudioPlayer`], released when the composable leaves the composition (or made again when
/// `audio_mode` or `cache_config` change), and reads its state: the caller recomposes as the player plays.
///
/// Kotlin: `rememberAudioPlayerLiveState(audioMode: AudioMode = AudioMode(), cacheConfig: CacheConfig = CacheConfig()): ComposeAudioPlayerLiveState`
#[kompozable]
pub fn remember_audio_player_live_state(
    #[default(AudioMode::default())] audio_mode: AudioMode,
    #[default(CacheConfig::default())] cache_config: CacheConfig,
) -> ComposeAudioPlayerLiveState {
    let player = remember_keyed((audio_mode, cache_config), || AudioPlayer::new(audio_mode, cache_config));
    let released = player.clone();
    DisposableEffect(player.clone(), move || on_dispose(move || released.release()));
    ComposeAudioPlayerLiveState {
        state: player.state(),
        volume: player.volume(),
        position: player.position_ms(),
        duration: player.duration_ms(),
        player,
    }
}

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        AudioPlayer, AudioPlayerState, ComposeAudioPlayerLiveState, ErrorListener, remember_audio_player_live_state,
    };
}

// (stage 17 K10) Kotlin's `toString()` of the crate's enums, generated by `cargo xtask kotlin-index`.
mod kotlin_names;
