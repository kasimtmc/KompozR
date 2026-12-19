//! The media engine on Windows: Media Foundation's media engine in frame-server mode ([`player`]), KompozR's own
//! video and sound decoders registered as its transforms (`decoder`, `sound_decoder`), the video effects' tap
//! (`video_tap`), the audio effects (`effect`), HTTP headers through a local proxy (`proxy`), and the sound of KompozR's
//! own engine through WASAPI (`sound_output`).

mod decoder;
mod decoder_pack;
mod effect;
pub mod player;
mod proxy;
mod sound_decoder;
mod sound_output;
mod video_tap;
