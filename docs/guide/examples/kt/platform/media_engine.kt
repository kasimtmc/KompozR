package guide.platform

import plyg.kompozr.media.engine.*

// An app that carries no Google or AndroidX library has `media` without `media-exoplayer`: its players play through
// KompozR's own MediaCodec engine. Said here too, an app with both picks it for every player.
fun useOwnEngine() {
    setDefaultAndroidEngine(AndroidEngine.MediaCodec)
}

// One player on ExoPlayer (`media-exoplayer`) whatever the app's default: an HLS stream, only ExoPlayer plays it.
fun streamPlayer(): MediaPlaybackState = createMediaPlaybackState(androidEngine = AndroidEngine.ExoPlayer)
