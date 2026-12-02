//! KompozR's video player: the API of Nucleus's media-player (dev.nucleusframework's, ComposeMediaPlayer's
//! successor), over kompoz-media-engine's playback.
//!
//! ```ignore
//! let player = remember_video_player_state();
//! LaunchedEffect((), async move { player.open_uri("https://example.org/movie.mp4".into(), InitialPlayerState::PLAY) });
//! Column(content = || {
//!     VideoPlayerSurface(player.clone(), modifier = Modifier.fill_max_width().aspect_ratio(player.aspect_ratio()));
//!     Slider(value = player.slider_pos(), on_value_change = |v| player.seek_start(v),
//!            on_value_change_finished = || player.seek_finished(), value_range = 0.0..=1000.0);
//!     Text(format!("{} / {}", player.position_text(), player.duration_text()));
//! });
//! ```
//!
//! [`VideoPlayerState`] is the player's state and controls (the platform's: [`remember_video_player_state`]; a
//! preview's: [`PreviewableVideoPlayerState`]); [`VideoPlayerSurface`] shows its video — the frames drawn as
//! ordinary content, scaled as asked — with the subtitles and an overlay of the app's over it, fullscreen when the
//! state says so. Subtitles come from the media itself (its text tracks: [`VideoPlayerState::select_track`]) or
//! from SRT and WebVTT files ([`SubtitleTrack`], [`SrtParser`], [`WebVttParser`]); [`load_video_thumbnail`] decodes
//! one frame apart from any player. The playback behind it, and what a player shares with an audio player
//! (playlists, repeat, shuffle, tracks, seeks, live windows, errors, metadata), are kompoz-media-engine's, re-exported
//! here as Nucleus's media-player re-exports media-engine's.

#![allow(non_snake_case)]

mod state;
mod subtitle;
mod surface;
mod thumbnail;

pub use kompoz_media_engine::{
    AudioMode, CacheConfig, EqualizerBand, InitialPlayerState, InterruptionMode, MAX_PLAYBACK_SPEED,
    MIN_PLAYBACK_SPEED, MediaItem, MediaPlaybackState, MediaTrack, PlaybackStats, RepeatMode, SeekMode, TimedMetadata,
    TrackType, VideoMetadata, VideoPlayerError, create_media_playback_state,
};
pub use state::{
    DefaultVideoPlayerState, PipResult, PreviewableVideoPlayerState, VideoPlayerState, VideoPlayerStateCalls,
    create_video_player_state, remember_video_player_state,
};
pub use subtitle::{
    AutoUpdatingSubtitleDisplay, ComposeSubtitleLayer, SrtParser, SubtitleCue, SubtitleCueList, SubtitleDisplay,
    SubtitleTrack, WebVttParser,
};
pub use surface::VideoPlayerSurface;
pub use thumbnail::{DEFAULT_THUMBNAIL_SIZE, load_video_thumbnail};

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        AutoUpdatingSubtitleDisplay, ComposeSubtitleLayer, DEFAULT_THUMBNAIL_SIZE, PipResult,
        PreviewableVideoPlayerState, SrtParser, SubtitleCue, SubtitleCueList, SubtitleDisplay, SubtitleTrack,
        VideoPlayerState, VideoPlayerStateCalls, VideoPlayerSurface, WebVttParser, create_video_player_state,
        load_video_thumbnail, remember_video_player_state,
    };
    pub use kompoz_media_engine::prelude::*;
}
