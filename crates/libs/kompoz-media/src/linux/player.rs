//! The media player's engine on Linux (kompoz-media-engine's `PlaybackEngine`): GStreamer's `playbin3`, loaded at run
//! time (`dlopen` of libgstreamer-1.0.so.0 and its app library: a binary that runs where GStreamer isn't installed,
//! its players then failing to open a media with an error saying so), one pipeline per session — Nucleus's Linux
//! engine (`nucleus_mediaplayer_linux.c`) in Rust, through FFI of our own.
//!
//! Each session has a bus thread of its own, which handles every pipeline message (readiness, seeks landing, the
//! end, errors, tracks) and the periodic work (the subtitle cues showing). Frames are taken on GStreamer's video
//! streaming thread at their presentation time (the app sink syncs on the clock) as the decoder gave them (stage 17
//! V7): a VA-API decoder's dmabufs where the renderer's GPU is the decoder's (the app sink's caps ask for the DRM
//! formats and modifiers it imports), else the planes in memory (4:2:0 YCbCr at 8 to 16 bits, or RGB; other formats
//! converted by `videoconvert`, which passes these through), with their colorimetry, chroma site and HDR metadata,
//! turned as the stream's orientation tag says; the buffer is held (not copied) until the renderer, which converts it
//! on the GPU, is done with it. Each is handed to the session's [`VideoOutput`] under its lock, so the UI thread that
//! takes it sees all of what the streaming thread wrote (the lock's release and acquire: without them a frame
//! handed over is a data race, as ThreadSanitizer finds). Thumbnails ([`decode_frame`]) are still RGBA on the
//! CPU (`videoflip ! videoconvert`). Subtitles carried by the media are read as their buffers reach a fake sink
//! (an app sink there stalls playbin3's preroll) and kept with their times; those containing the position are
//! reported. HTTP headers go to the source element as it is made (souphttpsrc's `extra-headers`, `user-agent`).
//!
//! Every report goes through the session's listener while its callback lock is held and the session isn't
//! released; `release` sets that under the lock, stops the pipeline (every streaming thread stops) and joins the bus
//! thread, so nothing is reported once it returns, and nothing of the session is touched by GStreamer after.
//!
//! The audio goes through a filter of ours (`audioconvert ! F32 ! queue ! [scaletempo] ! audioconvert`): the effects
//! (loudness, equalizer, the output level: kompoz-media-engine's `audio`, Nucleus's `audio_effects.h` in Rust) run on
//! it as it leaves the stretcher, and the silences are watched as it enters the queue — up to 2 s ahead of what is
//! heard — and jumped over when `skipSilence` is on (GStreamer has no such setting; Nucleus's Linux engine ignores it).
//!
//! Adaptive streams (HLS, DASH, Smooth Streaming) are played by GStreamer's own demuxers (hlsdemux2, dashdemux2,
//! mssdemux2), which don't tell their variants: the manifest is read once more by kompoz-media-engine's formats
//! (kompoz-media-hls, -dash, -smoothstreaming, as Nucleus's Linux engine reads it), its video variants reported as
//! the `v:` tracks — one chosen is played by pinning the demuxer's bitrate range to it, what it buffered of another
//! dropped by a seek to where playback is — and a DASH manifest's events delivered as timed metadata when playback
//! crosses them. A live stream's window runs to what the demuxer has loaded past its edge. A stored download plays
//! from the device ([`kompoz_media_engine::downloads::playable_uri`]: its file, or the loopback server's URL).
//!
//! (stage 21) A playlist's next item of sound alone is queued in the session's playbin3 (its `uri` set as the current
//! one is about to finish: GStreamer's gapless playback), each stream trimmed by GStreamer's own parsers and decoders
//! (mpegaudioparse's LAME/Xing delay and padding, qtdemux's edit lists, Ogg's pre-skip and granules); the next item is
//! reported as its stream starts (STREAM_START). The engine doesn't overlap two items: a crossfade is the player's
//! (two sessions, their volumes faded).
//!
//! The only `unsafe` code of the engine is here, each block saying why it holds.

#![allow(unsafe_code)]

use kompoz_media_engine::audio::{AudioEffects, AudioTap, EffectsProcessor, SilenceSkipper};
use kompoz_media_engine::engine::{
    EngineConfig, FrameDecoder, MediaInfo, PlaybackEngine, PlaybackSession, SessionErrorKind, SessionListener,
    UnavailableEngine, VideoFrame, VideoOutput, display_width, set_media_http_client,
    set_platform_playback_engine_factory, unplayable_sound,
};
use kompoz_media_engine::{
    ChromaSiting, EqualizerBand, ExtensionRendererMode, GpuVideoFrame, HdrMetadata, MediaTrack, PicturePart,
    PlaybackStats, SeekMode, TimedMetadata, TrackType, VideoBuffer, VideoColor, VideoPixelFormat,
};
use kompoz_platform_sys::linux::sys::Library;
use kompoz_video::{DmaBufPlane, PlaneLayout, drm};
use std::collections::{BTreeMap, HashMap};
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_uint, c_ulong, c_void};
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

mod callbacks;
mod cuda;
mod export;
mod gpu_frames;
mod pipeline;
mod session;
mod software_decoder;
mod software_sound;
mod typefind_gate;

use callbacks::*;
pub use export::LinuxExport;
use gpu_frames::*;
use session::*;
use typefind_gate::TypefindGate;

/// (stage 18) How many times KompozR's decoder elements (`kompozav1dec`, `kompozvp9dec`, `kompozvp8dec`,
/// `kompoztheoradec`) opened to decode a stream in this process: which decoder played, for tests and diagnostics.
pub fn kompoz_decoders_opened() -> u64 {
    software_decoder::OPENED.load(Ordering::Relaxed)
}

/// (stage 20) How many frames of NVIDIA's decoders were copied by CUDA into a renderer's images in this process
/// (inside the GPU: their frames in CUDA's memory, where the renderer's GPU takes them so), for tests and
/// diagnostics.
pub fn cuda_frames_copied() -> u64 {
    cuda::COPIED.load(Ordering::Relaxed)
}

/// (stage 18) How many times KompozR's sound decoder elements (`kompozopusdec`, `kompozvorbisdec`, `kompozflacdec`,
/// `kompozmpadec`) opened to decode a stream in this process.
pub fn kompoz_sound_decoders_opened() -> u64 {
    software_sound::OPENED.load(Ordering::Relaxed)
}

type Ptr = *mut c_void;
type GType = usize;
type Gboolean = c_int;
type ClockTime = u64;

const CLOCK_TIME_NONE: ClockTime = u64::MAX;
/// How much decoded audio the audio filter's queue holds: how far ahead the silences are seen.
const AUDIO_LOOKAHEAD: ClockTime = 2 * SECOND;
const MSECOND: u64 = 1_000_000;
const SECOND: u64 = 1_000_000_000;

/// `GError`.
#[repr(C)]
struct GError {
    domain: u32,
    code: c_int,
    message: *const c_char,
}

/// `GList`.
#[repr(C)]
struct GList {
    data: Ptr,
    next: *mut GList,
    prev: *mut GList,
}

/// `GstMiniObject` (gstreamer's ABI: stable within 1.x).
#[repr(C)]
struct MiniObject {
    r#type: GType,
    refcount: c_int,
    lockstate: c_int,
    flags: c_uint,
    copy: Ptr,
    dispose: Ptr,
    free: Ptr,
    priv_uint: c_uint,
    priv_pointer: Ptr,
}

/// `GstBuffer`.
#[repr(C)]
struct Buffer {
    mini: MiniObject,
    pool: Ptr,
    pts: ClockTime,
    dts: ClockTime,
    duration: ClockTime,
    offset: u64,
    offset_end: u64,
}

/// The start of `GstMessage`: what is read of it.
#[repr(C)]
struct Message {
    mini: MiniObject,
    r#type: c_uint,
    timestamp: u64,
    src: Ptr,
    seqnum: u32,
}

/// The start of `GstEvent`.
#[repr(C)]
struct Event {
    mini: MiniObject,
    r#type: c_uint,
}

/// `GstMapInfo`.
#[repr(C)]
struct MapInfo {
    memory: Ptr,
    flags: c_uint,
    data: *mut u8,
    size: usize,
    maxsize: usize,
    user_data: [Ptr; 4],
    reserved: [Ptr; 4],
}

/// The start of `GstPadProbeInfo`.
#[repr(C)]
struct ProbeInfo {
    r#type: c_uint,
    id: c_ulong,
    data: Ptr,
    offset: u64,
    size: c_uint,
}

type SinkCallback = unsafe extern "C" fn(Ptr, Ptr) -> c_int;

/// `GstAppSinkCallbacks`.
#[repr(C)]
struct AppSinkCallbacks {
    eos: Option<unsafe extern "C" fn(Ptr, Ptr)>,
    new_preroll: Option<SinkCallback>,
    new_sample: Option<SinkCallback>,
    new_event: Ptr,
    propose_allocation: Option<unsafe extern "C" fn(Ptr, Ptr, Ptr) -> Gboolean>,
    reserved: [Ptr; 2],
}

type ProbeCallback = unsafe extern "C" fn(Ptr, *mut ProbeInfo, Ptr) -> c_uint;

// The enums' values (the headers').
const MESSAGE_EOS: c_uint = 1;
const MESSAGE_ERROR: c_uint = 2;
const MESSAGE_BUFFERING: c_uint = 32;
const MESSAGE_APPLICATION: c_uint = 16384;
const MESSAGE_ELEMENT: c_uint = 32768;
const MESSAGE_ASYNC_DONE: c_uint = 2097152;
const MESSAGE_STREAM_START: c_uint = 4194304;
const MESSAGE_QOS: c_uint = 16777216;
const MESSAGE_STREAM_COLLECTION: c_uint = 2147483652;
const MESSAGE_STREAMS_SELECTED: c_uint = 2147483653;
const EVENT_FLUSH_STOP: c_uint = 5127;
const EVENT_TAG: c_uint = 20510;
const EVENT_CAPS: c_uint = 12814;
const EVENT_SEEK: c_uint = 51201;
const EVENT_SELECT_STREAMS: c_uint = 66561;
const EVENT_EOS: c_uint = 28174;
const EVENT_SEGMENT: c_uint = 17934;
const PROBE_BUFFER: c_uint = 16;
const PROBE_BUFFER_LIST: c_uint = 32;
const PROBE_EVENT_DOWNSTREAM: c_uint = 64;
const PROBE_EVENT_FLUSH: c_uint = 256;
const PROBE_IDLE: c_uint = 1;
const PAD_SINK: c_uint = 2;
const PROBE_OK: c_uint = 1;
const PROBE_REMOVE: c_uint = 2;
const SEEK_FLUSH: c_uint = 1;
const SEEK_ACCURATE: c_uint = 2;
const SEEK_KEY_UNIT: c_uint = 4;
const SEEK_SNAP_NEAREST: c_uint = 96;
const SEEK_TYPE_SET: c_uint = 1;
const SEEK_TYPE_NONE: c_uint = 0;
const FORMAT_TIME: c_uint = 3;
const FORMAT_BUFFERS: c_uint = 4;
const STATE_NULL: c_uint = 1;
const STATE_READY: c_uint = 2;
const STATE_PAUSED: c_uint = 3;
const STATE_PLAYING: c_uint = 4;
const STATE_CHANGE_FAILURE: c_uint = 0;
const STATE_CHANGE_SUCCESS: c_uint = 1;
const STREAM_TYPE_AUDIO: c_uint = 2;
const STREAM_TYPE_VIDEO: c_uint = 4;
const STREAM_TYPE_TEXT: c_uint = 16;
const STREAM_FLAG_SELECT: c_uint = 2;
const FLOW_OK: c_int = 0;
const FLOW_FLUSHING: c_int = -2;
const MAP_READ: c_uint = 1;
const MAP_WRITE: c_uint = 2;
const CORE_ERROR_MISSING_PLUGIN: c_int = 12;
const STREAM_ERROR_FAILED: c_int = 1;
const STREAM_ERROR_CODEC_NOT_FOUND: c_int = 6;
const STREAM_ERROR_DECODE: c_int = 7;
const G_TYPE_STRING: GType = 64;
// GstPlayFlags (playbin3).
const PLAY_VIDEO: c_uint = 1;
const PLAY_AUDIO: c_uint = 1 << 1;
const PLAY_TEXT: c_uint = 1 << 2;
const PLAY_SOFT_VOLUME: c_uint = 1 << 4;
const PLAY_NATIVE_VIDEO: c_uint = 1 << 6;
const PLAY_BUFFERING: c_uint = 1 << 8;

macro_rules! functions {
    ($($(#[$attr:meta])* $field:ident: fn($($arg:ty),* $(; $dots:tt)?) $(-> $ret:ty)? = $sym:literal;)*) => {
        /// The functions used, looked up once.
        struct Functions {
            $($(#[$attr])* $field: unsafe extern "C" fn($($arg),* $(, $dots)?) $(-> $ret)?,)*
        }
        impl Functions {
            /// Looks each up in one of `libs`.
            fn load(libs: &[&Library]) -> Result<Functions, String> {
                Ok(Functions {
                    $($field: {
                        let p = libs
                            .iter()
                            .find_map(|l| l.symbol($sym))
                            .ok_or_else(|| format!("GStreamer has no {}", $sym.to_string_lossy()))?;
                        // SAFETY: the field's type is the symbol's C signature as the headers declare it (GLib's,
                        // GObject's, GStreamer's and its app and pbutils libraries'), a function pointer as big as
                        // `p`.
                        unsafe { std::mem::transmute_copy::<*mut c_void, unsafe extern "C" fn($($arg),* $(, $dots)?) $(-> $ret)?>(&p) }
                    },)*
                })
            }
        }
    };
}

functions! {
    // GLib
    g_free: fn(Ptr) = c"g_free";
    g_error_free: fn(*mut GError) = c"g_error_free";
    g_filename_to_uri: fn(*const c_char, *const c_char, *mut *mut GError) -> *mut c_char = c"g_filename_to_uri";
    g_list_append: fn(*mut GList, Ptr) -> *mut GList = c"g_list_append";
    g_list_free: fn(*mut GList) = c"g_list_free";
    // GObject
    g_object_set: fn(Ptr, *const c_char; ...) = c"g_object_set";
    g_object_get: fn(Ptr, *const c_char; ...) = c"g_object_get";
    g_object_class_find_property: fn(Ptr, *const c_char) -> Ptr = c"g_object_class_find_property";
    g_signal_connect_data: fn(Ptr, *const c_char, *const c_void, Ptr, Ptr, c_uint) -> c_ulong = c"g_signal_connect_data";
    // GStreamer
    gst_init_check: fn(*mut c_int, *mut *mut *mut c_char, *mut *mut GError) -> Gboolean = c"gst_init_check";
    gst_core_error_quark: fn() -> u32 = c"gst_core_error_quark";
    gst_stream_error_quark: fn() -> u32 = c"gst_stream_error_quark";
    gst_resource_error_quark: fn() -> u32 = c"gst_resource_error_quark";
    gst_element_factory_make: fn(*const c_char, *const c_char) -> Ptr = c"gst_element_factory_make";
    gst_element_factory_find: fn(*const c_char) -> Ptr = c"gst_element_factory_find";
    gst_element_factory_list_get_elements: fn(u64, c_uint) -> *mut GList = c"gst_element_factory_list_get_elements";
    gst_element_factory_list_filter: fn(*mut GList, Ptr, c_uint, Gboolean) -> *mut GList = c"gst_element_factory_list_filter";
    gst_plugin_feature_list_free: fn(*mut GList) = c"gst_plugin_feature_list_free";
    gst_plugin_feature_get_rank: fn(Ptr) -> c_uint = c"gst_plugin_feature_get_rank";
    gst_plugin_feature_set_rank: fn(Ptr, c_uint) = c"gst_plugin_feature_set_rank";
    gst_element_get_factory: fn(Ptr) -> Ptr = c"gst_element_get_factory";
    gst_element_get_type: fn() -> GType = c"gst_element_get_type";
    g_type_check_instance_is_a: fn(Ptr, GType) -> Gboolean = c"g_type_check_instance_is_a";
    gst_object_get_name: fn(Ptr) -> *mut c_char = c"gst_object_get_name";
    gst_object_ref_sink: fn(Ptr) -> Ptr = c"gst_object_ref_sink";
    gst_object_ref: fn(Ptr) -> Ptr = c"gst_object_ref";
    gst_context_new: fn(*const c_char, Gboolean) -> Ptr = c"gst_context_new";
    gst_context_writable_structure: fn(Ptr) -> Ptr = c"gst_context_writable_structure";
    gst_element_set_context: fn(Ptr, Ptr) = c"gst_element_set_context";
    gst_object_unref: fn(Ptr) = c"gst_object_unref";
    gst_mini_object_unref: fn(Ptr) = c"gst_mini_object_unref";
    gst_mini_object_make_writable: fn(Ptr) -> Ptr = c"gst_mini_object_make_writable";
    gst_parse_bin_from_description: fn(*const c_char, Gboolean, *mut *mut GError) -> Ptr = c"gst_parse_bin_from_description";
    gst_bin_new: fn(*const c_char) -> Ptr = c"gst_bin_new";
    gst_bin_add: fn(Ptr, Ptr) -> Gboolean = c"gst_bin_add";
    gst_bin_remove: fn(Ptr, Ptr) -> Gboolean = c"gst_bin_remove";
    gst_bin_get_by_name: fn(Ptr, *const c_char) -> Ptr = c"gst_bin_get_by_name";
    gst_element_link: fn(Ptr, Ptr) -> Gboolean = c"gst_element_link";
    gst_element_unlink: fn(Ptr, Ptr) = c"gst_element_unlink";
    gst_element_sync_state_with_parent: fn(Ptr) -> Gboolean = c"gst_element_sync_state_with_parent";
    gst_element_get_static_pad: fn(Ptr, *const c_char) -> Ptr = c"gst_element_get_static_pad";
    gst_element_add_pad: fn(Ptr, Ptr) -> Gboolean = c"gst_element_add_pad";
    gst_ghost_pad_new: fn(*const c_char, Ptr) -> Ptr = c"gst_ghost_pad_new";
    gst_child_proxy_get_children_count: fn(Ptr) -> c_uint = c"gst_child_proxy_get_children_count";
    gst_child_proxy_get_child_by_index: fn(Ptr, c_uint) -> Ptr = c"gst_child_proxy_get_child_by_index";
    gst_pad_get_direction: fn(Ptr) -> c_uint = c"gst_pad_get_direction";
    gst_pad_add_probe: fn(Ptr, c_uint, ProbeCallback, Ptr, Ptr) -> c_ulong = c"gst_pad_add_probe";
    gst_pad_get_current_caps: fn(Ptr) -> Ptr = c"gst_pad_get_current_caps";
    gst_pad_query_caps: fn(Ptr, Ptr) -> Ptr = c"gst_pad_query_caps";
    gst_caps_to_string: fn(Ptr) -> *mut c_char = c"gst_caps_to_string";
    gst_pad_get_sticky_event: fn(Ptr, c_uint, c_uint) -> Ptr = c"gst_pad_get_sticky_event";
    gst_element_set_state: fn(Ptr, c_uint) -> c_uint = c"gst_element_set_state";
    gst_element_get_state: fn(Ptr, *mut c_uint, *mut c_uint, ClockTime) -> c_uint = c"gst_element_get_state";
    gst_element_get_bus: fn(Ptr) -> Ptr = c"gst_element_get_bus";
    gst_element_query_position: fn(Ptr, c_uint, *mut i64) -> Gboolean = c"gst_element_query_position";
    gst_element_query_duration: fn(Ptr, c_uint, *mut i64) -> Gboolean = c"gst_element_query_duration";
    gst_element_query: fn(Ptr, Ptr) -> Gboolean = c"gst_element_query";
    gst_element_send_event: fn(Ptr, Ptr) -> Gboolean = c"gst_element_send_event";
    gst_element_seek_simple: fn(Ptr, c_uint, c_uint, i64) -> Gboolean = c"gst_element_seek_simple";
    gst_bus_timed_pop: fn(Ptr, ClockTime) -> Ptr = c"gst_bus_timed_pop";
    gst_bus_post: fn(Ptr, Ptr) -> Gboolean = c"gst_bus_post";
    gst_message_new_application: fn(Ptr, Ptr) -> Ptr = c"gst_message_new_application";
    gst_message_get_structure: fn(Ptr) -> Ptr = c"gst_message_get_structure";
    gst_message_parse_error: fn(Ptr, *mut *mut GError, *mut *mut c_char) = c"gst_message_parse_error";
    gst_message_parse_buffering: fn(Ptr, *mut c_int) = c"gst_message_parse_buffering";
    gst_message_parse_qos_stats: fn(Ptr, *mut c_uint, *mut u64, *mut u64) = c"gst_message_parse_qos_stats";
    gst_message_parse_stream_collection: fn(Ptr, *mut Ptr) = c"gst_message_parse_stream_collection";
    gst_message_streams_selected_get_size: fn(Ptr) -> c_uint = c"gst_message_streams_selected_get_size";
    gst_message_streams_selected_get_stream: fn(Ptr, c_uint) -> Ptr = c"gst_message_streams_selected_get_stream";
    gst_structure_new_empty: fn(*const c_char) -> Ptr = c"gst_structure_new_empty";
    gst_structure_to_string: fn(Ptr) -> *mut c_char = c"gst_structure_to_string";
    gst_message_parse_error_details: fn(Ptr, *mut Ptr) = c"gst_message_parse_error_details";
    gst_structure_has_name: fn(Ptr, *const c_char) -> Gboolean = c"gst_structure_has_name";
    gst_structure_set: fn(Ptr, *const c_char; ...) = c"gst_structure_set";
    gst_structure_free: fn(Ptr) = c"gst_structure_free";
    gst_structure_get_int: fn(Ptr, *const c_char, *mut c_int) -> Gboolean = c"gst_structure_get_int";
    gst_structure_get_fraction: fn(Ptr, *const c_char, *mut c_int, *mut c_int) -> Gboolean = c"gst_structure_get_fraction";
    gst_caps_get_size: fn(Ptr) -> c_uint = c"gst_caps_get_size";
    gst_caps_get_structure: fn(Ptr, c_uint) -> Ptr = c"gst_caps_get_structure";
    gst_caps_from_string: fn(*const c_char) -> Ptr = c"gst_caps_from_string";
    gst_query_new_seeking: fn(c_uint) -> Ptr = c"gst_query_new_seeking";
    gst_query_parse_seeking: fn(Ptr, *mut c_uint, *mut Gboolean, *mut i64, *mut i64) = c"gst_query_parse_seeking";
    gst_query_new_buffering: fn(c_uint) -> Ptr = c"gst_query_new_buffering";
    gst_query_get_n_buffering_ranges: fn(Ptr) -> c_uint = c"gst_query_get_n_buffering_ranges";
    gst_query_parse_nth_buffering_range: fn(Ptr, c_uint, *mut i64, *mut i64) -> Gboolean = c"gst_query_parse_nth_buffering_range";
    gst_query_parse_buffering_range: fn(Ptr, *mut c_uint, *mut i64, *mut i64, *mut i64) = c"gst_query_parse_buffering_range";
    gst_event_new_seek: fn(c_double, c_uint, c_uint, c_uint, i64, c_uint, i64) -> Ptr = c"gst_event_new_seek";
    gst_event_new_select_streams: fn(*mut GList) -> Ptr = c"gst_event_new_select_streams";
    gst_event_get_seqnum: fn(Ptr) -> u32 = c"gst_event_get_seqnum";
    gst_event_parse_segment: fn(Ptr, *mut Ptr) = c"gst_event_parse_segment";
    gst_event_parse_caps: fn(Ptr, *mut Ptr) = c"gst_event_parse_caps";
    gst_event_parse_tag: fn(Ptr, *mut Ptr) = c"gst_event_parse_tag";
    gst_message_get_seqnum: fn(Ptr) -> u32 = c"gst_message_get_seqnum";
    gst_segment_to_stream_time_full: fn(Ptr, c_uint, u64, *mut u64) -> c_int = c"gst_segment_to_stream_time_full";
    gst_tag_list_get_string: fn(Ptr, *const c_char, *mut *mut c_char) -> Gboolean = c"gst_tag_list_get_string";
    gst_tag_list_get_uint: fn(Ptr, *const c_char, *mut c_uint) -> Gboolean = c"gst_tag_list_get_uint";
    gst_stream_collection_get_size: fn(Ptr) -> c_uint = c"gst_stream_collection_get_size";
    gst_stream_collection_get_stream: fn(Ptr, c_uint) -> Ptr = c"gst_stream_collection_get_stream";
    gst_stream_get_stream_type: fn(Ptr) -> c_uint = c"gst_stream_get_stream_type";
    gst_stream_get_stream_flags: fn(Ptr) -> c_uint = c"gst_stream_get_stream_flags";
    gst_stream_get_stream_id: fn(Ptr) -> *const c_char = c"gst_stream_get_stream_id";
    gst_stream_get_tags: fn(Ptr) -> Ptr = c"gst_stream_get_tags";
    gst_stream_get_caps: fn(Ptr) -> Ptr = c"gst_stream_get_caps";
    gst_sample_get_buffer: fn(Ptr) -> *mut Buffer = c"gst_sample_get_buffer";
    gst_sample_get_caps: fn(Ptr) -> Ptr = c"gst_sample_get_caps";
    gst_sample_get_segment: fn(Ptr) -> Ptr = c"gst_sample_get_segment";
    gst_buffer_map: fn(*mut Buffer, *mut MapInfo, c_uint) -> Gboolean = c"gst_buffer_map";
    gst_buffer_find_memory: fn(*mut Buffer, usize, usize, *mut c_uint, *mut c_uint, *mut usize) -> Gboolean = c"gst_buffer_find_memory";
    gst_buffer_peek_memory: fn(*mut Buffer, c_uint) -> Ptr = c"gst_buffer_peek_memory";
    gst_mini_object_ref: fn(Ptr) -> Ptr = c"gst_mini_object_ref";
    gst_structure_get_string: fn(Ptr, *const c_char) -> *const c_char = c"gst_structure_get_string";
    gst_buffer_unmap: fn(*mut Buffer, *mut MapInfo) = c"gst_buffer_unmap";
    // (stage 20) The exports' pipelines (export.rs)
    gst_pipeline_new: fn(*const c_char) -> Ptr = c"gst_pipeline_new";
    gst_parse_launch: fn(*const c_char, *mut *mut GError) -> Ptr = c"gst_parse_launch";
    gst_bus_timed_pop_filtered: fn(Ptr, ClockTime, c_uint) -> Ptr = c"gst_bus_timed_pop_filtered";
    gst_pad_link: fn(Ptr, Ptr) -> c_int = c"gst_pad_link";
    gst_element_factory_get_metadata: fn(Ptr, *const c_char) -> *const c_char = c"gst_element_factory_get_metadata";
    gst_missing_plugin_message_get_description: fn(Ptr) -> *mut c_char = c"gst_missing_plugin_message_get_description";
    gst_app_src_push_buffer: fn(Ptr, *mut Buffer) -> c_int = c"gst_app_src_push_buffer";
    gst_app_src_end_of_stream: fn(Ptr) -> c_int = c"gst_app_src_end_of_stream";
    gst_app_sink_try_pull_sample: fn(Ptr, ClockTime) -> Ptr = c"gst_app_sink_try_pull_sample";
    gst_app_sink_is_eos: fn(Ptr) -> Gboolean = c"gst_app_sink_is_eos";
    // The app library
    gst_app_sink_set_callbacks: fn(Ptr, *mut AppSinkCallbacks, Ptr, Ptr) = c"gst_app_sink_set_callbacks";
    gst_app_sink_pull_sample: fn(Ptr) -> Ptr = c"gst_app_sink_pull_sample";
    gst_app_sink_pull_preroll: fn(Ptr) -> Ptr = c"gst_app_sink_pull_preroll";
    gst_app_sink_try_pull_preroll: fn(Ptr, ClockTime) -> Ptr = c"gst_app_sink_try_pull_preroll";
    // pbutils
    gst_is_missing_plugin_message: fn(Ptr) -> Gboolean = c"gst_is_missing_plugin_message";
    // The video library (stage 17 V7: frames for the GPU)
    gst_buffer_get_video_meta: fn(*mut Buffer) -> Ptr = c"gst_buffer_get_video_meta";
    gst_video_overlay_set_window_handle: fn(Ptr, usize) = c"gst_video_overlay_set_window_handle";
    gst_video_overlay_set_render_rectangle: fn(Ptr, c_int, c_int, c_int, c_int) -> Gboolean = c"gst_video_overlay_set_render_rectangle";
    gst_video_overlay_expose: fn(Ptr) = c"gst_video_overlay_expose";
    gst_video_meta_api_get_type: fn() -> GType = c"gst_video_meta_api_get_type";
    gst_video_crop_meta_api_get_type: fn() -> GType = c"gst_video_crop_meta_api_get_type";
    gst_query_add_allocation_meta: fn(Ptr, GType, Ptr) = c"gst_query_add_allocation_meta";
    gst_video_colorimetry_from_string: fn(*mut Colorimetry, *const c_char) -> Gboolean = c"gst_video_colorimetry_from_string";
    gst_video_color_matrix_to_iso: fn(c_int) -> c_uint = c"gst_video_color_matrix_to_iso";
    gst_video_transfer_function_to_iso: fn(c_int) -> c_uint = c"gst_video_transfer_function_to_iso";
    gst_video_color_primaries_to_iso: fn(c_int) -> c_uint = c"gst_video_color_primaries_to_iso";
    gst_video_mastering_display_info_from_caps: fn(*mut MasteringDisplayInfo, Ptr) -> Gboolean = c"gst_video_mastering_display_info_from_caps";
    gst_video_content_light_level_from_caps: fn(*mut ContentLightLevel, Ptr) -> Gboolean = c"gst_video_content_light_level_from_caps";
    // (stage 18) KompozR's decoders as elements (software_decoder.rs): GObject's types, GstVideoDecoder's API
    g_type_register_static: fn(GType, *const c_char, *const software_decoder::TypeInfo, c_uint) -> GType = c"g_type_register_static";
    g_type_query: fn(GType, *mut software_decoder::TypeQuery) = c"g_type_query";
    g_type_class_ref: fn(GType) -> Ptr = c"g_type_class_ref";
    g_strdup: fn(*const c_char) -> *mut c_char = c"g_strdup";
    g_value_get_boxed: fn(Ptr) -> Ptr = c"g_value_get_boxed";
    gst_element_register: fn(Ptr, *const c_char, c_uint, GType) -> Gboolean = c"gst_element_register";
    gst_pad_template_new: fn(*const c_char, c_uint, c_uint, Ptr) -> Ptr = c"gst_pad_template_new";
    gst_element_class_add_pad_template: fn(Ptr, Ptr) = c"gst_element_class_add_pad_template";
    gst_element_class_set_static_metadata: fn(Ptr, *const c_char, *const c_char, *const c_char, *const c_char) = c"gst_element_class_set_static_metadata";
    gst_element_message_full: fn(Ptr, c_uint, u32, c_int, *mut c_char, *mut c_char, *const c_char, *const c_char, c_int) = c"gst_element_message_full";
    gst_object_get_parent: fn(Ptr) -> Ptr = c"gst_object_get_parent";
    // (stage 20) typefind_gate.rs: `have-type`'s emission hook
    g_type_from_name: fn(*const c_char) -> GType = c"g_type_from_name";
    g_signal_lookup: fn(*const c_char, GType) -> c_uint = c"g_signal_lookup";
    g_signal_add_emission_hook: fn(c_uint, u32, unsafe extern "C" fn(Ptr, c_uint, Ptr, Ptr) -> Gboolean, Ptr, Ptr) -> c_ulong = c"g_signal_add_emission_hook";
    g_value_get_object: fn(Ptr) -> Ptr = c"g_value_get_object";
    gst_structure_get_value: fn(Ptr, *const c_char) -> Ptr = c"gst_structure_get_value";
    gst_value_array_get_size: fn(Ptr) -> c_uint = c"gst_value_array_get_size";
    gst_value_array_get_value: fn(Ptr, c_uint) -> Ptr = c"gst_value_array_get_value";
    gst_query_find_allocation_meta: fn(Ptr, GType, *mut c_uint) -> Gboolean = c"gst_query_find_allocation_meta";
    gst_meta_api_type_register: fn(*const c_char, *const *const c_char) -> GType = c"gst_meta_api_type_register";
    gst_meta_register: fn(GType, *const c_char, usize, Option<unsafe extern "C" fn(Ptr, Ptr, Ptr) -> Gboolean>, Option<unsafe extern "C" fn(Ptr, Ptr)>, Option<unsafe extern "C" fn(*mut Buffer, Ptr, *mut Buffer, u32, Ptr) -> Gboolean>) -> Ptr = c"gst_meta_register";
    gst_buffer_add_meta: fn(*mut Buffer, Ptr, Ptr) -> Ptr = c"gst_buffer_add_meta";
    gst_buffer_get_meta: fn(*mut Buffer, GType) -> Ptr = c"gst_buffer_get_meta";
    g_quark_from_static_string: fn(*const c_char) -> u32 = c"g_quark_from_static_string";
    gst_buffer_new_wrapped_full: fn(c_uint, Ptr, usize, usize, usize, Ptr, Option<unsafe extern "C" fn(Ptr)>) -> *mut Buffer = c"gst_buffer_new_wrapped_full";
    gst_buffer_add_video_meta_full: fn(*mut Buffer, c_uint, c_int, c_uint, c_uint, c_uint, *const usize, *const c_int) -> Ptr = c"gst_buffer_add_video_meta_full";
    gst_video_format_from_string: fn(*const c_char) -> c_int = c"gst_video_format_from_string";
    gst_video_decoder_get_type: fn() -> GType = c"gst_video_decoder_get_type";
    // (stage 18) The audio library: KompozR's sound decoder elements
    gst_audio_decoder_get_type: fn() -> GType = c"gst_audio_decoder_get_type";
    gst_audio_decoder_finish_frame: fn(Ptr, Ptr, c_int) -> c_int = c"gst_audio_decoder_finish_frame";
    gst_audio_decoder_set_output_format: fn(Ptr, Ptr) -> Gboolean = c"gst_audio_decoder_set_output_format";
    gst_audio_info_new: fn() -> Ptr = c"gst_audio_info_new";
    gst_audio_info_set_format: fn(Ptr, c_int, c_int, c_int, *const c_int) = c"gst_audio_info_set_format";
    gst_audio_info_free: fn(Ptr) = c"gst_audio_info_free";
    gst_audio_format_from_string: fn(*const c_char) -> c_int = c"gst_audio_format_from_string";
    gst_buffer_new_memdup: fn(Ptr, usize) -> *mut Buffer = c"gst_buffer_new_memdup";
    g_value_get_int: fn(Ptr) -> c_int = c"g_value_get_int";
    gst_video_info_to_caps: fn(Ptr) -> Ptr = c"gst_video_info_to_caps";
    // (the layouts' test: GStreamer's own)
    #[cfg_attr(not(test), allow(dead_code))]
    gst_video_info_new: fn() -> Ptr = c"gst_video_info_new";
    #[cfg_attr(not(test), allow(dead_code))]
    gst_video_info_free: fn(Ptr) = c"gst_video_info_free";
    #[cfg_attr(not(test), allow(dead_code))]
    gst_video_info_set_format: fn(Ptr, c_int, c_uint, c_uint) -> Gboolean = c"gst_video_info_set_format";
    gst_video_mastering_display_info_add_to_caps: fn(*const MasteringDisplayInfo, Ptr) -> Gboolean = c"gst_video_mastering_display_info_add_to_caps";
    gst_video_content_light_level_add_to_caps: fn(*const ContentLightLevel, Ptr) -> Gboolean = c"gst_video_content_light_level_add_to_caps";
    gst_video_decoder_set_output_state: fn(Ptr, c_int, c_uint, c_uint, Ptr) -> Ptr = c"gst_video_decoder_set_output_state";
    gst_video_decoder_get_output_state: fn(Ptr) -> Ptr = c"gst_video_decoder_get_output_state";
    gst_video_decoder_negotiate: fn(Ptr) -> Gboolean = c"gst_video_decoder_negotiate";
    gst_video_decoder_finish_frame: fn(Ptr, Ptr) -> c_int = c"gst_video_decoder_finish_frame";
    gst_video_decoder_drop_frame: fn(Ptr, Ptr) -> c_int = c"gst_video_decoder_drop_frame";
    gst_video_decoder_release_frame: fn(Ptr, Ptr) = c"gst_video_decoder_release_frame";
    gst_video_decoder_get_frame: fn(Ptr, c_int) -> Ptr = c"gst_video_decoder_get_frame";
    gst_video_decoder_allocate_output_frame: fn(Ptr, Ptr) -> c_int = c"gst_video_decoder_allocate_output_frame";
    gst_video_codec_frame_unref: fn(Ptr) = c"gst_video_codec_frame_unref";
    gst_video_codec_state_ref: fn(Ptr) -> Ptr = c"gst_video_codec_state_ref";
    gst_video_codec_state_unref: fn(Ptr) = c"gst_video_codec_state_unref";
    gst_video_color_matrix_from_iso: fn(c_uint) -> c_int = c"gst_video_color_matrix_from_iso";
    gst_video_transfer_function_from_iso: fn(c_uint) -> c_int = c"gst_video_transfer_function_from_iso";
    gst_video_color_primaries_from_iso: fn(c_uint) -> c_int = c"gst_video_color_primaries_from_iso";
    // The allocators library
    gst_is_dmabuf_memory: fn(Ptr) -> Gboolean = c"gst_is_dmabuf_memory";
    gst_dmabuf_memory_get_fd: fn(Ptr) -> c_int = c"gst_dmabuf_memory_get_fd";
}

/// The libraries and their functions.
struct Lib {
    f: Functions,
    _libraries: Vec<Library>,
}

// SAFETY: the function pointers are plain values usable from any thread (GStreamer's API is thread-safe); the
// libraries are only kept open.
unsafe impl Send for Lib {}
// SAFETY: as above: nothing in it changes after it is made.
unsafe impl Sync for Lib {}

impl Lib {
    fn load() -> Result<Lib, String> {
        let gst = Library::open(&["libgstreamer-1.0.so.0", "libgstreamer-1.0.so"])?;
        let app = Library::open(&["libgstapp-1.0.so.0", "libgstapp-1.0.so"])?;
        let pbutils = Library::open(&["libgstpbutils-1.0.so.0", "libgstpbutils-1.0.so"])?;
        let glib = Library::open(&["libglib-2.0.so.0"])?;
        let gobject = Library::open(&["libgobject-2.0.so.0"])?;
        let video = Library::open(&["libgstvideo-1.0.so.0", "libgstvideo-1.0.so"])?;
        let allocators = Library::open(&["libgstallocators-1.0.so.0", "libgstallocators-1.0.so"])?;
        let audio = Library::open(&["libgstaudio-1.0.so.0", "libgstaudio-1.0.so"])?;
        let f = Functions::load(&[&gst, &app, &pbutils, &glib, &gobject, &video, &allocators, &audio])?;
        let mut error: *mut GError = std::ptr::null_mut();
        // SAFETY: GStreamer's initialization, without arguments; idempotent if the process initialized it already.
        let ok = unsafe { (f.gst_init_check)(std::ptr::null_mut(), std::ptr::null_mut(), &mut error) };
        if ok == 0 {
            // SAFETY: on failure `error` is a GError GStreamer made (or null), read and freed here.
            let why = unsafe { take_error(&f, error) };
            return Err(format!("GStreamer didn't start: {why}"));
        }
        // SAFETY: a registry lookup by name; the factory found is unreferenced at once.
        let playbin = unsafe { (f.gst_element_factory_find)(c"playbin3".as_ptr()) };
        if playbin.is_null() {
            return Err("GStreamer has no playbin3 (gst-plugins-base 1.22 or later)".into());
        }
        // SAFETY: the reference the lookup gave.
        unsafe { (f.gst_object_unref)(playbin) };
        Ok(Lib { f, _libraries: vec![gst, app, pbutils, glib, gobject, video, allocators, audio] })
    }
}

/// GStreamer, loaded once (none: why, logged once).
fn lib() -> Result<&'static Lib, &'static str> {
    static LIB: OnceLock<Result<Lib, String>> = OnceLock::new();
    match LIB.get_or_init(Lib::load) {
        Ok(lib) => {
            // (stage 18) KompozR's decoders, as elements of this process
            software_decoder::register(&lib.f);
            software_sound::register(&lib.f);
            Ok(lib)
        }
        Err(why) => {
            static TOLD: AtomicBool = AtomicBool::new(false);
            if !TOLD.swap(true, Ordering::Relaxed) {
                kompoz_platform_sys::system::log(&format!("kompoz: media: no GStreamer ({why}): players can't play"));
            }
            Err(why)
        }
    }
}

/// A GError's message, the error freed.
///
/// # Safety
/// `error` is null or a GError owned by the caller.
unsafe fn take_error(f: &Functions, error: *mut GError) -> String {
    if error.is_null() {
        return "unknown error".into();
    }
    // SAFETY: a valid GError (the caller's), its message a C string.
    let message = unsafe { c_string((*error).message) };
    // SAFETY: freed once, owned by the caller.
    unsafe { (f.g_error_free)(error) };
    message
}

/// A C string as text (empty for null).
///
/// # Safety
/// `s` is null or a valid C string.
unsafe fn c_string(s: *const c_char) -> String {
    if s.is_null() {
        return String::new();
    }
    // SAFETY: the caller's.
    unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned()
}

/// A string GLib allocated, as text, freed.
///
/// # Safety
/// `s` is null or a string GLib allocated, owned by the caller.
unsafe fn take_string(f: &Functions, s: *mut c_char) -> Option<String> {
    if s.is_null() {
        return None;
    }
    // SAFETY: the caller's string, read then freed once.
    let text = unsafe { c_string(s) };
    // SAFETY: as above.
    unsafe { (f.g_free)(s.cast()) };
    Some(text)
}

fn ms_down(t: ClockTime) -> i64 {
    if t == CLOCK_TIME_NONE { 0 } else { (t / MSECOND) as i64 }
}

/// Rounded up, so the frame containing that millisecond is the frame starting there.
fn ms_up(t: ClockTime) -> i64 {
    if t == CLOCK_TIME_NONE { -1 } else { t.div_ceil(MSECOND) as i64 }
}

/// Whether `object` has a property `name`.
///
/// # Safety
/// `object` is null or a live GObject.
unsafe fn has_property(f: &Functions, object: Ptr, name: &CStr) -> bool {
    if object.is_null() {
        return false;
    }
    // SAFETY: a GObject's first field is its class (GTypeInstance's `g_class`), a GObjectClass.
    let class = unsafe { *(object as *const Ptr) };
    // SAFETY: a class and a C string.
    !unsafe { (f.g_object_class_find_property)(class, name.as_ptr()) }.is_null()
}

/// The name of an element's factory (`souphttpsrc`), if it is an element and has one.
///
/// # Safety
/// `element` is a live GstObject.
unsafe fn factory_name(f: &Functions, element: Ptr) -> String {
    // SAFETY: a type check of a live instance.
    if unsafe { (f.g_type_check_instance_is_a)(element, (f.gst_element_get_type)()) } == 0 {
        return String::new();
    }
    // SAFETY: the element's factory, not referenced (it lives as long as the registry).
    let factory = unsafe { (f.gst_element_get_factory)(element) };
    if factory.is_null() {
        return String::new();
    }
    // SAFETY: a feature's name, a new string (ours, freed).
    unsafe { take_string(f, (f.gst_object_get_name)(factory)) }.unwrap_or_default()
}

/// Whether a decoder decodebin3 would plug takes `caps` (a stream's, `text` their text): of rank marginal or more
/// (`GST_PLUGIN_FEATURE_RANK` applied), as Android's tracks ask MediaCodecList — KompozR's own (stage 18) where the
/// session's `mode` uses them. Raw ones need none. Remembered by
/// their text: the registry doesn't change while the app runs.
///
/// # Safety
/// `caps` are live caps.
unsafe fn decodable(f: &Functions, caps: Ptr, text: &str, mode: ExtensionRendererMode) -> bool {
    static KNOWN: Mutex<BTreeMap<String, (bool, bool)>> = Mutex::new(BTreeMap::new());
    let name = text.split([',', ';']).next().unwrap_or("").trim();
    if name.is_empty() || name.ends_with("/x-raw") {
        return true;
    }
    let known = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let found = known().get(text).copied();
    let (others, ours) = found.unwrap_or_else(|| {
        // SAFETY: the caller's live caps.
        let found = unsafe { software_decoder::decoders_of(f, caps) };
        known().insert(text.to_string(), found);
        found
    });
    // (stage 18) KompozR's decoders count unless the session's mode leaves them out
    others || (ours && mode != ExtensionRendererMode::OFF)
}

/// A cue of the media's subtitles: its times and its text.
#[derive(Clone, Debug, PartialEq)]
struct Cue {
    start_ms: i64,
    end_ms: i64,
    text: String,
}

/// What [`Shared::describe`] tells of a stream.
struct Described {
    language: Option<String>,
    title: Option<String>,
    bitrate: i32,
    /// Its codec's MIME type.
    mime: Option<String>,
    /// Whether a decoder takes it ([`decodable`]).
    decodable: bool,
}

/// What the session's threads share under its lock.
struct State {
    /// The stream's `image-orientation` tag (empty: upright), what the frames are turned by.
    orientation: String,
    ready: bool,
    errored: bool,
    missing_codec: bool,
    live: bool,
    ended: bool,
    want_playing: bool,
    buffering_paused: bool,
    buffering: bool,
    looping: bool,
    /// (stage 21) The next item queued (its GStreamer URI), set as playbin3's `uri` when it is about to finish; an
    /// item switched to whose stream hasn't started yet; the URI of the item playing, once it isn't the first.
    next_uri: Option<String>,
    item_switch: bool,
    item_uri: Option<String>,
    closest_sync: bool,
    preserves_pitch: bool,
    rate: f64,
    duration_ms: i64,
    /// Events for the pipeline, sent once the lock is released (`GstEvent*`, owned).
    outbox: Vec<usize>,
    seeking: bool,
    report_seek: bool,
    /// The seek in flight, matched against the ASYNC_DONE's when it carries it.
    seek_seqnum: u32,
    seek_target: i64,
    pending_seek: i64,
    seek_started: Option<Instant>,
    /// The streams of the media (`GstStreamCollection*`, owned), or null.
    collection: usize,
    /// Index among the audio streams, -1 for the default.
    audio_choice: i32,
    /// Index among the text streams, -1 for none.
    text_choice: i32,
    /// The ids GStreamer last said are selected.
    selected_ids: Option<Vec<String>>,
    /// Stream id → language and title first seen (decoders replace the tags with their own).
    stream_labels: HashMap<String, (Option<String>, Option<String>)>,
    reported_tracks: Option<Vec<MediaTrack>>,
    cues: Vec<Cue>,
    reported_cues: Vec<String>,
    reported_width: i32,
    reported_height: i32,
    /// A selection waits for playback (see `send_selection_locked`).
    selection_deferred: bool,
    /// (stage 20) The select-streams event sent whose switch isn't done yet (its seqnum; 0: none). Until its
    /// STREAMS_SELECTED, a flushing seek waits in `held_seek`: adaptivedemux2 takes a seek meeting a track switch
    /// it hasn't finished into a deadlock (the seek waiting forever on its output task or its lock, the pipeline's
    /// state lock held).
    selection_seqnum: u32,
    /// A flushing seek made while a selection is in flight (`GstEvent*`, owned; 0: none), sent once it is done.
    held_seek: usize,
    /// (stage 17 V6a) An adaptive stream's video variants as its manifest lists them (width, height, bitrate, and the
    /// bitrate its demuxer compares with its range: HLS's AVERAGE-BANDWIDTH when given): its
    /// `v:` tracks.
    variants: Vec<(i32, i32, u64, u64)>,
    /// The codec's MIME type an adaptive stream's manifest gives its pictures.
    variant_mime: Option<String>,
    /// The variant chosen, -1: the demuxer's own choice.
    variant_choice: i32,
    /// (stage 17 V6d) The variant on screen: of those of its size, the one nearest the bitrate its stream's tags say
    /// (see `variant_of_bitrate`): what the `v:` tracks mark selected while the demuxer adapts — two variants of one
    /// size told apart.
    playing_variant: Option<usize>,
    /// The adaptive demuxer (`GstElement*`, not owned: it lives as long as the pipeline), or 0.
    demux: usize,
    /// The manifest's timed events (DASH's `EventStream`s), in time order.
    events: Vec<TimedMetadata>,
    /// Where the events were last looked at, in ms: those after it up to the position are due (a seek starts it over
    /// where it lands).
    events_from: i64,
}

/// One session's pipeline and what its threads share.
struct Shared {
    lib: &'static Lib,
    pipeline: Ptr,
    /// (stage 20) Its typefinds held while a change of its state up runs (see [`TypefindGate`]).
    typefinds: Arc<TypefindGate>,
    /// The app sink frames reach (owned), or null for an audio player.
    video_sink: Ptr,
    /// (stage 17 V7) The video bin the app sink is in (owned), playbin3's video sink unless a native layer's is.
    video_bin: Ptr,
    /// (stage 17 V7) The native layer's sink while the video shows in one (waylandsink, owned) and its surface.
    native: Mutex<Option<NativeSink>>,
    /// (stage 17 V7) Frames that reached a native layer's sink (the first one logged).
    native_frames: AtomicI64,
    /// (stage 18) A Wayland native layer's crop (its surface is cut to the part of the picture that shows: the rest
    /// cut away before waylandsink shows it).
    native_crop: Mutex<NativeCrop>,
    /// The audio filter bin (owned): `audioconvert ! F32 ! queue ! [scaletempo] ! audioconvert` — the silences
    /// watched as the audio enters the queue (ahead of what is heard by as much as it holds), the effects run as it
    /// leaves the stretcher (so a change is heard at once).
    audio_bin: Ptr,
    /// (stage 21) The audio sink whose `device` sends the sound to a chosen one (owned; null: autoaudiosink's
    /// choice, which can't be moved).
    audio_output: Ptr,
    /// The elements around the time stretcher (the queue, the output converter) and the stretcher when it is in
    /// (owned elements of the bin).
    tempo: Mutex<(usize, usize, usize)>,
    /// The loudness and the equalizer asked for, and the level measured after them.
    effects: Arc<AudioEffects>,
    /// Runs them (on the audio streaming thread; locked only there).
    effects_processor: Mutex<EffectsProcessor>,
    /// Silences skipped (`skipSilence`: GStreamer has no such setting).
    skipper: Arc<SilenceSkipper>,
    /// The channels and rate of the audio the skipper reads (its caps).
    skip_format: Mutex<(usize, u32)>,
    listener: SessionListener,
    output: Option<VideoOutput>,
    /// (stage 17 V9) What the file's container says of its colours (log, Dolby Vision's base, HDR10+).
    color: crate::color::MediaColor,
    uri: String,
    is_file: bool,
    audio_only: bool,
    /// (stage 18) Whether KompozR's decoders play (software_decoder.rs).
    mode: ExtensionRendererMode,
    headers: BTreeMap<String, String>,
    state: Mutex<State>,
    /// Held while reporting; true once released (nothing is reported then).
    released: Mutex<bool>,
    /// Start of the frame on screen, rounded up; -1 before the first.
    presented_ms: AtomicI64,
    rendered: AtomicI64,
    dropped: AtomicI64,
    /// The seek's flush reached a sink: the next ASYNC_DONE is its own.
    seek_flushed: AtomicBool,
    /// (stage 17 V6d) The bitrate the video's stream tags say (an adaptive demuxer's variant's, as it switches: the
    /// tags come in order with the frames), 0 before any.
    tagged_bitrate: AtomicU64,
    inputs: Inputs,
    last_position_ms: AtomicI64,
    display_width: AtomicI32,
    display_height: AtomicI32,
    bus_quit: AtomicU32,
}

// SAFETY: the pointers are GStreamer objects, reference-counted and made for use from any thread (their API locks
// what it changes); what changes in `Shared` itself is behind its mutexes and atomics.
unsafe impl Send for Shared {}
// SAFETY: as above.
unsafe impl Sync for Shared {}

fn lock(m: &Mutex<State>) -> MutexGuard<'_, State> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Pango markup to plain text: tags dropped, the five entities decoded, trailing line breaks left out.
fn plain_text(markup: &str) -> String {
    let mut out = String::with_capacity(markup.len());
    let mut rest = markup;
    while let Some(c) = rest.chars().next() {
        if c == '<' {
            rest = rest.find('>').map_or("", |i| &rest[i + 1..]);
            continue;
        }
        if c == '&'
            && let Some((entity, ch)) =
                [("&amp;", '&'), ("&lt;", '<'), ("&gt;", '>'), ("&quot;", '"'), ("&apos;", '\'')]
                    .into_iter()
                    .find(|(e, _)| rest.starts_with(e))
        {
            out.push(ch);
            rest = &rest[entity.len()..];
            continue;
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out.trim_end_matches(['\n', '\r']).to_string()
}

fn mentions(haystack: &str, needle: &str) -> bool {
    haystack.to_ascii_lowercase().contains(&needle.to_ascii_lowercase())
}

/// Whether a message names an HTTP status of failure (`(404)`, "Not Found", …).
fn mentions_http_status(text: &str) -> bool {
    let b = text.as_bytes();
    let status = b.windows(5).any(|w| {
        w[0] == b'(' && (w[1] == b'4' || w[1] == b'5') && w[2].is_ascii_digit() && w[3].is_ascii_digit() && w[4] == b')'
    });
    status || ["Not Found", "Forbidden", "Unauthorized", "status code", "HTTP error"].iter().any(|w| mentions(text, w))
}

/// The MIME type a URI's extension says.
fn mime_for(uri: &str) -> Option<&'static str> {
    let path = uri.split(['?', '#']).next().unwrap_or(uri).to_ascii_lowercase();
    [
        (".mp4", "video/mp4"),
        (".m4v", "video/mp4"),
        (".m4a", "audio/mp4"),
        (".mov", "video/quicktime"),
        (".mp3", "audio/mpeg"),
        (".flac", "audio/flac"),
        (".wav", "audio/wav"),
        (".ogg", "audio/ogg"),
        (".opus", "audio/ogg"),
        (".webm", "video/webm"),
        (".mkv", "video/x-matroska"),
        (".wmv", "video/x-ms-wmv"),
        (".m3u8", "application/vnd.apple.mpegurl"),
        (".mpd", "application/dash+xml"),
    ]
    .into_iter()
    .find(|(ext, _)| path.ends_with(ext) && path.len() > ext.len())
    .map(|(_, mime)| mime)
}

fn media_log(what: impl FnOnce() -> String) {
    static TRACE: OnceLock<bool> = OnceLock::new();
    if *TRACE.get_or_init(|| std::env::var("KOMPOZ_MEDIA_TRACE").is_ok_and(|v| v == "1")) {
        kompoz_platform_sys::system::log(&format!("kompoz: media: {}", what()));
    }
}

/// The URI GStreamer opens for `uri`: a path as a `file://` URI; anything with a scheme as it is.
fn engine_uri(f: &Functions, uri: &str) -> (String, bool, bool) {
    if uri.starts_with('/') {
        let missing = !std::path::Path::new(uri).is_file();
        let c = CString::new(uri).unwrap_or_default();
        let mut error: *mut GError = std::ptr::null_mut();
        // SAFETY: a path made a URI (a new string, ours), an error freed.
        let converted = unsafe {
            let s = (f.g_filename_to_uri)(c.as_ptr(), std::ptr::null(), &mut error);
            if !error.is_null() {
                (f.g_error_free)(error);
            }
            take_string(f, s)
        };
        (converted.unwrap_or_else(|| format!("file://{uri}")), true, missing)
    } else {
        let is_file = uri.starts_with("file:");
        let missing = is_file
            && uri.strip_prefix("file://").is_some_and(|p| !p.contains('%') && !std::path::Path::new(p).is_file());
        (uri.to_string(), is_file, missing)
    }
}

/// Opens `uri` in a new pipeline: its session, the outcome reported to `listener`.
fn open_session(
    lib: &'static Lib,
    uri: &str,
    listener: SessionListener,
    headers: &BTreeMap<String, String>,
    audio_only: bool,
    audio_sink: Option<&str>,
    mode: ExtensionRendererMode,
) -> Result<GstSession, (SessionListener, String)> {
    let f = &lib.f;
    let (gst_uri, is_file, missing) = engine_uri(f, uri);
    // SAFETY: GStreamer's elements made and set up before the pipeline runs; every reference kept is released by
    // `Shared`'s drop; the callbacks' data is the `Shared` made below, alive until the pipeline stops (release).
    unsafe {
        let pipeline = (f.gst_element_factory_make)(c"playbin3".as_ptr(), std::ptr::null());
        if pipeline.is_null() {
            return Err((listener, "GStreamer couldn't make a playbin3".into()));
        }
        (f.gst_object_ref_sink)(pipeline);
        // (stage 18) whether KompozR's decoders open in it
        software_decoder::set_mode(pipeline, mode);
        // (GStreamer has no Dolby Vision decoder: its base layer, or refused)
        let color = if audio_only {
            crate::color::MediaColor::default()
        } else {
            crate::color::MediaColor::of_uri(uri, false, |_| true)
        };
        // (stage 18: KompozR's decoders read the HDR10+ matroskademux drops from it)
        software_decoder::set_color(pipeline, color.clone());
        let mut flags = PLAY_AUDIO | PLAY_SOFT_VOLUME | PLAY_BUFFERING;
        let mut video_sink: Ptr = std::ptr::null_mut();
        let mut video_bin: Ptr = std::ptr::null_mut();
        let mut text_sink: Ptr = std::ptr::null_mut();
        if !audio_only {
            flags |= PLAY_VIDEO | PLAY_TEXT | PLAY_NATIVE_VIDEO;
            video_bin = parse_bin(f, c"videoconvert ! appsink name=frames");
            if !video_bin.is_null() {
                video_sink = (f.gst_bin_get_by_name)(video_bin, c"frames".as_ptr());
                // (The frames the GPU takes as they are: the decoder's dmabufs, or planes in memory.)
                let caps = (f.gst_caps_from_string)(frame_caps(f).as_ptr());
                if !caps.is_null() {
                    (f.g_object_set)(video_sink, c"caps".as_ptr(), caps, std::ptr::null::<c_char>());
                    (f.gst_mini_object_unref)(caps);
                }
                (f.g_object_set)(
                    video_sink,
                    c"sync".as_ptr(),
                    1 as c_int,
                    c"max-buffers".as_ptr(),
                    2 as c_uint,
                    c"drop".as_ptr(),
                    0 as c_int,
                    c"enable-last-sample".as_ptr(),
                    0 as c_int,
                    c"qos".as_ptr(),
                    1 as c_int,
                    std::ptr::null::<c_char>(),
                );
            }
            text_sink = (f.gst_element_factory_make)(c"fakesink".as_ptr(), std::ptr::null());
            if !text_sink.is_null() {
                (f.g_object_set)(
                    text_sink,
                    c"sync".as_ptr(),
                    0 as c_int,
                    c"async".as_ptr(),
                    0 as c_int,
                    c"enable-last-sample".as_ptr(),
                    0 as c_int,
                    std::ptr::null::<c_char>(),
                );
            }
        }
        (f.g_object_set)(pipeline, c"flags".as_ptr(), flags, std::ptr::null::<c_char>());
        // The audio filter: `audioconvert ! audio/x-raw,format=F32LE,layout=interleaved ! queue ! scaletempo !
        // audioconvert` (the stretcher taken out when the pitch follows the rate). The effects work on the floats
        // leaving the stretcher; the queue holds up to 2 s of decoded audio, so the silences are seen that far ahead
        // of what is heard.
        let audio_bin = (f.gst_bin_new)(std::ptr::null());
        let input = (f.gst_element_factory_make)(c"audioconvert".as_ptr(), std::ptr::null());
        let caps_filter = (f.gst_element_factory_make)(c"capsfilter".as_ptr(), std::ptr::null());
        let queue = (f.gst_element_factory_make)(c"queue".as_ptr(), std::ptr::null());
        let output = (f.gst_element_factory_make)(c"audioconvert".as_ptr(), std::ptr::null());
        let tempo = (f.gst_element_factory_make)(c"scaletempo".as_ptr(), std::ptr::null());
        let mut tempo_parts = (0usize, 0usize, 0usize);
        let parts = [input, caps_filter, queue, output];
        if !audio_bin.is_null() && parts.iter().all(|p| !p.is_null()) {
            (f.gst_object_ref_sink)(audio_bin);
            for p in parts {
                (f.gst_bin_add)(audio_bin, p);
            }
            let floats = (f.gst_caps_from_string)(c"audio/x-raw,format=F32LE,layout=interleaved".as_ptr());
            (f.g_object_set)(caps_filter, c"caps".as_ptr(), floats, std::ptr::null::<c_char>());
            (f.gst_mini_object_unref)(floats);
            (f.g_object_set)(
                queue,
                c"max-size-time".as_ptr(),
                AUDIO_LOOKAHEAD,
                c"max-size-buffers".as_ptr(),
                0 as c_uint,
                c"max-size-bytes".as_ptr(),
                0 as c_uint,
                std::ptr::null::<c_char>(),
            );
            (f.gst_element_link)(input, caps_filter);
            (f.gst_element_link)(caps_filter, queue);
            if tempo.is_null() {
                (f.gst_element_link)(queue, output);
            } else {
                (f.gst_bin_add)(audio_bin, tempo);
                (f.gst_element_link)(queue, tempo);
                (f.gst_element_link)(tempo, output);
            }
            let (sink, src) = (
                (f.gst_element_get_static_pad)(input, c"sink".as_ptr()),
                (f.gst_element_get_static_pad)(output, c"src".as_ptr()),
            );
            (f.gst_element_add_pad)(audio_bin, (f.gst_ghost_pad_new)(c"sink".as_ptr(), sink));
            (f.gst_element_add_pad)(audio_bin, (f.gst_ghost_pad_new)(c"src".as_ptr(), src));
            (f.gst_object_unref)(sink);
            (f.gst_object_unref)(src);
            (f.g_object_set)(pipeline, c"audio-filter".as_ptr(), audio_bin, std::ptr::null::<c_char>());
            tempo_parts = (queue as usize, tempo as usize, output as usize);
        }
        // (stage 21) where the desktop's sound server lists its sinks (kompoz-audio's devices), its own sink made
        // here — `pulsesink`, autoaudiosink's choice there —, so that a device chosen later moves its stream (its
        // `device`); elsewhere autoaudiosink's
        let pulsesink = (f.gst_element_factory_find)(c"pulsesink".as_ptr());
        if !pulsesink.is_null() {
            (f.gst_object_unref)(pulsesink);
        }
        let own_sink = audio_sink.is_none()
            && !pulsesink.is_null()
            && kompoz_audio::AudioManager::default().supports(kompoz_audio::AudioOutputFeature::DeviceSelection)
            && !kompoz_audio::AudioManager::default()
                .get_devices(kompoz_audio::AudioManager::GET_DEVICES_OUTPUTS)
                .is_empty();
        let sink_name = audio_sink.map(str::to_string).or_else(|| own_sink.then(|| "pulsesink".to_string()));
        let mut audio_output: Ptr = std::ptr::null_mut();
        if let Some(name) = sink_name.and_then(|s| CString::new(s).ok()) {
            // (stage 21: a pipeline's description — `a ! b` — is a bin of its own, as gst-launch's)
            let sink = if name.to_bytes().contains(&b'!') {
                parse_bin(f, &name)
            } else {
                (f.gst_element_factory_make)(name.as_ptr(), std::ptr::null())
            };
            if !sink.is_null() {
                if has_property(f, sink, c"sync") {
                    (f.g_object_set)(sink, c"sync".as_ptr(), 1 as c_int, std::ptr::null::<c_char>());
                }
                if has_property(f, sink, c"device") {
                    audio_output = (f.gst_object_ref)(sink);
                }
                (f.g_object_set)(pipeline, c"audio-sink".as_ptr(), sink, std::ptr::null::<c_char>());
            }
        }
        let c_uri = CString::new(gst_uri.as_str()).unwrap_or_default();
        (f.g_object_set)(pipeline, c"uri".as_ptr(), c_uri.as_ptr(), std::ptr::null::<c_char>());
        let effects = AudioEffects::new();
        let shared = Arc::new(Shared {
            lib,
            pipeline,
            typefinds: TypefindGate::new(lib, pipeline),
            video_sink,
            video_bin: if video_bin.is_null() { video_bin } else { (f.gst_object_ref)(video_bin) },
            native: Mutex::new(None),
            native_frames: AtomicI64::new(0),
            native_crop: Mutex::new(NativeCrop::default()),
            audio_bin: if tempo_parts.0 == 0 { std::ptr::null_mut() } else { audio_bin },
            audio_output,
            tempo: Mutex::new(tempo_parts),
            effects: effects.clone(),
            effects_processor: Mutex::new(effects.processor()),
            skipper: SilenceSkipper::new(),
            skip_format: Mutex::new((0, 0)),
            listener,
            output: (!audio_only).then(VideoOutput::new),
            color,
            uri: gst_uri,
            is_file,
            audio_only,
            mode,
            headers: headers.clone(),
            state: Mutex::new(State {
                orientation: String::new(),
                ready: false,
                errored: false,
                missing_codec: false,
                live: false,
                ended: false,
                want_playing: false,
                buffering_paused: false,
                buffering: false,
                looping: false,
                next_uri: None,
                item_switch: false,
                item_uri: None,
                closest_sync: false,
                preserves_pitch: true,
                rate: 1.0,
                duration_ms: 0,
                outbox: Vec::new(),
                seeking: false,
                report_seek: false,
                seek_seqnum: 0,
                seek_target: 0,
                pending_seek: -1,
                seek_started: None,
                collection: 0,
                audio_choice: -1,
                text_choice: -1,
                selected_ids: None,
                stream_labels: HashMap::new(),
                reported_tracks: None,
                cues: Vec::new(),
                reported_cues: Vec::new(),
                reported_width: 0,
                reported_height: 0,
                selection_deferred: false,
                selection_seqnum: 0,
                held_seek: 0,
                variants: Vec::new(),
                variant_mime: None,
                variant_choice: -1,
                playing_variant: None,
                demux: 0,
                events: Vec::new(),
                events_from: -1,
            }),
            released: Mutex::new(false),
            presented_ms: AtomicI64::new(-1),
            rendered: AtomicI64::new(0),
            dropped: AtomicI64::new(0),
            seek_flushed: AtomicBool::new(false),
            tagged_bitrate: AtomicU64::new(0),
            inputs: Inputs::default(),
            last_position_ms: AtomicI64::new(0),
            display_width: AtomicI32::new(0),
            display_height: AtomicI32::new(0),
            bus_quit: AtomicU32::new(0),
        });
        let data = Arc::as_ptr(&shared) as Ptr;
        if !video_sink.is_null() {
            let mut callbacks = AppSinkCallbacks {
                eos: None,
                new_preroll: Some(on_video_preroll),
                new_sample: Some(on_video_sample),
                new_event: std::ptr::null_mut(),
                propose_allocation: Some(on_video_allocation),
                reserved: [std::ptr::null_mut(); 2],
            };
            // (no reference to the session: the pipeline stops before it can go)
            (f.gst_app_sink_set_callbacks)(video_sink, &mut callbacks, data, std::ptr::null_mut());
            let pad = (f.gst_element_get_static_pad)(video_bin, c"sink".as_ptr());
            (f.gst_pad_add_probe)(
                pad,
                PROBE_EVENT_DOWNSTREAM | PROBE_EVENT_FLUSH,
                on_video_event,
                data,
                std::ptr::null_mut(),
            );
            (f.gst_object_unref)(pad);
            (f.g_object_set)(pipeline, c"video-sink".as_ptr(), video_bin, std::ptr::null::<c_char>());
        }
        if tempo_parts.0 != 0 {
            let probes: [(usize, ProbeCallback); 2] =
                [(tempo_parts.0, on_audio_ahead), (tempo_parts.2, on_audio_effects)];
            for (element, probe) in probes {
                let pad = (f.gst_element_get_static_pad)(element as Ptr, c"sink".as_ptr());
                (f.gst_pad_add_probe)(
                    pad,
                    PROBE_BUFFER | PROBE_EVENT_DOWNSTREAM | PROBE_EVENT_FLUSH,
                    probe,
                    data,
                    std::ptr::null_mut(),
                );
                (f.gst_object_unref)(pad);
            }
        }
        if !text_sink.is_null() {
            let pad = (f.gst_element_get_static_pad)(text_sink, c"sink".as_ptr());
            (f.gst_pad_add_probe)(pad, PROBE_BUFFER, on_text, data, std::ptr::null_mut());
            (f.gst_object_unref)(pad);
            (f.g_object_set)(pipeline, c"text-sink".as_ptr(), text_sink, std::ptr::null::<c_char>());
        }
        let added: unsafe extern "C" fn(Ptr, Ptr, Ptr, Ptr) = on_element_added;
        (f.g_signal_connect_data)(
            pipeline,
            c"deep-element-added".as_ptr(),
            added as *const c_void,
            data,
            std::ptr::null_mut(),
            0,
        );
        watch_decoders(f, pipeline, data);
        let setup: unsafe extern "C" fn(Ptr, Ptr, Ptr) = on_source_setup;
        (f.g_signal_connect_data)(
            pipeline,
            c"source-setup".as_ptr(),
            setup as *const c_void,
            data,
            std::ptr::null_mut(),
            0,
        );
        // (stage 21) The next item queued goes on gaplessly.
        let finishing: unsafe extern "C" fn(Ptr, Ptr) = on_about_to_finish;
        (f.g_signal_connect_data)(
            pipeline,
            c"about-to-finish".as_ptr(),
            finishing as *const c_void,
            data,
            std::ptr::null_mut(),
            0,
        );
        let bus_shared = shared.clone();
        let thread = std::thread::Builder::new().name("kompoz-media-bus".into()).spawn(move || bus_shared.bus_loop());
        let session = GstSession { shared, bus_thread: Mutex::new(thread.ok()) };
        if missing {
            // Checked first: GStreamer's message for a missing file says no more than that.
            session.shared.post_application(c"kompoz-missing");
        } else if session.shared.color.refused.is_some() {
            session.shared.post_application(c"kompoz-refused");
        } else if session.shared.typefinds.up(|| (f.gst_element_set_state)(pipeline, STATE_PAUSED))
            == STATE_CHANGE_FAILURE
        {
            media_log(|| format!("{uri}: the pipeline didn't start"));
        }
        media_log(|| format!("open {uri} audio_only={audio_only}"));
        Ok(session)
    }
}

/// Linux's engine: GStreamer's playbin3 for each session (an audio player's without a picture).
pub struct GstEngine {
    audio_only: bool,
    audio_sink: Option<String>,
    mode: ExtensionRendererMode,
    /// (stage 21) What KompozR's own engine plays with (the sound files GStreamer doesn't read: [`own_sound_file`]).
    config: EngineConfig,
}

impl GstEngine {
    /// An engine whose sessions play the sound through `audio_sink` (a GStreamer element's name, or (stage 21) a
    /// pipeline's description as gst-launch-1.0 takes it, `a ! b`; none: the desktop's, `autoaudiosink`'s choice) —
    /// what a test without a sound device plays through (`fakeaudiosink`, or a file it reads back) —,
    /// without their picture when `audio_only`.
    pub fn new(audio_only: bool, audio_sink: Option<&str>) -> GstEngine {
        GstEngine {
            audio_only,
            audio_sink: audio_sink.map(str::to_string),
            mode: ExtensionRendererMode::ON,
            config: EngineConfig { audio_only, ..EngineConfig::default() },
        }
    }

    /// (stage 21) The engine of `config` (its picture or not, its mode; what KompozR's own engine plays with).
    pub fn with_config(mut self, config: &EngineConfig) -> GstEngine {
        self.config = *config;
        self.audio_only = config.audio_only;
        self.mode = config.extension_renderer_mode;
        self
    }

    /// (stage 18) Whether its sessions decode video with KompozR's decoders (AV1, VP9, VP8, Theora): where GStreamer
    /// has none for the stream (ON, the default), before GStreamer's (PREFER), or never (OFF).
    pub fn with_mode(mut self, mode: ExtensionRendererMode) -> GstEngine {
        self.mode = mode;
        self.config.extension_renderer_mode = mode;
        self
    }
}

/// (stage 21) Whether `uri` is a sound file of a container KompozR's own engine plays and GStreamer mostly doesn't
/// read (or reads only with plug-ins few machines have: AIFF, CAF, WavPack, Monkey's Audio, DSF, DSDIFF —
/// [`sound_container`](kompoz_media_engine::software_video::demux::sound_container)): a local file by its first
/// bytes, a URL by its extension.
fn own_sound_file(uri: &str) -> bool {
    let head = match kompoz_media_engine::http::local_path(uri) {
        Some(path) => {
            use std::io::Read;
            let mut head = [0u8; 16];
            let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
            head[..n].to_vec()
        }
        None if uri.starts_with("http://") || uri.starts_with("https://") => Vec::new(),
        None => return false,
    };
    let path = uri.split(['?', '#']).next().unwrap_or(uri);
    let extension = path.rsplit_once('.').map_or("", |(_, e)| e);
    let extension = if extension.contains('/') { "" } else { extension };
    kompoz_media_engine::software_video::demux::sound_container(&head, extension).is_some()
}

impl PlaybackEngine for GstEngine {
    fn open(
        &self,
        uri: &str,
        listener: SessionListener,
        headers: &BTreeMap<String, String>,
    ) -> Rc<dyn PlaybackSession> {
        let lib = match lib() {
            Ok(lib) => lib,
            Err(why) => {
                listener.on_error(SessionErrorKind::Unknown, format!("GStreamer isn't available: {why}"));
                return Rc::new(kompoz_media_engine::engine::FailedSession);
            }
        };
        // (stage 17 V6a) A stored download plays from the device.
        let playable = kompoz_media_engine::downloads::playable_uri(uri);
        // (stage 21) AIFF, CAF, WavPack, Monkey's Audio, DSD: KompozR's own engine, its sound on kompoz-audio's
        // output (PulseAudio or PipeWire) — unless KompozR's decoders are left out (OFF)
        if self.mode != ExtensionRendererMode::OFF && own_sound_file(&playable) {
            media_log(|| format!("open {playable}: KompozR's own engine"));
            return kompoz_media_engine::software_video::SoftwareEngine::new(&self.config)
                .with_sound_output(crate::sound_output::opener())
                .open(&playable, listener, headers);
        }
        match open_session(lib, &playable, listener, headers, self.audio_only, self.audio_sink.as_deref(), self.mode) {
            Ok(session) => {
                session.shared.read_manifest(playable);
                Rc::new(session)
            }
            Err((listener, why)) => {
                listener.on_error(SessionErrorKind::Unknown, why);
                Rc::new(kompoz_media_engine::engine::FailedSession)
            }
        }
    }

    fn frame_decoder(&self) -> Option<FrameDecoder> {
        lib().ok()?;
        Some(Arc::new(decode_frame))
    }
}

/// The frame of `uri` containing `position_ms` (an accurate seek), or (stage 20, [`SeekMode::CLOSEST_SYNC`]) its key
/// frame nearest it, turned as displayed (a pipeline of its own, paused there; KompozR's decoders where GStreamer has
/// none for the stream). The key frame of a file KompozR's demuxer reads is found by its coded frames
/// ([`key_frame_near`](kompoz_media_engine::software_video::key_frame_near)) and sought to exactly: a demuxer's
/// key-unit seek snaps by the container's index, and a WebM whose one cue point is its start snapped every time to
/// its first frame; other media take that key-unit seek, snapping to the nearest.
fn decode_frame(uri: &str, position_ms: i64, mode: SeekMode, headers: &BTreeMap<String, String>) -> Option<VideoFrame> {
    let lib = lib().ok()?;
    let f = &lib.f;
    let (gst_uri, _, missing) = engine_uri(f, uri);
    if missing {
        return None;
    }
    let mut target_ns = position_ms.max(0) * MSECOND as i64;
    let mut landing = SEEK_ACCURATE;
    if mode == SeekMode::CLOSEST_SYNC {
        let file = kompoz_media_engine::http::local_path(&kompoz_media_engine::downloads::playable_uri(uri));
        let key = file.and_then(|path| std::fs::File::open(path).ok()).and_then(|file| {
            kompoz_media_engine::software_video::key_frame_near(Box::new(file), position_ms.max(0) * 1000)
        });
        match key {
            Some(us) => target_ns = us * 1000,
            None => landing = SEEK_KEY_UNIT | SEEK_SNAP_NEAREST,
        }
    }
    // SAFETY: a pipeline of its own, made, run to its preroll, read and stopped here; its references released.
    unsafe {
        let bin = parse_bin(
            f,
            c"videoflip video-direction=auto ! videoconvert ! video/x-raw,format=RGBA ! appsink name=frame sync=false",
        );
        let pipeline = (f.gst_element_factory_make)(c"playbin3".as_ptr(), std::ptr::null());
        if bin.is_null() || pipeline.is_null() {
            return None;
        }
        (f.gst_object_ref_sink)(pipeline);
        let sink = (f.gst_bin_get_by_name)(bin, c"frame".as_ptr());
        let c_uri = CString::new(gst_uri).ok()?;
        // (without buffering an HTTP source never prerolls a pipeline with no audio branch)
        (f.g_object_set)(
            pipeline,
            c"uri".as_ptr(),
            c_uri.as_ptr(),
            c"video-sink".as_ptr(),
            bin,
            c"flags".as_ptr(),
            PLAY_VIDEO | PLAY_NATIVE_VIDEO | PLAY_BUFFERING,
            std::ptr::null::<c_char>(),
        );
        // The headers, as a player's source gets them (the callback's data a `Shared` would be: here, none needed
        // but the headers — so a source set up by hand).
        let headers_holder = HeadersOnly { lib, headers: headers.clone() };
        let setup: unsafe extern "C" fn(Ptr, Ptr, Ptr) = on_thumbnail_source_setup;
        (f.g_signal_connect_data)(
            pipeline,
            c"source-setup".as_ptr(),
            setup as *const c_void,
            &headers_holder as *const HeadersOnly as Ptr,
            std::ptr::null_mut(),
            0,
        );
        let typefinds = TypefindGate::new(lib, pipeline);
        let mut sample: Ptr = std::ptr::null_mut();
        if typefinds.up(|| (f.gst_element_set_state)(pipeline, STATE_PAUSED)) != STATE_CHANGE_FAILURE
            && (f.gst_element_get_state)(pipeline, std::ptr::null_mut(), std::ptr::null_mut(), 10 * SECOND)
                == STATE_CHANGE_SUCCESS
        {
            if target_ns > 0 {
                (f.gst_element_seek_simple)(pipeline, FORMAT_TIME, SEEK_FLUSH | landing, target_ns);
                (f.gst_element_get_state)(pipeline, std::ptr::null_mut(), std::ptr::null_mut(), 10 * SECOND);
            }
            sample = (f.gst_app_sink_try_pull_preroll)(sink, 5 * SECOND);
        }
        let mut frame = None;
        if !sample.is_null() {
            let (buffer, caps) = ((f.gst_sample_get_buffer)(sample), (f.gst_sample_get_caps)(sample));
            let (mut w, mut h, mut par) = (0, 0, 1.0);
            if !caps.is_null() {
                let st = (f.gst_caps_get_structure)(caps, 0);
                (f.gst_structure_get_int)(st, c"width".as_ptr(), &mut w);
                (f.gst_structure_get_int)(st, c"height".as_ptr(), &mut h);
                par = pixel_aspect_ratio(f, st);
            }
            let mut map = MapInfo {
                memory: std::ptr::null_mut(),
                flags: 0,
                data: std::ptr::null_mut(),
                size: 0,
                maxsize: 0,
                user_data: [std::ptr::null_mut(); 4],
                reserved: [std::ptr::null_mut(); 4],
            };
            let n = (w.max(0) * h.max(0) * 4) as usize;
            if !buffer.is_null() && n > 0 && (f.gst_buffer_map)(buffer, &mut map, MAP_READ) != 0 {
                if map.size >= n {
                    frame = Some(VideoFrame {
                        width: w,
                        height: h,
                        rgba: std::slice::from_raw_parts(map.data, n).to_vec(),
                        pixel_aspect_ratio: par,
                    });
                }
                (f.gst_buffer_unmap)(buffer, &mut map);
            }
            (f.gst_mini_object_unref)(sample);
        }
        (f.gst_element_set_state)(pipeline, STATE_NULL);
        (f.gst_object_unref)(sink);
        (f.gst_object_unref)(pipeline);
        drop(headers_holder);
        frame
    }
}

/// What a thumbnail's source is set up with.
struct HeadersOnly {
    lib: &'static Lib,
    headers: BTreeMap<String, String>,
}

unsafe extern "C" fn on_thumbnail_source_setup(_: Ptr, source: Ptr, data: Ptr) {
    // SAFETY: `data` is the decoder's `HeadersOnly`, alive until its pipeline stopped; the source alive while the
    // signal runs; the structure freed after the property (which copies it) is set.
    unsafe {
        let h = &*(data as *const HeadersOnly);
        let f = &h.lib.f;
        if h.headers.is_empty() || !has_property(f, source, c"extra-headers") {
            return;
        }
        let structure = (f.gst_structure_new_empty)(c"extra-headers".as_ptr());
        for (k, v) in &h.headers {
            let (Ok(k), Ok(v)) = (CString::new(k.as_str()), CString::new(v.as_str())) else { continue };
            (f.gst_structure_set)(structure, k.as_ptr(), G_TYPE_STRING, v.as_ptr(), std::ptr::null::<c_char>());
        }
        (f.g_object_set)(source, c"extra-headers".as_ptr(), structure, std::ptr::null::<c_char>());
        (f.gst_structure_free)(structure);
    }
}

/// Whether GStreamer (with playbin3) can be used here.
pub fn gstreamer_available() -> bool {
    lib().is_ok()
}

/// Linux's media engine, set as the platform starts (the process's, every thread's): GStreamer where it is installed (loaded when
/// the first media opens), else every open failing with an error saying it isn't; `KOMPOZ_MEDIA_AUDIO_SINK` names
/// the sink the sound goes to instead of the desktop's (`fakeaudiosink` where there is no sound device). The media
/// modules fetch their side files (subtitles) with the images' HTTP client. (stage 20) The media transformer's
/// exports go through GStreamer too ([`LinuxExport`]).
pub fn install_media_engine() {
    set_media_http_client(Some(kompoz_net::http::http_get));
    kompoz_media_engine::export::set_export_platform(Some(Arc::new(LinuxExport)));
    // (stage 17 V6a) The downloads, fetched with libcurl (the adaptive streams' formats — variants, events — are their
    // libraries', registered as they are linked).
    crate::downloads::install_desktop_downloads(std::sync::Arc::new(crate::downloads::PlatformHttp));
    let sink = std::env::var("KOMPOZ_MEDIA_AUDIO_SINK").ok().filter(|s| !s.is_empty());
    set_platform_playback_engine_factory(Some(Arc::new(move |config: &EngineConfig| {
        if std::env::var_os("KOMPOZ_MEDIA").is_some_and(|v| v == "0") {
            return Rc::new(UnavailableEngine::new("media playback was turned off (KOMPOZ_MEDIA=0)"))
                as Rc<dyn PlaybackEngine>;
        }
        Rc::new(GstEngine::new(config.audio_only, sink.as_deref()).with_config(config)) as Rc<dyn PlaybackEngine>
    })));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pango_markup_becomes_plain_text() {
        assert_eq!(plain_text("<i>Merhaba</i> &amp; <b>dünya</b>\n"), "Merhaba & dünya");
        assert_eq!(plain_text("a &lt;b&gt; &quot;c&quot; &apos;d&apos; &x"), "a <b> \"c\" 'd' &x");
    }

    #[test]
    fn http_statuses_and_mime_types() {
        assert!(mentions_http_status("Not Found (404)"));
        assert!(mentions_http_status("server said (503)"));
        assert!(!mentions_http_status("could not resolve host"));
        assert_eq!(mime_for("https://e.org/a.MKV?x=1"), Some("video/x-matroska"));
        assert_eq!(mime_for("/a/b.webm"), Some("video/webm"));
        assert_eq!(mime_for("/a/b"), None);
    }

    /// (stage 18) A frame in memory without a video meta is laid out as GStreamer lays out each format of
    /// [`GPU_FORMATS`] (its planes' offsets and strides: `gst_video_info_set_format`'s), odd sizes too.
    #[test]
    fn default_layouts_are_gstreamers() {
        let Ok(lib) = lib() else { return println!("skipped: no GStreamer") };
        let f = &lib.f;
        for &(name, pixel) in GPU_FORMATS {
            for (w, h) in [(160, 96), (161, 97), (2, 2), (63, 35)] {
                // SAFETY: a GstVideoInfo made, set and read (its offsets and strides as the ABI lays them), freed.
                let (offsets, strides) = unsafe {
                    let info = (f.gst_video_info_new)();
                    let c_name = CString::new(name).unwrap();
                    let format = (f.gst_video_format_from_string)(c_name.as_ptr());
                    assert!((f.gst_video_info_set_format)(info, format, w as c_uint, h as c_uint) != 0, "{name}");
                    let o = *(info.byte_add(72) as *const [usize; 4]);
                    let s = *(info.byte_add(104) as *const [c_int; 4]);
                    (f.gst_video_info_free)(info);
                    (o, s)
                };
                let ours = default_planes(pixel, w, h);
                for (i, p) in ours.iter().enumerate() {
                    assert_eq!(
                        (p.offset, p.stride as c_int),
                        (offsets[i], strides[i]),
                        "{name} {w}x{h}: plane {i} (ours {ours:?}, GStreamer's {offsets:?} {strides:?})"
                    );
                }
            }
        }
    }

    /// (stage 18) KompozR's decoder elements copy their frames into a buffer of GStreamer's layout where downstream
    /// reads no video metas (an app sink without the allocation answer): the picture as decoded (sw-vp8.webm's
    /// first frame: its 8-pixel white bar), whatever the decoder's own strides.
    #[test]
    fn kompoz_decoders_copy_where_downstream_reads_no_video_meta() {
        let Ok(lib) = lib() else { return println!("skipped: no GStreamer") };
        let f = &lib.f;
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/media/sw-vp8.webm");
        let description = CString::new(format!(
            "filesrc location={path} ! matroskademux ! kompozvp8dec ! appsink name=out sync=false"
        ))
        .unwrap();
        // SAFETY: a bin of its own, run until its first sample, read (mapped and unmapped), stopped and freed.
        unsafe {
            let mut error = std::ptr::null_mut();
            let bin = (f.gst_parse_bin_from_description)(description.as_ptr(), 0, &mut error);
            assert!(!bin.is_null(), "{}", take_error(f, error));
            (f.gst_object_ref_sink)(bin);
            software_decoder::set_mode(bin, ExtensionRendererMode::PREFER);
            let sink = (f.gst_bin_get_by_name)(bin, c"out".as_ptr());
            (f.gst_element_set_state)(bin, STATE_PLAYING);
            let sample = (f.gst_app_sink_pull_sample)(sink);
            assert!(!sample.is_null(), "a frame");
            let caps = (f.gst_sample_get_caps)(sample);
            let st = (f.gst_caps_get_structure)(caps, 0);
            let format = c_string((f.gst_structure_get_string)(st, c"format".as_ptr()));
            let (mut w, mut h) = (0, 0);
            (f.gst_structure_get_int)(st, c"width".as_ptr(), &mut w);
            (f.gst_structure_get_int)(st, c"height".as_ptr(), &mut h);
            assert_eq!((format.as_str(), w, h), ("I420", 160, 96));
            let buffer = (f.gst_sample_get_buffer)(sample);
            assert!((f.gst_buffer_get_video_meta)(buffer).is_null(), "copied, not wrapped");
            let mut map: MapInfo = std::mem::zeroed();
            assert!((f.gst_buffer_map)(buffer, &mut map, 1) != 0);
            let data = std::slice::from_raw_parts(map.data, map.size);
            let luma = default_planes(VideoPixelFormat::I420, 160, 96)[0];
            let white = (0..160).take_while(|&x| data[luma.offset + 76 * luma.stride + x] > 160).count();
            (f.gst_buffer_unmap)(buffer, &mut map);
            (f.gst_mini_object_unref)(sample);
            (f.gst_element_set_state)(bin, STATE_NULL);
            (f.gst_object_unref)(sink);
            software_decoder::forget(bin);
            (f.gst_object_unref)(bin);
            assert!((6..=10).contains(&white), "frame 0's bar, 8 pixels wide: {white}");
        }
    }

    /// (stage 18) The `rotate-method` a native layer's waylandsink is given for each orientation tag turns the picture
    /// as GStreamer itself does for that tag (videoflip's `auto`), and as the frames drawn as content are turned
    /// ([`orientation_of`]): a 4 × 2 picture of eight distinct pixels through videoflip both ways.
    #[test]
    fn a_native_sinks_turn_is_the_tags() {
        let Ok(lib) = lib() else { return println!("skipped: no GStreamer") };
        let f = &lib.f;
        let path = std::env::temp_dir().join(format!("kompoz-turn-{}.gray", std::process::id()));
        std::fs::write(&path, [0u8, 1, 2, 3, 4, 5, 6, 7]).unwrap();
        // The picture through `videoflip video-direction=<direction>`, the tag `tag` on it: its rows' pixels.
        let turned = |tag: &str, direction: &str| -> Option<Vec<Vec<u8>>> {
            let description = CString::new(format!(
                "filesrc location={} blocksize=8 ! rawvideoparse width=4 height=2 format=gray8 framerate=1/1 ! \
                 taginject tags=image-orientation={tag} ! videoflip video-direction={direction} ! \
                 appsink name=out sync=false",
                path.display()
            ))
            .ok()?;
            // SAFETY: a bin of its own, run until its first sample, read (mapped and unmapped), stopped and freed.
            unsafe {
                let mut error = std::ptr::null_mut();
                let bin = (f.gst_parse_bin_from_description)(description.as_ptr(), 0, &mut error);
                if bin.is_null() {
                    println!("skipped: {}", take_error(f, error));
                    return None;
                }
                (f.gst_object_ref_sink)(bin);
                let sink = (f.gst_bin_get_by_name)(bin, c"out".as_ptr());
                (f.gst_element_set_state)(bin, STATE_PLAYING);
                let sample = (f.gst_app_sink_pull_sample)(sink);
                assert!(!sample.is_null(), "a frame ({tag}, {direction})");
                let st = (f.gst_caps_get_structure)((f.gst_sample_get_caps)(sample), 0);
                let (mut w, mut h) = (0, 0);
                (f.gst_structure_get_int)(st, c"width".as_ptr(), &mut w);
                (f.gst_structure_get_int)(st, c"height".as_ptr(), &mut h);
                let buffer = (f.gst_sample_get_buffer)(sample);
                let mut map: MapInfo = std::mem::zeroed();
                assert!((f.gst_buffer_map)(buffer, &mut map, 1) != 0);
                let data = std::slice::from_raw_parts(map.data, map.size);
                // (GRAY8 rows four bytes apart at least)
                let stride = (w as usize).next_multiple_of(4);
                let rows = (0..h as usize).map(|y| data[y * stride..][..w as usize].to_vec()).collect();
                (f.gst_buffer_unmap)(buffer, &mut map);
                (f.gst_mini_object_unref)(sample);
                (f.gst_element_set_state)(bin, STATE_NULL);
                (f.gst_object_unref)(sink);
                (f.gst_object_unref)(bin);
                Some(rows)
            }
        };
        let tags = [
            "rotate-0",
            "rotate-90",
            "rotate-180",
            "rotate-270",
            "flip-rotate-0",
            "flip-rotate-90",
            "flip-rotate-180",
            "flip-rotate-270",
        ];
        for tag in tags {
            let Some(auto) = turned(tag, "auto") else { break };
            let method = rotate_method(orientation_of(tag));
            let ours = turned(tag, &method.to_string()).expect("the same elements");
            assert_eq!(ours, auto, "{tag}: rotate-method {method}");
        }
        // (the turn the frames drawn as content get: a quarter clockwise is the left column, bottom up, on top)
        if let Some(quarter) = turned("rotate-90", "auto") {
            assert_eq!(orientation_of("rotate-90"), (1, false));
            assert_eq!(quarter[0], vec![4, 0]);
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn times_round_as_frames_are_named() {
        assert_eq!(ms_up(33_333_334), 34);
        assert_eq!(ms_down(33_999_999), 33);
        assert_eq!(ms_up(CLOCK_TIME_NONE), -1);
    }
}
