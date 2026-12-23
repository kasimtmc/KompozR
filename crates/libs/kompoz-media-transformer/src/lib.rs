//! The media transformer with Media3's API (`androidx.media3.transformer`, 1.11): edit and export video and sound
//! to MP4 — H.264 or HEVC (HDR: HEVC Main 10, PQ or HLG kept) and AAC — on a thread of its own.
//!
//! ```ignore
//! let lut = SingleColorLut::create_from_cube_file("/sdcard/Looks/teal.cube")?;
//! let clip = EditedMediaItem::Builder(
//!     MediaItem::Builder()
//!         .set_uri("/sdcard/DCIM/a.mp4")
//!         .set_clipping_configuration(ClippingConfiguration::Builder().set_start_position_ms(2_000).set_end_position_ms(9_000).build())
//!         .build(),
//! )
//! .set_effects(Effects::new(vec![], vec![lut.into(), Presentation::create_for_height(1080).into()]))
//! .set_speed(ConstantSpeedProvider(0.5))
//! .build();
//! let music = EditedMediaItemSequence::Builder(vec![
//!     EditedMediaItem::Builder(MediaItem::from_uri("/sdcard/Music/b.m4a")).set_remove_video(true).build(),
//! ])
//! .set_is_looping(true)
//! .build();
//! let composition = Composition::Builder(vec![EditedMediaItemSequence::new(vec![clip], false), music]).build();
//! let transformer = Transformer::Builder().add_listener(listener).build();
//! transformer.start(composition, "/sdcard/Movies/out.mp4");
//! // transformer.get_progress(&mut holder), transformer.cancel()
//! ```
//!
//! The pictures go through KompozR's GPU renderer (the effects of kompoz-media-effect, drawn as a player draws
//! them); the platform decodes, encodes and writes the file (kompoz-media-engine's `export` contract: Android's
//! MediaCodec and MediaMuxer, Windows' Media Foundation, macOS' AVFoundation; other platforms fail with an error
//! saying they can't export yet).

pub mod audio;
pub mod composition;
pub mod gpu;
pub mod pipeline;
pub mod speed;
pub mod transformer;
pub mod yuv;

mod kotlin_names;

pub use audio::{
    AudioFormat, AudioProcessor, ChannelMixingAudioProcessor, ChannelMixingMatrix, ENCODING_PCM_FLOAT, Resampler,
    SonicAudioProcessor, UnhandledAudioFormatException,
};
pub use composition::{
    ClippingConfiguration, ClippingConfigurationBuilder, Composition, CompositionBuilder, EditedMediaItem,
    EditedMediaItemBuilder, EditedMediaItemSequence, EditedMediaItemSequenceBuilder, Effects, HdrMode, MediaItem,
    MediaItemBuilder, TIME_END_OF_SOURCE,
};
pub use kompoz_media_effect as effect;
pub use speed::{ConstantSpeedProvider, SegmentSpeedProvider, SpeedProvider, TIME_UNSET, TimeMap};
pub use transformer::{
    AUDIO_AAC, ExportException, ExportResult, Listener, ListenerFns, ProgressHolder, ProgressState, Transformer,
    TransformerBuilder, VIDEO_H264, VIDEO_H265,
};

/// What an app names (Media3's `androidx.media3.transformer` classes), for the umbrella crate's prelude. Kotlin's
/// nested names (`Transformer.Listener`) aren't, nor its `MediaItem` and `Composition` (the player's and the
/// runtime's are the prelude's): named by their path (`kompoz::media_transformer::Composition`), or the Kotlin
/// syntax's import of `dev.kompozr.media.transformer.Composition`.
pub mod prelude {
    pub use crate::{
        AudioProcessor, ChannelMixingAudioProcessor, ChannelMixingMatrix, ClippingConfiguration, ConstantSpeedProvider,
        EditedMediaItem, EditedMediaItemSequence, Effects, ExportException, ExportResult, ProgressHolder,
        SonicAudioProcessor, SpeedProvider, Transformer,
    };
}

#[cfg(test)]
mod tests;
