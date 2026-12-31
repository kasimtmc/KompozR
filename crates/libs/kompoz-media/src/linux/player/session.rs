//! The playback session: the video sinks (X11's, Wayland's, the native surface's) and their cropping, and what the
//! app asks of a session (play, pause, seek, volume, rate, tracks, its position and stats).

use super::*;

/// One opened source: its pipeline and its bus thread.
pub(super) struct GstSession {
    pub(super) shared: Arc<Shared>,
    pub(super) bus_thread: Mutex<Option<std::thread::JoinHandle<()>>>,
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
pub(super) struct NativeSink {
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
pub(super) struct NativeCrop {
    element: usize,
    part: PicturePart,
    cut: (i32, i32, i32, i32),
    pub(super) sink: usize,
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
    pub(super) fn stretch_native(&self) {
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
    pub(super) fn native_sink_ref(&self) -> Ptr {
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
    pub(super) fn remake_native_to_turn(&self) {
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

    fn set_preferred_audio_device(&self, device: Option<&kompoz_audio::AudioDeviceInfo>) -> bool {
        let sh = &self.shared;
        if sh.audio_output.is_null() {
            return false;
        }
        // (pulsesink moves its stream to the sink named: the server's; none: the default, followed)
        let name = device.and_then(|d| CString::new(d.output_address()).ok());
        let pointer = name.as_ref().map_or(std::ptr::null(), |n| n.as_ptr());
        // SAFETY: the sink (owned by the session); `device` a string property (null: unset), copied by the call.
        unsafe { (sh.f().g_object_set)(sh.audio_output, c"device".as_ptr(), pointer, std::ptr::null::<c_char>()) };
        true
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

    fn set_audio_tap(&self, tap: Arc<AudioTap>) -> bool {
        self.shared.effects.set_tap(tap);
        !self.shared.audio_bin.is_null()
    }

    fn heard_time_us(&self) -> Option<i64> {
        let (seeking, target) = {
            let s = lock(&self.shared.state);
            (s.seeking, s.seek_target)
        };
        Some(if seeking { target * 1000 } else { self.shared.query_position_us() })
    }

    fn loops_natively(&self) -> bool {
        true
    }

    /// (stage 21) A media of sound alone (no picture seen), not live, goes on into the next one in its playbin3.
    fn queues_next(&self) -> bool {
        let s = lock(&self.shared.state);
        s.ready
            && !s.live
            && s.reported_width == 0
            && kompoz_media_engine::streaming::streaming_format_for(&self.shared.uri).is_none()
    }

    fn queue_next(&self, uri: &str) {
        let playable = kompoz_media_engine::downloads::playable_uri(uri);
        // (a sound file of KompozR's own engine isn't GStreamer's: opened at the end in a session of its own)
        let next = (!super::own_sound_file(&playable)).then(|| super::engine_uri(self.shared.f(), &playable).0);
        lock(&self.shared.state).next_uri = next;
    }

    fn clear_next(&self) {
        lock(&self.shared.state).next_uri = None;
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
        // thread ended; the events never sent (and a seek held) are ours too.
        unsafe {
            for event in s.outbox.drain(..).chain((s.held_seek != 0).then_some(s.held_seek)) {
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
            if !self.audio_output.is_null() {
                (f.gst_object_unref)(self.audio_output);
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
pub(super) unsafe fn parse_bin(f: &Functions, description: &CStr) -> Ptr {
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
