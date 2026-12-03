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
//! loaded at run time; an HTML `<video>` on the web; the other platforms' engines come next, opening a media there
//! failing until then with an error saying so). [`test_engine`] is a scripted engine for tests.

#![allow(non_snake_case)]

pub mod audio;
#[cfg(not(target_family = "wasm"))]
pub mod bridge;
pub mod downloads;
pub mod engine;
pub mod http;
#[cfg(not(target_family = "wasm"))]
pub mod loopback;
mod metadata;
pub mod mp4;
#[cfg(not(target_family = "wasm"))]
pub mod offline;
mod play_order;
mod state;
pub mod streaming;
pub mod test_engine;
mod types;
mod util;

pub use downloads::{DownloadState, MediaDownload, MediaDownloads};
pub use engine::{
    EngineConfig, ExternalFrame, Fetcher, FrameDecoder, FrameLoader, MediaInfo, OutputChange, PlaybackEngine,
    PlaybackEngineFactory, PlaybackSession, SessionErrorKind, SessionListener, UnavailableEngine, VideoFrame,
    VideoOutput, has_playback_engine, has_playback_engine_factory, make_playback_engine, media_http_client,
    set_media_http_client, set_playback_engine_factory,
};
pub use metadata::VideoMetadata;
pub use state::{
    MAX_PLAYBACK_SPEED, MIN_PLAYBACK_SPEED, MediaPlaybackState, POSITION_TICK_MS, PRELOAD_MS,
    PREVIOUS_RESTARTS_AFTER_MS, create_media_playback_state,
};
pub use types::{
    AudioMode, CacheConfig, EqualizerBand, ID3_SCHEME, InitialPlayerState, InterruptionMode, MAX_EQUALIZER_GAIN_DB,
    MAX_LOUDNESS_GAIN_DB, MediaItem, MediaTrack, PlaybackStats, PlayerTrace, RepeatMode, SeekMode, TimedMetadata,
    TrackType, VideoPlayerError, VideoPlayerErrorCodecError, VideoPlayerErrorNetworkError, VideoPlayerErrorSourceError,
    VideoPlayerErrorUnknownError,
};
pub use util::{
    MediaPlayerLoggingLevel, PlatformFileUri, TaggedLogger, allow_media_player_logging, media_player_logging_level,
    set_allow_media_player_logging, set_media_player_logging_level,
};

/// What an app writes with (the engine contract left out).
pub mod prelude {
    pub use crate::{
        AudioMode, CacheConfig, DownloadState, EqualizerBand, InitialPlayerState, InterruptionMode, MAX_PLAYBACK_SPEED,
        MIN_PLAYBACK_SPEED, MediaDownload, MediaDownloads, MediaItem, MediaPlaybackState, MediaTrack, PlatformFileUri,
        PlaybackStats, RepeatMode, SeekMode, TimedMetadata, TrackType, VideoMetadata, VideoPlayerError,
        create_media_playback_state,
    };
}
