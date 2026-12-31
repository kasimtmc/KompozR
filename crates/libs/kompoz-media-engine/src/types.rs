//! The values of the playback API (Nucleus's media-engine data classes, enums and sealed classes): a playlist's
//! items and what happens at their end, the media's tracks, where seeks land, how the audio mixes with other apps',
//! the on-disk cache, the audio effects' bands, timed metadata, playback statistics, the errors, and the trace the
//! conformance runners compare.

#![allow(non_snake_case)]

use kompoz_runtime::KotlinProperties;
use kompoz_runtime::kt::KtMap;
use std::collections::BTreeMap;
use std::fmt;

/// One entry of a playlist ([`MediaPlaybackState::set_playlist`](crate::MediaPlaybackState::set_playlist)): what to
/// open, and what the system's media controls show while it plays. `headers` go with every HTTP request for `uri`
/// (and, for HLS / DASH, its playlists and segments): `Authorization`, `Cookie`, `User-Agent`, …
///
/// Kotlin: `MediaItem(uri: String, title: String? = null, artist: String? = null, artworkUri: String? = null, headers: Map<String, String> = emptyMap())`
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, KotlinProperties)]
pub struct MediaItem {
    /// A URL, a file path or a `file:` URI, as [`open_uri`](crate::MediaPlaybackState::open_uri) takes.
    pub uri: String,
    /// Shown by the system's media controls; the media's own title when none.
    pub title: Option<String>,
    /// Shown by the system's media controls.
    pub artist: Option<String>,
    /// An image shown by the system's media controls.
    pub artwork_uri: Option<String>,
    /// HTTP request headers sent with every request for `uri`.
    pub headers: BTreeMap<String, String>,
}

impl MediaItem {
    /// An item of `uri` alone (Kotlin's `MediaItem(uri)`).
    pub fn new(uri: impl Into<String>) -> MediaItem {
        MediaItem { uri: uri.into(), ..MediaItem::default() }
    }
}

/// A playlist's item (Kotlin's constructor: `MediaItem("a.mp4", title = "A", headers = mapOf("Cookie" to "…"))`;
/// its headers Kotlin's map, kept in the item's `BTreeMap`).
#[kompoz_runtime::named(type)]
pub fn MediaItem(
    uri: impl Into<String>,
    #[default(None)] title: Option<String>,
    #[default(None)] artist: Option<String>,
    #[default(None)] artwork_uri: Option<String>,
    #[default(KtMap::new())] headers: KtMap<String, String>,
) -> MediaItem {
    MediaItem { uri: uri.into(), title, artist, artwork_uri, headers: headers.into_iter().collect() }
}

/// What happens at the end of an item (Nucleus's `RepeatMode`).
///
/// Kotlin: `RepeatMode`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[allow(clippy::upper_case_acronyms)]
pub enum RepeatMode {
    /// The next item plays; the playlist stops after the last one.
    #[default]
    OFF,
    /// The current item starts over, forever ([`loop`](crate::MediaPlaybackState::r#loop)).
    ONE,
    /// The next item plays; the first one follows the last one.
    ALL,
}

/// Where a seek lands: what [`seek_mode`](crate::MediaPlaybackState::seek_mode) picks between precision and speed.
///
/// Kotlin: `SeekMode`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[allow(non_camel_case_types, clippy::upper_case_acronyms)]
pub enum SeekMode {
    /// The frame containing the target, decoded from the key frame before it (the default).
    #[default]
    EXACT,
    /// The key frame closest to the target, which shows without decoding the frames before it: the fast seek of a
    /// scrubbing slider. The position moves to where the seek landed.
    CLOSEST_SYNC,
}

/// The state of the player after opening a media (Nucleus's `InitialPlayerState`).
///
/// Kotlin: `InitialPlayerState`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[allow(clippy::upper_case_acronyms)]
pub enum InitialPlayerState {
    /// Plays as soon as the media is open.
    #[default]
    PLAY,
    /// Stays paused at the start.
    PAUSE,
}

/// What a [`MediaTrack`] carries.
///
/// Kotlin: `TrackType`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(clippy::upper_case_acronyms)]
pub enum TrackType {
    /// Sound: a language, a commentary.
    AUDIO,
    /// Picture: one of an adaptive stream's variants (its size and bitrate).
    VIDEO,
    /// Subtitles or captions carried by the media itself.
    TEXT,
}

/// One track of the media ([`tracks`](crate::MediaPlaybackState::tracks)): an audio language, a video variant, a
/// subtitle track. Select it with [`select_track`](crate::MediaPlaybackState::select_track).
///
/// Kotlin: `MediaTrack(id: String, type: TrackType, label: String? = null, language: String? = null, width: Int = 0, height: Int = 0, bitrate: Int = 0, selected: Boolean = false, playable: Boolean = true, sampleMimeType: String? = null)`
#[derive(Clone, Debug, PartialEq, Eq, Hash, KotlinProperties)]
pub struct MediaTrack {
    /// The engine's identifier, stable while the media is open.
    pub id: String,
    /// Kotlin: `type`
    pub r#type: TrackType,
    /// The name the media gives it, when it gives one.
    pub label: Option<String>,
    /// A BCP 47 tag, when the media gives one.
    pub language: Option<String>,
    /// The picture's width (video), 0 otherwise.
    pub width: i32,
    /// The picture's height (video), 0 otherwise.
    pub height: i32,
    /// In bits per second, 0 when unknown.
    pub bitrate: i32,
    /// Whether it is the one playing (video: the variant on screen, whether chosen or adaptive).
    pub selected: bool,
    /// Whether the device can play it: false for a sound track (DTS, say) Android has no decoder for, listed so that an
    /// app can tell why a media is silent. Selecting one that can't be played does nothing; a media whose only sound
    /// is such a track and that shows no picture fails with a codec error instead
    /// ([`unplayable_sound`](crate::engine::unplayable_sound)). Linux's GStreamer engine asks its decoders the same
    /// way; the other platforms list what their engine gives them, always true.
    pub playable: bool,
    /// Its codec's MIME type, as Android and Media3's `Format.sampleMimeType` name them (`video/avc`, `video/hevc`,
    /// `video/av01`, `audio/mp4a-latm`, `audio/ac3`, `audio/eac3`, `audio/vnd.dts`, `audio/vnd.dts.hd`,
    /// `application/x-subrip`, …; [`codec_mime`](crate::codec_mime) names them from what each platform says), when
    /// the engine tells.
    pub sample_mime_type: Option<String>,
}

impl MediaTrack {
    /// A track of `id` and `type`, the rest unknown.
    pub fn new(id: impl Into<String>, r#type: TrackType) -> MediaTrack {
        MediaTrack {
            id: id.into(),
            r#type,
            label: None,
            language: None,
            width: 0,
            height: 0,
            bitrate: 0,
            selected: false,
            playable: true,
            sample_mime_type: None,
        }
    }
}

/// A track (Kotlin's constructor).
#[kompoz_runtime::named(type)]
#[allow(clippy::too_many_arguments)]
pub fn MediaTrack(
    id: impl Into<String>,
    r#type: TrackType,
    #[default(None)] label: Option<String>,
    #[default(None)] language: Option<String>,
    #[default(0)] width: i32,
    #[default(0)] height: i32,
    #[default(0)] bitrate: i32,
    #[default(false)] selected: bool,
    #[default(true)] playable: bool,
    #[default(None)] sample_mime_type: Option<String>,
) -> MediaTrack {
    MediaTrack { id: id.into(), r#type, label, language, width, height, bitrate, selected, playable, sample_mime_type }
}

/// Which engine plays media on Android (KompozR's; Nucleus has one, ExoPlayer): ignored on the other platforms.
///
/// - `ExoPlayer`: Media3's ExoPlayer (stage 20: the `media-exoplayer` library, kompoz-media-exoplayer, its
///   `:kompoz-media-exoplayer` Gradle module and its AndroidX libraries): adaptive streams (HLS, DASH, Smooth
///   Streaming), offline downloads, a disk cache, every format Media3 extracts. Asked for without that library, a
///   player fails saying what to add.
/// - `MediaCodec`: KompozR's own engine on the NDK's MediaExtractor, MediaCodec and AAudio (the `media` library's) —
///   no Google or AndroidX library in the app: progressive media (MP4/MOV, Matroska/WebM, …) from files,
///   `content://` and `fd:` sources, assets and HTTP(S); see the guide's media chapter for what each supports.
/// - `Auto` (the default): the one [`set_default_android_engine`] set, else ExoPlayer when the app has
///   kompoz-media-exoplayer (its engine registered as it is linked), else MediaCodec.
///
/// Kotlin: `AndroidEngine`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AndroidEngine {
    #[default]
    Auto,
    ExoPlayer,
    MediaCodec,
}

static DEFAULT_ANDROID_ENGINE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The engine [`AndroidEngine::Auto`] means from now on, for the whole app (`Auto`: the one the app's Gradle
/// project carries, ExoPlayer first).
///
/// Kotlin: `setDefaultAndroidEngine(engine: AndroidEngine)`
pub fn set_default_android_engine(engine: AndroidEngine) {
    let code = match engine {
        AndroidEngine::Auto => 0,
        AndroidEngine::ExoPlayer => 1,
        AndroidEngine::MediaCodec => 2,
    };
    DEFAULT_ANDROID_ENGINE.store(code, std::sync::atomic::Ordering::Relaxed);
}

/// The engine [`AndroidEngine::Auto`] means now ([`set_default_android_engine`]'s).
///
/// Kotlin: `defaultAndroidEngine(): AndroidEngine`
pub fn default_android_engine() -> AndroidEngine {
    match DEFAULT_ANDROID_ENGINE.load(std::sync::atomic::Ordering::Relaxed) {
        1 => AndroidEngine::ExoPlayer,
        2 => AndroidEngine::MediaCodec,
        _ => AndroidEngine::Auto,
    }
}

/// (stage 18) Whether KompozR's own video decoders play a media's picture (`kompoz-av1`'s AV1, `kompoz-vpx`'s VP8 and
/// VP9, `kompoz-theora`'s Theora), named as Media3's `DefaultRenderersFactory.EXTENSION_RENDERER_MODE_*` name its
/// extension renderers' (the decoders an app brings beside the platform's):
///
/// - `OFF`: never; only the platform's decoders (a picture none of them decodes isn't shown).
/// - `ON` (the default): where the platform has no decoder for the video's codec, profile or bit depth (VP9 on a
///   device without one, AV1 10-bit on a phone whose decoder is 8-bit only, VP9 4:4:4, Theora nearly everywhere).
/// - `PREFER`: first, the platform's decoder only for what they don't decode (H.264, HEVC…).
///
/// Media3's default is `OFF` (its extensions are separate libraries an app adds); KompozR's decoders are part of it,
/// so its default is `ON`.
///
/// Kotlin: `ExtensionRendererMode`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[allow(clippy::upper_case_acronyms)]
pub enum ExtensionRendererMode {
    /// Only the platform's decoders.
    OFF,
    /// KompozR's decoders where the platform has none for the video.
    #[default]
    ON,
    /// KompozR's decoders first.
    PREFER,
}

impl ExtensionRendererMode {
    /// Whether KompozR's decoder decodes a video `ours` can decode, the platform's decoding it or not
    /// (`platform`).
    pub fn uses_ours(self, platform: bool, ours: bool) -> bool {
        ours && match self {
            ExtensionRendererMode::OFF => false,
            ExtensionRendererMode::ON => !platform,
            ExtensionRendererMode::PREFER => true,
        }
    }
}

/// How the player's audio mixes with other apps' (Nucleus's `InterruptionMode`).
///
/// Kotlin: `InterruptionMode`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InterruptionMode {
    /// Exclusive audio focus: other apps' audio is paused.
    #[default]
    DoNotMix,
    /// Mixes with other apps' audio; no audio focus asked for.
    MixWithOthers,
    /// Other apps' audio is lowered while this player plays.
    DuckOthers,
}

/// How the player meets the system's audio session (Nucleus's `AudioMode`): iOS's AVAudioSession category and
/// options, Android's audio attributes and focus; the desktop and the web have no such session and ignore it.
///
/// Kotlin: `AudioMode(interruptionMode: InterruptionMode = InterruptionMode.DoNotMix, playsInSilentMode: Boolean = true)`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, KotlinProperties)]
pub struct AudioMode {
    /// How this player meets other apps' audio.
    pub interruption_mode: InterruptionMode,
    /// iOS: whether the audio plays with the silent switch on.
    pub plays_in_silent_mode: bool,
}

impl Default for AudioMode {
    fn default() -> Self {
        AudioMode { interruption_mode: InterruptionMode::DoNotMix, plays_in_silent_mode: true }
    }
}

/// An audio mode (Kotlin's constructor).
#[kompoz_runtime::named(type)]
pub fn AudioMode(
    #[default(InterruptionMode::DoNotMix)] interruption_mode: InterruptionMode,
    #[default(true)] plays_in_silent_mode: bool,
) -> AudioMode {
    AudioMode { interruption_mode, plays_in_silent_mode }
}

/// On-disk caching of streamed media (Nucleus's `CacheConfig`): what was downloaded once is read from the device the
/// next time, shared by every player with the same configuration (a pager of players). Only for
/// [`open_uri`](crate::MediaPlaybackState::open_uri)'s URLs; Android's and iOS's engines cache, the others accept it
/// and ignore it.
///
/// Kotlin: `CacheConfig(enabled: Boolean = false, maxCacheSizeBytes: Long = 104857600)`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, KotlinProperties)]
pub struct CacheConfig {
    /// Whether caching is on.
    pub enabled: bool,
    /// The disk space the cache may take, the least recently used entries going first past it.
    pub max_cache_size_bytes: i64,
}

impl Default for CacheConfig {
    fn default() -> Self {
        CacheConfig { enabled: false, max_cache_size_bytes: 100 * 1024 * 1024 }
    }
}

/// A cache configuration (Kotlin's constructor).
#[kompoz_runtime::named(type)]
pub fn CacheConfig(
    #[default(false)] enabled: bool,
    #[default(100 * 1024 * 1024)] max_cache_size_bytes: i64,
) -> CacheConfig {
    CacheConfig { enabled, max_cache_size_bytes }
}

/// (stage 21) How a [`MediaCrossfade`]'s two items' volumes go: the one ending down from 1 to 0 as the next one comes up
/// from 0 to 1.
///
/// Kotlin: `CrossfadeCurve`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[allow(non_camel_case_types, clippy::upper_case_acronyms)]
pub enum CrossfadeCurve {
    /// Equal power (the default): the ending item's gain `cos(x·π/2)`, the next one's `sin(x·π/2)` at `x` of the
    /// way through, so the loudness of two unrelated songs stays even through the overlap.
    #[default]
    EQUAL_POWER,
    /// Straight lines: `1 − x` and `x` (equal gain: what suits two takes of the same sound, whose sum stays as loud).
    LINEAR,
}

impl CrossfadeCurve {
    /// The ending item's gain and the next one's at `x` (0 to 1) of the way through the overlap.
    pub(crate) fn gains(self, x: f64) -> (f32, f32) {
        let x = x.clamp(0.0, 1.0);
        match self {
            CrossfadeCurve::EQUAL_POWER => {
                let a = x * std::f64::consts::FRAC_PI_2;
                (a.cos() as f32, a.sin() as f32)
            }
            CrossfadeCurve::LINEAR => ((1.0 - x) as f32, x as f32),
        }
    }
}

/// (stage 21) A playlist's items overlapping ([`crossfade`](crate::MediaPlaybackState::crossfade)): the next item
/// starts `duration_ms` before the current one ends, the current one fading out over that time as the next one
/// fades in along `curve`. Off by default: then the items are joined back to back, gaplessly.
///
/// Kotlin: `MediaCrossfade(durationMs: Long, curve: CrossfadeCurve = CrossfadeCurve.EQUAL_POWER)`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, KotlinProperties)]
pub struct MediaCrossfade {
    /// How long the items overlap (clamped to [`MAX_CROSSFADE_MS`]; 0 or less: no crossfade).
    pub duration_ms: i64,
    pub curve: CrossfadeCurve,
}

/// (stage 21) The longest [`MediaCrossfade`]: 12 s (what music players offer at most).
pub const MAX_CROSSFADE_MS: i64 = 12_000;

/// A crossfade (Kotlin's constructor).
#[kompoz_runtime::named(type)]
pub fn MediaCrossfade(
    duration_ms: i64,
    #[default(CrossfadeCurve::EQUAL_POWER)] curve: CrossfadeCurve,
) -> MediaCrossfade {
    MediaCrossfade { duration_ms, curve }
}

impl MediaCrossfade {
    /// Its overlap in µs, within its bounds (none: no crossfade).
    pub(crate) fn overlap_us(&self) -> Option<i64> {
        let ms = self.duration_ms.min(MAX_CROSSFADE_MS);
        (ms > 0).then_some(ms * 1000)
    }
}

/// One band of [`equalizer`](crate::MediaPlaybackState::equalizer): a peaking filter centred on `frequency_hz`
/// (about an octave wide) raising or lowering it by `gain_db`.
///
/// Kotlin: `EqualizerBand(frequencyHz: Float, gainDb: Float)`
#[derive(Clone, Copy, Debug, PartialEq, KotlinProperties)]
pub struct EqualizerBand {
    pub frequency_hz: f32,
    pub gain_db: f32,
}

/// A band (Kotlin's constructor).
#[kompoz_runtime::named(type)]
pub fn EqualizerBand(frequency_hz: f32, gain_db: f32) -> EqualizerBand {
    EqualizerBand { frequency_hz, gain_db }
}

/// The widest boost or cut of an [`EqualizerBand`], in dB (wider gains are clamped).
pub const MAX_EQUALIZER_GAIN_DB: f32 = 15.0;

/// The largest [`loudness_gain_db`](crate::MediaPlaybackState::loudness_gain_db), in dB.
pub const MAX_LOUDNESS_GAIN_DB: f32 = 20.0;

/// [`TimedMetadata::scheme_id_uri`] of an ID3 frame (timed ID3 in HLS).
pub const ID3_SCHEME: &str = "id3";

/// A timed metadata event of the stream, delivered when playback reaches it
/// ([`on_timed_metadata`](crate::MediaPlaybackState::set_on_timed_metadata)): a DASH `EventStream` event, or an ID3
/// text frame of an HLS stream ([`ID3_SCHEME`]; `value` the frame's id, `TXXX` for instance, `id` its description).
///
/// Kotlin: `TimedMetadata(schemeIdUri: String, value: String, id: String, data: String, presentationTimeMs: Long, durationMs: Long)`
#[derive(Clone, Debug, PartialEq, Eq, Hash, KotlinProperties)]
pub struct TimedMetadata {
    /// What kind of event it is, as the stream names it ([`ID3_SCHEME`] for ID3).
    pub scheme_id_uri: String,
    /// The scheme's sub-type, or empty.
    pub value: String,
    /// The event's id within its stream, or empty.
    pub id: String,
    /// The event's message, as text (UTF-8).
    pub data: String,
    /// When it starts, in the media's timeline.
    pub presentation_time_ms: i64,
    /// How long it lasts, 0 when unknown.
    pub duration_ms: i64,
}

/// A timed metadata event (Kotlin's constructor).
#[kompoz_runtime::named(type)]
pub fn TimedMetadata(
    scheme_id_uri: impl Into<String>,
    value: impl Into<String>,
    id: impl Into<String>,
    data: impl Into<String>,
    presentation_time_ms: i64,
    duration_ms: i64,
) -> TimedMetadata {
    TimedMetadata {
        scheme_id_uri: scheme_id_uri.into(),
        value: value.into(),
        id: id.into(),
        data: data.into(),
        presentation_time_ms,
        duration_ms,
    }
}

/// What playback costs and how far ahead it is, since the media opened
/// ([`stats`](crate::MediaPlaybackState::stats)).
///
/// Kotlin: `PlaybackStats(renderedFrames: Long = 0, droppedFrames: Long = 0, bufferedAheadMs: Long = 0)`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, KotlinProperties)]
pub struct PlaybackStats {
    /// Video frames shown.
    pub rendered_frames: i64,
    /// Video frames decoded too late and skipped.
    pub dropped_frames: i64,
    /// Media loaded past the position, in milliseconds.
    pub buffered_ahead_ms: i64,
}

/// Statistics (Kotlin's constructor).
#[kompoz_runtime::named(type)]
pub fn PlaybackStats(
    #[default(0)] rendered_frames: i64,
    #[default(0)] dropped_frames: i64,
    #[default(0)] buffered_ahead_ms: i64,
) -> PlaybackStats {
    PlaybackStats { rendered_frames, dropped_frames, buffered_ahead_ms }
}

/// What went wrong with a media (Nucleus's sealed `VideoPlayerError`): its codec or format isn't supported, it
/// couldn't be fetched over the network, the source is invalid, missing or unreadable, or anything else. Each says
/// why in its `message`.
///
/// Kotlin: `VideoPlayerError`
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[allow(clippy::enum_variant_names)]
pub enum VideoPlayerError {
    /// The codec or format of the media is not supported.
    ///
    /// Kotlin: `VideoPlayerError.CodecError(message: String)`
    CodecError { message: String },
    /// The media could not be fetched over the network.
    ///
    /// Kotlin: `VideoPlayerError.NetworkError(message: String)`
    NetworkError { message: String },
    /// The source is invalid, missing or unreadable.
    ///
    /// Kotlin: `VideoPlayerError.SourceError(message: String)`
    SourceError { message: String },
    /// Any other playback failure.
    ///
    /// Kotlin: `VideoPlayerError.UnknownError(message: String)`
    UnknownError { message: String },
}

impl VideoPlayerError {
    /// Why, as the engine said it.
    pub fn message(&self) -> String {
        match self {
            VideoPlayerError::CodecError { message }
            | VideoPlayerError::NetworkError { message }
            | VideoPlayerError::SourceError { message }
            | VideoPlayerError::UnknownError { message } => message.clone(),
        }
    }
}

impl fmt::Display for VideoPlayerError {
    /// Kotlin's data classes' `toString`: `CodecError(message=…)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            VideoPlayerError::CodecError { .. } => "CodecError",
            VideoPlayerError::NetworkError { .. } => "NetworkError",
            VideoPlayerError::SourceError { .. } => "SourceError",
            VideoPlayerError::UnknownError { .. } => "UnknownError",
        };
        write!(f, "{name}(message={})", self.message())
    }
}

macro_rules! error_kinds {
    ($($variant:ident => $ty:ident),* $(,)?) => {$(
        /// One kind of [`VideoPlayerError`], as Kotlin's `is` / `as` give it (`if (error is
        /// VideoPlayerError.CodecError) error.message`).
        ///
        #[doc = concat!("Kotlin: `VideoPlayerError.", stringify!($variant), "`")]
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub struct $ty {
            message: String,
        }

        impl $ty {
            /// Why.
            pub fn message(&self) -> String {
                self.message.clone()
            }
        }

        #[doc = concat!("Kotlin's `error is VideoPlayerError.", stringify!($variant), "`.")]
        impl kompoz_runtime::kt::KtAs<$ty> for VideoPlayerError {
            fn kt_as_safe(&self) -> Option<$ty> {
                match self {
                    VideoPlayerError::$variant { message } => Some($ty { message: message.clone() }),
                    _ => None,
                }
            }
        }
    )*};
}

error_kinds! {
    CodecError => VideoPlayerErrorCodecError,
    NetworkError => VideoPlayerErrorNetworkError,
    SourceError => VideoPlayerErrorSourceError,
    UnknownError => VideoPlayerErrorUnknownError,
}

/// One entry of [`trace_observer`](crate::MediaPlaybackState::set_trace_observer) (Nucleus's `PlayerTrace`, its
/// `@InternalMediaPlayerApi`): for KompozR's own modules and the conformance runners, which compare these traces
/// across platforms; no stability promised.
///
/// Kotlin: `PlayerTrace`
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PlayerTrace {
    /// The discrete state after a change.
    ///
    /// Kotlin: `PlayerTrace.State(hasMedia: Boolean, isLoading: Boolean, isPlaying: Boolean, error: VideoPlayerError?)`
    State { has_media: bool, is_loading: bool, is_playing: bool, error: Option<VideoPlayerError> },
    /// The end of the media was reached without looping.
    ///
    /// Kotlin: `PlayerTrace.Ended`
    Ended,
    /// A loop restarted the media.
    ///
    /// Kotlin: `PlayerTrace.Restarted`
    Restarted,
    /// The playlist moved on to item `index` at the end of the previous one.
    ///
    /// Kotlin: `PlayerTrace.ItemChanged(index: Int)`
    ItemChanged { index: i32 },
}

impl fmt::Display for PlayerTrace {
    /// Kotlin's `toString`: `State(hasMedia=…, …)`, `Ended`, `Restarted`, `ItemChanged(index=…)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlayerTrace::State { has_media, is_loading, is_playing, error } => {
                let error = error.as_ref().map_or("null".to_string(), |e| e.to_string());
                write!(f, "State(hasMedia={has_media}, isLoading={is_loading}, isPlaying={is_playing}, error={error})")
            }
            PlayerTrace::Ended => f.write_str("Ended"),
            PlayerTrace::Restarted => f.write_str("Restarted"),
            PlayerTrace::ItemChanged { index } => write!(f, "ItemChanged(index={index})"),
        }
    }
}

macro_rules! kotlin_names {
    ($($ty:ident),* $(,)?) => {$(
        impl fmt::Display for $ty {
            /// Kotlin's `toString` of an enum entry: its name.
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Debug::fmt(self, f)
            }
        }
    )*};
}

kotlin_names!(RepeatMode, SeekMode, InitialPlayerState, TrackType, InterruptionMode);
