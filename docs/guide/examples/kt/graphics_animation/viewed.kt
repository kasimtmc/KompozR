package guide.graphics

import plyg.kompozr.coil.*
import plyg.kompozr.graphics.ContentScale
import plyg.kompozr.lifecycle.ActivityInfo
import plyg.kompozr.runtime.Kompozable
import plyg.kompozr.ui.*

// One photo, looked at: an Ultra HDR one as bright as the display shows it, a Display P3 one in all its colors.
@Kompozable
fun ViewedPhoto(uri: String, modifier: Modifier = Modifier) {
    AsyncImage(
        model = ImageRequest.Builder(LocalPlatformContext.current)
            .data(uri)
            .allowHdr(true)
            .build(),
        contentDescription = "Photo",
        modifier = modifier.windowColorMode(ActivityInfo.COLOR_MODE_WIDE_COLOR_GAMUT),
        contentScale = ContentScale.Fit,
    )
}
