//! X events as they come and as the platform reads them: core, key, XInput 2's (its devices) and XRandR's (its
//! CRTCs), and window properties.

use super::*;

/// An X event (Xlib's `XEvent`), as it came: what [`decode`](XEvent::decode) reads, what the input method filters.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct XEvent(pub(super) RawEvent);

/// A key pressed or let go (Xlib's `XKeyEvent`): what the input method and Xlib's lookups take.
#[derive(Clone, Copy)]
pub struct KeyEvent(pub(super) XKeyEvent);

impl KeyEvent {
    /// The X keycode (evdev's + 8; 0: an input method's commit, a press of no key).
    pub fn keycode(&self) -> u32 {
        self.0.keycode
    }
    /// The modifiers and the keyboard group (bits 13 and 14) held before it.
    pub fn state(&self) -> u32 {
        self.0.state
    }
    pub fn time(&self) -> Time {
        self.0.time
    }
    pub fn is_press(&self) -> bool {
        self.0.type_ == KEY_PRESS
    }

    /// A key event made up, as the server would send it to `window` (tests: the keyboard and the input method's
    /// lookups without a key pressed).
    #[cfg(test)]
    pub fn synthetic(display: &Display, window: Window, keycode: u32, state: u32, press: bool) -> KeyEvent {
        KeyEvent(XKeyEvent {
            type_: if press { KEY_PRESS } else { KEY_RELEASE },
            serial: 0,
            send_event: 0,
            display: display.raw,
            window,
            root: display.root,
            subwindow: NONE,
            time: CURRENT_TIME,
            x: 0,
            y: 0,
            x_root: 0,
            y_root: 0,
            state,
            keycode,
            same_screen: 1,
        })
    }
}

/// An X event's parts, as the platform handles them.
#[derive(Clone, Copy)]
pub enum Decoded {
    Key(KeyEvent),
    Focus {
        focus_in: bool,
        mode: i32,
        detail: i32,
    },
    Expose {
        count: i32,
    },
    Configure {
        window: Window,
        width: i32,
        height: i32,
        x: i32,
        y: i32,
        send_event: bool,
    },
    Property {
        window: Window,
        atom: Atom,
        state: i32,
    },
    ClientMessage {
        /// The window it is about (XDND's target, whichever window it was sent to).
        window: Window,
        message_type: Atom,
        data: [c_long; 5],
    },
    SelectionRequest {
        requestor: Window,
        selection: Atom,
        target: Atom,
        property: Atom,
        time: Time,
    },
    SelectionNotify {
        requestor: Window,
        selection: Atom,
        property: Atom,
    },
    SelectionClear {
        selection: Atom,
    },
    Mapping {
        request: i32,
    },
    /// (stage 20) A window followed (its StructureNotify selected) was destroyed: an XSETTINGS manager's.
    Destroy {
        window: Window,
    },
    /// An extension's (XInput 2's: [`Display::xi_event`]; XRandR's: [`Display::is_randr_event`]).
    Other,
}

impl XEvent {
    /// Its type.
    pub fn kind(&self) -> c_int {
        // SAFETY: every X event begins with its type (an int), whatever its struct.
        unsafe { self.0.type_ }
    }

    /// The window it is for (every core event's `window`, after its header).
    pub fn window(&self) -> Window {
        // SAFETY: every core X event begins with XAnyEvent's fields (its type, serial, send_event, display,
        // window); a generic (XInput 2) event's window isn't there: its cookie's data has it (`xi_event_in`).
        unsafe { self.0.any.window }
    }

    /// Its parts, as its type says.
    pub fn decode(&self) -> Decoded {
        let e = &self.0;
        // SAFETY: each arm reads the union as the struct Xlib wrote for the event's type (Xlib.h's table).
        unsafe {
            match e.type_ {
                KEY_PRESS | KEY_RELEASE => Decoded::Key(KeyEvent(e.key)),
                FOCUS_IN | FOCUS_OUT => {
                    Decoded::Focus { focus_in: e.type_ == FOCUS_IN, mode: e.focus.mode, detail: e.focus.detail }
                }
                EXPOSE => Decoded::Expose { count: e.expose.count },
                CONFIGURE_NOTIFY => Decoded::Configure {
                    window: e.configure.window,
                    width: e.configure.width,
                    height: e.configure.height,
                    x: e.configure.x,
                    y: e.configure.y,
                    send_event: e.configure.send_event != 0,
                },
                PROPERTY_NOTIFY => {
                    Decoded::Property { window: e.property.window, atom: e.property.atom, state: e.property.state }
                }
                CLIENT_MESSAGE => Decoded::ClientMessage {
                    window: e.client.window,
                    message_type: e.client.message_type,
                    data: e.client.data,
                },
                SELECTION_REQUEST => Decoded::SelectionRequest {
                    requestor: e.selection_request.requestor,
                    selection: e.selection_request.selection,
                    target: e.selection_request.target,
                    property: e.selection_request.property,
                    time: e.selection_request.time,
                },
                SELECTION_NOTIFY => Decoded::SelectionNotify {
                    requestor: e.selection.requestor,
                    selection: e.selection.selection,
                    property: e.selection.property,
                },
                SELECTION_CLEAR => Decoded::SelectionClear { selection: e.selection_clear.selection },
                MAPPING_NOTIFY => Decoded::Mapping { request: e.mapping.request },
                // (XDestroyWindowEvent: its `event`, where XAnyEvent's window is, the window followed itself)
                DESTROY_NOTIFY => Decoded::Destroy { window: e.any.window },
                _ => Decoded::Other,
            }
        }
    }

    pub(super) fn zeroed() -> XEvent {
        XEvent(RawEvent { pad: [0; 24] })
    }
}

/// What a pointer, a touch or a wheel did, as XInput 2 tells it (its `XIDeviceEvent`'s parts).
#[derive(Clone, PartialEq, Debug)]
pub struct XiDevice {
    /// `XI_Motion`, `XI_ButtonPress`, `XI_ButtonRelease`, `XI_TouchBegin`, `XI_TouchUpdate`, `XI_TouchEnd`.
    pub evtype: c_int,
    pub time: Time,
    /// The (master) device it is of, and the physical one it came from.
    pub device: i32,
    pub source: i32,
    /// The button, or the touch's id.
    pub detail: i32,
    /// In the window, its pixels; on the screen.
    pub x: f64,
    pub y: f64,
    pub root_x: f64,
    pub root_y: f64,
    pub flags: i32,
    /// The modifiers in effect (an X state mask).
    pub mods: u32,
    /// The valuators it has a value for: their numbers and values.
    pub valuators: Vec<(usize, f64)>,
}

/// An XInput 2 event the platform takes.
#[derive(Clone, PartialEq, Debug)]
pub enum XiEvent {
    /// Devices came, went or changed.
    Hierarchy,
    Device(XiDevice),
    /// The pointer came into the window or left it.
    Crossing {
        enter: bool,
        source: i32,
        x: f64,
        y: f64,
        mode: i32,
        mods: u32,
        time: Time,
    },
    /// A touchpad's pinch (`XI_GesturePinchBegin` / `Update` / `End`): the scale since it began, the angle since the
    /// last update (degrees, clockwise).
    Pinch {
        evtype: c_int,
        x: f64,
        y: f64,
        scale: f64,
        delta_angle: f64,
        mods: u32,
    },
    Other,
}

/// A device's classes as the platform needs them.
#[derive(Clone, PartialEq, Debug)]
pub struct DeviceInfo {
    pub id: i32,
    /// `XISlavePointer` and the like.
    pub use_: i32,
    /// Its scroll valuators: number, vertical, the increment a notch is.
    pub scroll: Vec<(usize, bool, f64)>,
    /// A touch screen (a direct touch class).
    pub direct_touch: bool,
}

/// A display's CRTC (where a monitor shows the screen), and its mode's timings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Crtc {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Its mode's pixel clock (Hz), total width and height, flags (`RR_Interlace`, `RR_DoubleScan`); none if it
    /// shows nothing.
    pub mode: Option<(c_ulong, u32, u32, c_ulong)>,
}

/// A window property's value.
#[derive(Clone, PartialEq, Debug)]
pub struct Property {
    /// Its type.
    pub kind: Atom,
    /// 8, 16 or 32.
    pub format: i32,
    /// Its bytes (32-bit items as longs, as Xlib gives them).
    pub bytes: Vec<u8>,
}

impl Property {
    /// Its 32-bit items (atoms, windows, numbers).
    pub fn longs(&self) -> Vec<c_long> {
        let (longs, _) = self.bytes.as_chunks::<{ std::mem::size_of::<c_long>() }>();
        longs.iter().map(|&c| c_long::from_ne_bytes(c)).collect()
    }
}
