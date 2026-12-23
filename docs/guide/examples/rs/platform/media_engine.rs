use kompoz::media_engine::{
    AndroidEngine, MediaPlaybackState, create_media_playback_state, set_default_android_engine,
};

// An app that carries no Google or AndroidX library has `media` without `media-exoplayer`: its players play through
// KompozR's own MediaCodec engine. Said here too, an app with both picks it for every player.
pub fn use_own_engine() {
    set_default_android_engine(AndroidEngine::MediaCodec);
}

// One player on ExoPlayer (`media-exoplayer`) whatever the app's default: an HLS stream, only ExoPlayer plays it.
pub fn stream_player() -> MediaPlaybackState {
    kompoz::named_args!(create_media_playback_state(android_engine = AndroidEngine::ExoPlayer))
}
