//! An export, on its own thread: the composition's items opened and timed (clipping, speed, sequences one after
//! another, looping ones repeated until the others end), the picture's sequence decoded frame by frame, drawn on
//! the GPU and encoded, every sequence's sound decoded, stretched, processed, made the output's format and mixed,
//! written alongside the pictures up to their time.

use crate::audio::{AudioFormat, AudioProcessor, ChannelMixingMatrix, Resampler, mix_into};
use crate::composition::{Composition, EditedMediaItem, HdrMode};
use crate::speed::TimeMap;
use crate::transformer::{AUDIO_AAC, AUDIO_OPUS, ExportException, ExportResult, VIDEO_H264, VIDEO_H265};
use kompoz_media_effect::{Effect, VideoEffects};
use kompoz_media_engine::export::{
    AudioDecoder, AudioEncoding, ExportPlatform, FragmentOutput, MediaSink, SinkOutput, SinkSettings, VideoDecoder,
    VideoEncoding, YuvLayout,
};
use kompoz_media_engine::time_stretch::TimeStretch;
use kompoz_video::{ColorTransfer, LookHdr, VideoLook};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

/// What draws a decoded frame into the encoder's picture (the GPU's, or a test's).
pub trait FrameRenderer {
    fn imports_hardware_buffers(&self) -> bool;
    fn render(
        &mut self,
        frame: kompoz_video::GpuVideoFrame,
        effects: &VideoEffects,
        look: Option<&VideoLook>,
        t_out_us: i64,
        layout: &YuvLayout,
    ) -> Result<Vec<u8>, String>;
}

impl FrameRenderer for crate::gpu::GpuFrames {
    fn imports_hardware_buffers(&self) -> bool {
        crate::gpu::GpuFrames::imports_hardware_buffers(self)
    }
    fn render(
        &mut self,
        frame: kompoz_video::GpuVideoFrame,
        effects: &VideoEffects,
        look: Option<&VideoLook>,
        t_out_us: i64,
        layout: &YuvLayout,
    ) -> Result<Vec<u8>, String> {
        crate::gpu::GpuFrames::render(self, frame, effects, look, t_out_us, layout)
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

/// One item as the export times it.
struct Item {
    edited: EditedMediaItem,
    video: Option<Box<dyn VideoDecoder>>,
    audio: Option<Box<dyn AudioDecoder>>,
    start_us: i64,
    end_us: i64,
    map: TimeMap,
    effects: VideoEffects,
}

impl Item {
    fn output_us(&self) -> i64 {
        self.map.output_duration_us()
    }
}

struct Sequence {
    items: Vec<Item>,
    looping: bool,
    duration_us: i64,
}

fn io_error(message: String) -> ExportException {
    ExportException::new(ExportException::ERROR_CODE_IO_UNSPECIFIED, message)
}

fn decoding_error(message: String) -> ExportException {
    ExportException::new(ExportException::ERROR_CODE_DECODING_FAILED, message)
}

/// The composition's items opened and timed.
fn open(job: &Job, hardware: bool) -> Result<Vec<Sequence>, ExportException> {
    let mut sequences = Vec::new();
    for seq in &job.composition.sequences {
        let mut items = Vec::new();
        for edited in &seq.edited_media_items {
            let uri = &edited.media_item.uri;
            if let Some(path) = local_path(uri)
                && !path.is_file()
            {
                return Err(ExportException::new(
                    ExportException::ERROR_CODE_IO_FILE_NOT_FOUND,
                    format!("{uri}: no such file"),
                ));
            }
            let video = if edited.remove_video {
                None
            } else {
                job.platform.open_video(uri, hardware).map_err(|e| {
                    ExportException::new(ExportException::ERROR_CODE_DECODER_INIT_FAILED, format!("{uri}: {e}"))
                })?
            };
            let audio = if edited.remove_audio {
                None
            } else {
                job.platform.open_audio(uri).map_err(|e| {
                    ExportException::new(ExportException::ERROR_CODE_DECODER_INIT_FAILED, format!("{uri}: {e}"))
                })?
            };
            let duration = video
                .as_ref()
                .and_then(|v| v.info().duration_us)
                .or_else(|| audio.as_ref().and_then(|a| a.duration_us()));
            let clip = edited.media_item.clipping_configuration;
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
            let chain: Vec<Effect> =
                edited.effects.video_effects.iter().chain(&job.composition.effects.video_effects).cloned().collect();
            items.push(Item {
                edited: edited.clone(),
                video,
                audio,
                start_us,
                end_us,
                map,
                effects: VideoEffects::new(chain),
            });
        }
        let duration_us = items.iter().map(Item::output_us).sum();
        sequences.push(Sequence { items, looping: seq.is_looping, duration_us });
    }
    Ok(sequences)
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

/// A sequence's sound in the output's format, pulled as the export goes: its items one after another (silence for
/// one without sound, or with it removed), each exactly as long as it is in the output; looping if it loops.
struct SequenceAudio {
    rate: u32,
    channels: usize,
    looping: bool,
    /// The item playing (index), its output's end (frames of the output from the sequence's start), what it gave
    /// and wasn't taken yet.
    index: usize,
    item_start_frames: i64,
    item_end_frames: i64,
    /// The output's frames given so far.
    given: i64,
    pending: Vec<f32>,
    stream: Option<ItemSound>,
    /// Whether an item was started.
    item_open: bool,
    /// Output µs of the items before this round (looping).
    round_start_us: i64,
    done: bool,
}

/// One item's sound being made.
struct ItemSound {
    decoder_done: bool,
    /// The decoder's frames placed so far, from the item's start (where its next samples belong).
    placed_frames: i64,
    stretch: Option<TimeStretch>,
    format: kompoz_media_engine::export::PcmFormat,
    processors: Vec<Arc<Mutex<dyn AudioProcessor>>>,
    mix: Option<ChannelMixingMatrix>,
    resampler: Option<Resampler>,
}

impl SequenceAudio {
    fn new(rate: u32, channels: usize, looping: bool) -> SequenceAudio {
        SequenceAudio {
            rate,
            channels,
            looping,
            index: 0,
            item_start_frames: 0,
            item_end_frames: 0,
            given: 0,
            pending: Vec::new(),
            stream: None,
            item_open: false,
            round_start_us: 0,
            done: false,
        }
    }

    fn frames_at(&self, us: i64) -> i64 {
        (us as i128 * self.rate as i128 / 1_000_000) as i64
    }

    /// Starts item `index` (its decoder sought to its start, its processors configured).
    fn start_item(&mut self, seq: &mut Sequence, offset_us: i64) -> Result<(), ExportException> {
        let item = &mut seq.items[self.index];
        self.item_start_frames = self.frames_at(offset_us);
        self.item_end_frames = self.frames_at(offset_us + item.output_us());
        self.pending.clear();
        self.stream = None;
        let Some(decoder) = item.audio.as_mut() else { return Ok(()) };
        decoder.seek(item.start_us).map_err(decoding_error)?;
        let format = decoder.format();
        let stretch = (!item.map.is_identity()).then(|| TimeStretch::new(format.channels, format.sample_rate));
        let processors = item.edited.effects.audio_processors.clone();
        let mut f = AudioFormat::float(format.sample_rate as i32, format.channels as i32);
        for p in &processors {
            let mut p = p.lock().unwrap_or_else(|e| e.into_inner());
            p.flush();
            f = p.configure(f).map_err(|e| {
                ExportException::new(ExportException::ERROR_CODE_AUDIO_PROCESSING_FAILED, e.to_string())
            })?;
        }
        let (ch, rate) = (f.channel_count.max(1) as usize, f.sample_rate.max(1) as u32);
        let mix = (ch != self.channels).then(|| ChannelMixingMatrix::create(ch, self.channels));
        let resampler = (rate != self.rate).then(|| Resampler::new(self.channels, rate, self.rate));
        self.stream =
            Some(ItemSound { decoder_done: false, placed_frames: 0, stretch, format, processors, mix, resampler });
        Ok(())
    }

    /// More of the item's sound into `pending` (false: it has no more).
    fn decode_more(&mut self, item: &mut Item) -> Result<bool, ExportException> {
        let (Some(s), Some(decoder)) = (self.stream.as_mut(), item.audio.as_mut()) else { return Ok(false) };
        if s.decoder_done {
            return Ok(false);
        }
        let channels = s.format.channels.max(1);
        let rate = s.format.sample_rate.max(1) as i64;
        let mut raw = Vec::new();
        let mut end = false;
        match decoder.next_samples().map_err(decoding_error)? {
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
                let slack = if s.placed_frames == 0 { 0 } else { rate / 5 };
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
                r.process(&mixed, &mut self.pending);
                if end {
                    r.drain(&mut self.pending);
                }
            }
            None => self.pending.extend_from_slice(&mixed),
        }
        Ok(!end)
    }

    /// The next `frames` of the sequence's sound.
    fn pull(&mut self, seq: &mut Sequence, frames: usize) -> Result<Vec<f32>, ExportException> {
        let c = self.channels;
        let mut out = Vec::with_capacity(frames * c);
        while out.len() < frames * c {
            if self.done || seq.items.is_empty() {
                out.resize(frames * c, 0.0);
                break;
            }
            if !self.item_open || self.given >= self.item_end_frames {
                // (the first item, or the next one)
                if self.item_open {
                    self.index += 1;
                }
                self.item_open = true;
                if self.index >= seq.items.len() {
                    if !self.looping || self.frames_at(seq.duration_us) == 0 {
                        self.done = true;
                        continue;
                    }
                    self.index = 0;
                    self.round_start_us += seq.duration_us;
                }
                let offset = self.round_start_us + seq.items[..self.index].iter().map(Item::output_us).sum::<i64>();
                self.start_item(seq, offset)?;
                continue;
            }
            let want = (frames - out.len() / c).min((self.item_end_frames - self.given) as usize);
            while self.pending.len() < want * c && self.decode_more(&mut seq.items[self.index])? {}
            let have = (self.pending.len() / c).min(want);
            out.extend(self.pending.drain(..have * c));
            // (what the item doesn't have: silence, so the next starts on time)
            let silent = if self.stream.as_ref().is_none_or(|s| s.decoder_done) { want - have } else { 0 };
            out.resize(out.len() + silent * c, 0.0);
            self.given += (have + silent) as i64;
            if self.given >= self.item_end_frames {
                self.pending.clear();
            }
        }
        Ok(out)
    }
}

/// Runs an export to its end (or its cancel, or an error).
pub fn run(job: &Job) -> Result<ExportResult, ExportException> {
    let cancelled = || job.cancel.load(Ordering::Relaxed);
    // (whether the device takes hardware buffers is known once the renderer is made: frames in memory until then
    // would be slower, so the first open asks for them where the platform can give them)
    let mut sequences = open(job, true)?;
    let has_audio = sequences.iter().any(|s| s.items.iter().any(|i| i.audio.is_some()));
    let video_seq = sequences.iter().position(|s| s.items.iter().any(|i| i.video.is_some()));
    if !has_audio && video_seq.is_none() {
        return Err(io_error("the composition has neither video nor sound".into()));
    }
    // The composition's length: its longest sequence that doesn't loop (all of them looping: the longest).
    let total_us = sequences
        .iter()
        .filter(|s| !s.looping)
        .map(|s| s.duration_us)
        .max()
        .unwrap_or_else(|| sequences.iter().map(|s| s.duration_us).max().unwrap_or(0))
        .max(1);

    // The output's video: the first video item's frame through its effects; HDR kept where asked and possible.
    let mut video_encoding = None;
    let mut look_hdr = job.composition.hdr_mode.look_hdr();
    if let Some(vs) = video_seq {
        let first = sequences[vs].items.iter().find(|i| i.video.is_some()).unwrap();
        let info = first.video.as_ref().unwrap().info().clone();
        let (dw, dh) = info.display_size;
        let (ow, oh) = first.effects.plan(dw as f32, dh as f32, 0).output_size();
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
        let frame_rate = info.frame_rate.filter(|f| *f > 0.0).unwrap_or(30.0).min(60.0);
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
        let first = sequences.iter().flat_map(|s| &s.items).find_map(|i| i.audio.as_ref()).unwrap().format();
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
    // (a device that can't take hardware buffers: the video opened again for frames in memory)
    if let (Some(r), Some(vs)) = (&renderer, video_seq)
        && !r.imports_hardware_buffers()
    {
        for item in &mut sequences[vs].items {
            if item.video.is_some() {
                item.video = job
                    .platform
                    .open_video(&item.edited.media_item.uri, false)
                    .map_err(|e| ExportException::new(ExportException::ERROR_CODE_DECODER_INIT_FAILED, e))?;
            }
        }
    }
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
    let settings = SinkSettings {
        output,
        video: video_encoding.clone(),
        audio: audio_encoding.clone(),
        orientation_degrees: 0,
    };
    let mut sink = job.platform.create_sink(&settings).map_err(|e| {
        settings.output.abandon();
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
        writer.sequences = sequences.iter().map(|s| SequenceAudio::new(a.sample_rate, a.channels, s.looping)).collect();
    }
    let result = (|| -> Result<i64, ExportException> {
        let mut frames = 0i64;
        if let (Some(vs), Some(enc), Some(r)) = (video_seq, &video_encoding, renderer.as_mut()) {
            let layout =
                sink.video_layout().unwrap_or_else(|| YuvLayout::packed(enc.width, enc.height, enc.hdr.is_some()));
            let min_gap = (1_000_000.0 / 60.0 * 0.9) as i64;
            let mut last: Option<i64> = None;
            let mut round_us = 0i64;
            let looping = sequences[vs].looping;
            'rounds: loop {
                let mut offset = round_us;
                for idx in 0..sequences[vs].items.len() {
                    let (start, end, out_len) = {
                        let it = &sequences[vs].items[idx];
                        (it.start_us, it.end_us, it.output_us())
                    };
                    if sequences[vs].items[idx].video.is_some() {
                        let look = sequences[vs].items[idx].effects.look(look_hdr);
                        let force_sdr = job.composition.hdr_mode == HdrMode::ExperimentalForceInterpretHdrAsSdr;
                        sequences[vs].items[idx].video.as_mut().unwrap().seek(start).map_err(decoding_error)?;
                        loop {
                            if cancelled() {
                                return Err(ExportException::cancelled());
                            }
                            let next = sequences[vs].items[idx]
                                .video
                                .as_mut()
                                .unwrap()
                                .next_frame()
                                .map_err(decoding_error)?;
                            let Some((pts, mut frame)) = next else { break };
                            if pts < start {
                                continue;
                            }
                            if pts >= end {
                                break;
                            }
                            let t = offset + sequences[vs].items[idx].map.output_us(pts - start);
                            if t >= total_us {
                                break 'rounds;
                            }
                            if last.is_some_and(|l| t < l + min_gap) {
                                continue;
                            }
                            if force_sdr {
                                frame.color.transfer = ColorTransfer::Sdr;
                            }
                            let effects = sequences[vs].items[idx].effects.clone();
                            let yuv = r.render(frame, &effects, look.as_ref(), t, &layout).map_err(|e| {
                                ExportException::new(ExportException::ERROR_CODE_VIDEO_FRAME_PROCESSING_FAILED, e)
                            })?;
                            sink.write_video(&yuv, t)
                                .map_err(|e| ExportException::new(ExportException::ERROR_CODE_ENCODING_FAILED, e))?;
                            frames += 1;
                            last = Some(t);
                            writer.write_until(&mut sequences, sink.as_mut(), t)?;
                            job.progress.store(((t * 100) / total_us).clamp(0, 99) as i32, Ordering::Relaxed);
                        }
                    }
                    offset += out_len;
                    if offset >= total_us {
                        break 'rounds;
                    }
                }
                if !looping || sequences[vs].duration_us <= 0 {
                    break;
                }
                round_us += sequences[vs].duration_us;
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
            writer.write_until(&mut sequences, sink.as_mut(), t)?;
            job.progress.store(((t * 100) / total_us).clamp(0, 99) as i32, Ordering::Relaxed);
        }
        Ok(frames)
    })();
    let frames = match result {
        Ok(f) => f,
        Err(e) => {
            sink.abandon();
            settings.output.abandon();
            // (the app's stream refusing a piece: the output's failure, not the encoder's that met it)
            return Err(match &settings.output {
                SinkOutput::FragmentedMp4 { output, .. } if e != ExportException::cancelled() => match output.failure() {
                    Some(why) => ExportException::new(ExportException::ERROR_CODE_MUXING_FAILED, why),
                    None => e,
                },
                _ => e,
            });
        }
    };
    let written = sink.finish().map_err(|e| {
        settings.output.abandon();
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
        seqs: &mut [Sequence],
        sink: &mut dyn MediaSink,
        t_us: i64,
    ) -> Result<(), ExportException> {
        let Some(a) = self.audio.clone() else { return Ok(()) };
        if !self.configured {
            let mut f = AudioFormat::float(a.sample_rate as i32, a.channels as i32);
            for p in &self.processors {
                let mut p = p.lock().unwrap_or_else(|e| e.into_inner());
                p.flush();
                f = p.configure(f).map_err(|e| {
                    ExportException::new(ExportException::ERROR_CODE_AUDIO_PROCESSING_FAILED, e.to_string())
                })?;
            }
            self.configured = true;
        }
        let target = (t_us as i128 * a.sample_rate as i128 / 1_000_000) as i64;
        while self.written_frames < target {
            let n = ((target - self.written_frames) as usize).min(a.sample_rate as usize / 10).max(1);
            let mut mixed = vec![0.0f32; n * a.channels];
            for (s, seq) in self.sequences.iter_mut().zip(seqs.iter_mut()) {
                let part = s.pull(seq, n)?;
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
