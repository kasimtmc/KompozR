//! (stage 20) A composition previewed: the export's pipeline (its probes, placement, layers, transitions, drawing
//! and sound mixing) drawing pictures at any time asked instead of on the export's clock, into frames a player
//! shows instead of an encoder, and its sound into a sound device instead of a sink.
//!
//! - Decoders are kept by item — its media's URI and its clipping —, whatever else of it changes: a composition set
//!   anew whose items' effects, speed, volume, placement or transitions changed reopens no decoder (a colour slider's
//!   drag is the frames shown drawn again). A decoder off screen is kept a while for its item's return (a seek back,
//!   a scrub), and sought rather than reopened; the decoders the items were probed with are the first ones used.
//! - A seek goes on decoding forward where the time asked is a little after the frame shown, else seeks the decoder
//!   (the key frame at or before, then forward to the time); while scrubbing, the key frame alone (no decoding past
//!   it): the exact frame comes with the scrub's end.
//! - The pictures are drawn at most `max_height` high (the composited picture's layout kept, drawn smaller) and
//!   always SDR (HDR video tone mapped, as `LookHdr::ToneMapToSdr` draws it; the export keeps HDR).
//! - A media that can't be opened (or a layer's decoder that can't be) is left out — its item shows nothing and is
//!   silent — and reported; the preview goes on.

use crate::audio::{AudioProcessor, StreamMetadata, mix_into};
use crate::composition::{Composition, HdrMode};
use crate::compositor::VideoCompositorSettings;
use crate::pipeline::{
    self, AudioSource, Decoding, Drawing, FrameRenderer, Item, ItemKey, LayerState, Probe, RendererFactory, Sequence,
    SequenceAudio, VideoSource, decoder_init_error,
};
use crate::transformer::ExportException;
use kompoz_media_effect::VideoEffects;
use kompoz_media_engine::export::{AudioDecoder, ExportPlatform, PcmFormat, VideoTrackInfo};
use kompoz_video::{ColorRange, GpuVideoFrame, LookHdr, PlaneLayout, VideoColor, VideoLook, VideoPixelFormat};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// How far after the frame shown a time may be for its decoder to go on decoding to it instead of seeking (µs).
const FORWARD_US: i64 = 1_500_000;
/// The decoders kept off screen (each item's, for its return).
const IDLE_VIDEO: usize = 4;
const IDLE_AUDIO: usize = 8;

/// What a preview tells its player: a media left out, and why.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LeftOut {
    pub(crate) uri: String,
    pub(crate) message: String,
}

/// A frame drawn: its RGBA picture.
pub(crate) struct Drawn {
    pub(crate) frame: Arc<GpuVideoFrame>,
}

/// What the preview knows of a media (asked once, kept while the preview lives).
#[derive(Clone, Default)]
struct Probed {
    video: Option<Option<VideoTrackInfo>>,
    audio: Option<Option<(PcmFormat, Option<i64>)>>,
}

/// The preview's decoders and what it knows of each media.
struct Media {
    platform: Arc<dyn ExportPlatform>,
    hardware: bool,
    probed: HashMap<String, Probed>,
    failed: HashSet<String>,
    left_out: Vec<LeftOut>,
    /// Decoders opened while probing, not yet an item's.
    fresh_video: Vec<(String, Box<dyn kompoz_media_engine::export::VideoDecoder>)>,
    fresh_audio: Vec<(String, Box<dyn AudioDecoder>)>,
    /// Decodings off screen, oldest first.
    idle_video: Vec<Decoding>,
    idle_audio: Vec<(ItemKey, Box<dyn AudioDecoder>)>,
    /// Scrubbing: decodings show the key frame at or before the time asked.
    key_frames: bool,
}

impl Media {
    fn fail(&mut self, uri: &str, message: String) {
        if self.failed.insert(uri.to_string()) {
            self.left_out.push(LeftOut { uri: uri.to_string(), message });
        }
    }

    /// The items' media all known (what the composition no longer has forgotten, its decoders closed).
    fn keep_only(&mut self, uris: &HashSet<&str>) {
        self.probed.retain(|u, _| uris.contains(u.as_str()));
        self.failed.retain(|u| uris.contains(u.as_str()));
        self.fresh_video.retain(|(u, _)| uris.contains(u.as_str()));
        self.fresh_audio.retain(|(u, _)| uris.contains(u.as_str()));
        self.idle_video.retain(|d| uris.contains(d.key.uri.as_str()));
        self.idle_audio.retain(|(k, _)| uris.contains(k.uri.as_str()));
    }

    /// `d` sought to `source_us` unless it can go on to it: forward a little from the frame it shows (exactly), or
    /// that very key frame (scrubbing).
    fn retarget(&self, d: &mut Decoding, source_us: i64) -> Result<(), ExportException> {
        if self.key_frames {
            if !(d.key_frame && d.sought_us == Some(source_us) && d.current.is_some()) {
                d.seek(source_us)?;
            }
            d.key_frame = true;
            return Ok(());
        }
        d.key_frame = false;
        match d.shown_us() {
            Some(shown) if shown <= source_us && source_us - shown <= FORWARD_US => Ok(()),
            _ => d.seek(source_us),
        }
    }
}

impl Probe for Media {
    fn check(&mut self, uri: &str) -> Result<(), ExportException> {
        if let Some(path) = local_path(uri)
            && !path.is_file()
        {
            self.fail(uri, format!("{uri}: no such file"));
        }
        Ok(())
    }
    fn video(&mut self, uri: &str, shown: bool) -> Result<Option<VideoTrackInfo>, ExportException> {
        if self.failed.contains(uri) {
            return Ok(None);
        }
        if let Some(Some(v)) = self.probed.get(uri).map(|p| p.video.clone()) {
            return Ok(v);
        }
        match self.platform.open_video(uri, shown && self.hardware) {
            Ok(Some(d)) => {
                let info = d.info().clone();
                self.probed.entry(uri.to_string()).or_default().video = Some(Some(info.clone()));
                if shown {
                    self.fresh_video.push((uri.to_string(), d));
                }
                Ok(Some(info))
            }
            Ok(None) => {
                self.probed.entry(uri.to_string()).or_default().video = Some(None);
                Ok(None)
            }
            Err(e) => {
                self.fail(uri, decoder_init_error(uri, e).message);
                Ok(None)
            }
        }
    }
    fn audio(&mut self, uri: &str) -> Result<Option<(PcmFormat, Option<i64>)>, ExportException> {
        if self.failed.contains(uri) {
            return Ok(None);
        }
        if let Some(Some(a)) = self.probed.get(uri).map(|p| p.audio) {
            return Ok(a);
        }
        match self.platform.open_audio(uri) {
            Ok(Some(d)) => {
                let a = (d.format(), d.duration_us());
                self.probed.entry(uri.to_string()).or_default().audio = Some(Some(a));
                self.fresh_audio.push((uri.to_string(), d));
                Ok(Some(a))
            }
            Ok(None) => {
                self.probed.entry(uri.to_string()).or_default().audio = Some(None);
                Ok(None)
            }
            Err(e) => {
                self.fail(uri, decoder_init_error(uri, e).message);
                Ok(None)
            }
        }
    }
    fn left_out(&mut self, uri: &str) -> bool {
        self.failed.contains(uri)
    }
}

impl VideoSource for Media {
    fn acquire(&mut self, item: &Item, _input: usize, source_us: i64) -> Result<Option<Decoding>, ExportException> {
        let uri = &item.edited.media_item.uri;
        if self.failed.contains(uri) {
            return Ok(None);
        }
        let key = item.key();
        // (its own decoding, else one of its media's — another part of it —, sought)
        let kept = self
            .idle_video
            .iter()
            .rposition(|d| d.key == key)
            .or_else(|| self.idle_video.iter().rposition(|d| d.key.uri == *uri));
        if let Some(i) = kept {
            let mut d = self.idle_video.remove(i);
            if d.key != key {
                // (another part of its media: from where this one is)
                d.key = key;
                d.seek(source_us)?;
                d.key_frame = self.key_frames;
            } else {
                self.retarget(&mut d, source_us)?;
            }
            return Ok(Some(d));
        }
        let decoder = match self.fresh_video.iter().position(|(u, _)| u == uri) {
            Some(i) => self.fresh_video.remove(i).1,
            None => match self.platform.open_video(uri, self.hardware) {
                Ok(Some(d)) => d,
                Ok(None) => return Ok(None),
                Err(e) => {
                    self.fail(uri, decoder_init_error(uri, e).message);
                    return Ok(None);
                }
            },
        };
        let mut d = Decoding::new(item, decoder);
        d.seek(source_us)?;
        d.key_frame = self.key_frames;
        Ok(Some(d))
    }
    fn release(&mut self, decoding: Decoding) {
        self.idle_video.push(decoding);
        if self.idle_video.len() > IDLE_VIDEO {
            self.idle_video.remove(0);
        }
    }
}

impl AudioSource for Media {
    fn acquire(&mut self, item: &Item) -> Result<Option<Box<dyn AudioDecoder>>, ExportException> {
        let uri = &item.edited.media_item.uri;
        if self.failed.contains(uri) {
            return Ok(None);
        }
        let key = item.key();
        let kept = self
            .idle_audio
            .iter()
            .rposition(|(k, _)| *k == key)
            .or_else(|| self.idle_audio.iter().rposition(|(k, _)| k.uri == *uri));
        if let Some(i) = kept {
            return Ok(Some(self.idle_audio.remove(i).1));
        }
        if let Some(i) = self.fresh_audio.iter().position(|(u, _)| u == uri) {
            return Ok(Some(self.fresh_audio.remove(i).1));
        }
        match self.platform.open_audio(uri) {
            Ok(d) => Ok(d),
            Err(e) => {
                self.fail(uri, decoder_init_error(uri, e).message);
                Ok(None)
            }
        }
    }
    fn release(&mut self, key: ItemKey, decoder: Box<dyn AudioDecoder>) {
        self.idle_audio.push((key, decoder));
        if self.idle_audio.len() > IDLE_AUDIO {
            self.idle_audio.remove(0);
        }
    }
}

/// The file a URI names on this device, if it names one.
fn local_path(uri: &str) -> Option<&std::path::Path> {
    let path = if uri.starts_with('/') { uri } else { uri.strip_prefix("file://").filter(|p| !p.contains('%'))? };
    Some(std::path::Path::new(path))
}

/// The sound of every sequence mixed, from a position on, through the composition's processors.
struct Mixer {
    rate: u32,
    channels: usize,
    sequences: Vec<SequenceAudio>,
    processors: Vec<Arc<Mutex<dyn AudioProcessor>>>,
}

impl Mixer {
    fn new(rate: u32, channels: usize, sequences: &[Sequence], total_us: i64, composition: &Composition) -> Mixer {
        Mixer {
            rate,
            channels,
            sequences: sequences.iter().map(|s| SequenceAudio::new(rate, channels, s, total_us)).collect(),
            processors: composition.effects.audio_processors.clone(),
        }
    }

    /// From `t_us` on: each sequence's items started there as it is pulled, the composition's processors told so.
    fn seek(&mut self, sequences: &[Sequence], t_us: i64, media: &mut Media) -> Result<(), ExportException> {
        for (s, seq) in self.sequences.iter_mut().zip(sequences) {
            s.seek(seq, t_us, media);
        }
        let mut f = crate::audio::AudioFormat::float(self.rate as i32, self.channels as i32);
        let at = StreamMetadata { position_offset_us: t_us.max(0) };
        for p in &self.processors {
            let mut p = p.lock().unwrap_or_else(|e| e.into_inner());
            f = p.configure(f).map_err(|e| {
                ExportException::new(ExportException::ERROR_CODE_AUDIO_PROCESSING_FAILED, e.to_string())
            })?;
            p.flush_with(&at);
        }
        Ok(())
    }

    /// The next `frames` of the mixed sound.
    fn pull(&mut self, sequences: &[Sequence], frames: usize, media: &mut Media) -> Result<Vec<f32>, ExportException> {
        let mut mixed = vec![0.0f32; frames * self.channels];
        for (s, seq) in self.sequences.iter_mut().zip(sequences) {
            let part = s.pull(seq, frames, media)?;
            mix_into(&mut mixed, &part);
        }
        for p in &self.processors {
            let mut p = p.lock().unwrap_or_else(|e| e.into_inner());
            if p.is_active() {
                p.queue_input(&mixed);
                mixed = p.get_output();
            }
        }
        mixed.resize(frames * self.channels, 0.0);
        Ok(mixed)
    }

    fn release_all(&mut self, media: &mut Media) {
        for s in &mut self.sequences {
            s.release_all(media);
        }
    }
}

/// A composition as the preview holds it: probed, placed, its layers and its sound.
struct Built {
    composition: Composition,
    sequences: Vec<Sequence>,
    total_us: i64,
    /// The composited picture's size (the export's layout), and the drawn picture's: at most `max_height` high.
    size: (i32, i32),
    out: (i32, i32),
    /// The export's output size (after the composition's effects): what the player says the video's size is.
    full: (i32, i32),
    scale: f32,
    settings: Arc<dyn VideoCompositorSettings>,
    effects: VideoEffects,
    look: Option<VideoLook>,
    force_sdr: bool,
    states: Vec<LayerState>,
    mixer: Option<Mixer>,
    has_video: bool,
}

/// What a composition set anew changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Change {
    /// Its length or its picture's size.
    pub(crate) info: bool,
    /// Its sound (mixed again from the position).
    pub(crate) sound: bool,
}

/// A composition previewed (on its player's thread).
pub(crate) struct Preview {
    media: Media,
    renderer_factory: RendererFactory,
    renderer: Option<(Box<dyn FrameRenderer>, (i32, i32))>,
    max_height: i32,
    built: Option<Built>,
    layers: Vec<pipeline::Layer>,
}

impl Preview {
    pub(crate) fn new(platform: Arc<dyn ExportPlatform>, renderer: RendererFactory, max_height: i32) -> Preview {
        Preview {
            media: Media {
                platform,
                hardware: false,
                probed: HashMap::new(),
                failed: HashSet::new(),
                left_out: Vec::new(),
                fresh_video: Vec::new(),
                fresh_audio: Vec::new(),
                idle_video: Vec::new(),
                idle_audio: Vec::new(),
                key_frames: false,
            },
            renderer_factory: renderer,
            renderer: None,
            max_height: max_height.max(16),
            built: None,
            layers: Vec::new(),
        }
    }

    /// The media left out since this was last asked.
    pub(crate) fn take_left_out(&mut self) -> Vec<LeftOut> {
        std::mem::take(&mut self.media.left_out)
    }

    /// The composition's length (µs; 0 before one is set).
    pub(crate) fn duration_us(&self) -> i64 {
        self.built.as_ref().map_or(0, |b| b.total_us)
    }

    /// The export's output size (0 × 0 without video).
    pub(crate) fn video_size(&self) -> (i32, i32) {
        self.built.as_ref().filter(|b| b.has_video).map_or((0, 0), |b| b.full)
    }

    pub(crate) fn has_audio(&self) -> bool {
        self.built.as_ref().is_some_and(|b| b.mixer.is_some())
    }

    /// The sound's rate and channels (none: no sound).
    pub(crate) fn sound_format(&self) -> Option<(u32, usize)> {
        self.built.as_ref().and_then(|b| b.mixer.as_ref()).map(|m| (m.rate, m.channels))
    }

    /// Scrubbing (each picture the key frame at or before its time) or not (exact frames).
    pub(crate) fn set_key_frames(&mut self, key_frames: bool) {
        self.media.key_frames = key_frames;
    }

    /// `composition` previewed from now on, at `t_us`: its items' decoders kept where the items are the same media
    /// and clipping, its sound kept going where nothing of it changed. An error where it can't be previewed at all
    /// (its timeline wrong, nothing in it): the one before it is kept then.
    pub(crate) fn set_composition(&mut self, composition: Composition, t_us: i64) -> Result<Change, ExportException> {
        if self.renderer.is_none() {
            // (the renderer first: whether the decoders opened while probing give it hardware buffers)
            self.renderer_for((16, 16))?;
        }
        let mut sequences = pipeline::probe(&composition, &mut self.media)?;
        let has_audio = sequences.iter().any(|s| s.items.iter().any(|i| i.audio.is_some()));
        let first_video = pipeline::first_video(&sequences);
        if !has_audio && first_video.is_none() && self.media.failed.is_empty() {
            return Err(ExportException::new(
                ExportException::ERROR_CODE_IO_UNSPECIFIED,
                "the composition has neither video nor sound",
            ));
        }
        let (_frame_rate, total_us) = pipeline::timing(&composition, &mut sequences)?;
        let settings = composition.video_compositor_settings.clone();
        let effects = VideoEffects::new(composition.effects.video_effects.clone());
        let (size, full, scale, out) = match &first_video {
            Some(_) => {
                let size = pipeline::composited_size(settings.as_ref(), &sequences);
                let (fw, fh) = effects.plan(size.0 as f32, size.1 as f32, 0).output_size();
                let scale = (self.max_height as f32 / fh.max(1.0)).min(1.0);
                let drawn = (((size.0 as f32 * scale).round()).max(1.0), ((size.1 as f32 * scale).round()).max(1.0));
                let (ow, oh) = effects.plan(drawn.0, drawn.1, 0).output_size();
                let out = ((ow.round() as i32).max(1), (oh.round() as i32).max(1));
                (size, (fw.round() as i32, fh.round() as i32), scale, out)
            }
            None => ((0, 0), (0, 0), 1.0, (0, 0)),
        };
        let mixer_format = sequences
            .iter()
            .flat_map(|s| &s.items)
            .find_map(|i| i.audio)
            .map(|a| (a.sample_rate.clamp(8000, 48_000), 2usize));
        // The decodings on screen back to the pool (taken again, by item, as the picture is drawn: the same frames
        // where nothing of them changed).
        let old = self.built.take();
        let mut kept_mixer = None;
        let mut change = Change { info: true, sound: true };
        if let Some(mut old) = old {
            for s in &mut old.states {
                s.release_all(&mut self.media);
            }
            change.info = (old.total_us, old.full, old.has_video) != (total_us, full, first_video.is_some());
            let same_sound = old.total_us == total_us
                && old.mixer.as_ref().map(|m| (m.rate, m.channels)) == mixer_format
                && same_sound(&old.composition, &old.sequences, &composition, &sequences);
            match old.mixer {
                Some(m) if same_sound => {
                    kept_mixer = Some(m);
                    change.sound = false;
                }
                Some(mut m) => m.release_all(&mut self.media),
                None => change.sound = mixer_format.is_some(),
            }
        }
        let uris: HashSet<&str> = composition
            .sequences
            .iter()
            .flat_map(|s| &s.edited_media_items)
            .map(|i| i.media_item.uri.as_str())
            .collect();
        self.media.keep_only(&uris);
        let mut states: Vec<LayerState> = (0..sequences.len())
            .filter(|&k| sequences[k].draws())
            .map(|k| LayerState::new(k, sequences[k].input.unwrap()))
            .collect();
        // (bottom first: the last input under the others)
        states.sort_by_key(|s| std::cmp::Reverse(s.input));
        let mixer = match kept_mixer {
            Some(m) => Some(m),
            None => match mixer_format {
                Some((rate, channels)) => {
                    let mut m = Mixer::new(rate, channels, &sequences, total_us, &composition);
                    m.seek(&sequences, t_us.clamp(0, total_us), &mut self.media)?;
                    Some(m)
                }
                None => None,
            },
        };
        let force_sdr = composition.hdr_mode == HdrMode::ExperimentalForceInterpretHdrAsSdr;
        self.built = Some(Built {
            look: effects.look(LookHdr::KeepHdr),
            effects,
            settings,
            composition,
            sequences,
            total_us,
            size,
            out,
            full,
            scale,
            force_sdr,
            states,
            mixer,
            has_video: first_video.is_some(),
        });
        Ok(change)
    }

    /// The picture at `t_us` of the composition (clamped to it), drawn; none without video.
    pub(crate) fn draw(&mut self, t_us: i64) -> Result<Option<Drawn>, ExportException> {
        let Some(built) = self.built.as_mut() else { return Ok(None) };
        if !built.has_video {
            return Ok(None);
        }
        let t = t_us.clamp(0, (built.total_us - 1).max(0));
        let out = built.out;
        if self.renderer.as_ref().is_none_or(|(_, s)| *s != out) {
            self.renderer_for(out)?;
        }
        let built = self.built.as_mut().unwrap();
        self.layers.clear();
        let drawing = Drawing {
            settings: built.settings.as_ref(),
            size: built.size,
            effects: built.effects.clone(),
            look: built.look.clone(),
            // (always SDR: HDR video tone mapped, as a screen shows the preview; the export keeps HDR)
            look_hdr: LookHdr::ToneMapToSdr,
            force_sdr: built.force_sdr,
            scale: built.scale,
        };
        for s in &mut built.states {
            s.layers_at(t, &built.sequences[s.seq], &mut self.media, &drawing, &mut self.layers)?;
        }
        let (renderer, _) = self.renderer.as_mut().unwrap();
        let rgba = drawing.render_rgba(renderer.as_mut(), &self.layers, t)?;
        // (the frames go back to their decoders: the picture holds none)
        self.layers.clear();
        let need = (out.0 * out.1 * 4) as usize;
        if rgba.len() < need {
            return Err(ExportException::new(
                ExportException::ERROR_CODE_VIDEO_FRAME_PROCESSING_FAILED,
                "the preview's picture came out of another size",
            ));
        }
        let color = VideoColor { range: ColorRange::Full, ..VideoColor::BT709 };
        let planes = vec![PlaneLayout { offset: 0, stride: out.0 as usize * 4 }];
        let frame = GpuVideoFrame::from_planes(out.0, out.1, VideoPixelFormat::Rgba8, color, rgba, planes);
        Ok(Some(Drawn { frame: Arc::new(frame) }))
    }

    /// A renderer drawing `size` pictures (SDR).
    fn renderer_for(&mut self, size: (i32, i32)) -> Result<(), ExportException> {
        self.renderer = None;
        let r = (self.renderer_factory)(size.0, size.1, None)
            .map_err(|e| ExportException::new(ExportException::ERROR_CODE_VIDEO_FRAME_PROCESSING_FAILED, e))?;
        self.media.hardware = r.imports_hardware_buffers();
        self.renderer = Some((r, size));
        Ok(())
    }

    /// Every decoding on screen given back (a seek: taken again where the picture is drawn next).
    pub(crate) fn release_layers(&mut self) {
        if let Some(b) = self.built.as_mut() {
            for s in &mut b.states {
                s.release_all(&mut self.media);
            }
        }
    }

    /// The sound from `t_us` on (a seek).
    pub(crate) fn seek_sound(&mut self, t_us: i64) -> Result<(), ExportException> {
        let Some(b) = self.built.as_mut() else { return Ok(()) };
        let t = t_us.clamp(0, b.total_us);
        if let Some(m) = b.mixer.as_mut() {
            m.seek(&b.sequences, t, &mut self.media)?;
        }
        Ok(())
    }

    /// The next `frames` of the sound (none: no sound).
    pub(crate) fn pull_sound(&mut self, frames: usize) -> Result<Option<Vec<f32>>, ExportException> {
        let Some(b) = self.built.as_mut() else { return Ok(None) };
        match b.mixer.as_mut() {
            Some(m) => Ok(Some(m.pull(&b.sequences, frames, &mut self.media)?)),
            None => Ok(None),
        }
    }

    #[cfg(test)]
    pub(crate) fn idle_decoders(&self) -> usize {
        self.media.idle_video.len()
    }
}

/// Whether two compositions sound the same: each sequence's items the same media, clipping, speed, processors and
/// place, the same loops and fades, the composition's processors the same.
fn same_sound(a: &Composition, sa: &[Sequence], b: &Composition, sb: &[Sequence]) -> bool {
    let same_processors = |x: &[Arc<Mutex<dyn AudioProcessor>>], y: &[Arc<Mutex<dyn AudioProcessor>>]| {
        x.len() == y.len() && x.iter().zip(y).all(|(p, q)| Arc::ptr_eq(p, q))
    };
    if !same_processors(&a.effects.audio_processors, &b.effects.audio_processors) || sa.len() != sb.len() {
        return false;
    }
    sa.iter().zip(sb).all(|(x, y)| {
        x.looping == y.looping
            && x.placed == y.placed
            && match (&x.end_fade, &y.end_fade) {
                (None, None) => true,
                (Some((d, f)), Some((e, g))) => d == e && Arc::ptr_eq(f, g),
                _ => false,
            }
            && x.items.len() == y.items.len()
            && x.items.iter().zip(&y.items).all(|(i, j)| {
                i.key() == j.key()
                    && i.audio == j.audio
                    && i.map == j.map
                    && (i.start_us, i.end_us) == (j.start_us, j.end_us)
                    && same_processors(&i.edited.effects.audio_processors, &j.edited.effects.audio_processors)
            })
    })
}
