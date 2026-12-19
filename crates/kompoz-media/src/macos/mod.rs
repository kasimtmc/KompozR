//! The media engine on macOS: AVFoundation's player ([`player`]), its sound tapped for the effects (`tap`),
//! NSURLSession for the downloads and side files ([`http`]), where KompozR's own decoders take over a picture
//! (`software_choice`), and the sound of KompozR's own engine through Core Audio (`sound_output`).

pub mod http;
pub mod player;
mod software_choice;
mod sound_output;
mod tap;
