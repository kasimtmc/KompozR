//! KompozR's media playback without UI: the API of Nucleus's media-engine (dev.nucleusframework's, the module
//! ComposeMediaPlayer moved into), what the video player (kompoz-media-player) and the audio player are made of.
//!
//! ```ignore
//! let playback = create_media_playback_state();
//! playback.set_playlist(vec![MediaItem::new("https://example.org/a.mp4"), MediaItem::new("/music/b.flac")], 0,
//!     InitialPlayerState::PLAY);
//! playback.set_repeat_mode(RepeatMode::ALL);
//! playback.set_on_item_changed(Some(Rc::new(|index| println!("now playing {index}"))));
//! // a state read in a composition recomposes it: is_playing(), current_time(), slider_pos(), tracks(), cues(), …
//! ```
//!
//! [`MediaPlaybackState`] holds every behaviour of the player, once for all platforms (Nucleus's "Contract": the
//! state a call sets shows at once, the engine is told only the difference between what is asked and what it was
//! told, a seek's position is the one asked for, a paused position is the frame on screen, a playlist's next item is
//! opened ahead of the end and swapped in, errors fall in four kinds, events of a source replaced are dropped…).
//! The platform's engine only plays (the [`engine`] module's contract, set by kompoz-platform: GStreamer on Linux,
//! loaded at run time; Media Foundation's media engine on Windows; AVFoundation on macOS; Media3's ExoPlayer or
//! KompozR's own MediaCodec engine on Android; an HTML `<video>` on the web). [`test_engine`] is a scripted engine for
//! tests; [`clocked`] plays on the UI thread's clock without a device (stage 19: a thread with no platform engine's,
//! an app's headless tests).

#![allow(non_snake_case)]

pub mod audio;
#[cfg(not(target_family = "wasm"))]
pub mod bridge;
pub mod clocked;
pub mod codec_mime;
pub mod downloads;
pub mod engine;
pub mod export;
pub mod fragmented_mp4;
pub mod http;
#[cfg(not(target_family = "wasm"))]
pub mod loopback;
mod metadata;
pub mod mp4;
#[cfg(not(target_family = "wasm"))]
pub mod offline;
mod play_order;
pub mod probe;
pub mod progressive;
pub mod software_video;
#[doc(hidden)]
pub mod sound;
mod state;
pub mod streaming;
pub mod test_engine;
pub mod time_stretch;
mod types;
mod util;

pub use downloads::{DownloadState, MediaDownload, MediaDownloads};
pub use engine::{
    EngineConfig, Fetcher, FrameDecoder, FrameLoader, MediaInfo, MediaProbeLoader, MediaProber, NativeVideoSurface,
    OutputChange, PicturePart, PlatformEngineFactory, PlaybackEngine, PlaybackEngineFactory, PlaybackSession,
    SessionErrorKind, SessionListener, SessionThread, UnavailableEngine, VideoFrame, VideoOutput, VideoSink,
    has_playback_engine, has_playback_engine_factory, make_playback_engine, media_http_client, set_media_http_client,
    set_platform_playback_engine_factory, set_playback_engine_factory, unplayable_sound,
};
// (stage 21) The output devices a player's sound is sent to (kompoz-audio's: Android's `android.media.AudioDeviceInfo`)
pub use kompoz_audio::AudioDeviceInfo;
pub use kompoz_video::{
    ChromaSiting, ColorPrimaries, ColorRange, ColorTransfer, ColorTransform, DmaBufPlane, DolbyVisionConfig,
    DolbyVisionPlayback, DynamicHdr, GpuVideoFrame, Hdr10Plus, HdrMetadata, LogCurve, LogView, Lut3d, LutStage,
    NativeHandle, PlaneLayout, SdrCurve, VideoBuffer, VideoColor, VideoLut, VideoPixelFormat, YCbCrMatrix,
};
pub use metadata::VideoMetadata;
pub use probe::{
    DynamicRange, DynamicRangeDolbyVision, MediaProbe, ProbeOutcome, ProbedAudioTrack, ProbedSubtitleTrack,
    ProbedVideo, bcp47, probe_media,
};
pub use state::{
    MAX_PLAYBACK_SPEED, MIN_PLAYBACK_SPEED, MediaPlaybackState, POSITION_TICK_MS, PRELOAD_MS,
    PREVIOUS_RESTARTS_AFTER_MS, create_media_playback_state,
};
pub use types::{
    AndroidEngine, AudioMode, CacheConfig, CrossfadeCurve, EqualizerBand, ExtensionRendererMode, ID3_SCHEME,
    InitialPlayerState, InterruptionMode, MAX_CROSSFADE_MS, MAX_EQUALIZER_GAIN_DB, MAX_LOUDNESS_GAIN_DB,
    MediaCrossfade, MediaItem, MediaTrack, PlaybackStats, PlayerTrace, RepeatMode, SeekMode, TimedMetadata, TrackType,
    VideoPlayerError, VideoPlayerErrorCodecError, VideoPlayerErrorNetworkError, VideoPlayerErrorSourceError,
    VideoPlayerErrorUnknownError, default_android_engine, set_default_android_engine,
};
pub use util::{
    MediaPlayerLoggingLevel, PlatformFileUri, TaggedLogger, allow_media_player_logging, ass_plain_text, ass_time,
    media_player_logging_level, set_allow_media_player_logging, set_media_player_logging_level,
};

/// What an app writes with (the engine contract left out).
pub mod prelude {
    pub use crate::{
        AndroidEngine, AudioMode, CacheConfig, ColorPrimaries, ColorRange, ColorTransfer, ColorTransform,
        CrossfadeCurve, DownloadState, DynamicRange, DynamicRangeDolbyVision, EqualizerBand, ExtensionRendererMode,
        InitialPlayerState, InterruptionMode, LogCurve, LogView, Lut3d, LutStage, MAX_PLAYBACK_SPEED,
        MIN_PLAYBACK_SPEED, MediaCrossfade, MediaDownload, MediaDownloads, MediaItem, MediaPlaybackState, MediaProbe,
        MediaTrack, PlatformFileUri, PlaybackStats, ProbedAudioTrack, ProbedSubtitleTrack, ProbedVideo, RepeatMode,
        SeekMode, TimedMetadata, TrackType, VideoColor, VideoMetadata, VideoPlayerError, YCbCrMatrix,
        create_media_playback_state, default_android_engine, probe_media, set_default_android_engine,
    };
}

// (stage 17 K10) Kotlin's `toString()` of the crate's enums, generated by `cargo xtask kotlin-index`.
mod kotlin_names;

// (stage 20) The unit tests decode with every codec library: linked here, as an app links those it added.
#[cfg(test)]
kompoz_media_codec::link_codecs!(
    kompoz_media_codec_av1,
    kompoz_media_codec_vpx,
    kompoz_media_codec_theora,
    kompoz_media_codec_opus,
    kompoz_media_codec_vorbis,
    kompoz_media_codec_flac,
    kompoz_media_codec_mp3,
    kompoz_media_codec_alac,
    kompoz_media_codec_wavpack,
    kompoz_media_codec_ape,
    kompoz_media_codec_dsd,
);
