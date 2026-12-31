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
//! them); the platform decodes, encodes and writes the file (kompoz-media-engine's `export` contract, set by
//! kompoz-media as the platform starts: Android's MediaCodec and MediaMuxer; Linux's GStreamer — `uridecodebin`,
//! the encoders the system has, hardware ones first, and `mp4mux`; Windows' Media Foundation — a source reader,
//! the encoders `MFTEnumEx` lists and a sink writer; macOS' AVFoundation — `AVAssetReader`, VideoToolbox's and
//! AudioToolbox's encoders and `AVAssetWriter`). A platform without one fails each export with
//! `ERROR_CODE_ENCODING_FORMAT_UNSUPPORTED`.
//!
//! Whether exports work on this device, and to what (KompozR's: Media3 asks MediaCodecList):
//!
//! ```ignore
//! if Transformer::is_supported() {
//!     // ["video/avc", "video/hevc", "audio/mp4a-latm", "audio/opus"]: what this device encodes
//!     let formats = Transformer::supported_output_mime_types();
//!     let keeps_hdr = Transformer::is_hdr_output_supported();
//! }
//! ```
//!
//! (stage 20) Fragmented MP4 written as it is made (Media3's `InAppFragmentedMp4Muxer`, [`muxer`]): to the file, or
//! to a stream of the app's, each piece — the initialization segment, then each fragment, starting at a key frame —
//! written whole as soon as it is made, so a server sends it at once; a clip's start
//! (`ClippingConfiguration::set_start_position_ms`) begins at the key frame before it, not at the media's start:
//!
//! ```ignore
//! let clip = ClippingConfiguration::Builder().set_start_position_ms(position_ms).build();
//! let item = EditedMediaItem::Builder(MediaItem::Builder().set_uri(uri).set_clipping_configuration(clip).build())
//!     .set_effects(Effects::new(vec![], vec![Presentation::create_for_height(720).into()]))
//!     .build();
//! let transformer = Transformer::Builder().set_muxer_factory(InAppFragmentedMp4Muxer::Factory(1_000)).build();
//! transformer.start_to_stream(Composition::of_item(item), response_body); // `impl Write + Send`
//! // the client gone: transformer.cancel()
//! ```
//!
//! A format asked for that the device doesn't encode falls back to the other of its kind (HEVC to H.264 and back,
//! AAC to Opus and back), said by `Listener::on_fallback_applied`; neither: `ERROR_CODE_ENCODING_FORMAT_UNSUPPORTED`.
//! A file that isn't there: `ERROR_CODE_IO_FILE_NOT_FOUND`. On Linux the decoders and encoders are GStreamer's
//! plugins (gst-plugins-base, -good, -bad, and -ugly's x264 or a hardware encoder, gst-libav's AAC encoder): a
//! missing one is named in the error's message.

pub mod audio;
pub mod composition;
pub mod compositor;
pub mod gain;
pub mod gpu;
pub mod muxer;
pub mod pipeline;
pub mod player;
mod preview;
pub mod speed;
mod timeline;
pub mod transformer;
pub mod yuv;

mod kotlin_names;

pub use audio::{
    AudioFormat, AudioProcessor, ChannelMixingAudioProcessor, ChannelMixingMatrix, ENCODING_PCM_FLOAT, Resampler,
    SonicAudioProcessor, StreamMetadata, StreamMetadataBuilder, UnhandledAudioFormatException,
};
pub use composition::{
    ClippingConfiguration, ClippingConfigurationBuilder, Composition, CompositionBuilder, EditedMediaItem,
    EditedMediaItemBuilder, EditedMediaItemSequence, EditedMediaItemSequenceBuilder, Effects, EndFade, HdrMode,
    MediaItem, MediaItemBuilder, TIME_END_OF_SOURCE, Transition, TransitionKind,
};
pub use compositor::{
    DefaultVideoCompositorSettings, LayerPlacement, TrackLayout, TrackPlacement, VideoCompositorSettings,
};
pub use gain::{DefaultGainProvider, DefaultGainProviderBuilder, FadeProvider, GainProcessor, GainProvider};
pub use kompoz_media_effect as effect;
pub use muxer::{
    InAppFragmentedMp4Muxer, InAppFragmentedMp4MuxerFactory, InAppMp4Muxer, InAppMp4MuxerFactory, MuxerFactory,
};
pub use player::{CompositionPlayer, CompositionPlayerBuilder, CompositionPlayerListener, remember_composition_player};
pub use speed::{ConstantSpeedProvider, SegmentSpeedProvider, SpeedProvider, TIME_UNSET, TimeMap};
pub use transformer::{
    AUDIO_AAC, AUDIO_OPUS, ExportException, ExportResult, Listener, ListenerFns, ProgressHolder, ProgressState,
    Transformer, TransformerBuilder, VIDEO_H264, VIDEO_H265,
};

/// What an app names (Media3's `androidx.media3.transformer` classes), for the umbrella crate's prelude. Kotlin's
/// nested names (`Transformer.Listener`) aren't, nor its `MediaItem`, `Composition` and `Transition` (the player's,
/// the runtime's and the animations' are the prelude's): named by their path
/// (`kompoz::media_transformer::Composition`), or the Kotlin syntax's import of
/// `dev.kompozr.media.transformer.Composition`.
pub mod prelude {
    pub use crate::{
        AudioProcessor, ChannelMixingAudioProcessor, ChannelMixingMatrix, ClippingConfiguration, CompositionPlayer,
        CompositionPlayerListener, ConstantSpeedProvider, DefaultGainProvider, EditedMediaItem,
        EditedMediaItemSequence, Effects, ExportException, ExportResult, GainProcessor, InAppFragmentedMp4Muxer,
        InAppMp4Muxer, MuxerFactory, ProgressHolder, SonicAudioProcessor, SpeedProvider, TrackLayout, TrackPlacement,
        Transformer, TransitionKind, VideoCompositorSettings, remember_composition_player,
    };
}

#[cfg(test)]
mod tests;
