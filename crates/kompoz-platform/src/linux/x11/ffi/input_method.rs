//! The input method (XIM): its preedit callbacks, its styles and the input context of a window.

use super::*;

/// What XIM's callbacks tell (called inside Xlib's event processing: they only set these, the platform acts after).
#[derive(Default)]
pub(super) struct ImSignals {
    /// The input method went (its server quit): its input context with it.
    destroyed: Cell<bool>,
    /// An input method came (after none could be opened).
    instantiated: Cell<bool>,
    /// What an on-the-spot input method is composing (its preedit callbacks').
    pub(super) preedit: RefCell<Preedit>,
}

/// The signals a callback's client data is.
///
/// # Safety
/// `client` must be the boxed signals the callback was registered with, alive while it can be called.
unsafe fn signals<'a>(client: XPointer) -> &'a ImSignals {
    // SAFETY: as the caller says.
    unsafe { &*client.cast::<ImSignals>() }
}

/// The preedit, unless it is being read (never: it is only read between Xlib's calls; a callback can't unwind).
fn with_preedit<T: Default>(signals: &ImSignals, f: impl FnOnce(&mut Preedit) -> T) -> T {
    signals.preedit.try_borrow_mut().map(|mut p| f(&mut p)).unwrap_or_default()
}

pub(super) unsafe extern "C" fn preedit_start(_: Xic, client: XPointer, _: XPointer) -> c_int {
    // SAFETY: the context's preedit callbacks were given the input method's boxed signals, alive while it is.
    with_preedit(unsafe { signals(client) }, Preedit::clear);
    -1 // (no limit to what it composes)
}

pub(super) unsafe extern "C" fn preedit_done(_: Xic, client: XPointer, _: XPointer) -> c_int {
    // SAFETY: as preedit_start's.
    with_preedit(unsafe { signals(client) }, Preedit::clear);
    0
}

pub(super) unsafe extern "C" fn preedit_draw(_: Xic, client: XPointer, call: XPointer) -> c_int {
    // SAFETY: as preedit_start's.
    let signals = unsafe { signals(client) };
    // SAFETY: Xlib calls a draw callback with its draw (or none).
    let Some(draw) = (unsafe { call.cast::<XimPreeditDraw>().as_ref() }) else { return 0 };
    // SAFETY: the draw's text, if any, is Xlib's for the call: `length` feedbacks, a C string or `length` wchar_t's.
    let text = unsafe { draw.text.as_ref() }.map(|t| {
        let length = usize::from(t.length);
        let marked: Vec<bool> = if t.feedback.is_null() {
            Vec::new()
        } else {
            // SAFETY: as above.
            let feedback = unsafe { std::slice::from_raw_parts(t.feedback, length) };
            feedback.iter().map(|&f| f & MARKING_FEEDBACK != 0).collect()
        };
        let chars = if t.string.is_null() {
            None
        } else if t.encoding_is_wchar != 0 {
            // SAFETY: as above (wchar_t is 32 bits on Linux).
            let wide = unsafe { std::slice::from_raw_parts(t.string.cast::<i32>(), length) };
            Some(text_chars(Some(wide), None, length))
        } else {
            // SAFETY: as above.
            let bytes = unsafe { CStr::from_ptr(t.string.cast::<c_char>()) }.to_bytes();
            Some(text_chars(None, Some(bytes), length))
        };
        (chars, marked)
    });
    with_preedit(signals, |p| match &text {
        // (No text: the stretch deleted.)
        None => p.draw(draw.caret, draw.chg_first, draw.chg_length, Some(&[]), &[]),
        Some((chars, marked)) => p.draw(draw.caret, draw.chg_first, draw.chg_length, chars.as_deref(), marked),
    });
    0
}

pub(super) unsafe extern "C" fn preedit_caret(_: Xic, client: XPointer, call: XPointer) -> c_int {
    // SAFETY: as preedit_start's.
    let signals = unsafe { signals(client) };
    // SAFETY: Xlib calls a caret callback with its caret move, the position written back.
    let Some(caret) = (unsafe { call.cast::<XimPreeditCaret>().as_mut() }) else { return 0 };
    if let Some(direction) = CaretDirection::of(caret.direction) {
        let position = caret.position;
        caret.position = with_preedit(signals, |p| p.move_caret(position, direction)) as c_int;
    }
    0
}

/// How the window's input context shows what is being composed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum PreeditStyle {
    /// Where the input method shows it (its own window).
    #[default]
    Nothing,
    /// Over the spot it is told (the input method's window there).
    Position,
    /// In the field itself (on the spot): the preedit callbacks.
    Callbacks,
}

impl PreeditStyle {
    /// Its `XIMPreedit…` bit.
    fn value(self) -> c_ulong {
        match self {
            PreeditStyle::Nothing => XIM_PREEDIT_NOTHING,
            PreeditStyle::Position => XIM_PREEDIT_POSITION,
            PreeditStyle::Callbacks => XIM_PREEDIT_CALLBACKS,
        }
    }
}

unsafe extern "C" fn im_destroyed(_: Xim, client: XPointer, _: XPointer) {
    // SAFETY: `client` is the boxed signals the input method was given, alive while it is.
    unsafe { (*client.cast::<ImSignals>()).destroyed.set(true) };
}

unsafe extern "C" fn im_instantiated(_: *mut RawDisplay, client: XPointer, _: XPointer) {
    // SAFETY: `client` is the boxed signals the callback was registered with, alive until it is unregistered.
    unsafe { (*client.cast::<ImSignals>()).instantiated.set(true) };
}

/// The input method (XIM) and the window's input context: opened in the desktop's locale (else X's own, `@im=none`, for
/// compose keys), or once one comes;
/// opened again if it goes. What is being composed is shown in the field itself where the method can (on the spot:
/// `XIMPreeditCallbacks`, its callbacks changing a [`Preedit`] the platform reads after Xlib's calls:
/// [`take_preedit`](Self::take_preedit)), else by the input method over the field where it can be told where (over
/// the spot: `XIMPreeditPosition`), else where it shows it (`XIMPreeditNothing`). The spot follows the field's caret
/// (for its candidates too, where the method takes it in the on-the-spot style).
pub struct InputMethod {
    display: Rc<Display>,
    im: Xim,
    ic: Xic,
    style: PreeditStyle,
    /// The instantiate callback is registered.
    waiting: bool,
    signals: Box<ImSignals>,
}

impl InputMethod {
    /// None open yet.
    pub fn new(display: Rc<Display>) -> InputMethod {
        InputMethod {
            display,
            im: std::ptr::null_mut(),
            ic: std::ptr::null_mut(),
            style: PreeditStyle::Nothing,
            waiting: false,
            signals: Box::default(),
        }
    }

    /// What the on-the-spot input method composes, if it changed since asked: its text and its caret (or the part
    /// of it being converted) in its bytes.
    pub fn take_preedit(&self) -> Option<(String, (usize, usize))> {
        self.signals.preedit.borrow_mut().take_change()
    }

    /// The context's preedit style (`XIMPreedit…`), and the input method's styles (the tests ask).
    #[cfg(test)]
    pub(in super::super) fn preedit_styles(&self) -> (c_ulong, Vec<c_ulong>) {
        (self.style.value(), self.styles())
    }

    /// What the on-the-spot input method is composing now.
    pub fn preedit_text(&self) -> String {
        self.signals.preedit.borrow().text()
    }

    /// The context's composing given up (`Xutf8ResetIC`: the field it was for is gone, or the app changed its
    /// text): what it was composing is dropped (the field has it as it was, or as the app made it) and not told.
    pub fn reset(&mut self) {
        if self.has_context() {
            // SAFETY: the context is alive; what it returns is Xlib's, freed once.
            unsafe {
                let left = (self.display.x.x.utf8_reset_ic)(self.ic);
                if !left.is_null() {
                    (self.display.x.x.free)(left.cast());
                }
            }
        }
        let mut preedit = self.signals.preedit.borrow_mut();
        preedit.clear();
        preedit.take_change();
    }

    fn signals_ptr(&self) -> XPointer {
        (&*self.signals as *const ImSignals).cast_mut().cast()
    }

    /// Whether an input method is open.
    pub fn is_open(&self) -> bool {
        !self.im.is_null() && !self.signals.destroyed.get()
    }

    /// Whether the window has an input context (typing goes through the input method then).
    pub fn has_context(&self) -> bool {
        self.is_open() && !self.ic.is_null()
    }

    /// Opens the input method as the desktop's locale has it, else X's own; else waits for one to come. True if
    /// one is open.
    pub fn open(&mut self) -> bool {
        if self.is_open() {
            return true;
        }
        let x = &self.display.x.x;
        let raw = self.display.raw;
        // The locale and the modifiers set only while it opens, as SDL does.
        // SAFETY: setlocale with null only reads the current locale; the result is copied at once.
        let previous = unsafe {
            let p = libc::setlocale(libc::LC_ALL, std::ptr::null());
            if p.is_null() { c"C".to_owned() } else { CStr::from_ptr(p).to_owned() }
        };
        // SAFETY: valid C strings; the display is open; no resource database, names or classes.
        let im = unsafe {
            libc::setlocale(libc::LC_ALL, c"".as_ptr());
            (x.set_locale_modifiers)(c"".as_ptr());
            let mut im = (x.open_im)(raw, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            if im.is_null() {
                (x.set_locale_modifiers)(c"@im=none".as_ptr());
                im = (x.open_im)(raw, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            }
            libc::setlocale(libc::LC_ALL, previous.as_ptr());
            im
        };
        self.signals.destroyed.set(false);
        if im.is_null() {
            self.wait_for_one();
            return false;
        }
        self.im = im;
        let mut destroyed = XimCallback { client_data: self.signals_ptr(), callback: Some(im_destroyed) };
        // SAFETY: the input method is open; the callback's data is the boxed signals, alive as long as `self` (the
        // method is closed before they go); a null ends the list.
        unsafe {
            (x.set_im_values)(
                im,
                XN_DESTROY_CALLBACK.as_ptr(),
                &mut destroyed as *mut XimCallback,
                std::ptr::null_mut::<c_void>(),
            )
        };
        true
    }

    /// Registers for an input method coming (its server starting).
    fn wait_for_one(&mut self) {
        if self.waiting {
            return;
        }
        // SAFETY: the display is open; the client data is the boxed signals, unregistered before they go.
        self.waiting = unsafe {
            (self.display.x.x.register_im_instantiate_callback)(
                self.display.raw,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                Some(im_instantiated),
                self.signals_ptr(),
            ) != 0
        };
    }

    fn stop_waiting(&mut self) {
        if !std::mem::take(&mut self.waiting) {
            return;
        }
        // SAFETY: as registered.
        unsafe {
            (self.display.x.x.unregister_im_instantiate_callback)(
                self.display.raw,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                Some(im_instantiated),
                self.signals_ptr(),
            )
        };
    }

    /// What the callbacks told since, acted on (after the events are read): a method gone is forgotten (it took its
    /// context with it) and waited for again; one come is opened, with a context for `window` if there is one. True
    /// if the context changed (to be told the field again).
    pub fn update(&mut self, window: Option<Window>, spot: XPoint) -> bool {
        let mut changed = false;
        if self.signals.destroyed.get() {
            self.im = std::ptr::null_mut();
            self.ic = std::ptr::null_mut();
            self.signals.destroyed.set(false);
            self.signals.preedit.borrow_mut().clear();
            self.wait_for_one();
            changed = true;
        }
        if self.signals.instantiated.replace(false) {
            self.stop_waiting();
            if self.open()
                && let Some(w) = window
            {
                self.create_context(w, spot);
            }
            changed = true;
        }
        changed
    }

    /// The styles the input method has (`XNQueryInputStyle`).
    fn styles(&self) -> Vec<c_ulong> {
        let x = &self.display.x.x;
        let mut styles: *mut XimStyles = std::ptr::null_mut();
        // SAFETY: the input method is open; `styles` is set to Xlib's allocation (freed below); a null ends the list.
        let failed = unsafe {
            (x.get_im_values)(
                self.im,
                XN_QUERY_INPUT_STYLE.as_ptr(),
                &mut styles as *mut *mut XimStyles,
                std::ptr::null_mut::<c_void>(),
            )
        };
        if !failed.is_null() || styles.is_null() {
            return Vec::new();
        }
        // SAFETY: Xlib's styles: `count_styles` of them.
        let all = unsafe {
            let s = &*styles;
            std::slice::from_raw_parts(s.supported_styles, usize::from(s.count_styles)).to_vec()
        };
        // SAFETY: Xlib's allocation, freed once.
        unsafe { (x.free)(styles.cast()) };
        all
    }

    /// The window's input context: on the spot if the method can, else over the spot,
    /// else its own way (each tried in turn should the method refuse one).
    pub fn create_context(&mut self, window: Window, spot: XPoint) {
        if !self.is_open() || !self.ic.is_null() {
            return;
        }
        let styles = self.styles();
        for style in [PreeditStyle::Callbacks, PreeditStyle::Position, PreeditStyle::Nothing] {
            let value = style.value() | XIM_STATUS_NOTHING;
            if style != PreeditStyle::Nothing && !styles.contains(&value) {
                continue;
            }
            self.ic = self.make_context(window, style, spot);
            if !self.ic.is_null() {
                self.style = style;
                return;
            }
        }
    }

    /// An input context for `window` of `style` (null if the method refuses it).
    fn make_context(&self, window: Window, style: PreeditStyle, spot: XPoint) -> Xic {
        let x = &self.display.x.x;
        let input_style = style.value() | XIM_STATUS_NOTHING;
        let client = self.signals_ptr();
        let callback = |f: unsafe extern "C" fn(Xic, XPointer, XPointer) -> c_int| XicCallback {
            client_data: client,
            callback: Some(f),
        };
        let (mut start, mut done) = (callback(preedit_start), callback(preedit_done));
        let (mut draw, mut caret) = (callback(preedit_draw), callback(preedit_caret));
        let mut spot = spot;
        // SAFETY: the input method is open; the values are of the types their names take (an XIMStyle and windows as
        // unsigned longs, a nested list of a point or of XICCallbacks, which Xlib copies: their client data the boxed
        // signals, alive while the method is, its contexts destroyed first), each list ended by a null; the nested
        // list is freed after.
        unsafe {
            let list = match style {
                PreeditStyle::Callbacks => (x.va_create_nested_list)(
                    0,
                    XN_PREEDIT_START_CALLBACK.as_ptr(),
                    &mut start as *mut XicCallback,
                    XN_PREEDIT_DONE_CALLBACK.as_ptr(),
                    &mut done as *mut XicCallback,
                    XN_PREEDIT_DRAW_CALLBACK.as_ptr(),
                    &mut draw as *mut XicCallback,
                    XN_PREEDIT_CARET_CALLBACK.as_ptr(),
                    &mut caret as *mut XicCallback,
                    std::ptr::null_mut::<c_void>(),
                ),
                PreeditStyle::Position => (x.va_create_nested_list)(
                    0,
                    XN_SPOT_LOCATION.as_ptr(),
                    &mut spot as *mut XPoint,
                    std::ptr::null_mut::<c_void>(),
                ),
                PreeditStyle::Nothing => std::ptr::null_mut(),
            };
            if list.is_null() {
                (x.create_ic)(
                    self.im,
                    XN_INPUT_STYLE.as_ptr(),
                    input_style,
                    XN_CLIENT_WINDOW.as_ptr(),
                    window,
                    XN_FOCUS_WINDOW.as_ptr(),
                    window,
                    std::ptr::null_mut::<c_void>(),
                )
            } else {
                let ic = (x.create_ic)(
                    self.im,
                    XN_INPUT_STYLE.as_ptr(),
                    input_style,
                    XN_CLIENT_WINDOW.as_ptr(),
                    window,
                    XN_FOCUS_WINDOW.as_ptr(),
                    window,
                    XN_PREEDIT_ATTRIBUTES.as_ptr(),
                    list,
                    std::ptr::null_mut::<c_void>(),
                );
                (x.free)(list);
                ic
            }
        }
    }

    /// The window's context goes (the window is closing), with what it was composing.
    pub fn destroy_context(&mut self) {
        if !self.ic.is_null() && self.is_open() {
            // SAFETY: a context of the open method, destroyed once.
            unsafe { (self.display.x.x.destroy_ic)(self.ic) };
        }
        self.ic = std::ptr::null_mut();
        self.signals.preedit.borrow_mut().clear();
    }

    /// The context focused (a field takes typing in the focused window: told where its caret is — on the spot as
    /// well, for the method's candidates, though Xlib may refuse the spot in that style: then the method places
    /// them itself) or not.
    pub fn focus(&mut self, on: bool, spot: XPoint) {
        if !self.has_context() {
            return;
        }
        let x = &self.display.x.x;
        // SAFETY: the context is alive (its method open); the nested list is made, passed and freed here; each
        // list is ended by a null.
        unsafe {
            if on {
                if self.style != PreeditStyle::Nothing {
                    let mut spot = spot;
                    let list = (x.va_create_nested_list)(
                        0,
                        XN_SPOT_LOCATION.as_ptr(),
                        &mut spot as *mut XPoint,
                        std::ptr::null_mut::<c_void>(),
                    );
                    (x.set_ic_values)(self.ic, XN_PREEDIT_ATTRIBUTES.as_ptr(), list, std::ptr::null_mut::<c_void>());
                    if !list.is_null() {
                        (x.free)(list);
                    }
                }
                (x.set_ic_focus)(self.ic);
            } else {
                (x.unset_ic_focus)(self.ic);
            }
        }
    }

    /// What `key` types through the input context (an input method's commit included), as UTF-8; none without a
    /// context.
    pub fn lookup(&self, key: &KeyEvent) -> Option<String> {
        if !self.has_context() {
            return None;
        }
        let lookup = self.display.x.x.utf8_lookup_string;
        let mut k = key.0;
        let mut buffer = vec![0u8; 64];
        let (mut sym, mut status): (KeySym, Status) = (0, 0);
        // SAFETY: the context is alive; the buffer is `len` writable bytes; the out pointers valid locals.
        let mut n = unsafe {
            lookup(self.ic, &mut k, buffer.as_mut_ptr().cast(), buffer.len() as c_int, &mut sym, &mut status)
        };
        if status == X_BUFFER_OVERFLOW {
            buffer.resize(n.max(0) as usize, 0);
            // SAFETY: as above, the buffer as big as the text.
            n = unsafe {
                lookup(self.ic, &mut k, buffer.as_mut_ptr().cast(), buffer.len() as c_int, &mut sym, &mut status)
            };
        }
        let typed = status == X_LOOKUP_CHARS || status == X_LOOKUP_BOTH;
        buffer.truncate(if typed { n.clamp(0, buffer.len() as c_int) as usize } else { 0 });
        Some(String::from_utf8_lossy(&buffer).into_owned())
    }
}

impl Drop for InputMethod {
    fn drop(&mut self) {
        self.destroy_context();
        self.stop_waiting();
        if self.is_open() {
            // SAFETY: the method, closed once (its destroy callback's signals still alive: dropped after).
            unsafe { (self.display.x.x.close_im)(self.im) };
        }
    }
}
