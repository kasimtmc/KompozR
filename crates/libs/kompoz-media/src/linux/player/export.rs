//! (stage 20) The media transformer's side on Linux (kompoz-media-engine's `ExportPlatform`), on GStreamer as the
//! player loads it (`dlopen`: without GStreamer every export fails saying so, and nothing encodes).
//!
//! - **Decoding** — a pipeline of its own per track: `uridecodebin`, the wanted stream into an app sink, the others
//!   exposed undecoded (`autoplug-select`) into fake sinks. Video comes picture by picture as the player's frames
//!   do ([`sample_frame`]): the decoder's dmabufs or CUDA memory where the renderer takes them (`hardware_frames`),
//!   else planes in memory in a format the renderer converts on the GPU; turned as the stream's orientation tag
//!   says, its container's colours applied. Sound comes as interleaved 32-bit floats at the stream's rate and
//!   channels. The app sinks hold a few buffers: the decoders run as far ahead as that while the export draws.
//! - **Encoding** — the encoders the system has, probed in the registry: hardware ones first (VA-API, NVIDIA's,
//!   Intel's Quick Sync, V4L2), then x264 / x265 / OpenH264; AAC (fdk-aac, libav's, VisualOn's, FAAC) and Opus. An
//!   element that can't start here (a VA-API driver without the profile, NVIDIA's without a GPU) doesn't count, and a
//!   hardware one is tried on a test picture of the output's size before it is used.
//! - **Writing** — `appsrc ! videoconvert ! <encoder> ! <parser> ! queue ! mp4mux` (`qtmux` where there is no
//!   `mp4mux`), the sound likewise; the pictures in the layout GStreamer gives NV12 and P010 by default, timestamped
//!   with the export's times, the turn written as the stream's `image-orientation` tag (mp4mux's track matrix). The
//!   queues before the muxer hold what one encoder has while the other's delay (x264's look-ahead) passes, so the
//!   export's pictures and sound can't wait on each other; the sources hold a few pictures and 10 s of sound, the
//!   export waiting while they are full. The end: end of stream on both, the muxer's end of stream awaited.
//!
//! GStreamer's errors become the messages of the transformer's error codes (the decoders' `ERROR_CODE_DECODING_*`,
//! the encoders' and the muxer's), a missing plugin named. Everything here runs on the export's thread (the
//! transformer's own); GStreamer's streaming threads are its pipelines'.

use super::*;
use crate::color::MediaColor;
use kompoz_media_engine::export::{
    AudioDecoder, AudioEncoding, ExportPlatform, MediaSink, PcmFormat, SinkOutput, SinkResult, SinkSettings,
    VideoDecoder, VideoEncoding, VideoTrackInfo, YuvLayout,
};
use kompoz_media_engine::fragmented_mp4::FragmentedMp4Muxer;
use kompoz_media_engine::mp4::{self, Codec, TrackConfig};
use std::cell::Cell;
use std::collections::VecDeque;

const SEEK_SNAP_BEFORE: c_uint = 32;
const AUTOPLUG_SELECT_TRY: c_int = 0;
const AUTOPLUG_SELECT_EXPOSE: c_int = 1;
/// The application message `no-more-pads` posts when the wanted stream isn't there.
const NO_STREAM: &CStr = c"kompoz-export-no-stream";

/// The time a decoder may go without a buffer before the export is said to be stuck.
const STALL: Duration = Duration::from_secs(60);
/// How long a pipeline may take to preroll (open a file, find its streams and decoders, decode its first frame).
const PREROLL: Duration = Duration::from_secs(30);

// ---- What can be said without GStreamer (unit tested) ----

/// Media3's MIME type of a stream GStreamer's caps name (`video/x-h264`), `mpegversion` for `video/mpeg`.
pub(super) fn codec_mime(caps_name: &str, mpegversion: Option<i32>) -> String {
    match (caps_name, mpegversion) {
        ("video/x-h264", _) => "video/avc",
        ("video/x-h265", _) => "video/hevc",
        ("video/x-h266", _) => "video/vvc",
        ("video/x-vp8", _) => "video/x-vnd.on2.vp8",
        ("video/x-vp9", _) => "video/x-vnd.on2.vp9",
        ("video/x-av1", _) => "video/av01",
        ("video/x-theora", _) => "video/theora",
        ("video/mpeg", Some(4)) => "video/mp4v-es",
        ("video/mpeg", Some(1 | 2)) => "video/mpeg2",
        ("video/x-raw", _) => "video/raw",
        ("audio/mpeg", Some(4 | 2)) => "audio/mp4a-latm",
        ("audio/mpeg", Some(1)) => "audio/mpeg",
        ("audio/x-opus", _) => "audio/opus",
        ("audio/x-vorbis", _) => "audio/vorbis",
        ("audio/x-flac", _) => "audio/flac",
        (other, _) => other,
    }
    .to_string()
}

/// The encoder elements that make `mime`, in the order they are tried: hardware ones first.
pub(super) fn encoder_candidates(mime: &str) -> &'static [&'static str] {
    match mime {
        "video/avc" => &[
            "vah264enc",
            "vah264lpenc",
            "vaapih264enc",
            "nvh264enc",
            "qsvh264enc",
            "v4l2h264enc",
            "x264enc",
            "openh264enc",
        ],
        "video/hevc" => {
            &["vah265enc", "vah265lpenc", "vaapih265enc", "nvh265enc", "qsvh265enc", "v4l2h265enc", "x265enc"]
        }
        "audio/mp4a-latm" => &["fdkaacenc", "avenc_aac", "voaacenc", "faac"],
        "audio/opus" => &["opusenc"],
        _ => &[],
    }
}

/// Whether an encoder element is a device's (tried on a test picture before it is used).
pub(super) fn is_hardware(encoder: &str) -> bool {
    ["va", "nv", "qsv", "v4l2"].iter().any(|p| encoder.starts_with(p))
}

/// The caps between `videoconvert` and the encoder: 8-bit 4:2:0 for SDR, 10-bit for HDR (else an encoder that takes
/// both may be given 8 bits and write Main 10 of 8-bit pictures, or refuse).
pub(super) fn video_input_caps(ten_bit: bool) -> &'static str {
    if ten_bit {
        "video/x-raw,format=(string){ P010_10LE, I420_10LE }"
    } else {
        "video/x-raw,format=(string){ NV12, I420 }"
    }
}

/// The parser between an encoder of `mime` and the muxer (the stream as mp4mux takes it).
pub(super) fn parser_of(mime: &str) -> &'static str {
    match mime {
        "video/avc" => "h264parse",
        "video/hevc" => "h265parse",
        "audio/mp4a-latm" => "aacparse",
        "audio/opus" => "opusparse",
        _ => "identity",
    }
}

/// The bits a second a video is encoded at where the export doesn't say: about 0.1 bit a pixel for H.264 (6 Mbit/s
/// at 1080p30), two thirds of it for HEVC, a quarter more for HDR.
pub(super) fn default_video_bitrate(width: i32, height: i32, frame_rate: f32, hevc: bool, hdr: bool) -> u32 {
    let mut bpp = if hevc { 0.067 } else { 0.1 };
    if hdr {
        bpp *= 1.25;
    }
    let bits = width.max(1) as f64 * height.max(1) as f64 * frame_rate.clamp(1.0, 240.0) as f64 * bpp;
    bits.clamp(200_000.0, 200_000_000.0) as u32
}

/// The interval of the video's key frames where the output doesn't ask for one (a fragmented one does).
pub(super) const KEY_FRAME_INTERVAL_US: i64 = 2_000_000;

/// The properties an encoder element is set up with (as text: `gst_util_set_object_arg`), its bitrate in its own
/// unit, a key frame every `key_frame_interval_us`.
pub(super) fn encoder_settings(
    encoder: &str,
    bitrate: u32,
    frame_rate: f32,
    key_frame_interval_us: i64,
) -> Vec<(&'static str, String)> {
    let frames = frame_rate.clamp(1.0, 240.0) as f64 * key_frame_interval_us.max(1) as f64 / 1e6;
    let gop = (frames.round() as u32).max(1).to_string();
    let kbps = (bitrate / 1000).max(1).to_string();
    let bps = bitrate.to_string();
    match encoder {
        "x264enc" | "x265enc" | "vah264enc" | "vah264lpenc" | "vah265enc" | "vah265lpenc" => {
            vec![("bitrate", kbps), ("key-int-max", gop)]
        }
        "vaapih264enc" | "vaapih265enc" => vec![("bitrate", kbps), ("keyframe-period", gop)],
        "nvh264enc" | "nvh265enc" | "qsvh264enc" | "qsvh265enc" => vec![("bitrate", kbps), ("gop-size", gop)],
        "openh264enc" => vec![("bitrate", bps), ("gop-size", gop)],
        "fdkaacenc" | "avenc_aac" | "voaacenc" | "faac" | "opusenc" => vec![("bitrate", bps)],
        _ => Vec::new(),
    }
}

/// (stage 20) The caps an encoded stream is taken in for KompozR's fragmented MP4 muxer (after its parser): H.264
/// and HEVC as MP4 holds them (length-prefixed access units, the decoder configuration record as `codec_data`),
/// AAC raw (its AudioSpecificConfig as `codec_data`); Opus as its parser gives it.
pub(super) fn fragment_caps(mime: &str) -> &'static str {
    match mime {
        "video/avc" => "video/x-h264,stream-format=(string)avc,alignment=(string)au",
        "video/hevc" => "video/x-h265,stream-format=(string)hvc1,alignment=(string)au",
        "audio/mp4a-latm" => "audio/mpeg,mpegversion=(int)4,stream-format=(string)raw",
        _ => "",
    }
}

/// How the sink takes pictures: GStreamer's default NV12 / P010 layout (rows 4-byte aligned, the chroma plane after
/// the luma's rows rounded up to even), what its caps then say without a video meta.
pub(super) fn sink_layout(width: i32, height: i32, ten_bit: bool) -> YuvLayout {
    let bytes = if ten_bit { 2 } else { 1 };
    YuvLayout {
        ten_bit,
        width,
        height,
        stride: (width.max(0) as usize * bytes).next_multiple_of(4),
        slice_height: (height.max(0) as usize).next_multiple_of(2),
    }
}

/// The `image-orientation` tag of a turn written in the file (degrees clockwise), none upright.
pub(super) fn orientation_tag(degrees: i32) -> Option<&'static str> {
    match degrees.rem_euclid(360) {
        90 => Some("rotate-90"),
        180 => Some("rotate-180"),
        270 => Some("rotate-270"),
        _ => None,
    }
}

/// A GStreamer error said for the export: its message, the elements' detail where it adds something, and the
/// plugins GStreamer said were missing.
pub(super) fn describe_error(message: &str, debug: Option<&str>, missing: &[String]) -> String {
    let mut text = message.trim().to_string();
    if let Some(d) = debug.map(str::trim).filter(|d| !d.is_empty()) {
        // (the last line: the element's own words, without the source file's path)
        let last = d.lines().last().unwrap_or(d).trim();
        if !last.is_empty() && !text.contains(last) {
            text.push_str(&format!(" ({last})"));
        }
    }
    if !missing.is_empty() {
        text.push_str(&format!(
            "; GStreamer is missing: {} (install the plugins that have it: gst-plugins-base, -good, -bad, -ugly or \
             gst-libav)",
            missing.join(", ")
        ));
    }
    text
}

/// A message for an export where GStreamer can't be used.
fn no_gstreamer(why: &str) -> String {
    format!("GStreamer can't be used ({why}): exports on Linux need GStreamer 1.22 or later and its plugins")
}

/// Interleaved 32-bit little-endian floats as samples.
pub(super) fn f32_samples(bytes: &[u8]) -> Vec<f32> {
    bytes.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()
}

/// The caps of frames in memory in the formats the renderer converts.
fn memory_caps() -> CString {
    let names: Vec<&str> = GPU_FORMATS.iter().map(|(n, _)| *n).collect();
    CString::new(format!("video/x-raw, format=(string){{ {} }}", names.join(", "))).unwrap_or_default()
}

// ---- Pipelines ----

/// A pipeline of the export's own and its bus; stopped and let go of when dropped.
struct Pipeline {
    f: &'static Functions,
    element: Ptr,
    bus: Ptr,
    /// The plugins GStreamer said were missing (its missing-plugin messages' descriptions).
    missing: Mutex<Vec<String>>,
}

// SAFETY: a GStreamer pipeline and its bus (GstObjects, thread-safe: refcounted atomically, their API locked), used
// by one thread at a time (the export's).
unsafe impl Send for Pipeline {}

impl Pipeline {
    /// # Safety
    /// `element` is a pipeline the caller owns a (non-floating) reference to, given to this.
    unsafe fn new(f: &'static Functions, element: Ptr) -> Pipeline {
        // SAFETY: the caller's pipeline; its bus a new reference, let go of by drop.
        let bus = unsafe { (f.gst_element_get_bus)(element) };
        Pipeline { f, element, bus, missing: Mutex::new(Vec::new()) }
    }

    fn set_state(&self, state: c_uint) -> bool {
        // SAFETY: the pipeline, alive while this is.
        unsafe { (self.f.gst_element_set_state)(self.element, state) != STATE_CHANGE_FAILURE }
    }

    /// The next message of `types` (and the errors and missing plugins, always) within `timeout`: `Ok(Some(type))`,
    /// `Ok(None)` when none came, `Err` for an error. `on` sees each message of `types` (the caller's: it is
    /// unreferenced after).
    fn wait(
        &self,
        types: c_uint,
        timeout: Duration,
        mut on: impl FnMut(c_uint, Ptr) -> bool,
    ) -> Result<Option<c_uint>, String> {
        let f = self.f;
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            // SAFETY: the pipeline's bus; a message popped is ours, read and unreferenced here.
            unsafe {
                let message = (f.gst_bus_timed_pop_filtered)(
                    self.bus,
                    left.as_nanos() as ClockTime,
                    types | MESSAGE_ERROR | MESSAGE_ELEMENT,
                );
                if message.is_null() {
                    return Ok(None);
                }
                let kind = (*(message as *const Message)).r#type;
                let outcome = if kind == MESSAGE_ERROR {
                    Some(Err(self.error_of(message)))
                } else if kind == MESSAGE_ELEMENT {
                    if (f.gst_is_missing_plugin_message)(message) != 0
                        && let Some(d) = take_string(f, (f.gst_missing_plugin_message_get_description)(message))
                    {
                        self.missing.lock().unwrap_or_else(|e| e.into_inner()).push(d);
                    }
                    None
                } else if on(kind, message) {
                    Some(Ok(Some(kind)))
                } else {
                    None
                };
                (f.gst_mini_object_unref)(message);
                if let Some(o) = outcome {
                    return o;
                }
            }
            // (past the deadline: what is queued still read, without waiting, until nothing is)
        }
    }

    /// An error the pipeline posted, if any (not waiting).
    fn take_error(&self) -> Option<String> {
        self.wait(0, Duration::ZERO, |_, _| false).err()
    }

    /// An error message said for the export.
    ///
    /// # Safety
    /// `message` is a live error message.
    unsafe fn error_of(&self, message: Ptr) -> String {
        let f = self.f;
        // SAFETY: the caller's message parsed; the error and the detail are ours, freed.
        unsafe {
            let (mut error, mut debug): (*mut GError, *mut c_char) = (std::ptr::null_mut(), std::ptr::null_mut());
            (f.gst_message_parse_error)(message, &mut error, &mut debug);
            let missing_plugin = !error.is_null()
                && (((*error).domain == (f.gst_core_error_quark)() && (*error).code == CORE_ERROR_MISSING_PLUGIN)
                    || ((*error).domain == (f.gst_stream_error_quark)()
                        && (*error).code == STREAM_ERROR_CODEC_NOT_FOUND));
            let text = take_error(f, error);
            let debug = take_string(f, debug);
            let mut missing = self.missing.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if missing_plugin && missing.is_empty() {
                missing.push("a plugin for this media".into());
            }
            describe_error(&text, debug.as_deref(), &missing)
        }
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        // SAFETY: stopped (every streaming thread joined), then the references this holds let go of once.
        unsafe {
            (self.f.gst_element_set_state)(self.element, STATE_NULL);
            (self.f.gst_object_unref)(self.bus);
            (self.f.gst_object_unref)(self.element);
        }
    }
}

/// What a decoding pipeline's callbacks work with (alive until the pipeline stopped).
struct Pads {
    f: &'static Functions,
    pipeline: Ptr,
    /// The sink pad of the app sink's branch.
    tail: Ptr,
    video: bool,
    linked: AtomicBool,
    /// The wanted stream's codec (Media3's MIME type), as its decoder was chosen.
    mime: Mutex<String>,
    /// A stream of the wanted kind no decoder takes (its caps).
    undecodable: Mutex<Option<String>>,
}

unsafe extern "C" fn on_unknown_type(_bin: Ptr, _pad: Ptr, caps: Ptr, data: Ptr) {
    // SAFETY: `data` is the pipeline's `Pads` (alive until it stopped); the caps are the signal's.
    unsafe {
        let p = &*(data as *const Pads);
        let (name, _) = caps_name(p.f, caps);
        if name.starts_with(if p.video { "video/" } else { "audio/" }) {
            *p.undecodable.lock().unwrap_or_else(|e| e.into_inner()) = Some(name);
        }
    }
}

/// A caps' first structure's name, and its `mpegversion`.
///
/// # Safety
/// `caps` is null or live caps.
unsafe fn caps_name(f: &Functions, caps: Ptr) -> (String, Option<i32>) {
    if caps.is_null() {
        return (String::new(), None);
    }
    // SAFETY: the caller's caps: a structure borrowed from them, its name and an int read.
    unsafe {
        if (f.gst_caps_get_size)(caps) == 0 {
            return (String::new(), None);
        }
        let text = take_string(f, (f.gst_caps_to_string)(caps)).unwrap_or_default();
        // (without its features: `video/x-raw(memory:DMABuf)` is raw video)
        let name = text.split([',', ';', '(']).next().unwrap_or("").trim().to_string();
        let st = (f.gst_caps_get_structure)(caps, 0);
        let mut version = 0;
        let has = (f.gst_structure_get_int)(st, c"mpegversion".as_ptr(), &mut version) != 0;
        (name, has.then_some(version))
    }
}

unsafe extern "C" fn on_autoplug_select(_bin: Ptr, _pad: Ptr, caps: Ptr, factory: Ptr, data: Ptr) -> c_int {
    // SAFETY: `data` is the pipeline's `Pads` (alive until it stopped); the caps and factory are the signal's.
    unsafe {
        let p = &*(data as *const Pads);
        let f = p.f;
        let klass = c_string((f.gst_element_factory_get_metadata)(factory, c"klass".as_ptr()));
        let (name, version) = caps_name(f, caps);
        let wanted = if p.video { "video/" } else { "audio/" };
        let codec = klass.contains("Decoder") || klass.contains("Parser");
        if codec && !name.starts_with(wanted) {
            // (the other streams: not decoded, into a fake sink)
            return AUTOPLUG_SELECT_EXPOSE;
        }
        if klass.contains("Decoder") {
            *p.mime.lock().unwrap_or_else(|e| e.into_inner()) = codec_mime(&name, version);
        }
        AUTOPLUG_SELECT_TRY
    }
}

unsafe extern "C" fn on_pad_added(_src: Ptr, pad: Ptr, data: Ptr) {
    // SAFETY: as above; the pad is the signal's; the elements made here are added to the pipeline (which owns them).
    unsafe {
        let p = &*(data as *const Pads);
        let f = p.f;
        let mut caps = (f.gst_pad_get_current_caps)(pad);
        if caps.is_null() {
            caps = (f.gst_pad_query_caps)(pad, std::ptr::null_mut());
        }
        let (name, _) = caps_name(f, caps);
        if !caps.is_null() {
            (f.gst_mini_object_unref)(caps);
        }
        let raw = if p.video { "video/x-raw" } else { "audio/x-raw" };
        if name == raw && !p.linked.swap(true, Ordering::AcqRel) {
            if (f.gst_pad_link)(pad, p.tail) == 0 {
                return;
            }
            p.linked.store(false, Ordering::Release);
        }
        let sink = (f.gst_element_factory_make)(c"fakesink".as_ptr(), std::ptr::null());
        if sink.is_null() {
            return;
        }
        (f.g_object_set)(
            sink,
            c"sync".as_ptr(),
            0 as c_int,
            c"async".as_ptr(),
            0 as c_int,
            c"enable-last-sample".as_ptr(),
            0 as c_int,
            std::ptr::null::<c_char>(),
        );
        (f.gst_bin_add)(p.pipeline, sink);
        (f.gst_element_sync_state_with_parent)(sink);
        let sink_pad = (f.gst_element_get_static_pad)(sink, c"sink".as_ptr());
        if !sink_pad.is_null() {
            (f.gst_pad_link)(pad, sink_pad);
            (f.gst_object_unref)(sink_pad);
        }
    }
}

unsafe extern "C" fn on_no_more_pads(_src: Ptr, data: Ptr) {
    // SAFETY: as above; a new message (taking a new structure) posted on the pipeline's bus, which takes it.
    unsafe {
        let p = &*(data as *const Pads);
        if p.linked.load(Ordering::Acquire) {
            return;
        }
        let f = p.f;
        let bus = (f.gst_element_get_bus)(p.pipeline);
        let message =
            (f.gst_message_new_application)(std::ptr::null_mut(), (f.gst_structure_new_empty)(NO_STREAM.as_ptr()));
        (f.gst_bus_post)(bus, message);
        (f.gst_object_unref)(bus);
    }
}

/// A track decoded by a pipeline of its own: `uridecodebin`, the track into an app sink.
struct Source {
    pipeline: Pipeline,
    sink: Ptr,
    pads: Box<Pads>,
    duration_us: Option<i64>,
    /// The pipeline's (stage 18: KompozR's decoders read its container's colours by it).
    registered: bool,
    /// (stage 20) The prerolled sample's time while nothing was pulled or sought since: what a seek to it or before
    /// would start from anyway, so it isn't sought (no flush: GStreamer's `qtdemux` reading a fragmented MP4 can
    /// take the next fragment's data from the wrong place when a flushing seek lands while it looks for that
    /// fragment).
    start_us: Cell<Option<i64>>,
}

// SAFETY: its GStreamer objects are thread-safe; the callbacks' data is only read by them (atomics, a mutex).
unsafe impl Send for Source {}

impl Drop for Source {
    fn drop(&mut self) {
        // SAFETY: the pipeline stopped first (no callback runs after), then the references held let go of.
        unsafe {
            self.pipeline.set_state(STATE_NULL);
            (self.pipeline.f.gst_object_unref)(self.sink);
            (self.pipeline.f.gst_object_unref)(self.pads.tail);
        }
        if self.registered {
            software_decoder::forget(self.pipeline.element);
        }
    }
}

impl Source {
    /// `uri`'s video (`video`) or sound track, decoded into an app sink taking `caps`, prerolled; none where the media
    /// hasn't that track.
    fn open(uri: &str, video: bool, caps: &CStr, color: Option<MediaColor>) -> Result<Option<Source>, String> {
        let lib = lib().map_err(no_gstreamer)?;
        let f = &lib.f;
        let (gst_uri, _, missing) = engine_uri(f, uri);
        if missing {
            return Err(format!("{uri}: no such file"));
        }
        let c_uri = CString::new(gst_uri).map_err(|_| format!("{uri}: not a URI"))?;
        let tail_description =
            if video { c"videoconvert ! appsink name=out" } else { c"audioconvert ! audioresample ! appsink name=out" };
        // SAFETY: the elements made, set up and added to the pipeline before it runs; the references kept are let
        // go of by `Source`'s drop (the pipeline stopped first); the callbacks' data is the boxed `Pads`, alive as
        // long as the pipeline.
        unsafe {
            let element = (f.gst_pipeline_new)(std::ptr::null());
            if element.is_null() {
                return Err("GStreamer couldn't make a pipeline".into());
            }
            (f.gst_object_ref_sink)(element);
            let pipeline = Pipeline::new(f, element);
            let src = (f.gst_element_factory_make)(c"uridecodebin".as_ptr(), std::ptr::null());
            let tail = parse_bin(f, tail_description);
            if src.is_null() || tail.is_null() {
                return Err("GStreamer has no uridecodebin, videoconvert or audioconvert (gst-plugins-base)".into());
            }
            (f.g_object_set)(src, c"uri".as_ptr(), c_uri.as_ptr(), std::ptr::null::<c_char>());
            (f.gst_bin_add)(element, src);
            (f.gst_bin_add)(element, tail);
            let sink = (f.gst_bin_get_by_name)(tail, c"out".as_ptr());
            let tail_pad = (f.gst_element_get_static_pad)(tail, c"sink".as_ptr());
            let app_caps = (f.gst_caps_from_string)(caps.as_ptr());
            if !app_caps.is_null() {
                (f.g_object_set)(sink, c"caps".as_ptr(), app_caps, std::ptr::null::<c_char>());
                (f.gst_mini_object_unref)(app_caps);
            }
            (f.g_object_set)(
                sink,
                c"sync".as_ptr(),
                0 as c_int,
                c"max-buffers".as_ptr(),
                if video { 4 } else { 16 } as c_uint,
                c"drop".as_ptr(),
                0 as c_int,
                c"enable-last-sample".as_ptr(),
                0 as c_int,
                std::ptr::null::<c_char>(),
            );
            let pads = Box::new(Pads {
                f,
                pipeline: element,
                tail: tail_pad,
                video,
                linked: AtomicBool::new(false),
                mime: Mutex::new(String::new()),
                undecodable: Mutex::new(None),
            });
            let data = &*pads as *const Pads as Ptr;
            let select: unsafe extern "C" fn(Ptr, Ptr, Ptr, Ptr, Ptr) -> c_int = on_autoplug_select;
            let added: unsafe extern "C" fn(Ptr, Ptr, Ptr) = on_pad_added;
            let no_more: unsafe extern "C" fn(Ptr, Ptr) = on_no_more_pads;
            let unknown: unsafe extern "C" fn(Ptr, Ptr, Ptr, Ptr) = on_unknown_type;
            let connect = |signal: &CStr, handler: *const c_void| {
                (f.g_signal_connect_data)(src, signal.as_ptr(), handler, data, std::ptr::null_mut(), 0);
            };
            connect(c"autoplug-select", select as *const c_void);
            connect(c"pad-added", added as *const c_void);
            connect(c"no-more-pads", no_more as *const c_void);
            connect(c"unknown-type", unknown as *const c_void);
            let registered = color.is_some();
            if let Some(color) = color {
                software_decoder::set_color(element, color);
            }
            let source = Source { pipeline, sink, pads, duration_us: None, registered, start_us: Cell::new(None) };
            if !source.pipeline.set_state(STATE_PAUSED) {
                return Err(source.pipeline.take_error().unwrap_or_else(|| format!("{uri} couldn't be opened")));
            }
            let mut no_stream = false;
            let done = source.pipeline.wait(MESSAGE_ASYNC_DONE | MESSAGE_APPLICATION, PREROLL, |kind, message| {
                if kind == MESSAGE_APPLICATION {
                    let st = (f.gst_message_get_structure)(message);
                    no_stream = !st.is_null() && (f.gst_structure_has_name)(st, NO_STREAM.as_ptr()) != 0;
                    return no_stream;
                }
                true
            })?;
            if no_stream {
                // (a track there that nothing decodes isn't "no track")
                let undecodable = source.pads.undecodable.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if let Some(caps) = undecodable {
                    let _ = source.pipeline.take_error();
                    let missing = source.pipeline.missing.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let what = if missing.is_empty() { vec![format!("a {caps} decoder")] } else { missing };
                    return Err(describe_error(&format!("{uri}: GStreamer can't decode its {caps}"), None, &what));
                }
                return Ok(None);
            }
            if done.is_none() {
                return Err(format!("{uri} didn't open within {} s", PREROLL.as_secs()));
            }
            let mut duration: i64 = 0;
            let mut source = source;
            if (f.gst_element_query_duration)(element, FORMAT_TIME, &mut duration) != 0 && duration > 0 {
                source.duration_us = Some(duration / 1000);
            }
            Ok(Some(source))
        }
    }

    fn f(&self) -> &'static Functions {
        self.pipeline.f
    }

    fn play(&self) -> Result<(), String> {
        if self.pipeline.set_state(STATE_PLAYING) {
            Ok(())
        } else {
            Err(self.pipeline.take_error().unwrap_or_else(|| "the decoder didn't start".into()))
        }
    }

    /// The prerolled sample (ours: unreferenced by the caller).
    fn preroll(&self) -> Result<Ptr, String> {
        // SAFETY: the app sink, prerolled: its sample a new reference.
        let sample = unsafe { (self.f().gst_app_sink_try_pull_preroll)(self.sink, SECOND) };
        if sample.is_null() {
            return Err(self.pipeline.take_error().unwrap_or_else(|| "the track has no first frame".into()));
        }
        // (the first sample pulled is this one: an app sink gives its preroll again as its first sample)
        // SAFETY: the sample (live): its buffer borrowed for its time.
        let start = unsafe {
            let buffer = (self.f().gst_sample_get_buffer)(sample);
            if buffer.is_null() { None } else { self.time_us(sample, buffer) }
        };
        self.start_us.set(start);
        Ok(sample)
    }

    /// The next sample (ours), none at the end.
    fn pull(&self) -> Result<Option<Ptr>, String> {
        let f = self.f();
        self.start_us.set(None);
        let deadline = Instant::now() + STALL;
        loop {
            // SAFETY: the app sink; a sample is a new reference (the caller's).
            let sample = unsafe { (f.gst_app_sink_try_pull_sample)(self.sink, 100 * MSECOND) };
            if !sample.is_null() {
                return Ok(Some(sample));
            }
            // SAFETY: as above.
            if unsafe { (f.gst_app_sink_is_eos)(self.sink) } != 0 {
                return Ok(None);
            }
            if let Some(e) = self.pipeline.take_error() {
                return Err(e);
            }
            if Instant::now() >= deadline {
                return Err(format!("the decoder gave nothing for {} s", STALL.as_secs()));
            }
        }
    }

    /// To the key frame at or before `time_us` (what is before it given too).
    fn seek(&self, time_us: i64) -> Result<(), String> {
        // (at the start still, before or at its first sample: nothing to seek)
        if self.start_us.get().is_some_and(|start| time_us <= start) {
            return Ok(());
        }
        self.start_us.set(None);
        // SAFETY: a flushing seek of the pipeline (its app sink's queue emptied by the flush before it returns).
        let ok = unsafe {
            (self.f().gst_element_seek_simple)(
                self.pipeline.element,
                FORMAT_TIME,
                SEEK_FLUSH | SEEK_KEY_UNIT | SEEK_SNAP_BEFORE,
                time_us.max(0) * 1000,
            )
        };
        if ok == 0 {
            return Err(self.pipeline.take_error().unwrap_or_else(|| format!("couldn't seek to {time_us} µs")));
        }
        Ok(())
    }

    /// A sample's buffer's time in the media (µs).
    ///
    /// # Safety
    /// `sample` is live.
    unsafe fn time_us(&self, sample: Ptr, buffer: *mut Buffer) -> Option<i64> {
        let f = self.f();
        // SAFETY: the caller's sample: its segment and its buffer's time read.
        unsafe {
            let pts = (*buffer).pts;
            if pts == CLOCK_TIME_NONE {
                return None;
            }
            let segment = (f.gst_sample_get_segment)(sample);
            if segment.is_null() {
                return Some((pts / 1000) as i64);
            }
            let mut stream: u64 = 0;
            match (f.gst_segment_to_stream_time_full)(segment, FORMAT_TIME, pts, &mut stream) {
                1 => Some((stream / 1000) as i64),
                -1 => Some(-((stream / 1000) as i64)),
                _ => Some((pts / 1000) as i64),
            }
        }
    }

    /// The `image-orientation` tag the app sink's stream carries (sticky tag events).
    fn orientation(&self) -> (i32, bool) {
        let f = self.f();
        // SAFETY: the app sink's pad (a new reference, let go of), its sticky events (each a new reference, let go
        // of), their tag lists borrowed.
        unsafe {
            let pad = (f.gst_element_get_static_pad)(self.sink, c"sink".as_ptr());
            if pad.is_null() {
                return (0, false);
            }
            let mut found = (0, false);
            for i in 0..8 {
                let event = (f.gst_pad_get_sticky_event)(pad, EVENT_TAG, i);
                if event.is_null() {
                    break;
                }
                let mut tags: Ptr = std::ptr::null_mut();
                (f.gst_event_parse_tag)(event, &mut tags);
                let mut value: *mut c_char = std::ptr::null_mut();
                if !tags.is_null()
                    && (f.gst_tag_list_get_string)(tags, c"image-orientation".as_ptr(), &mut value) != 0
                    && let Some(tag) = take_string(f, value)
                {
                    found = orientation_of(&tag);
                }
                (f.gst_mini_object_unref)(event);
            }
            (f.gst_object_unref)(pad);
            found
        }
    }
}

// ---- Decoders ----

/// A media's video track, picture by picture.
struct GstVideoDecoder {
    source: Source,
    info: VideoTrackInfo,
    color: MediaColor,
    orientation: (i32, bool),
}

impl GstVideoDecoder {
    /// A sample as a frame (none: a format the renderer doesn't take).
    ///
    /// # Safety
    /// `sample` is live.
    unsafe fn frame(&self, sample: Ptr) -> Result<(Option<i64>, GpuVideoFrame), String> {
        let f = self.source.f();
        // SAFETY: the caller's sample: its buffer and caps borrowed, the buffer held by the frame.
        unsafe {
            let (buffer, caps) = ((f.gst_sample_get_buffer)(sample), (f.gst_sample_get_caps)(sample));
            if buffer.is_null() || caps.is_null() {
                return Err("the decoder gave a frame without its format".into());
            }
            let st = (f.gst_caps_get_structure)(caps, 0);
            let (mut w, mut h) = (0, 0);
            (f.gst_structure_get_int)(st, c"width".as_ptr(), &mut w);
            (f.gst_structure_get_int)(st, c"height".as_ptr(), &mut h);
            let time = self.source.time_us(sample, buffer);
            let frame = sample_frame(f, buffer, caps, w, h, self.orientation).ok_or_else(|| {
                let text = take_string(f, (f.gst_caps_to_string)(caps)).unwrap_or_default();
                format!("a frame the renderer doesn't take ({text})")
            })?;
            Ok((time, frame))
        }
    }
}

impl VideoDecoder for GstVideoDecoder {
    fn info(&self) -> &VideoTrackInfo {
        &self.info
    }

    fn seek(&mut self, time_us: i64) -> Result<(), String> {
        self.source.seek(time_us)
    }

    fn next_frame(&mut self) -> Result<Option<(i64, GpuVideoFrame)>, String> {
        let Some(sample) = self.source.pull()? else { return Ok(None) };
        // SAFETY: the sample pulled (ours), made a frame and unreferenced.
        let made = unsafe {
            let made = self.frame(sample);
            (self.source.f().gst_mini_object_unref)(sample);
            made
        };
        let (time, mut frame) = made?;
        let time = time.unwrap_or(0);
        self.color.apply(&mut frame, Some(time));
        Ok(Some((time, frame)))
    }
}

/// A media's sound track, as interleaved floats.
struct GstAudioDecoder {
    source: Source,
    format: PcmFormat,
}

impl AudioDecoder for GstAudioDecoder {
    fn format(&self) -> PcmFormat {
        self.format
    }

    fn duration_us(&self) -> Option<i64> {
        self.source.duration_us
    }

    fn seek(&mut self, time_us: i64) -> Result<(), String> {
        self.source.seek(time_us)
    }

    fn next_samples(&mut self) -> Result<Option<(i64, Vec<f32>)>, String> {
        let f = self.source.f();
        loop {
            let Some(sample) = self.source.pull()? else { return Ok(None) };
            // SAFETY: the sample pulled (ours): its buffer mapped, read, unmapped; the sample unreferenced.
            let read = unsafe {
                let buffer = (f.gst_sample_get_buffer)(sample);
                let mut read = None;
                if !buffer.is_null() {
                    let mut map: MapInfo = std::mem::zeroed();
                    if (f.gst_buffer_map)(buffer, &mut map, MAP_READ) != 0 {
                        let samples = f32_samples(std::slice::from_raw_parts(map.data, map.size));
                        (f.gst_buffer_unmap)(buffer, &mut map);
                        read = Some((self.source.time_us(sample, buffer).unwrap_or(0), samples));
                    }
                }
                (f.gst_mini_object_unref)(sample);
                read
            };
            match read {
                Some((t, samples)) if !samples.is_empty() => return Ok(Some((t, samples))),
                _ => continue,
            }
        }
    }
}

// ---- Encoders ----

/// Whether encoder element `name` can be used here (made, started: a device's opens its device; for `ten_bit`, its
/// input takes 10-bit pictures). Asked once per process.
fn usable(f: &Functions, name: &str, ten_bit: bool) -> bool {
    static KNOWN: Mutex<BTreeMap<(String, bool), bool>> = Mutex::new(BTreeMap::new());
    let key = (name.to_string(), ten_bit);
    if let Some(&known) = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return known;
    }
    let Ok(c_name) = CString::new(name) else { return false };
    // SAFETY: a registry lookup (its reference let go of); an element made (sunk), started, its sink pad's caps
    // read, stopped and let go of.
    let found = unsafe {
        let factory = (f.gst_element_factory_find)(c_name.as_ptr());
        if factory.is_null() {
            false
        } else {
            (f.gst_object_unref)(factory);
            let element = (f.gst_element_factory_make)(c_name.as_ptr(), std::ptr::null());
            if element.is_null() {
                false
            } else {
                (f.gst_object_ref_sink)(element);
                let mut ok = (f.gst_element_set_state)(element, STATE_READY) != STATE_CHANGE_FAILURE;
                if ok && ten_bit {
                    let pad = (f.gst_element_get_static_pad)(element, c"sink".as_ptr());
                    ok = !pad.is_null() && {
                        let caps = (f.gst_pad_query_caps)(pad, std::ptr::null_mut());
                        let text = if caps.is_null() {
                            String::new()
                        } else {
                            let t = take_string(f, (f.gst_caps_to_string)(caps)).unwrap_or_default();
                            (f.gst_mini_object_unref)(caps);
                            t
                        };
                        (f.gst_object_unref)(pad);
                        text.contains("P010_10LE") || text.contains("I420_10LE")
                    };
                }
                (f.gst_element_set_state)(element, STATE_NULL);
                (f.gst_object_unref)(element);
                ok
            }
        }
    };
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).insert(key, found);
    found
}

/// Whether a device's encoder encodes test pictures of `width` × `height` here (some take only some sizes, some
/// drivers fail at their first picture). Asked once per size.
fn encodes(f: &'static Functions, name: &str, width: i32, height: i32, ten_bit: bool) -> bool {
    static KNOWN: Mutex<BTreeMap<(String, i32, i32, bool), bool>> = Mutex::new(BTreeMap::new());
    let key = (name.to_string(), width, height, ten_bit);
    if let Some(&known) = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return known;
    }
    let (format, out) = if ten_bit { ("P010_10LE", " ! video/x-h265,profile=main-10") } else { ("NV12", "") };
    let description = format!(
        "videotestsrc num-buffers=3 ! video/x-raw,format={format},width={width},height={height},framerate=30/1 ! \
         videoconvert ! {} ! {name}{out} ! fakesink sync=false",
        video_input_caps(ten_bit)
    );
    let ok = run_to_end(f, &description, Duration::from_secs(20)).is_ok();
    media_log(|| format!("export: {name} at {width}x{height}{}: {ok}", if ten_bit { " (10 bits)" } else { "" }));
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).insert(key, ok);
    ok
}

/// Runs a pipeline described by `description` to its end.
fn run_to_end(f: &'static Functions, description: &str, timeout: Duration) -> Result<(), String> {
    let c = CString::new(description).map_err(|e| e.to_string())?;
    // SAFETY: a pipeline parsed (ours, sunk), run, stopped and let go of by `Pipeline`'s drop.
    unsafe {
        let mut error: *mut GError = std::ptr::null_mut();
        let element = (f.gst_parse_launch)(c.as_ptr(), &mut error);
        if element.is_null() {
            return Err(take_error(f, error));
        }
        if !error.is_null() {
            (f.g_error_free)(error);
        }
        (f.gst_object_ref_sink)(element);
        let pipeline = Pipeline::new(f, element);
        if !pipeline.set_state(STATE_PLAYING) {
            return Err(pipeline.take_error().unwrap_or_else(|| "didn't start".into()));
        }
        match pipeline.wait(MESSAGE_EOS, timeout, |_, _| true)? {
            Some(_) => Ok(()),
            None => Err("didn't end".into()),
        }
    }
}

/// The first encoder of `mime` that can be used here (for `hdr`: 10 bits).
fn encoder_for(f: &Functions, mime: &str, hdr: bool) -> Option<&'static str> {
    encoder_candidates(mime).iter().copied().find(|name| usable(f, name, hdr))
}

/// Whether an element `name` is in the registry.
fn has_element(f: &Functions, name: &CStr) -> bool {
    // SAFETY: a registry lookup; the factory's reference let go of.
    unsafe {
        let factory = (f.gst_element_factory_find)(name.as_ptr());
        if factory.is_null() {
            return false;
        }
        (f.gst_object_unref)(factory);
        true
    }
}

// ---- The sink ----

/// Encodes the export's pictures and sound and writes them into an MP4 file (mp4mux), or (stage 20) into fragmented
/// MP4 by KompozR's own muxer, the encoded streams taken from app sinks.
struct GstSink {
    pipeline: Pipeline,
    video: Ptr,
    audio: Ptr,
    layout: Option<YuvLayout>,
    frame_ns: u64,
    /// The video source's level above which a picture waits (a few pictures).
    video_limit: u64,
    /// The sound source's level above which sound waits (10 s of it).
    audio_limit: u64,
    audio_format: Option<(u32, usize)>,
    video_encoder: Option<String>,
    audio_encoder: Option<String>,
    /// The MP4 file mp4mux writes (none: fragmented).
    path: Option<String>,
    /// (stage 20) Fragmented MP4: the encoded streams and the muxer.
    fragments: Option<Fragments>,
    frames: i64,
    end_us: i64,
}

/// `GST_BUFFER_FLAG_DELTA_UNIT` (not a key frame) and `GST_BUFFER_FLAG_HEADER` (a codec header, not a sample).
const BUFFER_FLAG_DELTA_UNIT: c_uint = 1 << 13;
const BUFFER_FLAG_HEADER: c_uint = 1 << 10;

/// (stage 20) One encoded stream of a fragmented export: its app sink, its track once its format is known (its first
/// sample's caps), its samples until every track's format is.
struct Branch {
    sink: Ptr,
    mime: String,
    config: Option<TrackConfig>,
    track: Option<usize>,
    queued: VecDeque<(Vec<u8>, i64, bool)>,
    ended: bool,
}

/// (stage 20) A fragmented export's encoded streams and KompozR's muxer writing them.
struct Fragments {
    muxer: Option<FragmentedMp4Muxer>,
    started: bool,
    branches: Vec<Branch>,
    video: Option<VideoEncoding>,
    audio: Option<AudioEncoding>,
    orientation_degrees: i32,
}

impl Fragments {
    /// `branch`'s track as its first sample's caps say it.
    ///
    /// # Safety
    /// `caps` are live caps (or null).
    unsafe fn track_of(&self, f: &Functions, branch: &Branch, caps: Ptr) -> Result<TrackConfig, String> {
        // SAFETY: the caller's caps; their codec data and stream headers copied.
        let (codec_data, headers) = unsafe {
            let st = if caps.is_null() { std::ptr::null_mut() } else { (f.gst_caps_get_structure)(caps, 0) };
            let value = if st.is_null() {
                std::ptr::null_mut()
            } else {
                (f.gst_structure_get_value)(st, c"codec_data".as_ptr())
            };
            let data = if value.is_null() {
                Vec::new()
            } else {
                super::software_decoder::bytes_of(f, (f.g_value_get_boxed)(value))
            };
            let headers = if caps.is_null() { Vec::new() } else { super::software_decoder::stream_headers(f, caps) };
            (data, headers)
        };
        let missing = || format!("the {} encoder's stream has no decoder configuration", branch.mime);
        match (branch.mime.as_str(), &self.video, &self.audio) {
            (mime @ ("video/avc" | "video/hevc"), Some(v), _) => {
                if codec_data.is_empty() {
                    return Err(missing());
                }
                let codec = if mime == "video/avc" {
                    Codec::Avc { config: codec_data }
                } else {
                    Codec::Hevc { config: codec_data }
                };
                Ok(v.track(codec, self.orientation_degrees))
            }
            ("audio/mp4a-latm", _, Some(a)) => {
                let config = if codec_data.is_empty() {
                    let index = mp4::AAC_FREQUENCIES.iter().position(|r| *r == a.sample_rate).unwrap_or(3) as u8;
                    mp4::aac_config(2, index, a.channels as u8)
                } else {
                    codec_data
                };
                Ok(a.track(Codec::Aac { config }, 0))
            }
            ("audio/opus", _, Some(a)) => {
                let config = headers
                    .first()
                    .and_then(|h| mp4::opus_config_of_head(h))
                    .unwrap_or_else(|| mp4::opus_config(a.channels as u8, 312, a.sample_rate));
                Ok(a.track(Codec::Opus { config }, 0))
            }
            (other, _, _) => Err(format!("{other} isn't written into fragmented MP4 here")),
        }
    }

    /// What waits written into the muxer, once every track's format is known (the tracks added then): the tracks'
    /// samples by their times, each track's in its order, while every track still going has one waiting (so that
    /// each fragment holds the sound of its pictures), or (`to_end`) all.
    fn feed_ready(&mut self, to_end: bool) -> Result<(), String> {
        let Some(muxer) = self.muxer.as_mut() else { return Ok(()) };
        if !self.started {
            if self.branches.iter().any(|b| b.config.is_none() && !b.ended) {
                return Ok(());
            }
            for b in &mut self.branches {
                if let Some(config) = b.config.clone() {
                    b.track = Some(muxer.add_track(config)?);
                }
            }
            self.started = true;
        }
        loop {
            if !to_end && self.branches.iter().any(|b| !b.ended && b.queued.is_empty()) {
                return Ok(());
            }
            let next = self
                .branches
                .iter()
                .enumerate()
                .filter_map(|(i, b)| b.queued.front().map(|s| (i, s.1)))
                .min_by_key(|(_, t)| *t)
                .map(|(i, _)| i);
            let Some(i) = next else { return Ok(()) };
            let b = &mut self.branches[i];
            let (data, time_us, key) = b.queued.pop_front().unwrap_or_default();
            if let Some(track) = b.track {
                muxer.write_sample(track, &data, time_us, key)?;
            }
        }
    }
}

// SAFETY: its GStreamer objects are thread-safe; used by one thread at a time (the export's).
unsafe impl Send for GstSink {}

impl GstSink {
    fn create(settings: &SinkSettings) -> Result<GstSink, String> {
        let lib = lib().map_err(no_gstreamer)?;
        let f = &lib.f;
        let fragmented = match &settings.output {
            SinkOutput::FragmentedMp4 { output, fragment_duration_us } => Some((output.clone(), *fragment_duration_us)),
            SinkOutput::Mp4(_) => None,
        };
        let key_frame_interval_us = settings.output.key_frame_interval_us().unwrap_or(KEY_FRAME_INTERVAL_US);
        let mut description = String::new();
        let mut video_encoder = None;
        if let Some(v) = &settings.video {
            let hdr = v.hdr.is_some();
            let hevc = v.mime == "video/hevc";
            let encoder = encoder_candidates(&v.mime)
                .iter()
                .copied()
                .filter(|name| usable(f, name, hdr))
                .find(|name| !is_hardware(name) || encodes(f, name, v.width, v.height, hdr))
                .ok_or_else(|| {
                    format!(
                        "no {} encoder{} works here (GStreamer's: {})",
                        v.mime,
                        if hdr { " for 10 bits" } else { "" },
                        encoder_candidates(&v.mime).join(", ")
                    )
                })?;
            let bitrate = v
                .bitrate
                .filter(|b| *b > 0)
                .map(|b| b as u32)
                .unwrap_or_else(|| default_video_bitrate(v.width, v.height, v.frame_rate, hevc, hdr));
            let settings_text: String = encoder_settings(encoder, bitrate, v.frame_rate, key_frame_interval_us)
                .into_iter()
                .map(|(k, val)| format!(" {k}={val}"))
                .collect();
            let profile = if hdr { " ! video/x-h265,profile=main-10" } else { "" };
            // (the encoder's input at the pictures' depth: 10 bits stay 10 bits, as each encoder takes them)
            let depth = video_input_caps(hdr);
            // (an MP4 file: its turn a tag mp4mux writes; fragmented: KompozR's muxer's track turned)
            let (tag, out) = match fragmented {
                None => (
                    orientation_tag(settings.orientation_degrees)
                        .map(|t| format!(" ! taginject tags=\"image-orientation={t}\""))
                        .unwrap_or_default(),
                    "queue max-size-buffers=0 max-size-bytes=0 max-size-time=0 ! mux.".to_string(),
                ),
                Some(_) => (String::new(), format!("{} ! appsink name=vout sync=false", fragment_caps(&v.mime))),
            };
            description.push_str(&format!(
                "appsrc name=video format=time is-live=false do-timestamp=false ! videoconvert ! {depth} ! \
                 {encoder} name=venc{settings_text}{profile} ! {}{tag} ! {out} ",
                parser_of(&v.mime)
            ));
            video_encoder = Some(encoder.to_string());
        }
        let mut audio_encoder = None;
        if let Some(a) = &settings.audio {
            let encoder = encoder_for(f, &a.mime, false).ok_or_else(|| {
                format!("no {} encoder works here (GStreamer's: {})", a.mime, encoder_candidates(&a.mime).join(", "))
            })?;
            let settings_text: String =
                encoder_settings(encoder, a.bitrate.max(16_000) as u32, 0.0, key_frame_interval_us)
                    .into_iter()
                    .map(|(k, val)| format!(" {k}={val}"))
                    .collect();
            let parser = parser_of(&a.mime);
            let parser = if has_element(f, &CString::new(parser).unwrap_or_default()) { parser } else { "identity" };
            let out = match fragmented {
                None => "queue max-size-buffers=0 max-size-bytes=0 max-size-time=0 ! mux.".to_string(),
                Some(_) => {
                    let caps = fragment_caps(&a.mime);
                    format!("{caps}{}appsink name=aout sync=false", if caps.is_empty() { "" } else { " ! " })
                }
            };
            description.push_str(&format!(
                "appsrc name=audio format=time is-live=false do-timestamp=false ! audioconvert ! audioresample ! \
                 {encoder} name=aenc{settings_text} ! {parser} ! {out} "
            ));
            audio_encoder = Some(encoder.to_string());
        }
        if description.is_empty() {
            return Err("nothing to write: neither video nor sound".into());
        }
        let path = match &settings.output {
            SinkOutput::Mp4(path) => {
                let mux = if has_element(f, c"mp4mux") {
                    "mp4mux"
                } else if has_element(f, c"qtmux") {
                    "qtmux"
                } else {
                    return Err(describe_error(
                        "GStreamer has no MP4 muxer",
                        None,
                        &["mp4mux (gst-plugins-good)".into()],
                    ));
                };
                description.push_str(&format!("{mux} name=mux ! filesink name=file async=false"));
                Some(CString::new(path.as_str()).map_err(|_| format!("{path}: not a path"))?)
            }
            SinkOutput::FragmentedMp4 { .. } => None,
        };
        let description = description.trim_end().to_string();
        media_log(|| format!("export: {description}"));
        let c = CString::new(description).map_err(|e| e.to_string())?;
        // SAFETY: the pipeline parsed (ours, sunk), its elements found by name (new references, let go of by drop),
        // set up before it runs.
        unsafe {
            let mut error: *mut GError = std::ptr::null_mut();
            let element = (f.gst_parse_launch)(c.as_ptr(), &mut error);
            if element.is_null() {
                return Err(format!("GStreamer couldn't make the export's pipeline: {}", take_error(f, error)));
            }
            if !error.is_null() {
                (f.g_error_free)(error);
            }
            (f.gst_object_ref_sink)(element);
            let pipeline = Pipeline::new(f, element);
            if let Some(path) = &path {
                let file = (f.gst_bin_get_by_name)(element, c"file".as_ptr());
                (f.g_object_set)(file, c"location".as_ptr(), path.as_ptr(), std::ptr::null::<c_char>());
                (f.gst_object_unref)(file);
            }
            let fragments = fragmented.map(|(output, fragment_duration_us)| {
                let mut branches = Vec::new();
                for (name, mime) in [
                    (c"vout", settings.video.as_ref().map(|v| v.mime.clone())),
                    (c"aout", settings.audio.as_ref().map(|a| a.mime.clone())),
                ] {
                    if let Some(mime) = mime {
                        let sink = (f.gst_bin_get_by_name)(element, name.as_ptr());
                        branches.push(Branch {
                            sink,
                            mime,
                            config: None,
                            track: None,
                            queued: VecDeque::new(),
                            ended: sink.is_null(),
                        });
                    }
                }
                Fragments {
                    muxer: Some(FragmentedMp4Muxer::new(output, fragment_duration_us)),
                    started: false,
                    branches,
                    video: settings.video.clone(),
                    audio: settings.audio.clone(),
                    orientation_degrees: settings.orientation_degrees,
                }
            });
            let mut sink = GstSink {
                pipeline,
                video: std::ptr::null_mut(),
                audio: std::ptr::null_mut(),
                layout: None,
                frame_ns: SECOND / 30,
                video_limit: 0,
                audio_limit: 0,
                audio_format: None,
                video_encoder,
                audio_encoder,
                path: match &settings.output {
                    SinkOutput::Mp4(p) => Some(p.clone()),
                    _ => None,
                },
                fragments,
                frames: 0,
                end_us: 0,
            };
            if let Some(v) = &settings.video {
                sink.video = (f.gst_bin_get_by_name)(element, c"video".as_ptr());
                let layout = sink_layout(v.width, v.height, v.hdr.is_some());
                sink.layout = Some(layout);
                sink.video_limit = layout.len() as u64 * 4;
                sink.frame_ns = (SECOND as f64 / v.frame_rate.clamp(1.0, 240.0) as f64) as u64;
                set_video_caps(f, sink.video, v)?;
            }
            if let Some(a) = &settings.audio {
                sink.audio = (f.gst_bin_get_by_name)(element, c"audio".as_ptr());
                let channels = a.channels.clamp(1, 8);
                sink.audio_format = Some((a.sample_rate.max(1), channels));
                sink.audio_limit = a.sample_rate as u64 * channels as u64 * 4 * 10;
                set_audio_caps(f, sink.audio, a)?;
            }
            if !sink.pipeline.set_state(STATE_PLAYING) {
                let why = sink.pipeline.take_error().unwrap_or_else(|| "it didn't start".into());
                return Err(format!("the export's encoders couldn't start: {why}"));
            }
            Ok(sink)
        }
    }

    /// Waits while `src`'s queue holds more than `limit` bytes (an error meanwhile: said).
    fn wait_for_room(&self, src: Ptr, limit: u64) -> Result<(), String> {
        let f = self.pipeline.f;
        let deadline = Instant::now() + STALL;
        loop {
            let mut level: u64 = 0;
            // SAFETY: the app source's guint64 property read into a u64.
            unsafe { (f.g_object_get)(src, c"current-level-bytes".as_ptr(), &mut level, std::ptr::null::<c_char>()) };
            if level <= limit {
                return Ok(());
            }
            if let Some(e) = self.pipeline.take_error() {
                return Err(e);
            }
            if Instant::now() >= deadline {
                return Err(format!("the encoder took nothing for {} s", STALL.as_secs()));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// (stage 20) A fragmented export's encoded samples taken from its app sinks into KompozR's muxer: those there
    /// now, or (`to_end`) all of them to the streams' ends (the app sinks hold back their end until all is taken).
    fn collect(&mut self, to_end: bool) -> Result<(), String> {
        let f = self.pipeline.f;
        let Some(fragments) = self.fragments.as_mut() else { return Ok(()) };
        let deadline = Instant::now() + STALL;
        loop {
            let mut took = false;
            for i in 0..fragments.branches.len() {
                let branch = &fragments.branches[i];
                if branch.ended || branch.sink.is_null() {
                    continue;
                }
                let wait = if to_end { 20 * MSECOND } else { 0 };
                // SAFETY: the app sink; a sample is a new reference (ours, let go of below).
                let sample = unsafe { (f.gst_app_sink_try_pull_sample)(branch.sink, wait) };
                if sample.is_null() {
                    // SAFETY: as above.
                    if unsafe { (f.gst_app_sink_is_eos)(branch.sink) } != 0 {
                        fragments.branches[i].ended = true;
                    }
                    continue;
                }
                took = true;
                // SAFETY: the sample's buffer and caps borrowed while it lives: its bytes copied, its flags and time
                // read; the sample let go of.
                let taken = unsafe {
                    let buffer = (f.gst_sample_get_buffer)(sample);
                    let result = if buffer.is_null() {
                        Ok(None)
                    } else {
                        let flags = (*buffer).mini.flags;
                        let raw = if (*buffer).pts != CLOCK_TIME_NONE { (*buffer).pts } else { (*buffer).dts };
                        // (the stream's time: encoders put their output 1000 hours on, in their segment too)
                        let segment = (f.gst_sample_get_segment)(sample);
                        let mut pts = raw;
                        if raw != CLOCK_TIME_NONE
                            && !segment.is_null()
                            && (f.gst_segment_to_stream_time_full)(segment, FORMAT_TIME, raw, &mut pts) < 0
                        {
                            pts = 0;
                        }
                        // (h264parse marks its key frames with their parameter sets as headers: only sound's
                        // headers, Opus's, aren't samples)
                        let header = flags & BUFFER_FLAG_HEADER != 0 && branch.mime.starts_with("audio/");
                        let config = if branch.config.is_none() {
                            fragments.track_of(f, branch, (f.gst_sample_get_caps)(sample)).map(Some)
                        } else {
                            Ok(None)
                        };
                        config.map(|config| {
                            let sample = (!header && pts != CLOCK_TIME_NONE).then(|| {
                                (
                                    super::software_decoder::bytes_of(f, buffer as Ptr),
                                    (pts / 1000) as i64,
                                    flags & BUFFER_FLAG_DELTA_UNIT == 0,
                                )
                            });
                            Some((config, sample))
                        })
                    };
                    (f.gst_mini_object_unref)(sample);
                    result
                };
                if let Some((config, sample)) = taken? {
                    let branch = &mut fragments.branches[i];
                    if config.is_some() {
                        branch.config = config;
                    }
                    if let Some(s) = sample.filter(|s| !s.0.is_empty()) {
                        branch.queued.push_back(s);
                    }
                }
            }
            let all_ended = fragments.branches.iter().all(|b| b.ended);
            fragments.feed_ready(all_ended)?;
            if !to_end || fragments.branches.iter().all(|b| b.ended || b.sink.is_null()) {
                return Ok(());
            }
            if took {
                continue;
            }
            if let Some(e) = self.pipeline.take_error() {
                return Err(e);
            }
            if Instant::now() >= deadline {
                return Err(format!("the encoders gave nothing for {} s", STALL.as_secs()));
            }
        }
    }

    /// `bytes` pushed into `src` at `time_us` for `duration_ns`.
    fn push(&self, src: Ptr, bytes: &[u8], time_us: i64, duration_ns: u64) -> Result<(), String> {
        let f = self.pipeline.f;
        // SAFETY: a new buffer holding a copy of the bytes (writable: ours), its times set, given to the app source
        // (which takes it).
        let flow = unsafe {
            let buffer = (f.gst_buffer_new_memdup)(bytes.as_ptr() as Ptr, bytes.len());
            if buffer.is_null() {
                return Err("no memory for a buffer".into());
            }
            (*buffer).pts = time_us.max(0) as u64 * 1000;
            (*buffer).dts = CLOCK_TIME_NONE;
            (*buffer).duration = duration_ns;
            (f.gst_app_src_push_buffer)(src, buffer)
        };
        if let Some(e) = self.pipeline.take_error() {
            return Err(e);
        }
        if flow != FLOW_OK {
            // (the error that stopped it, posted as it did)
            let why = self.pipeline.wait(0, Duration::from_secs(1), |_, _| false).err();
            return Err(why.unwrap_or_else(|| format!("the encoder refused a buffer (flow {flow})")));
        }
        Ok(())
    }
}

/// The video source's caps: the encoding's size and rate, NV12 (SDR, BT.709) or P010 (HDR: BT.2020 in PQ or HLG,
/// its static metadata).
///
/// # Safety
/// `src` is an app source.
unsafe fn set_video_caps(f: &Functions, src: Ptr, v: &VideoEncoding) -> Result<(), String> {
    let (fps_n, fps_d) = fraction(v.frame_rate);
    let (format, colorimetry) = match v.hdr {
        None => ("NV12", "bt709"),
        Some((kompoz_video::ColorTransfer::Hlg, _)) => ("P010_10LE", "bt2100-hlg"),
        Some(_) => ("P010_10LE", "bt2100-pq"),
    };
    let text = format!(
        "video/x-raw,format={format},width={},height={},framerate={fps_n}/{fps_d},pixel-aspect-ratio=1/1,\
         colorimetry={colorimetry},interlace-mode=progressive",
        v.width, v.height
    );
    let c = CString::new(text).map_err(|e| e.to_string())?;
    // SAFETY: caps made (ours), the HDR metadata added to them, set on the source (which refs them), let go of.
    unsafe {
        let caps = (f.gst_caps_from_string)(c.as_ptr());
        if caps.is_null() {
            return Err("GStreamer refused the pictures' caps".into());
        }
        if let Some((_, Some(m))) = &v.hdr {
            let xy = |p: (f32, f32)| [(p.0 / 0.00002).round() as u16, (p.1 / 0.00002).round() as u16];
            let mastering = MasteringDisplayInfo {
                primaries: [xy(m.red), xy(m.green), xy(m.blue)],
                white_point: xy(m.white),
                max_luminance: (m.max_mastering_luminance / 0.0001).round() as u32,
                min_luminance: (m.min_mastering_luminance / 0.0001).round() as u32,
            };
            if m.max_mastering_luminance > 0.0 {
                (f.gst_video_mastering_display_info_add_to_caps)(&mastering, caps);
            }
            if m.max_content_light_level > 0.0 {
                let light = ContentLightLevel {
                    max_content_light_level: m.max_content_light_level.round().clamp(0.0, 65535.0) as u16,
                    max_frame_average_light_level: m.max_frame_average_light_level.round().clamp(0.0, 65535.0) as u16,
                };
                (f.gst_video_content_light_level_add_to_caps)(&light, caps);
            }
        }
        (f.g_object_set)(src, c"caps".as_ptr(), caps, std::ptr::null::<c_char>());
        (f.gst_mini_object_unref)(caps);
    }
    Ok(())
}

/// The sound source's caps: interleaved floats at the encoding's rate and channels.
///
/// # Safety
/// `src` is an app source.
unsafe fn set_audio_caps(f: &Functions, src: Ptr, a: &AudioEncoding) -> Result<(), String> {
    let text = format!(
        "audio/x-raw,format=F32LE,layout=interleaved,rate={},channels={}",
        a.sample_rate.max(1),
        a.channels.clamp(1, 8)
    );
    let c = CString::new(text).map_err(|e| e.to_string())?;
    // SAFETY: caps made (ours), set on the source (which refs them), let go of.
    unsafe {
        let caps = (f.gst_caps_from_string)(c.as_ptr());
        if caps.is_null() {
            return Err("GStreamer refused the sound's caps".into());
        }
        (f.g_object_set)(src, c"caps".as_ptr(), caps, std::ptr::null::<c_char>());
        (f.gst_mini_object_unref)(caps);
    }
    Ok(())
}

/// A frame rate as a fraction (29.97 as 30000/1001).
pub(super) fn fraction(rate: f32) -> (i32, i32) {
    let rate = rate.clamp(1.0, 240.0) as f64;
    if (rate - rate.round()).abs() < 0.001 {
        return (rate.round() as i32, 1);
    }
    let ntsc = rate * 1.001;
    if (ntsc - ntsc.round()).abs() < 0.002 {
        return (ntsc.round() as i32 * 1000, 1001);
    }
    ((rate * 1000.0).round() as i32, 1000)
}

impl Drop for GstSink {
    fn drop(&mut self) {
        let f = self.pipeline.f;
        self.pipeline.set_state(STATE_NULL);
        // SAFETY: the sources' and app sinks' references (taken by name), let go of once, the pipeline stopped.
        unsafe {
            let sinks = self.fragments.iter().flat_map(|fr| fr.branches.iter().map(|b| b.sink));
            for element in [self.video, self.audio].into_iter().chain(sinks) {
                if !element.is_null() {
                    (f.gst_object_unref)(element);
                }
            }
        }
    }
}

impl MediaSink for GstSink {
    fn video_layout(&self) -> Option<YuvLayout> {
        self.layout
    }

    fn write_video(&mut self, yuv: &[u8], time_us: i64) -> Result<(), String> {
        let layout = self.layout.ok_or("the export has no video")?;
        if yuv.len() < layout.len() {
            return Err(format!("a picture of {} bytes, not {}", yuv.len(), layout.len()));
        }
        self.wait_for_room(self.video, self.video_limit)?;
        self.push(self.video, &yuv[..layout.len()], time_us, self.frame_ns)?;
        self.frames += 1;
        self.end_us = self.end_us.max(time_us + (self.frame_ns / 1000) as i64);
        self.collect(false)
    }

    fn write_audio(&mut self, samples: &[f32], time_us: i64) -> Result<(), String> {
        let (rate, channels) = self.audio_format.ok_or("the export has no sound")?;
        if samples.is_empty() {
            return Ok(());
        }
        let frames = (samples.len() / channels) as u64;
        let bytes: Vec<u8> = samples[..frames as usize * channels].iter().flat_map(|s| s.to_le_bytes()).collect();
        self.wait_for_room(self.audio, self.audio_limit)?;
        let duration_ns = frames * SECOND / rate as u64;
        self.push(self.audio, &bytes, time_us, duration_ns)?;
        self.end_us = self.end_us.max(time_us + (duration_ns / 1000) as i64);
        self.collect(false)
    }

    fn finish(mut self: Box<Self>) -> Result<SinkResult, String> {
        let f = self.pipeline.f;
        for src in [self.video, self.audio] {
            if !src.is_null() {
                // SAFETY: the app source's end of stream.
                unsafe { (f.gst_app_src_end_of_stream)(src) };
            }
        }
        // (fragmented: the encoders' last samples taken — the app sinks end once all is — and the muxer's last
        // fragment written)
        let fragmented = match self.collect(true) {
            Ok(()) => self.fragments.as_mut().and_then(|fr| fr.muxer.take()).map(|muxer| muxer.finish()),
            Err(e) => Some(Err(e)),
        };
        // (the encoders drained, the muxer's file finished: its end of stream)
        let ended = match &fragmented {
            Some(Err(e)) => Err(e.clone()),
            _ => self.pipeline.wait(MESSAGE_EOS, Duration::from_secs(600), |_, _| true),
        };
        self.pipeline.set_state(STATE_NULL);
        let remove = |path: &Option<String>| {
            if let Some(path) = path {
                let _ = std::fs::remove_file(path);
            }
        };
        match ended {
            Err(e) => {
                remove(&self.path);
                Err(e)
            }
            Ok(None) => {
                remove(&self.path);
                Err("the encoders didn't finish within 10 minutes".into())
            }
            Ok(Some(_)) => Ok(SinkResult {
                file_size: match (fragmented, &self.path) {
                    (Some(written), _) => written? as i64,
                    (None, Some(path)) => std::fs::metadata(path).map(|m| m.len() as i64).unwrap_or(0),
                    (None, None) => 0,
                },
                video_encoder_name: self.video_encoder.clone(),
                audio_encoder_name: self.audio_encoder.clone(),
                video_frames: self.frames,
                duration_us: self.end_us,
            }),
        }
    }

    fn abandon(self: Box<Self>) {
        self.pipeline.set_state(STATE_NULL);
        if let Some(path) = &self.path {
            let _ = std::fs::remove_file(path);
        }
    }
}

// ---- The platform's side ----

/// (stage 20) Linux's exports on GStreamer, set as the platform starts
/// (`kompoz_media_engine::export::set_export_platform`, as Android's MediaCodec one is).
pub struct LinuxExport;

impl ExportPlatform for LinuxExport {
    fn open_video(&self, uri: &str, hardware_frames: bool) -> Result<Option<Box<dyn VideoDecoder>>, String> {
        let lib = lib().map_err(no_gstreamer)?;
        let f = &lib.f;
        // (GStreamer has no Dolby Vision decoder: its base layer, or refused)
        let color = MediaColor::of_uri(uri, false, |_| true);
        if let Some(why) = &color.refused {
            return Err(why.clone());
        }
        let caps = if hardware_frames { frame_caps(f) } else { memory_caps() };
        let Some(source) = Source::open(uri, true, &caps, Some(color.clone()))? else { return Ok(None) };
        let orientation = source.orientation();
        let mime = source.pads.mime.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut decoder = GstVideoDecoder {
            info: VideoTrackInfo {
                display_size: (0, 0),
                duration_us: source.duration_us,
                frame_rate: None,
                color: VideoColor::default(),
                mime: if mime.is_empty() { "video/raw".into() } else { mime },
            },
            source,
            color,
            orientation,
        };
        // The first frame: its size as shown, its colours, the stream's rate.
        let sample = decoder.source.preroll()?;
        // SAFETY: the prerolled sample (ours): its caps read, made a frame (dropped: the buffer let go of), the
        // sample unreferenced.
        let first = unsafe {
            let caps = (f.gst_sample_get_caps)(sample);
            if !caps.is_null() {
                let st = (f.gst_caps_get_structure)(caps, 0);
                let (mut n, mut d) = (0, 0);
                if (f.gst_structure_get_fraction)(st, c"framerate".as_ptr(), &mut n, &mut d) != 0 && n > 0 && d > 0 {
                    decoder.info.frame_rate = Some(n as f32 / d as f32);
                }
            }
            let first = decoder.frame(sample);
            (f.gst_mini_object_unref)(sample);
            first
        };
        let (time, mut frame) = first?;
        decoder.color.apply(&mut frame, time);
        decoder.info.display_size = frame.display_size;
        decoder.info.color = frame.color;
        drop(frame);
        decoder.source.play()?;
        Ok(Some(Box::new(decoder)))
    }

    fn open_audio(&self, uri: &str) -> Result<Option<Box<dyn AudioDecoder>>, String> {
        let lib = lib().map_err(no_gstreamer)?;
        let f = &lib.f;
        let caps = c"audio/x-raw, format=(string)F32LE, layout=(string)interleaved";
        let Some(source) = Source::open(uri, false, caps, None)? else { return Ok(None) };
        let sample = source.preroll()?;
        // SAFETY: the prerolled sample (ours): its caps' rate and channels read, the sample unreferenced.
        let format = unsafe {
            let caps = (f.gst_sample_get_caps)(sample);
            let (mut rate, mut channels) = (0, 0);
            if !caps.is_null() {
                let st = (f.gst_caps_get_structure)(caps, 0);
                (f.gst_structure_get_int)(st, c"rate".as_ptr(), &mut rate);
                (f.gst_structure_get_int)(st, c"channels".as_ptr(), &mut channels);
            }
            (f.gst_mini_object_unref)(sample);
            PcmFormat { sample_rate: rate.max(0) as u32, channels: channels.max(0) as usize }
        };
        if format.sample_rate == 0 || format.channels == 0 {
            return Err("the sound's format isn't known".into());
        }
        source.play()?;
        Ok(Some(Box::new(GstAudioDecoder { source, format })))
    }

    fn can_encode(&self, mime: &str, hdr: bool) -> bool {
        let Ok(lib) = lib() else { return false };
        let f = &lib.f;
        if !has_element(f, c"mp4mux") && !has_element(f, c"qtmux") {
            return false;
        }
        if hdr && mime != "video/hevc" {
            return false;
        }
        if encoder_for(f, mime, hdr).is_none() {
            return false;
        }
        // (a video stream needs its parser for the muxer; a sound one goes without where it has none)
        mime.starts_with("audio/") || has_element(f, &CString::new(parser_of(mime)).unwrap_or_default())
    }

    fn create_sink(&self, settings: &SinkSettings) -> Result<Box<dyn MediaSink>, String> {
        Ok(Box::new(GstSink::create(settings)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codecs_are_named_as_media3_names_them() {
        assert_eq!(codec_mime("video/x-h264", None), "video/avc");
        assert_eq!(codec_mime("video/x-h265", None), "video/hevc");
        assert_eq!(codec_mime("video/x-vp9", None), "video/x-vnd.on2.vp9");
        assert_eq!(codec_mime("video/mpeg", Some(4)), "video/mp4v-es");
        assert_eq!(codec_mime("audio/mpeg", Some(4)), "audio/mp4a-latm");
        assert_eq!(codec_mime("audio/mpeg", Some(1)), "audio/mpeg");
        assert_eq!(codec_mime("video/x-something", None), "video/x-something");
    }

    #[test]
    fn encoders_are_tried_hardware_first_and_each_format_has_a_software_one() {
        for mime in ["video/avc", "video/hevc"] {
            let list = encoder_candidates(mime);
            let first_software = list.iter().position(|e| !is_hardware(e)).expect("a software encoder");
            assert!(list[..first_software].iter().all(|e| is_hardware(e)), "{mime}: {list:?}");
            assert!(list[first_software..].iter().all(|e| !is_hardware(e)), "{mime}: {list:?}");
        }
        assert!(encoder_candidates("audio/mp4a-latm").contains(&"avenc_aac"));
        assert_eq!(encoder_candidates("audio/opus"), ["opusenc"]);
        assert!(encoder_candidates("video/av01").is_empty());
        assert_eq!(parser_of("video/avc"), "h264parse");
        assert_eq!(parser_of("audio/mp4a-latm"), "aacparse");
    }

    #[test]
    fn encoders_get_their_bitrate_in_their_own_unit_and_a_key_frame_every_two_seconds() {
        assert_eq!(
            encoder_settings("x264enc", 6_000_000, 30.0, KEY_FRAME_INTERVAL_US),
            vec![("bitrate", "6000".to_string()), ("key-int-max", "60".to_string())]
        );
        assert_eq!(
            encoder_settings("openh264enc", 6_000_000, 25.0, KEY_FRAME_INTERVAL_US)[0],
            ("bitrate", "6000000".to_string())
        );
        assert_eq!(
            encoder_settings("nvh264enc", 2_000_000, 60.0, KEY_FRAME_INTERVAL_US)[1],
            ("gop-size", "120".to_string())
        );
        assert_eq!(
            encoder_settings("avenc_aac", 128_000, 0.0, KEY_FRAME_INTERVAL_US),
            vec![("bitrate", "128000".to_string())]
        );
        assert!(encoder_settings("v4l2h264enc", 1, 30.0, KEY_FRAME_INTERVAL_US).is_empty());
        // (a fragmented output's: a key frame each fragment, here half a second)
        assert_eq!(encoder_settings("x264enc", 6_000_000, 30.0, 500_000)[1], ("key-int-max", "15".to_string()));
        // (1080p30: about 6 Mbit/s in H.264, less in HEVC, more for HDR; never under 200 kbit/s)
        let avc = default_video_bitrate(1920, 1080, 30.0, false, false);
        assert!((6_000_000..=6_500_000).contains(&avc), "{avc}");
        assert!(default_video_bitrate(1920, 1080, 30.0, true, false) < avc);
        assert!(
            default_video_bitrate(1920, 1080, 30.0, true, true) > default_video_bitrate(1920, 1080, 30.0, true, false)
        );
        assert_eq!(default_video_bitrate(16, 16, 1.0, false, false), 200_000);
    }

    #[test]
    fn pictures_are_laid_out_as_gstreamer_lays_out_nv12_and_p010() {
        let l = sink_layout(130, 75, false);
        assert_eq!((l.stride, l.slice_height), (132, 76));
        assert_eq!(l.len(), 132 * 76 + 132 * 38);
        let p = sink_layout(1920, 1080, true);
        assert_eq!((p.stride, p.slice_height, p.ten_bit), (3840, 1080, true));
        assert_eq!(p.len(), 3840 * 1080 * 3 / 2);
        assert!(video_input_caps(true).contains("P010_10LE") && !video_input_caps(true).contains("NV12"));
        assert!(video_input_caps(false).contains("NV12") && !video_input_caps(false).contains("10LE"));
    }

    #[test]
    fn turns_rates_samples_and_errors() {
        assert_eq!(orientation_tag(90), Some("rotate-90"));
        assert_eq!(orientation_tag(-90), Some("rotate-270"));
        assert_eq!(orientation_tag(0), None);
        assert_eq!(fraction(30.0), (30, 1));
        assert_eq!(fraction(29.97), (30000, 1001));
        assert_eq!(fraction(23.976), (24000, 1001));
        assert_eq!(fraction(12.5), (12500, 1000));
        let bytes: Vec<u8> = [0.5f32, -1.0].iter().flat_map(|s| s.to_le_bytes()).chain([1, 2]).collect();
        assert_eq!(f32_samples(&bytes), vec![0.5, -1.0]);
        assert_eq!(
            describe_error("Internal data stream error.", Some("gstqtdemux.c(1): qtdemux\nstreaming stopped"), &[]),
            "Internal data stream error. (streaming stopped)"
        );
        let missing = describe_error(
            "Your GStreamer installation is missing a plug-in.",
            None,
            &["H.265 (Main Profile) decoder".into()],
        );
        assert!(missing.contains("missing: H.265 (Main Profile) decoder"), "{missing}");
        assert!(missing.contains("gst-libav"), "{missing}");
    }
}
