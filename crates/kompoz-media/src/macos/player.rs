//! The media player's engine on macOS (kompoz-media-engine's `PlaybackEngine`): AVFoundation's AVQueuePlayer, one
//! per session — Nucleus's macOS engine (`nucleus_mediaplayer_macos.m`) in Rust, through objc2 and declarations of
//! our own (AVFoundation's classes are reached by name, CoreMedia's times are C structs declared here).
//!
//! Each session has a serial dispatch queue of its own: every AVFoundation call, every report and every frame runs
//! on it. Key-value observing (the item's status, the player's time control status and current item), the
//! notifications (the end, a failure, an error log entry, a media selection changed) and seek completions arrive on
//! whatever thread AVFoundation picks and only hop onto the queue; the legible and metadata outputs deliver on the
//! queue itself. `release` runs synchronously on the queue and marks the session released there, so nothing is
//! reported once it returns.
//!
//! AVFoundation changes its players' and items' states on the main thread (their status, the time control status,
//! the current item; seek completions come there too): nothing loads unless the main thread's run loop runs. An
//! app's does (AppKit's loop); the headless platform's loop runs it while it waits, and a program of its own (a test)
//! runs it with kompoz-platform-sys's `macos::sys::run_main_loop` — the main queue never served, an item stays "unknown"
//! for ever, its status read on any thread included.
//!
//! Frames: an AVPlayerItemVideoOutput gives Metal-compatible pixel buffers in the decoder's own format (4:2:0
//! YCbCr at 8 or 10 bits — x420, 420v and their full-range kin — or BGRA), polled by the queue every 4 ms while
//! something may change (50 ms once a paused player has been idle a second); each new one is handed to the session's
//! [`VideoOutput`] under its lock as the GPU's (stage 17 V7): its IOSurface, sampled where it is by the renderer
//! (Metal textures over its planes), with its color attachments (matrix, transfer, primaries, chroma location, HDR10's
//! mastering display and light levels) and turned as the video track's preferred transform says; the pixel buffer
//! retained until the renderer is done with it — never copied, HDR kept (as Nucleus hands its IOSurface to Metal).
//!
//! Playlists go on gaplessly where AVFoundation can: the next item is queued in the same AVQueuePlayer (its own
//! outputs made as it is queued) and played on without a gap, reported as an item transition.
//!
//! Headers: an asset's `AVURLAssetHTTPHeaderFieldsKey` option (and `AVURLAssetHTTPUserAgentKey` from macOS 13)
//! sends them with every request AVFoundation makes for it, the segments and keys of an HLS stream too — where
//! Nucleus runs a loopback proxy (its JVM has no way into AVFoundation's options), the system's own way here keeps
//! the requests AVFoundation's (its connection reuse, its HTTP/2, its proxies) and needs no server of ours.
//!
//! Audio: an audio mix of ours on a file's item ([`super::tap`]: Nucleus's tap, on each of its audio tracks)
//! runs the effects (the loudness, the equalizer, the output level) and watches the silences as the audio is played:
//! AVFoundation hands the tap its audio just in time, so no silence is known ahead to jump over — when `skipSilence`
//! is on (AVFoundation has no such setting), the queue's tick plays the silence going on 4× faster until a sound is
//! seen (and jumps over one known ahead by a seek of its own, not reported). An HLS stream's item takes no audio mix
//! (AVFoundation applies one to file-based assets only): no effects there.
//!
//! (stage 18) KompozR's own video decoders (kompoz-media-engine's `software_video`; [`super::software_choice`] says
//! where): a file AVFoundation doesn't open (Matroska / WebM, Ogg, IVF) plays in KompozR's own engine, the picture
//! alone; an MP4 or QuickTime file whose picture VideoToolbox doesn't decode (VP8; VP9 and AV1 without the Mac's
//! hardware decoder or beyond its profiles), or whose picture the app wants decoded by KompozR
//! (`ExtensionRendererMode.PREFER`), is played by AVPlayer as it is — sound, clock, seeks, tracks, the end —, its
//! video track turned off in the item and the video output taken away, while KompozR's demuxer reads the file's
//! video samples (a file, or HTTP by ranges) and its decoder shows them on the session's output as the item's
//! timebase reaches them. KompozR's demuxer rather than AVAssetReader: it reads by ranges over HTTP too (an
//! AVAssetReader wants a local asset), it seeks (a reader can't: it would be made again for each seek), and it is the
//! one tested on every host with the streams FFmpeg makes.
//!
//! The only `unsafe` code of the engine is here, each block saying why it holds.

#![allow(unsafe_code)]

use super::software_choice;
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained, DispatchTime};
use kompoz_media_engine::ExtensionRendererMode;
use kompoz_media_engine::audio::{AudioEffects, SKIP_FAST_RATE, SilenceSkipper};
use kompoz_media_engine::engine::{
    EngineConfig, FrameDecoder, MediaInfo, PlaybackEngine, PlaybackSession, SessionErrorKind, SessionListener,
    UnavailableEngine, VideoFrame, VideoOutput, display_width, set_media_http_client, set_playback_engine_factory,
};
use kompoz_media_engine::software_video::CodedSource as _;
use kompoz_media_engine::software_video::{
    PresentationClock, PresenterEvent, SoftwareEngine, SoftwareVideo, SoftwareVideoDecoder, VideoCodec,
    demux::VideoDemuxer, sound::SoundCodec,
};
use kompoz_media_engine::{
    ChromaSiting, ColorRange, ColorTransfer, GpuVideoFrame, HdrMetadata, VideoBuffer, VideoColor, VideoPixelFormat,
};
use kompoz_media_engine::{EqualizerBand, ID3_SCHEME, MediaTrack, PlaybackStats, SeekMode, TimedMetadata, TrackType};
use kompoz_platform_sys::macos::exception::catch;
use objc2::encode::{Encode, Encoding, RefEncode};
use objc2::rc::{Allocated, Retained, autoreleasepool};
use objc2::runtime::{AnyObject, Bool, NSObject};
use objc2::{AnyThread, DefinedClass, Message, class, define_class, msg_send, sel};
use objc2_core_foundation::{CFRetained, CFString};
use objc2_core_video::{
    CVColorPrimariesGetIntegerCodePointForString, CVPixelBuffer, CVPixelBufferGetHeight,
    CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidth, CVTransferFunctionGetIntegerCodePointForString,
    CVYCbCrMatrixGetIntegerCodePointForString, kCVImageBufferChromaLocationTopFieldKey,
    kCVImageBufferColorPrimariesKey, kCVImageBufferContentLightLevelInfoKey,
    kCVImageBufferMasteringDisplayColorVolumeKey, kCVImageBufferPixelAspectRatioHorizontalSpacingKey,
    kCVImageBufferPixelAspectRatioKey, kCVImageBufferPixelAspectRatioVerticalSpacingKey,
    kCVImageBufferTransferFunctionKey, kCVImageBufferYCbCrMatrixKey, kCVPixelBufferIOSurfacePropertiesKey,
    kCVPixelBufferMetalCompatibilityKey, kCVPixelBufferPixelFormatTypeKey,
};
use objc2_foundation::{NSDictionary, NSNumber, NSOperatingSystemVersion, NSProcessInfo, NSSize, NSString};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::ops::RangeInclusive;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

// ---- CoreMedia's times -----------------------------------------------------------------------------------------

/// `CMTime` (CoreMedia's, an anonymous struct: its type encoding's name is `?`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CMTime {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}

// SAFETY: the C struct's layout and encoding (`{?=qiIq}`).
unsafe impl Encode for CMTime {
    const ENCODING: Encoding = Encoding::Struct("?", &[i64::ENCODING, i32::ENCODING, u32::ENCODING, i64::ENCODING]);
}
// SAFETY: as above.
unsafe impl RefEncode for CMTime {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}

const TIME_VALID: u32 = 1;
/// The positive and negative infinities and the indefinite time: not a number of seconds.
const TIME_NOT_NUMERIC: u32 = 4 | 8 | 16;
const TIME_INDEFINITE: u32 = 16;

impl CMTime {
    const ZERO: CMTime = CMTime { value: 0, timescale: 1, flags: TIME_VALID, epoch: 0 };
    pub(super) const INVALID: CMTime = CMTime { value: 0, timescale: 0, flags: 0, epoch: 0 };

    fn from_ms(ms: i64) -> CMTime {
        CMTime { value: ms, timescale: 1000, flags: TIME_VALID, epoch: 0 }
    }

    pub(super) fn numeric(self) -> bool {
        self.flags & (TIME_VALID | TIME_NOT_NUMERIC) == TIME_VALID && self.timescale > 0
    }

    fn indefinite(self) -> bool {
        self.flags & TIME_VALID != 0 && self.flags & TIME_INDEFINITE != 0
    }

    /// In milliseconds, rounded toward zero; 0 when not a number.
    fn ms_down(self) -> i64 {
        if !self.numeric() {
            return 0;
        }
        (self.value as i128 * 1000 / self.timescale as i128) as i64
    }

    /// In milliseconds, rounded away from zero (the frame containing that millisecond is the frame starting there);
    /// -1 when not a number.
    fn ms_up(self) -> i64 {
        if !self.numeric() {
            return -1;
        }
        let n = self.value as i128 * 1000;
        let d = self.timescale as i128;
        let q = n / d;
        (if n % d != 0 { q + n.signum() } else { q }) as i64
    }

    pub(super) fn seconds(self) -> f64 {
        if self.numeric() { self.value as f64 / self.timescale as f64 } else { f64::NAN }
    }
}

/// `CMTimeRange` (anonymous too).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub(super) struct CMTimeRange {
    pub(super) start: CMTime,
    pub(super) duration: CMTime,
}

// SAFETY: the C struct's layout and encoding.
unsafe impl Encode for CMTimeRange {
    const ENCODING: Encoding = Encoding::Struct("?", &[CMTime::ENCODING, CMTime::ENCODING]);
}
// SAFETY: as above.
unsafe impl RefEncode for CMTimeRange {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}

impl CMTimeRange {
    fn end_seconds(&self) -> f64 {
        self.start.seconds() + self.duration.seconds()
    }
}

/// `CGAffineTransform` (CGFloat is a double on every 64-bit Mac).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct CGAffineTransform {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    tx: f64,
    ty: f64,
}

// SAFETY: the C struct's layout and encoding (`{CGAffineTransform=dddddd}`).
unsafe impl Encode for CGAffineTransform {
    const ENCODING: Encoding = Encoding::Struct("CGAffineTransform", &[f64::ENCODING; 6]);
}
// SAFETY: as above.
unsafe impl RefEncode for CGAffineTransform {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}

/// `AVSampleCursorSyncInfo` (anonymous: three BOOLs).
#[repr(C)]
#[allow(dead_code)] // (the C struct's fields: only the first is asked)
#[derive(Clone, Copy, Debug)]
struct SyncInfo {
    full_sync: Bool,
    partial_sync: Bool,
    droppable: Bool,
}

// SAFETY: the C struct's layout and encoding.
unsafe impl Encode for SyncInfo {
    const ENCODING: Encoding = Encoding::Struct("?", &[Bool::ENCODING, Bool::ENCODING, Bool::ENCODING]);
}

/// `AudioStreamBasicDescription` (what is read of a track's audio format).
#[repr(C)]
#[allow(dead_code)] // (the C struct's fields, read through a pointer CoreMedia gives)
pub(super) struct AudioStreamBasicDescription {
    pub(super) sample_rate: f64,
    pub(super) format_id: u32,
    pub(super) format_flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    pub(super) channels_per_frame: u32,
    pub(super) bits_per_channel: u32,
    reserved: u32,
}

/// `CGImage`, opaque (what `copyCGImageAtTime:…` returns).
#[repr(C)]
struct CGImage {
    _opaque: [u8; 0],
}

// SAFETY: a pointer to it is CoreGraphics' `CGImageRef` (`^{CGImage=}`).
unsafe impl RefEncode for CGImage {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGImage", &[]));
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMAudioFormatDescriptionGetStreamBasicDescription(desc: *const c_void) -> *const AudioStreamBasicDescription;
    fn CMFormatDescriptionGetMediaSubType(desc: *const c_void) -> u32;
}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMTimebaseGetTime(timebase: *const c_void) -> CMTime;
    fn CMTimebaseGetRate(timebase: *const c_void) -> f64;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRetain(object: *const c_void) -> *const c_void;
    fn CFRelease(object: *const c_void);
}

// (VideoToolbox's answer since macOS 10.13)
#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" {
    fn VTIsHardwareDecodeSupported(codec_type: u32) -> u8;
}

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioFormatGetPropertyInfo(property: u32, specifier_size: u32, specifier: *const c_void, size: *mut u32) -> i32;
}

/// (stage 18) Whether AudioToolbox has a decoder of `codec` (`kAudioFormatProperty_Decoders` of its format ID; no
/// Vorbis decoder is Apple's), asked once per codec.
fn system_sound(codec: SoundCodec) -> bool {
    static FOUND: std::sync::OnceLock<[bool; 5]> = std::sync::OnceLock::new();
    let index = match codec {
        SoundCodec::Opus => 0,
        SoundCodec::Vorbis => 1,
        SoundCodec::Flac => 2,
        SoundCodec::Mpeg { layer: 3 } => 3,
        SoundCodec::Mpeg { .. } => 4,
        SoundCodec::Pcm(_) => return true,
    };
    let found = FOUND.get_or_init(|| {
        [*b"opus", *b"vorb", *b"flac", *b".mp3", *b".mp2"].map(|id| {
            let format = u32::from_be_bytes(id);
            let mut size = 0u32;
            // SAFETY: a query of the system's decoders of a format ID (a u32 specifier), the answer's size written.
            let status = unsafe {
                AudioFormatGetPropertyInfo(u32::from_be_bytes(*b"avdc"), 4, (&format as *const u32).cast(), &mut size)
            };
            status == 0 && size > 0
        })
    });
    found[index]
}

/// (stage 18) Whether VideoToolbox decodes `codec` in the Mac's hardware (its only VP9 and AV1 decoders).
fn vt_hardware(codec: VideoCodec) -> bool {
    let code = match codec {
        VideoCodec::Av1 => u32::from_be_bytes(*b"av01"),
        VideoCodec::Vp9 => u32::from_be_bytes(*b"vp09"),
        VideoCodec::Vp8 | VideoCodec::Theora => return false,
    };
    // SAFETY: a query of the system's decoders by codec type.
    unsafe { VTIsHardwareDecodeSupported(code) != 0 }
}

/// (stage 18) An item's timebase, the clock KompozR's decoder shows its picture against: CoreMedia's C calls,
/// answered on any thread.
struct ItemClock(*const c_void);

// SAFETY: a retained CMTimebase, read only through CMTimebaseGetTime / GetRate (thread-safe), released once.
unsafe impl Send for ItemClock {}
// SAFETY: as above.
unsafe impl Sync for ItemClock {}

impl ItemClock {
    /// The item's timebase, retained (none before the item has one).
    fn of(item: &AnyObject) -> Option<ItemClock> {
        // SAFETY: AVPlayerItem's `timebase` (a CMTimebaseRef, nullable, owned by the item): retained here.
        unsafe {
            let timebase: *const c_void = msg_send![item, timebase];
            (!timebase.is_null()).then(|| ItemClock(CFRetain(timebase)))
        }
    }
}

impl Drop for ItemClock {
    fn drop(&mut self) {
        // SAFETY: the retain taken in `of`.
        unsafe { CFRelease(self.0) }
    }
}

impl PresentationClock for ItemClock {
    fn now_us(&self) -> Option<i64> {
        // SAFETY: the timebase retained by `of`.
        let t = unsafe { CMTimebaseGetTime(self.0) };
        t.numeric().then(|| (t.value as i128 * 1_000_000 / t.timescale as i128) as i64)
    }

    fn rate(&self) -> f64 {
        // SAFETY: as above.
        unsafe { CMTimebaseGetRate(self.0) }
    }
}

#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {
    fn CACurrentMediaTime() -> f64;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGImageGetWidth(image: *mut CGImage) -> usize;
    fn CGImageGetHeight(image: *mut CGImage) -> usize;
    fn CGImageRelease(image: *mut CGImage);
    fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
    fn CGColorSpaceRelease(space: *mut c_void);
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: *mut c_void,
        bitmap_info: u32,
    ) -> *mut c_void;
    fn CGContextDrawImage(context: *mut c_void, rect: CGRect, image: *mut CGImage);
    fn CGContextRelease(context: *mut c_void);
}

/// `kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big`: R, G, B, A bytes in memory.
const RGBA_BITMAP: u32 = 1 | (4 << 12);

// AVFoundation's constants, each there since macOS 10.12 at the latest (the oldest system Rust builds for).
#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeVideo: &'static NSString;
    static AVLayerVideoGravityResize: &'static NSString;
    static AVAssetImageGeneratorApertureModeCleanAperture: &'static NSString;
    static AVMediaTypeAudio: &'static NSString;
    static AVMediaCharacteristicAudible: &'static NSString;
    static AVMediaCharacteristicLegible: &'static NSString;
    static AVPlayerItemDidPlayToEndTimeNotification: &'static NSString;
    static AVPlayerItemFailedToPlayToEndTimeNotification: &'static NSString;
    static AVPlayerItemFailedToPlayToEndTimeErrorKey: &'static NSString;
    static AVPlayerItemNewErrorLogEntryNotification: &'static NSString;
    static AVURLAssetPreferPreciseDurationAndTimingKey: &'static NSString;
    static AVAudioTimePitchAlgorithmSpectral: &'static NSString;
    static AVAudioTimePitchAlgorithmVarispeed: &'static NSString;
    static AVMetadataExtraAttributeInfoKey: &'static NSString;
    static AVPlayerWaitingWithNoItemToPlayReason: &'static NSString;
}

/// Constants newer than the oldest system Rust builds for, by their values (a symbol missing from an older
/// AVFoundation would keep the program from starting there).
const MEDIA_SELECTION_CHANGED: &str = "AVPlayerItemMediaSelectionDidChangeNotification";
const HTTP_HEADER_FIELDS_KEY: &str = "AVURLAssetHTTPHeaderFieldsKey";
const HTTP_USER_AGENT_KEY: &str = "AVURLAssetHTTPUserAgentKey";

// AVPlayerItemStatus, AVPlayerTimeControlStatus, AVPlayerActionAtItemEnd.
const ITEM_READY: isize = 1;
const ITEM_FAILED: isize = 2;
const WAITING_TO_PLAY: isize = 1;
const AT_END_ADVANCE: isize = 0;
const AT_END_PAUSE: isize = 1;
const AT_END_NONE: isize = 2;
/// NSKeyValueObservingOptionInitial.
const KVO_INITIAL: usize = 4;

/// How often a session looks for a new frame (well under a 60 fps frame), and once a paused session has had
/// nothing to do for `ACTIVE_S`.
const TICK_NS: i64 = 4_000_000;
const IDLE_TICK_NS: i64 = 50_000_000;
const ACTIVE_S: f64 = 1.0;
const STATS_INTERVAL_S: f64 = 0.1;
/// How long after a seek (the app's, or one over a silence) has landed no silence is jumped over nor played fast:
/// what the tap saw before it lands, and the end of a silence a jump keeps, play out first. (Until it has landed,
/// nothing: the position AVPlayer tells is the target, held while it seeks — 0.5 s on a busy machine.)
const SKIP_SETTLE_S: f64 = 0.3;
/// How many samples a key-frame search walks each way (a longer GOP seeks exactly).
const KEY_FRAME_SEARCH: usize = 1000;

// The KVO contexts: which registration a change is for.
static STATUS_CONTEXT: u8 = 0;
static CONTROL_CONTEXT: u8 = 0;
static CURRENT_ITEM_CONTEXT: u8 = 0;

fn kvo_context(of: &'static u8) -> *mut c_void {
    of as *const u8 as *mut c_void
}

pub(super) fn media_log(what: impl FnOnce() -> String) {
    if std::env::var_os("KOMPOZ_MEDIA_TRACE").is_some_and(|v| v == "1") {
        kompoz_platform_sys::system::log(&format!("kompoz: media: {}", what()));
    }
}

// ---- Small Objective-C helpers ---------------------------------------------------------------------------------

/// The objects of an NSArray (none for nil).
///
/// # Safety
/// `array` is nil or an NSArray.
unsafe fn items(array: Option<&AnyObject>) -> Vec<Retained<AnyObject>> {
    let Some(array) = array else { return Vec::new() };
    // SAFETY: NSArray's `count` and `objectAtIndex:` within it.
    unsafe {
        let n: usize = msg_send![array, count];
        (0..n).map(|i| msg_send![array, objectAtIndex: i]).collect()
    }
}

/// An NSString's text (empty for nil).
fn text(s: Option<Retained<NSString>>) -> String {
    s.map(|s| s.to_string()).unwrap_or_default()
}

/// Whether `object` answers `selector` (a method newer than the oldest system).
fn answers(object: &AnyObject, selector: objc2::runtime::Sel) -> bool {
    // SAFETY: NSObject's `respondsToSelector:`.
    unsafe { msg_send![object, respondsToSelector: selector] }
}

/// An asset track's language: its BCP 47 tag, else its ISO 639-2 code.
fn track_language(track: &AnyObject) -> String {
    // SAFETY: AVAssetTrack's `extendedLanguageTag` and `languageCode` (nullable NSStrings).
    unsafe {
        let tag = text(msg_send![track, extendedLanguageTag]);
        if tag.is_empty() { text(msg_send![track, languageCode]) } else { tag }
    }
}

/// The MIME type (Android's names) of a codec's FourCC: a format description's media subtype, a selection option's.
fn fourcc_mime(code: u32) -> Option<String> {
    let bytes = code.to_be_bytes();
    let text = std::str::from_utf8(&bytes).ok()?;
    kompoz_media_engine::codec_mime::of_codec(text).map(str::to_string)
}

/// The codec's MIME type of an AVAssetTrack (its first format description's media subtype).
fn track_mime(track: &AnyObject) -> Option<String> {
    // SAFETY: AVAssetTrack's `formatDescriptions` (an NSArray of CMFormatDescriptions), its first one's subtype.
    unsafe {
        let formats: Option<Retained<AnyObject>> = msg_send![track, formatDescriptions];
        let format = items(formats.as_deref()).into_iter().next()?;
        fourcc_mime(CMFormatDescriptionGetMediaSubType(&*format as *const AnyObject as *const c_void))
    }
}

/// The codec's MIME type of an AVMediaSelectionOption (its first `mediaSubTypes`, NSNumbers of FourCCs).
fn option_mime(option: &AnyObject) -> Option<String> {
    // SAFETY: AVMediaSelectionOption's `mediaSubTypes`, an NSArray of NSNumbers.
    unsafe {
        let types: Option<Retained<AnyObject>> = msg_send![option, mediaSubTypes];
        let first = items(types.as_deref()).into_iter().next()?;
        let code: u32 = msg_send![&*first, unsignedIntValue];
        fourcc_mime(code)
    }
}

/// The codec's MIME type of an AVAssetVariant's pictures (its video attributes' `codecTypes`, macOS 12).
fn variant_mime(variant: &AnyObject) -> Option<String> {
    // SAFETY: AVAssetVariant's `videoAttributes` and their `codecTypes` (NSNumbers of CMVideoCodecTypes), asked
    // where the system has them.
    unsafe {
        let attributes: Option<Retained<AnyObject>> = msg_send![variant, videoAttributes];
        let attributes = attributes?;
        if !answers(&attributes, sel!(codecTypes)) {
            return None;
        }
        let types: Option<Retained<AnyObject>> = msg_send![&*attributes, codecTypes];
        let first = items(types.as_deref()).into_iter().next()?;
        let code: u32 = msg_send![&*first, unsignedIntValue];
        fourcc_mime(code)
    }
}

/// (stage 18) The codec of an AVAssetTrack when it is one KompozR decodes (its first format description's subtype).
fn track_codec(track: &AnyObject) -> Option<VideoCodec> {
    // SAFETY: AVAssetTrack's `formatDescriptions` (an NSArray of CMFormatDescriptions), its first one's subtype.
    unsafe {
        let formats: Option<Retained<AnyObject>> = msg_send![track, formatDescriptions];
        let format = items(formats.as_deref()).into_iter().next()?;
        let code = CMFormatDescriptionGetMediaSubType(&*format as *const AnyObject as *const c_void);
        VideoCodec::of_fourcc(&code.to_be_bytes())
    }
}

/// (stage 18) KompozR's decoder handed from its opening thread to the queue.
struct HandedVideo(Option<Arc<SoftwareVideo>>);

fn lock_software(m: &Mutex<Option<Arc<SoftwareVideo>>>) -> MutexGuard<'_, Option<Arc<SoftwareVideo>>> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn ptr_of(object: &AnyObject) -> usize {
    object as *const AnyObject as usize
}

/// The URL `uri` names: a path, or anything with a scheme; why not when it can't be one.
fn url_of(uri: &str) -> Result<Retained<AnyObject>, String> {
    let s = NSString::from_str(uri);
    // SAFETY: NSURL's constructors, each given a string (nil back when it isn't a URL).
    let url: Option<Retained<AnyObject>> = unsafe {
        if uri.starts_with('/') {
            msg_send![class!(NSURL), fileURLWithPath: &*s]
        } else {
            msg_send![class!(NSURL), URLWithString: &*s]
        }
    };
    url.ok_or_else(|| format!("Not a URL or a path: {uri}"))
}

/// A file URL's path, when the URL is one.
fn file_path(url: &AnyObject) -> Option<String> {
    // SAFETY: NSURL's `isFileURL` and `path`.
    unsafe {
        let is_file: bool = msg_send![url, isFileURL];
        if !is_file {
            return None;
        }
        let path: Option<Retained<NSString>> = msg_send![url, path];
        path.map(|p| p.to_string())
    }
}

/// The asset of `url`, exact in its timing, `headers` sent with each of its requests.
fn asset_of(url: &AnyObject, headers: &BTreeMap<String, String>) -> Retained<AnyObject> {
    let precise = NSNumber::new_bool(true);
    let mut header_fields = None;
    let mut agent = None;
    if !headers.is_empty() {
        let names: Vec<Retained<NSString>> = headers.keys().map(|k| NSString::from_str(k)).collect();
        let fields: Vec<Retained<NSString>> = headers.values().map(|v| NSString::from_str(v)).collect();
        let name_refs: Vec<&NSString> = names.iter().map(|n| &**n).collect();
        let field_refs: Vec<&NSString> = fields.iter().map(|f| &**f).collect();
        header_fields = Some(NSDictionary::<NSString, NSString>::from_slices(&name_refs, &field_refs));
        let at_least_13 = NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(NSOperatingSystemVersion {
            majorVersion: 13,
            minorVersion: 0,
            patchVersion: 0,
        });
        if at_least_13 {
            agent =
                headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("user-agent")).map(|(_, v)| NSString::from_str(v));
        }
    }
    let (fields_key, agent_key) = (NSString::from_str(HTTP_HEADER_FIELDS_KEY), NSString::from_str(HTTP_USER_AGENT_KEY));
    // SAFETY: a constant of AVFoundation's.
    let mut keys: Vec<&NSString> = vec![unsafe { AVURLAssetPreferPreciseDurationAndTimingKey }];
    let mut values: Vec<&AnyObject> = vec![&precise];
    if let Some(fields) = &header_fields {
        keys.push(&fields_key);
        values.push(fields);
    }
    if let Some(agent) = &agent {
        keys.push(&agent_key);
        values.push(agent);
    }
    let options = NSDictionary::<NSString, AnyObject>::from_slices(&keys, &values);
    // SAFETY: AVURLAsset's constructor, a URL and an options dictionary.
    unsafe { msg_send![class!(AVURLAsset), URLAssetWithURL: url, options: &*options] }
}

/// The MIME type of a URL's extension.
fn mime_for(url: &AnyObject) -> Option<String> {
    // SAFETY: NSURL's `pathExtension`.
    let ext = text(unsafe { msg_send![url, pathExtension] }).to_ascii_lowercase();
    let known = match ext.as_str() {
        "mp4" | "m4v" => Some("video/mp4"),
        "mov" | "qt" => Some("video/quicktime"),
        "m4a" => Some("audio/mp4"),
        "mp3" => Some("audio/mpeg"),
        "aac" => Some("audio/aac"),
        "wav" => Some("audio/vnd.wave"),
        "aif" | "aiff" => Some("audio/aiff"),
        "flac" => Some("audio/flac"),
        "m3u8" => Some("application/vnd.apple.mpegurl"),
        "ts" => Some("video/mp2t"),
        "3gp" => Some("video/3gpp"),
        "mkv" => Some("video/x-matroska"),
        "webm" => Some("video/webm"),
        _ => None,
    };
    if let Some(mime) = known {
        return Some(mime.into());
    }
    if ext.is_empty() {
        return None;
    }
    // UniformTypeIdentifiers' answer (macOS 11, where its class is there).
    let class = objc2::runtime::AnyClass::get(c"UTType")?;
    // SAFETY: UTType's `typeWithFilenameExtension:` and `preferredMIMEType`, both nullable.
    unsafe {
        let ty: Option<Retained<AnyObject>> = msg_send![class, typeWithFilenameExtension: &*NSString::from_str(&ext)];
        let mime: Option<Retained<NSString>> = msg_send![&*ty?, preferredMIMEType];
        mime.map(|m| m.to_string())
    }
}

// ---- Errors ----------------------------------------------------------------------------------------------------

/// The kind of an NSError (Nucleus's `classify`): its own domain and code, then its underlying errors'.
fn classify(error: Option<&AnyObject>) -> SessionErrorKind {
    let mut next = error.map(|e| e.retain());
    while let Some(e) = next {
        // SAFETY: NSError's `domain` and `code`.
        let (domain, code): (String, isize) = unsafe { (text(msg_send![&*e, domain]), msg_send![&*e, code]) };
        match domain.as_str() {
            "NSURLErrorDomain" => {
                return match code {
                    // The server answered (a 404 is "file does not exist" here) or the URL is unusable.
                    -1100 | -1011 | -1002 | -1000 | -1102 | -1008 | -1013 | -1101 => SessionErrorKind::Source,
                    _ => SessionErrorKind::Network,
                };
            }
            "AVFoundationErrorDomain" => match code {
                // Not recognized, failed to parse (twice), no data, unavailable, not authorized, invalid source.
                -11828 | -11829 | -11853 | -11805 | -11863 | -11835 | -11822 => return SessionErrorKind::Source,
                // Decode failed, no decoder, decoder unavailable, format unsupported, undecodable data.
                -11821 | -11833 | -11839 | -11864 | -11855 => return SessionErrorKind::Codec,
                _ => {}
            },
            // CoreMedia's HTTP statuses (-12938 is a 404 under an NSURL error).
            "NSOSStatusErrorDomain" | "CoreMediaErrorDomain" if (-12949..=-12930).contains(&code) => {
                return SessionErrorKind::Source;
            }
            _ => {}
        }
        next = underlying(&e);
    }
    SessionErrorKind::Unknown
}

fn underlying(error: &AnyObject) -> Option<Retained<AnyObject>> {
    // SAFETY: NSError's `userInfo` (a dictionary) and its NSUnderlyingErrorKey's value ("NSUnderlyingError").
    unsafe {
        let info: Option<Retained<AnyObject>> = msg_send![error, userInfo];
        let key = NSString::from_str("NSUnderlyingError");
        let under: Option<Retained<AnyObject>> = msg_send![&*info?, objectForKey: &*key];
        under
    }
}

/// An error and its underlying ones, as text.
fn describe(error: Option<&AnyObject>) -> String {
    let mut out = Vec::new();
    let mut next = error.map(|e| e.retain());
    while let Some(e) = next {
        // SAFETY: NSError's `domain`, `code` and `localizedDescription`.
        let (domain, code, description): (String, isize, String) =
            unsafe { (text(msg_send![&*e, domain]), msg_send![&*e, code], text(msg_send![&*e, localizedDescription])) };
        out.push(format!("{domain} {code}: {description}"));
        next = underlying(&e);
    }
    if out.is_empty() { "AVFoundation failed with no error".into() } else { out.join(" / ") }
}

// ---- Pictures --------------------------------------------------------------------------------------------------

/// A track's preferred transform reduced to its quarter turns and mirrors: `[a, b, c, d]` with displayed = M stored
/// (centred coordinates, y down), M = [[a, c], [b, d]]; the identity when it is something else.
fn quarter_turns(t: &CGAffineTransform) -> [i32; 4] {
    let sign = |v: f64| -> i32 {
        if v > 0.5 {
            1
        } else if v < -0.5 {
            -1
        } else {
            0
        }
    };
    let m = [sign(t.a), sign(t.b), sign(t.c), sign(t.d)];
    if (m[0] * m[3] - m[1] * m[2]).abs() == 1 { m } else { [1, 0, 0, 1] }
}

/// The displayed size of a `width` × `height` picture turned by `m`.
fn turned_size(width: i32, height: i32, m: [i32; 4]) -> (i32, i32) {
    if m[0] == 0 { (height, width) } else { (width, height) }
}

/// The variant of `item` playing: the one whose peak bitrate is the access log's last event's indicated bitrate
/// (the variant's BANDWIDTH), none for a media without variants or before the log has an event.
fn playing_variant(item: &Item) -> Option<usize> {
    if item.variants.is_empty() {
        return None;
    }
    // SAFETY: AVPlayerItem's access log, its events and their indicated bitrate; the variants' peak bitrate.
    unsafe {
        let log: Option<Retained<AnyObject>> = msg_send![&*item.item, accessLog];
        let events: Option<Retained<AnyObject>> = msg_send![&*log?, events];
        let last = items(events.as_deref()).pop()?;
        let indicated: f64 = msg_send![&*last, indicatedBitrate];
        if indicated <= 0.0 {
            return None;
        }
        item.variants.iter().position(|v| {
            let peak: f64 = msg_send![&**v, peakBitRate];
            (peak - indicated).abs() < 1.0
        })
    }
}

/// How many times as wide as high a pixel buffer's pixels are shown: its pixel aspect ratio attachment (the
/// decoder's, from the stream's), 1 where it has none.
fn pixel_aspect_ratio(buffer: &CVPixelBuffer) -> f32 {
    // SAFETY: the buffer's attachment (a +1 CFDictionary, toll-free an NSDictionary, released by the CFRetained), its
    // two spacings read as NSNumbers (CFNumbers) under keys that are CFStrings (NSStrings).
    unsafe {
        let Some(value) = buffer.attachment(kCVImageBufferPixelAspectRatioKey, std::ptr::null_mut()) else {
            return 1.0;
        };
        let dictionary = &*value as *const _ as *const AnyObject;
        let spacing = |key: &CFString| -> f64 {
            let number: *mut AnyObject =
                msg_send![dictionary, objectForKey: key as *const CFString as *const AnyObject];
            if number.is_null() { 0.0 } else { msg_send![number, doubleValue] }
        };
        let (h, v) = (
            spacing(kCVImageBufferPixelAspectRatioHorizontalSpacingKey),
            spacing(kCVImageBufferPixelAspectRatioVerticalSpacingKey),
        );
        if h > 0.0 && v > 0.0 { (h / v) as f32 } else { 1.0 }
    }
}

/// A preferred transform's quarter turns and mirror (`[a, b, c, d]` of [`quarter_turns`]) as a frame's: quarter
/// turns clockwise, and mirrored left to right before turning.
fn orientation(m: [i32; 4]) -> (i32, bool) {
    match m {
        [0, 1, -1, 0] => (1, false),
        [-1, 0, 0, -1] => (2, false),
        [0, -1, 1, 0] => (3, false),
        [-1, 0, 0, 1] => (0, true),
        [0, -1, -1, 0] => (1, true),
        [1, 0, 0, -1] => (2, true),
        [0, 1, 1, 0] => (3, true),
        _ => (0, false),
    }
}

/// A pixel buffer held for a frame (let go of when the frame is: given back to AVFoundation's pool).
struct HeldPixelBuffer(#[allow(dead_code)] CFRetained<CVPixelBuffer>);

// SAFETY: CVPixelBuffers are CoreFoundation objects, retained and released atomically from any thread; nothing of it
// is changed through this.
unsafe impl Send for HeldPixelBuffer {}

unsafe extern "C" {
    /// CoreVideo's: the IOSurface backing a pixel buffer (not retained: the buffer's), null if it has none.
    fn CVPixelBufferGetIOSurface(buffer: *const CVPixelBuffer) -> *mut c_void;
}

/// What a pixel buffer's color attachments say (CoreVideo's strings to H.273's code points; the chroma location;
/// HDR10's SEI-format mastering display and light levels), `full` its format's range.
///
/// # Safety
/// `buffer` is a live pixel buffer.
unsafe fn buffer_color(buffer: &CVPixelBuffer, full: bool, height: i32) -> VideoColor {
    // SAFETY: the caller's buffer; attachments copied (+1, released) and read as the types CoreVideo documents.
    unsafe {
        let string = |key: &CFString| -> Option<CFRetained<CFString>> {
            let v = buffer.attachment(key, std::ptr::null_mut())?;
            v.downcast::<CFString>().ok()
        };
        let code = |key: &CFString, f: unsafe extern "C-unwind" fn(Option<&CFString>) -> i32| -> u8 {
            string(key).map_or(2, |s| f(Some(&s)).clamp(0, 255) as u8)
        };
        let primaries = code(kCVImageBufferColorPrimariesKey, CVColorPrimariesGetIntegerCodePointForString);
        let transfer = code(kCVImageBufferTransferFunctionKey, CVTransferFunctionGetIntegerCodePointForString);
        let matrix = code(kCVImageBufferYCbCrMatrixKey, CVYCbCrMatrixGetIntegerCodePointForString);
        let mut color = VideoColor::from_h273(primaries, transfer, matrix, full, height);
        // (stage 17 V9) Apple Log (kCVImageBufferTransferFunction_AppleLog, no H.273 code point): log footage.
        if string(kCVImageBufferTransferFunctionKey).is_some_and(|t| {
            kompoz_media_engine::LogCurve::detect(t.to_string().as_bytes())
                == Some(kompoz_media_engine::LogCurve::AppleLog)
        }) {
            color.transfer = ColorTransfer::Log(kompoz_media_engine::LogCurve::AppleLog);
        }
        if let Some(location) = string(kCVImageBufferChromaLocationTopFieldKey) {
            color.chroma_siting = match location.to_string().as_str() {
                "Center" => ChromaSiting::CENTER,
                "TopLeft" => ChromaSiting::TOP_LEFT,
                "Top" => ChromaSiting { horizontal_center: true, vertical_top: true },
                _ => ChromaSiting::LEFT,
            };
        }
        let data = |key: &CFString| -> Option<Vec<u8>> {
            let v = buffer.attachment(key, std::ptr::null_mut())?;
            let d = v.downcast::<objc2_core_foundation::CFData>().ok()?;
            Some(d.to_vec())
        };
        let be16 = |b: &[u8], i: usize| u16::from_be_bytes([b[i], b[i + 1]]);
        let be32 = |b: &[u8], i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let mastering = data(kCVImageBufferMasteringDisplayColorVolumeKey).filter(|d| d.len() >= 24);
        let light = data(kCVImageBufferContentLightLevelInfoKey).filter(|d| d.len() >= 4);
        if mastering.is_some() || light.is_some() {
            let mut hdr = HdrMetadata::default();
            if let Some(m) = &mastering {
                // (SEI's order: green, blue, red, then the white point, in 0.00002 steps; luminances in 0.0001.)
                let xy = |i: usize| (be16(m, i) as f32 * 0.00002, be16(m, i + 2) as f32 * 0.00002);
                hdr.green = xy(0);
                hdr.blue = xy(4);
                hdr.red = xy(8);
                hdr.white = xy(12);
                hdr.max_mastering_luminance = be32(m, 16) as f32 * 0.0001;
                hdr.min_mastering_luminance = be32(m, 20) as f32 * 0.0001;
            }
            if let Some(l) = &light {
                hdr.max_content_light_level = be16(l, 0) as f32;
                hdr.max_frame_average_light_level = be16(l, 2) as f32;
            }
            color.hdr = Some(hdr);
        }
        color
    }
}

/// A pixel buffer as a frame for the GPU: its IOSurface in its own format, its colors, turned as `m` says; none for a
/// format the renderer doesn't sample or a buffer without an IOSurface.
fn gpu_frame(buffer: CFRetained<CVPixelBuffer>, m: [i32; 4]) -> Option<GpuVideoFrame> {
    // ('x420', 'xf20': 10 bits in two planes, video and full range; '420v', '420f': 8 bits; 'BGRA'.)
    let (format, full) = match CVPixelBufferGetPixelFormatType(&buffer) {
        0x7834_3230 => (VideoPixelFormat::P010, false),
        0x7866_3230 => (VideoPixelFormat::P010, true),
        0x3432_3076 => (VideoPixelFormat::Nv12, false),
        0x3432_3066 => (VideoPixelFormat::Nv12, true),
        0x4247_5241 => (VideoPixelFormat::Bgra8, true),
        _ => return None,
    };
    let (w, h) = (CVPixelBufferGetWidth(&buffer) as i32, CVPixelBufferGetHeight(&buffer) as i32);
    // SAFETY: the buffer is alive (held below with the frame); its surface is its own, valid while it is.
    let surface = unsafe { CVPixelBufferGetIOSurface(&*buffer) };
    if surface.is_null() || w <= 0 || h <= 0 {
        return None;
    }
    // SAFETY: as above.
    let mut color = unsafe { buffer_color(&buffer, full, h) };
    if format == VideoPixelFormat::Bgra8 {
        color = VideoColor { range: ColorRange::Full, transfer: ColorTransfer::Sdr, ..color };
    }
    let held = HeldPixelBuffer(buffer);
    let par = pixel_aspect_ratio(&held.0);
    let mut frame = GpuVideoFrame::new(
        w,
        h,
        format,
        color,
        VideoBuffer::IoSurface { surface: kompoz_media_engine::NativeHandle(surface as usize) },
        Some(Box::new(move || drop(held))),
    );
    let (turns, mirrored) = orientation(m);
    frame.quarter_turns = turns;
    frame.mirrored = mirrored;
    // (its pixels' shape — an anamorphic picture's are wider than high: AVFoundation hands it as stored — then turned)
    frame.display_size = turned_size(display_width(w, par), h, m);
    Some(frame)
}

// ---- The observer ----------------------------------------------------------------------------------------------

/// What the observer reaches its session by.
pub struct ObserverIvars {
    shared: Weak<Shared>,
}

/// An object handed to AVFoundation across threads (AVFoundation's objects may be used from any thread; what is
/// handed over is only touched on the session's queue).
struct Handed(Option<Retained<AnyObject>>);
// SAFETY: as above.
unsafe impl Send for Handed {}

define_class!(
    // SAFETY: NSObject's subclassing rules are kept: nothing of NSObject's is overridden but KVO's
    // `observeValueForKeyPath:…`, which calls nothing of super's (it observes only what it registered for); its
    // methods hop onto the session's queue (the output delegates' are called there already).
    #[unsafe(super(NSObject))]
    #[name = "KompozMediaObserver"]
    #[ivars = ObserverIvars]
    struct Observer;

    impl Observer {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe(
            &self,
            _key_path: Option<&NSString>,
            _object: Option<&AnyObject>,
            _change: Option<&AnyObject>,
            context: *mut c_void,
        ) {
            let Some(shared) = self.ivars().shared.upgrade() else { return };
            if context == kvo_context(&STATUS_CONTEXT) {
                shared.on_queue(|s, core| s.status_changed(core));
            } else if context == kvo_context(&CONTROL_CONTEXT) {
                shared.on_queue(|s, core| s.control_changed(core));
            } else if context == kvo_context(&CURRENT_ITEM_CONTEXT) {
                shared.on_queue(|s, core| s.current_item_changed(core));
            }
        }

        #[unsafe(method(itemEnded:))]
        fn item_ended(&self, note: &AnyObject) {
            let Some(shared) = self.ivars().shared.upgrade() else { return };
            // SAFETY: NSNotification's `object` (the item).
            let item: Option<Retained<AnyObject>> = unsafe { msg_send![note, object] };
            let item = item.map(|i| ptr_of(&i)).unwrap_or(0);
            shared.on_queue(move |s, core| s.ended(core, item));
        }

        #[unsafe(method(itemFailed:))]
        fn item_failed(&self, note: &AnyObject) {
            let Some(shared) = self.ivars().shared.upgrade() else { return };
            // SAFETY: NSNotification's `userInfo` and the error under its key (AVFoundation's constant).
            let error: Option<Retained<AnyObject>> = unsafe {
                let info: Option<Retained<AnyObject>> = msg_send![note, userInfo];
                match info {
                    Some(info) => msg_send![&*info, objectForKey: AVPlayerItemFailedToPlayToEndTimeErrorKey],
                    None => None,
                }
            };
            let error = Handed(error);
            shared.on_queue(move |s, core| {
                let error = error;
                s.fail_with_error(core, error.0.as_deref());
            });
        }

        /// (stage 19) AVPictureInPictureControllerDelegate (the main thread's): the system's window open.
        #[unsafe(method(pictureInPictureControllerDidStartPictureInPicture:))]
        fn pip_started(&self, _controller: &AnyObject) {
            if let Some(shared) = self.ivars().shared.upgrade() {
                shared.on_queue(|s, _| s.listener.on_picture_in_picture(true));
            }
        }

        /// Closed (by the app, or the user's close or back-to-the-app button): its layer let go.
        #[unsafe(method(pictureInPictureControllerDidStopPictureInPicture:))]
        fn pip_stopped(&self, _controller: &AnyObject) {
            if let Some(shared) = self.ivars().shared.upgrade() {
                pip_let_go(Arc::as_ptr(&shared) as usize);
                shared.on_queue(|s, _| s.listener.on_picture_in_picture(false));
            }
        }

        #[unsafe(method(pictureInPictureController:failedToStartPictureInPictureWithError:))]
        fn pip_failed(&self, _controller: &AnyObject, error: Option<&AnyObject>) {
            // SAFETY: NSError's `localizedDescription`.
            let why = error.map(|e| text(unsafe { msg_send![e, localizedDescription] })).unwrap_or_default();
            media_log(|| format!("picture-in-picture failed: {why}"));
            if let Some(shared) = self.ivars().shared.upgrade() {
                pip_let_go(Arc::as_ptr(&shared) as usize);
                shared.on_queue(|s, _| s.listener.on_picture_in_picture(false));
            }
        }

        #[unsafe(method(errorLogged:))]
        fn error_logged(&self, _note: &AnyObject) {
            if let Some(shared) = self.ivars().shared.upgrade() {
                shared.on_queue(|s, core| s.error_logged(core));
            }
        }

        #[unsafe(method(selectionChanged:))]
        fn selection_changed(&self, _note: &AnyObject) {
            if let Some(shared) = self.ivars().shared.upgrade() {
                shared.on_queue(|s, core| s.report_tracks(core));
            }
        }

        /// AVPlayerItemLegibleOutputPushDelegate, on the session's queue: the cues showing now (none between cues).
        #[unsafe(method(legibleOutput:didOutputAttributedStrings:nativeSampleBuffers:forItemTime:))]
        fn legible(&self, _output: &AnyObject, strings: &AnyObject, _native: Option<&AnyObject>, _time: CMTime) {
            let Some(shared) = self.ivars().shared.upgrade() else { return };
            // SAFETY: an array of NSAttributedStrings, each's `string`.
            let cues: Vec<String> = unsafe { items(Some(strings)) }
                .iter()
                // SAFETY: as above.
                .map(|s| text(unsafe { msg_send![&**s, string] }).trim().to_string())
                .filter(|t| !t.is_empty())
                .collect();
            shared.on_queue_now(|s, core| s.legible_cues(core, cues));
        }

        /// AVPlayerItemMetadataOutputPushDelegate, on the session's queue: timed ID3 frames as playback reaches them.
        #[unsafe(method(metadataOutput:didOutputTimedMetadataGroups:fromPlayerItemTrack:))]
        fn metadata(&self, _output: &AnyObject, groups: &AnyObject, _track: Option<&AnyObject>) {
            let Some(shared) = self.ivars().shared.upgrade() else { return };
            let mut found = Vec::new();
            // SAFETY: an array of AVTimedMetadataGroups: each's `timeRange` and `items` (AVMetadataItems: their
            // `identifier`, `extraAttributes` and `stringValue`, each nullable).
            unsafe {
                for group in items(Some(groups)) {
                    let range: CMTimeRange = msg_send![&*group, timeRange];
                    let at = range.start.ms_down();
                    let list: Option<Retained<AnyObject>> = msg_send![&*group, items];
                    for item in items(list.as_deref()) {
                        let identifier = text(msg_send![&*item, identifier]);
                        // ID3 frames only ("id3/TXXX"): the other key spaces carry no event of the stream.
                        let Some(frame) = identifier.strip_prefix("id3/") else { continue };
                        let extra: Option<Retained<AnyObject>> = msg_send![&*item, extraAttributes];
                        let info: Option<Retained<AnyObject>> = match extra {
                            Some(extra) => msg_send![&*extra, objectForKey: AVMetadataExtraAttributeInfoKey],
                            None => None,
                        };
                        let description =
                            info.and_then(|i| i.downcast::<NSString>().ok()).map(|s| s.to_string()).unwrap_or_default();
                        let data = text(msg_send![&*item, stringValue]);
                        found.push(TimedMetadata {
                            scheme_id_uri: ID3_SCHEME.into(),
                            value: frame.to_string(),
                            id: description,
                            data,
                            presentation_time_ms: at,
                            duration_ms: 0,
                        });
                    }
                }
            }
            shared.on_queue_now(|s, core| {
                if core.errored {
                    return;
                }
                for m in found {
                    media_log(|| format!("metadata {} {} at {}ms", m.value, m.data, m.presentation_time_ms));
                    s.listener.on_timed_metadata(m);
                }
            });
        }
    }
);

impl Observer {
    fn new(shared: Weak<Shared>) -> Retained<Observer> {
        let this = Observer::alloc().set_ivars(ObserverIvars { shared });
        // SAFETY: NSObject's `init`.
        unsafe { msg_send![super(this), init] }
    }
}

// ---- Sessions --------------------------------------------------------------------------------------------------

/// One AVPlayerItem of a session (the current one, or the next one queued) and what is known of it.
struct Item {
    item: Retained<AnyObject>,
    asset: Retained<AnyObject>,
    url: Retained<AnyObject>,
    /// Its video output (none for an audio player).
    output: Option<Retained<AnyObject>>,
    metadata: Retained<AnyObject>,
    legible: Option<Retained<AnyObject>>,
    is_file: bool,
    /// Observed (KVO and notifications) while it is the current one.
    observed: bool,
    /// Its status reached ready, its asset's properties asked for.
    loading: bool,
    /// Reported (ready, or the transition to it).
    reported: bool,
    /// Started by the player going on into it: reported as a transition.
    transition: bool,
    live: bool,
    duration_ms: i64,
    video_track: Option<Retained<AnyObject>>,
    audio_track: Option<Retained<AnyObject>>,
    matrix: [i32; 4],
    display: (i32, i32),
    /// (stage 17 V9) What its file's container says of its colours (a camera's log, each frame's HDR10+).
    color: crate::color::MediaColor,
    variants: Vec<Retained<AnyObject>>,
    audio_group: Option<Retained<AnyObject>>,
    audio_options: Vec<Retained<AnyObject>>,
    text_group: Option<Retained<AnyObject>>,
    text_options: Vec<Retained<AnyObject>>,
    /// The variant asked for, -1 for adaptive.
    variant: isize,
    /// (stage 17 V6d) The variant playing as the access log says (its indicated bitrate is the variant's peak one):
    /// what the `v:` tracks mark selected while AVPlayer adapts — two variants of one size told apart.
    playing_variant: Option<usize>,
    reported_tracks: Option<Vec<MediaTrack>>,
    reported_cues: Option<Vec<String>>,
    /// Its audio mix (the effects' taps) is set.
    effects_installed: bool,
    /// (stage 18) Its video track's codec when it is one KompozR decodes, and whether the track is listed playable.
    video_codec: Option<VideoCodec>,
    video_playable: bool,
    /// (stage 18) KompozR's decoder shows its picture (AVFoundation's video track off).
    software: bool,
}

/// What the session's queue works with.
struct Core {
    observer: Option<Retained<Observer>>,
    /// The AVQueuePlayer.
    player: Option<Retained<AnyObject>>,
    player_observed: bool,
    current: Option<Item>,
    /// The next item queued in the player.
    next: Option<Item>,
    /// Why the next item asked for couldn't be queued: reported when the current one ends.
    next_failure: Option<(SessionErrorKind, String)>,
    errored: bool,
    buffering: bool,
    looping: bool,
    playing: bool,
    idle: bool,
    ticking: bool,
    active_until: f64,
    rate: f32,
    seek_token: u64,
    closest_sync: bool,
    preserves_pitch: bool,
    next_stats_at: f64,
    /// No jump over a silence, nor one played fast, before this time: infinite while a seek (one over a silence, or
    /// the app's) is landing, then [`SKIP_SETTLE_S`] after.
    skip_after: f64,
    /// A silence plays fast (the tap sees the audio as it is heard: none known ahead to jump over).
    fast: bool,
}

// SAFETY: the Objective-C objects in it are touched only on the session's serial queue (and released there or after
// the queue's last job, which AVFoundation's objects allow on any thread).
unsafe impl Send for Core {}

/// A session's state, shared by its queue's jobs, the observer and the UI thread's calls.
struct Shared {
    queue: DispatchRetained<DispatchQueue>,
    listener: SessionListener,
    output: Option<VideoOutput>,
    audio_only: bool,
    headers: BTreeMap<String, String>,
    core: Mutex<Core>,
    /// Set on the queue by `release`: nothing is reported afterwards.
    released: AtomicBool,
    position_ms: AtomicI64,
    /// Start of the frame last shown, rounded up; -1 before the first.
    presented_ms: AtomicI64,
    rendered: AtomicI64,
    dropped: AtomicI64,
    buffered_ahead: AtomicI64,
    seekable_start: AtomicI64,
    seekable_end: AtomicI64,
    /// The current item is a local file (all of it is "buffered").
    is_file: AtomicBool,
    duration_ms: AtomicI64,
    /// The loudness and equalizer asked for, and the level the taps measure.
    effects: Arc<AudioEffects>,
    /// Silences skipped (fed by the taps).
    skipper: Arc<SilenceSkipper>,
    /// Effects or the skipping were asked for: the current item gets the taps once ready.
    effects_wanted: AtomicBool,
    /// (stage 17 V6a) The bridge serving a DASH or Smooth Streaming source as HLS (kompoz-media-engine's), if it is
    /// one: its manifest's events delivered here as playback crosses them.
    bridge: Option<u64>,
    /// Where the bridged events were last looked at, ms.
    events_from: AtomicI64,
    /// (stage 18) Whether KompozR's own video decoders show a picture.
    mode: ExtensionRendererMode,
    /// (stage 18) KompozR's decoder showing the current item's picture, and the number of the last one started
    /// (one started for an item no longer current is let go).
    software: Mutex<Option<Arc<SoftwareVideo>>>,
    software_epoch: AtomicU64,
}

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

fn lock(m: &Mutex<Core>) -> MutexGuard<'_, Core> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn now() -> f64 {
    // SAFETY: QuartzCore's clock.
    unsafe { CACurrentMediaTime() }
}

impl Shared {
    /// Runs `job` on the queue, later, unless released by then (an Objective-C exception thrown by it fails the
    /// session with its text).
    fn on_queue(self: &Arc<Self>, job: impl FnOnce(&Arc<Shared>, &mut Core) + Send + 'static) {
        let shared = self.clone();
        self.queue.exec_async(move || shared.on_queue_now(job));
    }

    /// Runs `job` now (on the queue).
    fn on_queue_now(self: &Arc<Self>, job: impl FnOnce(&Arc<Shared>, &mut Core)) {
        autoreleasepool(|_| {
            if self.released.load(Ordering::Acquire) {
                return;
            }
            let mut core = lock(&self.core);
            let thrown = catch(|| job(self, &mut core)).err();
            if let Some(e) = thrown {
                self.fail(&mut core, SessionErrorKind::Unknown, format!("AVFoundation threw {e}"));
            }
        });
    }

    fn player<'a>(&self, core: &'a Core) -> Option<&'a AnyObject> {
        core.player.as_deref()
    }

    fn fail(&self, core: &mut Core, kind: SessionErrorKind, message: String) {
        if self.released.load(Ordering::Acquire) || core.errored {
            return;
        }
        core.errored = true;
        media_log(|| format!("error {kind:?} {message}"));
        self.listener.on_error(kind, message);
    }

    fn fail_with_error(&self, core: &mut Core, error: Option<&AnyObject>) {
        let mut kind = classify(error);
        // A source that never became playable, for no reason AVFoundation names (its "unknown" error over a
        // format reader's status): the source is what couldn't be opened.
        if kind == SessionErrorKind::Unknown && !core.current.as_ref().is_some_and(|i| i.reported) {
            kind = SessionErrorKind::Source;
        }
        self.fail(core, kind, describe(error));
    }

    // ---- Opening ----

    /// A player item of `uri`, its outputs made, its time-pitch algorithm set.
    fn make_item(&self, core: &Core, uri: &str) -> Result<Item, (SessionErrorKind, String)> {
        let url = url_of(uri).map_err(|why| (SessionErrorKind::Source, why))?;
        let path = file_path(&url);
        // AVFoundation reports a missing file as an unspecific AVErrorUnknown: say what it is.
        if let Some(path) = &path
            && !std::path::Path::new(path).exists()
        {
            return Err((SessionErrorKind::Source, format!("No such file: {path}")));
        }
        let asset = asset_of(&url, &self.headers);
        let observer = core.observer.as_deref().ok_or((SessionErrorKind::Unknown, "released".to_string()))?;
        // SAFETY: AVFoundation's constructors and setters, each with objects of the types they take; the outputs'
        // delegate is our observer, called on our queue.
        unsafe {
            let item: Retained<AnyObject> = msg_send![class!(AVPlayerItem), playerItemWithAsset: &*asset];
            let output = if self.audio_only {
                None
            } else {
                // SAFETY (bridging): CFString is toll-free bridged to NSString.
                // The decoder's own formats (10 and 8-bit 4:2:0, then BGRA), in IOSurfaces Metal samples where they
                // are (stage 17 V7).
                let key = |k: &CFString| &*(k as *const CFString as *const NSString);
                let formats: Vec<Retained<NSNumber>> =
                    [0x7834_3230u32, 0x7866_3230, 0x3432_3076, 0x3432_3066, 0x4247_5241]
                        .iter()
                        .map(|&f| NSNumber::new_u32(f))
                        .collect();
                let formats = objc2_foundation::NSArray::from_retained_slice(&formats);
                let yes = NSNumber::new_bool(true);
                let surface_properties = NSDictionary::<NSString, AnyObject>::new();
                let attributes = NSDictionary::<NSString, AnyObject>::from_slices(
                    &[
                        key(kCVPixelBufferPixelFormatTypeKey),
                        key(kCVPixelBufferMetalCompatibilityKey),
                        key(kCVPixelBufferIOSurfacePropertiesKey),
                    ],
                    &[&**formats, &**yes, &**surface_properties],
                );
                let allocated: Allocated<AnyObject> = msg_send![class!(AVPlayerItemVideoOutput), alloc];
                let output: Retained<AnyObject> = msg_send![allocated, initWithPixelBufferAttributes: &*attributes];
                let _: () = msg_send![&*item, addOutput: &*output];
                Some(output)
            };
            // Timed ID3 of an HLS stream, delivered as playback reaches it.
            let allocated: Allocated<AnyObject> = msg_send![class!(AVPlayerItemMetadataOutput), alloc];
            let metadata: Retained<AnyObject> = msg_send![allocated, initWithIdentifiers: Option::<&AnyObject>::None];
            let _: () = msg_send![&*metadata, setDelegate: observer, queue: &*self.queue];
            let _: () = msg_send![&*item, addOutput: &*metadata];
            let algorithm = if core.preserves_pitch {
                AVAudioTimePitchAlgorithmSpectral
            } else {
                AVAudioTimePitchAlgorithmVarispeed
            };
            let _: () = msg_send![&*item, setAudioTimePitchAlgorithm: algorithm];
            Ok(Item {
                item,
                asset,
                url,
                output,
                metadata,
                legible: None,
                is_file: path.is_some(),
                observed: false,
                loading: false,
                reported: false,
                transition: false,
                live: false,
                duration_ms: 0,
                video_track: None,
                audio_track: None,
                matrix: [1, 0, 0, 1],
                display: (0, 0),
                // (AVFoundation decodes Dolby Vision itself — every profile, its colours on its pixel buffers —: the
                // container read for a camera's log and the HDR10+ its pixel buffers don't carry)
                color: if self.output.is_some() {
                    crate::color::MediaColor::of_uri(uri, true, |_| true)
                } else {
                    crate::color::MediaColor::default()
                },
                variants: Vec::new(),
                audio_group: None,
                audio_options: Vec::new(),
                text_group: None,
                text_options: Vec::new(),
                variant: -1,
                playing_variant: None,
                reported_tracks: None,
                reported_cues: None,
                effects_installed: false,
                video_codec: None,
                video_playable: true,
                software: false,
            })
        }
    }

    fn open(self: &Arc<Self>, core: &mut Core, uri: &str) {
        let item = match self.make_item(core, uri) {
            Ok(item) => item,
            Err((kind, why)) => return self.fail(core, kind, why),
        };
        // SAFETY: AVQueuePlayer's constructor with an array of the item; its setters (those newer than the oldest
        // system asked first); KVO registrations removed in `release`.
        unsafe {
            let list = objc2_foundation::NSArray::<AnyObject>::from_slice(&[&*item.item]);
            let player: Retained<AnyObject> = msg_send![class!(AVQueuePlayer), queuePlayerWithItems: &*list];
            // Looping and going on to a next item are the session's (setLooping, queueNext).
            let _: () = msg_send![&*player, setActionAtItemEnd: AT_END_PAUSE];
            if answers(&player, sel!(setPreventsDisplaySleepDuringVideoPlayback:)) {
                // (The app decides: KompozR's keep-screen-on.)
                let _: () = msg_send![&*player, setPreventsDisplaySleepDuringVideoPlayback: false];
            }
            // The stream's default audio and no subtitles, as on every platform: not the system's languages (nor
            // its machine-made subtitles).
            let _: () = msg_send![&*player, setAppliesMediaSelectionCriteriaAutomatically: false];
            let observer = core.observer.clone().expect("an open session has its observer");
            let _: () = msg_send![
                &*player,
                addObserver: &*observer,
                forKeyPath: &*NSString::from_str("timeControlStatus"),
                options: 0usize,
                context: kvo_context(&CONTROL_CONTEXT)
            ];
            let _: () = msg_send![
                &*player,
                addObserver: &*observer,
                forKeyPath: &*NSString::from_str("currentItem"),
                options: 0usize,
                context: kvo_context(&CURRENT_ITEM_CONTEXT)
            ];
            core.player_observed = true;
            core.player = Some(player);
        }
        self.is_file.store(item.is_file, Ordering::Relaxed);
        core.current = Some(item);
        self.observe_current(core);
        if !core.ticking {
            core.ticking = true;
            self.schedule_tick(TICK_NS);
        }
    }

    /// Observes the current item: its status (the initial one too), its end, its failures, its error log, its
    /// media selection.
    fn observe_current(&self, core: &mut Core) {
        let Some(observer) = core.observer.clone() else { return };
        let Some(item) = core.current.as_mut() else { return };
        if item.observed {
            return;
        }
        item.observed = true;
        // SAFETY: KVO and the notification center's registrations, each removed in `unobserve` (the item stops
        // being current or the session is released).
        unsafe {
            let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
            let add = |selector, name: &NSString| {
                let _: () =
                    msg_send![&*center, addObserver: &*observer, selector: selector, name: name, object: &*item.item];
            };
            add(sel!(itemEnded:), AVPlayerItemDidPlayToEndTimeNotification);
            add(sel!(itemFailed:), AVPlayerItemFailedToPlayToEndTimeNotification);
            // HLS: a segment the server refuses is only an error log entry; AVPlayer would retry it and stall (or
            // skip it) without ever failing the item.
            add(sel!(errorLogged:), AVPlayerItemNewErrorLogEntryNotification);
            add(sel!(selectionChanged:), &NSString::from_str(MEDIA_SELECTION_CHANGED));
            let _: () = msg_send![
                &*item.item,
                addObserver: &*observer,
                forKeyPath: &*NSString::from_str("status"),
                options: KVO_INITIAL,
                context: kvo_context(&STATUS_CONTEXT)
            ];
        }
    }

    fn unobserve(observer: &Observer, item: &mut Item) {
        if !item.observed {
            return;
        }
        item.observed = false;
        // SAFETY: the registrations `observe_current` made, removed once; the outputs' delegates let go of.
        unsafe {
            let _: () = msg_send![
                &*item.item,
                removeObserver: observer,
                forKeyPath: &*NSString::from_str("status"),
                context: kvo_context(&STATUS_CONTEXT)
            ];
            let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
            let _: () = msg_send![
                &*center,
                removeObserver: observer,
                name: Option::<&NSString>::None,
                object: &*item.item
            ];
        }
    }

    fn detach_outputs(item: &mut Item) {
        // SAFETY: the outputs' delegates let go of (nil, nil), and the item's outputs removed.
        unsafe {
            if let Some(legible) = item.legible.take() {
                let _: () =
                    msg_send![&*legible, setDelegate: Option::<&AnyObject>::None, queue: Option::<&AnyObject>::None];
                let _: () = msg_send![&*item.item, removeOutput: &*legible];
            }
            let _: () = msg_send![
                &*item.metadata,
                setDelegate: Option::<&AnyObject>::None,
                queue: Option::<&AnyObject>::None
            ];
            if let Some(output) = &item.output {
                let _: () = msg_send![&*item.item, removeOutput: &**output];
            }
        }
    }

    // ---- Readiness ----

    fn status_changed(self: &Arc<Self>, core: &mut Core) {
        if core.errored {
            return;
        }
        let Some(item) = core.current.as_mut() else { return };
        // SAFETY: AVPlayerItem's `status` and `error`.
        let status: isize = unsafe { msg_send![&*item.item, status] };
        if status == ITEM_FAILED {
            // SAFETY: as above.
            let error: Option<Retained<AnyObject>> = unsafe { msg_send![&*item.item, error] };
            return self.fail_with_error(core, error.as_deref());
        }
        if status != ITEM_READY || item.loading {
            return;
        }
        item.loading = true;
        // The tracks' properties are read below: load them first, then report on the queue.
        let shared = self.clone();
        let target = ptr_of(&item.item);
        let done = RcBlock::new(move || shared.on_queue(move |s, core| s.report_ready(core, target)));
        let keys: Vec<Retained<NSString>> =
            ["tracks", "duration", "availableMediaCharacteristicsWithMediaSelectionOptions", "variants"]
                .iter()
                .map(|k| NSString::from_str(k))
                .collect();
        let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
        let keys = objc2_foundation::NSArray::<NSString>::from_slice(&key_refs);
        // SAFETY: AVAsset's `loadValuesAsynchronouslyForKeys:completionHandler:` (a block of no arguments, copied by
        // AVFoundation; an unknown key — `variants` before macOS 12 — only fails that key).
        unsafe {
            let _: () = msg_send![&*item.asset, loadValuesAsynchronouslyForKeys: &*keys, completionHandler: &*done];
        }
    }

    fn report_ready(self: &Arc<Self>, core: &mut Core, target: usize) {
        if core.errored {
            return;
        }
        let audio_only = self.audio_only;
        let Some(item) = core.current.as_mut() else { return };
        if ptr_of(&item.item) != target || item.reported {
            return;
        }
        item.reported = true;
        // SAFETY: AVAsset's and AVPlayerItem's getters (tracks by media type — deprecated, still answered —,
        // durations, sizes, transforms, rates and formats), each of the types they return.
        let info = unsafe {
            let video_type = AVMediaTypeVideo;
            let audio_type = AVMediaTypeAudio;
            let videos_list: Retained<AnyObject> = msg_send![&*item.asset, tracksWithMediaType: video_type];
            let audios_list: Retained<AnyObject> = msg_send![&*item.asset, tracksWithMediaType: audio_type];
            let mut videos = items(Some(&videos_list));
            let mut audios = items(Some(&audios_list));
            let mut duration: CMTime = msg_send![&*item.asset, duration];
            // HLS: the asset has no tracks; the item has those of the variant being played, and the duration
            // (indefinite for a live playlist).
            if videos.is_empty() && audios.is_empty() {
                let list: Option<Retained<AnyObject>> = msg_send![&*item.item, tracks];
                for track in items(list.as_deref()) {
                    let asset_track: Option<Retained<AnyObject>> = msg_send![&*track, assetTrack];
                    let Some(t) = asset_track else { continue };
                    let kind = text(msg_send![&*t, mediaType]);
                    if kind == video_type.to_string() {
                        videos.push(t);
                    } else if kind == audio_type.to_string() {
                        audios.push(t);
                    }
                }
                duration = msg_send![&*item.item, duration];
            }
            item.live = duration.indefinite();
            item.duration_ms = if duration.numeric() { duration.ms_down() } else { 0 };
            item.audio_track = audios.first().cloned();
            if audio_only {
                // The picture is never decoded: the item's video tracks are off.
                let list: Option<Retained<AnyObject>> = msg_send![&*item.item, tracks];
                for track in items(list.as_deref()) {
                    let asset_track: Option<Retained<AnyObject>> = msg_send![&*track, assetTrack];
                    let is_video =
                        asset_track.is_some_and(|t| text(msg_send![&*t, mediaType]) == video_type.to_string());
                    if is_video {
                        let _: () = msg_send![&*track, setEnabled: false];
                    }
                }
                videos.clear();
            }
            item.video_track = videos.first().cloned();
            item.video_codec = item.video_track.as_deref().and_then(track_codec);
            item.video_playable =
                software_choice::playable(self.mode, item.video_codec, software_choice::Needs::default(), vt_hardware);
            let (mut width, mut height, mut fps) = (0, 0, None);
            if let Some(video) = &item.video_track {
                // The size it is shown at: the item's presentation size (the pixels' shape and the track's turn
                // applied: an HLS variant's track gives its stored size, an anamorphic one's 4:3 for 16:9), else the
                // track's natural size through its turn (a "rotate 90" landscape track is a portrait video).
                let natural: NSSize = msg_send![&**video, naturalSize];
                let presented: NSSize = msg_send![&*item.item, presentationSize];
                let transform: CGAffineTransform = msg_send![&**video, preferredTransform];
                item.matrix = quarter_turns(&transform);
                (width, height) = if presented.width > 0.0 && presented.height > 0.0 {
                    (presented.width.round() as i32, presented.height.round() as i32)
                } else {
                    turned_size(natural.width.round() as i32, natural.height.round() as i32, item.matrix)
                };
                media_log(|| format!("video track {natural:?}, presented {presented:?}, turns {:?}", item.matrix));
                let rate: f32 = msg_send![&**video, nominalFrameRate];
                if rate > 0.0 {
                    fps = Some(rate);
                }
            }
            item.display = (width, height);
            let (mut channels, mut sample_rate) = (None, None);
            if let Some(audio) = &item.audio_track {
                let formats: Option<Retained<AnyObject>> = msg_send![&**audio, formatDescriptions];
                if let Some(format) = items(formats.as_deref()).first() {
                    let asbd = CMAudioFormatDescriptionGetStreamBasicDescription(
                        &**format as *const AnyObject as *const c_void,
                    );
                    if !asbd.is_null() {
                        channels = Some((*asbd).channels_per_frame as i32).filter(|&c| c > 0);
                        sample_rate = Some((*asbd).sample_rate.round() as i32).filter(|&r| r > 0);
                    }
                }
            }
            let mut bitrate = 0i64;
            for track in item.video_track.iter().chain(item.audio_track.iter()) {
                let rate: f32 = msg_send![&**track, estimatedDataRate];
                if rate > 0.0 {
                    bitrate += rate as i64;
                }
            }
            MediaInfo {
                duration_ms: item.duration_ms,
                width,
                height,
                has_video: item.video_track.is_some(),
                has_audio: item.audio_track.is_some(),
                title: None,
                mime_type: mime_for(&item.url),
                bitrate: Some(bitrate).filter(|&b| b > 0),
                frame_rate: fps,
                audio_channels: channels,
                audio_sample_rate: sample_rate,
            }
        };
        self.duration_ms.store(item.duration_ms, Ordering::Relaxed);
        media_log(|| format!("ready {info:?}"));
        if item.transition {
            self.listener.on_item_transition(info);
        } else {
            self.listener.on_ready(info);
        }
        self.wake(core);
        // A paused player's video output gets no picture until something moves it: a seek where it is, exact, gives
        // it the frame there (answered by no one).
        if !core.playing
            && let Some(player) = self.player(core)
        {
            let at = CMTime::from_ms(self.position_ms.load(Ordering::Relaxed).max(0));
            // SAFETY: AVPlayer's zero-tolerance seek without completion.
            unsafe {
                let _: () =
                    msg_send![player, seekToTime: at, toleranceBefore: CMTime::ZERO, toleranceAfter: CMTime::ZERO];
            }
        }
        self.prepare_tracks(core);
        self.install_effects(core);
        self.consider_software(core);
    }

    // ---- KompozR's own decoders (stage 18) ----

    /// Looks into the current item's video with KompozR's demuxer, off the queue, when it is a codec KompozR decodes:
    /// whether the system decodes it (its profile told from the stream), and if KompozR's decoder is to show it,
    /// starts it and hands it to the queue ([`Self::attach_software`]).
    fn consider_software(self: &Arc<Self>, core: &mut Core) {
        let Some(item) = core.current.as_ref() else { return };
        let (Some(codec), Some(output)) = (item.video_codec, self.output.clone()) else { return };
        if self.audio_only || !codec.decodes() || self.mode == ExtensionRendererMode::OFF || !item.variants.is_empty() {
            return;
        }
        // SAFETY: NSURL's `absoluteString`.
        let uri = text(unsafe { msg_send![&*item.url, absoluteString] });
        let uri = file_path(&item.url).unwrap_or(uri);
        let Some(clock) = ItemClock::of(&item.item) else { return };
        let target = ptr_of(&item.item);
        let epoch = self.software_epoch.fetch_add(1, Ordering::AcqRel) + 1;
        let (headers, mode, shared) = (self.headers.clone(), self.mode, Arc::downgrade(self));
        let started = std::thread::Builder::new().name("kompoz-video-open".into()).spawn(move || {
            let Some(mut demuxer) = software_choice::byte_source(&uri, &headers).and_then(VideoDemuxer::open) else {
                return;
            };
            let Some(stream) = demuxer.info().video.clone().filter(|v| v.codec == Some(codec)) else { return };
            // (the first frame says VP9's profile; then back to the start)
            let first = match demuxer.next() {
                kompoz_media_engine::software_video::SourceNext::Frame(f) => f.data,
                _ => Vec::new(),
            };
            demuxer.seek(0);
            let needs = software_choice::needs_of(codec, &stream.config, &first);
            let playable = software_choice::playable(mode, Some(codec), needs, vt_hardware);
            let video = if software_choice::ours(mode, Some(codec), needs, vt_hardware) {
                SoftwareVideoDecoder::new(codec, &stream.config, stream.hints, 0).ok().map(|decoder| {
                    let events = {
                        let shared = shared.clone();
                        move |event: PresenterEvent| {
                            let Some(s) = shared.upgrade() else { return };
                            if s.released.load(Ordering::Acquire) {
                                return;
                            }
                            match event {
                                PresenterEvent::Size(w, h) => s.listener.on_video_size(w, h),
                                PresenterEvent::Error(e) => media_log(|| format!("KompozR's decoder: {e}")),
                                // (AVPlayer reports the seeks and the end)
                                PresenterEvent::Shown { .. } | PresenterEvent::Ended => {}
                            }
                        }
                    };
                    Arc::new(SoftwareVideo::start(
                        Box::new(demuxer),
                        decoder,
                        output,
                        Arc::new(clock),
                        Box::new(events),
                    ))
                })
            } else {
                None
            };
            let Some(shared) = shared.upgrade() else {
                if let Some(v) = video {
                    v.release();
                }
                return;
            };
            let handed = HandedVideo(video);
            shared.on_queue(move |s, core| {
                let handed = handed;
                s.attach_software(core, target, epoch, handed.0, playable);
            });
        });
        if started.is_err() {
            media_log(|| "no thread for KompozR's decoder".into());
        }
    }

    /// Takes KompozR's decoder of the current item (when it still is the one it was made for): AVFoundation's video
    /// track turned off and its output taken away; the track's `playable` as the stream says.
    fn attach_software(
        &self,
        core: &mut Core,
        target: usize,
        epoch: u64,
        video: Option<Arc<SoftwareVideo>>,
        playable: bool,
    ) {
        let current = core.current.as_mut().filter(|i| ptr_of(&i.item) == target);
        let (Some(item), true) = (current, self.software_epoch.load(Ordering::Acquire) == epoch) else {
            if let Some(v) = video {
                v.release();
            }
            return;
        };
        let changed = item.video_playable != playable;
        item.video_playable = playable;
        if let Some(video) = video {
            media_log(|| format!("{:?}: KompozR's decoder shows the picture", item.video_codec));
            // SAFETY: the item's tracks (AVPlayerItemTracks) and their `assetTrack`, the video ones disabled; the
            // video output removed from the item.
            unsafe {
                let list: Option<Retained<AnyObject>> = msg_send![&*item.item, tracks];
                for track in items(list.as_deref()) {
                    let asset_track: Option<Retained<AnyObject>> = msg_send![&*track, assetTrack];
                    let is_video =
                        asset_track.is_some_and(|t| text(msg_send![&*t, mediaType]) == AVMediaTypeVideo.to_string());
                    if is_video {
                        let _: () = msg_send![&*track, setEnabled: false];
                    }
                }
                if let Some(output) = item.output.take() {
                    let _: () = msg_send![&*item.item, removeOutput: &*output];
                }
            }
            item.software = true;
            // (where AVPlayer is: a paused player's picture there at once)
            let at = self.position_ms.load(Ordering::Relaxed).max(0);
            if at > 0 {
                video.seek(at * 1000, true);
            }
            if let Some(old) = lock_software(&self.software).replace(video) {
                old.release();
            }
        }
        if changed {
            self.report_tracks(core);
        }
    }

    /// KompozR's decoder of the current item, if it shows its picture.
    fn software(&self) -> Option<Arc<SoftwareVideo>> {
        lock_software(&self.software).clone()
    }

    /// Lets KompozR's decoder go (the item changed, the session is released).
    fn stop_software(&self) {
        self.software_epoch.fetch_add(1, Ordering::AcqRel);
        let video = lock_software(&self.software).take();
        if let Some(v) = video {
            v.release();
        }
    }

    // ---- Audio effects and silences ----

    /// The current item's audio mix (the taps), once: when effects or the skipping were asked for and the item is
    /// a file's (AVFoundation applies an audio mix to file-based assets only: not to an HLS stream's variants).
    fn install_effects(&self, core: &mut Core) {
        if !self.effects_wanted.load(Ordering::Acquire) {
            return;
        }
        let Some(item) = core.current.as_mut() else { return };
        if item.effects_installed || !item.reported || item.audio_track.is_none() || !item.variants.is_empty() {
            return;
        }
        item.effects_installed = true;
        // SAFETY: AVAsset's audio tracks (deprecated getter, still answered), and the item's `setAudioMix:`.
        unsafe {
            let audio_type = AVMediaTypeAudio;
            let list: Retained<AnyObject> = msg_send![&*item.asset, tracksWithMediaType: audio_type];
            let tracks = items(Some(&list));
            if let Some(mix) = super::tap::audio_mix(&tracks, &self.effects, &self.skipper) {
                let _: () = msg_send![&*item.item, setAudioMix: &*mix];
                media_log(|| format!("audio effects on {} audio tracks", tracks.len()));
            }
        }
    }

    /// From the tick: over the silence playback is in, if one worth it is known — a zero-tolerance seek of the
    /// session's own, answered by no one (the position simply moves on).
    fn skip_silence(self: &Arc<Self>, core: &mut Core, position_ms: i64) {
        if !core.playing || now() < core.skip_after {
            return;
        }
        // (a silence playing fast goes on fast: a jump would bring the rate back to the one asked for a while)
        if !core.fast
            && let Some(target) = self.skipper.jump_from(position_ms)
        {
            self.set_fast(core, false);
            if core.player.is_none() {
                return;
            }
            // (it supersedes a seek before it; nothing is skipped until it has landed)
            core.seek_token += 1;
            let token = core.seek_token;
            core.skip_after = f64::INFINITY;
            let Some(player) = self.player(core) else { return };
            self.position_ms.store(target, Ordering::Relaxed);
            media_log(|| format!("silence skipped to {target} ms"));
            let shared = self.clone();
            let done = RcBlock::new(move |_finished: Bool| {
                shared.on_queue(move |s, core| s.seek_landed(core, token));
            });
            // SAFETY: AVPlayer's zero-tolerance seek with a completion block of a BOOL, copied by AVFoundation.
            unsafe {
                let at = CMTime::from_ms(target);
                let _: () = msg_send![
                    player,
                    seekToTime: at,
                    toleranceBefore: CMTime::ZERO,
                    toleranceAfter: CMTime::ZERO,
                    completionHandler: &*done
                ];
            }
            return;
        }
        // The tap sees the audio as it is heard (AVFoundation renders it just in time): a silence isn't known ahead,
        // so it plays fast until the sound comes back.
        let fast = self.skipper.silent_now(position_ms, core.fast);
        if fast != core.fast {
            media_log(|| format!("silence at {position_ms} ms: fast {fast}"));
            self.set_fast(core, fast);
        }
    }

    /// The seek of `token` is done (landed, or interrupted by something other than a newer seek: AVFoundation calls
    /// every seek's completion): if it is the latest, skipping resumes once what was seen before it has played.
    fn seek_landed(&self, core: &mut Core, token: u64) {
        if token == core.seek_token {
            core.skip_after = now() + SKIP_SETTLE_S;
        }
    }

    /// Plays a silence fast, or back at the rate asked.
    fn set_fast(&self, core: &mut Core, fast: bool) {
        if core.fast == fast {
            return;
        }
        core.fast = fast;
        if core.playing
            && let Some(player) = self.player(core)
        {
            let rate = self.playing_rate(core);
            // SAFETY: AVPlayer's `setRate:`.
            let _: () = unsafe { msg_send![player, setRate: rate] };
        }
    }

    /// The rate the player plays at: the one asked, times SKIP_FAST_RATE through a silence (2 at most where the item
    /// can't play fast forward).
    fn playing_rate(&self, core: &Core) -> f32 {
        if !core.fast {
            return core.rate;
        }
        let fast_forward = core.current.as_ref().is_some_and(|i| {
            // SAFETY: AVPlayerItem's `canPlayFastForward`.
            let can: bool = unsafe { msg_send![&*i.item, canPlayFastForward] };
            can
        });
        let rate = core.rate * SKIP_FAST_RATE;
        if fast_forward { rate } else { rate.min(2.0) }
    }

    // ---- Tracks ----

    fn prepare_tracks(&self, core: &mut Core) {
        let Some(observer) = core.observer.clone() else { return };
        let Some(item) = core.current.as_mut() else { return };
        // SAFETY: AVURLAsset's `variants` (asked first: macOS 12), AVAsset's media selection groups, the item's
        // selection and a legible output whose delegate is our observer, called on our queue.
        unsafe {
            if answers(&item.asset, sel!(variants)) {
                let list: Option<Retained<AnyObject>> = msg_send![&*item.asset, variants];
                item.variants = items(list.as_deref())
                    .into_iter()
                    .filter(|v| {
                        let attributes: Option<Retained<AnyObject>> = msg_send![&**v, videoAttributes];
                        attributes.is_some_and(|a| {
                            let size: NSSize = msg_send![&*a, presentationSize];
                            size.width > 0.0
                        })
                    })
                    .collect();
            }
            let offered = |group: &Option<Retained<AnyObject>>| -> Vec<Retained<AnyObject>> {
                let Some(group) = group else { return Vec::new() };
                let options: Option<Retained<AnyObject>> = msg_send![&**group, options];
                // Neither the system's machine-made subtitles nor forced-only options: AVFoundation makes up a
                // "Forced" option beside each subtitle track (the parts shown whatever is chosen, which its own
                // players apply by themselves and never list), so a stream's one subtitle track would be two.
                let hidden = [
                    NSString::from_str("public.machine-generated"),
                    NSString::from_str("public.subtitles.forced-only"),
                ];
                items(options.as_deref())
                    .into_iter()
                    .filter(|o| {
                        hidden.iter().all(|c| {
                            let has: bool = msg_send![&**o, hasMediaCharacteristic: &**c];
                            !has
                        })
                    })
                    .collect()
            };
            item.audio_group =
                msg_send![&*item.asset, mediaSelectionGroupForMediaCharacteristic: AVMediaCharacteristicAudible];
            item.audio_options = offered(&item.audio_group);
            item.text_group =
                msg_send![&*item.asset, mediaSelectionGroupForMediaCharacteristic: AVMediaCharacteristicLegible];
            item.text_options = offered(&item.text_group);
            if let Some(group) = &item.audio_group {
                let default: Option<Retained<AnyObject>> = msg_send![&**group, defaultOption];
                if let Some(default) = default {
                    let _: () = msg_send![&*item.item, selectMediaOption: &*default, inMediaSelectionGroup: &**group];
                }
            }
            if let Some(group) = &item.text_group {
                let _: () = msg_send![
                    &*item.item,
                    selectMediaOption: Option::<&AnyObject>::None,
                    inMediaSelectionGroup: &**group
                ];
                let legible: Retained<AnyObject> = msg_send![class!(AVPlayerItemLegibleOutput), new];
                // Our cues are drawn by the surface; the player draws none.
                let _: () = msg_send![&*legible, setSuppressesPlayerRendering: true];
                let _: () = msg_send![&*legible, setDelegate: &*observer, queue: &*self.queue];
                let _: () = msg_send![&*item.item, addOutput: &*legible];
                item.legible = Some(legible);
            }
        }
        self.report_tracks(core);
    }

    /// The option of `group` the item's current selection holds.
    fn chosen(item: &Item, group: &Option<Retained<AnyObject>>) -> Option<Retained<AnyObject>> {
        let group = group.as_ref()?;
        // SAFETY: AVPlayerItem's `currentMediaSelection` and its selected option in the group (nullable).
        unsafe {
            let selection: Option<Retained<AnyObject>> = msg_send![&*item.item, currentMediaSelection];
            msg_send![&*selection?, selectedMediaOptionInMediaSelectionGroup: &**group]
        }
    }

    fn report_tracks(&self, core: &mut Core) {
        if core.errored {
            return;
        }
        let audio_only = self.audio_only;
        let Some(item) = core.current.as_mut() else { return };
        if !item.reported {
            return;
        }
        let mut tracks = Vec::new();
        let same = |a: &Option<Retained<AnyObject>>, b: &AnyObject| a.as_deref().is_some_and(|a| std::ptr::eq(a, b));
        // SAFETY: the variants', options' and tracks' getters, each of the type it returns.
        unsafe {
            // Video: the stream's variants (the one on screen selected while adaptive), or the file's track.
            if !audio_only {
                if !item.variants.is_empty() {
                    for (i, v) in item.variants.iter().enumerate() {
                        let attributes: Option<Retained<AnyObject>> = msg_send![&**v, videoAttributes];
                        let size: NSSize = match &attributes {
                            Some(a) => msg_send![&**a, presentationSize],
                            None => NSSize::new(0.0, 0.0),
                        };
                        let (w, h) = (size.width.round() as i32, size.height.round() as i32);
                        let peak: f64 = msg_send![&**v, peakBitRate];
                        // (the one on screen, as the access log says — two of one size apart; a choice only caps
                        // AVPlayer, which may play one below it —, else the chosen one, else by its size)
                        let selected = if let Some(playing) = item.playing_variant {
                            i == playing
                        } else if item.variant >= 0 {
                            i as isize == item.variant
                        } else {
                            (w, h) == item.display
                        };
                        tracks.push(MediaTrack {
                            id: format!("v:{i}"),
                            r#type: TrackType::VIDEO,
                            label: None,
                            language: None,
                            width: w,
                            height: h,
                            bitrate: peak as i32,
                            selected,
                            playable: true,
                            sample_mime_type: variant_mime(v),
                        });
                    }
                } else if let Some(video) = &item.video_track {
                    let language = track_language(video);
                    let rate: f32 = msg_send![&**video, estimatedDataRate];
                    tracks.push(MediaTrack {
                        id: "v:0".into(),
                        r#type: TrackType::VIDEO,
                        label: None,
                        language: Some(language).filter(|l| !l.is_empty()),
                        width: item.display.0,
                        height: item.display.1,
                        bitrate: rate as i32,
                        selected: true,
                        // (stage 18) where the system or KompozR's decoder decodes it
                        playable: item.video_playable,
                        sample_mime_type: track_mime(video),
                    });
                }
            }
            let option_track = |id: String, r#type: TrackType, o: &AnyObject, selected: bool| {
                let label = text(msg_send![o, displayName]);
                let mut language = text(msg_send![o, extendedLanguageTag]);
                if language.is_empty() {
                    // (a track with only its ISO 639-2 code: the option's locale names it in BCP 47)
                    let locale: Option<Retained<AnyObject>> = msg_send![o, locale];
                    if let Some(locale) = locale {
                        language = text(msg_send![&*locale, localeIdentifier]);
                    }
                }
                MediaTrack {
                    id,
                    r#type,
                    label: Some(label).filter(|l| !l.is_empty()),
                    language: Some(language).filter(|l| !l.is_empty()),
                    width: 0,
                    height: 0,
                    bitrate: 0,
                    selected,
                    playable: true,
                    sample_mime_type: option_mime(o),
                }
            };
            if !item.audio_options.is_empty() {
                let chosen = Self::chosen(item, &item.audio_group);
                for (i, o) in item.audio_options.iter().enumerate() {
                    tracks.push(option_track(format!("a:{i}"), TrackType::AUDIO, o, same(&chosen, o)));
                }
            } else if let Some(audio) = &item.audio_track {
                let language = track_language(audio);
                let rate: f32 = msg_send![&**audio, estimatedDataRate];
                tracks.push(MediaTrack {
                    id: "a:0".into(),
                    r#type: TrackType::AUDIO,
                    label: None,
                    language: Some(language).filter(|l| !l.is_empty()),
                    width: 0,
                    height: 0,
                    bitrate: rate as i32,
                    selected: true,
                    // (stage 18) what AudioToolbox decodes (a file of a sound it doesn't is KompozR's engine's when
                    // that engine plays it all)
                    playable: software_choice::sound_playable(track_mime(audio).as_deref(), system_sound),
                    sample_mime_type: track_mime(audio),
                });
            }
            if !item.text_options.is_empty() {
                let chosen = Self::chosen(item, &item.text_group);
                for (i, o) in item.text_options.iter().enumerate() {
                    tracks.push(option_track(format!("t:{i}"), TrackType::TEXT, o, same(&chosen, o)));
                }
            }
        }
        if item.reported_tracks.as_ref() == Some(&tracks) {
            return;
        }
        item.reported_tracks = Some(tracks.clone());
        if !self.released.load(Ordering::Acquire) {
            self.listener.on_tracks(tracks);
        }
    }

    fn select_track(&self, core: &mut Core, id: &str) {
        let Some((kind, index)) = id.split_once(':') else { return };
        let Ok(index) = index.parse::<usize>() else { return };
        let Some(item) = core.current.as_mut() else { return };
        // SAFETY: the item's selection setters with an option of the group it belongs to; the variant's caps.
        unsafe {
            match kind {
                "v" => {
                    let Some(v) = item.variants.get(index) else { return };
                    item.variant = index as isize;
                    // AVPlayer only lets an app cap its adaptation: at this variant's size and bit rate.
                    let attributes: Option<Retained<AnyObject>> = msg_send![&**v, videoAttributes];
                    if let Some(a) = attributes
                        && answers(&item.item, sel!(setPreferredMaximumResolution:))
                    {
                        let size: NSSize = msg_send![&*a, presentationSize];
                        let _: () = msg_send![&*item.item, setPreferredMaximumResolution: size];
                    }
                    let peak: f64 = msg_send![&**v, peakBitRate];
                    let _: () = msg_send![&*item.item, setPreferredPeakBitRate: peak];
                }
                "a" => {
                    let (Some(o), Some(group)) = (item.audio_options.get(index), &item.audio_group) else { return };
                    let _: () = msg_send![&*item.item, selectMediaOption: &**o, inMediaSelectionGroup: &**group];
                }
                "t" => {
                    let (Some(o), Some(group)) = (item.text_options.get(index), &item.text_group) else { return };
                    let _: () = msg_send![&*item.item, selectMediaOption: &**o, inMediaSelectionGroup: &**group];
                    self.refresh_cues(core);
                }
                _ => return,
            }
        }
        self.report_tracks(core);
    }

    fn clear_track_selection(&self, core: &mut Core, r#type: TrackType) {
        let Some(item) = core.current.as_mut() else { return };
        // SAFETY: as in `select_track`.
        unsafe {
            match r#type {
                TrackType::AUDIO => {
                    if let Some(group) = &item.audio_group {
                        let default: Option<Retained<AnyObject>> = msg_send![&**group, defaultOption];
                        if let Some(default) = default {
                            let _: () =
                                msg_send![&*item.item, selectMediaOption: &*default, inMediaSelectionGroup: &**group];
                        }
                    }
                }
                TrackType::VIDEO => {
                    item.variant = -1;
                    if answers(&item.item, sel!(setPreferredMaximumResolution:)) {
                        let _: () = msg_send![&*item.item, setPreferredMaximumResolution: NSSize::new(0.0, 0.0)];
                    }
                    let _: () = msg_send![&*item.item, setPreferredPeakBitRate: 0.0f64];
                }
                TrackType::TEXT => {
                    if let Some(group) = &item.text_group {
                        let _: () = msg_send![
                            &*item.item,
                            selectMediaOption: Option::<&AnyObject>::None,
                            inMediaSelectionGroup: &**group
                        ];
                    }
                    self.report_cues(core, Vec::new());
                }
            }
        }
        self.report_tracks(core);
    }

    /// Whether a subtitle option is selected.
    fn text_selected(item: &Item) -> bool {
        Self::chosen(item, &item.text_group).is_some()
    }

    /// A legible output delivers a cue once: after a seek back into one it already delivered, it says nothing. A new
    /// output delivers the cues at the current time again.
    fn refresh_cues(&self, core: &mut Core) {
        let Some(observer) = core.observer.clone() else { return };
        let Some(item) = core.current.as_mut() else { return };
        if !Self::text_selected(item) {
            return;
        }
        let Some(old) = item.legible.take() else { return };
        // SAFETY: the old output let go of and removed, a new one added with our observer as its delegate.
        unsafe {
            let _: () = msg_send![&*old, setDelegate: Option::<&AnyObject>::None, queue: Option::<&AnyObject>::None];
            let _: () = msg_send![&*item.item, removeOutput: &*old];
            let legible: Retained<AnyObject> = msg_send![class!(AVPlayerItemLegibleOutput), new];
            let _: () = msg_send![&*legible, setSuppressesPlayerRendering: true];
            let _: () = msg_send![&*legible, setDelegate: &*observer, queue: &*self.queue];
            let _: () = msg_send![&*item.item, addOutput: &*legible];
            item.legible = Some(legible);
        }
    }

    fn legible_cues(&self, core: &mut Core, cues: Vec<String>) {
        if core.errored {
            return;
        }
        let Some(item) = core.current.as_ref() else { return };
        let cues = if Self::text_selected(item) { cues } else { Vec::new() };
        self.report_cues(core, cues);
    }

    fn report_cues(&self, core: &mut Core, cues: Vec<String>) {
        let Some(item) = core.current.as_mut() else { return };
        if item.reported_cues.as_ref() == Some(&cues) {
            return;
        }
        item.reported_cues = Some(cues.clone());
        if !self.released.load(Ordering::Acquire) {
            self.listener.on_cues(cues);
        }
    }

    // ---- Transport ----

    /// Back to the fast poll: a command may bring a new frame (a seek, a play, the first frame).
    fn wake(&self, core: &mut Core) {
        core.active_until = now() + ACTIVE_S;
        core.idle = false;
    }

    fn play(&self, core: &mut Core) {
        self.wake(core);
        if let Some(v) = self.software() {
            v.wake();
        }
        core.playing = true;
        core.fast = false;
        if let Some(player) = self.player(core) {
            // SAFETY: AVPlayer's `setRate:` (a float).
            let _: () = unsafe { msg_send![player, setRate: core.rate] };
        }
    }

    fn pause(&self, core: &mut Core) {
        self.wake(core); // the frame the player stops on
        if let Some(v) = self.software() {
            v.wake();
        }
        core.playing = false;
        if let Some(player) = self.player(core) {
            // SAFETY: AVPlayer's `pause`.
            let _: () = unsafe { msg_send![player, pause] };
        }
    }

    /// The key frame closest to `target` on the video track, or none when the track can't tell (an HLS stream).
    fn closest_key_frame(item: &Item, target: CMTime) -> Option<CMTime> {
        let track = item.video_track.as_ref()?;
        // SAFETY: AVAssetTrack's sample cursors (macOS 10.10), copied to walk each way; their sync info and
        // presentation times.
        unsafe {
            let can: bool = msg_send![&**track, canProvideSampleCursors];
            if !can {
                return None;
            }
            let at: Option<Retained<AnyObject>> =
                msg_send![&**track, makeSampleCursorWithPresentationTimeStamp: target];
            let at = at?;
            let mut before: Option<CMTime> = None;
            let c: Retained<AnyObject> = msg_send![&*at, copy];
            for _ in 0..KEY_FRAME_SEARCH {
                let sync: SyncInfo = msg_send![&*c, currentSampleSyncInfo];
                if sync.full_sync.as_bool() {
                    before = Some(msg_send![&*c, presentationTimeStamp]);
                    break;
                }
                let stepped: i64 = msg_send![&*c, stepInDecodeOrderByCount: -1i64];
                if stepped != -1 {
                    break;
                }
            }
            let mut after: Option<CMTime> = None;
            let c: Retained<AnyObject> = msg_send![&*at, copy];
            for _ in 0..KEY_FRAME_SEARCH {
                let stepped: i64 = msg_send![&*c, stepInDecodeOrderByCount: 1i64];
                if stepped != 1 {
                    break;
                }
                let sync: SyncInfo = msg_send![&*c, currentSampleSyncInfo];
                if sync.full_sync.as_bool() {
                    after = Some(msg_send![&*c, presentationTimeStamp]);
                    break;
                }
            }
            match (before.filter(|t| t.numeric()), after.filter(|t| t.numeric())) {
                (Some(b), Some(a)) => {
                    let t = target.seconds();
                    Some(if t - b.seconds() <= a.seconds() - t { b } else { a })
                }
                (b, a) => b.or(a),
            }
        }
    }

    fn seek(self: &Arc<Self>, core: &mut Core, mut ms: i64) {
        self.wake(core);
        core.seek_token += 1;
        let token = core.seek_token;
        let Some(item) = core.current.as_ref() else { return };
        if core.closest_sync
            && let Some(key) = Self::closest_key_frame(item, CMTime::from_ms(ms))
        {
            // The key frame's own time, to the millisecond: that is the position once landed.
            ms = (key.seconds() * 1000.0).round() as i64;
        }
        self.position_ms.store(ms, Ordering::Relaxed);
        // (KompozR's decoder to the same frame: the key frame chosen above, or the target)
        if let Some(v) = self.software() {
            v.seek(ms.max(0) * 1000, true);
        }
        let shared = self.clone();
        let done = RcBlock::new(move |finished: Bool| {
            // A newer seek cancels this one (finished = NO): only the latest is answered.
            let finished = finished.as_bool();
            shared.on_queue(move |s, core| {
                s.seek_landed(core, token);
                if finished && token == core.seek_token {
                    s.refresh_cues(core);
                    s.listener.on_seek_completed(ms);
                }
            });
        });
        if core.player.is_none() {
            return;
        }
        // (no silence skipped until it has landed)
        core.skip_after = f64::INFINITY;
        let Some(player) = self.player(core) else { return };
        // SAFETY: AVPlayer's zero-tolerance seek (the frame containing the target, or the key frame chosen above)
        // with a completion block of a BOOL, copied by AVFoundation.
        unsafe {
            let _: () = msg_send![
                player,
                seekToTime: CMTime::from_ms(ms),
                toleranceBefore: CMTime::ZERO,
                toleranceAfter: CMTime::ZERO,
                completionHandler: &*done
            ];
        }
    }

    fn set_rate(&self, core: &mut Core, rate: f32) {
        core.rate = rate;
        let rate = self.playing_rate(core);
        // Setting the rate of a paused AVPlayer starts it: only applied now while playing.
        if core.playing
            && let Some(player) = self.player(core)
        {
            // SAFETY: AVPlayer's `setRate:`.
            let _: () = unsafe { msg_send![player, setRate: rate] };
        }
        if let Some(v) = self.software() {
            v.wake();
        }
    }

    fn set_preserves_pitch(&self, core: &mut Core, preserves: bool) {
        core.preserves_pitch = preserves;
        // SAFETY: two constants of AVFoundation's.
        let algorithm =
            unsafe { if preserves { AVAudioTimePitchAlgorithmSpectral } else { AVAudioTimePitchAlgorithmVarispeed } };
        for item in core.current.iter().chain(core.next.iter()) {
            // SAFETY: AVPlayerItem's `setAudioTimePitchAlgorithm:`.
            let _: () = unsafe { msg_send![&*item.item, setAudioTimePitchAlgorithm: algorithm] };
        }
    }

    /// What the player does at an item's end: nothing while looping (the session seeks back), go on into the next
    /// item queued, else pause.
    fn apply_action_at_end(&self, core: &Core) {
        let action = if core.looping {
            AT_END_NONE
        } else if core.next.is_some() {
            AT_END_ADVANCE
        } else {
            AT_END_PAUSE
        };
        if let Some(player) = self.player(core) {
            // SAFETY: AVPlayer's `setActionAtItemEnd:` (an NSInteger).
            let _: () = unsafe { msg_send![player, setActionAtItemEnd: action] };
        }
    }

    fn ended(&self, core: &mut Core, item_ptr: usize) {
        if core.errored {
            return;
        }
        let Some(item) = core.current.as_ref() else { return };
        if ptr_of(&item.item) != item_ptr || !item.reported {
            return;
        }
        self.wake(core); // the last frame, or the first one again
        if core.looping {
            // Gapless as AVFoundation allows: rewound here (the position read back at once: the silences' watch
            // resumes after the settling time).
            core.seek_token += 1;
            core.skip_after = now() + SKIP_SETTLE_S;
            if let Some(player) = self.player(core) {
                // SAFETY: AVPlayer's zero-tolerance seek without completion, and `setRate:`.
                unsafe {
                    let _: () = msg_send![
                        player,
                        seekToTime: CMTime::ZERO,
                        toleranceBefore: CMTime::ZERO,
                        toleranceAfter: CMTime::ZERO
                    ];
                    if core.playing {
                        let _: () = msg_send![player, setRate: core.rate];
                    }
                }
            }
            self.position_ms.store(0, Ordering::Relaxed);
            if let Some(v) = self.software() {
                v.seek(0, true);
            }
            self.listener.on_looped();
        } else if core.next.is_some() {
            // The player goes on into the next item: its transition is reported when it is the current one.
        } else if let Some((kind, why)) = core.next_failure.take() {
            self.fail(core, kind, why);
        } else {
            core.playing = false;
            self.listener.on_ended();
        }
    }

    fn current_item_changed(self: &Arc<Self>, core: &mut Core) {
        if core.errored {
            return;
        }
        let Some(player) = core.player.clone() else { return };
        // SAFETY: AVPlayer's `currentItem` (nullable).
        let current: Option<Retained<AnyObject>> = unsafe { msg_send![&*player, currentItem] };
        let current = current.map(|c| ptr_of(&c));
        let is_next = core.next.as_ref().is_some_and(|n| Some(ptr_of(&n.item)) == current);
        if is_next {
            let observer = core.observer.clone();
            if let (Some(mut old), Some(observer)) = (core.current.take(), observer) {
                Self::unobserve(&observer, &mut old);
                Self::detach_outputs(&mut old);
            }
            self.stop_software();
            let mut next = core.next.take().expect("checked above");
            next.transition = true;
            self.is_file.store(next.is_file, Ordering::Relaxed);
            self.seekable_start.store(-1, Ordering::Relaxed);
            self.seekable_end.store(-1, Ordering::Relaxed);
            core.current = Some(next);
            core.buffering = false;
            // (the silences seen are the item before's, at its times)
            self.skipper.clear();
            self.set_fast(core, false);
            core.skip_after = now() + SKIP_SETTLE_S;
            self.apply_action_at_end(core);
            self.observe_current(core);
            self.install_effects(core);
            self.wake(core);
            media_log(|| "went on into the next item".into());
        } else if current.is_none() && core.next.is_some() {
            // The queued item couldn't play: the player dropped it.
            let next = core.next.take().expect("checked above");
            // SAFETY: AVPlayerItem's `error` (nullable).
            let error: Option<Retained<AnyObject>> = unsafe { msg_send![&*next.item, error] };
            self.fail_with_error(core, error.as_deref());
        }
    }

    fn queue_next(&self, core: &mut Core, uri: &str) {
        self.clear_next(core);
        match self.make_item(core, uri) {
            Ok(next) => {
                let Some(player) = core.player.clone() else { return };
                // SAFETY: AVQueuePlayer's `canInsertItem:afterItem:` and `insertItem:afterItem:` (nil: at the end).
                let inserted = unsafe {
                    let can: bool =
                        msg_send![&*player, canInsertItem: &*next.item, afterItem: Option::<&AnyObject>::None];
                    if can {
                        let _: () = msg_send![&*player, insertItem: &*next.item, afterItem: Option::<&AnyObject>::None];
                    }
                    can
                };
                if inserted {
                    core.next = Some(next);
                } else {
                    core.next_failure = Some((SessionErrorKind::Unknown, format!("AVFoundation can't queue {uri}")));
                }
            }
            Err(failure) => core.next_failure = Some(failure),
        }
        self.apply_action_at_end(core);
    }

    fn clear_next(&self, core: &mut Core) {
        core.next_failure = None;
        if let Some(mut next) = core.next.take() {
            Self::detach_outputs(&mut next);
            if let Some(player) = self.player(core) {
                // SAFETY: AVQueuePlayer's `removeItem:` (an item of its queue).
                let _: () = unsafe { msg_send![player, removeItem: &*next.item] };
            }
        }
        self.apply_action_at_end(core);
    }

    fn control_changed(&self, core: &mut Core) {
        if core.errored || !core.current.as_ref().is_some_and(|i| i.reported) {
            return;
        }
        let Some(player) = self.player(core) else { return };
        // SAFETY: AVPlayer's `timeControlStatus` (NSInteger) and `reasonForWaitingToPlay` (nullable NSString).
        let waiting = unsafe {
            let status: isize = msg_send![player, timeControlStatus];
            let reason: Option<Retained<NSString>> = msg_send![player, reasonForWaitingToPlay];
            status == WAITING_TO_PLAY
                && !reason.is_some_and(|r| r.isEqualToString(AVPlayerWaitingWithNoItemToPlayReason))
        };
        if waiting != core.buffering {
            core.buffering = waiting;
            self.listener.on_buffering(waiting);
        }
    }

    fn error_logged(&self, core: &mut Core) {
        if core.errored {
            return;
        }
        let Some(item) = core.current.as_ref() else { return };
        // SAFETY: AVPlayerItem's `errorLog` and its last event's status, domain, comment and URI.
        let (status, comment, uri) = unsafe {
            let log: Option<Retained<AnyObject>> = msg_send![&*item.item, errorLog];
            let events: Option<Retained<AnyObject>> = match log {
                Some(log) => msg_send![&*log, events],
                None => None,
            };
            let Some(event) = items(events.as_deref()).pop() else { return };
            let status: isize = msg_send![&*event, errorStatusCode];
            let comment = text(msg_send![&*event, errorComment]);
            let uri = text(msg_send![&*event, URI]);
            (status, comment, uri)
        };
        media_log(|| format!("error log {status} {comment} {uri}"));
        // An HTTP 4xx (as itself, or CoreMedia's -12938 "404" / -12939 / -12940): never retried.
        let refused = (400..500).contains(&status) || (-12940..=-12938).contains(&status);
        if !refused {
            return;
        }
        self.fail(core, SessionErrorKind::Source, format!("HTTP {status}: {comment} ({uri})"));
        if let Some(player) = self.player(core) {
            // SAFETY: AVPlayer's `pause`.
            let _: () = unsafe { msg_send![player, pause] };
        }
    }

    // ---- Frames, stats (the queue's tick) ----

    fn schedule_tick(self: &Arc<Self>, delay_ns: i64) {
        let shared = self.clone();
        let when = DispatchTime::NOW.time(delay_ns);
        let _ = self.queue.after(when, move || {
            let mut next = None;
            shared.on_queue_now(|s, core| {
                if core.errored {
                    core.ticking = false;
                    return;
                }
                s.tick(core);
                next = Some(if core.idle { IDLE_TICK_NS } else { TICK_NS });
            });
            match next {
                Some(delay) if !shared.released.load(Ordering::Acquire) => shared.schedule_tick(delay),
                _ => {}
            }
        });
    }

    /// A bridged DASH manifest's events playback crossed since the last tick, once each (a seek back starts over).
    fn deliver_bridged_events(&self, position: i64) {
        let Some(bridge) = self.bridge else { return };
        let from = self.events_from.swap(position, Ordering::Relaxed);
        if position < from {
            return;
        }
        for e in kompoz_media_engine::bridge::bridge_events(bridge) {
            if e.presentation_time_ms > from && e.presentation_time_ms <= position {
                self.listener.on_timed_metadata(e);
            }
        }
    }

    fn tick(self: &Arc<Self>, core: &mut Core) {
        let Some(player) = core.player.clone() else { return };
        if !core.current.as_ref().is_some_and(|i| i.reported) {
            return;
        }
        if !core.playing && !core.idle && now() > core.active_until {
            core.idle = true;
        }
        // SAFETY: AVPlayer's `currentTime`.
        let position: CMTime = unsafe { msg_send![&*player, currentTime] };
        if position.numeric() {
            self.position_ms.store(position.ms_down(), Ordering::Relaxed);
            self.skip_silence(core, position.ms_down());
            self.deliver_bridged_events(position.ms_down());
        }
        self.update_stats(core, position);
        let Some(item) = core.current.as_mut() else { return };
        let Some(output) = item.output.clone() else { return };
        let Some(sink) = &self.output else { return };
        // SAFETY: AVPlayerItemVideoOutput's item time for now and its new pixel buffer (a +1 CVPixelBuffer, released
        // by the CFRetained), read locked.
        unsafe {
            let at: CMTime = msg_send![&*output, itemTimeForHostTime: now()];
            let fresh: bool = msg_send![&*output, hasNewPixelBufferForItemTime: at];
            if !fresh {
                return;
            }
            let mut at_display = CMTime::INVALID;
            let buffer: *mut CVPixelBuffer =
                msg_send![&*output, copyPixelBufferForItemTime: at, itemTimeForDisplay: &mut at_display];
            let Some(buffer) = NonNull::new(buffer) else { return };
            let buffer = CFRetained::from_raw(buffer);
            let Some(mut frame) = gpu_frame(buffer, item.matrix) else { return };
            // (stage 17 V9) The container's colours: a camera's log named in its metadata, each frame's HDR10+.
            item.color.apply(&mut frame, at_display.numeric().then(|| at_display.ms_up() * 1000));
            let shown = frame.display_size;
            if shown != item.display {
                // An adaptive stream switched to a variant of another size or shape.
                media_log(|| format!("frames shown {}x{} (was {:?})", shown.0, shown.1, item.display));
                item.display = shown;
                self.listener.on_video_size(shown.0, shown.1);
            }
            if at_display.numeric() {
                self.presented_ms.store(at_display.ms_up().max(0), Ordering::Release);
            }
            self.rendered.fetch_add(1, Ordering::Relaxed);
            sink.publish_video(Arc::new(frame));
        }
    }

    fn update_stats(&self, core: &mut Core, position: CMTime) {
        let t = now();
        if t < core.next_stats_at || !position.numeric() {
            return;
        }
        core.next_stats_at = t + STATS_INTERVAL_S;
        // The variant playing: tracks reported again when it changes.
        let playing = core.current.as_ref().and_then(playing_variant);
        let switched = match core.current.as_mut() {
            Some(item) if playing.is_some() && playing != item.playing_variant => {
                item.playing_variant = playing;
                true
            }
            _ => false,
        };
        if switched {
            self.report_tracks(core);
        }
        let Some(item) = core.current.as_ref() else { return };
        let at = position.seconds();
        // SAFETY: AVPlayerItem's time ranges (NSValues of CMTimeRanges) and access log (events' dropped frames).
        unsafe {
            let loaded: Option<Retained<AnyObject>> = msg_send![&*item.item, loadedTimeRanges];
            let loaded: Vec<CMTimeRange> =
                items(loaded.as_deref()).iter().map(|v| msg_send![&**v, CMTimeRangeValue]).collect();
            // Buffered ahead: the loaded range holding the position.
            let mut ahead = 0i64;
            for r in &loaded {
                if r.start.seconds() <= at + 0.001 && at <= r.end_seconds() {
                    ahead = ((r.end_seconds() - at) * 1000.0) as i64;
                }
            }
            // A local file is all there: what remains of it is ahead.
            let duration = self.duration_ms.load(Ordering::Relaxed);
            let position_ms = position.ms_down();
            if ahead <= 0 && item.is_file && duration > position_ms {
                ahead = duration - position_ms;
            }
            self.buffered_ahead.store(ahead, Ordering::Relaxed);
            let log: Option<Retained<AnyObject>> = msg_send![&*item.item, accessLog];
            let events: Option<Retained<AnyObject>> = match log {
                Some(log) => msg_send![&*log, events],
                None => None,
            };
            let mut dropped = 0i64;
            for event in items(events.as_deref()) {
                let n: isize = msg_send![&*event, numberOfDroppedVideoFrames];
                if n > 0 {
                    dropped += n as i64;
                }
            }
            self.dropped.store(dropped, Ordering::Relaxed);
            if item.live {
                // The DVR window: from the first seekable range's start to the last one's end. AVPlayer's seekable
                // ranges stop three target durations before the live edge, yet it seeks exactly into what it has
                // loaded past them: the window reaches the end of that too.
                let seekable: Option<Retained<AnyObject>> = msg_send![&*item.item, seekableTimeRanges];
                let seekable: Vec<CMTimeRange> =
                    items(seekable.as_deref()).iter().map(|v| msg_send![&**v, CMTimeRangeValue]).collect();
                if let (Some(first), Some(last)) = (seekable.first(), seekable.last()) {
                    let mut end = (last.end_seconds() * 1000.0) as i64;
                    for r in &loaded {
                        end = end.max((r.end_seconds() * 1000.0) as i64);
                    }
                    self.seekable_start.store(first.start.ms_up(), Ordering::Relaxed);
                    self.seekable_end.store(end, Ordering::Relaxed);
                }
            }
        }
    }

    // ---- Release ----

    fn teardown(&self, core: &mut Core) {
        self.stop_software();
        let Some(observer) = core.observer.take() else { return };
        // SAFETY: the player's KVO registrations removed (made in `open`), the items' (`unobserve`), the outputs'
        // delegates let go of; the player paused, its seeks and loads cancelled and its queue emptied.
        unsafe {
            if let Some(player) = core.player.take() {
                if core.player_observed {
                    for (key, ctx) in [("timeControlStatus", &CONTROL_CONTEXT), ("currentItem", &CURRENT_ITEM_CONTEXT)]
                    {
                        let _: () = msg_send![
                            &*player,
                            removeObserver: &*observer,
                            forKeyPath: &*NSString::from_str(key),
                            context: kvo_context(ctx)
                        ];
                    }
                    core.player_observed = false;
                }
                let _: () = msg_send![&*player, pause];
                for item in core.current.iter().chain(core.next.iter()) {
                    let _: () = msg_send![&*item.item, cancelPendingSeeks];
                    let _: () = msg_send![&*item.asset, cancelLoading];
                }
                let _: () = msg_send![&*player, removeAllItems];
            }
            for mut item in core.current.take().into_iter().chain(core.next.take()) {
                Self::unobserve(&observer, &mut item);
                Self::detach_outputs(&mut item);
            }
            let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
            let _: () = msg_send![&*center, removeObserver: &*observer];
        }
    }
}

/// One opened source.
struct AvSession {
    shared: Arc<Shared>,
}

/// (stage 17 V7) A layer's address and an AVPlayerLayer, handed to the main queue.
struct MainThreadLayer(usize, Option<Retained<AnyObject>>);
// SAFETY: only used on the main queue (a layer's address, an AVPlayerLayer made and added there).
unsafe impl Send for MainThreadLayer {}

/// (stage 17 V7) The AVPlayerLayer showing a session's player in a native layer (each session's own, by its
/// address), on the main thread.
static NATIVE_LAYERS: std::sync::Mutex<Vec<(usize, MainThreadLayer)>> = std::sync::Mutex::new(Vec::new());

/// (stage 19) A session's AVPictureInPictureController and the AVPlayerLayer made for it (none: its native layer's),
/// on the main thread.
struct MainThreadPip {
    controller: Retained<AnyObject>,
    layer: Option<Retained<AnyObject>>,
}
// SAFETY: only used on the main queue.
unsafe impl Send for MainThreadPip {}

/// (stage 19) Each session's picture-in-picture (by its address).
static PIP_CONTROLLERS: std::sync::Mutex<Vec<(usize, MainThreadPip)>> = std::sync::Mutex::new(Vec::new());

#[link(name = "AVKit", kind = "framework")]
unsafe extern "C" {}

/// (stage 19) The session's picture-in-picture let go (on the main thread): its controller, the layer made for it
/// out of the window.
fn pip_let_go(key: usize) {
    let mut all = PIP_CONTROLLERS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(i) = all.iter().position(|(k, _)| *k == key) {
        let (_, pip) = all.remove(i);
        if let Some(layer) = pip.layer {
            // SAFETY: the AVPlayerLayer added to the window's view (main thread).
            let _: () = unsafe { msg_send![&*layer, removeFromSuperlayer] };
        }
    }
}

/// (stage 19) AVKit's picture-in-picture for `player` (on the main thread): an AVPictureInPictureController of the
/// session's native layer's AVPlayerLayer, else of one made for it under the key window's content (AVKit asks for a
/// layer in a window; the app's Metal layer covers it), its delegate the session's observer; started once AVKit says
/// it is possible (asked again for a second while the layer's first frame comes), or stopped.
fn pip_set(key: usize, player: Retained<AnyObject>, observer: Retained<Observer>, active: bool, tries: u32) {
    let mut all = PIP_CONTROLLERS.lock().unwrap_or_else(|e| e.into_inner());
    if !active {
        if let Some((_, pip)) = all.iter().find(|(k, _)| *k == key) {
            // SAFETY: AVPictureInPictureController's `stopPictureInPicture` (its delegate told as it stops).
            let _: () = unsafe { msg_send![&*pip.controller, stopPictureInPicture] };
        }
        return;
    }
    if !all.iter().any(|(k, _)| *k == key) {
        let native = NATIVE_LAYERS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, l)| l.1.clone());
        // SAFETY: AppKit's key window (main thread), its content view's layer; an AVPlayerLayer of the player
        // framed to it, added under its other layers; AVKit's controller of it, its delegate set.
        unsafe {
            let (layer, made) = match native {
                Some(layer) => (layer, None),
                None => {
                    let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
                    let window: Option<Retained<AnyObject>> = msg_send![&*app, keyWindow];
                    let window = match window {
                        Some(w) => Some(w),
                        None => msg_send![&*app, mainWindow],
                    };
                    let view: Option<Retained<AnyObject>> = match &window {
                        Some(w) => msg_send![&**w, contentView],
                        None => None,
                    };
                    let host: Option<Retained<AnyObject>> = match &view {
                        Some(v) => msg_send![&**v, layer],
                        None => None,
                    };
                    let Some(host) = host else {
                        media_log(|| "picture-in-picture: no window to show the video's layer in".into());
                        return;
                    };
                    let layer: Retained<AnyObject> = msg_send![class!(AVPlayerLayer), playerLayerWithPlayer: &*player];
                    let bounds: objc2_foundation::NSRect = msg_send![&*host, bounds];
                    let _: () = msg_send![&*layer, setFrame: bounds];
                    let _: () = msg_send![&*host, insertSublayer: &*layer, atIndex: 0u32];
                    (layer.clone(), Some(layer))
                }
            };
            let controller: Option<Retained<AnyObject>> =
                msg_send![msg_send![class!(AVPictureInPictureController), alloc], initWithPlayerLayer: &*layer];
            let Some(controller) = controller else {
                if let Some(made) = made {
                    let _: () = msg_send![&*made, removeFromSuperlayer];
                }
                return;
            };
            let _: () = msg_send![&*controller, setDelegate: &*observer];
            all.push((key, MainThreadPip { controller, layer: made }));
        }
    }
    let Some((_, pip)) = all.iter().find(|(k, _)| *k == key) else { return };
    // SAFETY: AVPictureInPictureController's `isPictureInPicturePossible` and `startPictureInPicture`.
    let possible: bool = unsafe { msg_send![&*pip.controller, isPictureInPicturePossible] };
    if possible {
        // SAFETY: as above.
        let _: () = unsafe { msg_send![&*pip.controller, startPictureInPicture] };
        return;
    }
    drop(all);
    if tries >= 10 {
        media_log(|| "picture-in-picture: AVKit says it isn't possible now".into());
        pip_let_go(key);
        return;
    }
    // (a layer just made shows its first frame soon: asked again in 100 ms)
    let handed = (MainThreadLayer(0, Some(player)), Handed(Some(Retained::into_super(Retained::into_super(observer)))));
    let _ = DispatchQueue::main().after(DispatchTime::NOW.time(100_000_000), move || {
        let (player, observer) = handed;
        let (Some(player), Some(observer)) = (player.1, observer.0) else { return };
        // SAFETY: the session's observer, handed back as what it is.
        let observer: Retained<Observer> = unsafe { Retained::cast_unchecked(observer) };
        pip_set(key, player, observer, true, tries + 1);
    });
}

impl PlaybackSession for AvSession {
    /// (stage 19) AVKit's picture-in-picture (the system's window showing the video alone), where the Mac has it
    /// and the session has a picture.
    fn picture_in_picture_supported(&self) -> bool {
        // SAFETY: AVPictureInPictureController's class method (macOS 10.15).
        !self.shared.audio_only
            && unsafe { msg_send![class!(AVPictureInPictureController), isPictureInPictureSupported] }
    }

    fn set_picture_in_picture(&self, active: bool) {
        let key = Arc::as_ptr(&self.shared) as usize;
        self.shared.on_queue(move |s, core| {
            let (Some(player), Some(observer)) = (s.player(core).map(|p| p.retain()), core.observer.clone()) else {
                return;
            };
            let handed =
                (MainThreadLayer(0, Some(player)), Handed(Some(Retained::into_super(Retained::into_super(observer)))));
            DispatchQueue::main().exec_async(move || {
                let (player, observer) = handed;
                let (Some(player), Some(observer)) = (player.1, observer.0) else { return };
                // SAFETY: the session's observer, handed back as what it is.
                let observer: Retained<Observer> = unsafe { Retained::cast_unchecked(observer) };
                pip_set(key, player, observer, active, 0);
            });
        });
    }

    /// (stage 17 V7) A native layer (a Core Animation layer under the app's Metal layer, the app's translucent
    /// drawing over it blended with it): an AVPlayerLayer of the session's player added to it, filling it, the
    /// picture stretched to it (stage 18: its gravity Resize — the layer is the picture's shape as the app lays it
    /// out, its content scale applied), composited by the system; none: taken out. Made on the main queue once the
    /// player is there.
    fn set_native_surface(&self, surface: Option<kompoz_media_engine::NativeVideoSurface>) -> bool {
        let host = match surface {
            Some(kompoz_media_engine::NativeVideoSurface::AppKit { layer }) => Some(layer),
            None => None,
            Some(_) => return false,
        };
        let key = Arc::as_ptr(&self.shared) as usize;
        self.shared.on_queue(move |s, core| {
            let player = s.player(core).map(|p| p.retain());
            let handed = MainThreadLayer(host.unwrap_or(0), player);
            DispatchQueue::main().exec_async(move || {
                let handed = handed;
                let mut layers = NATIVE_LAYERS.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(i) = layers.iter().position(|(k, _)| *k == key) {
                    let (_, old) = layers.remove(i);
                    if let Some(old) = old.1 {
                        // SAFETY: the AVPlayerLayer added before, out of its superlayer.
                        let _: () = unsafe { msg_send![&*old, removeFromSuperlayer] };
                    }
                }
                let (Some(player), true) = (handed.1, handed.0 != 0) else { return };
                // SAFETY: AVPlayerLayer made for the player (on the main thread), framed to the host layer (alive
                // while its native layer is: the composable tells none before it goes) and added to it.
                unsafe {
                    let host = handed.0 as *mut AnyObject;
                    let layer: Retained<AnyObject> = msg_send![class!(AVPlayerLayer), playerLayerWithPlayer: &*player];
                    let bounds: objc2_foundation::NSRect = msg_send![host, bounds];
                    let _: () = msg_send![&*layer, setFrame: bounds];
                    let _: () = msg_send![&*layer, setVideoGravity: AVLayerVideoGravityResize];
                    let _: () = msg_send![host, addSublayer: &*layer];
                    layers.push((key, MainThreadLayer(handed.0, Some(layer))));
                }
            });
        });
        true
    }

    fn play(&self) {
        self.shared.on_queue(|s, core| {
            if !core.errored {
                s.play(core);
            }
        });
    }

    fn pause(&self) {
        self.shared.on_queue(|s, core| {
            if !core.errored {
                s.pause(core);
            }
        });
    }

    fn seek_to(&self, position_ms: i64) {
        // The position reads the target from the call on, before the queue gets to it.
        self.shared.position_ms.store(position_ms, Ordering::Relaxed);
        self.shared.on_queue(move |s, core| {
            if !core.errored {
                s.seek(core, position_ms);
            }
        });
    }

    fn set_seek_mode(&self, mode: SeekMode) {
        let closest = mode == SeekMode::CLOSEST_SYNC;
        self.shared.on_queue(move |_, core| core.closest_sync = closest);
    }

    fn seeks_to_key_frames(&self) -> bool {
        true
    }

    fn set_volume(&self, volume: f32) {
        self.shared.on_queue(move |s, core| {
            if let Some(player) = s.player(core) {
                // SAFETY: AVPlayer's `setVolume:` (a float).
                let _: () = unsafe { msg_send![player, setVolume: volume] };
            }
        });
    }

    fn set_rate(&self, rate: f32) {
        self.shared.on_queue(move |s, core| s.set_rate(core, rate));
    }

    fn set_preserves_pitch(&self, preserves: bool) {
        self.shared.on_queue(move |s, core| s.set_preserves_pitch(core, preserves));
    }

    fn set_skip_silence(&self, skip: bool) {
        self.shared.skipper.set_enabled(skip);
        if skip {
            self.shared.effects_wanted.store(true, Ordering::Release);
            self.shared.on_queue(|s, core| s.install_effects(core));
        }
    }

    fn skips_silence(&self) -> bool {
        true
    }

    /// Taken by the taps from their next buffer on, wherever the queue is.
    fn set_audio_effects(&self, loudness_gain_db: f32, bands: &[EqualizerBand]) {
        self.shared.effects.set(loudness_gain_db, bands);
        self.shared.effects_wanted.store(true, Ordering::Release);
        self.shared.on_queue(|s, core| s.install_effects(core));
    }

    fn output_level_db(&self) -> Option<f32> {
        self.shared.effects.level_db()
    }

    fn loops_natively(&self) -> bool {
        true
    }

    fn set_looping(&self, looping: bool) {
        self.shared.on_queue(move |s, core| {
            core.looping = looping;
            s.apply_action_at_end(core);
        });
    }

    fn queues_next(&self) -> bool {
        true
    }

    fn queue_next(&self, uri: &str) {
        let uri = uri.to_string();
        self.shared.on_queue(move |s, core| s.queue_next(core, &uri));
    }

    fn clear_next(&self) {
        self.shared.on_queue(|s, core| s.clear_next(core));
    }

    fn select_track(&self, id: &str) {
        let id = id.to_string();
        self.shared.on_queue(move |s, core| s.select_track(core, &id));
    }

    fn clear_track_selection(&self, r#type: TrackType) {
        self.shared.on_queue(move |s, core| s.clear_track_selection(core, r#type));
    }

    fn position_ms(&self) -> i64 {
        // The queue's cached value: a getter never waits on AVFoundation.
        self.shared.position_ms.load(Ordering::Relaxed)
    }

    fn seekable_ms(&self) -> Option<RangeInclusive<i64>> {
        let start = self.shared.seekable_start.load(Ordering::Relaxed);
        let end = self.shared.seekable_end.load(Ordering::Relaxed);
        (start >= 0 && end > start).then_some(start..=end)
    }

    fn displayed_frame_ms(&self) -> Option<i64> {
        if let Some(v) = self.shared.software() {
            return v.displayed_us().map(|us| us / 1000);
        }
        let shown = self.shared.presented_ms.load(Ordering::Acquire);
        (shown >= 0).then_some(shown)
    }

    fn stats(&self) -> PlaybackStats {
        let s = &self.shared;
        if let Some(v) = s.software() {
            let st = v.stats();
            return PlaybackStats {
                rendered_frames: st.shown as i64,
                dropped_frames: st.dropped as i64,
                buffered_ahead_ms: s.buffered_ahead.load(Ordering::Relaxed),
            };
        }
        PlaybackStats {
            rendered_frames: s.rendered.load(Ordering::Relaxed),
            dropped_frames: s.dropped.load(Ordering::Relaxed),
            buffered_ahead_ms: s.buffered_ahead.load(Ordering::Relaxed),
        }
    }

    fn video_output(&self) -> Option<VideoOutput> {
        self.shared.output.clone()
    }

    fn release(&self) {
        let shared = self.shared.clone();
        // Synchronous on the queue: a job in flight finishes first, none reports afterwards.
        self.shared.queue.exec_sync(move || {
            autoreleasepool(|_| {
                if shared.released.swap(true, Ordering::AcqRel) {
                    return;
                }
                let mut core = lock(&shared.core);
                if let Err(e) = catch(|| shared.teardown(&mut core)) {
                    media_log(|| format!("release threw {e}"));
                }
            });
        });
        if let Some(output) = &self.shared.output {
            output.clear();
        }
        // (stage 19: its picture-in-picture closed with it)
        let key = Arc::as_ptr(&self.shared) as usize;
        DispatchQueue::main().exec_async(move || pip_let_go(key));
        if let Some(bridge) = self.shared.bridge {
            kompoz_media_engine::bridge::close_bridge(bridge);
        }
    }
}

impl Drop for AvSession {
    fn drop(&mut self) {
        self.release();
    }
}

/// macOS's engine: AVFoundation's AVQueuePlayer for each session (an audio player's without a picture); KompozR's
/// own engine for the files AVFoundation doesn't open.
pub struct AvEngine {
    audio_only: bool,
    mode: ExtensionRendererMode,
    config: EngineConfig,
}

impl AvEngine {
    /// An engine whose sessions play without their picture when `audio_only`.
    pub fn new(audio_only: bool) -> AvEngine {
        AvEngine::with_config(&EngineConfig { audio_only, ..EngineConfig::default() })
    }

    /// (stage 18) An engine made for `config` (its sound only, and whether KompozR's decoders show a picture).
    pub fn with_config(config: &EngineConfig) -> AvEngine {
        AvEngine { audio_only: config.audio_only, mode: config.extension_renderer_mode, config: *config }
    }
}

/// (stage 18) Whether `uri` names a file AVFoundation doesn't open and KompozR's own engine plays: a local file by
/// its first bytes, a URL by its extension.
fn foreign_file(uri: &str) -> bool {
    let head = match kompoz_media_engine::http::local_path(uri) {
        Some(path) => {
            use std::io::Read;
            let mut head = [0u8; 16];
            let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
            head[..n].to_vec()
        }
        None => Vec::new(),
    };
    let path = uri.split(['?', '#']).next().unwrap_or(uri);
    let extension = path.rsplit_once('.').map_or("", |(_, e)| e);
    let extension = if extension.contains('/') { "" } else { extension };
    software_choice::foreign_container(&head, extension)
}

/// (stage 18) Whether a local file AVFoundation opens has a sound KompozR's own engine plays instead
/// ([`software_choice::own_engine_for_sound`]), as KompozR's demuxer reads it (a URL: AVPlayer's; an Ogg or WebM
/// URL is told by [`foreign_file`]).
fn own_sound_file(uri: &str, mode: ExtensionRendererMode, audio_only: bool) -> bool {
    let Some(path) = kompoz_media_engine::http::local_path(uri) else { return false };
    let Some(demuxer) = std::fs::File::open(path).ok().and_then(|f| VideoDemuxer::open(Box::new(f))) else {
        return false;
    };
    software_choice::own_engine_for_sound(demuxer.info(), mode, audio_only, system_sound)
}

impl PlaybackEngine for AvEngine {
    fn open(
        &self,
        uri: &str,
        listener: SessionListener,
        headers: &BTreeMap<String, String>,
    ) -> Rc<dyn PlaybackSession> {
        let id = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
        let queue = DispatchQueue::new(&format!("plyg.kompozr.media.{id}"), DispatchQueueAttr::SERIAL);
        // (stage 17 V6a) A stored download plays from the device; DASH and Smooth Streaming (which AVFoundation
        // doesn't play) through the bridge, as HLS on loopback (it sends the headers).
        let playable = kompoz_media_engine::downloads::playable_uri(uri);
        let (uri, headers, bridge) = if kompoz_media_engine::bridge::bridges_uri(&playable) {
            match kompoz_media_engine::bridge::bridge_url(&playable, headers) {
                Ok((bridge, url)) => (url, BTreeMap::new(), Some(bridge)),
                Err(why) => {
                    listener.on_error(SessionErrorKind::Unknown, why);
                    return Rc::new(kompoz_media_engine::engine::FailedSession);
                }
            }
        } else {
            (playable, headers.clone(), None)
        };
        let uri = uri.as_str();
        let headers = &headers;
        // (stage 18) Matroska / WebM, Ogg, IVF: KompozR's own engine, its picture and its sound (AVFoundation reads
        // none of them), the sound on Core Audio's output; a file AVFoundation opens of a sound AudioToolbox doesn't
        // decode (Vorbis in MP4…) too, when that engine plays all of it (software_choice's docs)
        if self.mode != ExtensionRendererMode::OFF
            && bridge.is_none()
            && (foreign_file(uri) || own_sound_file(uri, self.mode, self.audio_only))
        {
            media_log(|| format!("open {uri}: KompozR's own engine"));
            return SoftwareEngine::new(&self.config)
                .with_sound_output(super::sound_output::opener())
                .open(uri, listener, headers);
        }
        let shared = Arc::new(Shared {
            queue,
            listener,
            output: (!self.audio_only).then(VideoOutput::new),
            audio_only: self.audio_only,
            headers: headers.clone(),
            core: Mutex::new(Core {
                observer: None,
                player: None,
                player_observed: false,
                current: None,
                next: None,
                next_failure: None,
                errored: false,
                buffering: false,
                looping: false,
                playing: false,
                idle: false,
                ticking: false,
                active_until: 0.0,
                rate: 1.0,
                seek_token: 0,
                closest_sync: false,
                preserves_pitch: true,
                next_stats_at: 0.0,
                skip_after: 0.0,
                fast: false,
            }),
            released: AtomicBool::new(false),
            position_ms: AtomicI64::new(0),
            presented_ms: AtomicI64::new(-1),
            rendered: AtomicI64::new(0),
            dropped: AtomicI64::new(0),
            buffered_ahead: AtomicI64::new(0),
            seekable_start: AtomicI64::new(-1),
            seekable_end: AtomicI64::new(-1),
            is_file: AtomicBool::new(false),
            duration_ms: AtomicI64::new(0),
            effects: AudioEffects::new(),
            skipper: SilenceSkipper::new(),
            effects_wanted: AtomicBool::new(false),
            bridge,
            events_from: AtomicI64::new(-1),
            mode: self.mode,
            software: Mutex::new(None),
            software_epoch: AtomicU64::new(0),
        });
        let observer = Observer::new(Arc::downgrade(&shared));
        let uri = uri.to_string();
        media_log(|| format!("open {uri} audio_only={}", self.audio_only));
        let handed = HandedObserver(observer);
        shared.on_queue(move |s, core| {
            let handed = handed;
            core.observer = Some(handed.0);
            s.open(core, &uri);
        });
        Rc::new(AvSession { shared })
    }

    fn frame_decoder(&self) -> Option<FrameDecoder> {
        Some(Arc::new(decode_frame))
    }
}

/// The observer handed to the queue that keeps it.
struct HandedObserver(Retained<Observer>);
// SAFETY: an NSObject subclass whose ivars (a Weak of a Send + Sync value) may be used from any thread; it is only
// touched on the queue from here on.
unsafe impl Send for HandedObserver {}

/// The frame of `uri` containing `position_ms`, turned as displayed (an image generator of its own, zero
/// tolerance: the frame containing the time, not the nearest key frame).
fn decode_frame(uri: &str, position_ms: i64, headers: &BTreeMap<String, String>) -> Option<VideoFrame> {
    // (stage 18) What AVFoundation doesn't decode (a file it doesn't open, a picture VideoToolbox doesn't decode):
    // KompozR's decoders.
    av_decode_frame(uri, position_ms, headers).or_else(|| {
        let source = software_choice::byte_source(uri, headers)?;
        kompoz_media_engine::software_video::decode_frame(source, position_ms.max(0) * 1000)
    })
}

/// The frame AVFoundation decodes (module docs of [`decode_frame`]).
fn av_decode_frame(uri: &str, position_ms: i64, headers: &BTreeMap<String, String>) -> Option<VideoFrame> {
    autoreleasepool(|_| {
        let url = url_of(uri).ok()?;
        if let Some(path) = file_path(&url)
            && !std::path::Path::new(&path).exists()
        {
            return None;
        }
        let asset = asset_of(&url, headers);
        let decoded = catch(|| {
            // SAFETY: AVAssetImageGenerator's constructor, setters (BOOL, CMTimes) and its synchronous copy (a +1
            // CGImage or null, the error left autoreleased); the image drawn into a bitmap context of ours over
            // `pixels`, which outlives it, then released.
            unsafe {
                let generator: Retained<AnyObject> =
                    msg_send![class!(AVAssetImageGenerator), assetImageGeneratorWithAsset: &*asset];
                let _: () = msg_send![&*generator, setAppliesPreferredTrackTransform: true];
                // (the picture as shown: its pixels' aspect ratio and clean aperture applied, an anamorphic one stretched)
                let _: () = msg_send![&*generator, setApertureMode: AVAssetImageGeneratorApertureModeCleanAperture];
                let _: () = msg_send![&*generator, setRequestedTimeToleranceBefore: CMTime::ZERO];
                let _: () = msg_send![&*generator, setRequestedTimeToleranceAfter: CMTime::ZERO];
                let mut actual = CMTime::INVALID;
                let mut error: *mut AnyObject = std::ptr::null_mut();
                let image: *mut CGImage = msg_send![
                    &*generator,
                    copyCGImageAtTime: CMTime::from_ms(position_ms.max(0)),
                    actualTime: &mut actual,
                    error: &mut error
                ];
                if image.is_null() {
                    return None;
                }
                let (w, h) = (CGImageGetWidth(image), CGImageGetHeight(image));
                let mut pixels = vec![0u8; w * h * 4];
                let space = CGColorSpaceCreateDeviceRGB();
                let context = CGBitmapContextCreate(pixels.as_mut_ptr().cast(), w, h, 8, w * 4, space, RGBA_BITMAP);
                CGColorSpaceRelease(space);
                let drawn = !context.is_null();
                if drawn {
                    CGContextDrawImage(context, CGRect { x: 0.0, y: 0.0, width: w as f64, height: h as f64 }, image);
                    CGContextRelease(context);
                }
                CGImageRelease(image);
                if !drawn || w == 0 || h == 0 {
                    return None;
                }
                // (an opaque video frame: premultiplied is straight)
                for px in pixels.as_chunks_mut::<4>().0 {
                    px[3] = 255;
                }
                Some(VideoFrame::new(w as i32, h as i32, pixels))
            }
        });
        decoded.ok().flatten()
    })
}

/// macOS's media engine, set as the platform starts (on the main thread): AVFoundation, always there;
/// `KOMPOZ_MEDIA=0` turns playback off (every open failing with an error saying so). The media modules fetch their
/// side files (subtitles) with the images' HTTP client.
pub fn install_media_engine() {
    set_media_http_client(Some(kompoz_platform_sys::http::http_get));
    // (stage 17 V6a) The downloads, fetched with NSURLSession (the adaptive streams' formats, which the bridge reads
    // DASH and Smooth Streaming with, are their libraries', registered as they are linked).
    crate::downloads::install_desktop_downloads(Arc::new(super::http::NsHttp));
    set_playback_engine_factory(Some(Rc::new(|config: &EngineConfig| {
        if std::env::var_os("KOMPOZ_MEDIA").is_some_and(|v| v == "0") {
            return Rc::new(UnavailableEngine::new("media playback was turned off (KOMPOZ_MEDIA=0)"))
                as Rc<dyn PlaybackEngine>;
        }
        Rc::new(AvEngine::with_config(config)) as Rc<dyn PlaybackEngine>
    })));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_round_as_frames_are_named() {
        let t = CMTime { value: 1001, timescale: 30000, flags: TIME_VALID, epoch: 0 };
        assert_eq!(t.ms_down(), 33);
        assert_eq!(t.ms_up(), 34);
        assert_eq!(CMTime::INVALID.ms_up(), -1);
        assert_eq!(CMTime::from_ms(2_000).ms_down(), 2_000);
        let indefinite = CMTime { value: 0, timescale: 0, flags: TIME_VALID | TIME_INDEFINITE, epoch: 0 };
        assert!(indefinite.indefinite() && !indefinite.numeric());
    }

    #[test]
    fn quarter_turns_turn_the_picture() {
        // A 2 × 1 picture turned a quarter clockwise: 1 × 2, its left end on top (a frame's one quarter turn).
        let quarter = quarter_turns(&CGAffineTransform { a: 0.0, b: 1.0, c: -1.0, d: 0.0, tx: 1.0, ty: 0.0 });
        assert_eq!(turned_size(2, 1, quarter), (1, 2));
        assert_eq!(orientation(quarter), (1, false));
        assert_eq!(orientation([1, 0, 0, 1]), (0, false));
        assert_eq!(orientation([-1, 0, 0, -1]), (2, false));
        assert_eq!(orientation([-1, 0, 0, 1]), (0, true));
        // Not a quarter turn: the identity.
        assert_eq!(
            quarter_turns(&CGAffineTransform { a: 0.7, b: 0.7, c: -0.7, d: 0.7, tx: 0.0, ty: 0.0 }),
            [1, 0, 0, 1]
        );
    }
}
