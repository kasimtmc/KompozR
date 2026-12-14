package guide.platform

import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.mpv.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.*

// A video played by mpv in the window: libmpv loaded as the app runs, the picture drawn as the app's content, the
// position and the pause followed as states, a property and a command of mpv's own at hand. Where libmpv can't be
// loaded the player says why in its place.
@Kompozable
fun MpvScreen(url: String) {
    val mpv = rememberMpvPlayerState(mapOf("hwdec" to "auto-safe", "sub-auto" to "fuzzy"))
    LaunchedEffect(url) { mpv.load(url) }
    Column(modifier = Modifier.fillMaxSize()) {
        MpvPlayer(mpv, modifier = Modifier.fillMaxWidth().weight(1f), surfaceType = MpvSurfaceType.Texture)
        Slider(value = mpv.progress, onValueChange = { mpv.seekToPercent(it * 100.0) }, enabled = mpv.isSeekable)
        Row {
            Button(onClick = { mpv.togglePause() }) { Text(if (mpv.isPaused) "Play" else "Pause") }
            Button(onClick = { mpv.command(listOf("cycle", "sub")) }) { Text("Subtitles") }
            Text("${mpv.timePos.toInt()} / ${mpv.duration.toInt()} s · ${mpv.property("video-codec").asStr() ?: ""}")
        }
    }
}
