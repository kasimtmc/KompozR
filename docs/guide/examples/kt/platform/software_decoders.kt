package guide.platform

import plyg.kompozr.media.engine.*

// A player of a video library made of AV1 and VP9 files: KompozR's own decoders decode them on every device, the
// same pictures everywhere, rather than the platform's where it has one (Media3's EXTENSION_RENDERER_MODE_PREFER).
// `ON`, the default, uses them only where the platform has no decoder for the video; `OFF` never.
fun libraryPlayer(): MediaPlaybackState =
    createMediaPlaybackState(extensionRendererMode = ExtensionRendererMode.PREFER)
