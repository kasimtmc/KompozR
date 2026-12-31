//! (stage 18) KompozR's sound decoders (Opus, Vorbis, FLAC, MPEG audio; stage 21: ALAC, WavPack — kompoz-media-engine's
//! `SoundDecoder`) as GStreamer elements of this process — `kompozopusdec`, `kompozvorbisdec`, `kompozflacdec`,
//! `kompozmpadec`, `kompozalacdec`, `kompozwavpackdec`,
//! `GstAudioDecoder` subclasses registered as GStreamer starts, beside the video ones (`software_decoder`) — so
//! playbin3 plays a sound whose decoder the machine lacks with everything else as it is.
//!
//! Which decoder plays is the session's choice, as for the video ones ([`ExtensionRendererMode`]): the elements rank
//! above every decoder, and one refuses to open (decodebin3 then takes the next) unless its session uses KompozR's —
//! PREFER always, ON where no other decoder of rank marginal or more takes the codec, OFF never.
//!
//! The decoders are made from the caps' `streamheader` (Vorbis's three headers, Opus's `OpusHead`, FLAC's `fLaC` and
//! metadata blocks, as oggdemux, matroskademux and flacparse give them) or, without it, from the headers in the
//! stream, or (Opus from MP4) from the caps' fields, or (ALAC) from the caps' `codec_data` (its magic cookie, as
//! qtdemux and matroskademux give it); WavPack's blocks (whole, as wavpackparse and matroskademux give them) need
//! none. (AIFF, CAF, WavPack's and Monkey's Audio's own files and DSD play on KompozR's own engine, not here.) Their samples go downstream as interleaved F32LE in the WAVE
//! order of channels — GStreamer's own order for every layout of 1 to 8 channels —; Opus's pre-skip is dropped at
//! the stream's start, as opusdec drops it.

use super::software_decoder::{bytes_of, decoders_of, post_error, session_of, stream_headers};
use super::*;
use kompoz_media_engine::software_video::sound::{SoundCodec, SoundDecoder};

/// Above every decoder, as the video elements.
const RANK: c_uint = 256 + 64;
const FLOW_OK: c_int = 0;
const FLOW_ERROR: c_int = -5;
/// `GST_STREAM_ERROR_DECODE`.
const STREAM_ERROR_DECODE: c_int = 7;
/// Packets in a row that fail before the stream is given up.
const MAX_ERRORS: u32 = 25;

/// One of KompozR's GStreamer sound decoders: everything about it in one place, so a codec added is one entry.
struct Element {
    codec: SoundCodec,
    /// The element's name (`gst_element_factory_make`'s).
    name: &'static CStr,
    /// Its GObject type's name.
    type_name: &'static str,
    /// The codec's name in the element's long name ("KompozR <it> decoder").
    long: &'static str,
    /// Its sink pad's caps.
    caps: &'static CStr,
}

/// The elements, one per sound codec KompozR decodes itself (each registered where this build decodes it).
const ELEMENTS: [Element; 6] = [
    Element {
        codec: SoundCodec::Opus,
        name: c"kompozopusdec",
        type_name: "KompozOpusDec",
        long: "Opus",
        caps: c"audio/x-opus",
    },
    Element {
        codec: SoundCodec::Vorbis,
        name: c"kompozvorbisdec",
        type_name: "KompozVorbisDec",
        long: "Vorbis",
        caps: c"audio/x-vorbis",
    },
    Element {
        codec: SoundCodec::Flac,
        name: c"kompozflacdec",
        type_name: "KompozFlacDec",
        long: "FLAC",
        caps: c"audio/x-flac, framed=(boolean)true",
    },
    Element {
        codec: SoundCodec::Mpeg { layer: 3 },
        name: c"kompozmpadec",
        type_name: "KompozMpegAudioDec",
        long: "MPEG audio",
        caps: c"audio/mpeg, mpegversion=(int)1, parsed=(boolean)true",
    },
    Element {
        codec: SoundCodec::Alac,
        name: c"kompozalacdec",
        type_name: "KompozAlacDec",
        long: "ALAC",
        caps: c"audio/x-alac",
    },
    Element {
        codec: SoundCodec::WavPack,
        name: c"kompozwavpackdec",
        type_name: "KompozWavPackDec",
        long: "WavPack",
        caps: c"audio/x-wavpack, framed=(boolean)true",
    },
];

/// What the elements give.
const SOURCE_CAPS: &CStr =
    c"audio/x-raw, format=(string)F32LE, layout=(string)interleaved, rate=(int)[1, 2147483647], channels=(int)[1, 255]";

// The parts of `GstAudioDecoderClass` used, as byte offsets (gst-plugins-base's ABI, stable within 1.x; after the
// 488 bytes of `GstElementClass` on 64-bit targets).
const CLASS_START: usize = 488;
const CLASS_STOP: usize = 496;
const CLASS_SET_FORMAT: usize = 504;
const CLASS_HANDLE_FRAME: usize = 520;
const CLASS_FLUSH: usize = 528;
const CLASS_OPEN: usize = 560;
const CLASS_TRANSFORM_META: usize = 624;

/// `GstAudioChannelPosition`s of the WAVE order of 1 to 8 channels (FL, FR, FC, LFE, BL, BR, BC, SL, SR as WAVE
/// masks them: GStreamer's front, rear and side).
const POSITIONS: [&[c_int]; 8] = [
    &[-2],
    &[0, 1],
    &[0, 1, 2],
    &[0, 1, 4, 5],
    &[0, 1, 2, 4, 5],
    &[0, 1, 2, 3, 4, 5],
    &[0, 1, 2, 3, 8, 10, 11],
    &[0, 1, 2, 3, 4, 5, 10, 11],
];

/// What registration found: the elements' types (0: not registered), where an instance keeps its decoder.
struct Registered {
    types: [GType; ELEMENTS.len()],
    slot: usize,
}

static REGISTERED: OnceLock<Registered> = OnceLock::new();
static FUNCTIONS: OnceLock<&'static Functions> = OnceLock::new();

fn functions() -> &'static Functions {
    FUNCTIONS.get().expect("the elements registered")
}

/// Whether `name` is one of these elements (of a codec this build decodes).
pub(super) fn is_ours(name: &str) -> bool {
    ELEMENTS.iter().any(|e| e.codec.decodes() && e.name.to_bytes() == name.as_bytes())
}

/// How many of the elements opened to decode (since the process started).
pub(super) static OPENED: AtomicU64 = AtomicU64::new(0);

/// Registers the elements (once, after GStreamer started).
pub(super) fn register(f: &'static Functions) {
    FUNCTIONS.get_or_init(|| f);
    REGISTERED.get_or_init(|| {
        let mut registered = Registered { types: [0; ELEMENTS.len()], slot: 0 };
        // SAFETY: GObject's type system queried and extended with subclasses of GstAudioDecoder whose class and
        // instance sizes are the parent's (plus a pointer), their vfuncs ours; the names are static.
        unsafe {
            let parent = (f.gst_audio_decoder_get_type)();
            let mut query = software_decoder::TypeQuery::default();
            (f.g_type_query)(parent, &mut query);
            if (query.class_size as usize) < CLASS_TRANSFORM_META + 8 || query.instance_size == 0 {
                return registered;
            }
            let slot = (query.instance_size as usize).next_multiple_of(8);
            registered.slot = slot;
            for (i, e) in ELEMENTS.iter().enumerate() {
                if !e.codec.decodes() {
                    continue;
                }
                let info = software_decoder::TypeInfo::new(
                    query.class_size as u16,
                    class_init,
                    i as Ptr,
                    (slot + std::mem::size_of::<usize>()) as u16,
                );
                // (the type keeps the name: leaked once per process)
                let type_name = CString::new(e.type_name).unwrap();
                let t = (f.g_type_register_static)(parent, type_name.into_raw(), &info, 0);
                if t == 0 {
                    continue;
                }
                registered.types[i] = t;
                if (f.gst_element_register)(std::ptr::null_mut(), e.name.as_ptr(), RANK, t) == 0 {
                    registered.types[i] = 0;
                }
            }
        }
        registered
    });
}

/// Which of [`ELEMENTS`] a class (`GTypeClass*`) is.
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
    let Element { codec, caps, long: name, .. } = ELEMENTS[i];
    // SAFETY: the class being initialized (a GstAudioDecoderClass, as big as the parent's): its pad templates, its
    // metadata and its vfuncs set.
    unsafe {
        let sink = (f.gst_caps_from_string)(caps.as_ptr());
        let source = (f.gst_caps_from_string)(SOURCE_CAPS.as_ptr());
        // (GST_PAD_SRC 1, GST_PAD_SINK 2; GST_PAD_ALWAYS 0; the templates take the caps)
        (f.gst_element_class_add_pad_template)(class, (f.gst_pad_template_new)(c"sink".as_ptr(), 2, 0, sink));
        (f.gst_element_class_add_pad_template)(class, (f.gst_pad_template_new)(c"src".as_ptr(), 1, 0, source));
        (f.gst_mini_object_unref)(sink);
        (f.gst_mini_object_unref)(source);
        let long = CString::new(format!("KompozR {name} decoder")).unwrap();
        let about = CString::new(format!("Decodes {} with KompozR's own decoder", codec.mime())).unwrap();
        (f.gst_element_class_set_static_metadata)(
            class,
            long.into_raw(),
            c"Codec/Decoder/Audio".as_ptr(),
            about.into_raw(),
            c"KompozR".as_ptr(),
        );
        let set = |offset: usize, function: Ptr| *(class.byte_add(offset) as *mut Ptr) = function;
        set(CLASS_OPEN, open as Ptr);
        set(CLASS_START, start as Ptr);
        set(CLASS_STOP, stop as Ptr);
        set(CLASS_SET_FORMAT, set_format as Ptr);
        set(CLASS_HANDLE_FRAME, handle_frame as Ptr);
        set(CLASS_FLUSH, flush as Ptr);
    }
}

/// An element's state while started.
struct Decoder {
    codec: SoundCodec,
    decoder: Option<SoundDecoder>,
    /// The headers come in the stream where the caps don't have them.
    headers: Vec<Vec<u8>>,
    /// The rate and channels the caps say (what MPEG audio starts from).
    rate: u32,
    channels: usize,
    /// The output's rate and channels as set downstream.
    output: Option<(u32, usize)>,
    /// Opus's samples still to drop at the stream's start (its pre-skip).
    skip: usize,
    errors: u32,
    out: Vec<f32>,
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

/// Whether a decoder other than KompozR's takes a codec's streams (rank marginal or more): remembered per codec.
fn others_decode(f: &Functions, i: usize) -> bool {
    static KNOWN: Mutex<[Option<bool>; ELEMENTS.len()]> = Mutex::new([None; ELEMENTS.len()]);
    if let Some(known) = KNOWN.lock().unwrap_or_else(|e| e.into_inner())[i] {
        return known;
    }
    // SAFETY: the caps made here released here.
    let found = unsafe {
        let caps = (f.gst_caps_from_string)(ELEMENTS[i].caps.as_ptr());
        let (others, _) = decoders_of(f, caps);
        (f.gst_mini_object_unref)(caps);
        others
    };
    KNOWN.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(found);
    found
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
        // (no decoder is left for the stream: told as GStreamer tells a codec it has no decoder of, as the video
        // elements do)
        // SAFETY: the session's pipeline, alive while the element is in it.
        unsafe {
            post_error(
                f,
                pipeline,
                (f.gst_core_error_quark)(),
                CORE_ERROR_MISSING_PLUGIN,
                &format!("no decoder of {} (KompozR's left out: ExtensionRendererMode.OFF)", ELEMENTS[i].codec.mime()),
            )
        };
    }
    if ours {
        OPENED.fetch_add(1, Ordering::Relaxed);
    }
    ours as Gboolean
}

unsafe extern "C" fn start(element: Ptr) -> Gboolean {
    // SAFETY: the element's class read; its state set (the stream lock held).
    unsafe {
        let Some(i) = index_of_class(*(element as *const Ptr)) else { return 0 };
        *state(element) = Some(Box::new(Decoder {
            codec: ELEMENTS[i].codec,
            decoder: None,
            headers: Vec::new(),
            rate: 0,
            channels: 0,
            output: None,
            skip: 0,
            errors: 0,
            out: Vec::new(),
        }));
    }
    1
}

unsafe extern "C" fn stop(element: Ptr) -> Gboolean {
    // SAFETY: the element's state taken and dropped.
    drop(unsafe { state(element).take() });
    1
}

/// Opus's `OpusHead` from the caps' fields (MP4's `dOps` as qtdemux gives it): mapping family 0 and 1 (the
/// latter's stream counts and mapping as the caps say).
///
/// # Safety
/// `st` is a live structure.
unsafe fn opus_head_of(f: &Functions, st: Ptr, rate: u32, channels: usize) -> Vec<u8> {
    let int = |name: &CStr| {
        let mut v: c_int = 0;
        // SAFETY: the caller's structure.
        (unsafe { (f.gst_structure_get_int)(st, name.as_ptr(), &mut v) } != 0).then_some(v)
    };
    let family = int(c"channel-mapping-family").unwrap_or(0).clamp(0, 255) as u8;
    let pre_skip = int(c"pre-skip").unwrap_or(0).clamp(0, 65535) as u16;
    let mut head = b"OpusHead".to_vec();
    head.push(1);
    head.push(channels.clamp(1, 255) as u8);
    head.extend_from_slice(&pre_skip.to_le_bytes());
    head.extend_from_slice(&rate.max(1).to_le_bytes());
    head.extend_from_slice(&0i16.to_le_bytes());
    head.push(family);
    if family != 0 {
        let streams = int(c"stream-count").unwrap_or(1).clamp(1, 255) as u8;
        let coupled = int(c"coupled-count").unwrap_or(0).clamp(0, 255) as u8;
        head.push(streams);
        head.push(coupled);
        // SAFETY: the caller's structure; the array's values read.
        let mapping: Vec<u8> = unsafe {
            let value = (f.gst_structure_get_value)(st, c"channel-mapping".as_ptr());
            if value.is_null() {
                Vec::new()
            } else {
                (0..(f.gst_value_array_get_size)(value))
                    .map(|i| (f.g_value_get_int)((f.gst_value_array_get_value)(value, i)).clamp(0, 255) as u8)
                    .collect()
            }
        };
        head.extend((0..channels).map(|c| mapping.get(c).copied().unwrap_or(c as u8)));
    }
    head
}

/// The configuration of `codec`'s decoder from its headers (`SoundDecoder::new`'s), once they are all there.
fn config_of(codec: SoundCodec, headers: &[Vec<u8>]) -> Option<Vec<u8>> {
    match codec {
        SoundCodec::Vorbis => {
            let packets: Vec<&[u8]> = headers.iter().map(Vec::as_slice).collect();
            (packets.len() >= 3).then(|| kompoz_media_engine::software_video::xiph_lace(&packets[..3]))
        }
        SoundCodec::Opus => headers.iter().find(|h| h.starts_with(b"OpusHead")).cloned(),
        SoundCodec::Flac => {
            // (flacparse's first is Ogg FLAC's mapping header: 0x7F "FLAC", version, header count, then "fLaC" and
            // STREAMINFO; the other metadata blocks follow one a buffer)
            let mut config = Vec::new();
            for h in headers {
                let h = if h.starts_with(b"\x7fFLAC") && h.len() > 9 { &h[9..] } else { &h[..] };
                if config.is_empty() && !h.starts_with(b"fLaC") {
                    config.extend_from_slice(b"fLaC");
                }
                config.extend_from_slice(h);
            }
            // (STREAMINFO, the first block, is all the decoder needs)
            (config.len() >= 4 + 4 + 34).then_some(config)
        }
        // (the magic cookie, the caps' codec_data)
        SoundCodec::Alac => headers.first().filter(|h| !h.is_empty()).cloned(),
        SoundCodec::Mpeg { .. } | SoundCodec::Pcm(_) | SoundCodec::WavPack => Some(Vec::new()),
        // (no element of theirs: KompozR's own engine plays them)
        SoundCodec::Ape | SoundCodec::Dsd => None,
    }
}

/// (stage 21) The caps' `codec_data` buffer (none: no such field).
///
/// # Safety
/// `st` is a live structure.
unsafe fn codec_data(f: &Functions, st: Ptr) -> Option<Vec<u8>> {
    // SAFETY: the caller's structure; its buffer value borrowed and read.
    unsafe {
        let value = (f.gst_structure_get_value)(st, c"codec_data".as_ptr());
        if value.is_null() {
            return None;
        }
        let buffer = (f.g_value_get_boxed)(value);
        (!buffer.is_null()).then(|| bytes_of(f, buffer))
    }
}

/// Makes the decoder from the headers, where they are all there.
fn make_decoder(d: &mut Decoder) {
    let Some(config) = config_of(d.codec, &d.headers) else { return };
    match SoundDecoder::new(d.codec, &config, d.rate, d.channels) {
        Ok(decoder) => {
            if d.codec == SoundCodec::Opus && config.len() >= 12 {
                d.skip = u16::from_le_bytes([config[10], config[11]]) as usize;
            }
            d.decoder = Some(decoder);
        }
        Err(why) => media_log(|| format!("kompoz sound decoder: {why}")),
    }
}

unsafe extern "C" fn set_format(element: Ptr, caps: Ptr) -> Gboolean {
    let f = functions();
    // SAFETY: the element's state (the stream lock held); the caps read.
    unsafe {
        let Some(d) = state(element).as_mut() else { return 0 };
        let st = (f.gst_caps_get_structure)(caps, 0);
        if st.is_null() {
            return 0;
        }
        let (mut rate, mut channels): (c_int, c_int) = (0, 0);
        (f.gst_structure_get_int)(st, c"rate".as_ptr(), &mut rate);
        (f.gst_structure_get_int)(st, c"channels".as_ptr(), &mut channels);
        d.rate = rate.max(0) as u32;
        d.channels = channels.max(0) as usize;
        let mut headers = stream_headers(f, caps);
        if d.codec == SoundCodec::Alac && headers.is_empty() {
            headers.extend(codec_data(f, st));
        }
        if d.codec == SoundCodec::Opus && !headers.iter().any(|h| h.starts_with(b"OpusHead")) {
            headers = vec![opus_head_of(f, st, d.rate.max(48_000), d.channels.max(1))];
        }
        if d.decoder.is_none() || !headers.is_empty() {
            d.headers = headers;
            d.decoder = None;
            make_decoder(d);
        }
    }
    1
}

/// Whether a packet of the stream is one of `codec`'s headers (not sound).
fn is_header(codec: SoundCodec, data: &[u8]) -> bool {
    match codec {
        // (Vorbis's headers are its packets of odd type: 1, 3, 5)
        SoundCodec::Vorbis => data.first().is_some_and(|b| b & 1 == 1),
        SoundCodec::Opus => data.starts_with(b"OpusHead") || data.starts_with(b"OpusTags"),
        // (a frame starts with its sync code, 0xFFF8 or 0xFFF9; anything else is metadata)
        SoundCodec::Flac => data.first() != Some(&0xFF),
        SoundCodec::Mpeg { .. }
        | SoundCodec::Pcm(_)
        | SoundCodec::Alac
        | SoundCodec::WavPack
        | SoundCodec::Ape
        | SoundCodec::Dsd => false,
    }
}

unsafe extern "C" fn handle_frame(element: Ptr, buffer: Ptr) -> c_int {
    let f = functions();
    // SAFETY: the element's state (the stream lock held); the buffer read (not ours); what goes downstream is a
    // buffer made here, given to the base class.
    unsafe {
        // (none: drain — the decoders keep nothing back)
        if buffer.is_null() {
            return FLOW_OK;
        }
        let Some(d) = state(element).as_mut() else { return FLOW_ERROR };
        let data = bytes_of(f, buffer);
        if is_header(d.codec, &data) {
            if d.decoder.is_none() {
                d.headers.push(data);
                make_decoder(d);
            }
            return (f.gst_audio_decoder_finish_frame)(element, std::ptr::null_mut(), 1);
        }
        if d.decoder.is_none() && matches!(d.codec, SoundCodec::Mpeg { .. } | SoundCodec::WavPack) {
            make_decoder(d);
        }
        let Some(decoder) = d.decoder.as_mut() else {
            return decode_error(f, element, "the stream's headers are missing");
        };
        d.out.clear();
        let frames = match decoder.decode(&data, &mut d.out) {
            Ok(n) => {
                d.errors = 0;
                n
            }
            Err(why) => {
                d.errors += 1;
                media_log(|| format!("kompoz sound decoder: {why}"));
                if d.errors >= MAX_ERRORS {
                    return decode_error(f, element, &why);
                }
                0
            }
        };
        let (rate, channels) = (decoder.sample_rate(), decoder.channels().max(1));
        let skip = d.skip.min(frames);
        d.skip -= skip;
        if frames == skip || rate == 0 {
            return (f.gst_audio_decoder_finish_frame)(element, std::ptr::null_mut(), 1);
        }
        if d.output != Some((rate, channels)) {
            let info = (f.gst_audio_info_new)();
            let format = (f.gst_audio_format_from_string)(c"F32LE".as_ptr());
            let positions = POSITIONS.get(channels - 1).map_or(std::ptr::null(), |p| p.as_ptr());
            (f.gst_audio_info_set_format)(info, format, rate as c_int, channels as c_int, positions);
            let ok = (f.gst_audio_decoder_set_output_format)(element, info);
            (f.gst_audio_info_free)(info);
            if ok == 0 {
                return decode_error(f, element, "downstream takes no F32LE");
            }
            d.output = Some((rate, channels));
        }
        let samples = &d.out[skip * channels..frames * channels];
        let out = (f.gst_buffer_new_memdup)(samples.as_ptr() as Ptr, std::mem::size_of_val(samples));
        (f.gst_audio_decoder_finish_frame)(element, out as Ptr, 1)
    }
}

unsafe extern "C" fn flush(element: Ptr, _hard: Gboolean) {
    // SAFETY: the element's state (the stream lock held).
    if let Some(d) = unsafe { state(element) }.as_mut()
        && let Some(decoder) = d.decoder.as_mut()
    {
        decoder.reset();
    }
}

/// Posts a decoding error and fails the stream.
///
/// # Safety
/// `element` is one of the elements.
unsafe fn decode_error(f: &Functions, element: Ptr, why: &str) -> c_int {
    let why = format!("KompozR's decoder couldn't decode the sound: {why}");
    // SAFETY: the caller's element.
    unsafe { post_error(f, element, (f.gst_stream_error_quark)(), STREAM_ERROR_DECODE, &why) };
    FLOW_ERROR
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_make_the_configurations() {
        // (Vorbis: three headers Xiph-laced; FLAC: flacparse's mapping header stripped, "fLaC" kept)
        let vorbis = vec![b"\x01vorbis-id".to_vec(), b"\x03vorbis-c".to_vec(), b"\x05vorbis-setup".to_vec()];
        assert!(config_of(SoundCodec::Vorbis, &vorbis[..2]).is_none());
        let laced = config_of(SoundCodec::Vorbis, &vorbis).expect("three headers");
        assert_eq!(laced[0], 2);
        let mut streaminfo = vec![0x80, 0, 0, 34];
        streaminfo.extend([0; 34]);
        let mut mapping = b"\x7fFLAC\x01\x00\x00\x01fLaC".to_vec();
        mapping.extend(&streaminfo);
        let flac = config_of(SoundCodec::Flac, &[mapping]).expect("STREAMINFO");
        assert!(flac.starts_with(b"fLaC") && flac.len() == 4 + 38);
        assert!(is_header(SoundCodec::Vorbis, b"\x05vorbis") && !is_header(SoundCodec::Vorbis, b"\x00audio"));
        assert!(is_header(SoundCodec::Flac, b"fLaC") && !is_header(SoundCodec::Flac, &[0xFF, 0xF8]));
        assert!(is_header(SoundCodec::Opus, b"OpusTags...") && !is_header(SoundCodec::Opus, &[0xFC, 0]));
    }

    #[test]
    fn wave_orders_are_gstreamers() {
        // (GStreamer's caps name only its own order: each layout's positions ascend)
        for (n, p) in POSITIONS.iter().enumerate().skip(1) {
            assert_eq!(p.len(), n + 1);
            assert!(p.windows(2).all(|w| w[0] < w[1]), "{n}: {p:?}");
        }
    }
}
