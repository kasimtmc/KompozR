// (stage 17 K10) The player's RepeatMode by the file's import, beside the animations' (the prelude's), and the
// media enums' Kotlin text: their entries' names.

import plyg.kompozr.media.engine.RepeatMode
import plyg.kompozr.media.engine.SeekMode

fun modeNames(): String {
    val modes = listOf(RepeatMode.OFF, RepeatMode.ALL, RepeatMode.ONE)
    val seeks = mapOf(SeekMode.EXACT to 1, SeekMode.CLOSEST_SYNC to 2)
    return modes.joinToString() + " " + RepeatMode.ONE.toString() + " " + modes + " " + seeks + " " +
        modes.map { it.toString().lowercase() }
}
