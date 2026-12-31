//! What is exported (Media3's `MediaItem`, `ClippingConfiguration`, `EditedMediaItem`, `EditedMediaItemSequence`,
//! `Composition`, `Effects`): media items, each clipped, sped up or slowed down, its sound or picture removed, with
//! effects of its own; sequences of them played one after another, with gaps between them (`add_gap`, or each
//! item at its own start: [`EditedMediaItemSequence::from_timeline`]) and transitions ([`Transition`]); every
//! sequence with video a layer of the picture, stacked and placed by the composition's
//! [`VideoCompositorSettings`] (sequence 0 on top); every sequence's sound mixed (a looping one is background
//! music, repeating until the others end); effects over the whole composited picture; what HDR video becomes.

use crate::audio::AudioProcessor;
use crate::compositor::{DefaultVideoCompositorSettings, VideoCompositorSettings};
use crate::gain::FadeProvider;
use crate::speed::{SpeedProvider, TIME_UNSET, TimeMap};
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
    /// Media3's `mediaId` (a gap's is [`EditedMediaItem::GAP_MEDIA_ID`]).
    pub media_id: String,
    pub uri: String,
    pub clipping_configuration: ClippingConfiguration,
}

/// Media3's `MediaItem.Builder`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct MediaItemBuilder(MediaItem);

impl MediaItem {
    /// Kotlin: `MediaItem.fromUri(uri: String)`
    pub fn from_uri(uri: impl Into<String>) -> MediaItem {
        MediaItem { media_id: String::new(), uri: uri.into(), clipping_configuration: ClippingConfiguration::UNSET }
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
    /// Kotlin: `setMediaId(mediaId: String)`
    pub fn set_media_id(mut self, media_id: impl Into<String>) -> Self {
        self.0.media_id = media_id.into();
        self
    }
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

/// (stage 20) A transition's kind (KompozR's: Media3's Transformer has none).
///
/// Within a sequence (the item overlapping the one before it): `Crossfade` blends the two pictures; `FadeToBlack`
/// fades the first to black over the first half and the second in from black over the second; `SlideLeft` pushes
/// the first out to the left as the second comes in from the right (`SlideRight` the other way). Against the
/// layers below (an item with nothing before it to overlap: a sequence's first item, one after a gap, and every
/// `transition_out`): `Crossfade` fades the layer in (out) over them, `FadeToBlack` brings it from (takes it to)
/// black — that layer's picture only —, a slide moves it in (out) across its own place, clipped to it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TransitionKind {
    Crossfade,
    FadeToBlack,
    SlideLeft,
    SlideRight,
}

/// (stage 20) A transition of an item in or out (KompozR's): its kind and how long it takes, 0.2 to 2 s.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Transition {
    pub kind: TransitionKind,
    pub duration_us: i64,
}

impl Transition {
    /// The shortest transition, µs.
    pub const MIN_DURATION_US: i64 = 200_000;
    /// The longest, µs.
    pub const MAX_DURATION_US: i64 = 2_000_000;

    /// A transition of `kind` for `duration_us`; an error outside 0.2..2 s.
    pub fn new(kind: TransitionKind, duration_us: i64) -> Result<Transition, String> {
        let t = Transition { kind, duration_us };
        t.check()?;
        Ok(t)
    }

    /// Whether its duration is one a transition can have (an error saying it isn't).
    pub fn check(&self) -> Result<(), String> {
        match (Transition::MIN_DURATION_US..=Transition::MAX_DURATION_US).contains(&self.duration_us) {
            true => Ok(()),
            false => Err(format!("a transition takes 200 ms to 2 s, not {} µs", self.duration_us)),
        }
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
    /// Media3's `durationUs`: a gap's length ([`TIME_UNSET`] for a media item, whose length is its media's).
    pub duration_us: i64,
    /// (stage 20) How it comes in (KompozR's): over the item before it in its sequence, which it then overlaps by
    /// the transition's duration (the sequence that much shorter), else over the layers below.
    pub transition_in: Option<Transition>,
    /// (stage 20) How it goes out over the layers below (KompozR's): where the next item of its sequence doesn't
    /// come in over it.
    pub transition_out: Option<Transition>,
    /// (stage 20) Where it starts in its sequence's output, µs, as [`EditedMediaItemSequence::from_timeline`] set it
    /// (none: after the item before it).
    pub timeline_start_us: Option<i64>,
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
            duration_us: TIME_UNSET,
            transition_in: None,
            transition_out: None,
            timeline_start_us: None,
        })
    }

    /// Kotlin: `buildUpon()`
    pub fn build_upon(&self) -> EditedMediaItemBuilder {
        EditedMediaItemBuilder(self.clone())
    }

    /// The media ID of a gap's item (Media3's `EditedMediaItem.GAP_MEDIA_ID`).
    pub const GAP_MEDIA_ID: &'static str = "androidx-media3-GapMediaItem";

    /// A gap of `duration_us` (what `add_gap` adds): nothing on its layer, no sound.
    pub fn gap(duration_us: i64) -> EditedMediaItem {
        EditedMediaItem::Builder(MediaItem::Builder().set_media_id(EditedMediaItem::GAP_MEDIA_ID).build())
            .set_duration_us(duration_us)
            .build()
    }

    /// Whether it is a gap (Media3's `isGap()`).
    pub fn is_gap(&self) -> bool {
        self.media_item.media_id == EditedMediaItem::GAP_MEDIA_ID
    }

    /// How long it is in the output (its clipped length at its speed; a gap's duration), where that is known
    /// without opening its media (its clipping has an end).
    pub fn known_output_duration_us(&self) -> Option<i64> {
        if self.is_gap() {
            return Some(self.duration_us.max(0));
        }
        let clip = self.media_item.clipping_configuration;
        let end = clip.end_us()?;
        Some(TimeMap::new(self.speed_provider.as_deref(), (end - clip.start_us()).max(0)).output_duration_us())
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
    /// Kotlin: `setDurationUs(durationUs: Long)`
    pub fn set_duration_us(mut self, duration_us: i64) -> Self {
        self.0.duration_us = duration_us;
        self
    }
    /// (stage 20) How it comes in (KompozR's; see [`EditedMediaItem::transition_in`]).
    pub fn set_transition_in(mut self, transition: Transition) -> Self {
        self.0.transition_in = Some(transition);
        self
    }
    /// (stage 20) How it goes out over the layers below (KompozR's; see [`EditedMediaItem::transition_out`]).
    pub fn set_transition_out(mut self, transition: Transition) -> Self {
        self.0.transition_out = Some(transition);
        self
    }
    pub fn build(self) -> EditedMediaItem {
        self.0
    }
}

/// (stage 20) A fade of a sequence's sound at the composition's end (KompozR's): over its last `duration_us`, of
/// `shape` (`DefaultGainProvider::FADE_OUT_LINEAR`, …).
#[derive(Clone)]
pub struct EndFade {
    pub duration_us: i64,
    pub shape: Arc<dyn FadeProvider>,
}

impl std::fmt::Debug for EndFade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EndFade").field("duration_us", &self.duration_us).finish()
    }
}

/// Media3's `EditedMediaItemSequence`: items one after another (gaps among them: nothing on its layer, silence); a
/// looping one repeats until the composition's other sequences end.
#[derive(Clone, Debug)]
pub struct EditedMediaItemSequence {
    pub edited_media_items: Vec<EditedMediaItem>,
    pub is_looping: bool,
    /// (stage 20) Its sound faded out at the composition's end (a looping one's music cut there). KompozR's.
    pub audio_fade_out_at_end: Option<EndFade>,
}

/// Media3's `EditedMediaItemSequence.Builder`.
#[derive(Clone, Debug)]
pub struct EditedMediaItemSequenceBuilder(EditedMediaItemSequence);

impl EditedMediaItemSequence {
    /// Kotlin: `EditedMediaItemSequence(editedMediaItems: List<EditedMediaItem>, isLooping: Boolean = false)`
    pub fn new(edited_media_items: Vec<EditedMediaItem>, is_looping: bool) -> EditedMediaItemSequence {
        EditedMediaItemSequence { edited_media_items, is_looping, audio_fade_out_at_end: None }
    }

    /// (stage 20) Items each at its own start in the sequence's output (µs, after their speed; KompozR's, for an
    /// editor's timeline), sorted by their starts: nothing between one's end and the next one's start (a gap). Two
    /// may overlap only by the later one's `transition_in` (it then comes in over the earlier one), give or take a
    /// frame; an end and a start within a frame of each other meet. The export checks it again with the media's
    /// lengths and one frame of its rate (an error there: `ERROR_CODE_FAILED_RUNTIME_CHECK`); this checks what the
    /// clippings say, to a frame at 60 fps. A start under 0, two items at one start, or such an overlap: an error.
    pub fn from_timeline(items: Vec<(i64, EditedMediaItem)>) -> Result<EditedMediaItemSequence, String> {
        let mut items = items;
        items.sort_by_key(|(start, _)| *start);
        if let Some((start, _)) = items.iter().find(|(start, _)| *start < 0) {
            return Err(format!("an item starts at {start} µs, before the sequence"));
        }
        if let Some(w) = items.windows(2).find(|w| w[0].0 == w[1].0) {
            return Err(format!("two items start at {} µs", w[0].0));
        }
        let items: Vec<EditedMediaItem> = items
            .into_iter()
            .map(|(start, item)| EditedMediaItem { timeline_start_us: Some(start), ..item })
            .collect();
        let lengths: Vec<Option<i64>> = items.iter().map(EditedMediaItem::known_output_duration_us).collect();
        crate::timeline::place(&items, &lengths, 1_000_000 / 60)?;
        Ok(EditedMediaItemSequence::new(items, false))
    }

    /// Kotlin: `buildUpon()`
    pub fn build_upon(&self) -> EditedMediaItemSequenceBuilder {
        EditedMediaItemSequenceBuilder(self.clone())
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
    /// Kotlin: `addItems(items: List<EditedMediaItem>)`
    pub fn add_items(mut self, items: Vec<EditedMediaItem>) -> Self {
        self.0.edited_media_items.extend(items);
        self
    }
    /// A gap of `duration_us`: nothing on the sequence's layer (the layers below show; black where there are none),
    /// no sound.
    ///
    /// Kotlin: `addGap(durationUs: Long)`
    pub fn add_gap(mut self, duration_us: i64) -> Self {
        self.0.edited_media_items.push(EditedMediaItem::gap(duration_us));
        self
    }
    /// Kotlin: `setIsLooping(isLooping: Boolean)`
    pub fn set_is_looping(mut self, is_looping: bool) -> Self {
        self.0.is_looping = is_looping;
        self
    }
    /// (stage 20) Its sound faded out over the composition's last `duration_us`, of `shape`
    /// (`DefaultGainProvider::FADE_OUT_LINEAR`, …): looping music ending with the video instead of being cut.
    /// KompozR's.
    pub fn set_audio_fade_out_at_end(mut self, duration_us: i64, shape: impl FadeProvider + 'static) -> Self {
        self.0.audio_fade_out_at_end = Some(EndFade { duration_us, shape: Arc::new(shape) });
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
///
/// Every sequence with video is a layer: sequence 0's is on top, each later one under the one before it (Media3's
/// `DefaultVideoCompositor` order), placed by the [`VideoCompositorSettings`] (by default each centred at its own
/// size in a picture of the first one's). The composition's `effects` are drawn once, on the composited picture,
/// after each item's own and the compositing (Media3's order).
#[derive(Clone, Debug)]
pub struct Composition {
    pub sequences: Vec<EditedMediaItemSequence>,
    /// (stage 20) The picture's size and each layer's place (Media3's `videoCompositorSettings`).
    pub video_compositor_settings: Arc<dyn VideoCompositorSettings>,
    /// (stage 20) The output's frames a second where the export draws on a clock of its own (KompozR's; none: the
    /// first video's rate, 60 at most). One video sequence with neither gaps nor transitions keeps its source's
    /// frames and times whatever this says.
    pub frame_rate: Option<f32>,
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
            video_compositor_settings: Arc::new(DefaultVideoCompositorSettings),
            frame_rate: None,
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
    /// The picture's size and where each layer goes (sequence 0 on top): Media3's settings, or a
    /// [`TrackLayout`](crate::TrackLayout).
    ///
    /// Kotlin: `setVideoCompositorSettings(videoCompositorSettings: VideoCompositorSettings)`
    pub fn set_video_compositor_settings(mut self, settings: impl VideoCompositorSettings + 'static) -> Self {
        self.0.video_compositor_settings = Arc::new(settings);
        self
    }
    /// (stage 20) The output's frame rate where the export draws on a clock of its own (several video sequences,
    /// gaps or transitions): each layer shows its frame at or before each tick. KompozR's (Media3 ticks on the
    /// first sequence's frames). One video sequence without gaps or transitions keeps its source's frames.
    pub fn set_frame_rate(mut self, frames_per_second: f32) -> Self {
        self.0.frame_rate = (frames_per_second > 0.0).then_some(frames_per_second.min(240.0));
        self
    }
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
