use kompoz::media_engine::{ExtensionRendererMode, MediaPlaybackState, create_media_playback_state};

// A player of a video library made of AV1 and VP9 files: KompozR's own decoders decode them on every device, the
// same pictures everywhere, rather than the platform's where it has one (Media3's EXTENSION_RENDERER_MODE_PREFER).
// `ON`, the default, uses them only where the platform has no decoder for the video; `OFF` never.
pub fn library_player() -> MediaPlaybackState {
    kompoz::named_args!(create_media_playback_state(extension_renderer_mode = ExtensionRendererMode::PREFER))
}
