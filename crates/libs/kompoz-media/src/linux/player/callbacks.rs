//! decodebin3's inputs and GStreamer's callbacks: the app sinks', the pads' probes, the elements added, the
//! adaptive variants chosen by bitrate, and the audio samples mapped for the level meter.

use super::*;

/// How long an input's end waits for the others to start.
const INPUTS_START: Duration = Duration::from_secs(3);

/// What came through decodebin3's inputs. An input's first buffer unblocks it and removes the inputs that ended by
/// then ("Removing EOS'd stream"), which takes a while as decoders are made: a media read to its end meanwhile (a clip
/// of some seconds) lost its video or audio inputs. Its next seeks were refused or left the sound out, and another
/// selection aborted the process (an assertion in handle_stream_switch). So an input's end waits here until all of them
/// have started.
#[derive(Default)]
pub(super) struct Inputs {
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
    pub(super) fn close(&self) {
        self.lock().closed = true;
        self.changed.notify_all();
    }
}

// ---- GStreamer's callbacks (their user data a `Shared`, alive while the pipeline runs: `release` stops it first) ----

/// # Safety
/// `data` is a live `Shared`.
pub(super) unsafe fn shared<'a>(data: Ptr) -> &'a Shared {
    // SAFETY: the caller's.
    unsafe { &*(data as *const Shared) }
}

pub(super) unsafe extern "C" fn on_video_preroll(sink: Ptr, data: Ptr) -> c_int {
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
pub(super) unsafe extern "C" fn on_video_allocation(_: Ptr, query: Ptr, data: Ptr) -> Gboolean {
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

pub(super) unsafe extern "C" fn on_video_sample(sink: Ptr, data: Ptr) -> c_int {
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

pub(super) unsafe extern "C" fn on_video_event(_: Ptr, info: *mut ProbeInfo, data: Ptr) -> c_uint {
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
pub(super) unsafe extern "C" fn on_native_frame(_pad: Ptr, _info: *mut ProbeInfo, data: Ptr) -> c_uint {
    // SAFETY: the session's shared state, alive while its pipeline runs (it stops first).
    let s = unsafe { shared(data) };
    if s.native_frames.fetch_add(1, Ordering::AcqRel) == 0 {
        media_log(|| "the first frame reached the native layer's sink".into());
        s.stretch_native();
    }
    PROBE_OK
}

pub(super) unsafe extern "C" fn on_text(pad: Ptr, info: *mut ProbeInfo, data: Ptr) -> c_uint {
    // SAFETY: a buffer probe's info: its data a buffer.
    unsafe { shared(data).store_cue(pad, (*info).data as *mut Buffer) };
    PROBE_OK
}

/// The variant (of `(width, height, bitrate, compared bitrate)`s) shown at `shown` whose bitrate is nearest the
/// stream's tagged `bitrate` (the container's own: near the manifest's, rarely equal), so that two variants of one
/// size are told apart; the one of that size alone without tags; none when no variant is that size.
pub(super) fn variant_of_bitrate(variants: &[(i32, i32, u64, u64)], shown: (i32, i32), bitrate: u64) -> Option<usize> {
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
pub(super) unsafe fn pixel_aspect_ratio(f: &Functions, st: Ptr) -> f32 {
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
pub(super) struct MappedFloats {
    f: &'static Functions,
    buffer: *mut Buffer,
    map: MapInfo,
}

impl MappedFloats {
    /// # Safety
    /// `buffer` is a live buffer (writable when `flags` has `MAP_WRITE`) outliving the mapping.
    pub(super) unsafe fn new(f: &'static Functions, buffer: *mut Buffer, flags: c_uint) -> Option<MappedFloats> {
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

    pub(super) fn samples(&mut self) -> &mut [f32] {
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
pub(super) unsafe extern "C" fn on_audio_ahead(pad: Ptr, info: *mut ProbeInfo, data: Ptr) -> c_uint {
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
pub(super) unsafe extern "C" fn on_audio_effects(pad: Ptr, info: *mut ProbeInfo, data: Ptr) -> c_uint {
    // SAFETY: the session's; a probe's info, its data a buffer or an event as its type says; a buffer made writable
    // (a copy when shared) replaces the probe's, which the probe hands on; one only read for the tap is mapped so.
    unsafe {
        let s = shared(data);
        let f = s.f();
        let (kind, object) = ((*info).r#type, (*info).data);
        let mut processor = s.effects_processor.lock().unwrap_or_else(|e| e.into_inner());
        if kind & PROBE_BUFFER != 0 {
            if processor.wants() && !object.is_null() {
                let effects = processor.is_active();
                let buffer = if effects {
                    let writable = (f.gst_mini_object_make_writable)(object) as *mut Buffer;
                    (*info).data = writable as Ptr;
                    writable
                } else {
                    object as *mut Buffer
                };
                let flags = if effects { MAP_READ | MAP_WRITE } else { MAP_READ };
                if let Some(mut mapped) = MappedFloats::new(f, buffer, flags) {
                    if effects {
                        processor.process_f32(mapped.samples());
                    }
                    // (stage 20) What is heard, by its media time (the stream's: what the position says)
                    if processor.tapped().is_some()
                        && let Some((start_us, duration_us)) = s.media_time_us(pad, buffer)
                    {
                        processor.tap_f32(start_us, duration_us, mapped.samples());
                    }
                }
            }
        } else if let Some((channels, rate)) = event_audio_format(f, object) {
            processor.set_format(channels, rate);
        } else if !object.is_null() && (*(object as *const Event)).r#type == EVENT_FLUSH_STOP {
            processor.reset();
            // (stage 20) A seek's flush reached the sound too: what lands a seek of a media without a picture,
            // whose demuxer (wavparse) doesn't keep the seek's number on its flush (the video's probe sees none)
            s.seek_flushed.store(true, Ordering::Release);
        }
    }
    PROBE_OK
}

/// Puts the time stretcher in (pitch kept at rates other than 1) or takes it out (the sink resamples), from an idle
/// probe so no buffer is in flight.
pub(super) unsafe extern "C" fn relink_pitch(_: Ptr, _: *mut ProbeInfo, data: Ptr) -> c_uint {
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
pub(super) unsafe extern "C" fn on_element_added(_: Ptr, _: Ptr, element: Ptr, data: Ptr) {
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
        if name == "urisourcebin" {
            decoders_follow_their_parent(f, element);
        }
        watch_decoders(f, element, data);
    }
}

/// The decodebin3 beside a urisourcebin just added (its uridecodebin3's) brought to the state its parent is going
/// to, before the source streams. uridecodebin3 adds and starts its source in its own change to PAUSED, before its
/// children's: the source's thread could add decodebin3's input (its `identity`) while decodebin3 was still in
/// READY, the input then synced to READY only — its pad flushing, the stream's start, caps and segment decodebin3
/// hands it on lost, the stream never selected and the open stalled with neither media nor an error (more often
/// the shorter the file and the busier the machine).
///
/// # Safety
/// A live element.
unsafe fn decoders_follow_their_parent(f: &Functions, source_bin: Ptr) {
    // SAFETY: the caller's; the parent and each child are got with a reference of ours, released here.
    unsafe {
        let parent = (f.gst_object_get_parent)(source_bin);
        if parent.is_null() {
            return;
        }
        if factory_name(f, parent) == "uridecodebin3" {
            for i in 0..(f.gst_child_proxy_get_children_count)(parent) {
                let child = (f.gst_child_proxy_get_child_by_index)(parent, i);
                if !child.is_null() {
                    if factory_name(f, child) == "decodebin3" {
                        (f.gst_element_sync_state_with_parent)(child);
                    }
                    (f.gst_object_unref)(child);
                }
            }
        }
        (f.gst_object_unref)(parent);
    }
}

/// Watches the inputs of `element` (see [`Inputs`]), or of those in it, if it is a decodebin3: bins come with what they
/// made already in them, which no signal tells.
///
/// # Safety
/// A live element; `data` the session's.
pub(super) unsafe fn watch_decoders(f: &Functions, element: Ptr, data: Ptr) {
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
/// (stage 21) playbin3 is about to finish the current stream (on a streaming thread): the next item queued, if any,
/// becomes its URI, played on without a gap.
pub(super) unsafe extern "C" fn on_about_to_finish(pipeline: Ptr, data: Ptr) {
    // SAFETY: the session's (see above); the pipeline is the playbin3 the signal is of.
    unsafe {
        let s = shared(data);
        let next = {
            let mut st = lock(&s.state);
            let next = st.next_uri.take();
            if next.is_some() {
                st.item_switch = true;
                st.item_uri = next.clone();
            }
            next
        };
        if let Some(uri) = next.and_then(|u| CString::new(u).ok()) {
            media_log(|| format!("about to finish: {} next", uri.to_string_lossy()));
            (s.f().g_object_set)(pipeline, c"uri".as_ptr(), uri.as_ptr(), std::ptr::null::<c_char>());
        }
    }
}

pub(super) unsafe extern "C" fn on_source_setup(_: Ptr, source: Ptr, data: Ptr) {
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
