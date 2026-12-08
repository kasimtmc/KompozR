package guide.graphics

import plyg.kompozr.coil.*
import plyg.kompozr.graphics.ContentScale
import plyg.kompozr.runtime.Kompozable
import plyg.kompozr.ui.Modifier

// A camera's photo in a gallery: a JPEG much bigger than its place, scaled down as it is decoded.
@Kompozable
fun GalleryPhoto(uri: String, modifier: Modifier = Modifier) {
    AsyncImage(
        model = ImageRequest.Builder(LocalPlatformContext.current)
            .data(uri)
            .allowJpegDctScaling(true)
            .build(),
        contentDescription = "Photo",
        modifier = modifier,
        contentScale = ContentScale.Crop,
    )
}
