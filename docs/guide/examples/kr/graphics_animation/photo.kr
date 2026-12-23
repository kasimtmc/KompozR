package guide.graphics

import dev.kompozr.coil.*
import dev.kompozr.graphics.ContentScale
import dev.kompozr.runtime.Kompozable
import dev.kompozr.ui.Modifier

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
