package guide.graphics

import plyg.kompozr.coil.*
import plyg.kompozr.runtime.Kompozable
import plyg.kompozr.ui.Modifier

// An animated sticker (a GIF or a WebP) played twice, then told of; where `still`, its first frame alone.
@Kompozable
fun Sticker(uri: String, still: Boolean, onPlayed: () -> Unit, modifier: Modifier = Modifier) {
    AsyncImage(
        model = ImageRequest.Builder(LocalPlatformContext.current)
            .data(uri)
            .allowAnimation(!still)
            .repeatCount(1)
            .onAnimationEnd { onPlayed() }
            .build(),
        contentDescription = "Sticker",
        modifier = modifier,
    )
}
