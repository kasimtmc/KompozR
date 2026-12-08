package guide.platform

import plyg.kompozr.media.engine.*

// An app that carries no Google or AndroidX library leaves `:kompoz-media` out of its Gradle project: its players
// play through KompozR's own MediaCodec engine. Said here too, an app with both picks it for every player.
fun useOwnEngine() {
    setDefaultAndroidEngine(AndroidEngine.MediaCodec)
}

// One player on ExoPlayer whatever the app's default: an HLS stream, which only ExoPlayer plays.
fun streamPlayer(): MediaPlaybackState = createMediaPlaybackState(androidEngine = AndroidEngine.ExoPlayer)
