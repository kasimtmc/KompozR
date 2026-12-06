package guide.platform

import android.util.Rational
import android.view.Surface
import plyg.kompozr.foundation.*
import plyg.kompozr.lifecycle.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.*

// What draws the video: a player of the app's own (libmpv, MediaCodec, a renderer), given the surface itself.
interface VideoRenderer {
    fun attach(surface: Surface, width: Int, height: Int)
    fun resize(width: Int, height: Int)
    fun detach()
}

// A video's screen on Android: the picture drawn straight into a surface behind the controls, the controls hidden in
// picture-in-picture (entered by a button, or by itself as the user leaves), the screen brighter, landscape and
// immersive while it is shown.
@Kompozable
fun VideoScreen(player: VideoRenderer) {
    val activity = LocalActivity.current
    val inPip = rememberIsInPipMode()
    LaunchedEffect(Unit) {
        val params = PictureInPictureParams.Builder()
            .setAspectRatio(Rational(16, 9))
            .setAutoEnterEnabled(true)
            .build()
        activity?.setPictureInPictureParams(params)
    }
    Box(
        modifier = Modifier.fillMaxSize()
            .screenBrightness(0.8f)
            .screenOrientation(ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE)
            .hideSystemBars(),
    ) {
        AndroidExternalSurface(modifier = Modifier.fillMaxSize().pictureInPictureSourceRectHint()) {
            onSurface { surface, width, height ->
                player.attach(surface, width, height)
                surface.onChanged { w, h -> player.resize(w, h) }
                surface.onDestroyed { player.detach() }
            }
        }
        if (!inPip) {
            Button(
                onClick = { activity?.enterPictureInPictureMode(PictureInPictureParams.Builder().build()) },
                modifier = Modifier.align(Alignment.BottomCenter),
            ) {
                Text("Picture in picture")
            }
        }
    }
}
