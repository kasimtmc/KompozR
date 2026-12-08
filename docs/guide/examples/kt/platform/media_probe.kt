package guide.platform

import plyg.kompozr.material3.*
import plyg.kompozr.media.engine.*
import plyg.kompozr.runtime.*

// What a gallery says of a video: its size as shown, its length, its HDR. Nothing is played or decoded for it.
suspend fun describeVideo(uri: String): String {
    val media = probeMedia(uri) ?: return "Not a media file"
    val video = media.video ?: return "Sound only"
    val seconds = (media.durationMs ?: 0L) / 1000
    val light = when (val range = video.dynamicRange) {
        is DynamicRange.DolbyVision -> "Dolby Vision ${range.profile}"
        DynamicRange.Hdr10Plus -> "HDR10+"
        DynamicRange.Hdr10 -> "HDR10"
        DynamicRange.Hlg -> "HLG"
        else -> "SDR"
    }
    return "${video.width} × ${video.height}, $seconds s, $light"
}

@Kompozable
fun VideoCaption(uri: String) {
    var caption by remember(uri) { mutableStateOf("…") }
    LaunchedEffect(uri) { caption = describeVideo(uri) }
    Text(caption)
}

// The same of a URL that wants a header.
suspend fun isHdrOnline(url: String, token: String): Boolean {
    val media = probeMedia(url, headers = mapOf("Authorization" to "Bearer $token"))
    val range: DynamicRange = media?.video?.dynamicRange ?: return false
    return range.isHdr()
}
