//! (stage 18) KompozR's video decoders (AV1, VP9, VP8, Theora: kompoz-media-engine's `software_video`) as GStreamer
//! elements of this process — `kompozav1dec`, `kompozvp9dec`, `kompozvp8dec`, `kompoztheoradec`, `GstVideoDecoder`
//! subclasses registered as GStreamer starts — so playbin3 plays a media whose decoder the machine lacks with
//! everything else as it is (the sound, the subtitles, the clock, seeks, the app sink's frames).
//!
//! Which decoder plays is the session's choice ([`ExtensionRendererMode`], Media3's): the elements rank above every
//! decoder, and one refuses to open (decodebin3 then takes the next) unless its session uses KompozR's — PREFER
//! always, ON where no other decoder of rank marginal or more takes the codec (`GST_PLUGIN_FEATURE_RANK` applied),
//! OFF never. A pipeline not a session's (a thumbnail's, a probe's) is ON.
//!
//! The frames go downstream as the decoders made them (their planes wrapped, with a video meta saying where they
//! are, given back to the decoder's pool when the buffer is freed) where downstream reads video metas, else copied
//! into a buffer of its own; the formats GStreamer has no name for (4:4:0, 12-bit grey) are turned into ones it has
//! unless downstream is KompozR's app sink.
//!
//! (stage 18) Each frame's own colours go with its buffer in a meta of KompozR's ([`ColorMeta`]): the app sink shows
//! it in them, not in what the caps' colorimetry could name (GStreamer has no YCgCo, YCgCo-R, ICtCp, ST 2085 or
//! chromaticity-derived matrices, no film primaries, no BT.1361 or xvYCC curves...), with its dynamic HDR metadata
//! (AV1's HDR10+ or Dolby Vision level 1). Where the app sink says it reads the meta (its allocation answer), 4:4:0
//! goes as Y444 caps and 12-bit grey as GRAY16_LE caps holding the planes as decoded, the meta saying their layout:

use super::*;
use crate::color::MediaColor;
use kompoz_media_engine::ExtensionRendererMode;
use kompoz_media_engine::software_video::{DecodedFrame, SoftwareVideoDecoder, StreamHints, VideoCodec};
use kompoz_media_engine::{DynamicHdr, VideoPixelFormat};

/// Above every decoder (VA-API's are primary + 1): whether one plays is decided as it opens.
const RANK: c_uint = 256 + 64;
const FLOW_OK: c_int = 0;
const FLOW_NOT_NEGOTIATED: c_int = -4;
const FLOW_ERROR: c_int = -5;
/// `GST_MEMORY_FLAG_READONLY`.
const MEMORY_READONLY: c_uint = 2;
/// `GST_STREAM_ERROR_DECODE`.
const STREAM_ERROR_DECODE: c_int = 7;
/// Coded frames in a row that fail before the stream is given up.
const MAX_ERRORS: u32 = 25;

/// One of KompozR's GStreamer video decoders: everything about it in one place, so a codec added is one entry.
struct Element {
    codec: VideoCodec,
    /// The element's name (`gst_element_factory_make`'s).
    name: &'static CStr,
    /// Its GObject type's name.
    type_name: &'static str,
    /// The codec's name in the element's long name ("KompozR <it> decoder").
    long: &'static str,
    /// Its sink pad's caps.
    caps: &'static CStr,
}

/// The elements, one per video codec KompozR decodes itself (each registered where this build decodes it).
const ELEMENTS: [Element; 4] = [
    Element {
        codec: VideoCodec::Av1,
        name: c"kompozav1dec",
        type_name: "KompozAv1Dec",
        long: "AV1",
        caps: c"video/x-av1, stream-format=(string)obu-stream, alignment=(string)tu",
    },
    Element {
        codec: VideoCodec::Vp9,
        name: c"kompozvp9dec",
        type_name: "KompozVp9Dec",
        long: "VP9",
        caps: c"video/x-vp9",
    },
    Element {
        codec: VideoCodec::Vp8,
        name: c"kompozvp8dec",
        type_name: "KompozVp8Dec",
        long: "VP8",
        caps: c"video/x-vp8",
    },
    Element {
        codec: VideoCodec::Theora,
        name: c"kompoztheoradec",
        type_name: "KompozTheoraDec",
        long: "Theora",
        caps: c"video/x-theora",
    },
];

/// The raw formats the elements give (their source pad's caps).
const SOURCE_CAPS: &CStr = c"video/x-raw, format=(string){ I420, I420_10LE, I420_12LE, Y42B, I422_10LE, I422_12LE, \
    Y444, Y444_10LE, Y444_12LE, GBR, GBR_10LE, GBR_12LE, GRAY8, GRAY10_LE16, GRAY16_LE }";

/// (stage 18) KompozR's buffer meta (`GstKompozColorMetaAPI`): a frame's colours as KompozR knows them, its dynamic
/// HDR metadata, and its planes' own layout where the caps name another (4:4:0 as Y444, 12-bit grey as GRAY16_LE).
/// Copied with its buffer, dropped by any other transform (a converter's output is in the caps' format and colours).
#[repr(C)]
pub(super) struct ColorMeta {
    /// `GstMeta`: its flags and info.
    header: [usize; 2],
    /// The caps' format (`GstVideoFormat`) the meta was written for: a frame converted since isn't its.
    pub caps_format: c_int,
    /// The planes' layout where it isn't the caps' format.
    pub layout: Option<VideoPixelFormat>,
    pub color: VideoColor,
    pub dynamic: Option<DynamicHdr>,
}

/// The meta's API type and info, once registered.
static META: OnceLock<Option<(GType, usize)>> = OnceLock::new();

/// The meta's API type, if it is registered.
pub(super) fn meta_api() -> Option<GType> {
    META.get().copied().flatten().map(|(api, _)| api)
}

/// Registers the meta (once).
fn register_meta(f: &Functions) -> Option<(GType, usize)> {
    unsafe extern "C" fn init(meta: Ptr, _: Ptr, _: Ptr) -> Gboolean {
        // SAFETY: the meta's memory (as big as ColorMeta: registered so), its payload written before it is read.
        unsafe {
            let m = meta as *mut ColorMeta;
            std::ptr::addr_of_mut!((*m).caps_format).write(0);
            std::ptr::addr_of_mut!((*m).layout).write(None);
            std::ptr::addr_of_mut!((*m).color).write(VideoColor::BT709);
            std::ptr::addr_of_mut!((*m).dynamic).write(None);
        }
        1
    }
    unsafe extern "C" fn free(_: Ptr, _: Ptr) {}
    unsafe extern "C" fn transform(to: *mut Buffer, meta: Ptr, _: *mut Buffer, kind: u32, _: Ptr) -> Gboolean {
        let f = functions();
        // SAFETY: GStreamer's copy of a buffer's metas: ours added to the new buffer, its payload copied.
        unsafe {
            if kind != (f.g_quark_from_static_string)(c"gst-copy".as_ptr()) {
                return 1;
            }
            let Some((_, info)) = META.get().copied().flatten() else { return 0 };
            let new = (f.gst_buffer_add_meta)(to, info as Ptr, std::ptr::null_mut()) as *mut ColorMeta;
            if new.is_null() {
                return 0;
            }
            let old = meta as *const ColorMeta;
            (*new).caps_format = (*old).caps_format;
            (*new).layout = (*old).layout;
            (*new).color = (*old).color;
            (*new).dynamic = (*old).dynamic;
        }
        1
    }
    // SAFETY: GStreamer's meta registry: an API type of no tags (NULL-terminated), its implementation's size and
    // functions (static); the names static.
    unsafe {
        let tags: [*const c_char; 1] = [std::ptr::null()];
        let api = (f.gst_meta_api_type_register)(c"GstKompozColorMetaAPI".as_ptr(), tags.as_ptr());
        if api == 0 {
            return None;
        }
        let info = (f.gst_meta_register)(
            api,
            c"GstKompozColorMeta".as_ptr(),
            std::mem::size_of::<ColorMeta>(),
            Some(init),
            Some(free),
            Some(transform),
        );
        (!info.is_null()).then_some((api, info as usize))
    }
}

/// KompozR's meta of a buffer, if it has one.
///
/// # Safety
/// `buffer` is a live GstBuffer, the meta read while it is.
pub(super) unsafe fn color_meta<'a>(f: &Functions, buffer: *mut Buffer) -> Option<&'a ColorMeta> {
    let api = meta_api()?;
    // SAFETY: the buffer's meta of our API (ours: a ColorMeta).
    unsafe { ((f.gst_buffer_get_meta)(buffer, api) as *const ColorMeta).as_ref() }
}

/// `GTypeInfo`.
#[repr(C)]
pub(super) struct TypeInfo {
    class_size: u16,
    base_init: Ptr,
    base_finalize: Ptr,
    class_init: Option<unsafe extern "C" fn(Ptr, Ptr)>,
    class_finalize: Ptr,
    class_data: Ptr,
    instance_size: u16,
    n_preallocs: u16,
    instance_init: Option<unsafe extern "C" fn(Ptr, Ptr)>,
    value_table: Ptr,
}

impl TypeInfo {
    /// (stage 18) A class of `class_size` bytes made by `class_init` (given `class_data`), its instances
    /// `instance_size` bytes.
    pub(super) fn new(
        class_size: u16,
        class_init: unsafe extern "C" fn(Ptr, Ptr),
        class_data: Ptr,
        instance_size: u16,
    ) -> TypeInfo {
        TypeInfo {
            class_size,
            base_init: std::ptr::null_mut(),
            base_finalize: std::ptr::null_mut(),
            class_init: Some(class_init),
            class_finalize: std::ptr::null_mut(),
            class_data,
            instance_size,
            n_preallocs: 0,
            instance_init: None,
            value_table: std::ptr::null_mut(),
        }
    }
}

/// `GTypeQuery`.
#[repr(C)]
pub(super) struct TypeQuery {
    r#type: GType,
    type_name: *const c_char,
    pub class_size: c_uint,
    pub instance_size: c_uint,
}

impl Default for TypeQuery {
    fn default() -> TypeQuery {
        TypeQuery { r#type: 0, type_name: std::ptr::null(), class_size: 0, instance_size: 0 }
    }
}

// The parts of `GstVideoDecoderClass`, `GstVideoCodecFrame`, `GstVideoCodecState` and `GstVideoInfo` used, as byte
// offsets (gst-plugins-base's ABI, stable within 1.x; `GstElementClass` is 488 bytes on 64-bit targets).
const CLASS_OPEN: usize = 488;
const CLASS_START: usize = 504;
const CLASS_STOP: usize = 512;
const CLASS_SET_FORMAT: usize = 528;
const CLASS_FINISH: usize = 544;
const CLASS_HANDLE_FRAME: usize = 552;
const CLASS_DECIDE_ALLOCATION: usize = 584;
const CLASS_FLUSH: usize = 600;
const CLASS_DRAIN: usize = 632;
const FRAME_NUMBER: usize = 8;
const FRAME_PTS: usize = 32;
const FRAME_INPUT: usize = 56;
const FRAME_OUTPUT: usize = 64;
const STATE_INFO: usize = 8;
const STATE_CAPS: usize = 160;
const STATE_CODEC_DATA: usize = 168;
const INFO_CHROMA_SITE: usize = 36;
const INFO_COLORIMETRY: usize = 40;
const INFO_OFFSET: usize = 72;
const INFO_STRIDE: usize = 104;

/// What registration found: the elements' types (0: not registered), where an instance keeps its decoder, the parent
/// class's `decide_allocation`.
struct Registered {
    types: [GType; ELEMENTS.len()],
    slot: usize,
    parent_decide_allocation: Option<unsafe extern "C" fn(Ptr, Ptr) -> Gboolean>,
}

static REGISTERED: OnceLock<Registered> = OnceLock::new();

/// The sessions' pipelines and their modes.
static MODES: Mutex<Vec<(usize, ExtensionRendererMode)>> = Mutex::new(Vec::new());

/// A session's pipeline uses `mode` (until [`forget`]).
pub(super) fn set_mode(pipeline: Ptr, mode: ExtensionRendererMode) {
    MODES.lock().unwrap_or_else(|e| e.into_inner()).push((pipeline as usize, mode));
}

/// (stage 18) The sessions' pipelines and what their files' containers say (the HDR10+ beside VP9's frames in
/// WebM, which matroskademux drops: KompozR's decoders get each frame's from it).
static COLORS: Mutex<Vec<(usize, MediaColor)>> = Mutex::new(Vec::new());

/// What a session's file's container says, for its pipeline's decoders (until [`forget`]).
pub(super) fn set_color(pipeline: Ptr, color: MediaColor) {
    COLORS.lock().unwrap_or_else(|e| e.into_inner()).push((pipeline as usize, color));
}

/// A session's pipeline is gone.
pub(super) fn forget(pipeline: Ptr) {
    MODES.lock().unwrap_or_else(|e| e.into_inner()).retain(|(p, _)| *p != pipeline as usize);
    COLORS.lock().unwrap_or_else(|e| e.into_inner()).retain(|(p, _)| *p != pipeline as usize);
}

/// Whether KompozR's element of a stream's codec is a decoder decodebin3 would plug.
pub(super) fn is_ours(name: &str) -> bool {
    ELEMENTS.iter().any(|e| e.codec.decodes() && e.name.to_bytes() == name.as_bytes())
        || super::software_sound::is_ours(name)
}

/// Registers the elements (once, after GStreamer started).
pub(super) fn register(f: &'static Functions) {
    FUNCTIONS.get_or_init(|| f);
    META.get_or_init(|| register_meta(f));
    REGISTERED.get_or_init(|| {
        let mut registered = Registered { types: [0; ELEMENTS.len()], slot: 0, parent_decide_allocation: None };
        // SAFETY: GObject's type system queried and extended with subclasses of GstVideoDecoder whose class and
        // instance sizes are the parent's (plus a pointer), their vfuncs ours; the names are static.
        unsafe {
            let parent = (f.gst_video_decoder_get_type)();
            let mut query = TypeQuery { r#type: 0, type_name: std::ptr::null(), class_size: 0, instance_size: 0 };
            (f.g_type_query)(parent, &mut query);
            if query.class_size < CLASS_DRAIN as c_uint + 8 || query.instance_size == 0 {
                return registered;
            }
            let slot = (query.instance_size as usize).next_multiple_of(8);
            registered.slot = slot;
            for (i, e) in ELEMENTS.iter().enumerate() {
                if !e.codec.decodes() {
                    continue;
                }
                let type_name = CString::new(e.type_name).unwrap();
                let info = TypeInfo {
                    class_size: query.class_size as u16,
                    base_init: std::ptr::null_mut(),
                    base_finalize: std::ptr::null_mut(),
                    class_init: Some(class_init),
                    class_finalize: std::ptr::null_mut(),
                    class_data: i as Ptr,
                    instance_size: (slot + std::mem::size_of::<usize>()) as u16,
                    n_preallocs: 0,
                    instance_init: None,
                    value_table: std::ptr::null_mut(),
                };
                // (the type keeps the name: leaked once per process)
                let t = (f.g_type_register_static)(parent, type_name.into_raw(), &info, 0);
                if t == 0 {
                    continue;
                }
                registered.types[i] = t;
                if (f.gst_element_register)(std::ptr::null_mut(), e.name.as_ptr(), RANK, t) == 0 {
                    registered.types[i] = 0;
                }
            }
            // (the parent class's, read from GstVideoDecoderClass itself)
            let parent_class = (f.g_type_class_ref)(parent);
            if !parent_class.is_null() {
                registered.parent_decide_allocation = *(parent_class.byte_add(CLASS_DECIDE_ALLOCATION)
                    as *const Option<unsafe extern "C" fn(Ptr, Ptr) -> Gboolean>);
            }
        }
        registered
    });
}

/// GStreamer's functions, for the vfuncs (set as the elements are registered).
static FUNCTIONS: OnceLock<&'static Functions> = OnceLock::new();

fn functions() -> &'static Functions {
    FUNCTIONS.get().expect("the elements registered")
}

/// Which of [`ELEMENTS`] a class (`GTypeClass*`) or an instance's class is.
///
/// # Safety
/// `class` is a live `GTypeClass`.
unsafe fn index_of_class(class: Ptr) -> Option<usize> {
    // SAFETY: a GTypeClass starts with its GType.
    let t = unsafe { *(class as *const GType) };
    REGISTERED.get()?.types.iter().position(|&r| r != 0 && r == t)
}

unsafe extern "C" fn class_init(class: Ptr, data: Ptr) {
    let f = functions();
    let i = data as usize;
    let Element { codec, caps, .. } = ELEMENTS[i];
    // SAFETY: the class being initialized (a GstVideoDecoderClass, as big as the parent's): its pad templates, its
    // metadata and its vfuncs set.
    unsafe {
        let sink = (f.gst_caps_from_string)(caps.as_ptr());
        let source = (f.gst_caps_from_string)(SOURCE_CAPS.as_ptr());
        // (GST_PAD_SRC 1, GST_PAD_SINK 2; GST_PAD_ALWAYS 0; the templates take the caps)
        (f.gst_element_class_add_pad_template)(class, (f.gst_pad_template_new)(c"sink".as_ptr(), 2, 0, sink));
        (f.gst_element_class_add_pad_template)(class, (f.gst_pad_template_new)(c"src".as_ptr(), 1, 0, source));
        (f.gst_mini_object_unref)(sink);
        (f.gst_mini_object_unref)(source);
        let long = CString::new(format!("KompozR {} decoder", ELEMENTS[i].long)).unwrap();
        let about = CString::new(format!("Decodes {} with KompozR's own decoder", codec.mime())).unwrap();
        (f.gst_element_class_set_static_metadata)(
            class,
            long.into_raw(),
            c"Codec/Decoder/Video".as_ptr(),
            about.into_raw(),
            c"KompozR".as_ptr(),
        );
        let set = |offset: usize, function: Ptr| *(class.byte_add(offset) as *mut Ptr) = function;
        set(CLASS_OPEN, open as Ptr);
        set(CLASS_START, start as Ptr);
        set(CLASS_STOP, stop as Ptr);
        set(CLASS_SET_FORMAT, set_format as Ptr);
        set(CLASS_HANDLE_FRAME, handle_frame as Ptr);
        set(CLASS_FINISH, finish as Ptr);
        set(CLASS_DRAIN, finish as Ptr);
        set(CLASS_FLUSH, flush as Ptr);
        set(CLASS_DECIDE_ALLOCATION, decide_allocation as Ptr);
    }
}

/// An element's state while started.
struct Decoder {
    codec: VideoCodec,
    decoder: Option<SoftwareVideoDecoder>,
    /// The codec's configuration from the caps (AV1's `av1C`; Theora's three headers, Xiph-laced).
    config: Vec<u8>,
    /// Theora's headers come in the stream where the caps don't have them.
    headers: Vec<Vec<u8>>,
    hints: StreamHints,
    /// The input's state (a reference), what the output's refers to.
    input_state: Ptr,
    /// The output's format, size and colours as negotiated.
    output: Option<(c_int, u32, u32, VideoColor)>,
    /// Whether downstream reads video metas (the frames' planes wrapped as they are).
    video_meta: bool,
    /// (stage 18) Whether downstream reads KompozR's meta (the app sink: 4:4:0 and 12-bit grey as decoded).
    kompoz_meta: bool,
    /// Whether downstream answered an allocation query yet (what it reads is known).
    allocated: bool,
    errors: u32,
    out: Vec<DecodedFrame>,
    /// VP9's coded frames not shown yet (its frame-parallel decoder gives their pictures a few frames later; one
    /// never shown — a hidden frame on its own — is let go once a later one comes out).
    pending: std::collections::VecDeque<u32>,
    /// (stage 18) What the session's file's container says (looked up at the first frame): each coded frame's
    /// HDR10+ carried beside it.
    color: Option<MediaColor>,
    looked_up: bool,
}

/// The element's decoder.
///
/// # Safety
/// `element` is one of the elements; the decoder's vfuncs are serialized (the stream lock), so the state is only
/// used by one at a time.
unsafe fn state<'a>(element: Ptr) -> &'a mut Option<Box<Decoder>> {
    let slot = REGISTERED.get().map_or(0, |r| r.slot);
    // SAFETY: the instance's own pointer-sized field after the parent's (zeroed by GObject: None).
    unsafe { &mut *(element.byte_add(slot) as *mut Option<Box<Decoder>>) }
}

/// The session whose pipeline `element` is in: its pipeline (alive while the element is in it) and its mode (none:
/// another pipeline, ON).
///
/// # Safety
/// `element` is a live GstObject.
pub(super) unsafe fn session_of(f: &Functions, element: Ptr) -> (Option<Ptr>, ExtensionRendererMode) {
    let modes = MODES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // SAFETY: the parents, each a new reference released here.
    unsafe {
        let mut object = (f.gst_object_ref)(element);
        while !object.is_null() {
            if let Some(&(pipeline, mode)) = modes.iter().find(|(p, _)| *p == object as usize) {
                (f.gst_object_unref)(object);
                return (Some(pipeline as Ptr), mode);
            }
            let parent = (f.gst_object_get_parent)(object);
            (f.gst_object_unref)(object);
            object = parent;
        }
    }
    (None, ExtensionRendererMode::ON)
}

/// Whether a decoder other than KompozR's takes a codec's streams (rank marginal or more): remembered per codec.
fn others_decode(f: &Functions, i: usize) -> bool {
    static KNOWN: Mutex<[Option<bool>; ELEMENTS.len()]> = Mutex::new([None; ELEMENTS.len()]);
    if let Some(known) = KNOWN.lock().unwrap_or_else(|e| e.into_inner())[i] {
        return known;
    }
    // SAFETY: as `decodable`'s: the lists and caps made here released here.
    let found = unsafe {
        let caps = (f.gst_caps_from_string)(ELEMENTS[i].caps.as_ptr());
        let (others, _) = decoders_of(f, caps);
        (f.gst_mini_object_unref)(caps);
        others
    };
    KNOWN.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(found);
    found
}

/// Whether decoders of rank marginal or more take `caps`: others, and KompozR's.
///
/// # Safety
/// `caps` are live caps.
pub(super) unsafe fn decoders_of(f: &Functions, caps: Ptr) -> (bool, bool) {
    const FACTORY_TYPE_DECODER: u64 = 1;
    const RANK_MARGINAL: c_uint = 64;
    let (mut others, mut ours) = (false, false);
    // SAFETY: the registry's decoders (a new list of references), those taking the caps (another), both freed.
    unsafe {
        let all = (f.gst_element_factory_list_get_elements)(FACTORY_TYPE_DECODER, RANK_MARGINAL);
        let taking = (f.gst_element_factory_list_filter)(all, caps, PAD_SINK, 0);
        let mut node = taking;
        while !node.is_null() {
            let name = take_string(f, (f.gst_object_get_name)((*node).data)).unwrap_or_default();
            if is_ours(&name) {
                ours = true;
            } else {
                others = true;
            }
            node = (*node).next;
        }
        (f.gst_plugin_feature_list_free)(taking);
        (f.gst_plugin_feature_list_free)(all);
    }
    (others, ours)
}

/// NULL → READY: refused (decodebin3 takes the next decoder) unless the session uses KompozR's decoder.
unsafe extern "C" fn open(element: Ptr) -> Gboolean {
    let f = functions();
    // SAFETY: the element's class and pipeline read.
    let (i, (pipeline, mode)) = unsafe { (index_of_class(*(element as *const Ptr)), session_of(f, element)) };
    let Some(i) = i else { return 0 };
    let others = others_decode(f, i);
    let ours = mode.uses_ours(others, true);
    media_log(|| format!("{}: {}", ELEMENTS[i].name.to_string_lossy(), if ours { "decodes" } else { "left out" }));
    if !ours
        && !others
        && let Some(pipeline) = pipeline
    {
        // (no decoder is left for the stream: told as GStreamer tells a codec it has no decoder of — on the
        // pipeline's bus: decodebin3 keeps the errors of the decoders it tries to itself, leaves the stream
        // undecoded without a word, and the session would wait for it)
        // SAFETY: the session's pipeline, alive while the element is in it.
        unsafe {
            post_error(
                f,
                pipeline,
                (f.gst_core_error_quark)(),
                CORE_ERROR_MISSING_PLUGIN as c_int,
                &format!("no decoder of {} (KompozR's left out: ExtensionRendererMode.OFF)", ELEMENTS[i].codec.mime()),
            )
        };
    }
    if ours {
        OPENED.fetch_add(1, Ordering::Relaxed);
    }
    ours as Gboolean
}

/// How many of the elements opened to decode (since the process started).
pub(super) static OPENED: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn start(element: Ptr) -> Gboolean {
    // SAFETY: the element's class read; its state set (the stream lock held).
    unsafe {
        let Some(i) = index_of_class(*(element as *const Ptr)) else { return 0 };
        *state(element) = Some(Box::new(Decoder {
            codec: ELEMENTS[i].codec,
            decoder: None,
            config: Vec::new(),
            headers: Vec::new(),
            hints: StreamHints::default(),
            input_state: std::ptr::null_mut(),
            output: None,
            video_meta: false,
            kompoz_meta: false,
            allocated: false,
            errors: 0,
            out: Vec::new(),
            pending: std::collections::VecDeque::new(),
            color: None,
            looked_up: false,
        }));
    }
    1
}

unsafe extern "C" fn stop(element: Ptr) -> Gboolean {
    let f = functions();
    // SAFETY: the element's state taken and dropped, its input state's reference released.
    unsafe {
        if let Some(d) = state(element).take()
            && !d.input_state.is_null()
        {
            (f.gst_video_codec_state_unref)(d.input_state);
        }
    }
    1
}

/// A buffer's bytes, copied.
///
/// # Safety
/// `buffer` is null or a live GstBuffer.
pub(super) unsafe fn bytes_of(f: &Functions, buffer: Ptr) -> Vec<u8> {
    if buffer.is_null() {
        return Vec::new();
    }
    // SAFETY: GstMapInfo is plain data (pointers and sizes): all zeroes is a valid value.
    let mut map: MapInfo = unsafe { std::mem::zeroed() };
    // SAFETY: mapped for reading, copied, unmapped (GST_MAP_READ 1).
    unsafe {
        if (f.gst_buffer_map)(buffer as *mut Buffer, &mut map, 1) == 0 {
            return Vec::new();
        }
        let bytes = std::slice::from_raw_parts(map.data, map.size).to_vec();
        (f.gst_buffer_unmap)(buffer as *mut Buffer, &mut map);
        bytes
    }
}

/// The stream's colours as its caps say them (for what the bitstream leaves unsaid).
///
/// # Safety
/// `caps` are live caps.
unsafe fn hints_of(f: &Functions, caps: Ptr) -> StreamHints {
    let mut hints = StreamHints::default();
    // SAFETY: the caps' first structure, its strings borrowed; GStreamer's structs written.
    unsafe {
        let st = (f.gst_caps_get_structure)(caps, 0);
        if st.is_null() {
            return hints;
        }
        let colorimetry = (f.gst_structure_get_string)(st, c"colorimetry".as_ptr());
        let mut c = Colorimetry::default();
        if !colorimetry.is_null() && (f.gst_video_colorimetry_from_string)(&mut c, colorimetry) != 0 {
            let iso = |v: c_uint| v as u8;
            hints.h273 = Some((
                iso((f.gst_video_color_primaries_to_iso)(c.primaries)),
                iso((f.gst_video_transfer_function_to_iso)(c.transfer)),
                iso((f.gst_video_color_matrix_to_iso)(c.matrix)),
            ));
        }
        let site = (f.gst_structure_get_string)(st, c"chroma-site".as_ptr());
        hints.chroma_siting = chroma_siting((!site.is_null()).then(|| CStr::from_ptr(site).to_str().unwrap_or("")));
        hints.hdr = caps_color(f, caps, st, 1080).hdr;
    }
    hints
}

unsafe extern "C" fn set_format(element: Ptr, input: Ptr) -> Gboolean {
    let f = functions();
    // SAFETY: the element's state (the stream lock held); the input state's caps and codec data read; a reference
    // to it kept.
    unsafe {
        let Some(d) = state(element).as_mut() else { return 0 };
        let caps = *(input.byte_add(STATE_CAPS) as *const Ptr);
        let mut config = bytes_of(f, *(input.byte_add(STATE_CODEC_DATA) as *const Ptr));
        if d.codec == VideoCodec::Theora && !caps.is_null() {
            let headers = stream_headers(f, caps);
            if headers.len() == 3 {
                let packets: Vec<&[u8]> = headers.iter().map(Vec::as_slice).collect();
                config = kompoz_media_engine::software_video::xiph_lace(&packets);
            }
        }
        let hints = if caps.is_null() { StreamHints::default() } else { hints_of(f, caps) };
        if !d.input_state.is_null() {
            (f.gst_video_codec_state_unref)(d.input_state);
        }
        d.input_state = (f.gst_video_codec_state_ref)(input);
        d.output = None;
        if d.decoder.is_none() || config != d.config || hints != d.hints {
            d.config = config;
            d.hints = hints;
            d.decoder = None;
            if !(d.codec == VideoCodec::Theora && d.config.is_empty()) {
                match SoftwareVideoDecoder::new(d.codec, &d.config, d.hints, 0) {
                    Ok(decoder) => d.decoder = Some(decoder),
                    Err(why) => {
                        media_log(|| format!("kompoz decoder: {why}"));
                        return 0;
                    }
                }
            }
        }
    }
    1
}

/// A caps' `streamheader` buffers (Theora's three headers, from oggdemux and matroskademux).
///
/// # Safety
/// `caps` are live caps.
pub(super) unsafe fn stream_headers(f: &Functions, caps: Ptr) -> Vec<Vec<u8>> {
    // SAFETY: the structure's array value and its buffers, borrowed.
    unsafe {
        let st = (f.gst_caps_get_structure)(caps, 0);
        let value =
            if st.is_null() { std::ptr::null_mut() } else { (f.gst_structure_get_value)(st, c"streamheader".as_ptr()) };
        if value.is_null() {
            return Vec::new();
        }
        (0..(f.gst_value_array_get_size)(value))
            .map(|i| bytes_of(f, (f.g_value_get_boxed)((f.gst_value_array_get_value)(value, i))))
            .collect()
    }
}

unsafe extern "C" fn decide_allocation(element: Ptr, query: Ptr) -> Gboolean {
    let f = functions();
    let parent = REGISTERED.get().and_then(|r| r.parent_decide_allocation);
    // SAFETY: the parent's vfunc chained; the query read; the element's state set.
    unsafe {
        let ok = parent.is_none_or(|p| p(element, query) != 0);
        let meta = (f.gst_query_find_allocation_meta)(query, (f.gst_video_meta_api_get_type)(), std::ptr::null_mut());
        let ours =
            meta_api().is_some_and(|api| (f.gst_query_find_allocation_meta)(query, api, std::ptr::null_mut()) != 0);
        if let Some(d) = state(element).as_mut() {
            d.video_meta = meta != 0;
            d.kompoz_meta = ours;
            d.allocated = true;
        }
        ok as Gboolean
    }
}

unsafe extern "C" fn flush(element: Ptr) -> Gboolean {
    // SAFETY: the element's state (the stream lock held).
    if let Some(d) = unsafe { state(element) }.as_mut()
        && let Some(decoder) = d.decoder.as_mut()
    {
        decoder.reset();
        d.pending.clear();
    }
    1
}

unsafe extern "C" fn finish(element: Ptr) -> c_int {
    // SAFETY: the element's state (the stream lock held); its frames given out.
    unsafe {
        let Some(d) = state(element).as_mut() else { return FLOW_OK };
        let Some(decoder) = d.decoder.as_mut() else { return FLOW_OK };
        decoder.drain(&mut d.out);
        let flow = push_out(element, d);
        // (the frames never shown let go)
        let f = functions();
        for number in std::mem::take(&mut d.pending) {
            let frame = (f.gst_video_decoder_get_frame)(element, number as c_int);
            if !frame.is_null() {
                (f.gst_video_decoder_release_frame)(element, frame);
            }
        }
        flow
    }
}

unsafe extern "C" fn handle_frame(element: Ptr, frame: Ptr) -> c_int {
    let f = functions();
    // SAFETY: the element's state (the stream lock held); the frame (ours: finished, released or unreferenced
    // here) and its input buffer read.
    unsafe {
        let Some(d) = state(element).as_mut() else {
            (f.gst_video_decoder_drop_frame)(element, frame);
            return FLOW_ERROR;
        };
        let number = *(frame.byte_add(FRAME_NUMBER) as *const u32);
        let data = bytes_of(f, *(frame.byte_add(FRAME_INPUT) as *const Ptr));
        if d.codec == VideoCodec::Theora && data.first().is_some_and(|b| b & 0x80 != 0) {
            // (a header: the decoder made of the three where the caps had none)
            if d.decoder.is_none() && d.headers.len() < 3 {
                d.headers.push(data);
                if d.headers.len() == 3 {
                    let packets: Vec<&[u8]> = d.headers.iter().map(Vec::as_slice).collect();
                    d.config = kompoz_media_engine::software_video::xiph_lace(&packets);
                    d.decoder = SoftwareVideoDecoder::new(d.codec, &d.config, d.hints, 0).ok();
                }
            }
            (f.gst_video_decoder_release_frame)(element, frame);
            return FLOW_OK;
        }
        // (stage 18) the HDR10+ beside the frame in its file (matroskademux drops BlockAdditional), by its time
        if !d.looked_up {
            d.looked_up = true;
            let (pipeline, _) = session_of(f, element);
            d.color = pipeline.and_then(|p| {
                let colors = COLORS.lock().unwrap_or_else(|e| e.into_inner());
                colors.iter().find(|c| c.0 == p as usize).map(|c| c.1.clone())
            });
        }
        let pts = *(frame.byte_add(FRAME_PTS) as *const u64);
        let beside = d.color.as_ref().filter(|_| pts != u64::MAX).and_then(|c| c.beside((pts / 1000) as i64));
        let Some(decoder) = d.decoder.as_mut() else {
            (f.gst_video_decoder_drop_frame)(element, frame);
            return error(f, element, "the stream's configuration is missing");
        };
        match decoder.decode_with(&data, number as i64, beside, &mut d.out) {
            Ok(()) => d.errors = 0,
            Err(why) => {
                d.errors += 1;
                media_log(|| format!("kompoz decoder: {why}"));
                if d.errors >= MAX_ERRORS {
                    (f.gst_video_decoder_drop_frame)(element, frame);
                    return error(f, element, &why);
                }
            }
        }
        let shown = d.out.iter().any(|o| o.pts_us == number as i64);
        if !shown && d.codec == VideoCodec::Vp9 {
            d.pending.push_back(number);
        }
        let flow = push_out(element, d);
        if shown || matches!(d.codec, VideoCodec::Av1 | VideoCodec::Vp9) {
            // (finished above, or AV1's and VP9's, given out a few frames later)
            (f.gst_video_codec_frame_unref)(frame);
        } else {
            // (decoded but not shown: VP8's and VP9's hidden frames)
            (f.gst_video_decoder_release_frame)(element, frame);
        }
        flow
    }
}

/// Posts a decoding error and fails the stream.
///
/// # Safety
/// `element` is one of the elements.
unsafe fn error(f: &Functions, element: Ptr, why: &str) -> c_int {
    let why = format!("KompozR's decoder couldn't decode the video: {why}");
    // SAFETY: the caller's element.
    unsafe { post_error(f, element, (f.gst_stream_error_quark)(), STREAM_ERROR_DECODE, &why) };
    FLOW_ERROR
}

/// Posts an error of GStreamer's `domain` and `code`.
///
/// # Safety
/// `element` is a live element.
pub(super) unsafe fn post_error(f: &Functions, element: Ptr, domain: u32, code: c_int, text: &str) {
    let text = CString::new(text).unwrap_or_default();
    // SAFETY: the message's strings are GLib's copies (the message takes them).
    unsafe {
        (f.gst_element_message_full)(
            element,
            MESSAGE_ERROR,
            domain,
            code,
            (f.g_strdup)(text.as_ptr()),
            std::ptr::null_mut(),
            c"software_decoder.rs".as_ptr(),
            c"kompoz_decoder".as_ptr(),
            0,
        );
    }
}

/// Gives the frames decoded downstream, each as its coded frame's output.
///
/// # Safety
/// `element` is one of the elements, `d` its state.
unsafe fn push_out(element: Ptr, d: &mut Decoder) -> c_int {
    let f = functions();
    for decoded in std::mem::take(&mut d.out) {
        // SAFETY: the coded frame (a new reference, finished or released here), its output buffer set; VP9's frames
        // before it never shown let go.
        unsafe {
            let number = decoded.pts_us as u32;
            d.pending.retain(|&p| p != number);
            while let Some(&p) = d.pending.front()
                && p < number
            {
                d.pending.pop_front();
                let old = (f.gst_video_decoder_get_frame)(element, p as c_int);
                if !old.is_null() {
                    (f.gst_video_decoder_release_frame)(element, old);
                }
            }
            let frame = (f.gst_video_decoder_get_frame)(element, decoded.pts_us as c_int);
            if frame.is_null() {
                continue;
            }
            let Some(mut picture) = Picture::of(decoded.frame) else {
                (f.gst_video_decoder_drop_frame)(element, frame);
                continue;
            };
            let as_decoded = |d: &Decoder| d.kompoz_meta && d.video_meta;
            if picture.layout.is_some() && d.allocated && !as_decoded(d) {
                let Some(converted) = picture.converted() else {
                    (f.gst_video_decoder_drop_frame)(element, frame);
                    continue;
                };
                picture = converted;
            }
            if !negotiate(f, element, d, &picture) {
                (f.gst_video_decoder_drop_frame)(element, frame);
                return FLOW_NOT_NEGOTIATED;
            }
            // (4:4:0 and 12-bit grey as decoded only for KompozR's app sink (known once negotiated), else turned
            // into formats GStreamer has)
            if picture.layout.is_some() && !as_decoded(d) {
                let Some(converted) = picture.converted() else {
                    (f.gst_video_decoder_drop_frame)(element, frame);
                    continue;
                };
                picture = converted;
                if !negotiate(f, element, d, &picture) {
                    (f.gst_video_decoder_drop_frame)(element, frame);
                    return FLOW_NOT_NEGOTIATED;
                }
            }
            let meta = (picture.format, picture.layout, picture.color, picture.dynamic);
            let ok = if d.video_meta { picture.wrap(f, frame) } else { picture.copy(f, element, frame) };
            if !ok {
                (f.gst_video_decoder_drop_frame)(element, frame);
                return FLOW_ERROR;
            }
            // (the frame's own colours and dynamic metadata, and its layout, with its buffer)
            let buffer = *(frame.byte_add(FRAME_OUTPUT) as *const *mut Buffer);
            if let Some((_, info)) = META.get().copied().flatten()
                && !buffer.is_null()
            {
                let m = (f.gst_buffer_add_meta)(buffer, info as Ptr, std::ptr::null_mut()) as *mut ColorMeta;
                if let Some(m) = m.as_mut() {
                    (m.caps_format, m.layout, m.color, m.dynamic) = meta;
                }
            }
            let flow = (f.gst_video_decoder_finish_frame)(element, frame);
            if flow != FLOW_OK {
                return flow;
            }
        }
    }
    FLOW_OK
}

/// Sets the output's format, size and colours where they changed.
///
/// # Safety
/// `element` is one of the elements, `d` its state.
unsafe fn negotiate(f: &Functions, element: Ptr, d: &mut Decoder, picture: &Picture) -> bool {
    let wanted = (picture.format, picture.width, picture.height, picture.color);
    if d.output.as_ref() == Some(&wanted) {
        return true;
    }
    // SAFETY: the output state made (a reference, released), its info's colours written before negotiating.
    unsafe {
        let state = (f.gst_video_decoder_set_output_state)(
            element,
            picture.format,
            picture.width,
            picture.height,
            d.input_state,
        );
        if state.is_null() {
            return false;
        }
        let info = state.byte_add(STATE_INFO);
        let (range, matrix, transfer, primaries) = colorimetry_of(f, &picture.color, picture.rgb);
        *(info.byte_add(INFO_COLORIMETRY) as *mut [c_int; 4]) = [range, matrix, transfer, primaries];
        // (GstVideoChromaSite: 1 centred, 2 horizontally co-sited, 4 vertically)
        let siting = picture.color.chroma_siting;
        let site = if siting.horizontal_center { 0 } else { 2 } | if siting.vertical_top { 4 } else { 0 };
        *(info.byte_add(INFO_CHROMA_SITE) as *mut c_uint) = if site == 0 { 1 } else { site };
        // (the caps made here, HDR10's static metadata in them: the frames' own, else the container's)
        let caps = (f.gst_video_info_to_caps)(info);
        if !caps.is_null() {
            if let Some(hdr) = picture.color.hdr {
                let xy = |(x, y): (f32, f32)| [(x / 0.00002).round() as u16, (y / 0.00002).round() as u16];
                if hdr.max_mastering_luminance > 0.0 {
                    let mastering = MasteringDisplayInfo {
                        primaries: [xy(hdr.red), xy(hdr.green), xy(hdr.blue)],
                        white_point: xy(hdr.white),
                        max_luminance: (hdr.max_mastering_luminance / 0.0001).round() as u32,
                        min_luminance: (hdr.min_mastering_luminance / 0.0001).round() as u32,
                    };
                    (f.gst_video_mastering_display_info_add_to_caps)(&mastering, caps);
                }
                if hdr.max_content_light_level > 0.0 || hdr.max_frame_average_light_level > 0.0 {
                    let light = ContentLightLevel {
                        max_content_light_level: hdr.max_content_light_level.round() as u16,
                        max_frame_average_light_level: hdr.max_frame_average_light_level.round() as u16,
                    };
                    (f.gst_video_content_light_level_add_to_caps)(&light, caps);
                }
            }
            let old = std::mem::replace(&mut *(state.byte_add(STATE_CAPS) as *mut Ptr), caps);
            if !old.is_null() {
                (f.gst_mini_object_unref)(old);
            }
        }
        (f.gst_video_codec_state_unref)(state);
        if (f.gst_video_decoder_negotiate)(element) == 0 {
            return false;
        }
    }
    d.output = Some(wanted);
    true
}

/// GStreamer's colorimetry (range, matrix, transfer, primaries) of a frame's colours.
fn colorimetry_of(f: &Functions, color: &VideoColor, rgb: bool) -> (c_int, c_int, c_int, c_int) {
    use kompoz_media_engine::{ColorPrimaries, ColorRange, ColorTransfer, SdrCurve, YCbCrMatrix};
    let matrix = match color.matrix {
        _ if rgb => 0,
        YCbCrMatrix::Bt601 => 6,
        YCbCrMatrix::Bt709 => 1,
        YCbCrMatrix::Bt2020 | YCbCrMatrix::Bt2020Constant => 9,
        YCbCrMatrix::Fcc => 4,
        YCbCrMatrix::Smpte240 => 7,
        YCbCrMatrix::Identity => 0,
        // (GStreamer has no name for the others: unknown, guessed as the player's other frames are)
        _ => 2,
    };
    let transfer = match color.transfer {
        ColorTransfer::Pq => 16,
        ColorTransfer::Hlg => 18,
        ColorTransfer::Linear => 8,
        ColorTransfer::Sdr | ColorTransfer::Log(_) => 1,
        // (H.273's code points of the other SDR curves; GStreamer says unknown for those it has no name for)
        ColorTransfer::Curve(curve) => match curve {
            SdrCurve::Gamma22 => 4,
            SdrCurve::Gamma28 => 5,
            SdrCurve::Smpte240 => 7,
            SdrCurve::Log100 => 9,
            SdrCurve::Log316 => 10,
            SdrCurve::Xvycc => 11,
            SdrCurve::Bt1361 => 12,
            SdrCurve::Srgb => 13,
            SdrCurve::St428 => 17,
        },
    };
    let primaries = match color.primaries {
        ColorPrimaries::Bt709 => 1,
        ColorPrimaries::Bt601_525 => 6,
        ColorPrimaries::Bt601_625 => 5,
        ColorPrimaries::Bt2020 => 9,
        ColorPrimaries::DisplayP3 => 12,
        ColorPrimaries::Bt470M => 4,
        ColorPrimaries::Film => 8,
        ColorPrimaries::Xyz => 10,
        ColorPrimaries::DciP3 => 11,
        ColorPrimaries::Ebu3213 => 22,
    };
    // (GST_VIDEO_COLOR_RANGE_0_255 1, _16_235 2)
    let range = if rgb || color.range == ColorRange::Full { 1 } else { 2 };
    // SAFETY: GStreamer's conversions of H.273 code points, plain functions.
    unsafe {
        (
            range,
            (f.gst_video_color_matrix_from_iso)(matrix),
            (f.gst_video_transfer_function_from_iso)(transfer),
            (f.gst_video_color_primaries_from_iso)(primaries),
        )
    }
}

/// A decoded picture as GStreamer takes it: its format, the part shown, its planes (where they start, their
/// strides) in the bytes that hold them.
struct Picture {
    format: c_int,
    width: c_uint,
    height: c_uint,
    color: VideoColor,
    /// (stage 18) The planes' layout where the format (GStreamer's) is another's name for it: 4:4:0 as Y444, 12-bit
    /// grey as GRAY16_LE (for KompozR's app sink only).
    layout: Option<VideoPixelFormat>,
    /// The frame's dynamic HDR metadata.
    dynamic: Option<DynamicHdr>,
    /// Its planes are G, B and R (GBR formats).
    rgb: bool,
    /// Its chroma's subsampling (log2, across and down) and the bytes of a sample.
    shift: (u32, u32),
    sample: usize,
    planes: Vec<PlaneLayout>,
    /// The frame (its pool's buffer) or the bytes it was turned into.
    held: Held,
}

enum Held {
    Frame(GpuVideoFrame),
    Bytes(Vec<u8>),
}

impl Held {
    fn bytes(&self) -> &[u8] {
        match self {
            Held::Frame(frame) => match &frame.buffer {
                VideoBuffer::Planes { data, .. } => (**data).as_ref(),
                _ => &[],
            },
            Held::Bytes(bytes) => bytes,
        }
    }
}

impl Picture {
    /// The picture of a decoder's frame (its shown part) as decoded: 4:4:0 and 12-bit grey named as Y444 and
    /// GRAY16_LE, their own layout in [`layout`](Picture::layout) (see [`converted`](Picture::converted)).
    fn of(frame: GpuVideoFrame) -> Option<Picture> {
        use VideoPixelFormat::*;
        let VideoBuffer::Planes { planes, .. } = &frame.buffer else { return None };
        let (x, y, w, h) = frame.visible;
        let format = frame.format;
        let rgb =
            frame.color.matrix == kompoz_media_engine::YCbCrMatrix::Identity && matches!(format, I444 | I410 | I412);
        let name = match format {
            I420 => "I420",
            I010 => "I420_10LE",
            I012 => "I420_12LE",
            I422 => "Y42B",
            I210 => "I422_10LE",
            I212 => "I422_12LE",
            I444 if rgb => "GBR",
            I410 if rgb => "GBR_10LE",
            I412 if rgb => "GBR_12LE",
            I444 => "Y444",
            I410 => "Y444_10LE",
            I412 => "Y444_12LE",
            Gray8 => "GRAY8",
            Gray10 => "GRAY10_LE16",
            I440 => "Y444",
            I440_10 => "Y444_10LE",
            I440_12 => "Y444_12LE",
            Gray12 => "GRAY16_LE",
            _ => return None,
        };
        let layout = matches!(format, I440 | I440_10 | I440_12 | Gray12).then_some(format);
        let (sx, sy) = format.chroma_shift();
        let s = format.sample_bytes();
        // (the shown part's start in each plane; chroma at its subsampling)
        let planes: Vec<PlaneLayout> = planes
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let (px, py) = if i == 0 { (x, y) } else { (x >> sx, y >> sy) };
                PlaneLayout { offset: p.offset + py as usize * p.stride + px as usize * s, stride: p.stride }
            })
            .collect();
        Some(Picture {
            format: video_format(name),
            width: w as c_uint,
            height: h as c_uint,
            color: frame.color,
            layout,
            dynamic: frame.dynamic_hdr,
            rgb,
            shift: (sx, sy),
            sample: s,
            planes,
            held: Held::Frame(frame),
        })
    }

    /// A picture GStreamer has a name for: 4:4:0 as 4:4:4 (each chroma row twice), 12-bit grey as 4:2:0 with
    /// neutral chroma (where downstream isn't KompozR's app sink).
    fn converted(self) -> Option<Picture> {
        match self.held {
            Held::Frame(frame) => Picture::convert(frame),
            Held::Bytes(_) => None,
        }
    }

    fn convert(frame: GpuVideoFrame) -> Option<Picture> {
        use VideoPixelFormat::*;
        let VideoBuffer::Planes { data, planes } = &frame.buffer else { return None };
        let data = (**data).as_ref();
        let (x, y, w, h) = frame.visible;
        let (w, h) = (w as usize, h as usize);
        let s = frame.format.sample_bytes();
        let (name, shift_y) = match frame.format {
            I440 => ("Y444", true),
            I440_10 => ("Y444_10LE", true),
            I440_12 => ("Y444_12LE", true),
            _ => ("I420_12LE", false),
        };
        let mut bytes = Vec::new();
        let mut layouts = Vec::new();
        // (one plane's rows: plane `i` of the frame, its row `r` of the output from its row `source(r)`)
        let mut copy = |i: usize, pw: usize, ph: usize, source: &dyn Fn(usize) -> usize, xs: usize| -> Option<()> {
            let p = planes.get(i)?;
            let stride = pw * s;
            layouts.push(PlaneLayout { offset: bytes.len(), stride });
            for r in 0..ph {
                let start = p.offset + source(r) * p.stride + xs * s;
                bytes.extend_from_slice(data.get(start..start + stride)?);
            }
            Some(())
        };
        let (x, y) = (x as usize, y as usize);
        copy(0, w, h, &|r| y + r, x)?;
        if shift_y {
            copy(1, w, h, &|r| (y + r) >> 1, x)?;
            copy(2, w, h, &|r| (y + r) >> 1, x)?;
        } else {
            // (grey: chroma at mid-scale, 2048 at 12 bits)
            let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
            for _ in 0..2 {
                layouts.push(PlaneLayout { offset: bytes.len(), stride: cw * 2 });
                bytes.extend(std::iter::repeat_n(2048u16.to_le_bytes(), cw * ch).flatten());
            }
        }
        Some(Picture {
            format: video_format(name),
            width: w as c_uint,
            height: h as c_uint,
            color: frame.color,
            layout: None,
            dynamic: frame.dynamic_hdr,
            rgb: false,
            shift: if shift_y { (0, 0) } else { (1, 1) },
            sample: s.max(if shift_y { 1 } else { 2 }),
            planes: layouts,
            held: Held::Bytes(bytes),
        })
    }

    /// The picture's planes wrapped as the frame's output buffer (the frame or bytes freed with it).
    ///
    /// # Safety
    /// `frame` is a live `GstVideoCodecFrame`.
    unsafe fn wrap(self, f: &Functions, frame: Ptr) -> bool {
        unsafe extern "C" fn free(data: Ptr) {
            // SAFETY: the box made below, freed once as GStreamer frees the memory.
            drop(unsafe { Box::from_raw(data as *mut Picture) });
        }
        let n = self.planes.len().min(4);
        let (mut offsets, mut strides) = ([0usize; 4], [0 as c_int; 4]);
        for (i, p) in self.planes.iter().take(4).enumerate() {
            offsets[i] = p.offset;
            strides[i] = p.stride as c_int;
        }
        let (format, width, height) = (self.format, self.width, self.height);
        let picture = Box::into_raw(Box::new(self));
        // SAFETY: the bytes are the box's, alive until `free`; read only (the memory is read-only).
        unsafe {
            let bytes = (*picture).held.bytes();
            let (data, size) = (bytes.as_ptr() as Ptr, bytes.len());
            let buffer =
                (f.gst_buffer_new_wrapped_full)(MEMORY_READONLY, data, size, 0, size, picture as Ptr, Some(free));
            if buffer.is_null() {
                return false;
            }
            (f.gst_buffer_add_video_meta_full)(
                buffer,
                0,
                format,
                width,
                height,
                n as c_uint,
                offsets.as_ptr(),
                strides.as_ptr(),
            );
            *(frame.byte_add(FRAME_OUTPUT) as *mut *mut Buffer) = buffer;
        }
        true
    }

    /// The picture copied into a buffer of the decoder's pool (downstream reads no video metas: GStreamer's own
    /// layout, as the output state says).
    ///
    /// # Safety
    /// `element` is one of the elements, `frame` a live `GstVideoCodecFrame` of it.
    unsafe fn copy(self, f: &Functions, element: Ptr, frame: Ptr) -> bool {
        // SAFETY: the output buffer allocated for the frame, mapped for writing, filled row by row within both
        // layouts, unmapped; the output state's info read (a reference, released).
        unsafe {
            if (f.gst_video_decoder_allocate_output_frame)(element, frame) != FLOW_OK {
                return false;
            }
            let state = (f.gst_video_decoder_get_output_state)(element);
            if state.is_null() {
                return false;
            }
            let info = state.byte_add(STATE_INFO);
            let offsets = *(info.byte_add(INFO_OFFSET) as *const [usize; 4]);
            let strides = *(info.byte_add(INFO_STRIDE) as *const [c_int; 4]);
            (f.gst_video_codec_state_unref)(state);
            let buffer = *(frame.byte_add(FRAME_OUTPUT) as *const *mut Buffer);
            let mut map: MapInfo = std::mem::zeroed();
            // (GST_MAP_WRITE 2)
            if buffer.is_null() || (f.gst_buffer_map)(buffer, &mut map, 2) == 0 {
                return false;
            }
            let out = std::slice::from_raw_parts_mut(map.data, map.size);
            let source = self.held.bytes();
            let s = self.sample;
            let rows = |i: usize| -> (usize, usize) {
                let (w, h, (sx, sy)) = (self.width as usize, self.height as usize, self.shift);
                if i == 0 { (w, h) } else { ((w + (1 << sx) - 1) >> sx, (h + (1 << sy) - 1) >> sy) }
            };
            let mut fits = true;
            for (i, p) in self.planes.iter().enumerate().take(4) {
                let (pw, ph) = rows(i);
                let bytes = pw * s;
                for r in 0..ph {
                    let from = p.offset + r * p.stride;
                    let to = offsets[i] + r * strides[i].max(0) as usize;
                    match (source.get(from..from + bytes), out.get_mut(to..to + bytes)) {
                        (Some(a), Some(b)) => b.copy_from_slice(a),
                        _ => fits = false,
                    }
                }
            }
            (f.gst_buffer_unmap)(buffer, &mut map);
            fits
        }
    }
}

/// A GStreamer video format by name.
fn video_format(name: &str) -> c_int {
    let name = CString::new(name).unwrap_or_default();
    // SAFETY: a lookup of a C string.
    unsafe { (functions().gst_video_format_from_string)(name.as_ptr()) }
}
