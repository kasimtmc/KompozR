//! What a drag of the app's own (its XDND source) asks of the display: the grabs, the window tree under the
//! pointer, an icon window of the screen's ARGB visual filled with an image, sync counters and libXext's shapes.

use super::*;

/// A window's place and size on its parent (border outside), and whether it is shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WindowGeometry {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub border: i32,
    pub viewable: bool,
}

impl WindowGeometry {
    /// Whether (x, y) on its parent is in it (its border too).
    pub fn contains(&self, x: i32, y: i32) -> bool {
        let b = self.border;
        x >= self.x && y >= self.y && x < self.x + self.width + 2 * b && y < self.y + self.height + 2 * b
    }
}

/// A window of the screen's ARGB visual (or of its default one) and its colormap (none: the parent's).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VisualWindow {
    pub window: Window,
    pub depth: u32,
    colormap: Colormap,
}

impl Display {
    /// XInput 2's grab of `device` (a master pointer) for `window` from `time`, showing `cursor`, its `types` of
    /// events reported to the window (asynchronously, not to their own windows); again by the same client: the
    /// cursor changed. Whether it was taken.
    pub fn xi_grab_device(&self, device: c_int, window: Window, time: Time, cursor: Cursor, types: &[c_int]) -> bool {
        let mut mask = [0u8; XI_MASK_LEN];
        for &t in types {
            mask[(t >> 3) as usize] |= 1 << (t & 7);
        }
        let mut m = XiEventMask { deviceid: device, mask_len: XI_MASK_LEN as c_int, mask: mask.as_mut_ptr() };
        // SAFETY: the display is open; `m` points at `mask`, alive for the call.
        let status = unsafe {
            (self.x.xi.grab_device)(self.raw, device, window, time, cursor, GRAB_MODE_ASYNC, GRAB_MODE_ASYNC, 0, &mut m)
        };
        status == SUCCESS
    }

    pub fn xi_ungrab_device(&self, device: c_int, time: Time) {
        // SAFETY: the display is open.
        unsafe { (self.x.xi.ungrab_device)(self.raw, device, time) };
    }

    /// The core keyboard grabbed for `window` (its keys reported to it) from `time`; whether it was taken.
    pub fn grab_keyboard(&self, window: Window, time: Time) -> bool {
        // SAFETY: the display is open.
        unsafe { (self.x.x.grab_keyboard)(self.raw, window, 0, GRAB_MODE_ASYNC, GRAB_MODE_ASYNC, time) == GRAB_SUCCESS }
    }

    pub fn ungrab_keyboard(&self, time: Time) {
        // SAFETY: the display is open.
        unsafe { (self.x.x.ungrab_keyboard)(self.raw, time) };
    }

    /// `window`'s children, bottom to top (the stacking order).
    pub fn children(&self, window: Window) -> Vec<Window> {
        let (mut root, mut parent, mut children, mut count) = (NONE, NONE, std::ptr::null_mut(), 0);
        // SAFETY: the out pointers are valid locals; `children` is Xlib's allocation (or null), freed below.
        let ok = unsafe { (self.x.x.query_tree)(self.raw, window, &mut root, &mut parent, &mut children, &mut count) };
        let mut out = Vec::new();
        if ok != 0 && !children.is_null() {
            // SAFETY: `count` windows there.
            out.extend_from_slice(unsafe { std::slice::from_raw_parts(children, count as usize) });
        }
        if !children.is_null() {
            // SAFETY: Xlib's allocation, freed once.
            unsafe { (self.x.x.free)(children.cast()) };
        }
        out
    }

    /// `window`'s place, size and whether it is shown; none if it isn't there.
    pub fn geometry(&self, window: Window) -> Option<WindowGeometry> {
        // SAFETY: an all-zero XWindowAttributes is a valid out struct.
        let mut a: XWindowAttributes = unsafe { std::mem::zeroed() };
        // SAFETY: the display is open; `a` a valid out struct.
        if unsafe { (self.x.x.get_window_attributes)(self.raw, window, &mut a) } == 0 {
            return None;
        }
        Some(WindowGeometry {
            x: a.x,
            y: a.y,
            width: a.width,
            height: a.height,
            border: a.border_width,
            viewable: a.map_state == IS_VIEWABLE,
        })
    }

    /// Where (x, y) of `from` is on `to`, and `to`'s child there (none: none); none if they aren't on one screen.
    pub fn child_at(&self, from: Window, to: Window, x: i32, y: i32) -> Option<(i32, i32, Window)> {
        let (mut tx, mut ty, mut child) = (0, 0, NONE);
        // SAFETY: the out pointers are valid locals.
        let same = unsafe { (self.x.x.translate_coordinates)(self.raw, from, to, x, y, &mut tx, &mut ty, &mut child) };
        (same != 0).then_some((tx, ty, child))
    }

    /// The default screen's number.
    pub fn screen(&self) -> c_int {
        // SAFETY: the display is open.
        unsafe { (self.x.x.default_screen)(self.raw) }
    }

    /// An override-redirect window on the root at (x, y), `width` by `height`, kept out of the window manager's
    /// way, of the screen's 32-bit TrueColor visual where `argb` and the screen has one (its own colormap), else of
    /// the root's; transparent black until filled. None if it can't be made.
    pub fn create_visual_window(&self, x: i32, y: i32, width: u32, height: u32, argb: bool) -> Option<VisualWindow> {
        // SAFETY: an all-zero XVisualInfo is a valid one.
        let mut info: XVisualInfo = unsafe { std::mem::zeroed() };
        // SAFETY: an all-zero XSetWindowAttributes is a valid one (only the fields the mask names are read).
        let mut attributes: XSetWindowAttributes = unsafe { std::mem::zeroed() };
        attributes.override_redirect = 1;
        attributes.save_under = 1;
        let mut mask = CW_OVERRIDE_REDIRECT | CW_SAVE_UNDER | CW_BORDER_PIXEL | CW_BACK_PIXEL;
        // SAFETY: the display is open; `info` a valid out struct.
        let found =
            argb && unsafe { (self.x.x.match_visual_info)(self.raw, self.screen(), 32, TRUE_COLOR, &mut info) } != 0;
        let (visual, depth, colormap) = if found {
            // SAFETY: the display is open; the visual is the screen's (just matched).
            let colormap = unsafe { (self.x.x.create_colormap)(self.raw, self.root, info.visual, ALLOC_NONE) };
            attributes.colormap = colormap;
            mask |= CW_COLORMAP;
            (info.visual, 32, colormap)
        } else {
            (std::ptr::null_mut(), COPY_FROM_PARENT, NONE)
        };
        // SAFETY: the display is open; `attributes` valid for the fields the mask names; the visual the screen's
        // (or null: CopyFromParent, with the parent's depth).
        let window = unsafe {
            (self.x.x.create_window)(
                self.raw,
                self.root,
                x,
                y,
                width.max(1),
                height.max(1),
                0,
                depth,
                INPUT_OUTPUT,
                visual,
                mask,
                &mut attributes,
            )
        };
        if window == NONE {
            if colormap != NONE {
                // SAFETY: made above, not used.
                unsafe { (self.x.x.free_colormap)(self.raw, colormap) };
            }
            return None;
        }
        let depth = if found { 32 } else { self.root_depth() };
        Some(VisualWindow { window, depth, colormap })
    }

    /// The root window's depth.
    fn root_depth(&self) -> u32 {
        // SAFETY: an all-zero XWindowAttributes is a valid out struct.
        let mut a: XWindowAttributes = unsafe { std::mem::zeroed() };
        // SAFETY: the display is open; `a` a valid out struct.
        if unsafe { (self.x.x.get_window_attributes)(self.raw, self.root, &mut a) } == 0 {
            return 24;
        }
        a.depth.max(1) as u32
    }

    /// The window made by [`create_visual_window`](Display::create_visual_window) destroyed, its colormap freed.
    pub fn destroy_visual_window(&self, w: VisualWindow) {
        // SAFETY: the display is open; both made on it, not used after.
        unsafe {
            (self.x.x.destroy_window)(self.raw, w.window);
            if w.colormap != NONE {
                (self.x.x.free_colormap)(self.raw, w.colormap);
            }
        }
    }

    /// `w` shows `pixels` (ARGB words, `width` × `height`, row by row: premultiplied for a 32-bit window, else their
    /// colors alone) as its background, which the server draws again whenever it is exposed.
    pub fn set_window_pixels(&self, w: &VisualWindow, width: u32, height: u32, pixels: &[u32]) {
        let n = width as usize * height as usize;
        if width == 0 || height == 0 || pixels.len() < n {
            return;
        }
        let mut data: Vec<u32> = pixels[..n].to_vec();
        let mut image = XImage {
            width: width as c_int,
            height: height as c_int,
            xoffset: 0,
            format: Z_PIXMAP,
            data: data.as_mut_ptr().cast(),
            byte_order: if cfg!(target_endian = "little") { LSB_FIRST } else { 1 },
            bitmap_unit: 32,
            bitmap_bit_order: LSB_FIRST,
            bitmap_pad: 32,
            depth: w.depth as c_int,
            bytes_per_line: width as c_int * 4,
            bits_per_pixel: 32,
            red_mask: 0xff0000,
            green_mask: 0xff00,
            blue_mask: 0xff,
            obdata: std::ptr::null_mut(),
            f: [std::ptr::null_mut(); 6],
        };
        // SAFETY: `image` describes `data` (alive and unmoved for the calls); XInitImage only fills its functions,
        // XPutImage reads `width` × `height` words of it; the pixmap and GC are made on the display and freed here
        // (the window keeps its background: the server holds it); Xlib never frees `data` (the image isn't
        // destroyed through it).
        unsafe {
            if (self.x.x.init_image)(&mut image) == 0 {
                return;
            }
            let pixmap = (self.x.x.create_pixmap)(self.raw, w.window, width, height, w.depth);
            if pixmap == NONE {
                return;
            }
            let gc = (self.x.x.create_gc)(self.raw, pixmap, 0, std::ptr::null_mut());
            if !gc.is_null() {
                (self.x.x.put_image)(self.raw, pixmap, gc, &mut image, 0, 0, 0, 0, width, height);
                (self.x.x.free_gc)(self.raw, gc);
            }
            (self.x.x.set_window_background_pixmap)(self.raw, w.window, pixmap);
            (self.x.x.free_pixmap)(self.raw, pixmap);
            (self.x.x.clear_window)(self.raw, w.window);
        }
        drop(data);
    }

    /// (stage 19 WP-N) A new sync counter at 0 (`_NET_WM_SYNC_REQUEST_COUNTER`'s), if the library and the server have
    /// the X Synchronization extension.
    pub fn create_sync_counter(&self) -> Option<Xid> {
        let sync = self.x.sync.as_ref()?;
        let (mut event, mut error, mut major, mut minor) = (0, 0, 0, 0);
        // SAFETY: the display is open; the out pointers are valid locals; the value is passed by value.
        unsafe {
            if (sync.query_extension)(self.raw, &mut event, &mut error) == 0
                || (sync.initialize)(self.raw, &mut major, &mut minor) == 0
            {
                return None;
            }
            let counter = (sync.create_counter)(self.raw, XSyncValue { hi: 0, lo: 0 });
            (counter != 0).then_some(counter)
        }
    }

    /// Sets `counter` to `value` (the window manager waiting on it told the frame it asked for is drawn).
    pub fn set_sync_counter(&self, counter: Xid, value: i64) {
        let Some(sync) = self.x.sync.as_ref() else { return };
        let value = XSyncValue { hi: (value >> 32) as c_int, lo: value as u32 as c_uint };
        // SAFETY: the display is open; `counter` is one of ours (an X error is ignored if it isn't).
        unsafe { (sync.set_counter)(self.raw, counter, value) };
    }

    /// `counter`'s value (none: no such counter, or no sync extension).
    pub fn query_sync_counter(&self, counter: Xid) -> Option<i64> {
        let sync = self.x.sync.as_ref()?;
        let mut value = XSyncValue { hi: 0, lo: 0 };
        // SAFETY: the display is open; `value` is a valid local the call fills.
        let ok = unsafe { (sync.query_counter)(self.raw, counter, &mut value) } != 0;
        ok.then(|| (i64::from(value.hi) << 32) | i64::from(value.lo))
    }

    /// Destroys `counter`.
    pub fn destroy_sync_counter(&self, counter: Xid) {
        let Some(sync) = self.x.sync.as_ref() else { return };
        // SAFETY: as above.
        unsafe { (sync.destroy_counter)(self.raw, counter) };
    }

    /// Whether libXext's shapes can be set (the library and the server's extension).
    pub fn has_shapes(&self) -> bool {
        let Some(shape) = &self.x.shape else { return false };
        let (mut event, mut error) = (0, 0);
        // SAFETY: the display is open; the out pointers are valid locals.
        unsafe { (shape.query_extension)(self.raw, &mut event, &mut error) != 0 }
    }

    /// `window` takes no input (its input shape empty: the pointer's events, and what is under the pointer, go
    /// through it). Whether it could be set.
    pub fn set_no_input(&self, window: Window) -> bool {
        let Some(shape) = self.x.shape.as_ref().filter(|_| self.has_shapes()) else { return false };
        // SAFETY: the display is open; no rectangles (an empty region).
        unsafe {
            (shape.combine_rectangles)(
                self.raw,
                window,
                SHAPE_INPUT,
                0,
                0,
                std::ptr::null_mut(),
                0,
                SHAPE_SET,
                UNSORTED,
            )
        };
        true
    }

    /// `window`'s outline: the pixels of `mask` set (a bitmap, `width` × `height`, rows of whole bytes, the least
    /// significant bit first). Whether it could be set.
    pub fn set_outline(&self, window: Window, width: u32, height: u32, mask: &[u8]) -> bool {
        let Some(shape) = self.x.shape.as_ref().filter(|_| self.has_shapes()) else { return false };
        if mask.len() < width.div_ceil(8) as usize * height as usize {
            return false;
        }
        // SAFETY: the display is open; `mask` holds the bitmap's rows (XCreateBitmapFromData's layout), copied into
        // the pixmap, which is freed once the shape is set.
        unsafe {
            let bitmap = (self.x.x.create_bitmap_from_data)(self.raw, window, mask.as_ptr().cast(), width, height);
            if bitmap == NONE {
                return false;
            }
            (shape.combine_mask)(self.raw, window, SHAPE_BOUNDING, 0, 0, bitmap, SHAPE_SET);
            (self.x.x.free_pixmap)(self.raw, bitmap);
        }
        true
    }

    pub fn move_window(&self, window: Window, x: i32, y: i32) {
        // SAFETY: the display is open.
        unsafe { (self.x.x.move_window)(self.raw, window, x, y) };
    }

    /// The keyboard's input focus to `window` (back to its parent if it goes), as of `time` (the event's that asks).
    pub fn set_input_focus(&self, window: Window, time: Time) {
        // SAFETY: the display is open.
        unsafe { (self.x.x.set_input_focus)(self.raw, window, REVERT_TO_PARENT, time) };
    }

    /// `window` shown, above its siblings.
    pub fn map_raised(&self, window: Window) {
        // SAFETY: the display is open.
        unsafe { (self.x.x.map_raised)(self.raw, window) };
    }

    /// Every request sent and handled by the server.
    pub fn sync(&self) {
        // SAFETY: the display is open; the events stay queued.
        unsafe { (self.x.x.sync)(self.raw, 0) };
    }
}
