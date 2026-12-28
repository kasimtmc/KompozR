// (stage 17 K8) The player's RepeatMode imported by its package: the file's `RepeatMode` is the player's.

import dev.kompozr.media.engine.RepeatMode
import dev.kompozr.media.player.VideoPlayerState

fun nextMode(mode: RepeatMode): RepeatMode = when (mode) {
    RepeatMode.OFF -> RepeatMode.ALL
    RepeatMode.ALL -> RepeatMode.ONE
    RepeatMode.ONE -> RepeatMode.OFF
}

fun cycled(playerState: VideoPlayerState): String {
    val modes = mutableListOf<String>()
    repeat(3) {
        val next: RepeatMode = nextMode(playerState.repeatMode)
        playerState.repeatMode = next
        modes += "$next"
    }
    return modes.joinToString()
}
