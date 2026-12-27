//! The media transformer's Windows side (kompoz-media-engine's `export` contract), on Media Foundation: a media's
//! pictures decoded frame by frame by a source reader of their own (`IMFSourceReader`: Windows' decoders, KompozR's
//! own registered in the process for what Windows doesn't decode) into memory — NV12, P010 for 10-bit and HDR media,
//! else the decoder's own format, else NV12 through the reader's video processor —, its sound decoded into float
//! samples; the output encoded by Windows' encoders (H.264, HEVC where the HEVC Video Extensions or a GPU's encoder
//! are installed — HDR as HEVC Main 10 from P010, its colours and light levels in the stream —, AAC) and written into
//! an MP4 file by a sink writer (`IMFSinkWriter`), which waits while an encoder is full.
//!
//! Frames come in memory whatever the transformer asks: its renderer's device on Windows imports no decoder's
//! buffers for exports (`GpuFrames::imports_hardware_buffers` is Android's alone), and a shared Direct3D 11 texture
//! would only be sampled on the decoder's own adapter.
//!
//! The encoders: what `MFTEnumEx` lists (system, Store and hardware MFTs; the sink writer may take a GPU's), asked
//! once per process ([`video_encoders`], [`audio_encoders`]). Media Foundation's AAC encoder takes 44.1 and 48 kHz
//! alone: sound at another rate is resampled to 48 kHz on its way in.
//!
//! The only `unsafe` code of the exports is here, each block saying why it holds.

#![allow(unsafe_code)]

use super::decoder::Registration;
use super::decoder_pack::DecodedFormat;
use super::player::{
    engine_url, file_stream, i8_variant, media_foundation, media_log, ratio, variant_u64, with_variant,
};
use super::sound_decoder::SoundRegistration;
use super::video_tap::{self, VideoFacts};
use ::windows::Win32::Media::MediaFoundation::*;
use ::windows::Win32::System::Com::CoTaskMemFree;
use ::windows_core::{GUID, HSTRING, Interface, PWSTR, Ref, implement};
use kompoz_media_engine::ExtensionRendererMode;
use kompoz_media_engine::export::{
    AudioDecoder, AudioEncoding, ExportPlatform, FragmentOutput, MediaSink, PcmFormat, SinkOutput, SinkResult,
    SinkSettings, VideoDecoder, VideoEncoding, VideoTrackInfo, YuvLayout,
};
use kompoz_video::{ColorTransfer, GpuVideoFrame};
use std::sync::{Mutex, OnceLock};

/// Media Foundation's side of exports, set as the platform starts.
pub struct WindowsExport;

/// One encoder `MFTEnumEx` lists: its friendly name, and whether it is a GPU's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncoderInfo {
    pub name: String,
    pub hardware: bool,
}

/// The video encoders of `mime` (`video/avc`, `video/hevc`) Windows has, `ten_bit`: those taking P010 (HDR's HEVC
/// Main 10), best first (hardware ones first, as `MFT_ENUM_FLAG_SORTANDFILTER` orders them), asked once per process.
pub fn video_encoders(mime: &str, ten_bit: bool) -> Vec<EncoderInfo> {
    static FOUND: OnceLock<[Vec<EncoderInfo>; 3]> = OnceLock::new();
    let found = FOUND.get_or_init(|| {
        if media_foundation().is_err() {
            return Default::default();
        }
        [
            enumerate(MFT_CATEGORY_VIDEO_ENCODER, MFMediaType_Video, None, MFVideoFormat_H264),
            enumerate(MFT_CATEGORY_VIDEO_ENCODER, MFMediaType_Video, None, MFVideoFormat_HEVC),
            enumerate(MFT_CATEGORY_VIDEO_ENCODER, MFMediaType_Video, Some(MFVideoFormat_P010), MFVideoFormat_HEVC),
        ]
    });
    match (mime, ten_bit) {
        ("video/avc", false) => found[0].clone(),
        ("video/hevc", false) => found[1].clone(),
        ("video/hevc", true) => found[2].clone(),
        _ => Vec::new(),
    }
}

/// The AAC encoders Windows has, asked once per process.
pub fn audio_encoders() -> Vec<EncoderInfo> {
    static FOUND: OnceLock<Vec<EncoderInfo>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            if media_foundation().is_err() {
                return Vec::new();
            }
            enumerate(MFT_CATEGORY_AUDIO_ENCODER, MFMediaType_Audio, None, MFAudioFormat_AAC)
        })
        .clone()
}

/// The MFTs of `category` turning `input` (any, where none) into `output`.
fn enumerate(category: GUID, major: GUID, input: Option<GUID>, output: GUID) -> Vec<EncoderInfo> {
    let input = input.map(|subtype| MFT_REGISTER_TYPE_INFO { guidMajorType: major, guidSubtype: subtype });
    let output = MFT_REGISTER_TYPE_INFO { guidMajorType: major, guidSubtype: output };
    let flags = MFT_ENUM_FLAG(
        MFT_ENUM_FLAG_SYNCMFT.0 | MFT_ENUM_FLAG_ASYNCMFT.0 | MFT_ENUM_FLAG_HARDWARE.0 | MFT_ENUM_FLAG_SORTANDFILTER.0,
    );
    let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    let mut out = Vec::new();
    // SAFETY: the enumeration's array (CoTaskMemAlloc'd, `count` activation objects) read, each released, the array
    // freed; each one's friendly name copied out of the string Media Foundation allocated (freed).
    unsafe {
        let input_ref = input.as_ref().map(|i| i as *const MFT_REGISTER_TYPE_INFO);
        if MFTEnumEx(category, flags, input_ref, Some(&output), &mut list, &mut count).is_err() {
            return out;
        }
        if list.is_null() {
            return out;
        }
        for i in 0..count as usize {
            let Some(activate) = std::ptr::read(list.add(i)) else { continue };
            let name = allocated_string(&activate, &MFT_FRIENDLY_NAME_Attribute).unwrap_or_else(|| "?".into());
            let hardware =
                activate.GetUINT32(&MF_TRANSFORM_FLAGS_Attribute).unwrap_or(0) & MFT_ENUM_FLAG_HARDWARE.0 as u32 != 0
                    || activate.GetStringLength(&MFT_ENUM_HARDWARE_URL_Attribute).is_ok();
            out.push(EncoderInfo { name, hardware });
        }
        CoTaskMemFree(Some(list as *const _));
    }
    out
}

/// An attribute's string, copied.
///
/// # Safety
/// `attributes` is a live attribute store.
unsafe fn allocated_string(attributes: &IMFAttributes, key: &GUID) -> Option<String> {
    let mut text = PWSTR::null();
    let mut length = 0u32;
    // SAFETY: the caller's store; the string it allocates read and freed.
    unsafe {
        attributes.GetAllocatedString(key, &mut text, &mut length).ok()?;
        let out = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as *const _));
        out.filter(|s| !s.is_empty())
    }
}

/// The Android MIME type of a Media Foundation video subtype (a FOURCC in Media Foundation's base GUID).
fn video_mime(subtype: &GUID) -> String {
    let fourcc = subtype.data1.to_le_bytes();
    match &fourcc {
        b"H264" | b"h264" | b"AVC1" | b"avc1" => "video/avc".into(),
        b"HEVC" | b"hevc" | b"H265" | b"HVC1" | b"hvc1" => "video/hevc".into(),
        b"VP90" => "video/x-vnd.on2.vp9".into(),
        b"VP80" => "video/x-vnd.on2.vp8".into(),
        b"AV01" => "video/av01".into(),
        b"MP4V" | b"mp4v" | b"M4S2" => "video/mp4v-es".into(),
        b"MPG2" => "video/mpeg2".into(),
        b"WVC1" | b"WMV3" => "video/wvc1".into(),
        _ => match std::str::from_utf8(&fourcc) {
            Ok(s) if s.chars().all(|c| c.is_ascii_alphanumeric()) => format!("video/x-mf-{}", s.to_ascii_lowercase()),
            _ => "video/unknown".into(),
        },
    }
}

/// A source reader of `uri` with only `stream` (the first video or the first audio stream) selected, `processing`:
/// its video processor on (any decoder's output converted to what is asked); none when it has no such stream.
fn open_reader(uri: &str, stream: u32, processing: bool) -> Result<Option<IMFSourceReader>, String> {
    media_foundation().map_err(|e| e.to_string())?;
    let (url, _, missing) = engine_url(uri);
    if missing {
        return Err(format!("no such file: {uri}"));
    }
    // SAFETY: a source reader of our own (its attributes made here, read during the call), its streams chosen.
    unsafe {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1).map_err(|e| format!("no attributes ({e})"))?;
        let attributes = attributes.ok_or("no attributes")?;
        if processing {
            let _ = attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1);
        }
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(url.as_str()), &attributes)
            .map_err(|e| format!("Media Foundation can't open it ({e})"))?;
        let _ = reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
        if reader.SetStreamSelection(stream, true).is_err() || reader.GetNativeMediaType(stream, 0).is_err() {
            return Ok(None);
        }
        Ok(Some(reader))
    }
}

/// The media's duration (µs) as its source says.
fn duration_us(reader: &IMFSourceReader) -> Option<i64> {
    // SAFETY: a getter of a live reader; the variant cleared by `with_variant`.
    let d = with_variant(
        unsafe { reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION) },
        variant_u64,
    )?;
    (d > 0).then_some(d as i64 / 10)
}

/// A media type of `major` and `subtype`.
fn media_type(major: &GUID, subtype: &GUID) -> Result<IMFMediaType, String> {
    // SAFETY: a type of our own, its two attributes set.
    unsafe {
        let t = MFCreateMediaType().map_err(|e| format!("no media type ({e})"))?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, major).map_err(|e| e.to_string())?;
        t.SetGUID(&MF_MT_SUBTYPE, subtype).map_err(|e| e.to_string())?;
        Ok(t)
    }
}

const VIDEO_STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const AUDIO_STREAM: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const READER_ERROR: u32 = MF_SOURCE_READERF_ERROR.0 as u32;
const READER_END: u32 = MF_SOURCE_READERF_ENDOFSTREAM.0 as u32;
const READER_TYPE_CHANGED: u32 = MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32;

struct Video {
    reader: IMFSourceReader,
    /// The decoder's output type now.
    current: IMFMediaType,
    facts: Option<VideoFacts>,
    stream_transfer: u32,
    /// Clockwise degrees (the stream's rotation).
    rotation: u32,
    info: VideoTrackInfo,
    /// The first picture, decoded as the media was opened (its size and colours known), given first.
    primed: Option<(i64, GpuVideoFrame)>,
    /// KompozR's decoders registered while it decodes (AV1, VP9, VP8 where Windows has no decoder of them).
    _decoders: Registration,
}

// SAFETY: the source reader is free-threaded (Media Foundation's objects live in the multithreaded apartment) and is
// used by one thread at a time (the export's); the registration is plain data.
unsafe impl Send for Video {}

impl Video {
    fn read(&mut self) -> Result<Option<(i64, GpuVideoFrame)>, String> {
        loop {
            let (mut flags, mut at) = (0u32, 0i64);
            let mut sample = None;
            // SAFETY: a synchronous read of a live reader; the sample's buffer copied out by `frame_of_type`.
            unsafe {
                self.reader
                    .ReadSample(VIDEO_STREAM, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample))
                    .map_err(|e| format!("Media Foundation's video decoder failed ({e})"))?;
                if flags & READER_ERROR != 0 {
                    return Err("Media Foundation's video decoder failed".into());
                }
                if flags & READER_TYPE_CHANGED != 0 {
                    self.current = self.reader.GetCurrentMediaType(VIDEO_STREAM).map_err(|e| e.to_string())?;
                }
                if let Some(sample) = sample {
                    let buffer = sample.GetBufferByIndex(0).map_err(|e| e.to_string())?;
                    let mut frame =
                        video_tap::frame_of_type(&self.current, self.facts.as_ref(), self.stream_transfer, &buffer)
                            .ok_or("a decoded picture couldn't be read")?;
                    turn(&mut frame, self.rotation);
                    return Ok(Some((at / 10, frame)));
                }
            }
            if flags & READER_END != 0 {
                return Ok(None);
            }
        }
    }
}

/// `frame` turned by `degrees` clockwise (the stream's rotation, which the source reader doesn't apply).
fn turn(frame: &mut GpuVideoFrame, degrees: u32) {
    let turns = (degrees / 90 % 4) as i32;
    frame.quarter_turns = turns;
    if turns % 2 == 1 {
        frame.display_size = (frame.display_size.1, frame.display_size.0);
    }
}

impl VideoDecoder for Video {
    fn info(&self) -> &VideoTrackInfo {
        &self.info
    }

    fn seek(&mut self, time_us: i64) -> Result<(), String> {
        self.primed = None;
        // SAFETY: a seek of a live reader (100 ns units; it lands on the key frame at or before the time).
        unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &i8_variant(time_us.max(0) * 10)) }
            .map_err(|e| format!("Media Foundation couldn't seek ({e})"))
    }

    fn next_frame(&mut self) -> Result<Option<(i64, GpuVideoFrame)>, String> {
        match self.primed.take() {
            Some(p) => Ok(Some(p)),
            None => self.read(),
        }
    }
}

/// The decoder's output chosen: P010 for 10-bit and HDR media (NV12 where it gives none), else NV12, else the
/// decoder's own format where KompozR reads it; false when it gives none of them.
fn choose_video_output(reader: &IMFSourceReader, ten_bit: bool) -> bool {
    let wanted = |subtype: &GUID| -> bool {
        // SAFETY: a type of our own handed to a live reader.
        media_type(&MFMediaType_Video, subtype)
            .is_ok_and(|t| unsafe { reader.SetCurrentMediaType(VIDEO_STREAM, None, &t) }.is_ok())
    };
    if ten_bit && wanted(&MFVideoFormat_P010) {
        return true;
    }
    if wanted(&MFVideoFormat_NV12) {
        return true;
    }
    // (the decoder now chosen: its own output format, where KompozR reads it)
    // SAFETY: the reader's decoder and its output type, asked.
    let native = unsafe {
        reader.cast::<IMFSourceReaderEx>().ok().and_then(|ex| {
            let mut decoder = None;
            ex.GetTransformForStream(VIDEO_STREAM, 0, None, &mut decoder).ok()?;
            decoder?.GetOutputCurrentType(0).ok()?.GetGUID(&MF_MT_SUBTYPE).ok()
        })
    };
    native.is_some_and(|g| DecodedFormat::of_fourcc(g.data1).is_some() && wanted(&g))
}

impl ExportPlatform for WindowsExport {
    fn open_video(&self, uri: &str, _hardware_frames: bool) -> Result<Option<Box<dyn VideoDecoder>>, String> {
        media_foundation().map_err(|e| e.to_string())?;
        let decoders = Registration::new(ExtensionRendererMode::ON);
        let Some(mut reader) = open_reader(uri, VIDEO_STREAM, false)? else { return Ok(None) };
        // SAFETY: getters of the stream's native type.
        let (subtype, stream_transfer, rotation, frame_rate, profile) = unsafe {
            let native = reader.GetNativeMediaType(VIDEO_STREAM, 0).map_err(|e| e.to_string())?;
            (
                native.GetGUID(&MF_MT_SUBTYPE).unwrap_or_default(),
                native.GetUINT32(&MF_MT_TRANSFER_FUNCTION).unwrap_or(0),
                native.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0) % 360,
                native.GetUINT64(&MF_MT_FRAME_RATE).map(ratio).unwrap_or(0.0),
                native.GetUINT32(&MF_MT_MPEG2_PROFILE).unwrap_or(0),
            )
        };
        let mime = video_mime(&subtype);
        // (KompozR's own reading of the stream's colours, where its demuxer reads the container)
        let facts = kompoz_media_engine::http::local_path(&kompoz_media_engine::downloads::playable_uri(uri))
            .and_then(|path| file_stream(&path).1);
        let ten_bit = matches!(stream_transfer, 15 | 16)
            || facts.as_ref().is_some_and(|f| f.color.transfer.is_hdr())
            || (mime == "video/hevc" && profile == eAVEncH265VProfile_Main_420_10.0 as u32);
        if !choose_video_output(&reader, ten_bit) {
            // (any decoder's output converted by the reader's video processor)
            reader = open_reader(uri, VIDEO_STREAM, true)?.ok_or("the video stream went away")?;
            let nv12 = media_type(&MFMediaType_Video, &MFVideoFormat_NV12)?;
            // SAFETY: a type of our own handed to a live reader.
            unsafe { reader.SetCurrentMediaType(VIDEO_STREAM, None, &nv12) }
                .map_err(|e| format!("no decoder of {mime} gives pictures here ({e})"))?;
        }
        // SAFETY: a getter of a live reader.
        let current = unsafe { reader.GetCurrentMediaType(VIDEO_STREAM) }.map_err(|e| e.to_string())?;
        let mut video = Video {
            reader,
            current,
            facts,
            stream_transfer,
            rotation,
            info: VideoTrackInfo {
                display_size: (0, 0),
                duration_us: None,
                frame_rate: (frame_rate > 0.0).then_some(frame_rate),
                color: kompoz_video::VideoColor::BT709,
                mime,
            },
            primed: None,
            _decoders: decoders,
        };
        video.info.duration_us = duration_us(&video.reader);
        let first = video.read()?.ok_or("the video has no picture")?;
        video.info.display_size = first.1.display_size;
        video.info.color = first.1.color;
        media_log(|| {
            format!(
                "export: {uri}: {} {}x{} {:?} fps, {:?}",
                video.info.mime,
                video.info.display_size.0,
                video.info.display_size.1,
                video.info.frame_rate,
                first.1.format
            )
        });
        video.primed = Some(first);
        Ok(Some(Box::new(video)))
    }

    fn open_audio(&self, uri: &str) -> Result<Option<Box<dyn AudioDecoder>>, String> {
        media_foundation().map_err(|e| e.to_string())?;
        let decoders = SoundRegistration::new(ExtensionRendererMode::ON);
        let Some(reader) = open_reader(uri, AUDIO_STREAM, false)? else { return Ok(None) };
        let float = media_type(&MFMediaType_Audio, &MFAudioFormat_Float)?;
        // SAFETY: types of our own handed to a live reader.
        let float = unsafe { reader.SetCurrentMediaType(AUDIO_STREAM, None, &float) }.is_ok();
        if !float {
            let pcm = media_type(&MFMediaType_Audio, &MFAudioFormat_PCM)?;
            // SAFETY: as above.
            unsafe {
                let _ = pcm.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16);
                reader.SetCurrentMediaType(AUDIO_STREAM, None, &pcm)
            }
            .map_err(|e| format!("no decoder of its sound here ({e})"))?;
        }
        let mut sound = Sound {
            reader,
            format: PcmFormat { sample_rate: 48_000, channels: 2 },
            float,
            duration_us: None,
            _decoders: decoders,
        };
        sound.read_format()?;
        sound.duration_us = duration_us(&sound.reader);
        Ok(Some(Box::new(sound)))
    }

    fn can_encode(&self, mime: &str, hdr: bool) -> bool {
        match mime {
            "audio/mp4a-latm" => !audio_encoders().is_empty(),
            "video/avc" if hdr => false,
            _ => !video_encoders(mime, hdr).is_empty(),
        }
    }

    fn create_sink(&self, settings: &SinkSettings) -> Result<Box<dyn MediaSink>, String> {
        media_foundation().map_err(|e| e.to_string())?;
        // (hardware encoders where the sink writer takes them; their refusal of the formats: Windows' own instead)
        match Sink::new(settings, true) {
            Ok(sink) => Ok(Box::new(sink)),
            Err(e) => {
                media_log(|| format!("export: with hardware encoders: {e}; trying without"));
                match &settings.output {
                    SinkOutput::Mp4(path) => {
                        let _ = std::fs::remove_file(path);
                    }
                    // (what was written can't be taken back from the app's stream: no second try then)
                    SinkOutput::FragmentedMp4 { output, .. } if !output.is_empty() => return Err(e),
                    SinkOutput::FragmentedMp4 { .. } => {}
                }
                Ok(Box::new(Sink::new(settings, false)?))
            }
        }
    }
}

struct Sound {
    reader: IMFSourceReader,
    format: PcmFormat,
    float: bool,
    duration_us: Option<i64>,
    _decoders: SoundRegistration,
}

// SAFETY: as `Video`'s.
unsafe impl Send for Sound {}

impl Sound {
    /// The decoder's output format, as its current type says.
    fn read_format(&mut self) -> Result<(), String> {
        // SAFETY: getters of a live reader's current type.
        unsafe {
            let t = self.reader.GetCurrentMediaType(AUDIO_STREAM).map_err(|e| e.to_string())?;
            self.format.channels = t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(2).clamp(1, 8) as usize;
            self.format.sample_rate = t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(48_000).max(8000);
            self.float = t.GetGUID(&MF_MT_SUBTYPE).is_ok_and(|g| g == MFAudioFormat_Float);
        }
        Ok(())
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
        // SAFETY: a seek of a live reader (100 ns units).
        unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &i8_variant(time_us.max(0) * 10)) }
            .map_err(|e| format!("Media Foundation couldn't seek ({e})"))
    }

    fn next_samples(&mut self) -> Result<Option<(i64, Vec<f32>)>, String> {
        loop {
            let (mut flags, mut at) = (0u32, 0i64);
            let mut sample = None;
            // SAFETY: a synchronous read of a live reader; the sample's bytes copied while its buffer is locked.
            unsafe {
                self.reader
                    .ReadSample(AUDIO_STREAM, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample))
                    .map_err(|e| format!("Media Foundation's sound decoder failed ({e})"))?;
                if flags & READER_ERROR != 0 {
                    return Err("Media Foundation's sound decoder failed".into());
                }
                if flags & READER_TYPE_CHANGED != 0 {
                    self.read_format()?;
                }
                if let Some(sample) = sample {
                    let buffer = sample.ConvertToContiguousBuffer().map_err(|e| e.to_string())?;
                    let (mut data, mut length) = (std::ptr::null_mut(), 0u32);
                    buffer.Lock(&mut data, None, Some(&mut length)).map_err(|e| e.to_string())?;
                    let bytes =
                        if data.is_null() { &[][..] } else { std::slice::from_raw_parts(data, length as usize) };
                    let samples: Vec<f32> = if self.float {
                        bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
                    } else {
                        bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f32 / 32768.0).collect()
                    };
                    let _ = buffer.Unlock();
                    if !samples.is_empty() {
                        return Ok(Some((at / 10, samples)));
                    }
                }
            }
            if flags & READER_END != 0 {
                return Ok(None);
            }
        }
    }
}

// ---- The sink ----

/// What a failed call of `what` says.
fn fail(what: impl Into<String>) -> impl FnOnce(::windows_core::Error) -> String {
    let what = what.into();
    move |e| format!("{what} ({e})")
}

/// Bits a second for `v` where it says none (Media3's default: about 0.1 bits a pixel, more for HDR's 10 bits).
fn video_bitrate(v: &VideoEncoding) -> u32 {
    let pixels = v.width as f32 * v.height as f32 * v.frame_rate;
    v.bitrate.unwrap_or((pixels * if v.hdr.is_some() { 0.14 } else { 0.1 }) as i32).max(500_000) as u32
}

/// A rate as Media Foundation packs it (numerator high, denominator low).
fn packed_rate(rate: f32) -> u64 {
    let rate = if rate > 0.0 { rate } else { 30.0 };
    // (the common NTSC rates exactly)
    for (n, d) in [(24_000u64, 1001u64), (30_000, 1001), (60_000, 1001)] {
        if (rate as f64 - n as f64 / d as f64).abs() < 0.005 {
            return (n << 32) | d;
        }
    }
    (((rate * 1000.0).round() as u64) << 32) | 1000
}

/// The rates Media Foundation's AAC encoder takes.
fn aac_rate(rate: u32) -> u32 {
    if rate == 44_100 || rate == 48_000 { rate } else { 48_000 }
}

/// Bytes a second Media Foundation's AAC encoder takes (12000, 16000, 20000, 24000) nearest to `bitrate` bits.
fn aac_bytes_per_second(bitrate: i32) -> u32 {
    let wanted = bitrate.max(0) as u32 / 8;
    [12_000u32, 16_000, 20_000, 24_000].into_iter().min_by_key(|b| b.abs_diff(wanted)).unwrap_or(16_000)
}

/// A linear resampler of interleaved sound from one rate to another, carried across calls.
struct Resample {
    from: u32,
    to: u32,
    channels: usize,
    /// Where the next output frame falls, in input frames from the first of `last`.
    position: f64,
    /// The last input frame (interpolated from).
    last: Vec<f32>,
}

impl Resample {
    fn run(&mut self, input: &[f32]) -> Vec<f32> {
        let c = self.channels.max(1);
        let frames = input.len() / c;
        if self.last.is_empty() {
            if frames == 0 {
                return Vec::new();
            }
            // (the first frame is `last` itself: started past its copy in `input`)
            self.last = input[..c].to_vec();
            self.position = 1.0;
        }
        let step = self.from as f64 / self.to as f64;
        let mut out = Vec::with_capacity((frames as f64 / step) as usize * c + c);
        // (frame i of [last, input...]: 0 is `last`, i ≥ 1 input's i − 1)
        let at = |i: usize, ch: usize| if i == 0 { self.last[ch] } else { input[(i - 1) * c + ch] };
        while self.position < frames as f64 {
            let i = self.position.floor() as usize;
            let f = (self.position - i as f64) as f32;
            for ch in 0..c {
                out.push(at(i, ch) + (at(i + 1, ch) - at(i, ch)) * f);
            }
            self.position += step;
        }
        if frames > 0 {
            self.position -= frames as f64;
            self.last = input[(frames - 1) * c..frames * c].to_vec();
        }
        out
    }
}

/// (stage 20) The byte stream Media Foundation's fragmented MP4 sink writes into: the export's fragment output (the
/// file and/or the app's stream, each whole piece handed on as it is written). Written in place where the sink goes
/// back (bytes the stream already has are not sent again); not read.
#[implement(IMFByteStream)]
struct FragmentStream {
    output: FragmentOutput,
    /// The position, and the bytes the last write wrote (for its `EndWrite`).
    at: Mutex<(u64, u32)>,
}

impl FragmentStream {
    fn lock(&self) -> std::sync::MutexGuard<'_, (u64, u32)> {
        self.at.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// An error of the fragment output, as Media Foundation hears it.
fn stream_error(why: String) -> ::windows_core::Error {
    media_log(|| format!("export: the fragment output: {why}"));
    ::windows_core::Error::new(::windows::Win32::Foundation::E_FAIL, why)
}

impl IMFByteStream_Impl for FragmentStream_Impl {
    fn GetCapabilities(&self) -> ::windows_core::Result<u32> {
        Ok(MFBYTESTREAM_IS_WRITABLE | MFBYTESTREAM_IS_SEEKABLE)
    }
    fn GetLength(&self) -> ::windows_core::Result<u64> {
        Ok(self.output.len())
    }
    fn SetLength(&self, _length: u64) -> ::windows_core::Result<()> {
        Ok(())
    }
    fn GetCurrentPosition(&self) -> ::windows_core::Result<u64> {
        Ok(self.lock().0)
    }
    fn SetCurrentPosition(&self, position: u64) -> ::windows_core::Result<()> {
        self.lock().0 = position;
        Ok(())
    }
    fn IsEndOfStream(&self) -> ::windows_core::Result<::windows_core::BOOL> {
        Ok((self.lock().0 >= self.output.len()).into())
    }
    fn Read(&self, _pb: *mut u8, _cb: u32, _read: *mut u32) -> ::windows_core::Result<()> {
        Err(::windows::Win32::Foundation::E_NOTIMPL.into())
    }
    fn BeginRead(
        &self,
        _pb: *mut u8,
        _cb: u32,
        _callback: Ref<IMFAsyncCallback>,
        _state: Ref<::windows_core::IUnknown>,
    ) -> ::windows_core::Result<()> {
        Err(::windows::Win32::Foundation::E_NOTIMPL.into())
    }
    fn EndRead(&self, _result: Ref<IMFAsyncResult>) -> ::windows_core::Result<u32> {
        Err(::windows::Win32::Foundation::E_NOTIMPL.into())
    }
    fn Write(&self, pb: *const u8, cb: u32) -> ::windows_core::Result<u32> {
        if cb == 0 {
            return Ok(0);
        }
        // SAFETY: Media Foundation's buffer of `cb` bytes, read during the call.
        let bytes = unsafe { std::slice::from_raw_parts(pb, cb as usize) };
        let mut at = self.lock();
        self.output.write_at(at.0, bytes).map_err(stream_error)?;
        at.0 += u64::from(cb);
        at.1 = cb;
        Ok(cb)
    }
    fn BeginWrite(
        &self,
        pb: *const u8,
        cb: u32,
        callback: Ref<IMFAsyncCallback>,
        state: Ref<::windows_core::IUnknown>,
    ) -> ::windows_core::Result<()> {
        // (written now; the callback told at once, its result the write's)
        let written = self.Write(pb, cb);
        // SAFETY: an async result of our own for the caller's callback, invoked once.
        unsafe {
            let result = MFCreateAsyncResult(None, callback.as_ref(), state.as_ref())?;
            result.SetStatus(written.as_ref().map_or_else(|e| e.code(), |_| ::windows_core::HRESULT(0)))?;
            MFInvokeCallback(&result)
        }
    }
    fn EndWrite(&self, result: Ref<IMFAsyncResult>) -> ::windows_core::Result<u32> {
        // SAFETY: the result handed to the callback by BeginWrite.
        unsafe { result.ok()?.GetStatus()? };
        Ok(self.lock().1)
    }
    fn Seek(&self, origin: MFBYTESTREAM_SEEK_ORIGIN, offset: i64, _flags: u32) -> ::windows_core::Result<u64> {
        let mut at = self.lock();
        let base = if origin == msoCurrent { at.0 as i64 } else { 0 };
        at.0 = (base + offset).max(0) as u64;
        Ok(at.0)
    }
    fn Flush(&self) -> ::windows_core::Result<()> {
        Ok(())
    }
    fn Close(&self) -> ::windows_core::Result<()> {
        Ok(())
    }
}

struct Sink {
    /// The MP4 file the sink writer writes (none: fragments, into the export's fragment output).
    path: Option<String>,
    /// (stage 20) The fragment output the fragmented MP4 sink writes into.
    fragments: Option<FragmentOutput>,
    writer: IMFSinkWriter,
    video: Option<(u32, VideoEncoding)>,
    audio: Option<(u32, AudioEncoding)>,
    layout: Option<YuvLayout>,
    resample: Option<Resample>,
    /// The sound's frames written (its time where the resampler changed its rate).
    audio_frames: i64,
    audio_start_us: Option<i64>,
    video_frames: i64,
    last_us: i64,
    video_encoder: Option<String>,
    audio_encoder: Option<String>,
}

// SAFETY: the sink writer is free-threaded and used by one thread at a time (the export's).
unsafe impl Send for Sink {}

impl Sink {
    fn new(settings: &SinkSettings, hardware: bool) -> Result<Sink, String> {
        // SAFETY: a sink writer of our own and the types it is given (made here, read during the calls).
        unsafe {
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 3).map_err(fail("no attributes"))?;
            let attributes = attributes.ok_or("no attributes")?;
            attributes
                .SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, hardware as u32)
                .map_err(fail("attributes"))?;
            // An MP4 file at its path, or (stage 20) Media Foundation's fragmented MP4 sink into a byte stream of the
            // fragment output's (a fragment from each key frame: one each fragment duration).
            let writer = match &settings.output {
                SinkOutput::Mp4(path) => {
                    attributes
                        .SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)
                        .map_err(fail("MP4"))?;
                    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.clone().into());
                    MFCreateSinkWriterFromURL(&HSTRING::from(absolute.as_os_str()), None, &attributes)
                        .map_err(fail(format!("{path} can't be written")))?
                }
                SinkOutput::FragmentedMp4 { output, .. } => {
                    attributes
                        .SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_FMPEG4)
                        .map_err(fail("fragmented MP4"))?;
                    // (a fragment each coded sequence: each key frame)
                    let _ = attributes.SetUINT32(&MF_MPEG4SINK_MAX_CODED_SEQUENCES_PER_FRAGMENT, 1);
                    let stream: IMFByteStream =
                        FragmentStream { output: output.clone(), at: Mutex::new((0, 0)) }.into();
                    MFCreateSinkWriterFromURL(None, &stream, &attributes)
                        .map_err(fail("no fragmented MP4 sink writer"))?
                }
            };
            // (the video's key frames: a fragment's duration apart where fragments start at them)
            let encoding = match settings.output.key_frame_interval_us() {
                Some(interval_us) => {
                    let mut parameters = None;
                    MFCreateAttributes(&mut parameters, 1).map_err(fail("no attributes"))?;
                    let parameters = parameters.ok_or("no attributes")?;
                    let frames = settings
                        .video
                        .as_ref()
                        .map_or(30.0, |v| v.frame_rate.clamp(1.0, 240.0) as f64 * interval_us as f64 / 1e6);
                    let _ = parameters.SetUINT32(&CODECAPI_AVEncMPVGOPSize, (frames.round() as u32).max(1));
                    Some(parameters)
                }
                None => None,
            };
            let mut video = None;
            let mut layout = None;
            if let Some(v) = &settings.video {
                let ten_bit = v.hdr.is_some();
                let coded = if v.mime == "video/hevc" { MFVideoFormat_HEVC } else { MFVideoFormat_H264 };
                let size = ((v.width as u64) << 32) | v.height as u64;
                let rate = packed_rate(v.frame_rate);
                let out = media_type(&MFMediaType_Video, &coded)?;
                let _ = out.SetUINT32(&MF_MT_AVG_BITRATE, video_bitrate(v));
                let _ = out.SetUINT64(&MF_MT_FRAME_SIZE, size);
                let _ = out.SetUINT64(&MF_MT_FRAME_RATE, rate);
                let _ = out.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1);
                let _ = out.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32);
                let profile = match (v.mime.as_str(), ten_bit) {
                    ("video/hevc", true) => eAVEncH265VProfile_Main_420_10.0 as u32,
                    ("video/hevc", false) => eAVEncH265VProfile_Main_420_8.0 as u32,
                    _ => eAVEncH264VProfile_High.0 as u32,
                };
                let _ = out.SetUINT32(&MF_MT_MPEG2_PROFILE, profile);
                let _ = out.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32);
                match &v.hdr {
                    Some((transfer, metadata)) => {
                        let _ = out.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT2020.0 as u32);
                        let _ = out.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT2020_10.0 as u32);
                        let curve =
                            if *transfer == ColorTransfer::Pq { MFVideoTransFunc_2084 } else { MFVideoTransFunc_HLG };
                        let _ = out.SetUINT32(&MF_MT_TRANSFER_FUNCTION, curve.0 as u32);
                        if let Some(m) = metadata {
                            let _ = out.SetUINT32(&MF_MT_MAX_LUMINANCE_LEVEL, m.max_content_light_level.round() as u32);
                            let _ = out.SetUINT32(
                                &MF_MT_MAX_FRAME_AVERAGE_LUMINANCE_LEVEL,
                                m.max_frame_average_light_level.round() as u32,
                            );
                            let _ =
                                out.SetUINT32(&MF_MT_MAX_MASTERING_LUMINANCE, m.max_mastering_luminance.round() as u32);
                            // (in 0.0001 cd/m²)
                            let _ = out.SetUINT32(
                                &MF_MT_MIN_MASTERING_LUMINANCE,
                                (m.min_mastering_luminance * 10_000.0).round() as u32,
                            );
                        }
                    }
                    None => {
                        let _ = out.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32);
                        let _ = out.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32);
                        let _ = out.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32);
                    }
                }
                if settings.orientation_degrees.rem_euclid(360) != 0 {
                    let _ = out.SetUINT32(&MF_MT_VIDEO_ROTATION, settings.orientation_degrees.rem_euclid(360) as u32);
                }
                let stream = writer.AddStream(&out).map_err(fail(format!("no {} stream", v.mime)))?;
                let picture = YuvLayout::packed(v.width, v.height, ten_bit);
                let input =
                    media_type(&MFMediaType_Video, if ten_bit { &MFVideoFormat_P010 } else { &MFVideoFormat_NV12 })?;
                let _ = input.SetUINT64(&MF_MT_FRAME_SIZE, size);
                let _ = input.SetUINT64(&MF_MT_FRAME_RATE, rate);
                let _ = input.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1);
                let _ = input.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32);
                let _ = input.SetUINT32(&MF_MT_DEFAULT_STRIDE, picture.stride as u32);
                let _ = input.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1);
                let _ = input.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32);
                writer
                    .SetInputMediaType(stream, &input, encoding.as_ref())
                    .map_err(fail(format!("the {} encoder refused its pictures' format", v.mime)))?;
                video = Some((stream, v.clone()));
                layout = Some(picture);
            }
            let mut audio = None;
            let mut resample = None;
            if let Some(a) = &settings.audio {
                let channels = a.channels.clamp(1, 2) as u32;
                let rate = aac_rate(a.sample_rate);
                let out = media_type(&MFMediaType_Audio, &MFAudioFormat_AAC)?;
                let _ = out.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16);
                let _ = out.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate);
                let _ = out.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels);
                let _ = out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, aac_bytes_per_second(a.bitrate));
                // (raw AAC, as MP4 holds it; AAC LC)
                let _ = out.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0);
                let _ = out.SetUINT32(&MF_MT_AAC_AUDIO_PROFILE_LEVEL_INDICATION, 0x29);
                let stream = writer.AddStream(&out).map_err(fail("no AAC stream"))?;
                let input = media_type(&MFMediaType_Audio, &MFAudioFormat_PCM)?;
                let _ = input.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16);
                let _ = input.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate);
                let _ = input.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels);
                let _ = input.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, channels * 2);
                let _ = input.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate * channels * 2);
                let _ = input.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1);
                writer
                    .SetInputMediaType(stream, &input, None)
                    .map_err(fail("the AAC encoder refused its sound's format"))?;
                if rate != a.sample_rate {
                    resample = Some(Resample {
                        from: a.sample_rate.max(1),
                        to: rate,
                        channels: channels as usize,
                        position: 0.0,
                        last: Vec::new(),
                    });
                }
                audio = Some((stream, AudioEncoding { sample_rate: rate, channels: channels as usize, ..a.clone() }));
            }
            writer.BeginWriting().map_err(fail("the sink writer couldn't start"))?;
            let name = |stream: Option<u32>, category: GUID| -> Option<String> {
                let stream = stream?;
                let ex = writer.cast::<IMFSinkWriterEx>().ok()?;
                for i in 0..8 {
                    let (mut found, mut transform) = (GUID::zeroed(), None);
                    ex.GetTransformForStream(stream, i, Some(&mut found), &mut transform).ok()?;
                    if found == category {
                        let attributes = transform?.GetAttributes().ok()?;
                        return allocated_string(&attributes, &MFT_FRIENDLY_NAME_Attribute);
                    }
                }
                None
            };
            let video_encoder = name(video.as_ref().map(|v| v.0), MFT_CATEGORY_VIDEO_ENCODER).or_else(|| {
                let v = &video.as_ref()?.1;
                Some(video_encoders(&v.mime, v.hdr.is_some()).first()?.name.clone())
            });
            let audio_encoder = name(audio.as_ref().map(|a| a.0), MFT_CATEGORY_AUDIO_ENCODER)
                .or_else(|| audio.as_ref().and_then(|_| Some(audio_encoders().first()?.name.clone())));
            media_log(|| {
                format!(
                    "export: {}: encoders {video_encoder:?}, {audio_encoder:?} (hardware allowed: {hardware})",
                    settings.output.describe()
                )
            });
            Ok(Sink {
                path: match &settings.output {
                    SinkOutput::Mp4(path) => Some(path.clone()),
                    _ => None,
                },
                fragments: match &settings.output {
                    SinkOutput::FragmentedMp4 { output, .. } => Some(output.clone()),
                    SinkOutput::Mp4(_) => None,
                },
                writer,
                video,
                audio,
                layout,
                resample,
                audio_frames: 0,
                audio_start_us: None,
                video_frames: 0,
                last_us: 0,
                video_encoder,
                audio_encoder,
            })
        }
    }

    /// `bytes` written into `stream` as a sample at `time_us`, `duration_us` long.
    fn write(&self, stream: u32, bytes: &[u8], time_us: i64, duration_us: i64) -> Result<(), String> {
        // SAFETY: a memory buffer and a sample of our own, the bytes copied into the buffer while it is locked; the
        // sink writer takes the sample (and may wait while its encoder is full).
        unsafe {
            let buffer = MFCreateMemoryBuffer(bytes.len().max(1) as u32).map_err(|e| format!("no buffer ({e})"))?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None).map_err(|e| e.to_string())?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
            let _ = buffer.Unlock();
            buffer.SetCurrentLength(bytes.len() as u32).map_err(|e| e.to_string())?;
            let sample = MFCreateSample().map_err(|e| format!("no sample ({e})"))?;
            sample.AddBuffer(&buffer).map_err(|e| e.to_string())?;
            sample.SetSampleTime(time_us * 10).map_err(|e| e.to_string())?;
            sample.SetSampleDuration(duration_us.max(1) * 10).map_err(|e| e.to_string())?;
            self.writer.WriteSample(stream, &sample).map_err(|e| format!("the sink writer refused a sample ({e})"))
        }
    }
}

impl MediaSink for Sink {
    fn video_layout(&self) -> Option<YuvLayout> {
        self.layout
    }

    fn write_video(&mut self, yuv: &[u8], time_us: i64) -> Result<(), String> {
        let (Some((stream, v)), Some(layout)) = (&self.video, &self.layout) else { return Ok(()) };
        if yuv.len() < layout.len() {
            return Err(format!("a picture of {} bytes where {} were expected", yuv.len(), layout.len()));
        }
        let frame_us = (1_000_000.0 / v.frame_rate.max(1.0)) as i64;
        self.write(*stream, &yuv[..layout.len()], time_us, frame_us)?;
        self.video_frames += 1;
        self.last_us = self.last_us.max(time_us);
        Ok(())
    }

    fn write_audio(&mut self, samples: &[f32], time_us: i64) -> Result<(), String> {
        let Some((stream, a)) = &self.audio else { return Ok(()) };
        let (stream, rate, channels) = (*stream, a.sample_rate as i64, a.channels.max(1));
        let start_us = *self.audio_start_us.get_or_insert(time_us);
        let samples = match &mut self.resample {
            Some(r) => r.run(samples),
            None => samples.to_vec(),
        };
        let frames = (samples.len() / channels) as i64;
        if frames == 0 {
            return Ok(());
        }
        let pcm: Vec<u8> = samples.iter().flat_map(|v| ((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
        // (its time counted in the frames written: the resampler's output carries on where the last one ended)
        let at = start_us + self.audio_frames * 1_000_000 / rate;
        self.write(stream, &pcm, at, frames * 1_000_000 / rate)?;
        self.audio_frames += frames;
        self.last_us = self.last_us.max(time_us);
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<SinkResult, String> {
        // SAFETY: the sink writer's end: its encoders drained, the file finished.
        unsafe { self.writer.Finalize() }.map_err(|e| format!("the sink writer couldn't finish the file ({e})"))?;
        // (fragments: the rest handed on, the bytes written counted)
        let file_size = match (&self.path, &self.fragments) {
            (_, Some(output)) => output.finish()? as i64,
            (Some(path), None) => std::fs::metadata(path).map_or(0, |m| m.len() as i64),
            (None, None) => 0,
        };
        Ok(SinkResult {
            file_size,
            video_encoder_name: self.video.as_ref().and(self.video_encoder.clone()),
            audio_encoder_name: self.audio.as_ref().and(self.audio_encoder.clone()),
            video_frames: self.video_frames,
            duration_us: self.last_us,
        })
    }

    fn abandon(self: Box<Self>) {
        // (fragments: the transformer abandons their output)
        let path = self.path.clone();
        drop(self);
        if let Some(path) = path {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The exports set as the platform starts (the transformer's thread decodes and encodes; nothing on the UI thread).
pub(crate) fn install() {
    kompoz_media_engine::export::set_export_platform(Some(std::sync::Arc::new(WindowsExport)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_keeps_the_length_and_the_tone() {
        let mut r = Resample { from: 32_000, to: 48_000, channels: 1, position: 0.0, last: Vec::new() };
        let input: Vec<f32> = (0..32_000).map(|i| (i as f32 * 0.01).sin()).collect();
        let mut out = Vec::new();
        for chunk in input.chunks(1000) {
            out.extend(r.run(chunk));
        }
        assert!((out.len() as i64 - 48_000).abs() <= 2, "{}", out.len());
        // (output frame 3 is input position 2.0: the same sample)
        assert!((out[3] - input[2]).abs() < 1e-5);
    }

    #[test]
    fn aac_takes_its_rates_and_byte_rates() {
        assert_eq!(aac_rate(44_100), 44_100);
        assert_eq!(aac_rate(32_000), 48_000);
        assert_eq!(aac_bytes_per_second(128_000), 16_000);
        assert_eq!(aac_bytes_per_second(64_000), 12_000);
        assert_eq!(packed_rate(30.0), (30_000 << 32) | 1000);
        assert_eq!(packed_rate(29.97), (30_000 << 32) | 1001);
    }
}
