//! The display: the connection, atoms, windows and their properties, XInput 2's events and devices, selections,
//! XRandR's CRTCs, the event queue, cursors and the keyboard's keymap.

use super::*;

/// A connection to an X server (usable from several threads: the GPU driver's use it too), XInput 2.2 or later on
/// it, X errors ignored; closed when dropped (after everything holding it).
pub struct Display {
    pub(super) x: &'static Xlib,
    pub(super) raw: D,
    pub(super) root: Window,
    xi_opcode: c_int,
    xi_minor: c_int,
    /// XRandR's first event, if it is there.
    randr_event: Option<c_int>,
    /// (stage 19) XFixes' first event, if it is there.
    fixes_event: Option<c_int>,
}

impl Display {
    /// The display `$DISPLAY` names, with XInput 2.2 or later; why not if it can't be had.
    pub fn open() -> Result<Display, String> {
        let x = xlib()?;
        // SAFETY: a plain open of the environment's display (Xlib's threads set up as it was loaded).
        let raw = unsafe { (x.x.open_display)(std::ptr::null()) };
        if raw.is_null() {
            return Err("the X display can't be opened".into());
        }
        // SAFETY: the display is open; the handler only returns 0 (it never unwinds).
        let root = unsafe {
            (x.x.set_error_handler)(Some(ignore_error));
            (x.x.root_window)(raw, (x.x.default_screen)(raw))
        };
        let mut display = Display { x, raw, root, xi_opcode: 0, xi_minor: 0, randr_event: None, fixes_event: None };
        let (mut event, mut error, mut major, mut minor) = (0, 0, 2, 4);
        // SAFETY: the display is open; the out pointers are valid locals; the name a valid C string.
        let xi = unsafe {
            (x.x.query_extension)(raw, c"XInputExtension".as_ptr(), &mut display.xi_opcode, &mut event, &mut error) != 0
                && (x.xi.query_version)(raw, &mut major, &mut minor) == SUCCESS
        };
        if !xi || major < 2 || (major == 2 && minor < 2) {
            return Err("the X server has no XInput 2.2".into());
        }
        display.xi_minor = minor;
        if let Some(rr) = &x.randr {
            let (mut event, mut error) = (0, 0);
            // SAFETY: the display is open; the out pointers are valid locals.
            if unsafe { (rr.query_extension)(raw, &mut event, &mut error) } != 0 {
                display.randr_event = Some(event);
                // SAFETY: as above; the root window is the display's.
                unsafe { (rr.select_input)(raw, root, RR_SCREEN_CHANGE_NOTIFY_MASK | RR_CRTC_CHANGE_NOTIFY_MASK) };
            }
        }
        if let Some(fixes) = &x.fixes {
            let (mut event, mut error) = (0, 0);
            // SAFETY: the display is open; the out pointers are valid locals.
            if unsafe { (fixes.query_extension)(raw, &mut event, &mut error) } != 0 {
                display.fixes_event = Some(event);
            }
        }
        Ok(display)
    }

    pub fn root(&self) -> Window {
        self.root
    }

    /// XInput 2's minor version (2 to 4: touchpad pinches from 4).
    pub fn xi_minor(&self) -> i32 {
        self.xi_minor
    }

    /// The connection's socket (what the loop polls).
    pub fn connection_fd(&self) -> RawFd {
        // SAFETY: the display is open.
        unsafe { (self.x.x.connection_number)(self.raw) }
    }

    /// Whether the server closed the connection (its socket at its end): POLLHUP, told without reading.
    pub fn connection_closed(&self) -> bool {
        let mut byte = 0u8;
        // SAFETY: a peek of one byte into a valid local from the display's open socket, not waiting: nothing is
        // taken from Xlib's stream.
        let n = unsafe {
            libc::recv(self.connection_fd(), (&mut byte as *mut u8).cast(), 1, libc::MSG_PEEK | libc::MSG_DONTWAIT)
        };
        if n == 0 {
            return true;
        }
        n < 0 && {
            let e = std::io::Error::last_os_error();
            !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted)
        }
    }

    /// The atoms named `names`, made if they aren't (in one request).
    pub fn intern_atoms(&self, names: &[&CStr]) -> Vec<Atom> {
        let mut pointers: Vec<*mut c_char> = names.iter().map(|n| n.as_ptr().cast_mut()).collect();
        let mut atoms = vec![NONE; names.len()];
        // SAFETY: `pointers` are valid C strings (Xlib only reads them), `atoms` as many writable atoms.
        unsafe {
            (self.x.x.intern_atoms)(self.raw, pointers.as_mut_ptr(), names.len() as c_int, 0, atoms.as_mut_ptr())
        };
        atoms
    }

    /// The atom named `name`, made if it isn't (NONE for a name with a NUL).
    pub fn intern_atom(&self, name: &str) -> Atom {
        match std::ffi::CString::new(name) {
            Ok(name) => self.intern_atoms(&[name.as_c_str()])[0],
            Err(_) => NONE,
        }
    }

    /// `atom`'s name; none for an atom that isn't one (its error ignored).
    pub fn atom_name(&self, atom: Atom) -> Option<String> {
        if atom == NONE {
            return None;
        }
        // SAFETY: the display is open; the result is Xlib's allocation (or null for a bad atom), read then freed.
        unsafe {
            let name = (self.x.x.get_atom_name)(self.raw, atom);
            if name.is_null() {
                return None;
            }
            let owned = CStr::from_ptr(name).to_string_lossy().into_owned();
            (self.x.x.free)(name.cast());
            Some(owned)
        }
    }

    /// A top-level window of `width` by `height` pixels, the screen's visual, its contents kept at the top left
    /// while it is resized, `events` selected on it; none if it can't be made.
    /// A top-level window of the screen's 32-bit TrueColor visual (its pixels' alpha what a compositing manager
    /// shows the window with: a transparent window's), with a colormap of its own; its border and background
    /// transparent black. None where the screen has no such visual (or it can't be made).
    pub fn create_argb_window(&self, width: u32, height: u32, events: c_long) -> Option<(Window, Colormap)> {
        // SAFETY: an all-zero XVisualInfo is a valid one.
        let mut info: XVisualInfo = unsafe { std::mem::zeroed() };
        // SAFETY: the display is open; `info` a valid out struct.
        if unsafe { (self.x.x.match_visual_info)(self.raw, self.screen(), 32, TRUE_COLOR, &mut info) } == 0 {
            return None;
        }
        // SAFETY: the display is open; the visual is the screen's (just matched).
        let colormap = unsafe { (self.x.x.create_colormap)(self.raw, self.root, info.visual, ALLOC_NONE) };
        // SAFETY: an all-zero XSetWindowAttributes is a valid one (only the fields the mask names are read).
        let mut attributes: XSetWindowAttributes = unsafe { std::mem::zeroed() };
        attributes.event_mask = events;
        attributes.bit_gravity = NORTH_WEST_GRAVITY;
        attributes.colormap = colormap;
        let mask = CW_EVENT_MASK | CW_BIT_GRAVITY | CW_COLORMAP | CW_BORDER_PIXEL | CW_BACK_PIXEL;
        // SAFETY: the display is open; `attributes` valid for the fields the mask names; the visual the screen's,
        // its depth 32 (a window of another visual than its parent's needs its own colormap and border pixel).
        let w = unsafe {
            (self.x.x.create_window)(
                self.raw,
                self.root,
                0,
                0,
                width.max(1),
                height.max(1),
                0,
                32,
                INPUT_OUTPUT,
                info.visual,
                mask,
                &mut attributes,
            )
        };
        if w == NONE {
            self.free_colormap(colormap);
            return None;
        }
        Some((w, colormap))
    }

    /// A colormap made for a window let go (after the window).
    pub fn free_colormap(&self, colormap: Colormap) {
        if colormap != NONE {
            // SAFETY: the display is open; made on it, not used after.
            unsafe { (self.x.x.free_colormap)(self.raw, colormap) };
        }
    }

    pub fn create_window(&self, width: u32, height: u32, events: c_long) -> Option<Window> {
        // SAFETY: an all-zero XSetWindowAttributes is a valid one (only the fields the mask names are read).
        let mut attributes: XSetWindowAttributes = unsafe { std::mem::zeroed() };
        attributes.event_mask = events;
        attributes.bit_gravity = NORTH_WEST_GRAVITY;
        // SAFETY: the display is open; `attributes` is valid for the fields the mask names; the visual is the
        // parent's (null: CopyFromParent).
        let w = unsafe {
            (self.x.x.create_window)(
                self.raw,
                self.root,
                0,
                0,
                width.max(1),
                height.max(1),
                0,
                COPY_FROM_PARENT,
                INPUT_OUTPUT,
                std::ptr::null_mut(),
                CW_EVENT_MASK | CW_BIT_GRAVITY,
                &mut attributes,
            )
        };
        (w != NONE).then_some(w)
    }

    /// (stage 17 V7) A child window of `parent`'s (a native layer's), black, taking no events, unmapped.
    pub fn create_child_window(&self, parent: Window) -> Option<Window> {
        // SAFETY: an all-zero XSetWindowAttributes is a valid one (only the fields the mask names are read).
        let mut attributes: XSetWindowAttributes = unsafe { std::mem::zeroed() };
        attributes.background_pixel = 0;
        attributes.bit_gravity = NORTH_WEST_GRAVITY;
        // SAFETY: the display is open; `parent` is the app's window; the visual is the parent's.
        let w = unsafe {
            (self.x.x.create_window)(
                self.raw,
                parent,
                0,
                0,
                1,
                1,
                0,
                COPY_FROM_PARENT,
                INPUT_OUTPUT,
                std::ptr::null_mut(),
                CW_BACK_PIXEL | CW_BIT_GRAVITY,
                &mut attributes,
            )
        };
        (w != NONE).then_some(w)
    }

    /// (stage 17 V7) `window` placed (its parent's pixels), mapped and raised over its siblings.
    pub fn place_child(&self, window: Window, x: i32, y: i32, width: u32, height: u32) {
        // SAFETY: the display is open.
        unsafe {
            (self.x.x.move_resize_window)(self.raw, window, x, y, width.max(1), height.max(1));
            (self.x.x.map_window)(self.raw, window);
            (self.x.x.raise_window)(self.raw, window);
        }
    }

    /// (stage 17 V7) `window` hidden.
    pub fn unmap_window(&self, window: Window) {
        // SAFETY: the display is open.
        unsafe { (self.x.x.unmap_window)(self.raw, window) };
    }

    /// (stage 17 V7) `window`'s outline: the rectangles (its pixels). Whether it could be set.
    pub fn set_shape_rectangles(&self, window: Window, rects: &[(i32, i32, u32, u32)]) -> bool {
        let Some(shape) = self.x.shape.as_ref().filter(|_| self.has_shapes()) else { return false };
        let mut list: Vec<XRectangle> = rects
            .iter()
            .map(|&(x, y, w, h)| XRectangle { x: x as i16, y: y as i16, width: w as u16, height: h as u16 })
            .collect();
        // SAFETY: the display is open; the rectangles are a valid array of `len` of them.
        unsafe {
            (shape.combine_rectangles)(
                self.raw,
                window,
                SHAPE_BOUNDING,
                0,
                0,
                list.as_mut_ptr(),
                list.len() as c_int,
                SHAPE_SET,
                UNSORTED,
            )
        };
        true
    }

    /// (stage 20) `window`'s input: the rectangles `rects` alone (`x, y, width, height`: the pointer elsewhere goes
    /// to what is under the window), or (none) all of it again. Whether it could be set.
    pub fn set_input_shape(&self, window: Window, rects: Option<&[(i32, i32, u32, u32)]>) -> bool {
        let Some(shape) = self.x.shape.as_ref().filter(|_| self.has_shapes()) else { return false };
        match rects {
            Some(rects) => {
                let mut list: Vec<XRectangle> = rects
                    .iter()
                    .map(|&(x, y, w, h)| XRectangle { x: x as i16, y: y as i16, width: w as u16, height: h as u16 })
                    .collect();
                // SAFETY: the display is open; the rectangles are a valid array of `len` of them.
                unsafe {
                    (shape.combine_rectangles)(
                        self.raw,
                        window,
                        SHAPE_INPUT,
                        0,
                        0,
                        list.as_mut_ptr(),
                        list.len() as c_int,
                        SHAPE_SET,
                        UNSORTED,
                    )
                };
            }
            // SAFETY: the display is open; no mask: the default input (all of the window).
            None => unsafe { (shape.combine_mask)(self.raw, window, SHAPE_INPUT, 0, 0, 0, SHAPE_SET) },
        }
        true
    }

    pub fn destroy_window(&self, window: Window) {
        // SAFETY: the display is open (a window not there is an X error, ignored).
        unsafe { (self.x.x.destroy_window)(self.raw, window) };
    }

    pub fn map_window(&self, window: Window) {
        // SAFETY: as above.
        unsafe { (self.x.x.map_window)(self.raw, window) };
    }

    pub fn resize_window(&self, window: Window, width: u32, height: u32) {
        // SAFETY: as above.
        unsafe { (self.x.x.resize_window)(self.raw, window, width.max(1), height.max(1)) };
    }

    pub fn flush(&self) {
        // SAFETY: the display is open.
        unsafe { (self.x.x.flush)(self.raw) };
    }

    /// Replaces `window`'s `property` with 8-bit items (text) of type `kind`.
    pub fn set_property_8(&self, window: Window, property: Atom, kind: Atom, bytes: &[u8]) {
        // SAFETY: `bytes` is `len` readable bytes (format 8), copied by Xlib into the request.
        unsafe {
            (self.x.x.change_property)(
                self.raw,
                window,
                property,
                kind,
                8,
                PROP_MODE_REPLACE,
                bytes.as_ptr(),
                bytes.len().min(c_int::MAX as usize) as c_int,
            )
        };
    }

    /// Replaces `window`'s `property` with 32-bit items (atoms, numbers: longs, as Xlib takes them) of type `kind`.
    pub fn set_property_32(&self, window: Window, property: Atom, kind: Atom, items: &[c_long]) {
        // SAFETY: `items` is `len` readable longs (format 32: Xlib reads longs), copied into the request.
        unsafe {
            (self.x.x.change_property)(
                self.raw,
                window,
                property,
                kind,
                32,
                PROP_MODE_REPLACE,
                items.as_ptr().cast(),
                items.len() as c_int,
            )
        };
    }

    pub fn delete_property(&self, window: Window, property: Atom) {
        // SAFETY: the display is open.
        unsafe { (self.x.x.delete_property)(self.raw, window, property) };
    }

    /// `window`'s `property`, all of it (deleted after if `delete`); none if it isn't there.
    pub fn property(&self, window: Window, property: Atom, delete: bool) -> Option<Property> {
        let (mut kind, mut format, mut count, mut after) = (NONE, 0, 0 as c_ulong, 0 as c_ulong);
        let mut data: *mut c_uchar = std::ptr::null_mut();
        // SAFETY: the display is open; the out pointers are valid locals; `data` is set to Xlib's allocation (or
        // null), freed below.
        let status = unsafe {
            (self.x.x.get_window_property)(
                self.raw,
                window,
                property,
                0,
                0x1fff_ffff,
                Bool::from(delete),
                ANY_PROPERTY_TYPE,
                &mut kind,
                &mut format,
                &mut count,
                &mut after,
                &mut data,
            )
        };
        let unit = if format == 32 { std::mem::size_of::<c_long>() } else { (format / 8).max(0) as usize };
        let bytes = if data.is_null() || status != SUCCESS || kind == NONE {
            None
        } else {
            // SAFETY: Xlib's buffer holds `count` items of `unit` bytes each.
            Some(unsafe { std::slice::from_raw_parts(data, count as usize * unit) }.to_vec())
        };
        if !data.is_null() {
            // SAFETY: Xlib's allocation, freed once, not used after.
            unsafe { (self.x.x.free)(data.cast()) };
        }
        if status != SUCCESS || kind == NONE {
            return None;
        }
        Some(Property { kind, format, bytes: bytes.unwrap_or_default() })
    }

    /// The window manager's protocols `window` takes part in (`WM_PROTOCOLS`).
    pub fn set_wm_protocols(&self, window: Window, protocols: &[Atom]) {
        let mut protocols = protocols.to_vec();
        // SAFETY: `protocols` is `len` atoms, read by Xlib only.
        unsafe { (self.x.x.set_wm_protocols)(self.raw, window, protocols.as_mut_ptr(), protocols.len() as c_int) };
    }

    /// `WM_CLASS`: its instance's name and its class.
    pub fn set_class_hint(&self, window: Window, name: &CStr, class: &CStr) {
        let mut hint = XClassHint { res_name: name.as_ptr().cast_mut(), res_class: class.as_ptr().cast_mut() };
        // SAFETY: `hint` holds valid C strings that Xlib only reads, for the call.
        unsafe { (self.x.x.set_class_hint)(self.raw, window, &mut hint) };
    }

    pub fn select_input(&self, window: Window, events: c_long) {
        // SAFETY: the display is open.
        unsafe { (self.x.x.select_input)(self.raw, window, events) };
    }

    /// XInput 2's events `types` of `device` (`XIAllDevices`, `XIAllMasterDevices`) selected on `window`.
    pub fn xi_select_events(&self, window: Window, device: c_int, types: &[c_int]) {
        let mut mask = [0u8; XI_MASK_LEN];
        for &t in types {
            mask[(t >> 3) as usize] |= 1 << (t & 7);
        }
        let mut m = XiEventMask { deviceid: device, mask_len: XI_MASK_LEN as c_int, mask: mask.as_mut_ptr() };
        // SAFETY: `m` points at `mask`, alive for the call.
        unsafe { (self.x.xi.select_events)(self.raw, window, &mut m, 1) };
    }

    /// The devices XInput 2 knows, with their scroll valuators and whether they are touch screens.
    pub fn xi_devices(&self) -> Vec<DeviceInfo> {
        let mut count = 0;
        // SAFETY: the display is open; `count` a valid local.
        let devices = unsafe { (self.x.xi.query_device)(self.raw, XI_ALL_DEVICES, &mut count) };
        if devices.is_null() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for i in 0..count.max(0) as usize {
            // SAFETY: libXi's array holds `count` device infos.
            let d = unsafe { &*devices.add(i) };
            let mut info = DeviceInfo { id: d.deviceid, use_: d.use_, scroll: Vec::new(), direct_touch: false };
            for c in 0..d.num_classes.max(0) as usize {
                // SAFETY: the device's `num_classes` class pointers, each to a class info whose type says its struct.
                let class = unsafe { *d.classes.add(c) };
                if class.is_null() {
                    continue;
                }
                // SAFETY: as above.
                match unsafe { (*class).type_ } {
                    XI_SCROLL_CLASS => {
                        // SAFETY: a scroll class's info is an XIScrollClassInfo.
                        let s = unsafe { &*class.cast::<XiScrollClassInfo>() };
                        let increment = if s.increment != 0.0 { s.increment } else { 1.0 };
                        info.scroll.push((
                            s.number.max(0) as usize,
                            s.scroll_type == XI_SCROLL_TYPE_VERTICAL,
                            increment,
                        ));
                    }
                    XI_TOUCH_CLASS => {
                        // SAFETY: a touch class's info is an XITouchClassInfo.
                        let t = unsafe { &*class.cast::<XiTouchClassInfo>() };
                        info.direct_touch |= t.mode == XI_DIRECT_TOUCH;
                    }
                    _ => {}
                }
            }
            out.push(info);
        }
        // SAFETY: libXi's array, freed once, not used after.
        unsafe { (self.x.xi.free_device_info)(devices) };
        out
    }

    /// The XInput 2 event `e` is, if it is one: its data fetched, read and freed.
    pub fn xi_event(&self, e: &XEvent) -> Option<XiEvent> {
        self.xi_event_in(e).map(|(event, _)| event)
    }

    /// The same, with the window it is for (its `event` window; none for the devices' hierarchy).
    pub fn xi_event_in(&self, e: &XEvent) -> Option<(XiEvent, Window)> {
        if e.kind() != GENERIC_EVENT {
            return None;
        }
        // SAFETY: a GenericEvent is an XGenericEventCookie.
        let mut cookie = unsafe { e.0.cookie };
        if cookie.extension != self.xi_opcode {
            return None;
        }
        // SAFETY: the cookie of an event read from this display; its data, once got, is freed below.
        if unsafe { (self.x.x.get_event_data)(self.raw, &mut cookie) } == 0 || cookie.data.is_null() {
            return Some((XiEvent::Other, NONE));
        }
        // SAFETY: libXi's data for the cookie's event type is the struct XInput2.h gives that type.
        let decoded = unsafe { (decode_xi(cookie.evtype, cookie.data), xi_window(cookie.evtype, cookie.data)) };
        // SAFETY: the data got above, freed once.
        unsafe { (self.x.x.free_event_data)(self.raw, &mut cookie) };
        Some(decoded)
    }

    /// (stage 19) Whether the server tells the selections' changes (XFixes).
    pub fn follows_selections(&self) -> bool {
        self.fixes_event.is_some()
    }

    /// (stage 19) `selection`'s changes told (`on`: a [`selection_changed`](Display::selection_changed) event each
    /// time its owner changes, its window goes or its client closes), or no longer. Nothing without XFixes.
    ///
    /// In effect when it returns: a round trip, not a flush alone, as the server may handle another client's
    /// requests sent after a flush (a new owner) before this one, telling a change after the watch ended or missing
    /// the first one after it began.
    pub fn follow_selection(&self, selection: Atom, on: bool) {
        let Some(fixes) = self.x.fixes.as_ref().filter(|_| self.fixes_event.is_some()) else { return };
        let mask = if on { XFIXES_SELECTION_MASKS } else { 0 };
        // SAFETY: the display is open, XFixes on it; the root window is its.
        unsafe { (fixes.select_selection_input)(self.raw, self.root, selection, mask) };
        self.sync();
    }

    /// (stage 19) The selection `e` tells changed (XFixes' selection notify), and when; none if it isn't one.
    pub fn selection_changed(&self, e: &XEvent) -> Option<(Atom, Time)> {
        let base = self.fixes_event?;
        if e.kind() != base + XFIXES_SELECTION_NOTIFY {
            return None;
        }
        // SAFETY: an event of XFixes' selection notify type is that struct.
        let notify = unsafe { e.0.fixes_selection };
        Some((notify.selection, notify.selection_timestamp))
    }

    /// Whether `e` is XRandR's (the screen's configuration or a CRTC changed).
    pub fn is_randr_event(&self, e: &XEvent) -> bool {
        self.randr_event.is_some_and(|base| e.kind() == base + RR_SCREEN_CHANGE_NOTIFY || e.kind() == base + RR_NOTIFY)
    }

    /// The primary output's CRTC (XRandR's `XRRGetOutputPrimary`, its output's CRTC); none without XRandR, with no
    /// primary set or with one showing nothing.
    pub fn primary_crtc(&self) -> Option<Crtc> {
        let (Some(rr), Some(_)) = (&self.x.randr, self.randr_event) else { return None };
        // SAFETY: the display is open, XRandR on it; the root window is its.
        let primary = unsafe { (rr.get_output_primary)(self.raw, self.root) };
        if primary == NONE {
            return None;
        }
        // SAFETY: as above.
        let resources = unsafe { (rr.get_screen_resources_current)(self.raw, self.root) };
        if resources.is_null() {
            return None;
        }
        // SAFETY: the resources and an output id of the server's; the info is freed below.
        let output = unsafe { (rr.get_output_info)(self.raw, resources, primary) };
        let mut crtc_id = NONE;
        if !output.is_null() {
            // SAFETY: libXrandr's info, alive until freed.
            crtc_id = unsafe { (*output).crtc };
            // SAFETY: freed once, not used after.
            unsafe { (rr.free_output_info)(output) };
        }
        let mut found = None;
        if crtc_id != NONE {
            // SAFETY: the resources are alive; the info is freed below.
            let info = unsafe { (rr.get_crtc_info)(self.raw, resources, crtc_id) };
            if !info.is_null() {
                // SAFETY: libXrandr's info, alive until freed.
                let c = unsafe { &*info };
                let mode = (c.mode != NONE).then_some((0, 0, 0, 0));
                found = Some(Crtc { x: c.x, y: c.y, width: c.width, height: c.height, mode });
                // SAFETY: freed once, not used after.
                unsafe { (rr.free_crtc_info)(info) };
            }
        }
        // SAFETY: as above.
        unsafe { (rr.free_screen_resources)(resources) };
        found
    }

    /// `window` moved and resized (its parent's pixels), without mapping or raising it.
    pub fn move_resize(&self, window: Window, x: i32, y: i32, width: u32, height: u32) {
        // SAFETY: the display is open.
        unsafe { (self.x.x.move_resize_window)(self.raw, window, x, y, width.max(1), height.max(1)) };
    }

    /// The screen's CRTCs (XRandR's; none without it).
    pub fn crtcs(&self) -> Vec<Crtc> {
        let (Some(rr), Some(_)) = (&self.x.randr, self.randr_event) else { return Vec::new() };
        // SAFETY: the display is open, XRandR on it; the root window is its.
        let resources = unsafe { (rr.get_screen_resources_current)(self.raw, self.root) };
        if resources.is_null() {
            return Vec::new();
        }
        // SAFETY: libXrandr's resources, alive until freed below.
        let r = unsafe { &*resources };
        let modes: &[XrrModeInfo] = if r.modes.is_null() || r.nmode <= 0 {
            &[]
        } else {
            // SAFETY: `nmode` modes there.
            unsafe { std::slice::from_raw_parts(r.modes, r.nmode as usize) }
        };
        let mut out = Vec::new();
        for i in 0..r.ncrtc.max(0) as usize {
            // SAFETY: `ncrtc` CRTC ids there.
            let id = unsafe { *r.crtcs.add(i) };
            // SAFETY: the display, the resources and a CRTC of theirs; the info is freed below.
            let crtc = unsafe { (rr.get_crtc_info)(self.raw, resources, id) };
            if crtc.is_null() {
                continue;
            }
            // SAFETY: libXrandr's info, alive until freed below.
            let c = unsafe { &*crtc };
            let mode = (c.mode != NONE)
                .then(|| modes.iter().find(|m| m.id == c.mode))
                .flatten()
                .map(|m| (m.dot_clock, m.h_total, m.v_total, m.mode_flags));
            out.push(Crtc { x: c.x, y: c.y, width: c.width, height: c.height, mode });
            // SAFETY: freed once, not used after.
            unsafe { (rr.free_crtc_info)(crtc) };
        }
        // SAFETY: as above.
        unsafe { (rr.free_screen_resources)(resources) };
        out
    }

    /// How many events are waiting (read from the connection if none are queued).
    pub fn pending(&self) -> i32 {
        // SAFETY: the display is open.
        unsafe { (self.x.x.pending)(self.raw) }
    }

    /// The next event (waiting for one if none is queued).
    pub fn next_event(&self) -> XEvent {
        let mut e = XEvent::zeroed();
        // SAFETY: `e` is a writable XEvent.
        unsafe { (self.x.x.next_event)(self.raw, &mut e.0) };
        e
    }

    /// Whether the input method took `e` (it is then not the app's).
    pub fn filter_event(&self, e: &mut XEvent) -> bool {
        // SAFETY: an event read from this display; None: the input context's focus window.
        unsafe { (self.x.x.filter_event)(&mut e.0, NONE) != 0 }
    }

    /// The first queued event `matches` takes, taken out of the queue (the others stay); none yet.
    pub fn check_if_event(&self, matches: &mut dyn FnMut(&XEvent) -> bool) -> Option<XEvent> {
        unsafe extern "C" fn trampoline(_: *mut RawDisplay, e: *mut RawEvent, arg: XPointer) -> Bool {
            // SAFETY: `arg` is the `&mut &mut dyn FnMut` check_if_event passed, alive for its call; `e` an event of
            // Xlib's queue, an XEvent (XEvent is RawEvent, transparent).
            let (f, e) = unsafe { (&mut *arg.cast::<&mut dyn FnMut(&XEvent) -> bool>(), &*e.cast::<XEvent>()) };
            // (Never unwinding into Xlib.)
            Bool::from(std::panic::catch_unwind(AssertUnwindSafe(|| f(e))).unwrap_or(false))
        }
        let mut e = XEvent::zeroed();
        let mut f: &mut dyn FnMut(&XEvent) -> bool = matches;
        // SAFETY: the predicate gets `&mut f`, alive for the call; Xlib calls it only during it.
        let found = unsafe {
            (self.x.x.check_if_event)(
                self.raw,
                &mut e.0,
                Some(trampoline),
                (&mut f as *mut &mut dyn FnMut(&XEvent) -> bool).cast(),
            )
        };
        (found != 0).then_some(e)
    }

    /// `window`'s position in `to` (the root window: on the screen); none if they aren't on one screen.
    pub fn translate_coordinates(&self, from: Window, to: Window, x: i32, y: i32) -> Option<(i32, i32)> {
        let (mut tx, mut ty, mut child) = (0, 0, NONE);
        // SAFETY: the out pointers are valid locals.
        let same = unsafe { (self.x.x.translate_coordinates)(self.raw, from, to, x, y, &mut tx, &mut ty, &mut child) };
        (same != 0).then_some((tx, ty))
    }

    /// Sends a client message (format 32) to `destination` about `window`, to the clients selecting `mask` there
    /// (none: its owner).
    pub fn send_client_message(
        &self,
        destination: Window,
        window: Window,
        kind: Atom,
        data: [c_long; 5],
        mask: c_long,
    ) {
        let mut e = XEvent::zeroed();
        e.0.client = XClientMessageEvent {
            type_: CLIENT_MESSAGE,
            serial: 0,
            send_event: 1,
            display: self.raw,
            window,
            message_type: kind,
            format: 32,
            data,
        };
        // SAFETY: a filled client message event, read by Xlib only.
        unsafe { (self.x.x.send_event)(self.raw, destination, 0, mask, &mut e.0) };
    }

    /// Tells `requestor` its selection request was answered into `property` (none: refused).
    pub fn send_selection_notify(&self, requestor: Window, selection: Atom, target: Atom, property: Atom, time: Time) {
        let mut e = XEvent::zeroed();
        e.0.selection = XSelectionEvent {
            type_: SELECTION_NOTIFY,
            serial: 0,
            send_event: 1,
            display: self.raw,
            requestor,
            selection,
            target,
            property,
            time,
        };
        // SAFETY: a filled selection event, read by Xlib only.
        unsafe { (self.x.x.send_event)(self.raw, requestor, 0, NO_EVENT_MASK, &mut e.0) };
    }

    pub fn set_selection_owner(&self, selection: Atom, owner: Window, time: Time) {
        // SAFETY: the display is open.
        unsafe { (self.x.x.set_selection_owner)(self.raw, selection, owner, time) };
    }

    pub fn selection_owner(&self, selection: Atom) -> Window {
        // SAFETY: the display is open.
        unsafe { (self.x.x.get_selection_owner)(self.raw, selection) }
    }

    /// Asks `selection`'s owner for it as `target`, into `requestor`'s `property`.
    pub fn convert_selection(&self, selection: Atom, target: Atom, property: Atom, requestor: Window, time: Time) {
        // SAFETY: the display is open.
        unsafe { (self.x.x.convert_selection)(self.raw, selection, target, property, requestor, time) };
    }

    /// The most a request carries, in bytes (BIG-REQUESTS' if the server has it).
    pub fn max_request_bytes(&self) -> usize {
        // SAFETY: the display is open.
        let most = unsafe {
            let extended = (self.x.x.extended_max_request_size)(self.raw);
            if extended > 0 { extended } else { (self.x.x.max_request_size)(self.raw) }
        };
        most.max(0) as usize * 4
    }

    /// A held key's repeats come as presses alone (no release between them).
    pub fn set_detectable_auto_repeat(&self) {
        // SAFETY: the display is open; the "supported" result isn't asked for.
        unsafe { (self.x.x.xkb_set_detectable_auto_repeat)(self.raw, 1, std::ptr::null_mut()) };
    }

    /// Xlib's keyboard mapping read again after a `MappingNotify` `e`.
    pub fn refresh_keyboard_mapping(&self, e: &XEvent) {
        if e.kind() != MAPPING_NOTIFY {
            return;
        }
        // SAFETY: a MappingNotify is an XMappingEvent.
        let mut mapping = unsafe { e.0.mapping };
        // SAFETY: a mapping event read from this display.
        unsafe { (self.x.x.refresh_keyboard_mapping)(&mut mapping) };
    }

    /// The keysym of `key` at `index` of its core mapping (0: unshifted).
    pub fn lookup_keysym(&self, key: &KeyEvent, index: i32) -> KeySym {
        let mut k = key.0;
        // SAFETY: a key event of this display's.
        unsafe { (self.x.x.lookup_keysym)(&mut k, index) }
    }

    /// What `key` types without an input method (Xlib's Latin-1 lookup), as UTF-8.
    pub fn lookup_latin1(&self, key: &KeyEvent) -> String {
        let mut k = key.0;
        let mut buffer = [0u8; 64];
        let mut sym: KeySym = 0;
        // SAFETY: a key event of this display's; the buffer is 64 writable bytes; no compose status.
        let n = unsafe {
            (self.x.x.lookup_string)(
                &mut k,
                buffer.as_mut_ptr().cast(),
                buffer.len() as c_int,
                &mut sym,
                std::ptr::null_mut(),
            )
        };
        buffer[..n.clamp(0, 64) as usize].iter().map(|&b| char::from(b)).collect()
    }

    /// The cursor shape `shape` of X's cursor font.
    pub fn font_cursor(&self, shape: c_uint) -> Cursor {
        // SAFETY: the display is open.
        unsafe { (self.x.x.create_font_cursor)(self.raw, shape) }
    }

    /// (stage 20) A cursor showing nothing (a 1 by 1 bitmap with nothing set in its mask): a window's own, so that
    /// the pointer is hidden over that window alone (not XFixes' hiding of it everywhere).
    pub fn empty_cursor(&self, window: Window) -> Cursor {
        let bits = [0u8; 1];
        // SAFETY: the display is open, `window` its; the bitmap's data lives through the call; the pixmap freed
        // once the cursor holds it.
        unsafe {
            let bitmap = (self.x.x.create_bitmap_from_data)(self.raw, window, bits.as_ptr().cast(), 1, 1);
            if bitmap == NONE {
                return NONE;
            }
            let (mut fg, mut bg) = (XColor::default(), XColor::default());
            let cursor = (self.x.x.create_pixmap_cursor)(self.raw, bitmap, bitmap, &mut fg, &mut bg, 0, 0);
            (self.x.x.free_pixmap)(self.raw, bitmap);
            cursor
        }
    }

    /// The desktop theme's cursor named `name` (libXcursor's); none without it.
    pub fn theme_cursor(&self, name: &CStr) -> Option<Cursor> {
        let load = self.x.xcursor_load?;
        // SAFETY: the display is open; `name` a valid C string.
        let c = unsafe { load(self.raw, name.as_ptr()) };
        (c != NONE).then_some(c)
    }

    pub fn define_cursor(&self, window: Window, cursor: Cursor) {
        // SAFETY: the display is open.
        unsafe { (self.x.x.define_cursor)(self.raw, window, cursor) };
    }

    pub fn free_cursor(&self, cursor: Cursor) {
        // SAFETY: the display is open; a cursor made on it.
        unsafe { (self.x.x.free_cursor)(self.raw, cursor) };
    }

    /// The core keyboard's keymap and a state following it, through xkbcommon-x11 (on the connection's xcb side:
    /// libX11-xcb), if they can be had.
    pub fn keyboard_keymap(&self, context: &Context) -> Option<(Keymap, KeyboardState)> {
        let get = self.x.xcb_connection?;
        // SAFETY: the display is open; its xcb connection lives as long as it.
        let connection = unsafe { get(self.raw) };
        if connection.is_null() {
            return None;
        }
        // SAFETY: the connection is live (the display is open while `self` is borrowed); the extension is set up on
        // it before the device is asked for.
        unsafe {
            context.x11_setup_xkb_extension(connection)?;
            let device = context.x11_core_keyboard(connection)?;
            context.x11_keymap(connection, device)
        }
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        // SAFETY: the display, closed once; nothing made on it is used after (its holders are gone: they hold it).
        unsafe { (self.x.x.close_display)(self.raw) };
    }
}

/// The window an XInput 2 event is for (its `event`; none for the hierarchy and the others).
///
/// # Safety
/// As [`decode_xi`]'s.
unsafe fn xi_window(evtype: c_int, data: *mut c_void) -> Window {
    match evtype {
        XI_MOTION | XI_BUTTON_PRESS | XI_BUTTON_RELEASE | XI_TOUCH_BEGIN | XI_TOUCH_UPDATE | XI_TOUCH_END => {
            // SAFETY: these types' data is an XIDeviceEvent (the caller's word).
            unsafe { (*data.cast::<XiDeviceEvent>()).event }
        }
        // SAFETY: these types' data is an XIEnterEvent.
        XI_ENTER | XI_LEAVE => unsafe { (*data.cast::<XiEnterEvent>()).event },
        XI_GESTURE_PINCH_BEGIN | XI_GESTURE_PINCH_UPDATE | XI_GESTURE_PINCH_END => {
            // SAFETY: these types' data is an XIGesturePinchEvent.
            unsafe { (*data.cast::<XiGesturePinchEvent>()).event }
        }
        _ => NONE,
    }
}

/// An XInput 2 event's parts.
///
/// # Safety
/// `data` must be libXi's data for an event of type `evtype`.
unsafe fn decode_xi(evtype: c_int, data: *mut c_void) -> XiEvent {
    match evtype {
        XI_HIERARCHY_CHANGED => XiEvent::Hierarchy,
        XI_MOTION | XI_BUTTON_PRESS | XI_BUTTON_RELEASE | XI_TOUCH_BEGIN | XI_TOUCH_UPDATE | XI_TOUCH_END => {
            // SAFETY: these types' data is an XIDeviceEvent (the caller's word).
            let d = unsafe { &*data.cast::<XiDeviceEvent>() };
            let mut valuators = Vec::new();
            if !d.valuators.mask.is_null() && !d.valuators.values.is_null() {
                let mut value = d.valuators.values;
                for i in 0..d.valuators.mask_len.max(0) as usize * 8 {
                    // SAFETY: the mask is `mask_len` bytes.
                    let set = unsafe { *d.valuators.mask.add(i >> 3) } & (1 << (i & 7)) != 0;
                    if set {
                        // SAFETY: a value for each bit set, in order.
                        valuators.push((i, unsafe { *value }));
                        // SAFETY: as above (one past the last at most).
                        value = unsafe { value.add(1) };
                    }
                }
            }
            XiEvent::Device(XiDevice {
                evtype,
                time: d.time,
                device: d.deviceid,
                source: d.sourceid,
                detail: d.detail,
                x: d.event_x,
                y: d.event_y,
                root_x: d.root_x,
                root_y: d.root_y,
                flags: d.flags,
                mods: d.mods.effective as u32,
                valuators,
            })
        }
        XI_ENTER | XI_LEAVE => {
            // SAFETY: these types' data is an XIEnterEvent.
            let c = unsafe { &*data.cast::<XiEnterEvent>() };
            XiEvent::Crossing {
                enter: evtype == XI_ENTER,
                source: c.sourceid,
                x: c.event_x,
                y: c.event_y,
                mode: c.mode,
                mods: c.mods.effective as u32,
                time: c.time,
            }
        }
        XI_GESTURE_PINCH_BEGIN | XI_GESTURE_PINCH_UPDATE | XI_GESTURE_PINCH_END => {
            // SAFETY: these types' data is an XIGesturePinchEvent.
            let g = unsafe { &*data.cast::<XiGesturePinchEvent>() };
            XiEvent::Pinch {
                evtype,
                x: g.event_x,
                y: g.event_y,
                scale: g.scale,
                delta_angle: g.delta_angle,
                mods: g.mods.effective as u32,
            }
        }
        _ => XiEvent::Other,
    }
}
