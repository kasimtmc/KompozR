//! The media engine on Windows: Media Foundation's media engine in frame-server mode ([`player`]), KompozR's own
//! video and sound decoders registered as its transforms (`decoder`, `sound_decoder`), the video effects' tap
//! (`video_tap`), the audio effects (`effect`), HTTP headers through a local proxy (`proxy`), the sound of KompozR's
//! own engine through kompoz-audio's WASAPI output (`crate::sound_output`), and the media transformer's exports
//! ([`export`]: a source reader's frames, Windows' encoders, a sink writer's MP4).

mod decoder;
mod decoder_pack;
mod effect;
pub mod export;
pub mod player;
mod proxy;
mod sound_decoder;
mod video_tap;
