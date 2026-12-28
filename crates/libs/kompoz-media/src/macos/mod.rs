//! The media engine on macOS: AVFoundation's player ([`player`]), its sound tapped for the effects (`tap`),
//! NSURLSession for the downloads and side files ([`http`]), where KompozR's own decoders take over a picture
//! (`software_choice`), the sound of KompozR's own engine through kompoz-audio's Core Audio output
//! (`crate::sound_output`), and the media transformer's exports ([`export`]: an AVAssetReader's frames,
//! VideoToolbox's and AudioToolbox's encoders, an AVAssetWriter's MP4).

pub mod export;
pub mod http;
pub mod player;
mod software_choice;
mod tap;
