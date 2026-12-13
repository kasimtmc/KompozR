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
//! takes it sees all of what the streaming thread wrote (the lock's release and acquire: what C++ Kompoz's TSan run
//! found missing when a frame was handed over without them). Thumbnails ([`decode_frame`]) are still RGBA on the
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
//! The only `unsafe` code of the engine is here, each block saying why it holds.

#![allow(unsafe_code)]

use crate::linux::sys::Library;
use kompoz_graphics::video::{DmaBufPlane, PlaneLayout, drm};
use kompoz_media_engine::audio::{AudioEffects, EffectsProcessor, SilenceSkipper};
use kompoz_media_engine::engine::{
    EngineConfig, FrameDecoder, MediaInfo, PlaybackEngine, PlaybackSession, SessionErrorKind, SessionListener,
    UnavailableEngine, VideoFrame, VideoOutput, display_width, set_media_http_client, set_playback_engine_factory,
    unplayable_sound,
};
use kompoz_media_engine::{
    ChromaSiting, EqualizerBand, ExtensionRendererMode, GpuVideoFrame, HdrMetadata, MediaTrack, PicturePart,
    PlaybackStats, SeekMode, TimedMetadata, TrackType, VideoBuffer, VideoColor, VideoPixelFormat,
};
use std::collections::{BTreeMap, HashMap};
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_uint, c_ulong, c_void};
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

mod software_decoder;
mod software_sound;

/// (stage 18) How many times KompozR's decoder elements (`kompozav1dec`, `kompozvp9dec`, `kompozvp8dec`,
/// `kompoztheoradec`) opened to decode a stream in this process: which decoder played, for tests and diagnostics.
pub fn kompoz_decoders_opened() -> u64 {
    software_decoder::OPENED.load(Ordering::Relaxed)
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
const MESSAGE_QOS: c_uint = 16777216;
const MESSAGE_STREAM_COLLECTION: c_uint = 2147483652;
const MESSAGE_STREAMS_SELECTED: c_uint = 2147483653;
const EVENT_FLUSH_STOP: c_uint = 5127;
const EVENT_TAG: c_uint = 20510;
const EVENT_CAPS: c_uint = 12814;
const EVENT_SEEK: c_uint = 51201;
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
                crate::system::log(&format!("kompoz: media: no GStreamer ({why}): players can't play"));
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
    color: crate::media_color::MediaColor,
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

impl Shared {
    fn f(&self) -> &'static Functions {
        &self.lib.f
    }

    /// Reports through the listener unless released (the callback lock held meanwhile).
    fn report(&self, what: impl FnOnce(&SessionListener)) {
        let released = self.released.lock().unwrap_or_else(|e| e.into_inner());
        if !*released {
            what(&self.listener);
        }
    }

    fn is_released(&self) -> bool {
        *self.released.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn post_application(&self, name: &CStr) {
        let f = self.f();
        // SAFETY: a new structure handed to a new message (which takes it), posted on the pipeline's bus (which
        // takes the message); the bus is the pipeline's, unreferenced after.
        unsafe {
            let bus = (f.gst_element_get_bus)(self.pipeline);
            let message =
                (f.gst_message_new_application)(std::ptr::null_mut(), (f.gst_structure_new_empty)(name.as_ptr()));
            (f.gst_bus_post)(bus, message);
            (f.gst_object_unref)(bus);
        }
    }

    fn set_state(&self, state: c_uint) {
        // SAFETY: the pipeline lives as long as the session.
        unsafe { (self.f().gst_element_set_state)(self.pipeline, state) };
    }

    fn current_state(&self) -> c_uint {
        let mut state = STATE_NULL;
        // SAFETY: as above, the state written into `state` (no wait).
        unsafe { (self.f().gst_element_get_state)(self.pipeline, &mut state, std::ptr::null_mut(), 0) };
        state
    }

    /// Where a variant's change drops what was buffered from: the frame on screen when paused, else the position.
    fn variant_seek_position(&self) -> i64 {
        let playing = lock(&self.state).want_playing;
        let presented = self.presented_ms.load(Ordering::Acquire);
        if !playing && presented >= 0 { presented } else { self.query_position() }
    }

    /// The manifest read again for what GStreamer's demuxers don't tell (on a thread of its own): its video variants
    /// (two or more: the `v:` tracks) and its events.
    fn read_manifest(self: &Arc<Self>, manifest_uri: String) {
        let Some(format) = kompoz_media_engine::streaming::streaming_format_for(&manifest_uri) else { return };
        let sh = Arc::downgrade(self);
        let headers: Vec<(String, String)> = self.headers.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let video = !self.audio_only;
        let _ = std::thread::Builder::new().name("kompoz-media-manifest".into()).spawn(move || {
            let read = kompoz_media_engine::http::fetch_text(&manifest_uri, &headers).and_then(|(text, url)| {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis() as i64);
                format.parse(&text, &url, now)
            });
            let presentation = match read {
                Ok(p) => p,
                Err(why) => {
                    media_log(|| format!("{manifest_uri}: its manifest wasn't read again ({why})"));
                    return;
                }
            };
            let mut variants: Vec<(i32, i32, u64, u64)> = presentation
                .tracks_of(TrackType::VIDEO)
                .filter(|t| t.width > 0 && t.height > 0)
                .map(|t| {
                    // (hlsdemux2 compares its range with a variant's AVERAGE-BANDWIDTH when it has one)
                    let pinned =
                        t.attributes.get("AVERAGE-BANDWIDTH").and_then(|a| a.parse().ok()).unwrap_or(t.bitrate);
                    // (the size it is shown at: what the frames' size is compared with)
                    let (w, h) = t.display_size();
                    (w, h, t.bitrate, pinned)
                })
                .collect();
            variants.dedup();
            let variant_mime = presentation.tracks_of(TrackType::VIDEO).find_map(|t| t.sample_mime_type());
            let Some(sh) = sh.upgrade() else { return };
            {
                let mut s = lock(&sh.state);
                if video && variants.len() > 1 {
                    s.variants = variants;
                }
                s.variant_mime = variant_mime;
                s.events = presentation.events;
            }
            sh.post_application(c"kompoz-tracks");
        });
    }

    fn query_position(&self) -> i64 {
        let mut position: i64 = 0;
        // SAFETY: as above.
        let ok = unsafe { (self.f().gst_element_query_position)(self.pipeline, FORMAT_TIME, &mut position) };
        if ok != 0 && position >= 0 {
            self.last_position_ms.store(ms_down(position as u64), Ordering::Relaxed);
        }
        self.last_position_ms.load(Ordering::Relaxed)
    }

    /// Pins the adaptive demuxer's bitrate range on the variant chosen (or frees it), then drops what it buffered of
    /// another with a seek to `at` (not reported: the player asked for none). Lock held.
    fn apply_variant_locked(&self, s: &mut State, at: i64) {
        if s.demux == 0 {
            return;
        }
        let bitrate = usize::try_from(s.variant_choice)
            .ok()
            .and_then(|i| s.variants.get(i))
            .map_or(0, |v| v.3.min(u64::from(c_uint::MAX)) as c_uint);
        let f = self.f();
        let demux = s.demux as Ptr;
        // SAFETY: the demuxer is alive as long as the pipeline (the session's); `min-bitrate`, `max-bitrate` and
        // `start-bitrate` are guint properties.
        unsafe {
            (f.g_object_set)(
                demux,
                c"min-bitrate".as_ptr(),
                bitrate,
                c"max-bitrate".as_ptr(),
                bitrate,
                std::ptr::null::<c_char>(),
            );
            if has_property(f, demux, c"start-bitrate") {
                (f.g_object_set)(demux, c"start-bitrate".as_ptr(), bitrate, std::ptr::null::<c_char>());
            }
            // The demuxers choose by their bandwidth estimate, which a set connection speed replaces — min-bitrate and
            // max-bitrate included (hlsdemux2: "max allowed is <connection-bitrate>"): the speed is the chosen
            // variant's own bitrate, so the highest variant within it is that one (a higher one, even twice as high
            // as the chosen — the next variant of a ladder doubling its rates — is beyond it); 0, automatic again.
            if has_property(f, demux, c"connection-bitrate") {
                (f.g_object_set)(demux, c"connection-bitrate".as_ptr(), bitrate, std::ptr::null::<c_char>());
            }
        }
        media_log(|| format!("variant {} pinned at {bitrate} b/s (seek to {at} ms)", s.variant_choice));
        if s.ready && !s.errored && !s.live && !s.seeking && at >= 0 {
            s.report_seek = false;
            self.issue_seek_locked(s, at);
        }
    }

    /// Delivers the manifest's events playback crossed since it last looked, once each, in time order. Bus thread.
    fn deliver_events(&self) {
        let due: Vec<TimedMetadata> = {
            let mut s = lock(&self.state);
            if s.events.is_empty() || !s.ready || s.errored || s.seeking {
                return;
            }
            let position = self.last_position_ms.load(Ordering::Relaxed);
            let from = s.events_from;
            s.events_from = position;
            if position < from {
                // (back: a loop wrapped)
                return;
            }
            s.events
                .iter()
                .filter(|e| e.presentation_time_ms > from && e.presentation_time_ms <= position)
                .cloned()
                .collect()
        };
        for e in due {
            self.report(|l| l.on_timed_metadata(e));
        }
    }

    // ---- Seeks (lock held) ----

    fn issue_seek_locked(&self, s: &mut State, ms: i64) {
        let flags = SEEK_FLUSH | if s.closest_sync { SEEK_KEY_UNIT | SEEK_SNAP_NEAREST } else { SEEK_ACCURATE };
        self.issue_seek_flags_locked(s, ms, flags);
    }

    fn issue_seek_flags_locked(&self, s: &mut State, ms: i64, flags: c_uint) {
        s.seeking = true;
        s.seek_target = ms;
        s.events_from = ms - 1;
        s.seek_started = Some(Instant::now());
        s.ended = false;
        let f = self.f();
        // SAFETY: a new seek event (owned by the outbox until sent).
        let seek = unsafe {
            (f.gst_event_new_seek)(
                s.rate,
                FORMAT_TIME,
                flags,
                SEEK_TYPE_SET,
                ms.max(0) * MSECOND as i64,
                SEEK_TYPE_NONE,
                -1,
            )
        };
        // SAFETY: the event just made.
        s.seek_seqnum = unsafe { (f.gst_event_get_seqnum)(seek) };
        self.seek_flushed.store(false, Ordering::Release);
        s.outbox.push(seek as usize);
    }

    /// Sends the events queued under the lock — never under it (a flushing seek waits for the streaming threads,
    /// which take the lock: a frame drawn, a cue) and never from a streaming thread (a seek from there deadlocks).
    fn flush_outbox(&self) {
        let f = self.f();
        loop {
            let event = {
                let mut s = lock(&self.state);
                if s.outbox.is_empty() {
                    return;
                }
                s.outbox.remove(0) as Ptr
            };
            // SAFETY: an event of ours, its type read before it is handed to the pipeline (which takes it).
            let (is_seek, seqnum) =
                unsafe { ((*(event as *const Event)).r#type == EVENT_SEEK, (f.gst_event_get_seqnum)(event)) };
            // SAFETY: as above.
            if unsafe { (f.gst_element_send_event)(self.pipeline, event) } != 0 || !is_seek {
                continue;
            }
            // A seek refused: nothing will land. Treated as landed where it was asked.
            let report = {
                let mut s = lock(&self.state);
                if s.seeking && s.seek_seqnum == seqnum && s.pending_seek < 0 {
                    s.seeking = false;
                    s.seek_started = None;
                    media_log(|| format!("a seek to {} ms was refused", s.seek_target));
                    std::mem::take(&mut s.report_seek).then_some(s.seek_target)
                } else {
                    None
                }
            };
            if let Some(target) = report {
                self.report(|l| l.on_seek_completed(target));
            }
        }
    }

    // ---- Tracks ----

    /// The streams of `type` of the collection (not referenced), in order.
    fn streams_of(&self, s: &State, r#type: c_uint) -> Vec<Ptr> {
        let collection = s.collection as Ptr;
        if collection.is_null() {
            return Vec::new();
        }
        let f = self.f();
        // SAFETY: the collection we hold a reference to; its streams live as long as it does.
        let n = unsafe { (f.gst_stream_collection_get_size)(collection) };
        (0..n)
            // SAFETY: as above.
            .map(|i| unsafe { (f.gst_stream_collection_get_stream)(collection, i) })
            // SAFETY: a stream of it.
            .filter(|&st| unsafe { (f.gst_stream_get_stream_type)(st) } & r#type != 0)
            .collect()
    }

    /// Why the media can't be played for its sound ([`unplayable_sound`]): its streams as the collection lists them,
    /// each told whether a decoder takes it.
    fn unplayable_sound(&self) -> Option<String> {
        let mut s = lock(&self.state);
        let mut tracks = Vec::new();
        for (kind, r#type) in [(STREAM_TYPE_VIDEO, TrackType::VIDEO), (STREAM_TYPE_AUDIO, TrackType::AUDIO)] {
            for stream in self.streams_of(&s, kind) {
                let d = self.describe(&mut s, stream);
                tracks.push(MediaTrack {
                    playable: d.decodable,
                    sample_mime_type: d.mime,
                    ..MediaTrack::new("", r#type)
                });
            }
        }
        unplayable_sound(&tracks, !self.audio_only)
    }

    fn stream_id(&self, stream: Ptr) -> String {
        // SAFETY: a live stream; its id a C string it owns.
        unsafe { c_string((self.f().gst_stream_get_stream_id)(stream)) }
    }

    /// The default audio stream: the one the stream flags to select, else the first.
    fn default_audio(&self, s: &State) -> usize {
        let f = self.f();
        self.streams_of(s, STREAM_TYPE_AUDIO)
            .iter()
            // SAFETY: a live stream.
            .position(|&st| unsafe { (f.gst_stream_get_stream_flags)(st) } & STREAM_FLAG_SELECT != 0)
            .unwrap_or(0)
    }

    /// Sends the selection: the video (unless audio only), the audio chosen or the default one, the subtitles
    /// chosen if any — only when it differs from what GStreamer plays.
    fn send_selection_locked(&self, s: &mut State) {
        if s.collection == 0 {
            return;
        }
        let mut ids: Vec<String> = Vec::new();
        if !self.audio_only
            && let Some(&video) = self.streams_of(s, STREAM_TYPE_VIDEO).first()
        {
            ids.push(self.stream_id(video));
        }
        let audio_index = if s.audio_choice >= 0 { s.audio_choice as usize } else { self.default_audio(s) };
        if let Some(&audio) = self.streams_of(s, STREAM_TYPE_AUDIO).get(audio_index) {
            ids.push(self.stream_id(audio));
        }
        if s.text_choice >= 0
            && let Some(&text) = self.streams_of(s, STREAM_TYPE_TEXT).get(s.text_choice as usize)
        {
            ids.push(self.stream_id(text));
        }
        // (GStreamer's default selection has the media's subtitles: without any chosen theirs stay selected, their cues not
        // reported. To drop them meant another selection as the preroll went on, which now and then stalled it or
        // failed it with a flow error.)
        let extra: Vec<String> = if s.text_choice < 0 {
            self.streams_of(s, STREAM_TYPE_TEXT).iter().map(|&t| self.stream_id(t)).collect()
        } else {
            Vec::new()
        };
        if let Some(selected) = &s.selected_ids {
            ids.extend(extra.into_iter().filter(|i| selected.contains(i)));
        }
        let same =
            s.selected_ids.as_ref().is_some_and(|sel| sel.len() == ids.len() && ids.iter().all(|i| sel.contains(i)));
        if ids.is_empty() || same {
            s.selection_deferred = false;
            return;
        }
        // Paused once ready, the switch waits for playback: decodebin3 drains the stream it leaves before it removes
        // its decoder, and a paused pipeline, its sinks prerolled, never drains it — the switch, and the next seek
        // behind it, would wait forever. Playing, it goes at once.
        if s.ready && !s.want_playing {
            s.selection_deferred = true;
            return;
        }
        let f = self.f();
        let c_ids: Vec<CString> = ids.iter().filter_map(|i| CString::new(i.as_str()).ok()).collect();
        let mut list: *mut GList = std::ptr::null_mut();
        for id in &c_ids {
            // SAFETY: a GList of borrowed strings, valid while the event is made (it copies them).
            list = unsafe { (f.g_list_append)(list, id.as_ptr() as Ptr) };
        }
        // SAFETY: as above; the list freed after (not its strings, ours).
        let event = unsafe { (f.gst_event_new_select_streams)(list) };
        // SAFETY: as above.
        unsafe { (f.g_list_free)(list) };
        media_log(|| format!("select {ids:?}"));
        s.selection_deferred = false;
        s.outbox.push(event as usize);
    }

    /// A stream's language, title and bitrate (its tags, or those first seen for it) and its codec's MIME type (its
    /// caps: Android's names, [`codec_mime`](kompoz_media_engine::codec_mime)).
    fn describe(&self, s: &mut State, stream: Ptr) -> Described {
        let f = self.f();
        let (mut language, mut title, mut bitrate, mut mime, mut decodable) = (None, None, 0u32, None, true);
        // SAFETY: a live stream; its tags a new reference, read and released.
        unsafe {
            let tags = (f.gst_stream_get_tags)(stream);
            if !tags.is_null() {
                let mut v: *mut c_char = std::ptr::null_mut();
                if (f.gst_tag_list_get_string)(tags, c"language-code".as_ptr(), &mut v) != 0 {
                    language = take_string(f, v);
                }
                let mut v: *mut c_char = std::ptr::null_mut();
                if (f.gst_tag_list_get_string)(tags, c"title".as_ptr(), &mut v) != 0 {
                    title = take_string(f, v);
                }
                if (f.gst_tag_list_get_uint)(tags, c"bitrate".as_ptr(), &mut bitrate) == 0 {
                    (f.gst_tag_list_get_uint)(tags, c"nominal-bitrate".as_ptr(), &mut bitrate);
                }
                (f.gst_mini_object_unref)(tags);
            }
            let caps = (f.gst_stream_get_caps)(stream);
            if !caps.is_null() {
                let text = take_string(f, (f.gst_caps_to_string)(caps)).unwrap_or_default();
                mime = kompoz_media_engine::codec_mime::of_gstreamer_caps(&text).map(str::to_string);
                decodable = self::decodable(f, caps, &text, self.mode);
                (f.gst_mini_object_unref)(caps);
            }
        }
        // A decoder replaces a stream's tags with its own: the language and title the demuxer gave stay.
        let id = self.stream_id(stream);
        match s.stream_labels.get(&id) {
            Some((l, t)) => {
                language = language.or_else(|| l.clone());
                title = title.or_else(|| t.clone());
            }
            None if language.is_some() || title.is_some() => {
                s.stream_labels.insert(id, (language.clone(), title.clone()));
            }
            None => {}
        }
        Described { language, title, bitrate: bitrate.min(i32::MAX as u32) as i32, mime, decodable }
    }

    /// Reports the tracks when they changed. Bus thread.
    fn report_tracks(&self) {
        let tracks = {
            let mut s = lock(&self.state);
            if !s.ready || s.errored {
                drop(s);
                self.flush_outbox();
                return;
            }
            let mut tracks = Vec::new();
            let (w, h) = (self.display_width.load(Ordering::Relaxed), self.display_height.load(Ordering::Relaxed));
            // (the picture's codec: its stream's caps, else an adaptive stream's variants' codecs)
            let picture = self.streams_of(&s, STREAM_TYPE_VIDEO).first().map(|&stream| self.describe(&mut s, stream));
            let video_playable = picture.as_ref().is_none_or(|p| p.decodable);
            let video_mime = picture.and_then(|p| p.mime).or_else(|| s.variant_mime.clone());
            if !self.audio_only && s.variants.len() > 1 {
                // An adaptive stream's variants: the chosen one, else the one on screen (by its size).
                for (i, &(vw, vh, bitrate, _)) in s.variants.iter().enumerate() {
                    // (the one on screen: by its size and its tags' bitrate, two variants of one size apart)
                    let selected =
                        if s.variant_choice >= 0 { i as i32 == s.variant_choice } else { s.playing_variant == Some(i) };
                    tracks.push(MediaTrack {
                        width: vw,
                        height: vh,
                        bitrate: bitrate.min(i32::MAX as u64) as i32,
                        selected,
                        playable: video_playable,
                        sample_mime_type: video_mime.clone(),
                        ..MediaTrack::new(format!("v:{i}"), TrackType::VIDEO)
                    });
                }
            } else if !self.audio_only && w > 0 {
                tracks.push(MediaTrack {
                    width: w,
                    height: h,
                    selected: true,
                    playable: video_playable,
                    sample_mime_type: video_mime,
                    ..MediaTrack::new("v:0", TrackType::VIDEO)
                });
            }
            let selected = s.selected_ids.clone().unwrap_or_default();
            for (i, stream) in self.streams_of(&s, STREAM_TYPE_AUDIO).into_iter().enumerate() {
                let Described { language, title: label, bitrate, mime, decodable } = self.describe(&mut s, stream);
                // A rendition chosen is the one reported (an adaptive demuxer switches to it once what it buffered
                // at the other one has played).
                let is_selected = if s.audio_choice >= 0 {
                    i as i32 == s.audio_choice
                } else {
                    selected.contains(&self.stream_id(stream))
                };
                tracks.push(MediaTrack {
                    label,
                    language,
                    bitrate,
                    selected: is_selected,
                    playable: decodable,
                    sample_mime_type: mime,
                    ..MediaTrack::new(format!("a:{i}"), TrackType::AUDIO)
                });
            }
            for (i, stream) in self.streams_of(&s, STREAM_TYPE_TEXT).into_iter().enumerate() {
                let Described { language, title: label, mime, .. } = self.describe(&mut s, stream);
                let is_selected = s.text_choice == i as i32 && selected.contains(&self.stream_id(stream));
                tracks.push(MediaTrack {
                    label,
                    language,
                    selected: is_selected,
                    sample_mime_type: mime,
                    ..MediaTrack::new(format!("t:{i}"), TrackType::TEXT)
                });
            }
            let changed = s.reported_tracks.as_ref() != Some(&tracks);
            if changed {
                s.reported_tracks = Some(tracks.clone());
            }
            changed.then_some(tracks)
        };
        self.flush_outbox();
        if let Some(tracks) = tracks {
            self.report(|l| l.on_tracks(tracks));
        }
    }

    /// Reports the cues showing at the position when they changed. Bus thread.
    fn report_cues(&self) {
        let at = {
            let s = lock(&self.state);
            if !s.ready || s.errored {
                return;
            }
            s.seeking.then_some(s.seek_target)
        };
        let position = at.unwrap_or_else(|| {
            let presented = self.presented_ms.load(Ordering::Acquire);
            if self.current_state() == STATE_PLAYING || presented < 0 { self.query_position() } else { presented }
        });
        let cues = {
            let mut s = lock(&self.state);
            let showing: Vec<String> = if s.text_choice >= 0 {
                s.cues
                    .iter()
                    .filter(|c| position >= c.start_ms && position < c.end_ms)
                    .map(|c| c.text.clone())
                    .collect()
            } else {
                Vec::new()
            };
            if showing == s.reported_cues {
                return;
            }
            s.reported_cues = showing.clone();
            showing
        };
        self.report(|l| l.on_cues(cues));
    }

    // ---- Readiness ----

    fn report_ready(&self) {
        let f = self.f();
        let mut duration: i64 = -1;
        // SAFETY: the pipeline.
        let mut has_duration =
            unsafe { (f.gst_element_query_duration)(self.pipeline, FORMAT_TIME, &mut duration) } != 0 && duration > 0;
        // Some parsers (MP3, ADTS) know the duration only once they read a few frames past the preroll: a source
        // isn't live for lacking it at once (1 s waited).
        for _ in 0..50 {
            if has_duration {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
            // SAFETY: as above.
            has_duration = unsafe { (f.gst_element_query_duration)(self.pipeline, FORMAT_TIME, &mut duration) } != 0
                && duration > 0;
        }
        let (mut width, mut height, mut fps) = (0, 0, None);
        let (mut has_video, mut has_audio, mut channels, mut rate) = (false, false, None, None);
        // (stage 18: a native layer's sink, the app sink out of the pipeline while it is in, its caps)
        let native = self.native_sink_ref();
        let video_sink = if native.is_null() { self.video_sink } else { native };
        if !video_sink.is_null() {
            // SAFETY: the app sink's (or the native sink's bin's) pad and its caps (new references, released).
            unsafe {
                let pad = (f.gst_element_get_static_pad)(video_sink, c"sink".as_ptr());
                let caps = (f.gst_pad_get_current_caps)(pad);
                if !caps.is_null() {
                    if (f.gst_caps_get_size)(caps) > 0 {
                        let st = (f.gst_caps_get_structure)(caps, 0);
                        has_video = (f.gst_structure_get_int)(st, c"width".as_ptr(), &mut width) != 0
                            && (f.gst_structure_get_int)(st, c"height".as_ptr(), &mut height) != 0;
                        // (as shown: an anamorphic stream's stored width stretched by its pixels' shape)
                        width = display_width(width, pixel_aspect_ratio(f, st));
                        let (mut n, mut d) = (0, 0);
                        if (f.gst_structure_get_fraction)(st, c"framerate".as_ptr(), &mut n, &mut d) != 0
                            && n > 0
                            && d > 0
                        {
                            fps = Some(n as f32 / d as f32);
                        }
                    }
                    (f.gst_mini_object_unref)(caps);
                }
                (f.gst_object_unref)(pad);
            }
        }
        if !native.is_null() {
            // SAFETY: our reference to the native sink, let go of.
            unsafe { (f.gst_object_unref)(native) };
        }
        // (Shown turned as the stream's orientation tag says: the renderer turns its frames.)
        if orientation_of(&lock(&self.state).orientation).0 & 1 == 1 {
            std::mem::swap(&mut width, &mut height);
        }
        if !self.audio_bin.is_null() {
            // SAFETY: as above, the audio bin's.
            unsafe {
                let pad = (f.gst_element_get_static_pad)(self.audio_bin, c"sink".as_ptr());
                let caps = (f.gst_pad_get_current_caps)(pad);
                if !caps.is_null() {
                    if (f.gst_caps_get_size)(caps) > 0 {
                        let st = (f.gst_caps_get_structure)(caps, 0);
                        let (mut c, mut r) = (0, 0);
                        has_audio = (f.gst_structure_get_int)(st, c"channels".as_ptr(), &mut c) != 0;
                        (f.gst_structure_get_int)(st, c"rate".as_ptr(), &mut r);
                        channels = (c > 0).then_some(c);
                        rate = (r > 0).then_some(r);
                    }
                    (f.gst_mini_object_unref)(caps);
                }
                (f.gst_object_unref)(pad);
            }
        }
        let bitrate = {
            let mut s = lock(&self.state);
            let selected = s.selected_ids.clone().unwrap_or_default();
            let mut total = 0i64;
            for t in [STREAM_TYPE_AUDIO, STREAM_TYPE_VIDEO] {
                for stream in self.streams_of(&s, t) {
                    if selected.contains(&self.stream_id(stream)) {
                        total += self.describe(&mut s, stream).bitrate as i64;
                    }
                }
            }
            s.ready = true;
            s.duration_ms = if has_duration { ms_down(duration as u64) } else { 0 };
            s.live = !has_duration;
            s.reported_width = width;
            s.reported_height = height;
            total
        };
        self.display_width.store(width, Ordering::Relaxed);
        self.display_height.store(height, Ordering::Relaxed);
        let duration_ms = lock(&self.state).duration_ms;
        let info = MediaInfo {
            duration_ms,
            width,
            height,
            has_video,
            has_audio,
            title: None,
            mime_type: mime_for(&self.uri).map(str::to_string),
            bitrate: (bitrate > 0).then_some(bitrate),
            frame_rate: fps,
            audio_channels: channels,
            audio_sample_rate: rate,
        };
        self.report(|l| l.on_ready(info));
        self.report_tracks();
    }

    // ---- Errors ----

    fn classify(&self, error: *mut GError, debug: &str, from_http: bool) -> SessionErrorKind {
        let f = self.f();
        if lock(&self.state).missing_codec {
            return SessionErrorKind::Codec;
        }
        if error.is_null() {
            return SessionErrorKind::Unknown;
        }
        // SAFETY: the error the message gave, alive until freed by the caller; the quarks are GStreamer's.
        let (domain, code, message) = unsafe { ((*error).domain, (*error).code, c_string((*error).message)) };
        // SAFETY: plain getters.
        let (core, stream, resource) =
            unsafe { ((f.gst_core_error_quark)(), (f.gst_stream_error_quark)(), (f.gst_resource_error_quark)()) };
        // souphttpsrc reports a transport failure (refused, unreachable, reset) as a bare flow error; an HTTP status
        // is a resource error with the status.
        if from_http && domain == stream && code == STREAM_ERROR_FAILED {
            return SessionErrorKind::Network;
        }
        if domain == core && code == CORE_ERROR_MISSING_PLUGIN {
            return SessionErrorKind::Codec;
        }
        if domain == stream {
            return if code == STREAM_ERROR_CODEC_NOT_FOUND || code == STREAM_ERROR_DECODE {
                SessionErrorKind::Codec
            } else {
                SessionErrorKind::Source
            };
        }
        if domain == resource {
            if mentions_http_status(&message) || mentions_http_status(debug) {
                return SessionErrorKind::Source;
            }
            let network = ["connect", "refused", "resolve", "timed out", "network", "Socket I/O"];
            if network.iter().any(|w| mentions(&message, w) || mentions(debug, w)) {
                return SessionErrorKind::Network;
            }
            return SessionErrorKind::Source;
        }
        SessionErrorKind::Unknown
    }

    // ---- The bus thread ----

    /// `seqnum`: the ASYNC_DONE's, or 0 to end the seek in flight whatever it is (the watchdog).
    fn handle_async_done(&self, seqnum: u32) {
        let first = !lock(&self.state).ready;
        if first {
            self.report_ready();
            return;
        }
        // (read before the state's lock: the native sink's is held while it is swapped, which takes the state's)
        let native = self.native_crop.lock().unwrap_or_else(|e| e.into_inner()).sink != 0;
        let (report, target, key_frame, play) = {
            let mut s = lock(&self.state);
            // A state change (pause) completing while a seek is in flight isn't the seek landing: that is the first
            // ASYNC_DONE after the seek's flush reached the sinks (not every element keeps the seek's number on the
            // flush it makes, so the number alone isn't enough). (A native layer's sink isn't the app sink whose
            // probe sees the flush: the first ASYNC_DONE is the seek's there — no pause is asked while one is in
            // flight.)
            let flushed = self.seek_flushed.load(Ordering::Acquire) || native;
            if !s.seeking || (seqnum != 0 && seqnum != s.seek_seqnum && !flushed) {
                return;
            }
            if s.pending_seek >= 0 {
                let next = std::mem::replace(&mut s.pending_seek, -1);
                self.issue_seek_locked(&mut s, next);
                drop(s);
                self.flush_outbox();
                return;
            }
            s.seeking = false;
            s.seek_started = None;
            (std::mem::take(&mut s.report_seek), s.seek_target, s.closest_sync, s.want_playing && !s.buffering_paused)
        };
        if play {
            self.set_state(STATE_PLAYING);
        }
        if report {
            let landed = if key_frame {
                let presented = self.presented_ms.load(Ordering::Acquire);
                if presented >= 0 { presented } else { self.query_position() }
            } else {
                target
            };
            self.report(|l| l.on_seek_completed(landed));
        }
    }

    fn handle_eos(&self) {
        let looped = {
            let mut s = lock(&self.state);
            if s.looping && !s.live {
                // A native loop: back to the start without leaving PLAYING; the wrap is reported now.
                self.issue_seek_locked(&mut s, 0);
                true
            } else {
                s.ended = true;
                false
            }
        };
        self.flush_outbox();
        if looped {
            self.report(SessionListener::on_looped);
        } else {
            self.report(SessionListener::on_ended);
        }
    }

    fn handle_buffering(&self, percent: c_int) {
        let mut s = lock(&self.state);
        if !s.ready || s.live || s.errored {
            return;
        }
        if percent < 100 && !s.buffering {
            s.buffering = true;
            let pause = s.want_playing;
            s.buffering_paused = pause;
            drop(s);
            if pause {
                self.set_state(STATE_PAUSED);
            }
            self.report(|l| l.on_buffering(true));
        } else if percent >= 100 && s.buffering {
            s.buffering = false;
            let resume = s.buffering_paused && s.want_playing && !s.seeking;
            s.buffering_paused = false;
            drop(s);
            if resume {
                self.set_state(STATE_PLAYING);
            }
            self.report(|l| l.on_buffering(false));
        }
    }

    fn fail(&self, kind: SessionErrorKind, message: String) {
        let first = {
            let mut s = lock(&self.state);
            !std::mem::replace(&mut s.errored, true)
        };
        if first {
            self.set_state(STATE_READY);
            self.report(|l| l.on_error(kind, message));
        }
    }

    fn handle_message(&self, message: Ptr) {
        let f = self.f();
        // SAFETY: a message popped from the bus (ours until unreferenced by the caller): its type and source read.
        let (r#type, src) = unsafe { ((*(message as *const Message)).r#type, (*(message as *const Message)).src) };
        match r#type {
            MESSAGE_ERROR => {
                let (mut error, mut debug): (*mut GError, *mut c_char) = (std::ptr::null_mut(), std::ptr::null_mut());
                // SAFETY: an error message, parsed into a new GError and debug string (ours, freed below).
                unsafe { (f.gst_message_parse_error)(message, &mut error, &mut debug) };
                // SAFETY: as above.
                let debug = unsafe { take_string(f, debug) }.unwrap_or_default();
                // SAFETY: the message's source, an element or another object (a factory only if an element).
                let source = if src.is_null() { String::new() } else { unsafe { factory_name(f, src) } };
                let kind = self.classify(error, &debug, source.contains("http"));
                // SAFETY: the GError parsed above, ours.
                let text = unsafe { take_error(f, error) };
                // (sound no decoder takes and no picture: the error the Android engines give, by the common rule)
                let (kind, text) = match self.unplayable_sound() {
                    Some(why) if kind != SessionErrorKind::Network => (SessionErrorKind::Codec, why),
                    _ => (kind, text),
                };
                media_log(|| {
                    // (its details too: an adaptive demuxer's HTTP status and the URI)
                    let mut details: Ptr = std::ptr::null_mut();
                    // SAFETY: the message's details (none, or a structure it owns); their text a new string, freed.
                    let details = unsafe {
                        (f.gst_message_parse_error_details)(message, &mut details);
                        if details.is_null() { None } else { take_string(f, (f.gst_structure_to_string)(details)) }
                    };
                    format!("error from {source}: {text} | {debug} | {}", details.unwrap_or_default())
                });
                self.fail(kind, text);
            }
            MESSAGE_ELEMENT => {
                // SAFETY: a message, asked whether it is a missing plugin's.
                if unsafe { (f.gst_is_missing_plugin_message)(message) } != 0 {
                    lock(&self.state).missing_codec = true;
                }
            }
            MESSAGE_ASYNC_DONE if src == self.pipeline => {
                // SAFETY: the message.
                let seqnum = unsafe { (f.gst_message_get_seqnum)(message) };
                self.handle_async_done(seqnum);
            }
            MESSAGE_EOS => self.handle_eos(),
            MESSAGE_BUFFERING => {
                let mut percent: c_int = 100;
                // SAFETY: a buffering message, its percentage read.
                unsafe { (f.gst_message_parse_buffering)(message, &mut percent) };
                self.handle_buffering(percent);
            }
            MESSAGE_QOS if src == self.video_sink => {
                let (mut format, mut processed, mut dropped) = (0, 0u64, 0u64);
                // SAFETY: a QoS message, its statistics read.
                unsafe { (f.gst_message_parse_qos_stats)(message, &mut format, &mut processed, &mut dropped) };
                if format == FORMAT_BUFFERS {
                    self.dropped.store(dropped as i64, Ordering::Relaxed);
                }
            }
            MESSAGE_STREAM_COLLECTION => {
                let mut collection: Ptr = std::ptr::null_mut();
                // SAFETY: the collection, a new reference (ours: kept in the state, released when replaced or at
                // the end).
                unsafe { (f.gst_message_parse_stream_collection)(message, &mut collection) };
                let mut s = lock(&self.state);
                if s.collection != 0 {
                    // SAFETY: the collection held before.
                    unsafe { (f.gst_object_unref)(s.collection as Ptr) };
                }
                s.collection = collection as usize;
                for stream in self.streams_of(&s, STREAM_TYPE_AUDIO | STREAM_TYPE_VIDEO | STREAM_TYPE_TEXT) {
                    let _ = self.describe(&mut s, stream);
                }
                // Nothing selected yet: playbin3 makes its default selection (one sent while the streams are being
                // set up stalls the preroll); STREAMS_SELECTED corrects it.
                drop(s);
                self.report_tracks();
            }
            MESSAGE_STREAMS_SELECTED => {
                // SAFETY: a streams-selected message, its streams read (each a new reference, released).
                let ids: Vec<String> = unsafe {
                    let n = (f.gst_message_streams_selected_get_size)(message);
                    (0..n)
                        .map(|i| {
                            let stream = (f.gst_message_streams_selected_get_stream)(message, i);
                            let id = self.stream_id(stream);
                            (f.gst_object_unref)(stream);
                            id
                        })
                        .collect()
                };
                {
                    let mut s = lock(&self.state);
                    s.selected_ids = Some(ids);
                    self.send_selection_locked(&mut s);
                }
                self.flush_outbox();
                self.report_tracks();
            }
            MESSAGE_APPLICATION => {
                // SAFETY: an application message's structure (ours or the session's own), its name compared.
                let st = unsafe { (f.gst_message_get_structure)(message) };
                // SAFETY: as above.
                let named =
                    |name: &CStr| !st.is_null() && unsafe { (f.gst_structure_has_name)(st, name.as_ptr()) } != 0;
                if named(c"kompoz-tracks") {
                    self.report_tracks();
                }
                if named(c"kompoz-missing") {
                    self.fail(SessionErrorKind::Source, "No such file".into());
                }
                if named(c"kompoz-refused") {
                    self.fail(SessionErrorKind::Codec, self.color.refused.clone().unwrap_or_default());
                }
                if named(c"kompoz-native-turn") {
                    self.remake_native_to_turn();
                }
            }
            _ => {}
        }
    }

    fn bus_loop(self: Arc<Self>) {
        let f = self.f();
        // SAFETY: the pipeline's bus (a new reference, released at the end).
        let bus = unsafe { (f.gst_element_get_bus)(self.pipeline) };
        let mut next_tick = Instant::now();
        while self.bus_quit.load(Ordering::Acquire) == 0 {
            // SAFETY: the bus; a message popped is ours, unreferenced after it is handled.
            let message = unsafe { (f.gst_bus_timed_pop)(bus, 40 * MSECOND) };
            if !message.is_null() {
                self.handle_message(message);
                // SAFETY: as above.
                unsafe { (f.gst_mini_object_unref)(message) };
            }
            if self.is_released() {
                break;
            }
            let now = Instant::now();
            if now >= next_tick {
                next_tick = now + Duration::from_millis(40);
                self.report_cues();
                self.deliver_events();
                self.skip_silence();
                // A seek GStreamer never answered (a source that can't seek) is over after 5 s.
                let stuck = {
                    let s = lock(&self.state);
                    s.seeking && s.seek_started.is_some_and(|t| now.duration_since(t) > Duration::from_secs(5))
                };
                if stuck {
                    media_log(|| "a seek never landed".into());
                    self.handle_async_done(0);
                }
            }
        }
        // SAFETY: as above.
        unsafe { (f.gst_object_unref)(bus) };
    }

    // ---- Frames (streaming thread) ----

    fn present(&self, sample: Ptr) {
        let f = self.f();
        // SAFETY: a sample the app sink gave (ours until the caller unreferences it): its buffer, caps and segment
        // belong to it.
        let (buffer, caps, segment) = unsafe {
            ((f.gst_sample_get_buffer)(sample), (f.gst_sample_get_caps)(sample), (f.gst_sample_get_segment)(sample))
        };
        if buffer.is_null() || caps.is_null() {
            return;
        }
        let (mut w, mut h) = (0, 0);
        // SAFETY: the caps' first structure, its size read.
        unsafe {
            let st = (f.gst_caps_get_structure)(caps, 0);
            (f.gst_structure_get_int)(st, c"width".as_ptr(), &mut w);
            (f.gst_structure_get_int)(st, c"height".as_ptr(), &mut h);
        }
        if w <= 0 || h <= 0 {
            return;
        }
        // (its size as shown from here on — its pixels' aspect ratio applied, turned —: what is reported, and
        // compared with the variants')
        let Some(mut frame) = self.gpu_frame(buffer, caps, w, h) else { return };
        let (w, h) = frame.display_size;
        // The start of this frame in the stream's timeline (a seek's segment starts at its target: the frame
        // containing it starts before).
        // SAFETY: the buffer's presentation time, a plain field of its struct.
        let pts = unsafe { (*buffer).pts };
        let mut stream_ns = None;
        if !segment.is_null() && pts != CLOCK_TIME_NONE {
            let mut stream: u64 = 0;
            // SAFETY: the sample's segment (a time segment: the app sink's caps are video), converted.
            let ok = unsafe { (f.gst_segment_to_stream_time_full)(segment, FORMAT_TIME, pts, &mut stream) };
            stream_ns = (ok > 0).then_some(stream);
        }
        // (stage 17 V9) The container's colours: a camera's log, Dolby Vision's base, each frame's HDR10+.
        self.color.apply(&mut frame, stream_ns.map(|ns| (ns / 1000) as i64));
        if let Some(output) = &self.output {
            output.publish_video(Arc::new(frame));
        }
        if !segment.is_null() && pts != CLOCK_TIME_NONE {
            self.presented_ms.store(stream_ns.map_or(0, ms_up), Ordering::Release);
        }
        self.rendered.fetch_add(1, Ordering::Relaxed);
        self.display_width.store(w, Ordering::Relaxed);
        self.display_height.store(h, Ordering::Relaxed);
        // A new size once the media is ready (an adaptive stream switched variant).
        let tagged = self.tagged_bitrate.load(Ordering::Acquire);
        let (resized, switched) = {
            let mut s = lock(&self.state);
            let resized = s.ready && (w != s.reported_width || h != s.reported_height);
            if resized {
                s.reported_width = w;
                s.reported_height = h;
            }
            let playing = variant_of_bitrate(&s.variants, (w, h), tagged);
            let switched = s.ready && playing != s.playing_variant;
            s.playing_variant = playing;
            (resized, switched)
        };
        if switched && !resized {
            self.post_application(c"kompoz-tracks");
        }
        if resized {
            self.report(|l| l.on_video_size(w, h));
            self.post_application(c"kompoz-tracks");
        }
    }

    fn store_cue(&self, pad: Ptr, buffer: *mut Buffer) {
        let f = self.f();
        if buffer.is_null() {
            return;
        }
        // SAFETY: the buffer the probe gave, its fields read.
        let (mut start, duration) = unsafe { ((*buffer).pts, (*buffer).duration) };
        if start == CLOCK_TIME_NONE {
            return;
        }
        // SAFETY: the pad's sticky segment event (a new reference, released), its segment converted.
        unsafe {
            let event = (f.gst_pad_get_sticky_event)(pad, EVENT_SEGMENT, 0);
            if !event.is_null() {
                let mut segment: Ptr = std::ptr::null_mut();
                (f.gst_event_parse_segment)(event, &mut segment);
                let mut stream: u64 = 0;
                if !segment.is_null()
                    && (f.gst_segment_to_stream_time_full)(segment, FORMAT_TIME, start, &mut stream) > 0
                {
                    start = stream;
                }
                (f.gst_mini_object_unref)(event);
            }
        }
        let duration = if duration == CLOCK_TIME_NONE { 2 * SECOND } else { duration };
        let mut map = MapInfo {
            memory: std::ptr::null_mut(),
            flags: 0,
            data: std::ptr::null_mut(),
            size: 0,
            maxsize: 0,
            user_data: [std::ptr::null_mut(); 4],
            reserved: [std::ptr::null_mut(); 4],
        };
        // SAFETY: the buffer mapped for reading, copied, unmapped.
        let text = unsafe {
            if (f.gst_buffer_map)(buffer, &mut map, MAP_READ) == 0 {
                return;
            }
            let bytes = std::slice::from_raw_parts(map.data, map.size).to_vec();
            (f.gst_buffer_unmap)(buffer, &mut map);
            plain_text(&String::from_utf8_lossy(&bytes))
        };
        if text.is_empty() {
            return;
        }
        let cue = Cue { start_ms: ms_down(start), end_ms: ms_down(start + duration), text };
        let mut s = lock(&self.state);
        let known = s.cues.iter().any(|c| c.start_ms == cue.start_ms && c.text == cue.text);
        // (kept with none chosen too: GStreamer's default selection reads them, and once chosen they show at once)
        if !known {
            media_log(|| format!("cue {}..{} {:?}", cue.start_ms, cue.end_ms, cue.text));
            s.cues.push(cue);
        }
    }
}

impl Shared {
    // ---- Silences (the audio streaming thread) ----

    /// A buffer entering the audio filter's queue, given to the skipper at its media time.
    fn watch_silence(&self, pad: Ptr, buffer: *mut Buffer) {
        let f = self.f();
        let (channels, rate) = *self.skip_format.lock().unwrap_or_else(|e| e.into_inner());
        if buffer.is_null() || channels == 0 {
            return;
        }
        // SAFETY: the probe's buffer, its timestamp read; the pad's sticky segment (a new reference, released)
        // converting it to the media's time.
        let start = unsafe {
            let pts = (*buffer).pts;
            if pts == CLOCK_TIME_NONE {
                return;
            }
            let mut start = pts;
            let event = (f.gst_pad_get_sticky_event)(pad, EVENT_SEGMENT, 0);
            if !event.is_null() {
                let mut segment: Ptr = std::ptr::null_mut();
                (f.gst_event_parse_segment)(event, &mut segment);
                let mut stream: u64 = 0;
                if !segment.is_null() && (f.gst_segment_to_stream_time_full)(segment, FORMAT_TIME, pts, &mut stream) > 0
                {
                    start = stream;
                }
                (f.gst_mini_object_unref)(event);
            }
            start
        };
        // SAFETY: the probe's buffer, alive while the probe runs, only read.
        if let Some(mut mapped) = unsafe { MappedFloats::new(f, buffer, MAP_READ) } {
            self.skipper.feed_f32((start / 1000) as i64, rate, channels, mapped.samples());
        }
    }

    /// Jumps over the silence playback is in, if any is worth it (the bus thread's tick): a seek of the engine's own,
    /// exact and not reported (the position simply moves on).
    fn skip_silence(&self) {
        if !self.skipper.is_enabled() {
            return;
        }
        {
            let s = lock(&self.state);
            if !s.ready || s.errored || s.live || s.seeking || !s.want_playing || s.ended {
                return;
            }
        }
        if self.current_state() != STATE_PLAYING {
            return;
        }
        let Some(target) = self.skipper.jump_from(self.query_position()) else { return };
        {
            let mut s = lock(&self.state);
            if s.seeking {
                return;
            }
            media_log(|| format!("silence skipped to {target} ms"));
            self.issue_seek_flags_locked(&mut s, target, SEEK_FLUSH | SEEK_ACCURATE);
        }
        self.flush_outbox();
    }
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
        crate::system::log(&format!("kompoz: media: {}", what()));
    }
}

// ---- Frames for the GPU (stage 17 V7) ----

/// `GstMemory` (gstreamer's ABI: stable within 1.x): what is read of it — where its bytes start in what it was
/// allocated from (a dmabuf's offset).
#[repr(C)]
struct Memory {
    mini: MiniObject,
    allocator: Ptr,
    parent: Ptr,
    maxsize: usize,
    align: usize,
    offset: usize,
    size: usize,
}

/// `GstVideoMeta` (gst-plugins-base's ABI): a video buffer's planes, where they are in it and their rows' strides.
#[repr(C)]
struct VideoMeta {
    meta_flags: c_uint,
    meta_info: Ptr,
    buffer: Ptr,
    flags: c_uint,
    format: c_uint,
    id: c_int,
    width: c_uint,
    height: c_uint,
    n_planes: c_uint,
    offset: [usize; 4],
    stride: [c_int; 4],
}

/// `GstVideoColorimetry`.
#[repr(C)]
#[derive(Default)]
struct Colorimetry {
    range: c_int,
    matrix: c_int,
    transfer: c_int,
    primaries: c_int,
}

/// `GstVideoMasteringDisplayInfo`: chromaticities in 0.00002 steps, luminances in 0.0001 cd/m².
#[repr(C)]
#[derive(Default)]
struct MasteringDisplayInfo {
    primaries: [[u16; 2]; 3],
    white_point: [u16; 2],
    max_luminance: u32,
    min_luminance: u32,
}

/// `GstVideoContentLightLevel`, cd/m².
#[repr(C)]
#[derive(Default)]
struct ContentLightLevel {
    max_content_light_level: u16,
    max_frame_average_light_level: u16,
}

/// GStreamer's raw video formats the GPU takes as they are (the app sink's caps after the dmabufs'): YCbCr 4:2:0
/// in two or three planes at 8 to 16 bits, (stage 18) 4:2:2 and 4:4:4 in three at 8, 10 and 12 bits, planar G'B'R'
/// (as 4:4:4 of the identity matrix, full range), grey at 8, 10 and 16 bits, and RGB. Others are converted by
/// `videoconvert` into one of these (on the CPU: the decoders that give them are software ones). KompozR's own
/// decoders' 4:4:0 and 12-bit grey come as Y444 and GRAY16_LE, their meta saying their layout.
const GPU_FORMATS: &[(&str, VideoPixelFormat)] = &[
    ("NV12", VideoPixelFormat::Nv12),
    ("P010_10LE", VideoPixelFormat::P010),
    ("P012_LE", VideoPixelFormat::P012),
    ("P016_LE", VideoPixelFormat::P016),
    ("I420", VideoPixelFormat::I420),
    ("YV12", VideoPixelFormat::I420),
    ("I420_10LE", VideoPixelFormat::I010),
    ("I420_12LE", VideoPixelFormat::I012),
    ("Y42B", VideoPixelFormat::I422),
    ("I422_10LE", VideoPixelFormat::I210),
    ("I422_12LE", VideoPixelFormat::I212),
    ("Y444", VideoPixelFormat::I444),
    ("Y444_10LE", VideoPixelFormat::I410),
    ("Y444_12LE", VideoPixelFormat::I412),
    ("GBR", VideoPixelFormat::I444),
    ("GBR_10LE", VideoPixelFormat::I410),
    ("GBR_12LE", VideoPixelFormat::I412),
    ("GRAY8", VideoPixelFormat::Gray8),
    ("GRAY10_LE16", VideoPixelFormat::Gray10),
    ("GRAY16_LE", VideoPixelFormat::Gray16),
    ("BGRA", VideoPixelFormat::Bgra8),
    ("RGBA", VideoPixelFormat::Rgba8),
];

/// The app sink's caps: the dmabufs the renderer's GPU imports — where the VA-API decoders are on that GPU (a buffer
/// of another GPU's isn't read where it is: some drivers can't read it at all) —, then frames in memory in
/// [`GPU_FORMATS`].
fn frame_caps(f: &Functions) -> CString {
    let imports = kompoz_graphics::video::video_imports();
    let mut caps = String::new();
    if !imports.dmabuf_formats.is_empty()
        && imports.drm_render_node.is_some()
        && va_render_node(f) == imports.drm_render_node
    {
        let formats: Vec<String> = imports
            .dmabuf_formats
            .iter()
            .map(|&(code, modifier)| {
                let name: String = code.to_le_bytes().iter().map(|&b| b as char).collect();
                format!("{name}:0x{modifier:016x}")
            })
            .collect();
        caps.push_str(&format!(
            "video/x-raw(memory:DMABuf), format=(string)DMA_DRM, drm-format=(string){{ {} }}; ",
            formats.join(", ")
        ));
    }
    let names: Vec<&str> = GPU_FORMATS.iter().map(|(n, _)| *n).collect();
    caps.push_str(&format!("video/x-raw, format=(string){{ {} }}", names.join(", ")));
    media_log(|| format!("video caps: {caps}"));
    CString::new(caps).unwrap_or_default()
}

/// The DRM render node (major, minor) of the VA-API decoders playbin3 picks (the default VA device's: its elements
/// rank above other devices'), if GStreamer has them.
fn va_render_node(f: &Functions) -> Option<(i64, i64)> {
    static NODE: OnceLock<Option<(i64, i64)>> = OnceLock::new();
    *NODE.get_or_init(|| {
        for name in [c"vah264dec", c"vah265dec", c"vavp9dec", c"vaav1dec"] {
            // SAFETY: an element made by name (floating: sunk, then unreferenced), its string property read and
            // freed.
            let path = unsafe {
                let element = (f.gst_element_factory_make)(name.as_ptr(), std::ptr::null());
                if element.is_null() {
                    continue;
                }
                (f.gst_object_ref_sink)(element);
                let mut path: *mut c_char = std::ptr::null_mut();
                if has_property(f, element, c"device-path") {
                    (f.g_object_get)(element, c"device-path".as_ptr(), &mut path, std::ptr::null::<c_char>());
                }
                (f.gst_object_unref)(element);
                take_string(f, path)
            };
            let Some(path) = path else { continue };
            use std::os::unix::fs::MetadataExt;
            let rdev = std::fs::metadata(&path).ok()?.rdev();
            // (glibc's gnu_dev_major / gnu_dev_minor.)
            let major = ((rdev >> 8) & 0xfff) | ((rdev >> 32) & !0xfff);
            let minor = (rdev & 0xff) | ((rdev >> 12) & !0xff);
            return Some((major as i64, minor as i64));
        }
        None
    })
}

/// A dmabuf format said as GStreamer's `drm-format` (`NV12:0x0100000000000002`, or `NV12` for linear): its fourcc,
/// modifier and pixel format.
fn parse_drm_format(s: &str) -> Option<(u32, u64, VideoPixelFormat)> {
    let (name, modifier) = s.split_once(':').unwrap_or((s, "0x0"));
    let bytes = name.as_bytes();
    if bytes.len() != 4 {
        return None;
    }
    let code = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let modifier = u64::from_str_radix(modifier.trim_start_matches("0x"), 16).ok()?;
    let format = [
        VideoPixelFormat::Nv12,
        VideoPixelFormat::P010,
        VideoPixelFormat::P012,
        VideoPixelFormat::P016,
        VideoPixelFormat::I420,
        VideoPixelFormat::Bgra8,
        VideoPixelFormat::Rgba8,
        VideoPixelFormat::Rgb10a2,
    ]
    .into_iter()
    .find(|&f| drm::fits(code, f))?;
    Some((code, modifier, format))
}

/// GStreamer's chroma site (`chroma-site` in caps: `mpeg2`, `jpeg`, `cosited`, `v-cosited`, `h-cosited`, or flags
/// joined with `+`) as a siting.
fn chroma_siting(site: Option<&str>) -> Option<ChromaSiting> {
    let site = site?;
    let has = |flag: &str| site.split('+').any(|s| s == flag);
    Some(match site {
        "jpeg" => ChromaSiting::CENTER,
        "mpeg2" => ChromaSiting::LEFT,
        "cosited" | "dv" => ChromaSiting::TOP_LEFT,
        _ => ChromaSiting { horizontal_center: !has("h-cosited"), vertical_top: has("v-cosited") },
    })
}

/// What says how a frame's values are colors, from its caps (GStreamer's colorimetry as H.273's code points, the
/// chroma site, the HDR static metadata), the picture `height` for what the stream leaves unsaid.
///
/// # Safety
/// `caps` is a live `GstCaps`, `st` its first structure.
unsafe fn caps_color(f: &Functions, caps: Ptr, st: Ptr, height: i32) -> VideoColor {
    // SAFETY: the caller's caps and structure; strings borrowed from the structure, structs written by GStreamer.
    unsafe {
        let mut color = VideoColor::from_h273(2, 2, 2, false, height);
        let colorimetry = (f.gst_structure_get_string)(st, c"colorimetry".as_ptr());
        let mut c = Colorimetry::default();
        if !colorimetry.is_null() && (f.gst_video_colorimetry_from_string)(&mut c, colorimetry) != 0 {
            let primaries = (f.gst_video_color_primaries_to_iso)(c.primaries) as u8;
            let transfer = (f.gst_video_transfer_function_to_iso)(c.transfer) as u8;
            let matrix = (f.gst_video_color_matrix_to_iso)(c.matrix) as u8;
            // (GST_VIDEO_COLOR_RANGE_0_255 = 1.)
            color = VideoColor::from_h273(primaries, transfer, matrix, c.range == 1, height);
        }
        let site = (f.gst_structure_get_string)(st, c"chroma-site".as_ptr());
        let site = (!site.is_null()).then(|| CStr::from_ptr(site).to_str().unwrap_or_default());
        if let Some(siting) = chroma_siting(site) {
            color.chroma_siting = siting;
        }
        let mut mastering = MasteringDisplayInfo::default();
        let mut light = ContentLightLevel::default();
        let has_mastering = (f.gst_video_mastering_display_info_from_caps)(&mut mastering, caps) != 0;
        let has_light = (f.gst_video_content_light_level_from_caps)(&mut light, caps) != 0;
        if has_mastering || has_light {
            let xy = |v: [u16; 2]| (v[0] as f32 * 0.00002, v[1] as f32 * 0.00002);
            color.hdr = Some(HdrMetadata {
                // (GStreamer keeps them as the stream does: red, green, blue.)
                red: xy(mastering.primaries[0]),
                green: xy(mastering.primaries[1]),
                blue: xy(mastering.primaries[2]),
                white: xy(mastering.white_point),
                max_mastering_luminance: mastering.max_luminance as f32 * 0.0001,
                min_mastering_luminance: mastering.min_luminance as f32 * 0.0001,
                max_content_light_level: light.max_content_light_level as f32,
                max_frame_average_light_level: light.max_frame_average_light_level as f32,
            });
        }
        color
    }
}

/// A buffer held for a frame: referenced while the frame lives (given back to its pool — the decoder's — when it is
/// dropped), and mapped for reading when its planes are in memory.
struct HeldBuffer {
    f: &'static Functions,
    buffer: *mut Buffer,
    map: Option<MapInfo>,
}

// SAFETY: a GstBuffer reference (GStreamer's mini objects are refcounted atomically: let go of from any thread) and
// its read-only mapping, nothing of it written.
unsafe impl Send for HeldBuffer {}
// SAFETY: as above: read only.
unsafe impl Sync for HeldBuffer {}

impl AsRef<[u8]> for HeldBuffer {
    fn as_ref(&self) -> &[u8] {
        match &self.map {
            // SAFETY: the mapping's `size` bytes, readable while it is mapped (until drop).
            Some(map) => unsafe { std::slice::from_raw_parts(map.data, map.size) },
            None => &[],
        }
    }
}

impl Drop for HeldBuffer {
    fn drop(&mut self) {
        // SAFETY: mapped and referenced by `hold`, unmapped and let go of once.
        unsafe {
            if let Some(map) = &mut self.map {
                (self.f.gst_buffer_unmap)(self.buffer, map);
            }
            (self.f.gst_mini_object_unref)(self.buffer as Ptr);
        }
    }
}

impl HeldBuffer {
    /// `buffer` referenced (and mapped for reading if `map`); none if it can't be mapped.
    ///
    /// # Safety
    /// `buffer` is a live `GstBuffer`.
    unsafe fn hold(f: &'static Functions, buffer: *mut Buffer, map: bool) -> Option<HeldBuffer> {
        // SAFETY: the caller's buffer, referenced here (let go of by drop).
        unsafe {
            (f.gst_mini_object_ref)(buffer as Ptr);
            let mut held = HeldBuffer { f, buffer, map: None };
            if map {
                let mut info = MapInfo {
                    memory: std::ptr::null_mut(),
                    flags: 0,
                    data: std::ptr::null_mut(),
                    size: 0,
                    maxsize: 0,
                    user_data: [std::ptr::null_mut(); 4],
                    reserved: [std::ptr::null_mut(); 4],
                };
                if (f.gst_buffer_map)(buffer, &mut info, MAP_READ) == 0 {
                    return None; // (dropped: let go of)
                }
                held.map = Some(info);
            }
            Some(held)
        }
    }
}

/// GStreamer's default layout of a frame in memory without a video meta (gst_video_info_set_format's: rows padded
/// to 4 bytes, planes one after the other): each plane's offset and stride.
fn default_planes(format: VideoPixelFormat, width: i32, height: i32) -> Vec<PlaneLayout> {
    let up4 = |n: usize| n.div_ceil(4) * 4;
    let (w, h) = (width as usize, height as usize);
    let s = format.sample_bytes();
    let (sx, sy) = format.chroma_shift();
    // (4:2:0's planes start after rows rounded up to even, and 4:2:2's of 10 and 12 bits: their chroma rows too)
    let deep_422 = matches!(format, VideoPixelFormat::I210 | VideoPixelFormat::I212);
    let rows = if sy == 1 || deep_422 { h.div_ceil(2) * 2 } else { h };
    let chroma_rows = if deep_422 { rows } else { h.div_ceil(1 << sy) };
    match format.planes() {
        2 => {
            let stride = up4(w * s);
            vec![PlaneLayout { offset: 0, stride }, PlaneLayout { offset: stride * rows, stride }]
        }
        3 => {
            let y = up4(w * s);
            let c = up4(w.div_ceil(1 << sx) * s);
            let first = y * rows;
            vec![
                PlaneLayout { offset: 0, stride: y },
                PlaneLayout { offset: first, stride: c },
                PlaneLayout { offset: first + c * chroma_rows, stride: c },
            ]
        }
        _ if format.is_ycbcr() => vec![PlaneLayout { offset: 0, stride: up4(w * s) }],
        _ => vec![PlaneLayout { offset: 0, stride: w * s }],
    }
}

/// (stage 18) waylandsink's `rotate-method` (`GstVideoOrientationMethod`) turning a picture as [`orientation_of`]
/// says (quarter turns clockwise, mirrored left to right first) — set as the tags say rather than `auto`: waylandsink
/// let the tag's turn go at a seek's flush (a looping video's first frame after each wrap shown on its side).
fn rotate_method((turns, mirrored): (i32, bool)) -> c_int {
    match (turns.rem_euclid(4), mirrored) {
        (0, false) => 0, // identity
        (1, false) => 1, // 90r
        (2, false) => 2, // 180
        (3, false) => 3, // 90l
        (0, true) => 4,  // horiz
        (1, true) => 7,  // ur-ll: mirrored, then a quarter clockwise
        (2, true) => 5,  // vert
        _ => 6,          // ul-lr: mirrored, then three quarters
    }
}

/// How a stream's `image-orientation` tag turns its picture: quarter turns clockwise, and mirrored (left to right,
/// before turning).
fn orientation_of(tag: &str) -> (i32, bool) {
    match tag {
        "rotate-90" => (1, false),
        "rotate-180" => (2, false),
        "rotate-270" => (3, false),
        "flip-rotate-0" => (0, true),
        "flip-rotate-90" => (1, true),
        "flip-rotate-180" => (2, true),
        "flip-rotate-270" => (3, true),
        _ => (0, false),
    }
}

impl Shared {
    /// The frame a sample holds, for the GPU: its dmabuf where the decoder gave one (imported by the renderer where
    /// it is), else its planes in memory (the buffer mapped, uploaded by the renderer); the buffer held until the
    /// renderer is done with it. `(w, h)`: the caps' size.
    fn gpu_frame(&self, buffer: *mut Buffer, caps: Ptr, w: i32, h: i32) -> Option<GpuVideoFrame> {
        let f = self.f();
        // SAFETY: the sample's buffer and caps (alive while it is), their structure, memories and meta read.
        unsafe {
            let st = (f.gst_caps_get_structure)(caps, 0);
            let format = (f.gst_structure_get_string)(st, c"format".as_ptr());
            if format.is_null() {
                return None;
            }
            let format = CStr::from_ptr(format).to_str().ok()?;
            let color = caps_color(f, caps, st, h);
            let meta = (f.gst_buffer_get_video_meta)(buffer) as *const VideoMeta;
            let (orientation, mirrored) = orientation_of(&lock(&self.state).orientation);
            let mut frame = if format == "DMA_DRM" {
                let drm_format = (f.gst_structure_get_string)(st, c"drm-format".as_ptr());
                if drm_format.is_null() || meta.is_null() {
                    return None;
                }
                let (code, modifier, pixel) = parse_drm_format(CStr::from_ptr(drm_format).to_str().ok()?)?;
                let n = ((*meta).n_planes as usize).min(4);
                let mut planes = Vec::new();
                for i in 0..n {
                    let (mut index, mut length, mut skip) = (0u32, 0u32, 0usize);
                    if (f.gst_buffer_find_memory)(buffer, (*meta).offset[i], 1, &mut index, &mut length, &mut skip) == 0
                    {
                        return None;
                    }
                    let memory = (f.gst_buffer_peek_memory)(buffer, index);
                    if memory.is_null() || (f.gst_is_dmabuf_memory)(memory) == 0 {
                        return None;
                    }
                    let fd = (f.gst_dmabuf_memory_get_fd)(memory);
                    let offset = (*(memory as *const Memory)).offset + skip;
                    planes.push(DmaBufPlane { fd, offset: offset as u64, stride: (*meta).stride[i] as u64 });
                }
                let held = HeldBuffer::hold(f, buffer, false)?;
                GpuVideoFrame::new(
                    w,
                    h,
                    pixel,
                    color,
                    VideoBuffer::DmaBuf { planes, fourcc: code, modifier },
                    Some(Box::new(move || drop(held))),
                )
            } else {
                let &(name, pixel) = GPU_FORMATS.iter().find(|(n, _)| *n == format)?;
                // (stage 18) KompozR's decoders' frames: their own colours, dynamic metadata and layout (where the
                // caps are still the ones the meta was written for)
                let ours = software_decoder::color_meta(f, buffer).filter(|m| {
                    let name = CString::new(name).unwrap_or_default();
                    m.caps_format == (f.gst_video_format_from_string)(name.as_ptr())
                });
                let pixel = ours.and_then(|m| m.layout).unwrap_or(pixel);
                let dynamic = ours.and_then(|m| m.dynamic);
                // (stage 18) planar G'B'R': 4:4:4 whose planes are G, B and R, full range
                let color = if let Some(m) = ours {
                    m.color
                } else if name.starts_with("GBR") {
                    VideoColor {
                        matrix: kompoz_media_engine::YCbCrMatrix::Identity,
                        range: kompoz_media_engine::ColorRange::Full,
                        ..color
                    }
                } else {
                    color
                };
                let mut planes = if meta.is_null() {
                    default_planes(pixel, w, h)
                } else {
                    let n = ((*meta).n_planes as usize).min(4);
                    (0..n)
                        .map(|i| PlaneLayout { offset: (*meta).offset[i], stride: (*meta).stride[i].max(0) as usize })
                        .collect()
                };
                if name == "YV12" && planes.len() == 3 {
                    planes.swap(1, 2); // (Cr before Cb)
                }
                let held = HeldBuffer::hold(f, buffer, true)?;
                let mut frame =
                    GpuVideoFrame::new(w, h, pixel, color, VideoBuffer::Planes { data: Box::new(held), planes }, None);
                if !frame.planes_fit() {
                    return None;
                }
                frame.dynamic_hdr = dynamic;
                frame
            };
            frame.quarter_turns = orientation;
            frame.mirrored = mirrored;
            let shown_w = display_width(w, pixel_aspect_ratio(f, st));
            frame.display_size = if orientation & 1 == 1 { (h, shown_w) } else { (shown_w, h) };
            Some(frame)
        }
    }
}

// ---- decodebin3's inputs ----

/// How long an input's end waits for the others to start.
const INPUTS_START: Duration = Duration::from_secs(3);

/// What came through decodebin3's inputs. An input's first buffer unblocks it and removes the inputs that ended by
/// then ("Removing EOS'd stream"), which takes a while as decoders are made: a media read to its end meanwhile (a clip
/// of some seconds) lost its video or audio inputs. Its next seeks were refused or left the sound out, and another
/// selection aborted the process (an assertion in handle_stream_switch). So an input's end waits here until all of them
/// have started.
#[derive(Default)]
struct Inputs {
    state: Mutex<InputsState>,
    changed: Condvar,
}

#[derive(Default)]
struct InputsState {
    /// Each input pad, and how far it got: 0 nothing yet, 1 its first buffer on its way in, 2 that one taken (something
    /// came after it).
    pads: Vec<(usize, u8)>,
    closed: bool,
}

impl InputsState {
    fn started(&self) -> bool {
        self.closed || self.pads.iter().all(|p| p.1 == 2)
    }
}

impl Inputs {
    fn lock(&self) -> MutexGuard<'_, InputsState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn add(&self, pad: usize) {
        let mut s = self.lock();
        s.pads.retain(|p| p.0 != pad);
        s.pads.push((pad, 0));
    }

    /// A buffer comes through `pad`: whether all inputs have started (nothing is left to watch).
    fn buffer(&self, pad: usize) -> bool {
        let mut s = self.lock();
        if let Some(p) = s.pads.iter_mut().find(|p| p.0 == pad)
            && p.1 < 2
        {
            p.1 += 1;
            self.changed.notify_all();
        }
        s.started()
    }

    /// `pad` ends: waits until every input has started (its streaming thread; for `INPUTS_START` at most).
    fn wait_to_end(&self, pad: usize) {
        let mut s = self.lock();
        if let Some(p) = s.pads.iter_mut().find(|p| p.0 == pad) {
            p.1 = 2;
            self.changed.notify_all();
        }
        let waited = self.changed.wait_timeout_while(s, INPUTS_START, |s| !s.started());
        let (mut s, timeout) = waited.unwrap_or_else(|e| e.into_inner());
        if timeout.timed_out() {
            media_log(|| "an input of the media never started".into());
            s.pads.iter_mut().for_each(|p| p.1 = 2);
            self.changed.notify_all();
        }
    }

    /// The session goes: nothing waits any more.
    fn close(&self) {
        self.lock().closed = true;
        self.changed.notify_all();
    }
}

// ---- GStreamer's callbacks (their user data a `Shared`, alive while the pipeline runs: `release` stops it first) ----

/// # Safety
/// `data` is a live `Shared`.
unsafe fn shared<'a>(data: Ptr) -> &'a Shared {
    // SAFETY: the caller's.
    unsafe { &*(data as *const Shared) }
}

unsafe extern "C" fn on_video_preroll(sink: Ptr, data: Ptr) -> c_int {
    // SAFETY: the session's (see above); the sample pulled is ours, unreferenced after.
    unsafe {
        let s = shared(data);
        let sample = (s.f().gst_app_sink_pull_preroll)(sink);
        if !sample.is_null() {
            s.present(sample);
            (s.f().gst_mini_object_unref)(sample);
        }
    }
    FLOW_OK
}

/// The app sink's allocation query (appsink's `propose_allocation`, GStreamer 1.24): it takes video metas — what a
/// decoder must be told before it hands over dmabufs (their planes' offsets and strides are in the meta), and what
/// lets frames in memory keep their padded rows (no copy into packed ones).
unsafe extern "C" fn on_video_allocation(_: Ptr, query: Ptr, data: Ptr) -> Gboolean {
    // SAFETY: the query the sink is asked (writable for the duration of the callback); the session's functions.
    unsafe {
        let f = shared(data).f();
        (f.gst_query_add_allocation_meta)(query, (f.gst_video_meta_api_get_type)(), std::ptr::null_mut());
        // (stage 18) and KompozR's decoders' meta (their frames' own colours and layouts)
        if let Some(api) = software_decoder::meta_api() {
            (f.gst_query_add_allocation_meta)(query, api, std::ptr::null_mut());
        }
    }
    1
}

unsafe extern "C" fn on_video_sample(sink: Ptr, data: Ptr) -> c_int {
    // SAFETY: as above.
    unsafe {
        let s = shared(data);
        let sample = (s.f().gst_app_sink_pull_sample)(sink);
        if sample.is_null() {
            return FLOW_FLUSHING;
        }
        s.present(sample);
        (s.f().gst_mini_object_unref)(sample);
    }
    FLOW_OK
}

unsafe extern "C" fn on_video_event(_: Ptr, info: *mut ProbeInfo, data: Ptr) -> c_uint {
    // SAFETY: an event probe's info: its data an event, its type read.
    unsafe {
        let event = (*info).data;
        if event.is_null() {
            return PROBE_OK;
        }
        let s = shared(data);
        match (*(event as *const Event)).r#type {
            EVENT_FLUSH_STOP => s.seek_flushed.store(true, Ordering::Release),
            // The stream's orientation (what `videoflip video-direction=auto` read): the renderer turns the frames.
            EVENT_TAG => {
                let mut tags: Ptr = std::ptr::null_mut();
                (s.f().gst_event_parse_tag)(event, &mut tags);
                let mut value: *mut c_char = std::ptr::null_mut();
                if !tags.is_null()
                    && (s.f().gst_tag_list_get_string)(tags, c"image-orientation".as_ptr(), &mut value) != 0
                    && let Some(orientation) = take_string(s.f(), value)
                {
                    lock(&s.state).orientation = orientation;
                }
            }
            _ => {}
        }
        // A stream's tags: its bitrate (an adaptive stream's variant's, from its container), in order with the frames:
        // what tells which of two variants of one size the frames after it are of.
        if !event.is_null() && (*(event as *const Event)).r#type == EVENT_TAG {
            let sh = shared(data);
            let f = sh.f();
            let mut tags: Ptr = std::ptr::null_mut();
            (f.gst_event_parse_tag)(event, &mut tags);
            let mut bitrate: c_uint = 0;
            if !tags.is_null() && (f.gst_tag_list_get_uint)(tags, c"bitrate".as_ptr(), &mut bitrate) != 0 && bitrate > 0
            {
                sh.tagged_bitrate.store(u64::from(bitrate), Ordering::Release);
            }
        }
    }
    PROBE_OK
}

/// (stage 17 V7) A frame reached the native layer's sink (the first of each sink said).
unsafe extern "C" fn on_native_frame(_pad: Ptr, _info: *mut ProbeInfo, data: Ptr) -> c_uint {
    // SAFETY: the session's shared state, alive while its pipeline runs (it stops first).
    let s = unsafe { shared(data) };
    if s.native_frames.fetch_add(1, Ordering::AcqRel) == 0 {
        media_log(|| "the first frame reached the native layer's sink".into());
        s.stretch_native();
    }
    PROBE_OK
}

unsafe extern "C" fn on_text(pad: Ptr, info: *mut ProbeInfo, data: Ptr) -> c_uint {
    // SAFETY: a buffer probe's info: its data a buffer.
    unsafe { shared(data).store_cue(pad, (*info).data as *mut Buffer) };
    PROBE_OK
}

/// The variant (of `(width, height, bitrate, compared bitrate)`s) shown at `shown` whose bitrate is nearest the
/// stream's tagged `bitrate` (the container's own: near the manifest's, rarely equal), so that two variants of one
/// size are told apart; the one of that size alone without tags; none when no variant is that size.
fn variant_of_bitrate(variants: &[(i32, i32, u64, u64)], shown: (i32, i32), bitrate: u64) -> Option<usize> {
    let candidates = (0..variants.len()).filter(|&i| (variants[i].0, variants[i].1) == shown);
    if bitrate == 0 {
        let mut c = candidates;
        return c.next().filter(|_| c.next().is_none());
    }
    candidates.min_by_key(|&i| variants[i].2.abs_diff(bitrate).min(variants[i].3.abs_diff(bitrate)))
}

/// How many times as wide as high a video caps structure's pixels are shown (its `pixel-aspect-ratio`, which
/// `videoconvert` passes on: an anamorphic stream's frames are handed as stored; 1 where it has none).
///
/// # Safety
/// `st` is a live `GstStructure`.
unsafe fn pixel_aspect_ratio(f: &Functions, st: Ptr) -> f32 {
    let (mut n, mut d) = (0, 0);
    // SAFETY: the caller's structure, a fraction field read.
    let read = unsafe { (f.gst_structure_get_fraction)(st, c"pixel-aspect-ratio".as_ptr(), &mut n, &mut d) } != 0;
    if read && n > 0 && d > 0 { n as f32 / d as f32 } else { 1.0 }
}

/// The channels and rate of audio `caps` (none: not audio).
///
/// # Safety
/// `caps` is a live `GstCaps`.
unsafe fn audio_format(f: &Functions, caps: Ptr) -> Option<(usize, u32)> {
    // SAFETY: the caller's caps, their first structure read.
    unsafe {
        if caps.is_null() || (f.gst_caps_get_size)(caps) == 0 {
            return None;
        }
        let st = (f.gst_caps_get_structure)(caps, 0);
        let (mut channels, mut rate) = (0, 0);
        ((f.gst_structure_get_int)(st, c"channels".as_ptr(), &mut channels) != 0
            && (f.gst_structure_get_int)(st, c"rate".as_ptr(), &mut rate) != 0
            && channels > 0
            && rate > 0)
            .then_some((channels as usize, rate as u32))
    }
}

/// The caps an event carries when it is a CAPS event.
///
/// # Safety
/// `event` is a live `GstEvent`.
unsafe fn event_audio_format(f: &Functions, event: Ptr) -> Option<(usize, u32)> {
    // SAFETY: the caller's event; its caps belong to it.
    unsafe {
        if event.is_null() || (*(event as *const Event)).r#type != EVENT_CAPS {
            return None;
        }
        let mut caps: Ptr = std::ptr::null_mut();
        (f.gst_event_parse_caps)(event, &mut caps);
        audio_format(f, caps)
    }
}

/// A buffer's memory mapped for reading (and writing with `MAP_WRITE`), as floats; unmapped on drop.
struct MappedFloats {
    f: &'static Functions,
    buffer: *mut Buffer,
    map: MapInfo,
}

impl MappedFloats {
    /// # Safety
    /// `buffer` is a live buffer (writable when `flags` has `MAP_WRITE`) outliving the mapping.
    unsafe fn new(f: &'static Functions, buffer: *mut Buffer, flags: c_uint) -> Option<MappedFloats> {
        let mut map = MapInfo {
            memory: std::ptr::null_mut(),
            flags: 0,
            data: std::ptr::null_mut(),
            size: 0,
            maxsize: 0,
            user_data: [std::ptr::null_mut(); 4],
            reserved: [std::ptr::null_mut(); 4],
        };
        // SAFETY: the caller's buffer.
        if buffer.is_null() || unsafe { (f.gst_buffer_map)(buffer, &mut map, flags) } == 0 {
            return None;
        }
        let mapped = MappedFloats { f, buffer, map };
        // (GStreamer's memory is allocated aligned; a buffer that isn't, or an empty one, is left alone)
        (!mapped.map.data.is_null()
            && mapped.map.size >= 4
            && (mapped.map.data as usize).is_multiple_of(align_of::<f32>()))
        .then_some(mapped)
    }

    fn samples(&mut self) -> &mut [f32] {
        // SAFETY: mapped memory of `size` bytes, f32-aligned (checked), ours while mapped; written only when mapped
        // for writing (the caller's flags).
        unsafe { std::slice::from_raw_parts_mut(self.map.data as *mut f32, self.map.size / 4) }
    }
}

impl Drop for MappedFloats {
    fn drop(&mut self) {
        // SAFETY: mapped in `new`.
        unsafe { (self.f.gst_buffer_unmap)(self.buffer, &mut self.map) };
    }
}

/// The audio as it enters the filter's queue (decoded, floats): its silences seen, ahead of what is heard.
unsafe extern "C" fn on_audio_ahead(pad: Ptr, info: *mut ProbeInfo, data: Ptr) -> c_uint {
    // SAFETY: the session's; a probe's info, its data a buffer or an event as its type says.
    unsafe {
        let s = shared(data);
        let f = s.f();
        let (kind, object) = ((*info).r#type, (*info).data);
        if kind & PROBE_BUFFER != 0 {
            if s.skipper.is_enabled() {
                s.watch_silence(pad, object as *mut Buffer);
            }
        } else if let Some(format) = event_audio_format(f, object) {
            *s.skip_format.lock().unwrap_or_else(|e| e.into_inner()) = format;
        } else if !object.is_null() && (*(object as *const Event)).r#type == EVENT_FLUSH_STOP {
            s.skipper.discontinuity();
        }
    }
    PROBE_OK
}

/// The audio as it leaves the time stretcher: the loudness and the equalizer applied, its level measured.
unsafe extern "C" fn on_audio_effects(_: Ptr, info: *mut ProbeInfo, data: Ptr) -> c_uint {
    // SAFETY: the session's; a probe's info, its data a buffer or an event as its type says; a buffer made writable
    // (a copy when shared) replaces the probe's, which the probe hands on.
    unsafe {
        let s = shared(data);
        let f = s.f();
        let (kind, object) = ((*info).r#type, (*info).data);
        let mut processor = s.effects_processor.lock().unwrap_or_else(|e| e.into_inner());
        if kind & PROBE_BUFFER != 0 {
            if processor.is_active() && !object.is_null() {
                let buffer = (f.gst_mini_object_make_writable)(object) as *mut Buffer;
                (*info).data = buffer as Ptr;
                if let Some(mut mapped) = MappedFloats::new(f, buffer, MAP_READ | MAP_WRITE) {
                    processor.process_f32(mapped.samples());
                }
            }
        } else if let Some((channels, rate)) = event_audio_format(f, object) {
            processor.set_format(channels, rate);
        } else if !object.is_null() && (*(object as *const Event)).r#type == EVENT_FLUSH_STOP {
            processor.reset();
        }
    }
    PROBE_OK
}

/// Puts the time stretcher in (pitch kept at rates other than 1) or takes it out (the sink resamples), from an idle
/// probe so no buffer is in flight.
unsafe extern "C" fn relink_pitch(_: Ptr, _: *mut ProbeInfo, data: Ptr) -> c_uint {
    // SAFETY: the session's; the elements are its audio bin's, linked and unlinked while idle.
    unsafe {
        let s = shared(data);
        let f = s.f();
        let want = lock(&s.state).preserves_pitch;
        let mut parts = s.tempo.lock().unwrap_or_else(|e| e.into_inner());
        let (input, tempo, output) = (parts.0 as Ptr, parts.1 as Ptr, parts.2 as Ptr);
        if want && tempo.is_null() {
            let t = (f.gst_element_factory_make)(c"scaletempo".as_ptr(), std::ptr::null());
            if !t.is_null() {
                (f.gst_bin_add)(s.audio_bin, t);
                (f.gst_element_unlink)(input, output);
                (f.gst_element_link)(input, t);
                (f.gst_element_link)(t, output);
                (f.gst_element_sync_state_with_parent)(t);
                parts.1 = t as usize;
            }
        } else if !want && !tempo.is_null() {
            (f.gst_element_unlink)(input, tempo);
            (f.gst_element_unlink)(tempo, output);
            (f.gst_element_link)(input, output);
            (f.gst_element_set_state)(tempo, STATE_NULL);
            (f.gst_bin_remove)(s.audio_bin, tempo);
            parts.1 = 0;
        }
    }
    PROBE_REMOVE
}

/// Each element made in the pipeline: an adaptive demuxer kept, its bitrate range pinned when a variant was chosen
/// before it was made. (Its HTTP requests keep the retries GStreamer gives them, 3 at once, as ExoPlayer retries its
/// loads: with none, one request failing once — a connection dropped, a 5xx — ended playback with "Couldn't download
/// fragments"; a segment that is missing still fails it, after them.)
unsafe extern "C" fn on_element_added(_: Ptr, _: Ptr, element: Ptr, data: Ptr) {
    // SAFETY: the session's; the element is alive while the signal runs (and the demuxer as long as the pipeline).
    unsafe {
        let sh = shared(data);
        let f = sh.f();
        let name = factory_name(f, element);
        let adaptive = name.ends_with("demux2") || matches!(name.as_str(), "hlsdemux" | "dashdemux" | "mssdemux");
        if adaptive && has_property(f, element, c"max-bitrate") {
            let mut s = lock(&sh.state);
            s.demux = element as usize;
            if s.variant_choice >= 0 {
                sh.apply_variant_locked(&mut s, -1);
            }
        }
        watch_decoders(f, element, data);
    }
}

/// Watches the inputs of `element` (see [`Inputs`]), or of those in it, if it is a decodebin3: bins come with what they
/// made already in them, which no signal tells.
///
/// # Safety
/// A live element; `data` the session's.
unsafe fn watch_decoders(f: &Functions, element: Ptr, data: Ptr) {
    // SAFETY: the caller's; a bin is a child proxy of its elements, each got with a reference of ours.
    unsafe {
        match factory_name(f, element).as_str() {
            "decodebin3" => {
                let added: unsafe extern "C" fn(Ptr, Ptr, Ptr) = on_decoder_pad_added;
                let (signal, added) = (c"pad-added".as_ptr(), added as *const c_void);
                (f.g_signal_connect_data)(element, signal, added, data, std::ptr::null_mut(), 0);
            }
            "playbin3" | "uridecodebin3" => {
                for i in 0..(f.gst_child_proxy_get_children_count)(element) {
                    let child = (f.gst_child_proxy_get_child_by_index)(element, i);
                    if !child.is_null() {
                        watch_decoders(f, child, data);
                        (f.gst_object_unref)(child);
                    }
                }
            }
            _ => {}
        }
    }
}

/// A pad of decodebin3: an input's is watched (see [`Inputs`]).
unsafe extern "C" fn on_decoder_pad_added(_: Ptr, pad: Ptr, data: Ptr) {
    // SAFETY: the session's; the pad is alive while the signal runs, its probe as long as it.
    unsafe {
        let sh = shared(data);
        if (sh.f().gst_pad_get_direction)(pad) != PAD_SINK {
            return;
        }
        sh.inputs.add(pad as usize);
        (sh.f().gst_pad_add_probe)(
            pad,
            PROBE_BUFFER | PROBE_BUFFER_LIST | PROBE_EVENT_DOWNSTREAM,
            on_decoder_input,
            data,
            std::ptr::null_mut(),
        );
    }
}

unsafe extern "C" fn on_decoder_input(pad: Ptr, info: *mut ProbeInfo, data: Ptr) -> c_uint {
    // SAFETY: a probe's info: its data a buffer (or a list) or an event, as its type says; the event's type read.
    unsafe {
        let inputs = &shared(data).inputs;
        if (*info).r#type & PROBE_EVENT_DOWNSTREAM == 0 {
            return if inputs.buffer(pad as usize) { PROBE_REMOVE } else { PROBE_OK };
        }
        let event = (*info).data as *const Event;
        if !event.is_null() && (*event).r#type == EVENT_EOS {
            inputs.wait_to_end(pad as usize);
        }
    }
    PROBE_OK
}

/// The source element as playbin3 makes it: the item's headers on its HTTP requests.
unsafe extern "C" fn on_source_setup(_: Ptr, source: Ptr, data: Ptr) {
    // SAFETY: the session's; the source is alive while the signal runs; the structure made is freed after the
    // property (which copies it) is set.
    unsafe {
        let s = shared(data);
        let f = s.f();
        if s.headers.is_empty() {
            return;
        }
        let user_agent = s.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("user-agent")).map(|(_, v)| v);
        if let Some(agent) = user_agent.and_then(|a| CString::new(a.as_str()).ok())
            && has_property(f, source, c"user-agent")
        {
            (f.g_object_set)(source, c"user-agent".as_ptr(), agent.as_ptr(), std::ptr::null::<c_char>());
        }
        if has_property(f, source, c"extra-headers") {
            let structure = (f.gst_structure_new_empty)(c"extra-headers".as_ptr());
            for (k, v) in s.headers.iter().filter(|(k, _)| !k.eq_ignore_ascii_case("user-agent")) {
                let (Ok(k), Ok(v)) = (CString::new(k.as_str()), CString::new(v.as_str())) else { continue };
                (f.gst_structure_set)(structure, k.as_ptr(), G_TYPE_STRING, v.as_ptr(), std::ptr::null::<c_char>());
            }
            (f.g_object_set)(source, c"extra-headers".as_ptr(), structure, std::ptr::null::<c_char>());
            (f.gst_structure_free)(structure);
        }
    }
}

// ---- The session ----

/// One opened source: its pipeline and its bus thread.
struct GstSession {
    shared: Arc<Shared>,
    bus_thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl GstSession {
    fn with_state(&self, change: impl FnOnce(&Shared, &mut State)) {
        {
            let mut s = lock(&self.shared.state);
            change(&self.shared, &mut s);
        }
        self.shared.flush_outbox();
    }
}

/// (stage 17 V7) A native layer's sink: waylandsink drawing into subsurfaces of the layer's surface (or an X video
/// sink into its window), the layer's size (points: its render rectangle's).
struct NativeSink {
    sink: Ptr,
    display: usize,
    surface: usize,
    width: i32,
    height: i32,
}

/// (stage 18) How a native layer's sink shows a picture stored turned (its `image-orientation` tag) upright.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum NativeTurn {
    /// It doesn't: a waylandsink older than 1.24 (no `rotate-method`) made while the stream was upright — made again
    /// with a videoflip once a turn is tagged.
    #[default]
    None,
    /// A `videoflip video-direction=auto` in front of the crop turns it (the turned picture cut; a copy on the CPU).
    Flip,
    /// waylandsink itself after the crop (`rotate-method` as the tags say: the buffer's transform, the compositor
    /// turning it as it composites — no copy): the stored picture cut.
    Sink,
}

/// (stage 18) `GstVideoCropMeta`: a `GstMeta` (its flags, its info), then the part of the frame kept.
#[repr(C)]
struct VideoCropMeta {
    flags: c_uint,
    info: Ptr,
    x: c_uint,
    y: c_uint,
    width: c_uint,
    height: c_uint,
}

/// (stage 18) The stored size of what reaches `element`'s sink pad: `caps`' (a caps event's on its way), else the
/// pad's current caps'; none before they are known.
///
/// # Safety
/// `element` is a live element with a "sink" pad; `caps` null or live caps.
unsafe fn stored_size(f: &Functions, element: Ptr, caps: Ptr) -> Option<(i32, i32)> {
    // SAFETY: as the function's.
    unsafe { pad_size(f, element, caps) }.map(|(w, h, _)| (w, h))
}

/// (stage 18) The size as shown (its pixels' aspect ratio applied; not turned) of what reaches `element`'s sink pad:
/// as [`stored_size`].
///
/// # Safety
/// As [`stored_size`]'s.
unsafe fn shown_size(f: &Functions, element: Ptr, caps: Ptr) -> Option<(i32, i32)> {
    // SAFETY: as the function's.
    unsafe { pad_size(f, element, caps) }.map(|(w, h, par)| (display_width(w, par), h))
}

/// The stored size and the pixels' aspect ratio of what reaches `element`'s sink pad: as [`stored_size`].
///
/// # Safety
/// As [`stored_size`]'s.
unsafe fn pad_size(f: &Functions, element: Ptr, caps: Ptr) -> Option<(i32, i32, f32)> {
    // SAFETY: as the function's; the pad's caps (ours) and the pad let go of.
    unsafe {
        let (caps, owned) = if caps.is_null() {
            let pad = (f.gst_element_get_static_pad)(element, c"sink".as_ptr());
            if pad.is_null() {
                return None;
            }
            let current = (f.gst_pad_get_current_caps)(pad);
            (f.gst_object_unref)(pad);
            (current, true)
        } else {
            (caps, false)
        };
        if caps.is_null() {
            return None;
        }
        let (mut w, mut h, mut par) = (0, 0, 1.0);
        if (f.gst_caps_get_size)(caps) > 0 {
            let st = (f.gst_caps_get_structure)(caps, 0);
            (f.gst_structure_get_int)(st, c"width".as_ptr(), &mut w);
            (f.gst_structure_get_int)(st, c"height".as_ptr(), &mut h);
            par = pixel_aspect_ratio(f, st);
        }
        if owned {
            (f.gst_mini_object_unref)(caps);
        }
        (w > 0 && h > 0).then_some((w, h, par))
    }
}

/// (stage 18) An event on its way to a native layer's sink: the stream's tags and its flushes as the app sink's
/// ([`on_video_event`]), and its picture as they and its caps say now ([`Shared::native_changed`]).
unsafe extern "C" fn on_native_event(pad: Ptr, info: *mut ProbeInfo, data: Ptr) -> c_uint {
    // SAFETY: as on_video_event's; a caps event's caps parsed (borrowed).
    unsafe {
        on_video_event(pad, info, data);
        let event = (*info).data;
        if event.is_null() {
            return PROBE_OK;
        }
        let s = shared(data);
        match (*(event as *const Event)).r#type {
            EVENT_TAG => s.native_changed(std::ptr::null_mut()),
            EVENT_CAPS => {
                let mut caps: Ptr = std::ptr::null_mut();
                (s.f().gst_event_parse_caps)(event, &mut caps);
                if !caps.is_null() {
                    s.native_changed(caps);
                }
            }
            _ => {}
        }
    }
    PROBE_OK
}

/// (stage 18) A caps event reaching a Wayland layer's videocrop: its cut worked out for the new stored size before
/// it takes them.
unsafe extern "C" fn on_crop_caps(_: Ptr, info: *mut ProbeInfo, data: Ptr) -> c_uint {
    // SAFETY: an event probe's info: its data an event, its type read, its caps parsed (borrowed); the session's
    // shared state, alive while its pipeline runs.
    unsafe {
        let event = (*info).data;
        if event.is_null() || (*(event as *const Event)).r#type != EVENT_CAPS {
            return PROBE_OK;
        }
        let s = shared(data);
        let mut caps: Ptr = std::ptr::null_mut();
        (s.f().gst_event_parse_caps)(event, &mut caps);
        if !caps.is_null() {
            s.apply_crop(caps);
        }
    }
    PROBE_OK
}

/// (stage 18) A caps event reaching a Wayland layer's identity ("own", after videoconvert): frames in memory (a
/// software decoder's, converted) kept out of waylandsink's own buffers — its allocation dropped there, so videoconvert
/// writes into buffers of its own and waylandsink copies them into its shared memory — while a decoder's dmabufs pass
/// with its allocation as before. waylandsink 1.28 hands out buffers whose rows are padded (480 px of BGRx 2048 bytes
/// apart, not 1920: dmabufs of `/dev/udmabuf`) and, where the compositor doesn't take them as dmabufs (KWin on
/// NVIDIA), shows them as shared memory with the unpadded rows: every row sheared. Its copy has the rows it says.
unsafe extern "C" fn on_own_caps(pad: Ptr, info: *mut ProbeInfo, data: Ptr) -> c_uint {
    // SAFETY: an event probe's info: its data an event, its type read, its caps parsed (borrowed); the functions'
    // table (`data`, static); the pad's parent the identity (a reference of ours, let go of).
    unsafe {
        let event = (*info).data;
        if event.is_null() || (*(event as *const Event)).r#type != EVENT_CAPS {
            return PROBE_OK;
        }
        let f = &*(data as *const Functions);
        let mut caps: Ptr = std::ptr::null_mut();
        (f.gst_event_parse_caps)(event, &mut caps);
        if caps.is_null() {
            return PROBE_OK;
        }
        let in_memory = !take_string(f, (f.gst_caps_to_string)(caps)).unwrap_or_default().contains("memory:DMABuf");
        let own = (f.gst_object_get_parent)(pad);
        if !own.is_null() {
            (f.g_object_set)(own, c"drop-allocation".as_ptr(), in_memory as c_int, std::ptr::null::<c_char>());
            (f.gst_object_unref)(own);
        }
        media_log(|| {
            if in_memory {
                "the native layer's frames in memory: copied into waylandsink's".into()
            } else {
                "the native layer's frames are dmabufs: waylandsink's allocation".into()
            }
        });
    }
    PROBE_OK
}

/// (stage 18) What a Wayland native layer's videocrop cuts: the element (borrowed from the native sink's bin, alive
/// while it is; 0: none), the part of the picture the layer's surface shows, and what it cuts now (stored px); and
/// of every native sink, the sink (its bin: borrowed, alive while it is; 0: none) and how it turns the picture —
/// what the streaming threads read (never the `native` lock, held while the sink is swapped: they stop then).
#[derive(Default)]
struct NativeCrop {
    element: usize,
    part: PicturePart,
    cut: (i32, i32, i32, i32),
    sink: usize,
    turn: NativeTurn,
    /// The sink's video overlay (waylandsink, an X sink: borrowed from its bin) and the rectangle it fills (points).
    overlay: usize,
    rect: (i32, i32),
    /// The `rotate-method` given to waylandsink where it turns the picture ([`rotate_method`]).
    rotation: c_int,
}

impl Shared {
    /// (stage 17 V7) An X video sink (xvimagesink, else ximagesink behind a converter and a scaler) for the layer's
    /// window, its picture filling `width` × `height` px (stage 18: stretched — the layer is the picture's shape, its
    /// content scale applied; X cuts the window to its parent), behind a videoflip turning a picture stored turned
    /// upright (X sinks copy the frames anyway; a passthrough for an upright one); the bin and how it turns, none
    /// without either sink. ximagesink doesn't scale: it asks for its window's size in square pixels, which the
    /// scaler gives with `add-borders=false` — its default keeps the picture's shape inside that size, black bars
    /// around it (FillBounds letterboxed on Xvfb: a 440 × 330 layer showed the 16:9 picture 440 × 248, 41 px down).
    fn x_sink(&self, window: u64, width: i32, height: i32) -> Option<(Ptr, NativeTurn)> {
        let f = self.f();
        for (description, turn) in [
            (c"videoconvert ! videoflip video-direction=auto ! videoconvert ! xvimagesink name=x", NativeTurn::Flip),
            (
                c"videoconvert ! videoflip video-direction=auto ! videoconvert ! videoscale add-borders=false ! \
                  ximagesink name=x",
                NativeTurn::Flip,
            ),
            // (without videoflip: upright as stored)
            (c"videoconvert ! xvimagesink name=x", NativeTurn::None),
            (c"videoconvert ! videoscale add-borders=false ! ximagesink name=x", NativeTurn::None),
        ] {
            // SAFETY: a bin made from a description and its sink found (references ours); the window is the
            // layer's (alive while it is), the rectangle its size.
            unsafe {
                let bin = parse_bin(f, description);
                if bin.is_null() {
                    continue;
                }
                (f.gst_object_ref_sink)(bin);
                let sink = (f.gst_bin_get_by_name)(bin, c"x".as_ptr());
                if sink.is_null() {
                    (f.gst_object_unref)(bin);
                    continue;
                }
                // (a sink that can't open — xvimagesink where the server has no XVideo, as XWayland — the next)
                if (f.gst_element_set_state)(bin, STATE_READY) == STATE_CHANGE_FAILURE {
                    (f.gst_element_set_state)(bin, STATE_NULL);
                    (f.gst_object_unref)(sink);
                    (f.gst_object_unref)(bin);
                    continue;
                }
                (f.gst_element_set_state)(bin, STATE_NULL);
                // (ximagesink's: the window's size asked of the scaler, the shape not kept)
                (f.g_object_set)(sink, c"force-aspect-ratio".as_ptr(), 0 as c_int, std::ptr::null::<c_char>());
                (f.gst_video_overlay_set_window_handle)(sink, window as usize);
                (f.gst_video_overlay_set_render_rectangle)(sink, 0, 0, width.max(1), height.max(1));
                (f.gst_object_unref)(sink);
                return Some((bin, turn));
            }
        }
        None
    }

    /// The X sink's overlay inside its bin (a borrowed reference: the bin holds it).
    fn overlay_of(&self, sink: Ptr) -> Ptr {
        let f = self.f();
        // SAFETY: the sink is a bin of ours (an X sink's, named "x"), or waylandsink itself.
        unsafe {
            let inner = (f.gst_bin_get_by_name)(sink, c"x".as_ptr());
            if inner.is_null() {
                return sink;
            }
            (f.gst_object_unref)(inner);
            inner
        }
    }

    /// A waylandsink for the layer's surface (`display`'s), its picture filling `width` × `height` points (stage 18:
    /// stretched — the layer is the picture's shape, cut to the part that shows), behind a videocrop (named "crop":
    /// what the layer doesn't show cut away, with a crop meta waylandsink shows through its viewport — no copy); the
    /// bin, its videocrop (borrowed; 0 without videocrop) and how it turns a picture stored turned upright
    /// ([`NativeTurn`]: waylandsink itself since 1.24; before, a videoflip in front where the stream is known to be
    /// turned), none without waylandsink.
    fn wayland_sink(
        &self,
        display: usize,
        surface: usize,
        width: i32,
        height: i32,
    ) -> Option<(Ptr, usize, NativeTurn)> {
        let f = self.f();
        let turned = orientation_of(&lock(&self.state).orientation) != (0, false);
        // (A waylandsink that can't turn, the stream turned: turned before it's cut, and the frames copied.)
        let flipped = || {
            let flip = [
                c"videoconvert ! videoflip video-direction=auto ! identity name=own ! videocrop name=crop ! waylandsink name=x",
                c"videoconvert ! videoflip video-direction=auto ! identity name=own ! waylandsink name=x",
            ];
            media_log(|| "waylandsink can't turn the picture: turned by videoflip".into());
            flip.iter()
                .find_map(|d| self.wayland_sink_in(d, display, surface, width, height))
                .map(|(bin, crop, _)| (bin, crop, NativeTurn::Flip))
        };
        let turn_of = |rotates: bool| if rotates { NativeTurn::Sink } else { NativeTurn::None };
        // (The decoder's buffers straight to the compositor where it takes dmabufs — videoconvert passes them through
        // untouched (its caps take any memory: DMA_DRM ones too, which it can't convert, so it doesn't), and converts
        // a software decoder's frames in memory into a format waylandsink takes (shared memory: no YCbCr there); where
        // the compositor takes only shared memory — Weston's pixman renderer — every frame converted. The frames in
        // memory don't go into waylandsink's own buffers: the identity, "own", keeps its allocation from them —
        // [`on_own_caps`] — and it copies them into its own instead.)
        let direct = [
            c"videoconvert ! identity name=own ! videocrop name=crop ! waylandsink name=x",
            c"videoconvert ! identity name=own ! waylandsink name=x",
            c"videocrop name=crop ! waylandsink name=x",
            c"waylandsink name=x",
        ];
        let (bin, crop, rotates) =
            direct.iter().find_map(|d| self.wayland_sink_in(d, display, surface, width, height))?;
        if !rotates && turned {
            // SAFETY: our reference to the bin tried, let go of.
            unsafe { (f.gst_object_unref)(bin) };
            return flipped();
        }
        let sink = self.overlay_of(bin);
        // SAFETY: the sink opened (READY: the display's formats known) and its pad's caps asked, then closed again.
        let dmabufs = unsafe {
            (f.gst_element_set_state)(sink, STATE_READY);
            let pad = (f.gst_element_get_static_pad)(sink, c"sink".as_ptr());
            let caps =
                if pad.is_null() { std::ptr::null_mut() } else { (f.gst_pad_query_caps)(pad, std::ptr::null_mut()) };
            let text = if caps.is_null() { std::ptr::null_mut() } else { (f.gst_caps_to_string)(caps) };
            let taken =
                if text.is_null() { String::new() } else { CStr::from_ptr(text).to_string_lossy().into_owned() };
            media_log(|| format!("waylandsink takes {taken}"));
            // (its DMABuf structure is there whatever the display takes: its formats are what tell)
            let dmabufs = taken.split(';').filter(|part| part.contains("memory:DMABuf")).any(|part| {
                part.split_once("drm-format=").is_some_and(|(_, formats)| {
                    formats.split([',', ' ', '{', '}']).any(|f| f.contains(':') && f.len() > 4)
                })
            });
            if !text.is_null() {
                (f.g_free)(text.cast());
            }
            if !caps.is_null() {
                (f.gst_mini_object_unref)(caps);
            }
            if !pad.is_null() {
                (f.gst_object_unref)(pad);
            }
            (f.gst_element_set_state)(sink, STATE_NULL);
            dmabufs
        };
        if dmabufs {
            return Some((bin, crop, turn_of(rotates)));
        }
        media_log(|| "the compositor takes no dmabufs: the native layer's frames converted into shared memory".into());
        // SAFETY: our reference to the bin tried, let go of.
        unsafe { (f.gst_object_unref)(bin) };
        let converted = [
            c"videoconvert ! identity name=own ! videocrop name=crop ! waylandsink name=x",
            c"videoconvert ! identity name=own ! waylandsink name=x",
        ];
        converted
            .iter()
            .find_map(|d| self.wayland_sink_in(d, display, surface, width, height))
            .map(|(bin, crop, rotates)| (bin, crop, turn_of(rotates)))
    }

    /// A bin made from `description`, its waylandsink (named "x") given the display and the surface; the bin, its
    /// videocrop (named "crop", borrowed; 0: none) and whether waylandsink turns the picture as its orientation tag
    /// says (`rotate-method`: GStreamer 1.24 or later).
    fn wayland_sink_in(
        &self,
        description: &CStr,
        display: usize,
        surface: usize,
        width: i32,
        height: i32,
    ) -> Option<(Ptr, usize, bool)> {
        let f = self.f();
        // SAFETY: an element made and set up before it is linked: the display's context (GStreamer 1.24's name and
        // field, and the older one's) shared with it (libwayland's display, alive while the window is), the
        // layer's surface its parent, its rectangle.
        unsafe {
            let made = parse_bin(f, description);
            if made.is_null() {
                return None;
            }
            (f.gst_object_ref_sink)(made);
            let sink = (f.gst_bin_get_by_name)(made, c"x".as_ptr());
            if sink.is_null() {
                (f.gst_object_unref)(made);
                return None;
            }
            let own = (f.gst_bin_get_by_name)(made, c"own".as_ptr());
            if !own.is_null() {
                let pad = (f.gst_element_get_static_pad)(own, c"sink".as_ptr());
                if !pad.is_null() {
                    let data = f as *const Functions as Ptr;
                    (f.gst_pad_add_probe)(pad, PROBE_EVENT_DOWNSTREAM, on_own_caps, data, std::ptr::null_mut());
                    (f.gst_object_unref)(pad);
                }
                (f.gst_object_unref)(own);
            }
            let crop = (f.gst_bin_get_by_name)(made, c"crop".as_ptr());
            if !crop.is_null() {
                (f.gst_object_unref)(crop);
            }
            // (stretched to the rectangle: the layer is the picture's shape; older waylandsinks always stretch)
            if has_property(f, sink, c"force-aspect-ratio") {
                (f.g_object_set)(sink, c"force-aspect-ratio".as_ptr(), 0 as c_int, std::ptr::null::<c_char>());
            }
            // (stage 18: turned as the stream's tag says — the buffer's transform, the compositor turning it; the
            // turn known so far, the tags' as they come: `NativeCrop::rotation`)
            let rotates = has_property(f, sink, c"rotate-method");
            if rotates {
                let method = rotate_method(orientation_of(&lock(&self.state).orientation));
                (f.g_object_set)(sink, c"rotate-method".as_ptr(), method, std::ptr::null::<c_char>());
            }
            const G_TYPE_POINTER: GType = 17 << 2;
            for (kind, field) in
                [(c"GstWlDisplayHandleContextType", c"display"), (c"GstWaylandDisplayHandleContextType", c"handle")]
            {
                let context = (f.gst_context_new)(kind.as_ptr(), 1);
                let structure = (f.gst_context_writable_structure)(context);
                (f.gst_structure_set)(
                    structure,
                    field.as_ptr(),
                    G_TYPE_POINTER,
                    display as Ptr,
                    std::ptr::null::<c_char>(),
                );
                (f.gst_element_set_context)(sink, context);
                (f.gst_mini_object_unref)(context);
            }
            (f.gst_video_overlay_set_window_handle)(sink, surface);
            (f.gst_video_overlay_set_render_rectangle)(sink, 0, 0, width.max(1), height.max(1));
            (f.gst_object_unref)(sink);
            Some((made, crop as usize, rotates))
        }
    }

    /// (stage 18) The cut the Wayland layer's part asks for given to its videocrop (in the stored pixels of its
    /// input: `caps`', a caps event's on its way, else its sink pad's); true when it changed. Nothing before the
    /// input's caps are known (their event gives it then). The part is one of the picture as shown, turned as its
    /// orientation tag says: where waylandsink turns it after the cut, the part of the stored picture it is.
    fn apply_crop(&self, caps: Ptr) -> bool {
        let f = self.f();
        // (read before the crop's lock: the state's is never taken inside it)
        let (turns, mirrored) = orientation_of(&lock(&self.state).orientation);
        let mut c = self.native_crop.lock().unwrap_or_else(|e| e.into_inner());
        if c.element == 0 {
            return false;
        }
        let element = c.element as Ptr;
        // SAFETY: the videocrop (alive: as below) and the caller's caps.
        let Some((w, h)) = (unsafe { stored_size(f, element, caps) }) else { return false };
        let cut =
            if c.turn == NativeTurn::Sink { c.part.cut_of_turned(w, h, turns, mirrored) } else { c.part.cut_of(w, h) };
        if cut == c.cut {
            return false;
        }
        c.cut = cut;
        media_log(|| format!("native layer cut {cut:?} of {w}x{h}"));
        // SAFETY: videocrop's integer properties (the element alive while the sink's bin is: `element` cleared before
        // the bin goes).
        unsafe {
            (f.g_object_set)(
                element,
                c"left".as_ptr(),
                cut.0 as c_int,
                c"top".as_ptr(),
                cut.1 as c_int,
                c"right".as_ptr(),
                cut.2 as c_int,
                c"bottom".as_ptr(),
                cut.3 as c_int,
                std::ptr::null::<c_char>(),
            );
        }
        true
    }

    /// (stage 18) The frame waylandsink shows now cut as the crop says now (shown again by the caller): no frame
    /// comes while paused, and its crop meta (videocrop's, which the sink's viewport shows) is what the sink shows
    /// again. Its meta set in place: the sink holds the buffer until the next frame, nothing else reads it. False
    /// where it has none (videocrop cut nothing then, or copied what it kept): [`reshow_paused`](Self::reshow_paused).
    fn recrop_shown(&self, sink: Ptr) -> bool {
        let f = self.f();
        let c = self.native_crop.lock().unwrap_or_else(|e| e.into_inner());
        if c.element == 0 {
            return true;
        }
        // SAFETY: the sink's last sample (a reference of ours, let go of), its buffer's crop meta (a
        // GstVideoCropMeta: a GstMeta then x, y, width, height) written.
        unsafe {
            let Some((w, h)) = stored_size(f, c.element as Ptr, std::ptr::null_mut()) else { return true };
            let mut sample: Ptr = std::ptr::null_mut();
            (f.g_object_get)(sink, c"last-sample".as_ptr(), &mut sample, std::ptr::null::<c_char>());
            if sample.is_null() {
                return true;
            }
            let buffer = (f.gst_sample_get_buffer)(sample);
            let meta = if buffer.is_null() {
                std::ptr::null_mut()
            } else {
                (f.gst_buffer_get_meta)(buffer, (f.gst_video_crop_meta_api_get_type)())
            };
            let found = !meta.is_null();
            if found {
                let (l, t, r, b) = c.cut;
                let meta = &mut *(meta as *mut VideoCropMeta);
                meta.x = l.max(0) as c_uint;
                meta.y = t.max(0) as c_uint;
                meta.width = (w - l - r).max(1) as c_uint;
                meta.height = (h - t - b).max(1) as c_uint;
            }
            (f.gst_mini_object_unref)(sample);
            found
        }
    }

    /// (stage 18) Paused, the frame at the position decoded again (an unreported seek: bursts wait for the one in
    /// flight) so that it comes through the crop as it is now; nothing while playing (the next frame does) or
    /// seeking (the frame it lands on does).
    fn reshow_paused(&self) {
        let at = self.query_position();
        let mut s = lock(&self.state);
        if s.ready && !s.errored && !s.live && !s.seeking && !s.want_playing && at >= 0 {
            s.report_seek = false;
            self.issue_seek_locked(&mut s, at);
        }
        drop(s);
        self.flush_outbox();
    }

    /// (stage 17 V7) The video shown in a native layer's surface (`want`: its display — 0: an X11 window —, surface,
    /// size and the part of the picture it shows), or by the app sink again (none); the sink made again for the same
    /// surface when `remake` (a turn tagged its sink can't show). False where no sink can show it.
    fn show_native(&self, want: Option<(usize, usize, i32, i32, PicturePart)>, remake: bool) -> bool {
        if self.video_bin.is_null() {
            return false;
        }
        let f = self.f();
        let mut native = self.native.lock().unwrap_or_else(|e| e.into_inner());
        match (want, native.as_mut()) {
            (Some((d, s, w, h, part)), Some(n)) if n.display == d && n.surface == s && !remake => {
                (n.width, n.height) = (w, h);
                {
                    let mut c = self.native_crop.lock().unwrap_or_else(|e| e.into_inner());
                    (c.part, c.rect) = (part, (w, h));
                }
                let overlay = self.overlay_of(n.sink);
                // (paused, the frame shown cut again — in place where it can be, else decoded again)
                let recut = self.apply_crop(std::ptr::null_mut()) && !self.recrop_shown(overlay);
                // SAFETY: the sink's rectangle (points of its parent surface) changed, the picture drawn again.
                unsafe {
                    (f.gst_video_overlay_set_render_rectangle)(overlay, 0, 0, w.max(1), h.max(1));
                    (f.gst_video_overlay_expose)(overlay);
                }
                drop(native);
                if recut {
                    self.reshow_paused();
                }
                return true;
            }
            (None, None) => return true,
            _ => {}
        }
        let next = match want {
            Some((d, s, w, h, part)) => {
                let made = if d == 0 {
                    self.x_sink(s as u64, w, h).map(|(bin, turn)| (bin, 0, turn))
                } else {
                    self.wayland_sink(d, s, w, h)
                };
                match made {
                    Some((sink, crop, turn)) => {
                        media_log(|| format!("native layer's sink turns a turned picture: {turn:?}"));
                        let n = NativeSink { sink, display: d, surface: s, width: w, height: h };
                        let overlay = self.overlay_of(sink) as usize;
                        let (cut, sink, rect) = ((0, 0, 0, 0), sink as usize, (w, h));
                        let rotation = rotate_method(orientation_of(&lock(&self.state).orientation));
                        Some((n, NativeCrop { element: crop, part, cut, sink, turn, overlay, rect, rotation }))
                    }
                    None => {
                        media_log(|| {
                            "no video sink for the native layer (waylandsink, xvimagesink, ximagesink)".into()
                        });
                        return false;
                    }
                }
            }
            None => None,
        };
        let data = self as *const Shared as Ptr;
        if let Some((n, c)) = &next {
            self.native_frames.store(0, Ordering::Release);
            // SAFETY: the new sink's (or its bin's) pad, a buffer probe and an event probe (stage 18: the stream's
            // tags, its caps) with the session's shared state (the pipeline stops before it goes); its videocrop's
            // sink pad, an event probe the same.
            unsafe {
                let pad = (f.gst_element_get_static_pad)(n.sink, c"sink".as_ptr());
                if !pad.is_null() {
                    (f.gst_pad_add_probe)(pad, PROBE_BUFFER, on_native_frame, data, std::ptr::null_mut());
                    (f.gst_pad_add_probe)(
                        pad,
                        PROBE_EVENT_DOWNSTREAM | PROBE_EVENT_FLUSH,
                        on_native_event,
                        data,
                        std::ptr::null_mut(),
                    );
                    (f.gst_object_unref)(pad);
                }
                let pad = if c.element == 0 {
                    std::ptr::null_mut()
                } else {
                    (f.gst_element_get_static_pad)(c.element as Ptr, c"sink".as_ptr())
                };
                if !pad.is_null() {
                    (f.gst_pad_add_probe)(pad, PROBE_EVENT_DOWNSTREAM, on_crop_caps, data, std::ptr::null_mut());
                    (f.gst_object_unref)(pad);
                }
            }
        }
        // (the old sink's videocrop forgotten before it goes; the new one's cut once its input's caps are known)
        let (next, crop) = match next {
            Some((n, c)) => (Some(n), c),
            None => (None, NativeCrop::default()),
        };
        *self.native_crop.lock().unwrap_or_else(|e| e.into_inner()) = crop;
        self.swap_video_sink(next.as_ref().map_or(self.video_bin, |n| n.sink));
        if let Some(old) = std::mem::replace(&mut *native, next) {
            // SAFETY: the old sink's reference, out of the pipeline now.
            unsafe { (f.gst_object_unref)(old.sink) };
        }
        true
    }

    /// (stage 18) The native sink's picture stretched to its rectangle once its window is there (its first frame):
    /// waylandsink takes `force-aspect-ratio` only into a window it has — the layer's surface's is made as the first
    /// caps come, after the property was set, and kept the shape (FillBounds letterboxed: a 440 × 360 layer showed
    /// 440 × 247) — so it is set again then, the rectangle given again (the picture laid out again).
    fn stretch_native(&self) {
        let f = self.f();
        let c = self.native_crop.lock().unwrap_or_else(|e| e.into_inner());
        if c.overlay == 0 {
            return;
        }
        let (overlay, (w, h)) = (c.overlay as Ptr, c.rect);
        // SAFETY: the sink (alive while the crop names it) and its overlay's rectangle.
        unsafe {
            if has_property(f, overlay, c"force-aspect-ratio") {
                (f.g_object_set)(overlay, c"force-aspect-ratio".as_ptr(), 0 as c_int, std::ptr::null::<c_char>());
            }
            (f.gst_video_overlay_set_render_rectangle)(overlay, 0, 0, w.max(1), h.max(1));
        }
        media_log(|| format!("the native layer's picture stretched to {w}x{h}"));
    }

    /// (stage 18) The native layer's sink (its bin), a reference of the caller's; null: none.
    fn native_sink_ref(&self) -> Ptr {
        let c = self.native_crop.lock().unwrap_or_else(|e| e.into_inner());
        if c.sink == 0 {
            return std::ptr::null_mut();
        }
        // SAFETY: the sink is alive while the crop names it (its reference is let go of only after the crop no
        // longer does), referenced under the crop's lock.
        unsafe { (self.f().gst_object_ref)(c.sink as Ptr) }
    }

    /// (stage 18) The native layer's sink made again for its surface where a turn is tagged that it can't show (an
    /// older waylandsink made while the stream was upright): a videoflip in front of it then. On the bus thread.
    fn remake_native_to_turn(&self) {
        let turned = orientation_of(&lock(&self.state).orientation) != (0, false);
        let (turn, part) = {
            let c = self.native_crop.lock().unwrap_or_else(|e| e.into_inner());
            (c.turn, c.part)
        };
        if !turned || turn != NativeTurn::None {
            return;
        }
        let want = {
            let native = self.native.lock().unwrap_or_else(|e| e.into_inner());
            native.as_ref().map(|n| (n.display, n.surface, n.width, n.height, part))
        };
        if want.is_some_and(|w| w.0 != 0) {
            media_log(|| "a turn tagged: the native layer's sink made again to show it".into());
            self.show_native(want, true);
        }
    }

    /// (stage 18) The native layer's picture as the stream's tags or caps say now (`caps`: a caps event's on its way
    /// to the sink, else its pad's): cut again for its turn, and its size as shown reported when it changed once the
    /// media is ready (the app sink's frames, which report it otherwise, don't come while a native layer shows
    /// them). On a streaming thread.
    fn native_changed(&self, caps: Ptr) {
        let (turns, mirrored) = orientation_of(&lock(&self.state).orientation);
        let turn = {
            let mut c = self.native_crop.lock().unwrap_or_else(|e| e.into_inner());
            let method = rotate_method((turns, mirrored));
            if c.turn == NativeTurn::Sink && c.overlay != 0 && c.rotation != method {
                c.rotation = method;
                // SAFETY: waylandsink (alive while the crop names it), its enum property.
                unsafe {
                    let overlay = c.overlay as Ptr;
                    (self.f().g_object_set)(overlay, c"rotate-method".as_ptr(), method, std::ptr::null::<c_char>());
                }
            }
            c.turn
        };
        let sink = self.native_sink_ref();
        if sink.is_null() {
            return;
        }
        if turn == NativeTurn::None && (turns != 0 || mirrored) {
            self.post_application(c"kompoz-native-turn");
        }
        self.apply_crop(std::ptr::null_mut());
        // SAFETY: the sink's bin (our reference, let go of) and the caller's caps.
        let size = unsafe {
            let size = shown_size(self.f(), sink, caps);
            (self.f().gst_object_unref)(sink);
            size
        };
        let Some((w, h)) = size else { return };
        let (w, h) = if turns & 1 == 1 { (h, w) } else { (w, h) };
        let resized = {
            let mut s = lock(&self.state);
            let resized = s.ready && (w != s.reported_width || h != s.reported_height);
            if resized {
                s.reported_width = w;
                s.reported_height = h;
            }
            resized
        };
        if resized {
            self.display_width.store(w, Ordering::Relaxed);
            self.display_height.store(h, Ordering::Relaxed);
            self.report(|l| l.on_video_size(w, h));
            self.post_application(c"kompoz-tracks");
        }
    }

    /// playbin3's video sink replaced (`sink`): the pipeline taken down to READY and back (a sink can't change while
    /// it runs), the position the media was at sought again once it is ready, playing again if it was.
    fn swap_video_sink(&self, sink: Ptr) {
        let f = self.f();
        let position = if lock(&self.state).ready { self.query_position() } else { -1 };
        // SAFETY: the pipeline's state set (READY: synchronous) and its video sink replaced while it isn't running.
        unsafe {
            (f.gst_element_set_state)(self.pipeline, STATE_READY);
            (f.g_object_set)(self.pipeline, c"video-sink".as_ptr(), sink, std::ptr::null::<c_char>());
        }
        if position >= 0 {
            let mut s = lock(&self.state);
            // (the preroll's ASYNC_DONE taken as a seek's flush having landed: the position sought then)
            s.seeking = true;
            s.report_seek = false;
            s.seek_seqnum = 0;
            s.pending_seek = position;
            self.seek_flushed.store(true, Ordering::Release);
        }
        self.set_state(STATE_PAUSED);
        media_log(|| format!("video sink swapped at {position} ms"));
    }
}

impl PlaybackSession for GstSession {
    /// (stage 17 V7) A Wayland native layer: the video in waylandsink's subsurfaces of the layer's surface (the
    /// decoder's buffers shown by the compositor), an X11 one's in its window by an X video sink, filling the layer
    /// (stage 18: stretched — the layer is the picture's shape; a Wayland layer cut to the part that shows, the rest
    /// of the picture cut away by its videocrop; a picture stored turned shown upright, [`NativeTurn`]); none: the
    /// app sink's frames again. The sink swapped while the media is open re-prerolls it at its position.
    fn set_native_surface(&self, surface: Option<kompoz_media_engine::NativeVideoSurface>) -> bool {
        use kompoz_media_engine::NativeVideoSurface;
        let want = match surface {
            Some(NativeVideoSurface::Wayland { display, surface, width, height, part }) => {
                Some((display, surface, width, height, part))
            }
            // (X11: no display shared, the window's XID its surface; the window is all of the picture, X cutting it)
            Some(NativeVideoSurface::X11 { window, width, height }) => {
                Some((0, window as usize, width, height, PicturePart::whole(width, height)))
            }
            None => None,
            Some(_) => return false,
        };
        media_log(|| format!("native surface {surface:?}"));
        self.shared.show_native(want, false)
    }

    fn play(&self) {
        let go = {
            let mut s = lock(&self.shared.state);
            s.want_playing = true;
            s.ready && !s.errored && !s.buffering_paused
        };
        if go {
            self.shared.set_state(STATE_PLAYING);
        }
        // A selection made while paused goes now.
        self.with_state(|sh, s| {
            if s.selection_deferred {
                sh.send_selection_locked(s);
            }
        });
    }

    fn pause(&self) {
        let go = {
            let mut s = lock(&self.shared.state);
            s.want_playing = false;
            s.buffering_paused = false;
            s.ready && !s.errored
        };
        if go {
            self.shared.set_state(STATE_PAUSED);
        }
    }

    fn seek_to(&self, position_ms: i64) {
        self.with_state(|sh, s| {
            if !s.ready || s.errored {
                return;
            }
            s.report_seek = true;
            if s.seeking {
                // GStreamer would take it, but answers a burst with one ASYNC_DONE for whichever it finished: only
                // the latest waits, issued once the current one landed.
                s.pending_seek = position_ms;
                s.seek_target = position_ms;
            } else {
                sh.issue_seek_locked(s, position_ms);
            }
        });
    }

    fn set_seek_mode(&self, mode: SeekMode) {
        lock(&self.shared.state).closest_sync = mode == SeekMode::CLOSEST_SYNC;
    }

    fn seeks_to_key_frames(&self) -> bool {
        true
    }

    fn set_volume(&self, volume: f32) {
        let sh = &self.shared;
        // SAFETY: the pipeline; `volume` a gdouble property.
        unsafe {
            (sh.f().g_object_set)(sh.pipeline, c"volume".as_ptr(), volume as c_double, std::ptr::null::<c_char>())
        };
    }

    fn set_rate(&self, rate: f32) {
        let rate = rate as f64;
        let sh = &self.shared;
        let at = {
            let mut s = lock(&sh.state);
            if rate <= 0.0 || rate == s.rate {
                return;
            }
            s.rate = rate;
            // A rate is a segment's: a seek to where playback is carries it (the next seek of a burst does already).
            if !s.ready || s.errored || s.live {
                return;
            }
            if s.seeking {
                if s.pending_seek < 0 {
                    s.pending_seek = s.seek_target;
                }
                return;
            }
            if s.ended { Some(s.duration_ms) } else { None }
        };
        let at = at.unwrap_or_else(|| sh.query_position());
        self.with_state(|sh, s| {
            if !s.seeking {
                sh.issue_seek_locked(s, at);
            }
        });
    }

    fn set_preserves_pitch(&self, preserves: bool) {
        let sh = &self.shared;
        let changed = {
            let mut s = lock(&sh.state);
            std::mem::replace(&mut s.preserves_pitch, preserves) != preserves
        };
        let input = sh.tempo.lock().unwrap_or_else(|e| e.into_inner()).0 as Ptr;
        if changed && !input.is_null() {
            let f = sh.f();
            // SAFETY: the converter's src pad (a new reference, released); the probe's data the session's, alive
            // while the pipeline runs.
            unsafe {
                let pad = (f.gst_element_get_static_pad)(input, c"src".as_ptr());
                (f.gst_pad_add_probe)(pad, PROBE_IDLE, relink_pitch, Arc::as_ptr(sh) as Ptr, std::ptr::null_mut());
                (f.gst_object_unref)(pad);
            }
        }
    }

    fn set_skip_silence(&self, skip: bool) {
        self.shared.skipper.set_enabled(skip);
    }

    fn skips_silence(&self) -> bool {
        !self.shared.audio_bin.is_null()
    }

    fn set_audio_effects(&self, loudness_gain_db: f32, bands: &[EqualizerBand]) {
        self.shared.effects.set(loudness_gain_db, bands);
    }

    fn output_level_db(&self) -> Option<f32> {
        self.shared.effects.level_db()
    }

    fn loops_natively(&self) -> bool {
        true
    }

    fn set_looping(&self, looping: bool) {
        lock(&self.shared.state).looping = looping;
    }

    fn select_track(&self, id: &str) {
        let Some((kind, index)) = id.split_once(':') else { return };
        let Ok(index) = index.parse::<i32>() else { return };
        let at = if kind == "v" { self.shared.variant_seek_position() } else { -1 };
        self.with_state(|sh, s| match kind {
            "v" if (0..s.variants.len() as i32).contains(&index) => {
                s.variant_choice = index;
                sh.apply_variant_locked(s, at);
            }
            "a" => {
                s.audio_choice = index;
                sh.send_selection_locked(s);
            }
            "t" => {
                // (those of the stream GStreamer plays already are its own)
                let id = sh.streams_of(s, STREAM_TYPE_TEXT).get(index as usize).map(|&t| sh.stream_id(t));
                let playing = id.is_some_and(|id| s.selected_ids.as_ref().is_some_and(|sel| sel.contains(&id)));
                if s.text_choice != index && !playing {
                    s.cues.clear();
                }
                s.text_choice = index;
                sh.send_selection_locked(s);
            }
            // (one video stream: its only variant)
            _ => {}
        });
        self.shared.post_application(c"kompoz-tracks");
    }

    fn clear_track_selection(&self, r#type: TrackType) {
        let at = if r#type == TrackType::VIDEO { self.shared.variant_seek_position() } else { -1 };
        self.with_state(|sh, s| match r#type {
            TrackType::AUDIO => {
                s.audio_choice = -1;
                sh.send_selection_locked(s);
            }
            TrackType::TEXT => {
                s.text_choice = -1;
                s.reported_cues.clear();
                sh.send_selection_locked(s);
            }
            TrackType::VIDEO => {
                if s.variant_choice >= 0 {
                    s.variant_choice = -1;
                    sh.apply_variant_locked(s, at);
                }
            }
        });
        self.shared.post_application(c"kompoz-tracks");
    }

    fn position_ms(&self) -> i64 {
        let (seeking, target) = {
            let s = lock(&self.shared.state);
            (s.seeking, s.seek_target)
        };
        if seeking { target } else { self.shared.query_position() }
    }

    fn seekable_ms(&self) -> Option<RangeInclusive<i64>> {
        let sh = &self.shared;
        let f = sh.f();
        // SAFETY: a new seeking query (released), asked of the pipeline.
        unsafe {
            let query = (f.gst_query_new_seeking)(FORMAT_TIME);
            let mut window = None;
            if (f.gst_element_query)(sh.pipeline, query) != 0 {
                let (mut format, mut seekable, mut start, mut end) = (0, 0, -1i64, -1i64);
                (f.gst_query_parse_seeking)(query, &mut format, &mut seekable, &mut start, &mut end);
                if seekable != 0 && start >= 0 && end > start {
                    window = Some(ms_down(start as u64)..=ms_down(end as u64));
                }
            }
            (f.gst_mini_object_unref)(query);
            // A live stream's seekable range stops a few target durations before its edge, yet what is loaded past
            // it plays and seeks exactly: the window runs to the loaded end (Nucleus's, as AVPlayer's).
            let (live, demux) = {
                let s = lock(&sh.state);
                (s.live, s.demux)
            };
            if let Some(w) = &window
                && live
                && demux != 0
                && has_property(f, demux as Ptr, c"current-level-time-video")
            {
                let mut level: u64 = 0;
                (f.g_object_get)(
                    demux as Ptr,
                    c"current-level-time-video".as_ptr(),
                    &mut level,
                    std::ptr::null::<c_char>(),
                );
                let loaded = sh.query_position() + ms_down(level);
                if loaded > *w.end() {
                    window = Some(*w.start()..=loaded);
                }
            }
            window
        }
    }

    fn displayed_frame_ms(&self) -> Option<i64> {
        let shown = self.shared.presented_ms.load(Ordering::Acquire);
        (shown >= 0).then_some(shown)
    }

    fn stats(&self) -> PlaybackStats {
        let sh = &self.shared;
        let f = sh.f();
        let position = sh.query_position();
        let mut ahead = 0i64;
        // SAFETY: a new buffering query (released), asked of the pipeline.
        unsafe {
            let query = (f.gst_query_new_buffering)(FORMAT_TIME);
            if (f.gst_element_query)(sh.pipeline, query) != 0 {
                let at = position * MSECOND as i64;
                for i in 0..(f.gst_query_get_n_buffering_ranges)(query) {
                    let (mut start, mut stop) = (0i64, 0i64);
                    (f.gst_query_parse_nth_buffering_range)(query, i, &mut start, &mut stop);
                    if start <= at && stop >= at {
                        ahead = ms_down(stop as u64) - position;
                    }
                }
                if ahead <= 0 {
                    let mut left = 0i64;
                    (f.gst_query_parse_buffering_range)(
                        query,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        &mut left,
                    );
                    if left > 0 {
                        ahead = left;
                    }
                }
            }
            (f.gst_mini_object_unref)(query);
        }
        let duration = lock(&sh.state).duration_ms;
        // A local file is all there: what remains of it is ahead.
        if ahead <= 0 && sh.is_file && duration > position {
            ahead = duration - position;
        }
        PlaybackStats {
            rendered_frames: sh.rendered.load(Ordering::Relaxed),
            dropped_frames: sh.dropped.load(Ordering::Relaxed),
            buffered_ahead_ms: ahead,
        }
    }

    fn video_output(&self) -> Option<VideoOutput> {
        self.shared.output.clone()
    }

    fn release(&self) {
        let sh = &self.shared;
        {
            let mut released = sh.released.lock().unwrap_or_else(|e| e.into_inner());
            if *released {
                return;
            }
            // From here on nothing is reported: a report in flight finishes first (the lock), the next see this.
            *released = true;
        }
        sh.inputs.close();
        // Stops every streaming thread (a stalled HTTP read is cancelled, not waited for).
        sh.set_state(STATE_NULL);
        sh.bus_quit.store(1, Ordering::Release);
        let thread = self.bus_thread.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(t) = thread {
            let _ = t.join();
        }
        if let Some(output) = &sh.output {
            output.clear();
        }
        media_log(|| format!("released {}", sh.uri));
    }
}

impl Drop for GstSession {
    fn drop(&mut self) {
        self.release();
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let f = self.f();
        let s = self.state.get_mut().unwrap_or_else(|e| e.into_inner());
        // SAFETY: the references the session holds, released once, after the pipeline stopped (release) and the bus
        // thread ended; the events never sent are ours too.
        unsafe {
            for event in s.outbox.drain(..) {
                (f.gst_mini_object_unref)(event as Ptr);
            }
            if s.collection != 0 {
                (f.gst_object_unref)(s.collection as Ptr);
            }
            (f.gst_element_set_state)(self.pipeline, STATE_NULL);
            if !self.video_sink.is_null() {
                (f.gst_object_unref)(self.video_sink);
            }
            if !self.video_bin.is_null() {
                (f.gst_object_unref)(self.video_bin);
            }
            if let Some(native) = self.native.get_mut().unwrap_or_else(|e| e.into_inner()).take() {
                (f.gst_object_unref)(native.sink);
            }
            if !self.audio_bin.is_null() {
                (f.gst_object_unref)(self.audio_bin);
            }
            software_decoder::forget(self.pipeline);
            (f.gst_object_unref)(self.pipeline);
        }
    }
}

/// `description` as a bin with ghost pads (none: it couldn't be made).
///
/// # Safety
/// GStreamer is initialized (`lib()` gave `f`).
unsafe fn parse_bin(f: &Functions, description: &CStr) -> Ptr {
    let mut error: *mut GError = std::ptr::null_mut();
    // SAFETY: a description parsed into a new floating bin; an error freed.
    unsafe {
        let bin = (f.gst_parse_bin_from_description)(description.as_ptr(), 1, &mut error);
        if !error.is_null() {
            (f.g_error_free)(error);
        }
        bin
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
            crate::media_color::MediaColor::default()
        } else {
            crate::media_color::MediaColor::of_uri(uri, false, |_| true)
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
        if let Some(sink) = audio_sink.and_then(|s| CString::new(s).ok()) {
            let sink = (f.gst_element_factory_make)(sink.as_ptr(), std::ptr::null());
            if !sink.is_null() {
                if has_property(f, sink, c"sync") {
                    (f.g_object_set)(sink, c"sync".as_ptr(), 1 as c_int, std::ptr::null::<c_char>());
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
            video_sink,
            video_bin: if video_bin.is_null() { video_bin } else { (f.gst_object_ref)(video_bin) },
            native: Mutex::new(None),
            native_frames: AtomicI64::new(0),
            native_crop: Mutex::new(NativeCrop::default()),
            audio_bin: if tempo_parts.0 == 0 { std::ptr::null_mut() } else { audio_bin },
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
        let bus_shared = shared.clone();
        let thread = std::thread::Builder::new().name("kompoz-media-bus".into()).spawn(move || bus_shared.bus_loop());
        let session = GstSession { shared, bus_thread: Mutex::new(thread.ok()) };
        if missing {
            // Checked first: GStreamer's message for a missing file says no more than that.
            session.shared.post_application(c"kompoz-missing");
        } else if session.shared.color.refused.is_some() {
            session.shared.post_application(c"kompoz-refused");
        } else if (f.gst_element_set_state)(pipeline, STATE_PAUSED) == STATE_CHANGE_FAILURE {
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
}

impl GstEngine {
    /// An engine whose sessions play the sound through `audio_sink` (a GStreamer element's name; none: the
    /// desktop's, `autoaudiosink`'s choice) — what a test without a sound device plays through (`fakeaudiosink`) —,
    /// without their picture when `audio_only`.
    pub fn new(audio_only: bool, audio_sink: Option<&str>) -> GstEngine {
        GstEngine { audio_only, audio_sink: audio_sink.map(str::to_string), mode: ExtensionRendererMode::ON }
    }

    /// (stage 18) Whether its sessions decode video with KompozR's decoders (AV1, VP9, VP8, Theora): where GStreamer
    /// has none for the stream (ON, the default), before GStreamer's (PREFER), or never (OFF).
    pub fn with_mode(mut self, mode: ExtensionRendererMode) -> GstEngine {
        self.mode = mode;
        self
    }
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

/// The frame of `uri` containing `position_ms`, turned as displayed (a pipeline of its own, paused there).
fn decode_frame(uri: &str, position_ms: i64, headers: &BTreeMap<String, String>) -> Option<VideoFrame> {
    let lib = lib().ok()?;
    let f = &lib.f;
    let (gst_uri, _, missing) = engine_uri(f, uri);
    if missing {
        return None;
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
        let mut sample: Ptr = std::ptr::null_mut();
        if (f.gst_element_set_state)(pipeline, STATE_PAUSED) != STATE_CHANGE_FAILURE
            && (f.gst_element_get_state)(pipeline, std::ptr::null_mut(), std::ptr::null_mut(), 10 * SECOND)
                == STATE_CHANGE_SUCCESS
        {
            if position_ms > 0 {
                (f.gst_element_seek_simple)(
                    pipeline,
                    FORMAT_TIME,
                    SEEK_FLUSH | SEEK_ACCURATE,
                    position_ms * MSECOND as i64,
                );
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

/// Linux's media engine, set as the platform starts (on the UI thread): GStreamer where it is installed (loaded when
/// the first media opens), else every open failing with an error saying it isn't; `KOMPOZ_MEDIA_AUDIO_SINK` names
/// the sink the sound goes to instead of the desktop's (`fakeaudiosink` where there is no sound device). The media
/// modules fetch their side files (subtitles) with the images' HTTP client.
pub fn install_media_engine() {
    set_media_http_client(Some(crate::image_loader::http_get));
    // (stage 17 V6a) The adaptive streams' formats (variants, events) and the downloads, fetched with libcurl.
    crate::media_streams::register_streaming_formats();
    crate::media_streams::install_desktop_downloads(std::sync::Arc::new(crate::media_streams::CurlHttp));
    let sink = std::env::var("KOMPOZ_MEDIA_AUDIO_SINK").ok().filter(|s| !s.is_empty());
    set_playback_engine_factory(Some(Rc::new(move |config: &EngineConfig| {
        if std::env::var_os("KOMPOZ_MEDIA").is_some_and(|v| v == "0") {
            return Rc::new(UnavailableEngine::new("media playback was turned off (KOMPOZ_MEDIA=0)"))
                as Rc<dyn PlaybackEngine>;
        }
        Rc::new(GstEngine::new(config.audio_only, sink.as_deref()).with_mode(config.extension_renderer_mode))
            as Rc<dyn PlaybackEngine>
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
