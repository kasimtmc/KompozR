//! KompozR's sound output, a KompozR library (stage 20): PCM samples played as they are written, as Android's
//! `android.media.AudioTrack` plays them in its streaming mode, on every platform. Compose has no sound API; KompozR
//! copies Android's where Compose has none:
//!
//! ```ignore
//! let track = AudioTrackBuilder()
//!     .set_audio_attributes(AudioAttributesBuilder().set_usage(AudioAttributes::USAGE_MEDIA).build())
//!     .set_audio_format(
//!         AudioFormatBuilder()
//!             .set_sample_rate(48_000)
//!             .set_channel_mask(AudioFormat::CHANNEL_OUT_MONO)
//!             .set_encoding(AudioFormat::ENCODING_PCM_16BIT)
//!             .build(),
//!     )
//!     .set_buffer_size_in_bytes(3 * 19_200)
//!     .set_stream_name("Phone media sound")
//!     .build()?;
//! track.play();
//! track.write_with_mode(&chunk, 0, chunk.len() as i32, AudioTrack::WRITE_NON_BLOCKING);
//! ```
//!
//! - [`AudioFormat`] ([`AudioFormatBuilder`]): the samples' encoding (8, 16, 24 and 32-bit integers, floats), rate
//!   (4 to 192 kHz) and channels (1 to 8; more than two are mixed into two).
//! - [`AudioAttributes`] ([`AudioAttributesBuilder`]): what the sound is — the desktop's stream role follows
//!   (PulseAudio's and PipeWire's `media.role`, Windows' stream category; AAudio's usage and content type).
//! - [`AudioTrack`] ([`AudioTrackBuilder`]): `MODE_STREAM`. [`write`](AudioTrack::write) (bytes),
//!   [`write_shorts`](AudioTrack::write_shorts), [`write_floats`](AudioTrack::write_floats), blocking or not, from any
//!   thread; [`play`](AudioTrack::play), [`pause`](AudioTrack::pause), [`flush`](AudioTrack::flush),
//!   [`stop`](AudioTrack::stop), [`release`](AudioTrack::release); the playback head, the underruns, a timestamp,
//!   the buffer's size, the volume. An underrun plays silence: the device keeps running. KompozR's own
//!   [`set_stream_name`](AudioTrackBuilder::set_stream_name) names the stream on the desktop.
//! - [`device`]: the platform's outputs a track plays through (also the media engine's sound on Windows, macOS and
//!   the web): libpulse on Linux (PulseAudio, PipeWire's pulse server; loaded at run time), WASAPI on Windows, Core
//!   Audio's output unit on macOS, AAudio on Android, an `AudioContext` on the web, a [`device::RecordingOutput`] on
//!   the headless platform and in tests.
//!
//! What isn't there: `MODE_STATIC` (a builder of it fails), Android's `ByteBuffer` writes, loop points, markers and
//! listeners. See docs/limits.md.
//!
//! (stage 20 U2) A KompozR library: the umbrella `kompoz` links it (`kompoz::audio`, its names in the prelude); an app
//! on the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_audio);` (only for the headless
//! platform's recorder: a track works without any platform started, from any thread).

#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]
// (Android's names: `AudioTrack.Builder()` is `AudioTrackBuilder()`)
#![allow(non_snake_case)]

mod attributes;
pub mod device;
mod format;
mod track;

pub use attributes::{AudioAttributes, AudioAttributesBuilder};
pub use format::{AudioFormat, AudioFormatBuilder};
pub use track::{AudioTimestamp, AudioTrack, AudioTrackBuilder, AudioTrackError};

/// The library's installer: the headless platform's outputs record what they play (at real time); the platform's
/// own elsewhere.
fn start(start: &kompoz_platform_sys::library::Start) {
    if start.platform == kompoz_platform_sys::library::PlatformKind::Headless {
        device::set_default_output_backend(Some(std::sync::Arc::new(device::RecordingOutput::real_time())));
    }
}

fn stop(stop: &kompoz_platform_sys::library::Stop) {
    if stop.platform == kompoz_platform_sys::library::PlatformKind::Headless {
        device::set_default_output_backend(None);
    }
}

kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-audio").on_start(start).on_stop(stop));
