package guide.graphics

import plyg.kompozr.coil.*
import plyg.kompozr.graphics.ContentScale
import plyg.kompozr.runtime.Kompozable
import plyg.kompozr.ui.Modifier

// One photo, looked at: an Ultra HDR one as bright as the display shows it.
@Kompozable
fun ViewedPhoto(uri: String, modifier: Modifier = Modifier) {
    AsyncImage(
        model = ImageRequest.Builder(LocalPlatformContext.current)
            .data(uri)
            .allowHdr(true)
            .build(),
        contentDescription = "Photo",
        modifier = modifier,
        contentScale = ContentScale.Fit,
    )
}
