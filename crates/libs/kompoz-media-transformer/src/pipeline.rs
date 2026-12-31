//! An export, on its own thread: the composition's items probed and placed (clipping, speed, gaps, timeline starts,
//! transitions; looping sequences repeated until the others end); the pictures drawn on the GPU — every video
//! sequence a layer, each of its items decoded only while it is on screen, composited, the composition's effects
//! over them — and encoded; every sequence's sound decoded, stretched, processed, faded, made the output's format
//! and mixed, written alongside the pictures up to their time.
//!
//! Two clocks: one video sequence with neither gaps nor transitions keeps its source's frames and their times (no
//! frame made or dropped but where a later item is faster than 60 fps); otherwise the export draws on a clock of
//! its own (the composition's frame rate), each layer showing its frame at or before each tick.

use crate::audio::{AudioFormat, AudioProcessor, ChannelMixingMatrix, Resampler, StreamMetadata, mix_into};
use crate::composition::{Composition, EditedMediaItem, HdrMode};
use crate::compositor::{LayerPlacement, VideoCompositorSettings};
use crate::gain::FadeProvider;
use crate::speed::TimeMap;
use crate::timeline::{self, Placed};
use crate::transformer::{AUDIO_AAC, AUDIO_OPUS, ExportException, ExportResult, VIDEO_H264, VIDEO_H265};
use kompoz_graphics::Rect;
use kompoz_media_effect::{Affine, VideoEffects};
use kompoz_media_engine::export::{
    AudioDecoder, AudioEncoding, ExportPlatform, FragmentOutput, MediaSink, PcmFormat, SinkOutput, SinkSettings,
    VideoDecoder, VideoEncoding, VideoTrackInfo, YuvLayout,
};
use kompoz_media_engine::time_stretch::TimeStretch;
use kompoz_video::{ColorTransfer, GpuVideoFrame, LookHdr, VideoLook};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

/// One layer of a picture: a decoded frame, its item's effects and look, where it goes, and the black over it (0..1:
/// a fade through black).
#[derive(Clone)]
pub struct Layer {
    pub frame: Arc<GpuVideoFrame>,
    pub effects: VideoEffects,
    pub look: Option<VideoLook>,
    pub placement: LayerPlacement,
    pub black: f32,
}

/// A picture to draw: its layers (bottom first) composited into `size` (on black), then the composition's
/// `effects` (its colours by `look`) over it, at `t_us` of the output. (stage 20) `scale`: the drawn picture's pixels
/// for each of `size`'s (1: an export's; a preview's smaller picture, under 1: the layers placed, the overlays sized
/// in `size`'s pixels, all of it drawn that much smaller).
pub struct Picture<'a> {
    pub size: (i32, i32),
    pub layers: &'a [Layer],
    pub effects: &'a VideoEffects,
    pub look: Option<&'a VideoLook>,
    pub t_us: i64,
    pub scale: f32,
}

impl Picture<'_> {
    /// The size it is drawn at (`size` times `scale`, at least 1 × 1).
    pub fn drawn_size(&self) -> (i32, i32) {
        let s = if self.scale > 0.0 { self.scale.min(1.0) } else { 1.0 };
        (((self.size.0 as f32 * s).round() as i32).max(1), ((self.size.1 as f32 * s).round() as i32).max(1))
    }
}

/// What draws the export's pictures into the encoder's, and (stage 20) a preview's into its frames (the GPU's, or a
/// test's).
pub trait FrameRenderer {
    fn imports_hardware_buffers(&self) -> bool;
    /// `picture` drawn, fitted into the output, made `layout`'s YCbCr.
    fn render(&mut self, picture: &Picture<'_>, layout: &YuvLayout) -> Result<Vec<u8>, String>;
    /// (stage 20) `picture` drawn, fitted into the output, as straight RGBA of 8 bits a channel, rows of the
    /// output's width (an SDR renderer's: what a [`CompositionPlayer`](crate::CompositionPlayer) shows).
    fn render_rgba(&mut self, picture: &Picture<'_>) -> Result<Vec<u8>, String>;
}

impl FrameRenderer for crate::gpu::GpuFrames {
    fn imports_hardware_buffers(&self) -> bool {
        crate::gpu::GpuFrames::imports_hardware_buffers(self)
    }
    fn render(&mut self, picture: &Picture<'_>, layout: &YuvLayout) -> Result<Vec<u8>, String> {
        crate::gpu::GpuFrames::render(self, picture, layout)
    }
    fn render_rgba(&mut self, picture: &Picture<'_>) -> Result<Vec<u8>, String> {
        crate::gpu::GpuFrames::render_rgba(self, picture)
    }
}

/// Makes the renderer for an export of `width` × `height`, HDR in a transfer where given.
pub type RendererFactory =
    Arc<dyn Fn(i32, i32, Option<ColorTransfer>) -> Result<Box<dyn FrameRenderer>, String> + Send + Sync>;

/// The GPU's renderer.
pub fn gpu_renderer() -> RendererFactory {
    Arc::new(|w, h, hdr| Ok(Box::new(crate::gpu::GpuFrames::new(w, h, hdr)?) as Box<dyn FrameRenderer>))
}

/// What an export runs with.
pub struct Job {
    pub composition: Composition,
    /// The file written (none: the stream alone).
    pub path: Option<String>,
    /// (stage 20) The app's stream the fragmented MP4 is written to too (taken as the sink is made).
    pub output_stream: Mutex<Option<Box<dyn std::io::Write + Send>>>,
    /// (stage 20) Fragmented MP4 in fragments of this (µs), none: an MP4 file.
    pub fragment_duration_us: Option<i64>,
    pub video_mime: Option<String>,
    pub audio_mime: Option<String>,
    pub platform: Arc<dyn ExportPlatform>,
    pub renderer: RendererFactory,
    pub cancel: Arc<AtomicBool>,
    /// 0..100, −1 until known.
    pub progress: Arc<AtomicI32>,
    /// What fell back (said to the listener).
    pub fallbacks: Arc<Mutex<Vec<String>>>,
}

/// One item as probed: what it has, its part of its media, how it is timed and drawn.
pub(crate) struct Item {
    pub(crate) edited: EditedMediaItem,
    /// Its video track (none: none, removed, a gap's, or its layer not shown).
    pub(crate) video: Option<VideoTrackInfo>,
    /// Its sound's format (none: none, removed, a gap's).
    pub(crate) audio: Option<PcmFormat>,
    pub(crate) start_us: i64,
    pub(crate) end_us: i64,
    pub(crate) map: TimeMap,
    pub(crate) effects: VideoEffects,
    /// Its frames' size after its effects (px).
    pub(crate) size: (f32, f32),
}

impl Item {
    fn output_us(&self) -> i64 {
        self.map.output_duration_us()
    }

    /// (stage 20) What it is decoded from: its media and its part of it (a preview keeps an item's decoders while
    /// these stay, whatever else of it changes).
    pub(crate) fn key(&self) -> ItemKey {
        ItemKey { uri: self.edited.media_item.uri.clone(), clipping: self.edited.media_item.clipping_configuration }
    }
}

/// (stage 20) An item's identity for its decoders: its URI and its clipping.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) struct ItemKey {
    pub(crate) uri: String,
    pub(crate) clipping: crate::composition::ClippingConfiguration,
}

pub(crate) struct Sequence {
    pub(crate) items: Vec<Item>,
    pub(crate) placed: Placed,
    pub(crate) looping: bool,
    pub(crate) end_fade: Option<(i64, Arc<dyn FadeProvider>)>,
    /// Its input id where it is a layer (an item of it may have video), and whether that is shown.
    pub(crate) input: Option<usize>,
    pub(crate) shown: bool,
}

impl Sequence {
    pub(crate) fn duration_us(&self) -> i64 {
        self.placed.duration_us
    }
    /// Whether it draws anything: shown, with an item of video.
    pub(crate) fn draws(&self) -> bool {
        self.shown && self.items.iter().any(|i| i.video.is_some())
    }
    /// Its layer's size: its first video item's, after its effects.
    pub(crate) fn input_size(&self) -> (f32, f32) {
        self.items.iter().find(|i| i.video.is_some()).map_or((0.0, 0.0), |i| i.size)
    }
    /// The round and the time in it that `t_us` of the output is (none: past its end, it not looping).
    pub(crate) fn local(&self, t_us: i64) -> Option<(i64, i64)> {
        let d = self.duration_us();
        match self.looping && d > 0 {
            true => Some((t_us / d, t_us % d)),
            false => (t_us < d).then_some((0, t_us)),
        }
    }
}

fn io_error(message: String) -> ExportException {
    ExportException::new(ExportException::ERROR_CODE_IO_UNSPECIFIED, message)
}

pub(crate) fn decoding_error(message: String) -> ExportException {
    ExportException::new(ExportException::ERROR_CODE_DECODING_FAILED, message)
}

pub(crate) fn decoder_init_error(uri: &str, e: String) -> ExportException {
    ExportException::new(ExportException::ERROR_CODE_DECODER_INIT_FAILED, format!("{uri}: {e}"))
}

/// What the items' media are asked as they are probed: their tracks' descriptions. An export's opens a decoder for
/// each and closes it again; (stage 20) a preview's keeps what it opened for the items' pictures and sound, and leaves
/// out (and reports) a media it can't open instead of failing.
pub(crate) trait Probe {
    /// Whether `uri` can be there at all (an export: a file that isn't is an error).
    fn check(&mut self, uri: &str) -> Result<(), ExportException> {
        let _ = uri;
        Ok(())
    }
    /// `uri`'s video track (`shown`: its layer is drawn, its decoder giving the renderer's frames), none where it has
    /// none.
    fn video(&mut self, uri: &str, shown: bool) -> Result<Option<VideoTrackInfo>, ExportException>;
    /// `uri`'s sound's format and duration, none where it has none.
    fn audio(&mut self, uri: &str) -> Result<Option<(PcmFormat, Option<i64>)>, ExportException>;
    /// Whether `uri` couldn't be opened and is left out (a preview's: its item shows nothing and is silent, in its
    /// place where its clipping says how long it is, else not placed at all).
    fn left_out(&mut self, uri: &str) -> bool {
        let _ = uri;
        false
    }
}

/// An export's probe: each decoder opened for its track's description and closed again.
struct ExportProbe<'a>(&'a dyn ExportPlatform);

/// A media's file that isn't there (a path, a `file://` URI): an error saying so.
fn check_file(uri: &str) -> Result<(), ExportException> {
    match local_path(uri) {
        Some(path) if !path.is_file() => {
            Err(ExportException::new(ExportException::ERROR_CODE_IO_FILE_NOT_FOUND, format!("{uri}: no such file")))
        }
        _ => Ok(()),
    }
}

impl Probe for ExportProbe<'_> {
    fn check(&mut self, uri: &str) -> Result<(), ExportException> {
        check_file(uri)
    }
    fn video(&mut self, uri: &str, shown: bool) -> Result<Option<VideoTrackInfo>, ExportException> {
        Ok(self.0.open_video(uri, shown).map_err(|e| decoder_init_error(uri, e))?.map(|v| v.info().clone()))
    }
    fn audio(&mut self, uri: &str) -> Result<Option<(PcmFormat, Option<i64>)>, ExportException> {
        Ok(self.0.open_audio(uri).map_err(|e| decoder_init_error(uri, e))?.map(|a| (a.format(), a.duration_us())))
    }
}

/// The composition's items probed through `media` (a layer not shown opens no video decoder), not yet placed.
pub(crate) fn probe(composition: &Composition, media: &mut dyn Probe) -> Result<Vec<Sequence>, ExportException> {
    let settings = &composition.video_compositor_settings;
    let mut sequences = Vec::new();
    let mut next_input = 0;
    for seq in &composition.sequences {
        let is_input = seq.edited_media_items.iter().any(|i| !i.is_gap() && !i.remove_video);
        let input = is_input.then(|| {
            next_input += 1;
            next_input - 1
        });
        let shown = input.is_some_and(|i| settings.shows_input(i));
        let mut items = Vec::new();
        for edited in &seq.edited_media_items {
            if edited.is_gap() {
                let d = edited.duration_us.max(0);
                items.push(Item {
                    edited: edited.clone(),
                    video: None,
                    audio: None,
                    start_us: 0,
                    end_us: d,
                    map: TimeMap::new(None, d),
                    effects: VideoEffects::default(),
                    size: (0.0, 0.0),
                });
                continue;
            }
            let uri = &edited.media_item.uri;
            media.check(uri)?;
            let video = match !edited.remove_video && shown {
                true => media.video(uri, true)?,
                false => None,
            };
            let audio = match edited.remove_audio {
                true => None,
                false => media.audio(uri)?,
            };
            let clip = edited.media_item.clipping_configuration;
            if media.left_out(uri) {
                let Some(end_us) = clip.end_us().filter(|e| *e > clip.start_us()) else { continue };
                let start_us = clip.start_us();
                items.push(Item {
                    edited: edited.clone(),
                    video: None,
                    audio: None,
                    start_us,
                    end_us,
                    map: TimeMap::new(edited.speed_provider.as_deref(), end_us - start_us),
                    effects: VideoEffects::default(),
                    size: (0.0, 0.0),
                });
                continue;
            }
            let mut duration = video.as_ref().and_then(|v| v.duration_us).or_else(|| audio.as_ref().and_then(|a| a.1));
            if duration.is_none() && clip.end_us().is_none() && !edited.remove_video && !shown {
                // (a hidden layer's item whose length nothing else says: its video asked, once)
                duration = media.video(uri, false)?.and_then(|v| v.duration_us);
            }
            let start_us = clip.start_us();
            let end_us = match (clip.end_us(), duration) {
                (Some(e), Some(d)) => e.min(d),
                (Some(e), None) => e,
                (None, Some(d)) => d,
                (None, None) => return Err(io_error(format!("{uri}: its duration isn't known"))),
            };
            if end_us <= start_us {
                return Err(io_error(format!("{uri}: nothing between {start_us} µs and {end_us} µs")));
            }
            let map = TimeMap::new(edited.speed_provider.as_deref(), end_us - start_us);
            let effects = VideoEffects::new(edited.effects.video_effects.clone());
            let size = video.as_ref().map_or((0.0, 0.0), |i| {
                let (dw, dh) = i.display_size;
                effects.plan(dw as f32, dh as f32, 0).output_size()
            });
            items.push(Item {
                edited: edited.clone(),
                video,
                audio: audio.map(|a| a.0),
                start_us,
                end_us,
                map,
                effects,
                size,
            });
        }
        sequences.push(Sequence {
            items,
            placed: Placed { spans: Vec::new(), duration_us: 0 },
            looping: seq.is_looping,
            end_fade: seq.audio_fade_out_at_end.as_ref().map(|f| (f.duration_us, f.shape.clone())),
            input,
            shown,
        });
    }
    Ok(sequences)
}

/// Each sequence's items placed, starts snapped within `tolerance_us` (an output frame).
pub(crate) fn place(sequences: &mut [Sequence], tolerance_us: i64) -> Result<(), ExportException> {
    for (k, seq) in sequences.iter_mut().enumerate() {
        let edited: Vec<EditedMediaItem> = seq.items.iter().map(|i| i.edited.clone()).collect();
        let lengths: Vec<Option<i64>> = seq.items.iter().map(|i| Some(i.output_us())).collect();
        seq.placed = timeline::place(&edited, &lengths, tolerance_us).map_err(|e| {
            ExportException::new(ExportException::ERROR_CODE_FAILED_RUNTIME_CHECK, format!("sequence {k}: {e}"))
        })?;
    }
    Ok(())
}

/// The file a URI names on this device (a path, a `file://` URI without escapes), if it names one.
fn local_path(uri: &str) -> Option<&std::path::Path> {
    let path = if uri.starts_with('/') { uri } else { uri.strip_prefix("file://").filter(|p| !p.contains('%'))? };
    Some(std::path::Path::new(path))
}

/// The output's video format: `wanted` (H.264 by default), else the other one the platform encodes (said as a
/// fallback); neither: the export can't be done here.
fn choose_video_mime(
    platform: &dyn ExportPlatform,
    wanted: &str,
    fallbacks: &Mutex<Vec<String>>,
) -> Result<String, ExportException> {
    if platform.can_encode(wanted, false) {
        return Ok(wanted.to_string());
    }
    let other = if wanted == VIDEO_H265 { VIDEO_H264 } else { VIDEO_H265 };
    if platform.can_encode(other, false) {
        fallbacks.lock().unwrap_or_else(|e| e.into_inner()).push(format!("no {wanted} encoder: {other}"));
        return Ok(other.to_string());
    }
    Err(ExportException::new(
        ExportException::ERROR_CODE_ENCODING_FORMAT_UNSUPPORTED,
        format!("this device has no video encoder the export can use (neither {wanted} nor {other})"),
    ))
}

/// The output's sound format: `wanted` (AAC by default), else the other one the platform encodes (AAC or Opus, said
/// as a fallback); neither: the export can't be done here.
fn choose_audio_mime(
    platform: &dyn ExportPlatform,
    wanted: &str,
    fallbacks: &Mutex<Vec<String>>,
) -> Result<String, ExportException> {
    if platform.can_encode(wanted, false) {
        return Ok(wanted.to_string());
    }
    let other = if wanted == AUDIO_OPUS { AUDIO_AAC } else { AUDIO_OPUS };
    if platform.can_encode(other, false) {
        fallbacks.lock().unwrap_or_else(|e| e.into_inner()).push(format!("no {wanted} encoder: {other}"));
        return Ok(other.to_string());
    }
    Err(ExportException::new(
        ExportException::ERROR_CODE_ENCODING_FORMAT_UNSUPPORTED,
        format!("this device has no audio encoder the export can use (neither {wanted} nor {other})"),
    ))
}

/// An even size at least 2 × 2 (what encoders take).
fn even(v: f32) -> i32 {
    ((v.round() as i32) & !1).max(2)
}

/// What every picture of the export (or (stage 20) a preview) is drawn with.
pub(crate) struct Drawing<'a> {
    pub(crate) settings: &'a dyn VideoCompositorSettings,
    /// The composited picture's size.
    pub(crate) size: (i32, i32),
    pub(crate) effects: VideoEffects,
    pub(crate) look: Option<VideoLook>,
    /// The items' looks' HDR handling.
    pub(crate) look_hdr: LookHdr,
    pub(crate) force_sdr: bool,
    /// (stage 20) The drawn picture's pixels for each of `size`'s (1: an export's; a preview's smaller picture).
    pub(crate) scale: f32,
}

impl Drawing<'_> {
    /// The layer of `item`'s `frame` (input `input`, its size `input_size`) at `t_us` of the output, as `look` shows
    /// it; none where it shows nothing.
    pub(crate) fn layer(
        &self,
        item: &Item,
        input: usize,
        input_size: (f32, f32),
        frame: Arc<GpuVideoFrame>,
        t_us: i64,
        look: timeline::SpanLook,
    ) -> Option<Layer> {
        let out = (self.size.0 as f32, self.size.1 as f32);
        let mut placement = self.settings.placement(input, t_us, item.size, input_size, out);
        placement.alpha = (placement.alpha * look.alpha).clamp(0.0, 1.0);
        if placement.alpha <= 0.0 {
            return None;
        }
        if look.slide != 0.0 {
            // (a slide moves across the layer's place, clipped to it: its rectangle, else where its input is — the
            // whole picture for one filling it — not where its letterboxed frame is)
            let place = placement.clip.unwrap_or_else(|| {
                let input = self.settings.placement(input, t_us, input_size, input_size, out);
                let (l, t, r, b) = input.transform.bounds(input_size.0, input_size.1);
                Rect::new(l, t, r, b)
            });
            placement.transform =
                placement.transform.then(Affine::translate(look.slide * (place.right - place.left), 0.0));
            placement.clip = Some(place);
        }
        Some(Layer {
            frame,
            effects: item.effects.clone(),
            look: item.effects.look(self.look_hdr),
            placement,
            black: look.black,
        })
    }

    fn picture<'p>(&'p self, layers: &'p [Layer], t_us: i64) -> Picture<'p> {
        Picture { size: self.size, layers, effects: &self.effects, look: self.look.as_ref(), t_us, scale: self.scale }
    }

    fn render(
        &self,
        renderer: &mut dyn FrameRenderer,
        layers: &[Layer],
        t_us: i64,
        layout: &YuvLayout,
    ) -> Result<Vec<u8>, ExportException> {
        renderer
            .render(&self.picture(layers, t_us), layout)
            .map_err(|e| ExportException::new(ExportException::ERROR_CODE_VIDEO_FRAME_PROCESSING_FAILED, e))
    }

    /// (stage 20) `layers` at `t_us` drawn as straight RGBA (a preview's frame).
    pub(crate) fn render_rgba(
        &self,
        renderer: &mut dyn FrameRenderer,
        layers: &[Layer],
        t_us: i64,
    ) -> Result<Vec<u8>, ExportException> {
        renderer
            .render_rgba(&self.picture(layers, t_us))
            .map_err(|e| ExportException::new(ExportException::ERROR_CODE_VIDEO_FRAME_PROCESSING_FAILED, e))
    }

    /// A decoded frame as drawn (HDR taken as SDR where the mode says so).
    pub(crate) fn frame(&self, mut frame: GpuVideoFrame) -> Arc<GpuVideoFrame> {
        if self.force_sdr {
            frame.color.transfer = ColorTransfer::Sdr;
        }
        Arc::new(frame)
    }
}

/// (stage 20) An item's video being decoded: its decoder, the frame shown and the next one (their media times).
pub(crate) struct Decoding {
    pub(crate) key: ItemKey,
    pub(crate) decoder: Box<dyn VideoDecoder>,
    pub(crate) done: bool,
    pub(crate) current: Option<(i64, Arc<GpuVideoFrame>)>,
    pub(crate) next: Option<(i64, Arc<GpuVideoFrame>)>,
    /// Shows the first frame after its seek, whatever time is asked (a preview's scrubbing: the key frame at or
    /// before the time, nothing decoded past it).
    pub(crate) key_frame: bool,
    /// Where it was last sought (µs of the media).
    pub(crate) sought_us: Option<i64>,
}

impl Decoding {
    /// A decoder of `item`'s, just opened or sought.
    pub(crate) fn new(item: &Item, decoder: Box<dyn VideoDecoder>) -> Decoding {
        Decoding { key: item.key(), decoder, done: false, current: None, next: None, key_frame: false, sought_us: None }
    }

    /// Sought to `source_us` (µs of the media): what it held forgotten.
    pub(crate) fn seek(&mut self, source_us: i64) -> Result<(), ExportException> {
        self.decoder.seek(source_us).map_err(decoding_error)?;
        self.sought_us = Some(source_us);
        self.done = false;
        self.current = None;
        self.next = None;
        Ok(())
    }

    /// The media time of the frame it shows (the next one where none yet).
    pub(crate) fn shown_us(&self) -> Option<i64> {
        self.current.as_ref().or(self.next.as_ref()).map(|(t, _)| *t)
    }

    /// The decoder's next frame of the item into `next` (none at the item's end).
    fn read(&mut self, item: &Item, drawing: &Drawing<'_>) -> Result<(), ExportException> {
        while self.next.is_none() && !self.done {
            match self.decoder.next_frame().map_err(decoding_error)? {
                None => self.done = true,
                Some((pts, _)) if pts < item.start_us => {}
                Some((pts, _)) if pts >= item.end_us => self.done = true,
                Some((pts, frame)) => self.next = Some((pts, drawing.frame(frame))),
            }
        }
        Ok(())
    }
}

/// An item of a layer on screen: its decoding, of which round and span.
pub(crate) struct OnScreen {
    round: i64,
    span: usize,
    /// The output time its span starts at.
    base_us: i64,
    pub(crate) d: Decoding,
}

impl OnScreen {
    /// The frame shown at `t_us` of the output: the last at or before it (before the item's first: its first); a
    /// key frame's decoding: the first after its seek.
    fn frame_at(
        &mut self,
        t_us: i64,
        item: &Item,
        drawing: &Drawing<'_>,
    ) -> Result<Option<Arc<GpuVideoFrame>>, ExportException> {
        let d = &mut self.d;
        if d.key_frame {
            if d.current.is_none() {
                d.read(item, drawing)?;
                d.current = d.next.take();
            }
            return Ok(d.current.as_ref().map(|(_, f)| f.clone()));
        }
        loop {
            d.read(item, drawing)?;
            match &d.next {
                Some((pts, _)) if self.base_us + item.map.output_us(pts - item.start_us) <= t_us => {
                    d.current = d.next.take()
                }
                _ => break,
            }
        }
        Ok(d.current.as_ref().or(d.next.as_ref()).map(|(_, f)| f.clone()))
    }
}

/// (stage 20) Where a layer's items' decodings come from and go back to: an export's opened as each item comes on
/// screen and closed as it goes; a preview's kept by item and sought.
pub(crate) trait VideoSource {
    /// A decoding of `item` (of input `input`) whose next frames are its media's from `source_us` on (the first at
    /// or before it); none where it shows nothing (no video, or left out).
    fn acquire(&mut self, item: &Item, input: usize, source_us: i64) -> Result<Option<Decoding>, ExportException>;
    /// `decoding` off screen.
    fn release(&mut self, decoding: Decoding) {
        drop(decoding);
    }
}

/// An export's decoders: each opened as its item comes on screen, from the item's start (the clock reaches each
/// item at its start), closed as it goes.
struct ExportVideo<'a> {
    platform: &'a dyn ExportPlatform,
    hardware: bool,
}

impl VideoSource for ExportVideo<'_> {
    fn acquire(&mut self, item: &Item, _input: usize, _source_us: i64) -> Result<Option<Decoding>, ExportException> {
        let uri = &item.edited.media_item.uri;
        let Some(decoder) = self.platform.open_video(uri, self.hardware).map_err(|e| decoder_init_error(uri, e))?
        else {
            return Ok(None);
        };
        let mut d = Decoding::new(item, decoder);
        d.seek(item.start_us)?;
        Ok(Some(d))
    }
}

/// A layer's items on screen as the clock goes.
pub(crate) struct LayerState {
    pub(crate) seq: usize,
    pub(crate) input: usize,
    pub(crate) on: Vec<OnScreen>,
}

impl LayerState {
    pub(crate) fn new(seq: usize, input: usize) -> LayerState {
        LayerState { seq, input, on: Vec::new() }
    }

    /// Every item it has on screen given back to `source`.
    pub(crate) fn release_all(&mut self, source: &mut dyn VideoSource) {
        for o in self.on.drain(..) {
            source.release(o.d);
        }
    }

    /// The layer's pictures at `t_us` of the output into `layers` (its items' decodings taken from `source` as they
    /// come on screen, sought to where they are, and given back as they go).
    pub(crate) fn layers_at(
        &mut self,
        t_us: i64,
        seq: &Sequence,
        source: &mut dyn VideoSource,
        drawing: &Drawing<'_>,
        layers: &mut Vec<Layer>,
    ) -> Result<(), ExportException> {
        let Some((round, local)) = seq.local(t_us) else {
            self.release_all(source);
            return Ok(());
        };
        let spans = &seq.placed.spans;
        let on: Vec<usize> =
            (0..spans.len()).filter(|&k| spans[k].is_on(local) && seq.items[spans[k].entry].video.is_some()).collect();
        let (kept, gone): (Vec<OnScreen>, Vec<OnScreen>) =
            std::mem::take(&mut self.on).into_iter().partition(|o| o.round == round && on.contains(&o.span));
        self.on = kept;
        for o in gone {
            source.release(o.d);
        }
        for &k in &on {
            if self.on.iter().any(|o| o.span == k) {
                continue;
            }
            let item = &seq.items[spans[k].entry];
            let source_us = item.start_us + item.map.input_us(local - spans[k].start_us);
            let Some(d) = source.acquire(item, self.input, source_us)? else { continue };
            let base_us = round * seq.duration_us() + spans[k].start_us;
            self.on.push(OnScreen { round, span: k, base_us, d });
        }
        self.on.sort_by_key(|o| o.span);
        let input_size = seq.input_size();
        for o in &mut self.on {
            let span = &spans[o.span];
            let item = &seq.items[span.entry];
            let Some(frame) = o.frame_at(t_us, item, drawing)? else { continue };
            let Some(look) = span.look_at(local, spans.get(o.span + 1)) else { continue };
            layers.extend(drawing.layer(item, self.input, input_size, frame, t_us, look));
        }
        Ok(())
    }
}

/// (stage 20) Where a sequence's items' sound decoders come from and go back to: an export's opened as each item
/// starts and closed at its end; a preview's kept by item.
pub(crate) trait AudioSource {
    /// A sound decoder of `item`'s media (to be sought), none where it has none (or it is left out).
    fn acquire(&mut self, item: &Item) -> Result<Option<Box<dyn AudioDecoder>>, ExportException>;
    /// `decoder`, of `key`'s media, no longer playing.
    fn release(&mut self, key: ItemKey, decoder: Box<dyn AudioDecoder>) {
        let _ = (key, decoder);
    }
}

/// An export's sound decoders: opened as each item starts, closed at its end.
pub(crate) struct ExportAudio<'a>(pub(crate) &'a dyn ExportPlatform);

impl AudioSource for ExportAudio<'_> {
    fn acquire(&mut self, item: &Item) -> Result<Option<Box<dyn AudioDecoder>>, ExportException> {
        let uri = &item.edited.media_item.uri;
        self.0.open_audio(uri).map_err(|e| decoder_init_error(uri, e))
    }
}

/// One item's sound being made: its decoder, what it has placed, its processing.
struct ItemSound {
    decoder: Box<dyn AudioDecoder>,
    decoder_done: bool,
    /// The decoder's frames placed so far, from the item's start (where its next samples belong).
    placed_frames: i64,
    /// Whether it has placed none yet since it was sought (its first buffer placed by its time exactly).
    fresh: bool,
    stretch: Option<TimeStretch>,
    format: PcmFormat,
    processors: Vec<Arc<Mutex<dyn AudioProcessor>>>,
    mix: Option<ChannelMixingMatrix>,
    resampler: Option<Resampler>,
}

/// An item's sound in the output: its span (of which round), its output frames, what it gave and wasn't taken.
struct SoundStream {
    key: ItemKey,
    span: usize,
    round_start_us: i64,
    start_frame: i64,
    end_frame: i64,
    /// The output's frames it gave (from `start_frame`).
    taken: i64,
    pending: Vec<f32>,
    sound: ItemSound,
}

/// A sequence's sound in the output's format, pulled as the export goes: its items where they are (silence in its
/// gaps, and for one without sound or with it removed), each exactly as long as it is in the output, faded over
/// its transitions; looping if it loops; faded out at the composition's end where it says so.
pub(crate) struct SequenceAudio {
    rate: u32,
    channels: usize,
    total_frames: i64,
    /// The next span to start: its round and index.
    next: (i64, usize),
    scheduled: bool,
    streams: Vec<SoundStream>,
    /// The output's frames given so far.
    given: i64,
    /// Its fade at the composition's end: its first frame, length (frames) and shape.
    end_fade: Option<(i64, i64, Arc<dyn FadeProvider>)>,
}

impl SequenceAudio {
    pub(crate) fn new(rate: u32, channels: usize, seq: &Sequence, total_us: i64) -> SequenceAudio {
        let frames_at = |us: i64| (us as i128 * rate as i128 / 1_000_000) as i64;
        let total_frames = frames_at(total_us);
        let end_fade = seq.end_fade.as_ref().filter(|(d, _)| *d > 0).map(|(d, shape)| {
            let len = frames_at((*d).min(total_us)).max(1);
            (total_frames - len, len, shape.clone())
        });
        SequenceAudio {
            rate,
            channels,
            total_frames,
            next: (0, 0),
            scheduled: false,
            streams: Vec::new(),
            given: 0,
            end_fade,
        }
    }

    fn frames_at(&self, us: i64) -> i64 {
        (us as i128 * self.rate as i128 / 1_000_000) as i64
    }

    /// Item `span`'s sound of round `round` started at output frame `from` (its start, or (stage 20) a preview's
    /// seek into it): its decoder taken from `source` and sought there, its processors configured and told where it
    /// is; none where it has none.
    fn start(
        &self,
        seq: &Sequence,
        span: usize,
        round: i64,
        from: i64,
        source: &mut dyn AudioSource,
    ) -> Result<Option<SoundStream>, ExportException> {
        let s = seq.placed.spans[span];
        let item = &seq.items[s.entry];
        if item.audio.is_none() {
            return Ok(None);
        }
        let Some(mut decoder) = source.acquire(item)? else {
            return Ok(None);
        };
        let round_start_us = round * seq.duration_us();
        let start_frame = self.frames_at(round_start_us + s.start_us);
        // (where in the item it starts: its output's µs, its media's)
        let into = (from - start_frame).max(0);
        let into_us = (into as i128 * 1_000_000 / self.rate as i128) as i64;
        let source_us = item.map.input_us(into_us);
        decoder.seek(item.start_us + source_us).map_err(decoding_error)?;
        let format = decoder.format();
        let stretch = (!item.map.is_identity()).then(|| TimeStretch::new(format.channels, format.sample_rate));
        let processors = item.edited.effects.audio_processors.clone();
        let mut f = AudioFormat::float(format.sample_rate as i32, format.channels as i32);
        let at = StreamMetadata { position_offset_us: into_us };
        for p in &processors {
            let mut p = p.lock().unwrap_or_else(|e| e.into_inner());
            f = p.configure(f).map_err(|e| {
                ExportException::new(ExportException::ERROR_CODE_AUDIO_PROCESSING_FAILED, e.to_string())
            })?;
            p.flush_with(&at);
        }
        let (ch, rate) = (f.channel_count.max(1) as usize, f.sample_rate.max(1) as u32);
        let mix = (ch != self.channels).then(|| ChannelMixingMatrix::create(ch, self.channels));
        let resampler = (rate != self.rate).then(|| Resampler::new(self.channels, rate, self.rate));
        Ok(Some(SoundStream {
            key: item.key(),
            span,
            round_start_us,
            start_frame,
            end_frame: self.frames_at(round_start_us + s.end_us()),
            taken: into,
            pending: Vec::new(),
            sound: ItemSound {
                decoder,
                decoder_done: false,
                placed_frames: source_us * format.sample_rate.max(1) as i64 / 1_000_000,
                fresh: true,
                stretch,
                format,
                processors,
                mix,
                resampler,
            },
        }))
    }

    /// More of the stream's sound into its `pending` (false: it has no more).
    fn decode_more(&self, stream: &mut SoundStream, item: &Item) -> Result<bool, ExportException> {
        let s = &mut stream.sound;
        if s.decoder_done {
            return Ok(false);
        }
        let channels = s.format.channels.max(1);
        let rate = s.format.sample_rate.max(1) as i64;
        let mut raw = Vec::new();
        let mut end = false;
        match s.decoder.next_samples().map_err(decoding_error)? {
            None => end = true,
            Some((t, mut samples)) => {
                // The item's first buffer placed by its time (what comes before the clip's start dropped, a seek
                // landing after it preceded by silence: the clip starts where it says); the rest one after another,
                // by their count, where a decoder's times say little (a phone's AAC decoder, its 256-frame delay
                // taken off its first buffer only, labels the rest 5.3 ms ahead of their sound); a jump of over
                // 200 ms (a stream missing a stretch) followed, as Media3's audio sink does.
                let at = item.start_us + s.placed_frames * 1_000_000 / rate;
                // (rounded: times are whole µs, a frame isn't)
                let gap = ((t - at) as f64 * rate as f64 / 1e6).round() as i64;
                let slack = if s.fresh { 0 } else { rate / 5 };
                if gap > slack {
                    let mut filled = vec![0.0; gap as usize * channels];
                    filled.append(&mut samples);
                    samples = filled;
                } else if gap < -slack {
                    samples.drain(..((-gap) as usize * channels).min(samples.len()));
                }
                let t0 = at;
                let frames_left = ((item.end_us - t0).max(0) * rate / 1_000_000) as usize;
                if samples.len() / channels >= frames_left {
                    samples.truncate(frames_left * channels);
                    end = true;
                }
                s.placed_frames += (samples.len() / channels) as i64;
                s.fresh &= samples.is_empty();
                if let Some(st) = &mut s.stretch {
                    st.set(item.map.speed_at(t0 - item.start_us), true);
                    st.process(&samples, &mut raw);
                } else {
                    raw = samples;
                }
            }
        }
        if end {
            if let Some(st) = &mut s.stretch {
                st.drain(&mut raw);
            }
            s.decoder_done = true;
        }
        // Its processors in order.
        for p in &s.processors {
            let mut p = p.lock().unwrap_or_else(|e| e.into_inner());
            if p.is_active() {
                p.queue_input(&raw);
                if end {
                    p.queue_end_of_stream();
                }
                raw = p.get_output();
            }
        }
        let mixed = match &s.mix {
            Some(m) => {
                let mut out = Vec::new();
                m.mix(&raw, &mut out);
                out
            }
            None => raw,
        };
        match &mut s.resampler {
            Some(r) => {
                r.process(&mixed, &mut stream.pending);
                if end {
                    r.drain(&mut stream.pending);
                }
            }
            None => stream.pending.extend_from_slice(&mixed),
        }
        Ok(!end)
    }

    /// The stream's next `frames` (silence past its sound's end).
    fn take(&self, stream: &mut SoundStream, item: &Item, frames: usize) -> Result<Vec<f32>, ExportException> {
        let c = self.channels;
        while stream.pending.len() < frames * c && self.decode_more(stream, item)? {}
        let have = (stream.pending.len() / c).min(frames);
        let mut out: Vec<f32> = stream.pending.drain(..have * c).collect();
        out.resize(frames * c, 0.0);
        stream.taken += frames as i64;
        Ok(out)
    }

    /// (stage 20) Its sound from `t_us` of the output on (a preview's seek): what it played given back to `source`,
    /// the items there started into them as it is pulled again.
    pub(crate) fn seek(&mut self, seq: &Sequence, t_us: i64, source: &mut dyn AudioSource) {
        self.release_all(source);
        self.given = self.frames_at(t_us.max(0)).min(self.total_frames);
        let round = match seq.looping && seq.duration_us() > 0 {
            true => t_us.max(0) / seq.duration_us(),
            false => 0,
        };
        self.next = (round, 0);
        self.scheduled = false;
    }

    /// Every stream's decoder given back to `source`.
    pub(crate) fn release_all(&mut self, source: &mut dyn AudioSource) {
        for st in self.streams.drain(..) {
            source.release(st.key, st.sound.decoder);
        }
    }

    /// The next `frames` of the sequence's sound.
    pub(crate) fn pull(
        &mut self,
        seq: &Sequence,
        frames: usize,
        source: &mut dyn AudioSource,
    ) -> Result<Vec<f32>, ExportException> {
        let c = self.channels;
        let (g0, g1) = (self.given, self.given + frames as i64);
        // The spans starting before this piece's end, started.
        let spans = &seq.placed.spans;
        while !self.scheduled {
            let (round, k) = self.next;
            if k >= spans.len() {
                if seq.looping && seq.duration_us() > 0 && !spans.is_empty() {
                    self.next = (round + 1, 0);
                    continue;
                }
                self.scheduled = true;
                break;
            }
            let start = self.frames_at(round * seq.duration_us() + spans[k].start_us);
            if start >= self.total_frames {
                self.scheduled = true;
                break;
            }
            if start >= g1 {
                break;
            }
            self.next = (round, k + 1);
            // (one over before this piece: a preview sought past it)
            if self.frames_at(round * seq.duration_us() + spans[k].end_us()) <= g0 {
                continue;
            }
            if let Some(s) = self.start(seq, k, round, g0.max(start), source)? {
                self.streams.push(s);
            }
        }
        let mut out = vec![0.0f32; frames * c];
        let mut streams = std::mem::take(&mut self.streams);
        for st in &mut streams {
            let span = spans[st.span];
            let item = &seq.items[span.entry];
            let lo = g0.max(st.start_frame);
            let hi = g1.min(st.end_frame).min(self.total_frames);
            // (what it should have given before this piece, had it started earlier: dropped)
            let behind = lo - st.start_frame - st.taken;
            if behind > 0 {
                self.take(st, item, behind as usize)?;
            }
            if hi <= lo {
                continue;
            }
            let part = self.take(st, item, (hi - lo) as usize)?;
            let next = spans.get(st.span + 1);
            let faded =
                span.transition_in.is_some() || span.transition_out.is_some() || next.is_some_and(|n| n.over_previous);
            for (j, frame) in part.chunks_exact(c).enumerate() {
                let f = lo + j as i64;
                let mut gain = 1.0;
                if faded {
                    let t = (f as i128 * 1_000_000 / self.rate as i128) as i64 - st.round_start_us;
                    gain = span.gain_at(t, next);
                }
                gain *= self.end_gain(f);
                let at = (f - g0) as usize * c;
                for (o, v) in out[at..at + c].iter_mut().zip(frame) {
                    *o += v * gain;
                }
            }
        }
        for st in streams.extract_if(.., |s| s.end_frame <= g1) {
            source.release(st.key, st.sound.decoder);
        }
        self.streams = streams;
        self.given = g1;
        Ok(out)
    }

    /// The composition's end fade's gain at output frame `f`.
    fn end_gain(&self, f: i64) -> f32 {
        match &self.end_fade {
            Some((start, len, shape)) if f >= *start => {
                shape.get_gain_factor_at((f - start).min(*len), *len).clamp(0.0, 1.0)
            }
            _ => 1.0,
        }
    }
}

/// Runs an export to its end (or its cancel, or an error).
/// The first video: the first shown layer's first item with video (what gives the frame rate and HDR).
pub(crate) fn first_video(sequences: &[Sequence]) -> Option<VideoTrackInfo> {
    sequences.iter().filter(|s| s.draws()).find_map(|s| s.items.iter().find_map(|i| i.video.clone()))
}

/// (stage 20) The probed sequences placed on the composition's clock: its frame rate (the composition's, else the
/// first video's, 60 at most) and its length — its longest sequence that doesn't loop (all of them looping: the
/// longest).
pub(crate) fn timing(composition: &Composition, sequences: &mut [Sequence]) -> Result<(f32, i64), ExportException> {
    let frame_rate = composition
        .frame_rate
        .or_else(|| first_video(sequences).and_then(|v| v.frame_rate).filter(|f| *f > 0.0))
        .unwrap_or(30.0)
        .min(60.0);
    place(sequences, (1_000_000.0 / frame_rate as f64) as i64)?;
    let total_us = sequences
        .iter()
        .filter(|s| !s.looping)
        .map(Sequence::duration_us)
        .max()
        .unwrap_or_else(|| sequences.iter().map(Sequence::duration_us).max().unwrap_or(0))
        .max(1);
    Ok((frame_rate, total_us))
}

/// (stage 20) The composited picture's size: the settings' from the inputs' sizes, made even.
pub(crate) fn composited_size(settings: &dyn VideoCompositorSettings, sequences: &[Sequence]) -> (i32, i32) {
    let inputs = sequences.iter().filter(|s| s.input.is_some()).count();
    let mut input_sizes = vec![(0, 0); inputs];
    for s in sequences.iter().filter(|s| s.draws()) {
        let (w, h) = s.input_size();
        input_sizes[s.input.unwrap()] = (w.round() as i32, h.round() as i32);
    }
    let (w, h) = settings.output_size(&input_sizes);
    (even(w as f32), even(h as f32))
}

pub fn run(job: &Job) -> Result<ExportResult, ExportException> {
    let cancelled = || job.cancel.load(Ordering::Relaxed);
    let mut sequences = probe(&job.composition, &mut ExportProbe(job.platform.as_ref()))?;
    let has_audio = sequences.iter().any(|s| s.items.iter().any(|i| i.audio.is_some()));
    let first_video = first_video(&sequences);
    if !has_audio && first_video.is_none() {
        return Err(io_error("the composition has neither video nor sound".into()));
    }
    let (frame_rate, total_us) = timing(&job.composition, &mut sequences)?;

    // The output's video: the layers composited at the settings' size, then through the composition's effects; HDR
    // kept where asked and possible.
    let settings = job.composition.video_compositor_settings.clone();
    let comp_effects = VideoEffects::new(job.composition.effects.video_effects.clone());
    let mut video_encoding = None;
    let mut look_hdr = job.composition.hdr_mode.look_hdr();
    let mut size = (0, 0);
    if let Some(info) = &first_video {
        size = composited_size(settings.as_ref(), &sequences);
        let (ow, oh) = comp_effects.plan(size.0 as f32, size.1 as f32, 0).output_size();
        let mut hdr = match (job.composition.hdr_mode, info.color.transfer) {
            (HdrMode::KeepHdr, t @ (ColorTransfer::Pq | ColorTransfer::Hlg)) => Some(t),
            _ => None,
        };
        if hdr.is_some() && !job.platform.can_encode("video/hevc", true) {
            hdr = None;
            look_hdr = LookHdr::ToneMapToSdr;
            job.fallbacks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push("this device can't encode HDR (HEVC Main 10): the video is tone mapped to SDR".to_string());
        }
        let wanted = job.video_mime.clone().unwrap_or_else(|| VIDEO_H264.into());
        let mime = if hdr.is_some() {
            VIDEO_H265.to_string()
        } else {
            choose_video_mime(job.platform.as_ref(), &wanted, &job.fallbacks)?
        };
        video_encoding = Some(VideoEncoding {
            mime,
            width: even(ow),
            height: even(oh),
            frame_rate,
            bitrate: None,
            hdr: hdr.map(|t| (t, info.color.hdr)),
        });
    }
    // The output's sound: the first sound item's rate, stereo (mono where it is mono).
    let audio_mime = match has_audio {
        true => {
            let wanted = job.audio_mime.clone().unwrap_or_else(|| AUDIO_AAC.into());
            Some(choose_audio_mime(job.platform.as_ref(), &wanted, &job.fallbacks)?)
        }
        false => None,
    };
    let audio_encoding = audio_mime.map(|mime| {
        let first = sequences.iter().flat_map(|s| &s.items).find_map(|i| i.audio).unwrap();
        AudioEncoding {
            mime,
            sample_rate: first.sample_rate.clamp(8000, 48_000),
            channels: first.channels.clamp(1, 2),
            bitrate: 128_000 * first.channels.clamp(1, 2) as i32 / 2,
        }
    });
    let mut renderer = match &video_encoding {
        Some(v) => Some(
            (job.renderer)(v.width, v.height, v.hdr.map(|h| h.0))
                .map_err(|e| ExportException::new(ExportException::ERROR_CODE_VIDEO_FRAME_PROCESSING_FAILED, e))?,
        ),
        None => None,
    };
    // (the decoders give hardware buffers where the renderer takes them, else frames in memory)
    let hardware = renderer.as_ref().is_some_and(|r| r.imports_hardware_buffers());
    // Where it goes: an MP4 file, or fragmented MP4 to the file and/or the app's stream (the file made now).
    let output = match job.fragment_duration_us {
        Some(fragment_duration_us) => {
            let stream = job.output_stream.lock().unwrap_or_else(|e| e.into_inner()).take();
            let output = FragmentOutput::create(job.path.as_deref(), stream)
                .map_err(|e| ExportException::new(ExportException::ERROR_CODE_IO_UNSPECIFIED, e))?;
            SinkOutput::FragmentedMp4 { output, fragment_duration_us }
        }
        None => SinkOutput::Mp4(job.path.clone().unwrap_or_default()),
    };
    let settings_out =
        SinkSettings { output, video: video_encoding.clone(), audio: audio_encoding.clone(), orientation_degrees: 0 };
    let mut sink = job.platform.create_sink(&settings_out).map_err(|e| {
        settings_out.output.abandon();
        ExportException::new(ExportException::ERROR_CODE_ENCODER_INIT_FAILED, e)
    })?;
    let mut writer = Writer {
        sequences: Vec::new(),
        audio: audio_encoding.clone(),
        written_frames: 0,
        processors: job.composition.effects.audio_processors.clone(),
        configured: false,
    };
    if let Some(a) = &audio_encoding {
        writer.sequences =
            sequences.iter().map(|s| SequenceAudio::new(a.sample_rate, a.channels, s, total_us)).collect();
    }
    let platform = job.platform.as_ref();
    let drawing = Drawing {
        settings: settings.as_ref(),
        size,
        look: comp_effects.look(LookHdr::KeepHdr),
        effects: comp_effects.clone(),
        look_hdr,
        force_sdr: job.composition.hdr_mode == HdrMode::ExperimentalForceInterpretHdrAsSdr,
        scale: 1.0,
    };
    let mut audio_source = ExportAudio(platform);
    let result = (|| -> Result<i64, ExportException> {
        let mut frames = 0i64;
        if let (Some(enc), Some(r)) = (&video_encoding, renderer.as_mut()) {
            let layout =
                sink.video_layout().unwrap_or_else(|| YuvLayout::packed(enc.width, enc.height, enc.hdr.is_some()));
            let shown: Vec<usize> = (0..sequences.len()).filter(|&k| sequences[k].draws()).collect();
            let mut emit = |t: i64, yuv: Vec<u8>, writer: &mut Writer| -> Result<(), ExportException> {
                sink.write_video(&yuv, t)
                    .map_err(|e| ExportException::new(ExportException::ERROR_CODE_ENCODING_FAILED, e))?;
                frames += 1;
                writer.write_until(&sequences, &mut ExportAudio(platform), sink.as_mut(), t)?;
                job.progress.store(((t * 100) / total_us).clamp(0, 99) as i32, Ordering::Relaxed);
                Ok(())
            };
            match shown.as_slice() {
                // One video sequence without gaps or transitions: its source's frames, at their times.
                [vs] if sequences[*vs].placed.is_plain() => {
                    let seq = &sequences[*vs];
                    let (input, input_size) = (seq.input.unwrap(), seq.input_size());
                    let min_gap = (1_000_000.0 / 60.0 * 0.9) as i64;
                    let mut last: Option<i64> = None;
                    let mut round_us = 0i64;
                    'rounds: loop {
                        for span in &seq.placed.spans {
                            let item = &seq.items[span.entry];
                            let offset = round_us + span.start_us;
                            if offset >= total_us {
                                break 'rounds;
                            }
                            if item.video.is_none() {
                                continue;
                            }
                            let uri = &item.edited.media_item.uri;
                            let Some(mut decoder) =
                                platform.open_video(uri, hardware).map_err(|e| decoder_init_error(uri, e))?
                            else {
                                continue;
                            };
                            decoder.seek(item.start_us).map_err(decoding_error)?;
                            loop {
                                if cancelled() {
                                    return Err(ExportException::cancelled());
                                }
                                let Some((pts, frame)) = decoder.next_frame().map_err(decoding_error)? else { break };
                                if pts < item.start_us {
                                    continue;
                                }
                                if pts >= item.end_us {
                                    break;
                                }
                                let t = offset + item.map.output_us(pts - item.start_us);
                                if t >= total_us {
                                    break 'rounds;
                                }
                                if last.is_some_and(|l| t < l + min_gap) {
                                    continue;
                                }
                                let layer = drawing.layer(
                                    item,
                                    input,
                                    input_size,
                                    drawing.frame(frame),
                                    t,
                                    timeline::SpanLook::PLAIN,
                                );
                                let yuv = drawing.render(r.as_mut(), layer.as_slice(), t, &layout)?;
                                emit(t, yuv, &mut writer)?;
                                last = Some(t);
                            }
                        }
                        if !seq.looping || seq.duration_us() <= 0 {
                            break;
                        }
                        round_us += seq.duration_us();
                    }
                }
                // Otherwise on the composition's clock: each shown layer's frame at or before each tick.
                _ => {
                    let mut states: Vec<LayerState> =
                        shown.iter().map(|&k| LayerState::new(k, sequences[k].input.unwrap())).collect();
                    let mut source = ExportVideo { platform, hardware };
                    // (bottom first: the last input under the others)
                    states.sort_by_key(|s| std::cmp::Reverse(s.input));
                    let mut layers = Vec::new();
                    for tick in 0i64.. {
                        let t = (tick as f64 * 1_000_000.0 / frame_rate as f64).round() as i64;
                        if t >= total_us {
                            break;
                        }
                        if cancelled() {
                            return Err(ExportException::cancelled());
                        }
                        layers.clear();
                        for s in &mut states {
                            s.layers_at(t, &sequences[s.seq], &mut source, &drawing, &mut layers)?;
                        }
                        let yuv = drawing.render(r.as_mut(), &layers, t, &layout)?;
                        emit(t, yuv, &mut writer)?;
                    }
                }
            }
        }
        // The rest of the sound.
        let step = 500_000;
        let mut t = writer.written_us();
        while t < total_us {
            if cancelled() {
                return Err(ExportException::cancelled());
            }
            t = (t + step).min(total_us);
            writer.write_until(&sequences, &mut audio_source, sink.as_mut(), t)?;
            job.progress.store(((t * 100) / total_us).clamp(0, 99) as i32, Ordering::Relaxed);
        }
        Ok(frames)
    })();
    let frames = match result {
        Ok(f) => f,
        Err(e) => {
            sink.abandon();
            settings_out.output.abandon();
            // (the app's stream refusing a piece: the output's failure, not the encoder's that met it)
            return Err(match &settings_out.output {
                SinkOutput::FragmentedMp4 { output, .. } if e != ExportException::cancelled() => match output.failure()
                {
                    Some(why) => ExportException::new(ExportException::ERROR_CODE_MUXING_FAILED, why),
                    None => e,
                },
                _ => e,
            });
        }
    };
    let written = sink.finish().map_err(|e| {
        settings_out.output.abandon();
        ExportException::new(ExportException::ERROR_CODE_MUXING_FAILED, e)
    })?;
    job.progress.store(100, Ordering::Relaxed);
    Ok(ExportResult {
        duration_ms: total_us / 1000,
        file_size_bytes: written.file_size,
        video_frame_count: frames,
        width: video_encoding.as_ref().map_or(0, |v| v.width),
        height: video_encoding.as_ref().map_or(0, |v| v.height),
        video_mime_type: video_encoding.as_ref().map(|v| v.mime.clone()),
        audio_mime_type: audio_encoding.as_ref().map(|a| a.mime.clone()),
        sample_rate: audio_encoding.as_ref().map_or(0, |a| a.sample_rate as i32),
        channel_count: audio_encoding.as_ref().map_or(0, |a| a.channels as i32),
        video_encoder_name: written.video_encoder_name,
        audio_encoder_name: written.audio_encoder_name,
        hdr_transfer: video_encoding.as_ref().and_then(|v| v.hdr.map(|h| h.0)),
        average_video_bitrate: None,
        average_audio_bitrate: audio_encoding.as_ref().map(|a| a.bitrate),
    })
}

/// The sound written as the pictures go: every sequence's mixed, through the composition's processors.
struct Writer {
    sequences: Vec<SequenceAudio>,
    audio: Option<AudioEncoding>,
    written_frames: i64,
    processors: Vec<Arc<Mutex<dyn AudioProcessor>>>,
    configured: bool,
}

impl Writer {
    fn written_us(&self) -> i64 {
        match &self.audio {
            Some(a) => (self.written_frames as i128 * 1_000_000 / a.sample_rate as i128) as i64,
            None => i64::MAX,
        }
    }

    /// Sound up to `t_us` of the output written (in pieces of at most 100 ms).
    fn write_until(
        &mut self,
        seqs: &[Sequence],
        source: &mut dyn AudioSource,
        sink: &mut dyn MediaSink,
        t_us: i64,
    ) -> Result<(), ExportException> {
        let Some(a) = self.audio.clone() else { return Ok(()) };
        if !self.configured {
            let mut f = AudioFormat::float(a.sample_rate as i32, a.channels as i32);
            for p in &self.processors {
                let mut p = p.lock().unwrap_or_else(|e| e.into_inner());
                f = p.configure(f).map_err(|e| {
                    ExportException::new(ExportException::ERROR_CODE_AUDIO_PROCESSING_FAILED, e.to_string())
                })?;
                p.flush_with(&StreamMetadata::DEFAULT);
            }
            self.configured = true;
        }
        let target = (t_us as i128 * a.sample_rate as i128 / 1_000_000) as i64;
        while self.written_frames < target {
            let n = ((target - self.written_frames) as usize).min(a.sample_rate as usize / 10).max(1);
            let mut mixed = vec![0.0f32; n * a.channels];
            for (s, seq) in self.sequences.iter_mut().zip(seqs.iter()) {
                let part = s.pull(seq, n, source)?;
                mix_into(&mut mixed, &part);
            }
            for p in &self.processors {
                let mut p = p.lock().unwrap_or_else(|e| e.into_inner());
                if p.is_active() {
                    p.queue_input(&mixed);
                    mixed = p.get_output();
                }
            }
            let at = self.written_us();
            sink.write_audio(&mixed, at)
                .map_err(|e| ExportException::new(ExportException::ERROR_CODE_ENCODING_FAILED, e))?;
            self.written_frames += n as i64;
        }
        Ok(())
    }
}
