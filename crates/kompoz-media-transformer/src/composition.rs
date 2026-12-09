//! What is exported (Media3's `MediaItem`, `ClippingConfiguration`, `EditedMediaItem`, `EditedMediaItemSequence`,
//! `Composition`, `Effects`): media items, each clipped, sped up or slowed down, its sound or picture removed, with
//! effects of its own; sequences of them played one after another (the first one with video is the picture; every
//! sequence's sound is mixed: a second one is background music, looping until the others end); effects over the
//! whole composition; what HDR video becomes.

use crate::audio::AudioProcessor;
use crate::speed::SpeedProvider;
use kompoz_media_effect::{Effect, LookHdr};
use std::sync::{Arc, Mutex};

/// Media3's `C.TIME_END_OF_SOURCE`: a clip to the media's end.
pub const TIME_END_OF_SOURCE: i64 = i64::MIN;

/// Media3's `MediaItem.ClippingConfiguration`: the part of a media exported (ms).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ClippingConfiguration {
    pub start_position_ms: i64,
    /// [`TIME_END_OF_SOURCE`]: to its end.
    pub end_position_ms: i64,
}

impl Default for ClippingConfiguration {
    fn default() -> ClippingConfiguration {
        ClippingConfiguration::UNSET
    }
}

/// Media3's `MediaItem.ClippingConfiguration.Builder`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ClippingConfigurationBuilder(ClippingConfiguration);

impl ClippingConfiguration {
    /// All of it (Media3's `ClippingConfiguration.UNSET`).
    pub const UNSET: ClippingConfiguration =
        ClippingConfiguration { start_position_ms: 0, end_position_ms: TIME_END_OF_SOURCE };

    /// Kotlin: `MediaItem.ClippingConfiguration.Builder()`
    #[allow(non_snake_case)]
    pub fn Builder() -> ClippingConfigurationBuilder {
        ClippingConfigurationBuilder::default()
    }

    /// The start in µs.
    pub fn start_us(&self) -> i64 {
        self.start_position_ms.max(0) * 1000
    }

    /// The end in µs, none: the media's end.
    pub fn end_us(&self) -> Option<i64> {
        (self.end_position_ms != TIME_END_OF_SOURCE).then(|| self.end_position_ms.saturating_mul(1000))
    }
}

impl ClippingConfigurationBuilder {
    /// Kotlin: `setStartPositionMs(startPositionMs: Long)`
    pub fn set_start_position_ms(mut self, start_position_ms: i64) -> Self {
        self.0.start_position_ms = start_position_ms.max(0);
        self
    }
    /// Kotlin: `setEndPositionMs(endPositionMs: Long)`
    pub fn set_end_position_ms(mut self, end_position_ms: i64) -> Self {
        self.0.end_position_ms = end_position_ms;
        self
    }
    pub fn build(self) -> ClippingConfiguration {
        self.0
    }
}

/// Media3's `MediaItem` as the transformer takes it: a URI (a file path, `file:`, `content://`, an `asset:///`, an
/// http(s) URL: whatever the platform's player opens) and the part of it exported.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct MediaItem {
    pub uri: String,
    pub clipping_configuration: ClippingConfiguration,
}

/// Media3's `MediaItem.Builder`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct MediaItemBuilder(MediaItem);

impl MediaItem {
    /// Kotlin: `MediaItem.fromUri(uri: String)`
    pub fn from_uri(uri: impl Into<String>) -> MediaItem {
        MediaItem { uri: uri.into(), clipping_configuration: ClippingConfiguration::UNSET }
    }

    /// Kotlin: `MediaItem.Builder()`
    #[allow(non_snake_case)]
    pub fn Builder() -> MediaItemBuilder {
        MediaItemBuilder(MediaItem::from_uri(""))
    }

    /// Kotlin: `buildUpon()`
    pub fn build_upon(&self) -> MediaItemBuilder {
        MediaItemBuilder(self.clone())
    }
}

impl MediaItemBuilder {
    /// Kotlin: `setUri(uri: String)`
    pub fn set_uri(mut self, uri: impl Into<String>) -> Self {
        self.0.uri = uri.into();
        self
    }
    /// Kotlin: `setClippingConfiguration(clippingConfiguration: ClippingConfiguration)`
    pub fn set_clipping_configuration(mut self, clipping_configuration: ClippingConfiguration) -> Self {
        self.0.clipping_configuration = clipping_configuration;
        self
    }
    pub fn build(self) -> MediaItem {
        self.0
    }
}

/// Media3's `Effects`: sound processors and video effects, in order.
#[derive(Clone, Default)]
pub struct Effects {
    pub audio_processors: Vec<Arc<Mutex<dyn AudioProcessor>>>,
    pub video_effects: Vec<Effect>,
}

impl std::fmt::Debug for Effects {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Effects")
            .field("audio_processors", &self.audio_processors.len())
            .field("video_effects", &self.video_effects)
            .finish()
    }
}

impl Effects {
    /// Kotlin: `Effects(audioProcessors: List<AudioProcessor>, videoEffects: List<Effect>)`
    pub fn new(audio_processors: Vec<Arc<Mutex<dyn AudioProcessor>>>, video_effects: Vec<Effect>) -> Effects {
        Effects { audio_processors, video_effects }
    }

    /// None (Media3's `Effects.EMPTY`).
    pub fn empty() -> Effects {
        Effects::default()
    }

    /// An audio processor as `Effects` takes it (Kotlin's `listOf(processor)`'s element).
    pub fn processor(p: impl AudioProcessor + 'static) -> Arc<Mutex<dyn AudioProcessor>> {
        Arc::new(Mutex::new(p))
    }
}

/// Media3's `EditedMediaItem`: a media item and what is done to it.
#[derive(Clone, Debug)]
pub struct EditedMediaItem {
    pub media_item: MediaItem,
    pub remove_audio: bool,
    pub remove_video: bool,
    /// Media3's `flattenForSlowMotion`: not read (KompozR reads no slow-motion metadata yet).
    pub flatten_for_slow_motion: bool,
    pub effects: Effects,
    /// The speed through the item (none: 1).
    pub speed_provider: Option<Arc<dyn SpeedProvider>>,
}

/// Media3's `EditedMediaItem.Builder`.
#[derive(Clone, Debug)]
pub struct EditedMediaItemBuilder(EditedMediaItem);

impl EditedMediaItem {
    /// Kotlin: `EditedMediaItem.Builder(mediaItem: MediaItem)`
    #[allow(non_snake_case)]
    pub fn Builder(media_item: MediaItem) -> EditedMediaItemBuilder {
        EditedMediaItemBuilder(EditedMediaItem {
            media_item,
            remove_audio: false,
            remove_video: false,
            flatten_for_slow_motion: false,
            effects: Effects::empty(),
            speed_provider: None,
        })
    }

    /// Kotlin: `buildUpon()`
    pub fn build_upon(&self) -> EditedMediaItemBuilder {
        EditedMediaItemBuilder(self.clone())
    }
}

impl EditedMediaItemBuilder {
    /// Kotlin: `setRemoveAudio(removeAudio: Boolean)`
    pub fn set_remove_audio(mut self, remove_audio: bool) -> Self {
        self.0.remove_audio = remove_audio;
        self
    }
    /// Kotlin: `setRemoveVideo(removeVideo: Boolean)`
    pub fn set_remove_video(mut self, remove_video: bool) -> Self {
        self.0.remove_video = remove_video;
        self
    }
    /// Kotlin: `setFlattenForSlowMotion(flattenForSlowMotion: Boolean)`
    pub fn set_flatten_for_slow_motion(mut self, flatten_for_slow_motion: bool) -> Self {
        self.0.flatten_for_slow_motion = flatten_for_slow_motion;
        self
    }
    /// Kotlin: `setEffects(effects: Effects)`
    pub fn set_effects(mut self, effects: Effects) -> Self {
        self.0.effects = effects;
        self
    }
    /// Kotlin: `setSpeed(provider: SpeedProvider)`
    pub fn set_speed(mut self, provider: impl SpeedProvider + 'static) -> Self {
        self.0.speed_provider = Some(Arc::new(provider));
        self
    }
    pub fn build(self) -> EditedMediaItem {
        self.0
    }
}

/// Media3's `EditedMediaItemSequence`: items one after another; a looping one repeats until the composition's
/// other sequences end.
#[derive(Clone, Debug)]
pub struct EditedMediaItemSequence {
    pub edited_media_items: Vec<EditedMediaItem>,
    pub is_looping: bool,
}

/// Media3's `EditedMediaItemSequence.Builder`.
#[derive(Clone, Debug)]
pub struct EditedMediaItemSequenceBuilder(EditedMediaItemSequence);

impl EditedMediaItemSequence {
    /// Kotlin: `EditedMediaItemSequence(editedMediaItems: List<EditedMediaItem>, isLooping: Boolean = false)`
    pub fn new(edited_media_items: Vec<EditedMediaItem>, is_looping: bool) -> EditedMediaItemSequence {
        EditedMediaItemSequence { edited_media_items, is_looping }
    }

    /// Kotlin: `EditedMediaItemSequence.Builder(editedMediaItems: List<EditedMediaItem>)`
    #[allow(non_snake_case)]
    pub fn Builder(edited_media_items: Vec<EditedMediaItem>) -> EditedMediaItemSequenceBuilder {
        EditedMediaItemSequenceBuilder(EditedMediaItemSequence::new(edited_media_items, false))
    }
}

impl EditedMediaItemSequenceBuilder {
    /// Kotlin: `addItem(item: EditedMediaItem)`
    pub fn add_item(mut self, item: EditedMediaItem) -> Self {
        self.0.edited_media_items.push(item);
        self
    }
    /// Kotlin: `setIsLooping(isLooping: Boolean)`
    pub fn set_is_looping(mut self, is_looping: bool) -> Self {
        self.0.is_looping = is_looping;
        self
    }
    pub fn build(self) -> EditedMediaItemSequence {
        self.0
    }
}

/// Media3's `Composition.HdrMode`: what HDR video becomes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum HdrMode {
    /// Stays HDR (PQ stays PQ, HLG stays HLG; HEVC Main 10), effects applied in SDR space; tone mapped where the
    /// device can't encode HDR (a fallback the listener hears of).
    #[default]
    KeepHdr,
    /// Tone mapped to SDR BT.709 by MediaCodec (Media3's): KompozR tone maps on the GPU either way.
    ToneMapHdrToSdrUsingMediaCodec,
    /// Tone mapped to SDR BT.709 on the GPU.
    ToneMapHdrToSdrUsingOpenGl,
    /// HDR video's values taken as SDR's (no conversion: what an SDR encoder of HDR input gives).
    ExperimentalForceInterpretHdrAsSdr,
}

impl HdrMode {
    /// The look's handling of HDR video for this mode.
    pub fn look_hdr(self) -> LookHdr {
        match self {
            HdrMode::KeepHdr | HdrMode::ExperimentalForceInterpretHdrAsSdr => LookHdr::KeepHdr,
            HdrMode::ToneMapHdrToSdrUsingMediaCodec | HdrMode::ToneMapHdrToSdrUsingOpenGl => LookHdr::ToneMapToSdr,
        }
    }
}

/// Media3's `Composition`: sequences played together, effects over all of them, what HDR becomes.
#[derive(Clone, Debug)]
pub struct Composition {
    pub sequences: Vec<EditedMediaItemSequence>,
    pub effects: Effects,
    pub hdr_mode: HdrMode,
    /// Media3's `transmuxAudio` / `transmuxVideo`: not read (KompozR encodes again; copying the stream comes later).
    pub transmux_audio: bool,
    pub transmux_video: bool,
}

/// Media3's `Composition.Builder`.
#[derive(Clone, Debug)]
pub struct CompositionBuilder(Composition);

impl Composition {
    /// Media3's `Composition.HDR_MODE_KEEP_HDR`.
    pub const HDR_MODE_KEEP_HDR: HdrMode = HdrMode::KeepHdr;
    /// Media3's `Composition.HDR_MODE_TONE_MAP_HDR_TO_SDR_USING_MEDIACODEC`.
    pub const HDR_MODE_TONE_MAP_HDR_TO_SDR_USING_MEDIACODEC: HdrMode = HdrMode::ToneMapHdrToSdrUsingMediaCodec;
    /// Media3's `Composition.HDR_MODE_TONE_MAP_HDR_TO_SDR_USING_OPEN_GL`.
    pub const HDR_MODE_TONE_MAP_HDR_TO_SDR_USING_OPEN_GL: HdrMode = HdrMode::ToneMapHdrToSdrUsingOpenGl;
    /// Media3's `Composition.HDR_MODE_EXPERIMENTAL_FORCE_INTERPRET_HDR_AS_SDR`.
    pub const HDR_MODE_EXPERIMENTAL_FORCE_INTERPRET_HDR_AS_SDR: HdrMode = HdrMode::ExperimentalForceInterpretHdrAsSdr;

    /// Kotlin: `Composition.Builder(sequences: List<EditedMediaItemSequence>)`
    #[allow(non_snake_case)]
    pub fn Builder(sequences: Vec<EditedMediaItemSequence>) -> CompositionBuilder {
        CompositionBuilder(Composition {
            sequences,
            effects: Effects::empty(),
            hdr_mode: HdrMode::KeepHdr,
            transmux_audio: false,
            transmux_video: false,
        })
    }

    /// One item alone (what `Transformer.start(editedMediaItem, path)` exports).
    pub fn of_item(item: EditedMediaItem) -> Composition {
        Composition::Builder(vec![EditedMediaItemSequence::new(vec![item], false)]).build()
    }

    /// Kotlin: `buildUpon()`
    pub fn build_upon(&self) -> CompositionBuilder {
        CompositionBuilder(self.clone())
    }
}

impl CompositionBuilder {
    /// Kotlin: `setEffects(effects: Effects)`
    pub fn set_effects(mut self, effects: Effects) -> Self {
        self.0.effects = effects;
        self
    }
    /// Kotlin: `setHdrMode(hdrMode: Int)`
    pub fn set_hdr_mode(mut self, hdr_mode: HdrMode) -> Self {
        self.0.hdr_mode = hdr_mode;
        self
    }
    /// Kotlin: `setTransmuxAudio(transmuxAudio: Boolean)`
    pub fn set_transmux_audio(mut self, transmux_audio: bool) -> Self {
        self.0.transmux_audio = transmux_audio;
        self
    }
    /// Kotlin: `setTransmuxVideo(transmuxVideo: Boolean)`
    pub fn set_transmux_video(mut self, transmux_video: bool) -> Self {
        self.0.transmux_video = transmux_video;
        self
    }
    pub fn build(self) -> Composition {
        self.0
    }
}
