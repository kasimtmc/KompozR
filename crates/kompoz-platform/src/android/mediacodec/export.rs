//! The media transformer's Android side (kompoz-media-engine's `export` contract): media decoded by MediaCodec
//! (pictures into an ImageReader — hardware buffers the renderer samples, or planes in memory — sound as PCM), the
//! output encoded by MediaCodec's encoders (H.264 or HEVC, HDR as HEVC Main 10 with its colours and metadata; AAC)
//! from buffers in memory and written by MediaMuxer.

use super::ffi::*;
use super::frames;
use super::source::Source;
use crate::android::ndk_media::{self, VideoDecoderChoice};
use kompoz_graphics::video::{ColorTransfer, GpuVideoFrame, HdrMetadata};
use kompoz_media_engine::TrackType;
use kompoz_media_engine::export::{
    AudioDecoder, AudioEncoding, ExportPlatform, MediaSink, PcmFormat, SinkResult, SinkSettings, VideoDecoder,
    VideoEncoding, VideoTrackInfo, YuvLayout,
};
use std::sync::Arc;

/// How long a codec may take to give a buffer before the export calls it stuck.
const STUCK_NS: i64 = 5_000_000_000;

/// MediaCodecInfo.CodecCapabilities' COLOR_FormatYUV420SemiPlanar (NV12) and COLOR_FormatYUVP010.
const COLOR_FORMAT_NV12: i32 = 21;
const COLOR_FORMAT_P010: i32 = 54;

/// The NDK's export side.
pub struct AndroidExport;

/// The first track of `kind` whose decoder the device has.
fn open_track(uri: &str, kind: TrackType) -> Result<Option<(Source, Extractor, usize)>, String> {
    let source = Source::open(uri, &[]).map_err(|e| format!("{e:?}"))?;
    let extractor = source.extractor().map_err(|e| format!("{e:?}"))?;
    let index = (0..extractor.track_count()).find(|&i| {
        extractor
            .track_format(i)
            .and_then(|f| f.string(c"mime"))
            .is_some_and(|m| ndk_media::track_kind(&m) == Some(kind))
    });
    Ok(index.map(|i| (source, extractor, i)))
}

struct Video {
    _source: Source,
    extractor: Extractor,
    codec: Codec,
    reader: Arc<ImageReader>,
    reader_format: i32,
    hardware: bool,
    desc: crate::android::media3::VideoDescription,
    /// What the description was made of (followed as the decoder's output format changes).
    format: crate::android::ndk_media::TrackFormat,
    forced: Option<(ColorTransfer, kompoz_media_engine::ColorPrimaries, kompoz_media_engine::YCbCrMatrix)>,
    log: Option<kompoz_graphics::video::grading::LogCurve>,
    info: VideoTrackInfo,
    input_done: bool,
    output_done: bool,
    /// The first picture, decoded as the media was opened (its format then known: HDR10's static metadata, which
    /// HEVC carries in its pictures' SEI where the container doesn't say it), given first.
    primed: Option<(i64, GpuVideoFrame)>,
}

impl VideoDecoder for Video {
    fn info(&self) -> &VideoTrackInfo {
        &self.info
    }

    fn seek(&mut self, time_us: i64) -> Result<(), String> {
        self.primed = None;
        self.extractor.seek(time_us.max(0), AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC);
        self.codec.flush();
        // (pictures the flush left in the reader)
        while self.reader.next().is_some() {}
        self.input_done = false;
        self.output_done = false;
        Ok(())
    }

    fn next_frame(&mut self) -> Result<Option<(i64, GpuVideoFrame)>, String> {
        if let Some(p) = self.primed.take() {
            return Ok(Some(p));
        }
        let start = monotonic_ns();
        while !self.output_done {
            if monotonic_ns() - start > STUCK_NS {
                return Err(format!("the video decoder ({}) gave nothing for 5 s", self.codec.name()));
            }
            if !self.input_done
                && let Some((i, buffer)) = self.codec.input(1_000)
            {
                match self.extractor.sample() {
                    Some((time, _, _)) => {
                        let n = self.extractor.read(buffer).max(0) as usize;
                        self.codec.queue(i, n, time, 0);
                        self.extractor.advance();
                    }
                    None => {
                        self.codec.queue(i, 0, 0, AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM);
                        self.input_done = true;
                    }
                }
            }
            let (i, info) = self.codec.output(5_000);
            if i == AMEDIACODEC_INFO_OUTPUT_FORMAT_CHANGED {
                // (its colours and HDR10 metadata as the decoder says them now: the pictures', and the track's)
                if let Some(f) = self.codec.output_format() {
                    self.desc = super::player::followed_description(
                        &self.format,
                        &f,
                        self.desc.high_depth,
                        self.forced,
                        self.log,
                    );
                    self.info.color = self.desc.color;
                }
                continue;
            }
            if i <= AMEDIA_ERROR_BASE {
                return Err(format!("the video decoder ({}) failed ({i})", self.codec.name()));
            }
            if i < 0 {
                continue;
            }
            self.output_done = info.flags & AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM != 0;
            let shown = info.size > 0;
            self.codec.release(i as usize, shown);
            if !shown {
                continue;
            }
            // The picture the release rendered (a moment later).
            let deadline = monotonic_ns() + 1_000_000_000;
            while monotonic_ns() < deadline {
                if let Some((image, fence)) = self.reader.next() {
                    wait_fence(fence, 1000);
                    let frame = if self.hardware {
                        frames::hardware_frame(image, self.reader.clone(), &self.desc)
                    } else {
                        frames::planes_frame(&image, self.reader_format, &self.desc)
                    };
                    let frame = frame.ok_or("a decoded picture couldn't be read")?;
                    return Ok(Some((info.presentation_time_us, frame)));
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            return Err(format!("the video decoder ({}) rendered no picture", self.codec.name()));
        }
        Ok(None)
    }
}

struct Sound {
    _source: Source,
    extractor: Extractor,
    codec: Codec,
    format: PcmFormat,
    float: bool,
    duration_us: Option<i64>,
    input_done: bool,
    output_done: bool,
    /// What the first decode (for the format) gave, given first.
    primed: Option<(i64, Vec<f32>)>,
}

impl Sound {
    /// The decoder's next buffer: its time and samples, none at its end; its format kept up to date.
    fn decode(&mut self) -> Result<Option<(i64, Vec<f32>)>, String> {
        let start = monotonic_ns();
        while !self.output_done {
            if monotonic_ns() - start > STUCK_NS {
                return Err(format!("the sound decoder ({}) gave nothing for 5 s", self.codec.name()));
            }
            if !self.input_done
                && let Some((i, buffer)) = self.codec.input(1_000)
            {
                match self.extractor.sample() {
                    Some((time, _, _)) => {
                        let n = self.extractor.read(buffer).max(0) as usize;
                        self.codec.queue(i, n, time, 0);
                        self.extractor.advance();
                    }
                    None => {
                        self.codec.queue(i, 0, 0, AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM);
                        self.input_done = true;
                    }
                }
            }
            let (i, info) = self.codec.output(5_000);
            if i == AMEDIACODEC_INFO_OUTPUT_FORMAT_CHANGED {
                if let Some(f) = self.codec.output_format() {
                    self.format.channels = f.int(c"channel-count").unwrap_or(2).clamp(1, 8) as usize;
                    self.format.sample_rate = f.int(c"sample-rate").unwrap_or(48_000).max(8000) as u32;
                    self.float = f.int(c"pcm-encoding") == Some(4);
                }
                continue;
            }
            if i <= AMEDIA_ERROR_BASE {
                return Err(format!("the sound decoder ({}) failed ({i})", self.codec.name()));
            }
            if i < 0 {
                continue;
            }
            let bytes = self.codec.output_bytes(i as usize, &info);
            let samples: Vec<f32> = if self.float {
                bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
            } else {
                bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f32 / 32768.0).collect()
            };
            self.codec.release(i as usize, false);
            self.output_done = info.flags & AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM != 0;
            if !samples.is_empty() {
                return Ok(Some((info.presentation_time_us, samples)));
            }
        }
        Ok(None)
    }
}

impl AudioDecoder for Sound {
    fn format(&self) -> PcmFormat {
        self.format
    }
    fn duration_us(&self) -> Option<i64> {
        self.duration_us
    }
    fn seek(&mut self, time_us: i64) -> Result<(), String> {
        self.primed = None;
        self.extractor.seek(time_us.max(0), AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC);
        self.codec.flush();
        self.input_done = false;
        self.output_done = false;
        Ok(())
    }
    fn next_samples(&mut self) -> Result<Option<(i64, Vec<f32>)>, String> {
        if let Some(p) = self.primed.take() {
            return Ok(Some(p));
        }
        self.decode()
    }
}

/// MediaFormat's KEY_HDR_STATIC_INFO: CTA-861.3's Static Metadata Descriptor Type 1 (as Android's ColorUtils
/// writes it: R, G, B, white in 0.00002 units, the mastering display's luminance, MaxCLL, MaxFALL).
fn hdr_static_info(m: &HdrMetadata) -> Vec<u8> {
    let c = |v: f32| ((v / 0.000_02).round().clamp(0.0, 65_535.0) as u16).to_le_bytes();
    let n = |v: f32| (v.round().clamp(0.0, 65_535.0) as u16).to_le_bytes();
    let mut out = vec![0u8];
    for (x, y) in [m.red, m.green, m.blue, m.white] {
        out.extend_from_slice(&c(x));
        out.extend_from_slice(&c(y));
    }
    out.extend_from_slice(&n(m.max_mastering_luminance));
    out.extend_from_slice(&((m.min_mastering_luminance / 0.0001).round().clamp(0.0, 65_535.0) as u16).to_le_bytes());
    out.extend_from_slice(&n(m.max_content_light_level));
    out.extend_from_slice(&n(m.max_frame_average_light_level));
    out
}

fn video_format(v: &VideoEncoding) -> Option<Format> {
    let f = Format::new()?;
    f.set_string(c"mime", &v.mime);
    f.set_int(c"width", v.width);
    f.set_int(c"height", v.height);
    f.set_float(c"frame-rate", v.frame_rate);
    f.set_int(c"i-frame-interval", 1);
    // (Media3's default: about 0.1 bits a pixel at 30 fps, more for HDR's 10 bits)
    let pixels = v.width as f32 * v.height as f32 * v.frame_rate;
    let bitrate = v.bitrate.unwrap_or((pixels * if v.hdr.is_some() { 0.14 } else { 0.1 }) as i32).max(500_000);
    f.set_int(c"bitrate", bitrate);
    f.set_int(c"bitrate-mode", 1); // VBR
    f.set_int(c"color-range", 2); // limited
    match &v.hdr {
        Some((transfer, metadata)) => {
            f.set_int(c"color-format", COLOR_FORMAT_P010);
            // HEVCProfileMain10HDR10 for PQ, HEVCProfileMain10 for HLG.
            f.set_int(c"profile", if *transfer == ColorTransfer::Pq { 0x1000 } else { 2 });
            f.set_int(c"color-standard", 6); // BT.2020
            f.set_int(c"color-transfer", if *transfer == ColorTransfer::Pq { 6 } else { 7 });
            if let Some(m) = metadata {
                f.set_buffer(c"hdr-static-info", &hdr_static_info(m));
            }
        }
        None => {
            f.set_int(c"color-format", COLOR_FORMAT_NV12);
            f.set_int(c"color-standard", 1); // BT.709
            f.set_int(c"color-transfer", 3); // SDR video
        }
    }
    Some(f)
}

fn audio_format(a: &AudioEncoding) -> Option<Format> {
    let f = Format::new()?;
    f.set_string(c"mime", &a.mime);
    f.set_int(c"sample-rate", a.sample_rate as i32);
    f.set_int(c"channel-count", a.channels as i32);
    f.set_int(c"bitrate", a.bitrate);
    f.set_int(c"aac-profile", 2); // AAC LC
    f.set_int(c"max-input-size", 64 * 1024);
    Some(f)
}

/// The frames a sound encoder (its output `format`) begins with before the sound: what it says, else AAC-LC's
/// 2048 (c2.android.aac.encoder says nothing; 2048 measured on a phone, the FDK encoder's delay). Taken off the
/// times, the first below 0: MediaMuxer then writes the edit list that leaves them unplayed, as Media3's muxers
/// do for an encoder's delay. None before Android 11, whose MediaMuxer refuses times below 0 (Media3 there
/// shifts the track back, the priming played).
fn priming(format: &Format) -> i64 {
    if crate::android::ndk::api_level() < 30 {
        return 0;
    }
    match format.int(c"encoder-delay") {
        Some(frames) => frames.max(0) as i64,
        None if format.string(c"mime").as_deref() == Some("audio/mp4a-latm") => 2048,
        None => 0,
    }
}

/// One encoder writing into the muxer.
struct Track {
    codec: Codec,
    name: String,
    /// The muxer's track, once its output format is known.
    index: Option<usize>,
    format: Option<Format>,
    done: bool,
    /// The sound encoder's priming (µs), taken off its times: the muxer writes the edit list that leaves it
    /// unplayed (the first sound otherwise 42.7 ms late at 48 kHz).
    delay_us: i64,
}

struct Sink {
    path: String,
    muxer: Muxer,
    video: Option<Track>,
    audio: Option<Track>,
    layout: Option<YuvLayout>,
    /// Samples encoded before the muxer could start (its every track's format known): (video?, bytes, info).
    pending: Vec<(bool, Vec<u8>, AMediaCodecBufferInfo)>,
    started: bool,
    video_frames: i64,
    last_us: i64,
    audio_rate: u32,
    audio_channels: usize,
}

impl Sink {
    fn track(&mut self, video: bool) -> &mut Option<Track> {
        if video { &mut self.video } else { &mut self.audio }
    }

    /// What `video`'s (else the sound's) encoder has, into the muxer; `until_end`: until its end.
    fn drain(&mut self, video: bool, until_end: bool) -> Result<(), String> {
        let start = monotonic_ns();
        let rate = self.audio_rate.max(1) as i64;
        loop {
            let Some(t) = self.track(video).as_mut() else { return Ok(()) };
            if t.done {
                return Ok(());
            }
            if until_end && monotonic_ns() - start > STUCK_NS {
                return Err(format!("the encoder ({}) didn't end", t.name));
            }
            let (i, info) = t.codec.output(if until_end { 10_000 } else { 0 });
            if i == AMEDIACODEC_INFO_OUTPUT_FORMAT_CHANGED {
                t.format = t.codec.output_format();
                if !video && let Some(f) = &t.format {
                    t.delay_us = priming(f) * 1_000_000 / rate;
                }
                self.start_muxer()?;
                continue;
            }
            if i <= AMEDIA_ERROR_BASE {
                return Err(format!("the encoder ({}) failed ({i})", t.name));
            }
            if i < 0 {
                if until_end {
                    continue;
                }
                return Ok(());
            }
            let config = info.flags & AMEDIACODEC_BUFFER_FLAG_CODEC_CONFIG != 0;
            let bytes = if config { Vec::new() } else { t.codec.output_bytes(i as usize, &info).to_vec() };
            t.codec.release(i as usize, false);
            t.done = info.flags & AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM != 0;
            let mut info = info;
            info.presentation_time_us -= t.delay_us;
            if !bytes.is_empty() {
                let index = t.index;
                match (self.started, index) {
                    (true, Some(index)) => {
                        if !self.muxer.write(index, &bytes, &info) {
                            return Err("the muxer refused a sample".into());
                        }
                    }
                    _ => self.pending.push((video, bytes, info)),
                }
            }
        }
    }

    /// The muxer started once every track's format is known (and what waited written).
    fn start_muxer(&mut self) -> Result<(), String> {
        if self.started {
            return Ok(());
        }
        let ready = [&self.video, &self.audio].iter().all(|t| t.as_ref().is_none_or(|t| t.format.is_some()));
        if !ready {
            return Ok(());
        }
        for t in [&mut self.video, &mut self.audio].into_iter().flatten() {
            let f = t.format.as_ref().ok_or("no track format")?;
            t.index = Some(self.muxer.add_track(f).ok_or("the muxer refused a track")?);
        }
        if !self.muxer.start() {
            return Err("the muxer couldn't start".into());
        }
        self.started = true;
        for (video, bytes, info) in std::mem::take(&mut self.pending) {
            let index = if video { &self.video } else { &self.audio }.as_ref().and_then(|t| t.index);
            if let Some(index) = index
                && !self.muxer.write(index, &bytes, &info)
            {
                return Err("the muxer refused a sample".into());
            }
        }
        Ok(())
    }

    /// `bytes` into `video`'s (else the sound's) encoder at `time_us`, in as many input buffers as they need (sound
    /// cut at whole frames of `frame_bytes`: a mono 16-bit frame is 2 bytes, a stereo one 4).
    fn feed(
        &mut self,
        video: bool,
        mut bytes: &[u8],
        time_us: i64,
        us_per_byte: f64,
        frame_bytes: usize,
    ) -> Result<(), String> {
        let mut at = time_us;
        let start = monotonic_ns();
        while !bytes.is_empty() {
            let taken = {
                let Some(t) = self.track(video).as_mut() else { return Ok(()) };
                match t.codec.input(2_000) {
                    Some((i, buffer)) => {
                        // (a picture whole: an encoder's input buffer always holds one)
                        let room = bytes.len().min(buffer.len());
                        let n = if video { room } else { room - room % frame_bytes.max(1) };
                        if n == 0 {
                            return Err(format!("the encoder ({})'s input buffer holds no whole frame", t.name));
                        }
                        buffer[..n].copy_from_slice(&bytes[..n]);
                        t.codec.queue(i, n, at, 0);
                        Some(n)
                    }
                    None => None,
                }
            };
            match taken {
                Some(n) => {
                    bytes = &bytes[n..];
                    at += (n as f64 * us_per_byte) as i64;
                }
                None if monotonic_ns() - start > STUCK_NS => return Err("an encoder took no input for 5 s".into()),
                None => {}
            }
            self.drain(true, false)?;
            self.drain(false, false)?;
        }
        Ok(())
    }

    fn end_of_stream(&mut self, video: bool) -> Result<(), String> {
        let start = monotonic_ns();
        loop {
            let last_us = self.last_us;
            let Some(t) = self.track(video).as_mut() else { return Ok(()) };
            if let Some((i, _)) = t.codec.input(2_000) {
                t.codec.queue(i, 0, last_us, AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM);
                return Ok(());
            }
            if monotonic_ns() - start > STUCK_NS {
                return Err("an encoder took no end for 5 s".into());
            }
            self.drain(video, false)?;
        }
    }
}

impl MediaSink for Sink {
    fn video_layout(&self) -> Option<YuvLayout> {
        self.layout
    }

    fn write_video(&mut self, yuv: &[u8], time_us: i64) -> Result<(), String> {
        self.feed(true, yuv, time_us, 0.0, 1)?;
        self.video_frames += 1;
        self.last_us = self.last_us.max(time_us);
        Ok(())
    }

    fn write_audio(&mut self, samples: &[f32], time_us: i64) -> Result<(), String> {
        let channels = self.audio_channels.max(1);
        let pcm: Vec<u8> = samples.iter().flat_map(|v| ((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
        let us_per_byte = 1_000_000.0 / (self.audio_rate.max(1) as f64 * channels as f64 * 2.0);
        self.feed(false, &pcm, time_us, us_per_byte, channels * 2)?;
        self.last_us = self.last_us.max(time_us);
        Ok(())
    }

    fn finish(mut self: Box<Self>) -> Result<SinkResult, String> {
        self.end_of_stream(true)?;
        self.end_of_stream(false)?;
        self.drain(true, true)?;
        self.drain(false, true)?;
        if !self.started {
            return Err("nothing was encoded".into());
        }
        if !self.muxer.stop() {
            return Err("the muxer couldn't write the file's end".into());
        }
        Ok(SinkResult {
            file_size: std::fs::metadata(&self.path).map_or(0, |m| m.len() as i64),
            video_encoder_name: self.video.as_ref().map(|t| t.name.clone()),
            audio_encoder_name: self.audio.as_ref().map(|t| t.name.clone()),
            video_frames: self.video_frames,
            duration_us: self.last_us,
        })
    }

    fn abandon(self: Box<Self>) {
        let path = self.path.clone();
        drop(self);
        let _ = std::fs::remove_file(path);
    }
}

impl ExportPlatform for AndroidExport {
    fn open_video(&self, uri: &str, hardware: bool) -> Result<Option<Box<dyn VideoDecoder>>, String> {
        let Some((source, extractor, index)) = open_track(uri, TrackType::VIDEO)? else { return Ok(None) };
        let track_format = extractor.track_format(index).ok_or("no track format")?;
        let format = super::player::read_format_public(&track_format);
        let (mime, forced) = match ndk_media::video_decoder(&format, super::has_decoder) {
            VideoDecoderChoice::Mime { mime, colors } => (mime, colors),
            VideoDecoderChoice::Unsupported(why) => return Err(why),
        };
        if mime != format.mime {
            track_format.set_string(c"mime", &mime);
        }
        let ten_bit = matches!(format.color_transfer, Some(6 | 7)) || forced.is_some_and(|f| f.0.is_hdr());
        let hardware = hardware
            && kompoz_graphics::video::video_imports().android_hardware_buffers
            && !kompoz_graphics::video::import_failed();
        let (reader_format, usage) = if hardware {
            (AIMAGE_FORMAT_PRIVATE, AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE)
        } else if ten_bit && super::super::ndk::api_level() >= 31 {
            (frames::AIMAGE_FORMAT_YCBCR_P010, AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN)
        } else {
            (AIMAGE_FORMAT_YUV_420_888, AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN)
        };
        let reader = ImageReader::new(format.width.max(16), format.height.max(16), reader_format, usage, 4)
            .map(Arc::new)
            .ok_or("no ImageReader for the decoder")?;
        let codec = Codec::decoder(&mime).ok_or_else(|| format!("no {mime} decoder on this device"))?;
        if !codec.start(&track_format, reader.window) {
            return Err(format!("the {mime} decoder ({}) refused the stream", codec.name()));
        }
        extractor.select(index);
        let log = source.reader().and_then(|r| {
            let len = r.len().unwrap_or(0);
            kompoz_graphics::video::container::probe(&mut kompoz_graphics::video::container::Seekable(r, len)).log
        });
        let mut desc = format.video_description(if ten_bit { 10 } else { 8 });
        super::player::apply_forced(&mut desc, forced, log);
        let info = VideoTrackInfo {
            display_size: format.display_size(),
            duration_us: format.duration_us,
            frame_rate: format.frame_rate,
            color: desc.color,
            mime,
        };
        let mut video = Video {
            _source: source,
            extractor,
            codec,
            reader,
            reader_format,
            hardware,
            desc,
            format,
            forced,
            log,
            info,
            input_done: false,
            output_done: false,
            primed: None,
        };
        video.primed = video.next_frame()?;
        Ok(Some(Box::new(video)))
    }

    fn open_audio(&self, uri: &str) -> Result<Option<Box<dyn AudioDecoder>>, String> {
        let Some((source, extractor, index)) = open_track(uri, TrackType::AUDIO)? else { return Ok(None) };
        let track_format = extractor.track_format(index).ok_or("no track format")?;
        let format = super::player::read_format_public(&track_format);
        let codec = Codec::decoder(&format.mime).ok_or_else(|| format!("no {} decoder on this device", format.mime))?;
        if !codec.start(&track_format, std::ptr::null_mut()) {
            return Err(format!("the {} decoder ({}) refused the stream", format.mime, codec.name()));
        }
        extractor.select(index);
        let mut sound = Sound {
            _source: source,
            extractor,
            codec,
            format: PcmFormat {
                sample_rate: format.sample_rate.unwrap_or(48_000).max(8000) as u32,
                channels: format.channels.unwrap_or(2).clamp(1, 8) as usize,
            },
            float: false,
            duration_us: format.duration_us,
            input_done: false,
            output_done: false,
            primed: None,
        };
        // (its first buffer decoded now: the format the decoder gives, HE-AAC's doubled rate one, is known from the
        // start)
        sound.primed = sound.decode()?;
        Ok(Some(Box::new(sound)))
    }

    fn can_encode(&self, mime: &str, hdr: bool) -> bool {
        super::has_encoder(mime, hdr)
    }

    fn create_sink(&self, settings: &SinkSettings) -> Result<Box<dyn MediaSink>, String> {
        let fd = open_write(&settings.path).ok_or_else(|| format!("{} can't be written", settings.path))?;
        let muxer = Muxer::mp4(fd).ok_or("no MediaMuxer")?;
        if settings.orientation_degrees != 0 {
            muxer.set_orientation(settings.orientation_degrees);
        }
        let start = |mime: &str, hdr: bool, format: Option<Format>| -> Result<Track, String> {
            let format = format.ok_or("no MediaFormat")?;
            let codec = Codec::encoder(mime, hdr).ok_or_else(|| format!("no {mime} encoder on this device"))?;
            let name = codec.name();
            if !codec.start_encoder(&format) {
                return Err(format!("the {mime} encoder ({name}) refused its format"));
            }
            Ok(Track { codec, name, index: None, format: None, done: false, delay_us: 0 })
        };
        let video = match &settings.video {
            Some(v) => Some(start(&v.mime, v.hdr.is_some(), video_format(v))?),
            None => None,
        };
        let layout = match (&settings.video, &video) {
            (Some(v), Some(t)) => {
                let ten_bit = v.hdr.is_some();
                let bytes = if ten_bit { 2 } else { 1 };
                let input = t.codec.input_format();
                let stride = input.as_ref().and_then(|f| f.int(c"stride")).unwrap_or(0) as usize;
                let slice = input.as_ref().and_then(|f| f.int(c"slice-height")).unwrap_or(0) as usize;
                Some(YuvLayout {
                    ten_bit,
                    width: v.width,
                    height: v.height,
                    stride: stride.max(v.width as usize * bytes),
                    slice_height: slice.max(v.height as usize),
                })
            }
            _ => None,
        };
        let audio = match &settings.audio {
            Some(a) => Some(start(&a.mime, false, audio_format(a))?),
            None => None,
        };
        Ok(Box::new(Sink {
            path: settings.path.clone(),
            muxer,
            video,
            audio,
            layout,
            pending: Vec::new(),
            started: false,
            video_frames: 0,
            last_us: 0,
            audio_rate: settings.audio.as_ref().map_or(48_000, |a| a.sample_rate),
            audio_channels: settings.audio.as_ref().map_or(2, |a| a.channels),
        }))
    }
}
