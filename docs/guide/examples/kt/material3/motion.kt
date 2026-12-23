package guide.material

import dev.kompozr.motion.*
import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier

// An upload: KompozR's own striped bar while it is under way, a sun for the slider's thumb, and marks at its
// quarters without holding the value to them.
@Kompozable
fun UploadScreen(sent: Float) {
    val volume = rememberSliderState(value = 40f, trackRange = 0f..100f)
    val source = remember { MutableInteractionSource() }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text("Uploading")
        StripedLinearProgressIndicator(progress = { sent }, modifier = Modifier.fillMaxWidth())
        DotsProgressIndicator()
        Slider(
            state = volume,
            onValueChange = { volume.value = it },
            interactionSource = source,
            thumb = { SunThumb(source, rayCount = 10, rayMotion = SunRayMotion.Rotate) },
            track = { SliderDefaults.MarkedTrack(it, SliderMarks.evenly(3)) },
        )
    }
}
