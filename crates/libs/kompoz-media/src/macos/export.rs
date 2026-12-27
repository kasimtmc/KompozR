//! The media transformer's macOS side (kompoz-media-engine's `export` contract), on AVFoundation: a media's pictures
//! decoded frame by frame by an AVAssetReader (VideoToolbox's decoders) — 4:2:0 YCbCr at 8 bits (`420v`), at 10
//! bits (`x420`) for 10-bit and HDR media; copied into memory, or the pixel buffers' IOSurfaces themselves where the
//! transformer takes hardware frames —, its sound decoded into float samples; the output encoded by VideoToolbox
//! (H.264, HEVC — HDR as HEVC Main 10 from 10-bit pictures, its colours and HDR10's mastering display and light
//! levels with each picture —) and AudioToolbox (AAC) and written by an AVAssetWriter into an MP4 file (a QuickTime
//! movie where the path ends in `.mov`).
//!
//! What it encodes: VideoToolbox's encoder list (`VTCopyVideoEncoderList`: H.264, HEVC; Main 10 where an HEVC
//! session takes its profile), AudioToolbox's AAC encoders, asked once per process.
//!
//! A reader can't seek: a seek makes it again over the time from there on. Everything runs on the caller's thread
//! (the transformer's), each call in an autorelease pool of its own; AVFoundation's exceptions come back as errors.
//!
//! The only `unsafe` code of the exports is here, each block saying why it holds.

#![allow(unsafe_code)]

use super::player::{
    AVMediaTypeAudio, AVMediaTypeVideo, CGAffineTransform, asset_of, buffer_color, describe, file_path, gpu_frame,
    items, media_log, orientation, pixel_aspect_ratio, quarter_turns, text, track_mime, turned_size, url_of,
};
use block2::RcBlock;
use kompoz_media_engine::engine::display_width;
use kompoz_media_engine::export::{
    AudioDecoder, AudioEncoding, ExportPlatform, FragmentOutput, MediaSink, PcmFormat, SinkOutput, SinkResult,
    SinkSettings, VideoDecoder, VideoEncoding, VideoTrackInfo, YuvLayout,
};
use kompoz_platform_sys::macos::exception::catch;
use kompoz_video::{ColorTransfer, GpuVideoFrame, HdrMetadata, PlaneLayout, VideoPixelFormat};
use objc2::encode::{Encode, Encoding, RefEncode};
use objc2::rc::{Allocated, Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, class, msg_send};
use objc2_core_foundation::{CFData, CFRetained, CFString};
use objc2_core_video::{
    CVAttachmentMode, CVPixelBuffer, CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
    CVPixelBufferGetHeight, CVPixelBufferGetHeightOfPlane, CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidth,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    kCVImageBufferContentLightLevelInfoKey, kCVImageBufferMasteringDisplayColorVolumeKey,
    kCVImageBufferTransferFunctionKey, kCVPixelBufferHeightKey, kCVPixelBufferIOSurfacePropertiesKey,
    kCVPixelBufferMetalCompatibilityKey, kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferWidthKey,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString};
use std::collections::{BTreeMap, VecDeque};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

// ---- CoreMedia's C side ----------------------------------------------------------------------------------------

/// `CMTime` (an anonymous C struct: `{?=qiIq}`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Time {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}

// SAFETY: the C struct's layout and encoding.
unsafe impl Encode for Time {
    const ENCODING: Encoding = Encoding::Struct("?", &[i64::ENCODING, i32::ENCODING, u32::ENCODING, i64::ENCODING]);
}

const TIME_VALID: u32 = 1;
const TIME_POSITIVE_INFINITY: u32 = 4;

impl Time {
    fn us(us: i64) -> Time {
        Time { value: us, timescale: 1_000_000, flags: TIME_VALID, epoch: 0 }
    }

    const ZERO: Time = Time { value: 0, timescale: 1, flags: TIME_VALID, epoch: 0 };
    const INFINITY: Time = Time { value: 0, timescale: 0, flags: TIME_VALID | TIME_POSITIVE_INFINITY, epoch: 0 };

    /// In µs; none when not a number.
    fn to_us(self) -> Option<i64> {
        (self.flags & (TIME_VALID | 4 | 8 | 16) == TIME_VALID && self.timescale > 0)
            .then(|| (self.value as i128 * 1_000_000 / self.timescale as i128) as i64)
    }
}

/// `CMTimeRange`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct TimeRange {
    start: Time,
    duration: Time,
}

// SAFETY: the C struct's layout and encoding.
unsafe impl Encode for TimeRange {
    const ENCODING: Encoding = Encoding::Struct("?", &[Time::ENCODING, Time::ENCODING]);
}

/// `CMSampleBuffer`, opaque.
#[repr(C)]
struct SampleBuffer {
    _opaque: [u8; 0],
}

// SAFETY: a pointer to it is CoreMedia's `CMSampleBufferRef` (`^{opaqueCMSampleBuffer=}`).
unsafe impl RefEncode for SampleBuffer {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("opaqueCMSampleBuffer", &[]));
}

/// `CVPixelBufferPool`, opaque.
#[repr(C)]
struct PixelBufferPool {
    _opaque: [u8; 0],
}

// SAFETY: a pointer to it is CoreVideo's `CVPixelBufferPoolRef` (`^{__CVPixelBufferPool=}`).
unsafe impl RefEncode for PixelBufferPool {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CVPixelBufferPool", &[]));
}

/// `AudioStreamBasicDescription`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct StreamDescription {
    sample_rate: f64,
    format_id: u32,
    format_flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels_per_frame: u32,
    bits_per_channel: u32,
    reserved: u32,
}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMSampleBufferGetPresentationTimeStamp(buffer: *mut SampleBuffer) -> Time;
    fn CMSampleBufferGetImageBuffer(buffer: *mut SampleBuffer) -> *mut CVPixelBuffer;
    fn CMSampleBufferGetDataBuffer(buffer: *mut SampleBuffer) -> *mut c_void;
    fn CMSampleBufferGetFormatDescription(buffer: *mut SampleBuffer) -> *const c_void;
    fn CMBlockBufferGetDataLength(buffer: *mut c_void) -> usize;
    fn CMBlockBufferCopyDataBytes(buffer: *mut c_void, offset: usize, length: usize, destination: *mut c_void) -> i32;
    fn CMBlockBufferCreateWithMemoryBlock(
        allocator: *const c_void,
        memory: *mut c_void,
        length: usize,
        block_allocator: *const c_void,
        source: *const c_void,
        offset: usize,
        data_length: usize,
        flags: u32,
        out: *mut *mut c_void,
    ) -> i32;
    fn CMBlockBufferReplaceDataBytes(source: *const c_void, buffer: *mut c_void, offset: usize, length: usize) -> i32;
    fn CMAudioFormatDescriptionGetStreamBasicDescription(desc: *const c_void) -> *const StreamDescription;
    fn CMAudioFormatDescriptionCreate(
        allocator: *const c_void,
        description: *const StreamDescription,
        layout_size: usize,
        layout: *const c_void,
        cookie_size: usize,
        cookie: *const c_void,
        extensions: *const c_void,
        out: *mut *const c_void,
    ) -> i32;
    fn CMAudioSampleBufferCreateReadyWithPacketDescriptions(
        allocator: *const c_void,
        data: *mut c_void,
        format: *const c_void,
        samples: isize,
        time: Time,
        packets: *const c_void,
        out: *mut *mut SampleBuffer,
    ) -> i32;
    fn CMFormatDescriptionGetExtensions(desc: *const c_void) -> *const c_void;
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    fn CVPixelBufferPoolCreatePixelBuffer(
        allocator: *const c_void,
        pool: *mut PixelBufferPool,
        out: *mut *mut CVPixelBuffer,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: *const c_void);
}

#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" {
    static kVTVideoEncoderList_CodecType: &'static CFString;
    static kVTVideoEncoderList_EncoderName: &'static CFString;
    static kVTCompressionPropertyKey_ProfileLevel: &'static CFString;
    fn VTCopyVideoEncoderList(options: *const c_void, list: *mut *const c_void) -> i32;
    fn VTCompressionSessionCreate(
        allocator: *const c_void,
        width: i32,
        height: i32,
        codec: u32,
        specification: *const c_void,
        source_attributes: *const c_void,
        compressed_allocator: *const c_void,
        callback: *const c_void,
        refcon: *mut c_void,
        session: *mut *mut c_void,
    ) -> i32;
    fn VTSessionSetProperty(session: *mut c_void, key: &CFString, value: *const c_void) -> i32;
    fn VTCompressionSessionInvalidate(session: *mut c_void);
}

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioFormatGetPropertyInfo(property: u32, specifier_size: u32, specifier: *const c_void, size: *mut u32) -> i32;
}

// AVFoundation's constants, each there since macOS 10.11 at the latest.
#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVFormatIDKey: &'static NSString;
    static AVSampleRateKey: &'static NSString;
    static AVNumberOfChannelsKey: &'static NSString;
    static AVEncoderBitRateKey: &'static NSString;
    static AVLinearPCMIsFloatKey: &'static NSString;
    static AVLinearPCMBitDepthKey: &'static NSString;
    static AVLinearPCMIsNonInterleaved: &'static NSString;
    static AVLinearPCMIsBigEndianKey: &'static NSString;
    static AVVideoCodecKey: &'static NSString;
    static AVVideoWidthKey: &'static NSString;
    static AVVideoHeightKey: &'static NSString;
    static AVVideoCompressionPropertiesKey: &'static NSString;
    static AVVideoAverageBitRateKey: &'static NSString;
    static AVVideoProfileLevelKey: &'static NSString;
    static AVVideoMaxKeyFrameIntervalKey: &'static NSString;
    static AVVideoExpectedSourceFrameRateKey: &'static NSString;
    static AVVideoColorPropertiesKey: &'static NSString;
    static AVVideoColorPrimariesKey: &'static NSString;
    static AVVideoTransferFunctionKey: &'static NSString;
    static AVVideoYCbCrMatrixKey: &'static NSString;
    static AVFileTypeMPEG4: &'static NSString;
    static AVFileTypeQuickTimeMovie: &'static NSString;
    static AVVideoMaxKeyFrameIntervalDurationKey: &'static NSString;
}

// (stage 20) What fragmented exports need of macOS 11 and later, looked up as they start (the oldest macOS KompozR
// runs on has no segment output): the dynamic linker's lookups, libSystem's.
unsafe extern "C" {
    fn dlopen(path: *const std::ffi::c_char, mode: std::ffi::c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const std::ffi::c_char) -> *mut c_void;
}

/// `RTLD_DEFAULT` (every image loaded) and `RTLD_LAZY`, as macOS defines them.
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
const RTLD_LAZY: std::ffi::c_int = 1;

/// An AVFoundation string constant newer than the oldest macOS (`AVFileTypeProfileMPEG4AppleHLS`), none where this
/// macOS hasn't it.
fn av_constant(name: &std::ffi::CStr) -> Option<&'static NSString> {
    // SAFETY: the symbol, where there, is an `NSString *const` of AVFoundation's (alive as long as the process).
    unsafe {
        let symbol = dlsym(RTLD_DEFAULT, name.as_ptr()) as *const *const NSString;
        if symbol.is_null() { None } else { (*symbol).as_ref() }
    }
}

/// The content type a fragmented MP4 writer is made with (`[UTType typeWithIdentifier:@"public.mpeg-4"]`: the
/// UniformTypeIdentifiers framework loaded first, macOS 11's), none before macOS 11.
fn mpeg4_content_type() -> Option<Retained<AnyObject>> {
    // SAFETY: the system framework loaded (kept loaded); its class looked up by name; UTType's class method.
    unsafe {
        dlopen(
            c"/System/Library/Frameworks/UniformTypeIdentifiers.framework/UniformTypeIdentifiers".as_ptr(),
            RTLD_LAZY,
        );
        let class = objc2::runtime::AnyClass::get(c"UTType")?;
        msg_send![class, typeWithIdentifier: &*NSString::from_str("public.mpeg-4")]
    }
}

/// (stage 20) What a fragmented export's writer hands its segments to.
pub struct SegmentsIvars {
    output: FragmentOutput,
}

objc2::define_class!(
    // SAFETY: NSObject's subclassing rules are kept: nothing of NSObject's is overridden; its one method is
    // AVAssetWriterDelegate's, called on the writer's own queue, one segment at a time and in order.
    #[unsafe(super(objc2::runtime::NSObject))]
    #[name = "KompozMediaExportSegments"]
    #[ivars = SegmentsIvars]
    struct Segments;

    impl Segments {
        #[unsafe(method(assetWriter:didOutputSegmentData:segmentType:))]
        fn segment(&self, _writer: &AnyObject, data: &AnyObject, _segment_type: isize) {
            // SAFETY: the delegate method's NSData: `length` bytes at `bytes`, copied while it lives.
            let bytes = unsafe {
                let bytes: *const c_void = msg_send![data, bytes];
                let length: usize = msg_send![data, length];
                if bytes.is_null() || length == 0 {
                    return;
                }
                std::slice::from_raw_parts(bytes.cast::<u8>(), length)
            };
            // (a failure kept by the output: the sink says it at its next write)
            let _ = self.ivars().output.write(bytes);
        }
    }
);

impl Segments {
    fn new(output: FragmentOutput) -> Retained<Segments> {
        use objc2::AnyThread;
        let this = Segments::alloc().set_ivars(SegmentsIvars { output });
        // SAFETY: NSObject's `init`.
        unsafe { msg_send![super(this), init] }
    }
}

/// FourCCs: Core Video's pixel formats, the codecs' types, Core Audio's formats.
const fn fourcc(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}
const PIXELS_8: u32 = fourcc(b"420v");
const PIXELS_10: u32 = fourcc(b"x420");
const CODEC_H264: u32 = fourcc(b"avc1");
const CODEC_HEVC: u32 = fourcc(b"hvc1");
const AUDIO_PCM: u32 = fourcc(b"lpcm");
const AUDIO_AAC: u32 = fourcc(b"aac ");

/// AVAssetReaderStatus' and AVAssetWriterStatus' values.
const STATUS_FAILED: isize = 3;
const WRITER_COMPLETED: isize = 2;

/// How long the writer may refuse more before the export calls it stuck.
const STUCK: Duration = Duration::from_secs(10);

/// `f` in an autorelease pool, AVFoundation's exceptions made errors.
fn guarded<R>(f: impl FnOnce() -> Result<R, String>) -> Result<R, String> {
    autoreleasepool(|_| catch(f).unwrap_or_else(|e| Err(format!("AVFoundation threw {e}"))))
}

/// A Core Foundation string as an NSString (toll-free bridged).
fn ns(s: &CFString) -> &NSString {
    // SAFETY: CFString and NSString are toll-free bridged.
    unsafe { &*(s as *const CFString as *const NSString) }
}

fn dictionary(entries: &[(&NSString, &AnyObject)]) -> Retained<NSDictionary<NSString, AnyObject>> {
    let keys: Vec<&NSString> = entries.iter().map(|e| e.0).collect();
    let values: Vec<&AnyObject> = entries.iter().map(|e| e.1).collect();
    NSDictionary::from_slices(&keys, &values)
}

// ---- What it encodes ---------------------------------------------------------------------------------------------

/// One of VideoToolbox's encoders: its name, its codec.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncoderInfo {
    pub name: String,
    pub codec: u32,
}

/// VideoToolbox's video encoders (every codec), asked once per process.
fn encoder_list() -> &'static [EncoderInfo] {
    static LIST: OnceLock<Vec<EncoderInfo>> = OnceLock::new();
    LIST.get_or_init(|| {
        autoreleasepool(|_| {
            let mut list: *const c_void = std::ptr::null();
            // SAFETY: VideoToolbox's list (a +1 CFArray of CFDictionaries, toll-free NSArray / NSDictionary), read
            // and released.
            unsafe {
                if VTCopyVideoEncoderList(std::ptr::null(), &mut list) != 0 || list.is_null() {
                    return Vec::new();
                }
                let array = &*(list as *const AnyObject);
                let out = items(Some(array))
                    .iter()
                    .filter_map(|entry| {
                        let codec: Option<Retained<NSNumber>> =
                            msg_send![&**entry, objectForKey: ns(kVTVideoEncoderList_CodecType)];
                        let name: Option<Retained<NSString>> =
                            msg_send![&**entry, objectForKey: ns(kVTVideoEncoderList_EncoderName)];
                        Some(EncoderInfo { name: text(name), codec: codec?.unsignedIntValue() })
                    })
                    .collect();
                CFRelease(list);
                out
            }
        })
    })
}

/// VideoToolbox's encoders of `mime` (`video/avc`, `video/hevc`).
pub fn video_encoders(mime: &str) -> Vec<EncoderInfo> {
    let codec = match mime {
        "video/avc" => CODEC_H264,
        "video/hevc" => CODEC_HEVC,
        _ => return Vec::new(),
    };
    encoder_list().iter().filter(|e| e.codec == codec).cloned().collect()
}

/// Whether an HEVC compression session takes HEVC Main 10 (what HDR is written in), asked once per process.
fn hevc_main10() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        if video_encoders("video/hevc").is_empty() {
            return false;
        }
        autoreleasepool(|_| {
            let mut session: *mut c_void = std::ptr::null_mut();
            let profile = NSString::from_str("HEVC_Main10_AutoLevel");
            // SAFETY: a compression session of our own (no callback: never given a frame), its profile set, then
            // invalidated and released.
            unsafe {
                let made = VTCompressionSessionCreate(
                    std::ptr::null(),
                    1280,
                    720,
                    CODEC_HEVC,
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    &mut session,
                );
                if made != 0 || session.is_null() {
                    return false;
                }
                let set = VTSessionSetProperty(
                    session,
                    kVTCompressionPropertyKey_ProfileLevel,
                    &*profile as *const NSString as *const c_void,
                );
                VTCompressionSessionInvalidate(session);
                CFRelease(session);
                set == 0
            }
        })
    })
}

/// Whether AudioToolbox has an AAC encoder (`kAudioFormatProperty_Encoders` of `aac `), asked once per process.
pub fn aac_encoder() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let mut size = 0u32;
        // SAFETY: a query of the system's encoders of a format ID (a u32 specifier), the answer's size written.
        let status =
            unsafe { AudioFormatGetPropertyInfo(fourcc(b"aven"), 4, (&AUDIO_AAC as *const u32).cast(), &mut size) };
        status == 0 && size > 0
    })
}

// ---- Reading ---------------------------------------------------------------------------------------------------

/// An asset's first track of `media_type` (`AVMediaTypeVideo`, `AVMediaTypeAudio`), with the asset.
fn first_track(uri: &str, media_type: &NSString) -> Result<Option<(Retained<AnyObject>, Retained<AnyObject>)>, String> {
    let url = url_of(uri)?;
    if let Some(path) = file_path(&url)
        && !std::path::Path::new(&path).exists()
    {
        return Err(format!("no such file: {path}"));
    }
    let asset = asset_of(&url, &BTreeMap::new());
    // SAFETY: AVAsset's `tracksWithMediaType:` (loads the tracks synchronously: the export's thread, never the UI's).
    let tracks: Option<Retained<AnyObject>> = unsafe { msg_send![&*asset, tracksWithMediaType: media_type] };
    // SAFETY: an NSArray.
    let track = unsafe { items(tracks.as_deref()) }.into_iter().next();
    Ok(track.map(|t| (asset, t)))
}

/// A reader of `track` of `asset` from `from_us` on (none: from its start), its output in `settings`: the reader
/// started, and its output.
fn start_reader(
    asset: &AnyObject,
    track: &AnyObject,
    settings: &NSDictionary<NSString, AnyObject>,
    from_us: Option<i64>,
) -> Result<(Retained<AnyObject>, Retained<AnyObject>), String> {
    // SAFETY: AVAssetReader's constructor (the error autoreleased into the caller's pool), a track output of the
    // settings given, the time range (a CMTimeRange), the output added, reading started.
    unsafe {
        let mut error: *mut AnyObject = std::ptr::null_mut();
        let allocated: Allocated<AnyObject> = msg_send![class!(AVAssetReader), alloc];
        let reader: Option<Retained<AnyObject>> = msg_send![allocated, initWithAsset: asset, error: &mut error];
        let reader = reader.ok_or_else(|| describe(error.as_ref()))?;
        let output: Retained<AnyObject> = msg_send![class!(AVAssetReaderTrackOutput), assetReaderTrackOutputWithTrack: track, outputSettings: settings];
        let _: () = msg_send![&*output, setAlwaysCopiesSampleData: false];
        if let Some(from) = from_us.filter(|t| *t > 0) {
            let _: () =
                msg_send![&*reader, setTimeRange: TimeRange { start: Time::us(from), duration: Time::INFINITY }];
        }
        let can: bool = msg_send![&*reader, canAddOutput: &*output];
        if !can {
            return Err("the reader can't give the track in that format".into());
        }
        let _: () = msg_send![&*reader, addOutput: &*output];
        let started: bool = msg_send![&*reader, startReading];
        if !started {
            let error: Option<Retained<AnyObject>> = msg_send![&*reader, error];
            return Err(describe(error.as_deref()));
        }
        Ok((reader, output))
    }
}

/// The reader's next sample (a +1 CMSampleBuffer), none at its end.
fn next_sample(reader: &AnyObject, output: &AnyObject) -> Result<Option<NonNull<SampleBuffer>>, String> {
    // SAFETY: AVAssetReaderOutput's `copyNextSampleBuffer` (+1 or null), the reader's status and error.
    unsafe {
        let sample: *mut SampleBuffer = msg_send![output, copyNextSampleBuffer];
        if let Some(sample) = NonNull::new(sample) {
            return Ok(Some(sample));
        }
        let status: isize = msg_send![reader, status];
        if status == STATUS_FAILED {
            let error: Option<Retained<AnyObject>> = msg_send![reader, error];
            return Err(describe(error.as_deref()));
        }
        Ok(None)
    }
}

/// A CMSampleBuffer let go of when dropped.
struct Sample(NonNull<SampleBuffer>);

impl Drop for Sample {
    fn drop(&mut self) {
        // SAFETY: a +1 reference (`copyNextSampleBuffer`'s, or a sample buffer made for the writer).
        unsafe { CFRelease(self.0.as_ptr() as *const c_void) }
    }
}

/// A track's first format description's extensions (a CFDictionary, toll-free an NSDictionary; none without).
///
/// # Safety
/// `track` is an AVAssetTrack; the dictionary is the description's, alive while the track is.
unsafe fn format_extensions(track: &AnyObject) -> Option<*const AnyObject> {
    // SAFETY: the caller's track; its `formatDescriptions` (an NSArray of CMFormatDescriptions).
    unsafe {
        let formats: Option<Retained<AnyObject>> = msg_send![track, formatDescriptions];
        let format = items(formats.as_deref()).into_iter().next()?;
        let extensions = CMFormatDescriptionGetExtensions(&*format as *const AnyObject as *const c_void);
        (!extensions.is_null()).then_some(extensions as *const AnyObject)
    }
}

/// Whether a video track is 10 bits deep or HDR (its format description's bits a component, its transfer).
fn deep(track: &AnyObject) -> bool {
    // SAFETY: the track's format description's extensions, read as an NSDictionary while the track lives.
    unsafe {
        let Some(extensions) = format_extensions(track) else { return false };
        let bits: Option<Retained<NSNumber>> =
            msg_send![extensions, objectForKey: &*NSString::from_str("BitsPerComponent")];
        let transfer: Option<Retained<NSString>> =
            msg_send![extensions, objectForKey: ns(kCVImageBufferTransferFunctionKey)];
        let transfer = text(transfer);
        bits.is_some_and(|b| b.intValue() > 8) || transfer.contains("2084") || transfer.contains("2100_HLG")
    }
}

/// A pixel buffer's 4:2:0 planes copied into memory as a frame, turned by `m`; none for another format.
fn planes_frame(buffer: &CVPixelBuffer, m: [i32; 4]) -> Option<GpuVideoFrame> {
    let (format, full) = match CVPixelBufferGetPixelFormatType(buffer) {
        0x7834_3230 => (VideoPixelFormat::P010, false),
        0x7866_3230 => (VideoPixelFormat::P010, true),
        0x3432_3076 => (VideoPixelFormat::Nv12, false),
        0x3432_3066 => (VideoPixelFormat::Nv12, true),
        _ => return None,
    };
    let (w, h) = (CVPixelBufferGetWidth(buffer) as i32, CVPixelBufferGetHeight(buffer) as i32);
    if w <= 0 || h <= 0 {
        return None;
    }
    let mut data = Vec::new();
    let mut planes = Vec::new();
    // SAFETY: the buffer locked for reading while its two planes are copied (each `rows` rows `stride` bytes
    // apart), unlocked after.
    unsafe {
        if CVPixelBufferLockBaseAddress(buffer, CVPixelBufferLockFlags::ReadOnly) != 0 {
            return None;
        }
        for plane in 0..2 {
            let base = CVPixelBufferGetBaseAddressOfPlane(buffer, plane) as *const u8;
            let stride = CVPixelBufferGetBytesPerRowOfPlane(buffer, plane);
            let rows = CVPixelBufferGetHeightOfPlane(buffer, plane);
            if base.is_null() {
                break;
            }
            planes.push(PlaneLayout { offset: data.len(), stride });
            data.extend_from_slice(std::slice::from_raw_parts(base, stride * rows));
        }
        CVPixelBufferUnlockBaseAddress(buffer, CVPixelBufferLockFlags::ReadOnly);
    }
    if planes.len() != 2 {
        return None;
    }
    // SAFETY: a live pixel buffer's attachments.
    let color = unsafe { buffer_color(buffer, full, h) };
    let mut frame = GpuVideoFrame::from_planes(w, h, format, color, data, planes);
    let (turns, mirrored) = orientation(m);
    frame.quarter_turns = turns;
    frame.mirrored = mirrored;
    frame.display_size = turned_size(display_width(w, pixel_aspect_ratio(buffer)), h, m);
    Some(frame)
}

struct Video {
    asset: Retained<AnyObject>,
    track: Retained<AnyObject>,
    settings: Retained<NSDictionary<NSString, AnyObject>>,
    reader: Retained<AnyObject>,
    output: Retained<AnyObject>,
    hardware: bool,
    /// The track's preferred transform's quarter turns and mirror.
    matrix: [i32; 4],
    info: VideoTrackInfo,
    /// The first picture, decoded as the media was opened (its size and colours known), given first.
    primed: Option<(i64, GpuVideoFrame)>,
}

// SAFETY: AVFoundation's assets, readers and outputs may be used from any thread, one at a time (the export's).
unsafe impl Send for Video {}

impl Video {
    fn read(&mut self) -> Result<Option<(i64, GpuVideoFrame)>, String> {
        guarded(|| {
            loop {
                let Some(sample) = next_sample(&self.reader, &self.output)? else { return Ok(None) };
                let sample = Sample(sample);
                // SAFETY: the sample's presentation time and image buffer (the sample's: retained for the frame).
                let (at, image) = unsafe {
                    (
                        CMSampleBufferGetPresentationTimeStamp(sample.0.as_ptr()),
                        CMSampleBufferGetImageBuffer(sample.0.as_ptr()),
                    )
                };
                let (Some(at), Some(image)) = (at.to_us(), NonNull::new(image)) else { continue };
                let frame = if self.hardware {
                    // SAFETY: the sample's image buffer, retained for the frame.
                    gpu_frame(unsafe { CFRetained::retain(image) }, self.matrix)
                } else {
                    // SAFETY: as above, borrowed while the sample is held.
                    planes_frame(unsafe { image.as_ref() }, self.matrix)
                };
                return Ok(Some((at, frame.ok_or("a decoded picture couldn't be read")?)));
            }
        })
    }
}

impl VideoDecoder for Video {
    fn info(&self) -> &VideoTrackInfo {
        &self.info
    }

    fn seek(&mut self, time_us: i64) -> Result<(), String> {
        self.primed = None;
        let (reader, output) =
            guarded(|| start_reader(&self.asset, &self.track, &self.settings, Some(time_us.max(0))))?;
        // SAFETY: the old reader stopped.
        let _ = guarded(|| {
            let _: () = unsafe { msg_send![&*self.reader, cancelReading] };
            Ok(())
        });
        self.reader = reader;
        self.output = output;
        Ok(())
    }

    fn next_frame(&mut self) -> Result<Option<(i64, GpuVideoFrame)>, String> {
        match self.primed.take() {
            Some(p) => Ok(Some(p)),
            None => self.read(),
        }
    }
}

struct Sound {
    asset: Retained<AnyObject>,
    track: Retained<AnyObject>,
    settings: Retained<NSDictionary<NSString, AnyObject>>,
    reader: Retained<AnyObject>,
    output: Retained<AnyObject>,
    format: PcmFormat,
    duration_us: Option<i64>,
    primed: Option<(i64, Vec<f32>)>,
}

// SAFETY: as `Video`'s.
unsafe impl Send for Sound {}

impl Sound {
    fn read(&mut self) -> Result<Option<(i64, Vec<f32>)>, String> {
        guarded(|| {
            loop {
                let Some(sample) = next_sample(&self.reader, &self.output)? else { return Ok(None) };
                let sample = Sample(sample);
                // SAFETY: the sample's time, format (its stream description) and data buffer, copied out.
                unsafe {
                    let at = CMSampleBufferGetPresentationTimeStamp(sample.0.as_ptr()).to_us().unwrap_or(0);
                    let description = CMAudioFormatDescriptionGetStreamBasicDescription(
                        CMSampleBufferGetFormatDescription(sample.0.as_ptr()),
                    );
                    if let Some(d) = description.as_ref() {
                        self.format.sample_rate = (d.sample_rate.round() as u32).max(8000);
                        self.format.channels = (d.channels_per_frame as usize).clamp(1, 8);
                    }
                    let block = CMSampleBufferGetDataBuffer(sample.0.as_ptr());
                    if block.is_null() {
                        continue;
                    }
                    let length = CMBlockBufferGetDataLength(block);
                    let mut bytes = vec![0u8; length];
                    if CMBlockBufferCopyDataBytes(block, 0, length, bytes.as_mut_ptr().cast()) != 0 {
                        return Err("a decoded sound couldn't be read".into());
                    }
                    let samples: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
                    if !samples.is_empty() {
                        return Ok(Some((at, samples)));
                    }
                }
            }
        })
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
        let (reader, output) =
            guarded(|| start_reader(&self.asset, &self.track, &self.settings, Some(time_us.max(0))))?;
        // SAFETY: the old reader stopped.
        let _ = guarded(|| {
            let _: () = unsafe { msg_send![&*self.reader, cancelReading] };
            Ok(())
        });
        self.reader = reader;
        self.output = output;
        Ok(())
    }

    fn next_samples(&mut self) -> Result<Option<(i64, Vec<f32>)>, String> {
        match self.primed.take() {
            Some(p) => Ok(Some(p)),
            None => self.read(),
        }
    }
}

/// AVFoundation's side of exports, set as the platform starts.
pub struct MacExport;

impl ExportPlatform for MacExport {
    fn open_video(&self, uri: &str, hardware_frames: bool) -> Result<Option<Box<dyn VideoDecoder>>, String> {
        let opened = guarded(|| {
            // SAFETY: a constant of AVFoundation's.
            let Some((asset, track)) = first_track(uri, unsafe { AVMediaTypeVideo })? else { return Ok(None) };
            let ten_bit = deep(&track);
            let pixels = NSNumber::new_u32(if ten_bit { PIXELS_10 } else { PIXELS_8 });
            let yes = NSNumber::new_bool(true);
            let surface = NSDictionary::<NSString, AnyObject>::new();
            // SAFETY: Core Video's constants.
            let settings = unsafe {
                if hardware_frames {
                    dictionary(&[
                        (ns(kCVPixelBufferPixelFormatTypeKey), &pixels),
                        (ns(kCVPixelBufferMetalCompatibilityKey), &yes),
                        (ns(kCVPixelBufferIOSurfacePropertiesKey), &surface),
                    ])
                } else {
                    dictionary(&[(ns(kCVPixelBufferPixelFormatTypeKey), &pixels)])
                }
            };
            // SAFETY: AVAssetTrack's and AVAsset's getters (a CGAffineTransform, a float, a CMTime).
            let (transform, rate, duration): (CGAffineTransform, f32, Time) = unsafe {
                (
                    msg_send![&*track, preferredTransform],
                    msg_send![&*track, nominalFrameRate],
                    msg_send![&*asset, duration],
                )
            };
            let (reader, output) = start_reader(&asset, &track, &settings, None)?;
            let info = VideoTrackInfo {
                display_size: (0, 0),
                duration_us: duration.to_us().filter(|d| *d > 0),
                frame_rate: (rate > 0.0).then_some(rate),
                color: kompoz_video::VideoColor::BT709,
                mime: track_mime(&track).unwrap_or_else(|| "video/unknown".into()),
            };
            Ok(Some(Video {
                asset,
                track,
                settings,
                reader,
                output,
                hardware: hardware_frames,
                matrix: quarter_turns(&transform),
                info,
                primed: None,
            }))
        })?;
        let Some(mut video) = opened else { return Ok(None) };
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
        let opened = guarded(|| {
            // SAFETY: a constant of AVFoundation's.
            let Some((asset, track)) = first_track(uri, unsafe { AVMediaTypeAudio })? else { return Ok(None) };
            let (pcm, yes, no, bits) = (
                NSNumber::new_u32(AUDIO_PCM),
                NSNumber::new_bool(true),
                NSNumber::new_bool(false),
                NSNumber::new_u32(32),
            );
            // SAFETY: AVFoundation's constants.
            let settings = unsafe {
                dictionary(&[
                    (AVFormatIDKey, &pcm),
                    (AVLinearPCMIsFloatKey, &yes),
                    (AVLinearPCMBitDepthKey, &bits),
                    (AVLinearPCMIsNonInterleaved, &no),
                    (AVLinearPCMIsBigEndianKey, &no),
                ])
            };
            // SAFETY: AVAsset's duration (a CMTime).
            let duration: Time = unsafe { msg_send![&*asset, duration] };
            let (reader, output) = start_reader(&asset, &track, &settings, None)?;
            Ok(Some(Sound {
                asset,
                track,
                settings,
                reader,
                output,
                format: PcmFormat { sample_rate: 48_000, channels: 2 },
                duration_us: duration.to_us().filter(|d| *d > 0),
                primed: None,
            }))
        })?;
        let Some(mut sound) = opened else { return Ok(None) };
        // (its first buffer decoded now: the format the decoder gives is known from the start)
        sound.primed = sound.read()?;
        Ok(Some(Box::new(sound)))
    }

    fn can_encode(&self, mime: &str, hdr: bool) -> bool {
        match (mime, hdr) {
            ("audio/mp4a-latm", _) => aac_encoder(),
            ("video/hevc", true) => hevc_main10(),
            ("video/avc", false) | ("video/hevc", false) => !video_encoders(mime).is_empty(),
            _ => false,
        }
    }

    fn create_sink(&self, settings: &SinkSettings) -> Result<Box<dyn MediaSink>, String> {
        Ok(Box::new(guarded(|| Sink::new(settings))?))
    }
}

// ---- Writing ---------------------------------------------------------------------------------------------------

/// Bits a second for `v` where it says none (Media3's default: about 0.1 bits a pixel, more for HDR's 10 bits).
fn video_bitrate(v: &VideoEncoding) -> i32 {
    let pixels = v.width as f32 * v.height as f32 * v.frame_rate;
    v.bitrate.unwrap_or((pixels * if v.hdr.is_some() { 0.14 } else { 0.1 }) as i32).max(500_000)
}

/// HDR10's mastering display and light levels as Core Video's attachments take them (SEI's layout, big-endian:
/// green, blue, red and white in 0.00002 steps, luminances in 0.0001 cd/m²; MaxCLL and MaxFALL).
fn hdr_attachments(m: &HdrMetadata) -> (Vec<u8>, Vec<u8>) {
    let c = |v: f32| ((v / 0.000_02).round().clamp(0.0, 65_535.0) as u16).to_be_bytes();
    let mut mastering = Vec::with_capacity(24);
    for (x, y) in [m.green, m.blue, m.red, m.white] {
        mastering.extend_from_slice(&c(x));
        mastering.extend_from_slice(&c(y));
    }
    mastering.extend_from_slice(&((m.max_mastering_luminance * 10_000.0).round().max(0.0) as u32).to_be_bytes());
    mastering.extend_from_slice(&((m.min_mastering_luminance * 10_000.0).round().max(0.0) as u32).to_be_bytes());
    let n = |v: f32| (v.round().clamp(0.0, 65_535.0) as u16).to_be_bytes();
    let mut light = Vec::with_capacity(4);
    light.extend_from_slice(&n(m.max_content_light_level));
    light.extend_from_slice(&n(m.max_frame_average_light_level));
    (mastering, light)
}

/// The transform a player shows a picture turned `degrees` clockwise with.
fn rotation(degrees: i32) -> CGAffineTransform {
    let (a, b, c, d) = match degrees.rem_euclid(360) {
        90 => (0.0, 1.0, -1.0, 0.0),
        180 => (-1.0, 0.0, 0.0, -1.0),
        270 => (0.0, -1.0, 1.0, 0.0),
        _ => (1.0, 0.0, 0.0, 1.0),
    };
    CGAffineTransform { a, b, c, d, tx: 0.0, ty: 0.0 }
}

struct Sink {
    /// The MP4 (or QuickTime) file written; none: fragments, handed to the export's fragment output.
    path: Option<String>,
    /// (stage 20) The fragment output and the writer's delegate handing it the segments (the writer holds its
    /// delegate weakly: kept here).
    fragments: Option<(FragmentOutput, Retained<Segments>)>,
    writer: Retained<AnyObject>,
    video: Option<(Retained<AnyObject>, Retained<AnyObject>, VideoEncoding)>,
    audio: Option<(Retained<AnyObject>, AudioEncoding)>,
    /// The audio's format description (a +1 CMAudioFormatDescription).
    audio_format: *const c_void,
    layout: Option<YuvLayout>,
    /// HDR10's attachments for each picture.
    hdr: Option<(CFRetained<CFData>, CFRetained<CFData>)>,
    video_done: bool,
    audio_done: bool,
    video_frames: i64,
    last_us: i64,
    last_video_us: i64,
    video_encoder: Option<String>,
    /// Pictures and sound made but not yet taken: AVAssetWriter interleaves the two, so one input may take nothing
    /// until the other has been given more (the export writes them one after the other on one thread, and waiting
    /// on one input would wait forever).
    pending_video: VecDeque<(CFRetained<CVPixelBuffer>, i64)>,
    pending_audio: VecDeque<(Sample, i64)>,
}

/// How much one input may hold back before the writer waits for it (more means the writer is stuck, not
/// interleaving: the export never gives one stream a second ahead of the other).
const PENDING_US: i64 = 1_000_000;

// SAFETY: AVFoundation's writer and inputs may be used from any thread, one at a time (the export's); the format
// description is an immutable CoreMedia object.
unsafe impl Send for Sink {}

impl Drop for Sink {
    fn drop(&mut self) {
        if !self.audio_format.is_null() {
            // SAFETY: the +1 description made in `new`.
            unsafe { CFRelease(self.audio_format) }
        }
    }
}

impl Sink {
    fn new(settings: &SinkSettings) -> Result<Sink, String> {
        // SAFETY: AVAssetWriter's constructors (the error autoreleased) and (fragments) its segment output's
        // properties, its inputs (output settings dictionaries of AVFoundation's keys), the pixel buffer adaptor,
        // writing started at time 0.
        unsafe {
            let (writer, path, fragments) = match &settings.output {
                SinkOutput::Mp4(given) => {
                    let path = std::path::absolute(given).unwrap_or_else(|_| given.clone().into());
                    // (the writer refuses a file that is there)
                    let _ = std::fs::remove_file(&path);
                    let mov = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("mov"));
                    let url = url_of(&path.display().to_string())?;
                    let mut error: *mut AnyObject = std::ptr::null_mut();
                    let file_type = if mov { AVFileTypeQuickTimeMovie } else { AVFileTypeMPEG4 };
                    let allocated: Allocated<AnyObject> = msg_send![class!(AVAssetWriter), alloc];
                    let writer: Option<Retained<AnyObject>> =
                        msg_send![allocated, initWithURL: &*url, fileType: file_type, error: &mut error];
                    let writer =
                        writer.ok_or_else(|| format!("{given} can't be written: {}", describe(error.as_ref())))?;
                    (writer, Some(path.display().to_string()), None)
                }
                // (stage 20) AVAssetWriter's segment output (macOS 11): the initialization segment, then a segment
                // each preferred interval (from a key frame), handed to its delegate as they are made. Apple's HLS
                // profile (fMP4 of one or more tracks, as HLS and CMAF players read it).
                SinkOutput::FragmentedMp4 { output, fragment_duration_us } => {
                    let profile = av_constant(c"AVFileTypeProfileMPEG4AppleHLS");
                    let (Some(content_type), Some(profile)) = (mpeg4_content_type(), profile) else {
                        return Err("fragmented MP4 exports need macOS 11 or later (AVAssetWriter's segments)".into());
                    };
                    let allocated: Allocated<AnyObject> = msg_send![class!(AVAssetWriter), alloc];
                    let writer: Option<Retained<AnyObject>> = msg_send![allocated, initWithContentType: &*content_type];
                    let writer = writer.ok_or("AVAssetWriter makes no fragmented MP4 here")?;
                    let _: () = msg_send![&*writer, setOutputFileTypeProfile: profile];
                    let _: () = msg_send![&*writer, setPreferredOutputSegmentInterval: Time::us(*fragment_duration_us)];
                    let _: () = msg_send![&*writer, setInitialSegmentStartTime: Time::ZERO];
                    let segments = Segments::new(output.clone());
                    let _: () = msg_send![&*writer, setDelegate: &*segments];
                    (writer, None, Some((output.clone(), segments)))
                }
            };
            let mut video = None;
            let mut layout = None;
            let mut hdr = None;
            let mut video_encoder = None;
            if let Some(v) = &settings.video {
                let ten_bit = v.hdr.is_some();
                let hevc = v.mime == "video/hevc";
                let codec = NSString::from_str(if hevc { "hvc1" } else { "avc1" });
                let profile = NSString::from_str(match (hevc, ten_bit) {
                    (true, true) => "HEVC_Main10_AutoLevel",
                    (true, false) => "HEVC_Main_AutoLevel",
                    _ => "H264_High_AutoLevel",
                });
                let bitrate = NSNumber::new_i32(video_bitrate(v));
                // (a key frame each second; fragments: each fragment duration, where segments start)
                let interval_us = settings.output.key_frame_interval_us().unwrap_or(1_000_000);
                let frames = (v.frame_rate as f64 * interval_us as f64 / 1e6).round() as i32;
                let key_interval = NSNumber::new_i32(frames.max(1));
                let key_duration = NSNumber::new_f64(interval_us as f64 / 1e6);
                let rate = NSNumber::new_i32((v.frame_rate.round() as i32).max(1));
                let compression = dictionary(&[
                    (AVVideoAverageBitRateKey, &bitrate),
                    (AVVideoProfileLevelKey, &profile),
                    (AVVideoMaxKeyFrameIntervalKey, &key_interval),
                    (AVVideoMaxKeyFrameIntervalDurationKey, &key_duration),
                    (AVVideoExpectedSourceFrameRateKey, &rate),
                ]);
                let (primaries, transfer, matrix) = match &v.hdr {
                    Some((t, _)) => (
                        "ITU_R_2020",
                        if *t == ColorTransfer::Pq { "SMPTE_ST_2084_PQ" } else { "ITU_R_2100_HLG" },
                        "ITU_R_2020",
                    ),
                    None => ("ITU_R_709_2", "ITU_R_709_2", "ITU_R_709_2"),
                };
                let (primaries, transfer, matrix) =
                    (NSString::from_str(primaries), NSString::from_str(transfer), NSString::from_str(matrix));
                let colors = dictionary(&[
                    (AVVideoColorPrimariesKey, &primaries),
                    (AVVideoTransferFunctionKey, &transfer),
                    (AVVideoYCbCrMatrixKey, &matrix),
                ]);
                let (width, height) = (NSNumber::new_i32(v.width), NSNumber::new_i32(v.height));
                let output = dictionary(&[
                    (AVVideoCodecKey, &codec),
                    (AVVideoWidthKey, &width),
                    (AVVideoHeightKey, &height),
                    (AVVideoCompressionPropertiesKey, &compression),
                    (AVVideoColorPropertiesKey, &colors),
                ]);
                let input: Retained<AnyObject> = msg_send![
                    class!(AVAssetWriterInput),
                    assetWriterInputWithMediaType: AVMediaTypeVideo,
                    outputSettings: &*output
                ];
                let _: () = msg_send![&*input, setExpectsMediaDataInRealTime: false];
                if settings.orientation_degrees.rem_euclid(360) != 0 {
                    let _: () = msg_send![&*input, setTransform: rotation(settings.orientation_degrees)];
                }
                let can: bool = msg_send![&*writer, canAddInput: &*input];
                if !can {
                    return Err(format!("the writer takes no {} of these settings", v.mime));
                }
                let _: () = msg_send![&*writer, addInput: &*input];
                let pixels = NSNumber::new_u32(if ten_bit { PIXELS_10 } else { PIXELS_8 });
                let surface = NSDictionary::<NSString, AnyObject>::new();
                let attributes = dictionary(&[
                    (ns(kCVPixelBufferPixelFormatTypeKey), &pixels),
                    (ns(kCVPixelBufferWidthKey), &width),
                    (ns(kCVPixelBufferHeightKey), &height),
                    (ns(kCVPixelBufferIOSurfacePropertiesKey), &surface),
                ]);
                let adaptor: Retained<AnyObject> = msg_send![
                    class!(AVAssetWriterInputPixelBufferAdaptor),
                    assetWriterInputPixelBufferAdaptorWithAssetWriterInput: &*input,
                    sourcePixelBufferAttributes: &*attributes
                ];
                if let Some((_, Some(m))) = &v.hdr {
                    let (mastering, light) = hdr_attachments(m);
                    hdr = Some((CFData::from_bytes(&mastering), CFData::from_bytes(&light)));
                }
                video_encoder = video_encoders(&v.mime).first().map(|e| e.name.clone());
                layout = Some(YuvLayout::packed(v.width, v.height, ten_bit));
                video = Some((input, adaptor, v.clone()));
            }
            let mut audio = None;
            let mut audio_format: *const c_void = std::ptr::null();
            if let Some(a) = &settings.audio {
                let channels = a.channels.clamp(1, 2);
                let (aac, rate, count, bitrate) = (
                    NSNumber::new_u32(AUDIO_AAC),
                    NSNumber::new_f64(a.sample_rate as f64),
                    NSNumber::new_u32(channels as u32),
                    NSNumber::new_i32(a.bitrate),
                );
                let output = dictionary(&[
                    (AVFormatIDKey, &aac),
                    (AVSampleRateKey, &rate),
                    (AVNumberOfChannelsKey, &count),
                    (AVEncoderBitRateKey, &bitrate),
                ]);
                let input: Retained<AnyObject> = msg_send![
                    class!(AVAssetWriterInput),
                    assetWriterInputWithMediaType: AVMediaTypeAudio,
                    outputSettings: &*output
                ];
                let _: () = msg_send![&*input, setExpectsMediaDataInRealTime: false];
                let can: bool = msg_send![&*writer, canAddInput: &*input];
                if !can {
                    return Err("the writer takes no AAC of these settings".into());
                }
                let _: () = msg_send![&*writer, addInput: &*input];
                // (what is handed to it: interleaved 32-bit floats)
                let description = StreamDescription {
                    sample_rate: a.sample_rate as f64,
                    format_id: AUDIO_PCM,
                    // kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked
                    format_flags: 1 | 8,
                    bytes_per_packet: 4 * channels as u32,
                    frames_per_packet: 1,
                    bytes_per_frame: 4 * channels as u32,
                    channels_per_frame: channels as u32,
                    bits_per_channel: 32,
                    reserved: 0,
                };
                let made = CMAudioFormatDescriptionCreate(
                    std::ptr::null(),
                    &description,
                    0,
                    std::ptr::null(),
                    0,
                    std::ptr::null(),
                    std::ptr::null(),
                    &mut audio_format,
                );
                if made != 0 || audio_format.is_null() {
                    return Err(format!("no sound format description ({made})"));
                }
                audio = Some((input, AudioEncoding { channels, ..a.clone() }));
            }
            let sink = Sink {
                path,
                fragments,
                writer,
                video,
                audio,
                audio_format,
                layout,
                hdr,
                video_done: false,
                audio_done: false,
                video_frames: 0,
                last_us: 0,
                last_video_us: 0,
                video_encoder,
                pending_video: VecDeque::new(),
                pending_audio: VecDeque::new(),
            };
            let started: bool = msg_send![&*sink.writer, startWriting];
            if !started {
                let error: Option<Retained<AnyObject>> = msg_send![&*sink.writer, error];
                return Err(format!("the writer couldn't start: {}", describe(error.as_deref())));
            }
            let _: () = msg_send![&*sink.writer, startSessionAtSourceTime: Time::ZERO];
            media_log(|| format!("export: {}: video encoder {:?}", settings.output.describe(), sink.video_encoder));
            Ok(sink)
        }
    }

    /// The writer's error, if it failed.
    fn failed(&self) -> Option<String> {
        // SAFETY: AVAssetWriter's `status` and `error`.
        unsafe {
            let status: isize = msg_send![&*self.writer, status];
            if status != STATUS_FAILED {
                return None;
            }
            let error: Option<Retained<AnyObject>> = msg_send![&*self.writer, error];
            Some(format!("the writer failed: {}", describe(error.as_deref())))
        }
    }

    /// Whether `input` takes more now.
    fn ready(input: &AnyObject) -> bool {
        // SAFETY: AVAssetWriterInput's `isReadyForMoreMediaData`.
        unsafe { msg_send![input, isReadyForMoreMediaData] }
    }

    /// What is pending given to the inputs that take it; true if anything was.
    fn feed(&mut self) -> Result<bool, String> {
        let mut fed = false;
        if let Some((input, adaptor, _)) = &self.video {
            while !self.pending_video.is_empty() && Self::ready(input) {
                let (buffer, time_us) = self.pending_video.pop_front().expect("a pending picture");
                // SAFETY: a pixel buffer of the adaptor's pool appended at its time.
                let appended: bool = unsafe {
                    msg_send![&**adaptor, appendPixelBuffer: &*buffer, withPresentationTime: Time::us(time_us)]
                };
                if !appended {
                    return Err(self.failed().unwrap_or_else(|| "the writer refused a picture".into()));
                }
                fed = true;
            }
        }
        if let Some((input, _)) = &self.audio {
            while !self.pending_audio.is_empty() && Self::ready(input) {
                let (sample, _) = self.pending_audio.pop_front().expect("pending sound");
                // SAFETY: a ready sample buffer of the input's format.
                let appended: bool = unsafe { msg_send![&**input, appendSampleBuffer: sample.0.as_ptr()] };
                if !appended {
                    return Err(self.failed().unwrap_or_else(|| "the writer refused sound".into()));
                }
                fed = true;
            }
        }
        Ok(fed)
    }

    /// The span of the times one input holds back.
    fn held_us(mut times: impl DoubleEndedIterator<Item = i64>) -> i64 {
        match (times.next(), times.next_back()) {
            (Some(first), Some(last)) => last - first,
            _ => 0,
        }
    }

    /// The pictures' input marked finished: no more pictures come, and the writer stops waiting for them to
    /// interleave the sound with.
    fn end_pictures(&mut self) {
        if let Some((input, _, _)) = &self.video
            && !self.video_done
        {
            // SAFETY: AVAssetWriterInput's `markAsFinished`.
            let _: () = unsafe { msg_send![&**input, markAsFinished] };
            self.video_done = true;
        }
    }

    /// What is pending fed; while an input holds back more than [`PENDING_US`], fed again until it holds less. Sound
    /// well past the last picture, no picture pending, means the pictures ended (the export writes the rest of the
    /// sound after them).
    fn drain(&mut self) -> Result<(), String> {
        let mut since = Instant::now();
        loop {
            if self.feed()? {
                since = Instant::now();
            }
            if self.video.is_some()
                && !self.video_done
                && self.pending_video.is_empty()
                && self.pending_audio.back().is_some_and(|(_, t)| *t > self.last_video_us + 500_000)
            {
                self.end_pictures();
                continue;
            }
            let video_held = Self::held_us(self.pending_video.iter().map(|p| p.1));
            let audio_held = Self::held_us(self.pending_audio.iter().map(|p| p.1));
            if video_held <= PENDING_US && audio_held <= PENDING_US {
                return Ok(());
            }
            if let Some(e) = self.failed() {
                return Err(e);
            }
            if since.elapsed() > STUCK {
                return Err(format!(
                    "the writer took no {} for {} s",
                    if video_held > PENDING_US { "picture" } else { "sound" },
                    STUCK.as_secs()
                ));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Everything pending given to the writer, each input marked finished once it has all of its own (the other
    /// then takes the rest of its).
    fn flush(&mut self) -> Result<(), String> {
        let mut since = Instant::now();
        loop {
            if self.feed()? {
                since = Instant::now();
            }
            if self.pending_video.is_empty() {
                self.end_pictures();
            }
            if self.pending_audio.is_empty()
                && !self.audio_done
                && let Some((input, _)) = &self.audio
            {
                // SAFETY: AVAssetWriterInput's `markAsFinished`.
                let _: () = unsafe { msg_send![&**input, markAsFinished] };
                self.audio_done = true;
            }
            if self.pending_video.is_empty() && self.pending_audio.is_empty() {
                return Ok(());
            }
            if let Some(e) = self.failed() {
                return Err(e);
            }
            if since.elapsed() > STUCK {
                return Err(format!(
                    "the writer took no {} for {} s",
                    if self.pending_video.is_empty() { "sound" } else { "picture" },
                    STUCK.as_secs()
                ));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn write_picture(&mut self, yuv: &[u8], time_us: i64) -> Result<(), String> {
        let Some(layout) = self.layout else { return Ok(()) };
        if self.video_done {
            return Err("a picture after the pictures were finished".into());
        }
        if yuv.len() < layout.len() {
            return Err(format!("a picture of {} bytes where {} were expected", yuv.len(), layout.len()));
        }
        let Some((_, adaptor, _)) = &self.video else { return Ok(()) };
        // SAFETY: the adaptor's pool (made as writing started) gives a +1 pixel buffer, written while locked (its
        // two planes, row by row at their own strides), its HDR10 attachments set, queued for the writer.
        unsafe {
            let pool: *mut PixelBufferPool = msg_send![&**adaptor, pixelBufferPool];
            if pool.is_null() {
                return Err(self.failed().unwrap_or_else(|| "the writer has no pixel buffers".into()));
            }
            let mut buffer: *mut CVPixelBuffer = std::ptr::null_mut();
            if CVPixelBufferPoolCreatePixelBuffer(std::ptr::null(), pool, &mut buffer) != 0 {
                return Err("no pixel buffer for a picture".into());
            }
            let buffer = CFRetained::from_raw(NonNull::new(buffer).ok_or("no pixel buffer for a picture")?);
            if CVPixelBufferLockBaseAddress(&buffer, CVPixelBufferLockFlags::empty()) != 0 {
                return Err("a pixel buffer couldn't be locked".into());
            }
            let row = layout.width as usize * if layout.ten_bit { 2 } else { 1 };
            let chroma_start = layout.stride * layout.slice_height;
            for (plane, (first, rows)) in
                [(0usize, layout.height as usize), (chroma_start, (layout.height as usize).div_ceil(2))]
                    .into_iter()
                    .enumerate()
            {
                let base = CVPixelBufferGetBaseAddressOfPlane(&buffer, plane) as *mut u8;
                let stride = CVPixelBufferGetBytesPerRowOfPlane(&buffer, plane);
                let rows = rows.min(CVPixelBufferGetHeightOfPlane(&buffer, plane));
                if base.is_null() || stride < row {
                    continue;
                }
                for y in 0..rows {
                    let from = first + y * layout.stride;
                    std::ptr::copy_nonoverlapping(yuv[from..from + row].as_ptr(), base.add(y * stride), row);
                }
            }
            CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags::empty());
            if let Some((mastering, light)) = &self.hdr {
                buffer.set_attachment(
                    kCVImageBufferMasteringDisplayColorVolumeKey,
                    mastering,
                    CVAttachmentMode::ShouldPropagate,
                );
                buffer.set_attachment(kCVImageBufferContentLightLevelInfoKey, light, CVAttachmentMode::ShouldPropagate);
            }
            self.pending_video.push_back((buffer, time_us));
        }
        self.video_frames += 1;
        self.last_video_us = self.last_video_us.max(time_us);
        self.last_us = self.last_us.max(time_us);
        self.drain()
    }

    fn write_sound(&mut self, samples: &[f32], time_us: i64) -> Result<(), String> {
        let Some(channels) = self.audio.as_ref().map(|a| a.1.channels.max(1)) else { return Ok(()) };
        let frames = samples.len() / channels;
        if frames == 0 {
            return Ok(());
        }
        let bytes = frames * channels * 4;
        // SAFETY: a block buffer of CoreMedia's own memory, the samples copied in; a sample buffer of it in the
        // format description made in `new` (+1, released once the writer took it).
        unsafe {
            let mut block: *mut c_void = std::ptr::null_mut();
            let made = CMBlockBufferCreateWithMemoryBlock(
                std::ptr::null(),
                std::ptr::null_mut(),
                bytes,
                std::ptr::null(),
                std::ptr::null(),
                0,
                bytes,
                // kCMBlockBufferAssureMemoryNowFlag
                1,
                &mut block,
            );
            if made != 0 || block.is_null() {
                return Err(format!("no block buffer for sound ({made})"));
            }
            let copied = CMBlockBufferReplaceDataBytes(samples.as_ptr().cast(), block, 0, bytes);
            let mut sample: *mut SampleBuffer = std::ptr::null_mut();
            let made = if copied == 0 {
                CMAudioSampleBufferCreateReadyWithPacketDescriptions(
                    std::ptr::null(),
                    block,
                    self.audio_format,
                    frames as isize,
                    Time::us(time_us),
                    std::ptr::null(),
                    &mut sample,
                )
            } else {
                copied
            };
            CFRelease(block);
            let Some(sample) = NonNull::new(sample).filter(|_| made == 0) else {
                return Err(format!("no sample buffer for sound ({made})"));
            };
            self.pending_audio.push_back((Sample(sample), time_us));
        }
        self.last_us = self.last_us.max(time_us);
        self.drain()
    }

    /// (stage 20) The fragment output's failure (the app's stream refusing a segment the delegate handed it).
    fn stream_failure(&self) -> Result<(), String> {
        match self.fragments.as_ref().and_then(|(output, _)| output.failure()) {
            Some(why) => Err(why),
            None => Ok(()),
        }
    }

    fn finish_writing(&mut self) -> Result<(), String> {
        self.flush()?;
        let done: Arc<(Mutex<bool>, Condvar)> = Arc::default();
        let signal = done.clone();
        let block = RcBlock::new(move || {
            let (lock, ready) = &*signal;
            *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
            ready.notify_all();
        });
        // SAFETY: the inputs marked finished (`flush`), the writer finished (its block called once on AVFoundation's
        // queue).
        unsafe {
            let _: () = msg_send![&*self.writer, finishWritingWithCompletionHandler: &*block];
        }
        let (lock, ready) = &*done;
        let mut finished = lock.lock().unwrap_or_else(|e| e.into_inner());
        let deadline = Instant::now() + Duration::from_secs(60);
        while !*finished {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err("the writer didn't finish the file in 60 s".into());
            }
            finished = ready.wait_timeout(finished, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        drop(finished);
        // SAFETY: AVAssetWriter's `status`.
        let status: isize = unsafe { msg_send![&*self.writer, status] };
        if status != WRITER_COMPLETED {
            return Err(self.failed().unwrap_or_else(|| format!("the writer ended in status {status}")));
        }
        Ok(())
    }
}

impl MediaSink for Sink {
    fn video_layout(&self) -> Option<YuvLayout> {
        self.layout
    }

    fn write_video(&mut self, yuv: &[u8], time_us: i64) -> Result<(), String> {
        self.stream_failure()?;
        guarded(|| self.write_picture(yuv, time_us))
    }

    fn write_audio(&mut self, samples: &[f32], time_us: i64) -> Result<(), String> {
        self.stream_failure()?;
        guarded(|| self.write_sound(samples, time_us))
    }

    fn finish(mut self: Box<Self>) -> Result<SinkResult, String> {
        guarded(|| self.finish_writing())?;
        // (fragments: the segments all handed over by now — the writer finishes after its delegate has them —, the
        // rest sent, the bytes counted)
        let file_size = match (&self.path, &self.fragments) {
            (_, Some((output, _))) => output.finish()? as i64,
            (Some(path), None) => std::fs::metadata(path).map_or(0, |m| m.len() as i64),
            (None, None) => 0,
        };
        Ok(SinkResult {
            file_size,
            video_encoder_name: self
                .video
                .as_ref()
                .map(|_| self.video_encoder.clone().unwrap_or_else(|| "VideoToolbox".into())),
            audio_encoder_name: self.audio.as_ref().map(|_| "AudioToolbox AAC".to_string()),
            video_frames: self.video_frames,
            duration_us: self.last_us,
        })
    }

    fn abandon(self: Box<Self>) {
        let path = self.path.clone();
        let _ = guarded(|| {
            // SAFETY: AVAssetWriter's `cancelWriting`.
            let _: () = unsafe { msg_send![&*self.writer, cancelWriting] };
            Ok(())
        });
        drop(self);
        // (fragments: the transformer abandons their output)
        if let Some(path) = path {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The exports set as the platform starts (the transformer's thread decodes and encodes; nothing on the UI thread).
pub(crate) fn install() {
    kompoz_media_engine::export::set_export_platform(Some(Arc::new(MacExport)));
}
