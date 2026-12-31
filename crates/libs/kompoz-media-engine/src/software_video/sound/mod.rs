//! (stage 18) KompozR's own sound: the decoders of `kompoz-opus`, `kompoz-vorbis`, `kompoz-flac` and `kompoz-mp3`
//! (and PCM) where the platform has none for a sound, or reads no container of the media at all:
//!
//! - [`SoundCodec`], [`SoundDecoder`]: the codecs, their names on each platform, one decoder over the crates.
//! - [`SoftwareSound`]: a sound stream played on the platform's output — a decoding thread, the player's effects
//!   (equalizer, loudness gain, skipping silences, the speed with the pitch kept, the volume), seeks.
//! - [`output`]: what a platform's sound output implements ([`SoundDevice`]), the ring it pulls from
//!   ([`SoundFeed`]), and the clock of the sound heard that the picture follows ([`MediaClock`]: as ExoPlayer's,
//!   the sound is the master clock).

mod codec;
pub mod output;
mod player;

pub use codec::{
    PcmFormat, SoundCodec, SoundDecoder, SoundError, decoded_packet, decoder_config, decodes_sound_mime, flac_config,
    uses_ours_for_sound,
};
pub use output::{
    MediaClock, NullDevice, SoundDevice, SoundDeviceOpener, SoundFeed, SoundFormat, mix_to_stereo, open_sound_device,
    set_sound_device_opener, sound_device_opener,
};
pub(crate) use player::NextSound;
pub use player::{SoftwareSound, SoundEvent, SoundOutput, SoundSettings, SoundTiming};

#[cfg(test)]
mod tests;
