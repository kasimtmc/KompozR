package guide.platform

import plyg.kompozr.foundation.*
import plyg.kompozr.haptics.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.*

// Two taps, the second weaker and duller, every 0.9 seconds.
val heartbeat = HapticPattern(
    listOf(HapticTransient(), HapticTransient(timeMillis = 150, intensity = 0.6f, sharpness = 0.2f)),
    durationMillis = 900,
)

// A heart that is felt while it beats, as strongly as the slider says; saving is a ready-made effect.
@Kompozable
fun Heart() {
    val haptics = LocalHapticEngine.current
    val beat = rememberHapticPlayer(heartbeat, isLooping = true)
    var strength by remember { mutableStateOf(1f) }
    Column {
        Button(onClick = { if (beat.isPlaying()) beat.stop() else beat.start() }) {
            Text(if (beat.isPlaying()) "Stop" else "Beat")
        }
        Slider(value = strength, onValueChange = {
            strength = it
            beat.intensity = it
        })
        Button(onClick = { haptics.perform(HapticEffect.Success) }) { Text("Save") }
        if (!haptics.capabilities().hasVibrator) Text("No vibrator here")
    }
}
