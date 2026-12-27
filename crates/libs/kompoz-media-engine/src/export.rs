//! (stage 18) What the media transformer (kompoz-media-transformer, Media3's Transformer) asks of the platform: a
//! media's video decoded into V7's frames ([`GpuVideoFrame`]: the decoder's hardware buffers where the transformer's
//! renderer imports them, else planes in memory), its sound decoded into samples, and a sink that encodes pictures
//! (YCbCr 4:2:0 in the encoder's own layout) and sound and writes them into an MP4 file, or (stage 20) fragmented MP4
//! piece by piece into a [`FragmentOutput`] (a file and/or a stream of the app's). Everything else — the
//! composition's timeline, speed, effects drawn on the GPU, sound mixed and stretched — is the transformer's, the
//! same on every platform.
//!
//! kompoz-media sets it as the platform starts where the platform has one ([`set_export_platform`]: Android's
//! MediaCodec and MediaMuxer, Linux's GStreamer, Windows' Media Foundation, macOS' AVFoundation); elsewhere the
//! transformer fails with an error saying the platform can't export.

pub use crate::fragmented_mp4::FragmentOutput;
use crate::mp4::{Codec, Nclx, TrackConfig};
use kompoz_video::{ColorTransfer, GpuVideoFrame, HdrMetadata, VideoColor};
use std::sync::{Arc, RwLock};

/// A media's video track, as its decoder says.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoTrackInfo {
    /// Its size as shown (turned and its pixels' shape applied).
    pub display_size: (i32, i32),
    /// None: not known.
    pub duration_us: Option<i64>,
    pub frame_rate: Option<f32>,
    pub color: VideoColor,
    pub mime: String,
}

/// A media's sound track, as its decoder gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PcmFormat {
    pub sample_rate: u32,
    pub channels: usize,
}

/// Decodes a media's video track, picture by picture in presentation order.
pub trait VideoDecoder: Send {
    fn info(&self) -> &VideoTrackInfo;
    /// Starts from the key frame at or before `time_us` (the pictures before `time_us` given too: the caller drops
    /// them).
    fn seek(&mut self, time_us: i64) -> Result<(), String>;
    /// The next picture and its presentation time (µs of the media); none at the end.
    fn next_frame(&mut self) -> Result<Option<(i64, GpuVideoFrame)>, String>;
}

/// Decodes a media's sound track.
pub trait AudioDecoder: Send {
    fn format(&self) -> PcmFormat;
    fn duration_us(&self) -> Option<i64>;
    /// Starts at the frame at or before `time_us` (the samples before it given too: the caller drops them).
    fn seek(&mut self, time_us: i64) -> Result<(), String>;
    /// The next samples (interleaved, −1..1) and the time of the first (µs of the media); none at the end.
    fn next_samples(&mut self) -> Result<Option<(i64, Vec<f32>)>, String>;
}

/// How an encoder takes pictures: NV12 (8 bits), P010 (10 bits in 16, high bits), each plane's rows `stride` bytes
/// apart, the chroma plane `slice_height` luma rows after the luma's start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YuvLayout {
    pub ten_bit: bool,
    pub width: i32,
    pub height: i32,
    pub stride: usize,
    pub slice_height: usize,
}

impl YuvLayout {
    /// A tightly packed one.
    pub fn packed(width: i32, height: i32, ten_bit: bool) -> YuvLayout {
        let bytes = if ten_bit { 2 } else { 1 };
        YuvLayout { ten_bit, width, height, stride: width as usize * bytes, slice_height: height as usize }
    }

    /// The bytes a picture takes.
    pub fn len(&self) -> usize {
        self.stride * self.slice_height + self.stride * (self.height as usize).div_ceil(2)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// What the output's video is encoded as.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoEncoding {
    /// `video/avc` or `video/hevc`.
    pub mime: String,
    pub width: i32,
    pub height: i32,
    pub frame_rate: f32,
    /// Bits a second (none: the encoder's choice for the size and rate).
    pub bitrate: Option<i32>,
    /// HDR: PQ or HLG, BT.2020, 10 bits (HEVC Main 10), its static metadata if known. None: SDR BT.709, 8 bits.
    pub hdr: Option<(ColorTransfer, Option<HdrMetadata>)>,
}

impl VideoEncoding {
    /// (stage 20) Its colours as an MP4 track says them (`colr` nclx): BT.709, or BT.2020 in PQ or HLG.
    pub fn nclx(&self) -> Nclx {
        match self.hdr {
            None => Nclx { primaries: 1, transfer: 1, matrix: 1, full_range: false },
            Some((transfer, _)) => Nclx {
                primaries: 9,
                transfer: if transfer == ColorTransfer::Hlg { 18 } else { 16 },
                matrix: 9,
                full_range: false,
            },
        }
    }

    /// (stage 20) Its track in a fragmented MP4 output (KompozR's muxer): `codec`'s configuration, its size and
    /// colours, turned `orientation_degrees` clockwise.
    pub fn track(&self, codec: Codec, orientation_degrees: i32) -> TrackConfig {
        let size = |n: i32| n.clamp(0, i32::from(u16::MAX)) as u16;
        TrackConfig {
            rotation_degrees: orientation_degrees,
            colour: Some(self.nclx()),
            ..TrackConfig::video(0, codec, size(self.width), size(self.height))
        }
    }
}

/// What the output's sound is encoded as (AAC LC, `audio/mp4a-latm`; or Opus, `audio/opus`).
#[derive(Clone, Debug, PartialEq)]
pub struct AudioEncoding {
    pub mime: String,
    pub sample_rate: u32,
    pub channels: usize,
    pub bitrate: i32,
}

impl AudioEncoding {
    /// (stage 20) Its track in a fragmented MP4 output (KompozR's muxer): `codec`'s configuration (Opus' times in
    /// 48 kHz, as Opus always is), `priming_frames` of the encoder's delay left unplayed by its edit list.
    pub fn track(&self, codec: Codec, priming_frames: u64) -> TrackConfig {
        let rate = if matches!(codec, Codec::Opus { .. }) { 48_000 } else { self.sample_rate };
        TrackConfig {
            edit_media_time: (priming_frames > 0).then_some(priming_frames),
            ..TrackConfig::audio(0, codec, rate, self.channels.clamp(1, 8) as u16)
        }
    }
}

/// (stage 20) What an export is written as, and where.
#[derive(Clone, Debug, PartialEq)]
pub enum SinkOutput {
    /// An MP4 file at the path, as the platform's muxer writes it (its index where the muxer puts it: usable once
    /// it is finished).
    Mp4(String),
    /// Fragmented MP4 (Media3's `InAppFragmentedMp4Muxer`), written into `output` piece by piece as it is made:
    /// the initialization segment, then fragments of at least `fragment_duration_us`, each starting at a key frame
    /// (the video encoded with a key frame every `fragment_duration_us`: a fragment a key frame's interval long).
    FragmentedMp4 { output: FragmentOutput, fragment_duration_us: i64 },
}

impl SinkOutput {
    /// The file written, if any.
    pub fn path(&self) -> Option<String> {
        match self {
            SinkOutput::Mp4(path) => Some(path.clone()),
            SinkOutput::FragmentedMp4 { output, .. } => output.path(),
        }
    }

    /// What it is, for a log or an error ("out.mp4", "fragmented MP4 to out.mp4 and a stream").
    pub fn describe(&self) -> String {
        match self {
            SinkOutput::Mp4(path) => path.clone(),
            SinkOutput::FragmentedMp4 { output, .. } => match output.path() {
                Some(p) => format!("fragmented MP4 to {p}"),
                None => "fragmented MP4 to a stream".into(),
            },
        }
    }

    /// The interval of the video's key frames a fragmented output asks for (its fragments' duration, at least
    /// 100 ms), none for a plain file (the platform's own choice).
    pub fn key_frame_interval_us(&self) -> Option<i64> {
        match self {
            SinkOutput::Mp4(_) => None,
            SinkOutput::FragmentedMp4 { fragment_duration_us, .. } => Some((*fragment_duration_us).max(100_000)),
        }
    }

    /// Given up: what was written deleted.
    pub fn abandon(&self) {
        match self {
            SinkOutput::Mp4(path) => {
                let _ = std::fs::remove_file(path);
            }
            SinkOutput::FragmentedMp4 { output, .. } => output.abandon(),
        }
    }
}

/// Where an export goes (an MP4 file, or fragmented MP4 to a file and/or a stream), with these tracks.
#[derive(Clone, Debug, PartialEq)]
pub struct SinkSettings {
    /// (stage 20: was `path`, an MP4 file's)
    pub output: SinkOutput,
    pub video: Option<VideoEncoding>,
    pub audio: Option<AudioEncoding>,
    /// The turn a player shows the video at (degrees clockwise: 0, 90, 180, 270), written in the file.
    pub orientation_degrees: i32,
}

/// What a sink wrote.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SinkResult {
    pub file_size: i64,
    pub video_encoder_name: Option<String>,
    pub audio_encoder_name: Option<String>,
    pub video_frames: i64,
    pub duration_us: i64,
}

/// Encodes pictures and sound and writes them into the file, as they come (the platform's encoders and muxer).
pub trait MediaSink: Send {
    /// How it takes pictures (asked once its video encoder started).
    fn video_layout(&self) -> Option<YuvLayout>;
    /// A picture at `time_us` of the output (in [`video_layout`](Self::video_layout)'s layout); waits while the
    /// encoder is full.
    fn write_video(&mut self, yuv: &[u8], time_us: i64) -> Result<(), String>;
    /// Sound at `time_us` of the output (interleaved, −1..1, the audio encoding's rate and channels).
    fn write_audio(&mut self, samples: &[f32], time_us: i64) -> Result<(), String>;
    /// The streams ended: the encoders drained, the file finished.
    fn finish(self: Box<Self>) -> Result<SinkResult, String>;
    /// Given up: the file deleted.
    fn abandon(self: Box<Self>);
}

/// The platform's side of exports.
pub trait ExportPlatform: Send + Sync {
    /// The video track of `uri` (`hardware_frames`: its pictures may be the decoder's hardware buffers); none if it
    /// has none.
    fn open_video(&self, uri: &str, hardware_frames: bool) -> Result<Option<Box<dyn VideoDecoder>>, String>;
    /// The sound track of `uri`; none if it has none.
    fn open_audio(&self, uri: &str) -> Result<Option<Box<dyn AudioDecoder>>, String>;
    /// Whether it encodes `mime` (`video/avc`, `video/hevc`, `audio/mp4a-latm`, `audio/opus`) into an MP4 file, at
    /// 10 bits with `hdr`.
    fn can_encode(&self, mime: &str, hdr: bool) -> bool;
    /// A sink writing `settings.output`: an MP4 file, or fragmented MP4 into its output as it is made (where a
    /// platform's muxer can't, an error saying so).
    fn create_sink(&self, settings: &SinkSettings) -> Result<Box<dyn MediaSink>, String>;
}

static PLATFORM: RwLock<Option<Arc<dyn ExportPlatform>>> = RwLock::new(None);

/// The platform's exports (kompoz-platform's, as it starts); none: exporting fails saying so.
pub fn set_export_platform(platform: Option<Arc<dyn ExportPlatform>>) {
    *PLATFORM.write().unwrap_or_else(|e| e.into_inner()) = platform;
}

/// The platform's exports, if it has any.
pub fn export_platform() -> Option<Arc<dyn ExportPlatform>> {
    PLATFORM.read().unwrap_or_else(|e| e.into_inner()).clone()
}
