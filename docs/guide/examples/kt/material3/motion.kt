package guide.material

import dev.kompozr.motion.*
import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier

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
