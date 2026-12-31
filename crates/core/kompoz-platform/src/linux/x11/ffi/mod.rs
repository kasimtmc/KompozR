//! libX11 with XInput 2 (libXi), and libXcursor, libXrandr and libX11-xcb where they are, loaded at run time
//! (`dlopen`: on a Wayland-only desktop the app runs on another platform), their structs written
//! out by hand (`repr(C)`, each checked against the system's headers: the layout tests below), the display and what
//! the platform asks of it in safe wrappers: the connection, atoms, windows and their properties, events (core,
//! XInput 2's, XRandR's), selections, cursors, the input method (XIM), the keyboard's keymap through xkbcommon-x11,
//! the Vulkan surface; for a drag of the app's own (its XDND source) the grabs, the window tree under the pointer, an
//! icon window of the screen's ARGB visual filled with an image, and libXext's shapes (its outline, no input). libXcursor,
//! libXrandr, libX11-xcb and libXext are optional (the cursors are then X's own, the refresh rate 60 Hz, the keyboard
//! Xlib's, a drag's icon a rectangle). The only `unsafe` code of the X11 platform, each block saying why it holds.
//!
//! X errors (a drag's source gone, a property not there) are the requests' own failures, ignored where they happen:
//! Xlib's default handler would end the process.

#![allow(unsafe_code)]

use super::preedit::{CaretDirection, MARKING_FEEDBACK, Preedit, text_chars};
use crate::linux::sys::Library;
use crate::linux::xkb::{Context, KeyboardState, Keymap};
use kompoz_gpu::device::vulkan::VulkanSurface;
use kompoz_gpu::device::vulkan::ash::{khr, vk};
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_char, c_int, c_long, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void};
use std::os::fd::RawFd;
use std::panic::AssertUnwindSafe;
use std::rc::Rc;
use std::sync::OnceLock;

mod display;
mod drag;
mod events;
mod input_method;

pub use display::*;
pub use drag::*;
pub use events::*;
pub use input_method::*;

/// An X resource's id (`XID`): a window, a cursor.
pub type Xid = c_ulong;
pub type Window = Xid;
pub type Cursor = Xid;
pub type Pixmap = Xid;
pub type Colormap = Xid;
type Gc = *mut c_void;
pub type Atom = c_ulong;
pub type Time = c_ulong;
pub type KeySym = c_ulong;
type Bool = c_int;
type Status = c_int;
type XPointer = *mut c_char;
type Xim = *mut c_void;
type Xic = *mut c_void;

/// `None` (no window, no atom, no property).
pub const NONE: Xid = 0;
/// `CurrentTime`.
pub const CURRENT_TIME: Time = 0;

/// Xlib's `Display` (opaque).
#[repr(C)]
pub struct RawDisplay {
    _private: [u8; 0],
}

// ---- Constants (X.h, Xatom.h, Xutil.h, cursorfont.h, XI2.h, randr.h) ------------------------------------------------

// Event types.
pub const KEY_PRESS: c_int = 2;
pub const KEY_RELEASE: c_int = 3;
pub const FOCUS_IN: c_int = 9;
pub const FOCUS_OUT: c_int = 10;
pub const EXPOSE: c_int = 12;
pub const DESTROY_NOTIFY: c_int = 17;
pub const CONFIGURE_NOTIFY: c_int = 22;
pub const PROPERTY_NOTIFY: c_int = 28;
pub const SELECTION_CLEAR: c_int = 29;
pub const SELECTION_REQUEST: c_int = 30;
pub const SELECTION_NOTIFY: c_int = 31;
pub const CLIENT_MESSAGE: c_int = 33;
pub const MAPPING_NOTIFY: c_int = 34;
pub const GENERIC_EVENT: c_int = 35;

// Focus modes and details.
pub const NOTIFY_GRAB: c_int = 1;
pub const NOTIFY_UNGRAB: c_int = 2;
pub const NOTIFY_INFERIOR: c_int = 2;
pub const NOTIFY_POINTER: c_int = 5;

// Property states, mapping requests.
pub const PROPERTY_NEW_VALUE: c_int = 0;
pub const PROPERTY_DELETE: c_int = 1;
pub const MAPPING_MODIFIER: c_int = 0;
pub const MAPPING_KEYBOARD: c_int = 1;

// Event masks.
pub const NO_EVENT_MASK: c_long = 0;
pub const KEY_PRESS_MASK: c_long = 1 << 0;
pub const KEY_RELEASE_MASK: c_long = 1 << 1;
pub const EXPOSURE_MASK: c_long = 1 << 15;
pub const STRUCTURE_NOTIFY_MASK: c_long = 1 << 17;
pub const SUBSTRUCTURE_NOTIFY_MASK: c_long = 1 << 19;
pub const SUBSTRUCTURE_REDIRECT_MASK: c_long = 1 << 20;
pub const FOCUS_CHANGE_MASK: c_long = 1 << 21;
pub const PROPERTY_CHANGE_MASK: c_long = 1 << 22;

// Modifier masks (an event's state).
pub const SHIFT_MASK: c_uint = 1 << 0;
pub const CONTROL_MASK: c_uint = 1 << 2;
pub const MOD1_MASK: c_uint = 1 << 3;
pub const MOD4_MASK: c_uint = 1 << 6;

// Predefined atoms.
pub const XA_ATOM: Atom = 4;
pub const XA_CARDINAL: Atom = 6;
pub const XA_STRING: Atom = 31;
pub const XA_WINDOW: Atom = 33;
pub const XA_WM_NAME: Atom = 39;
pub const XA_WM_HINTS: Atom = 35;
pub const XA_WM_NORMAL_HINTS: Atom = 40;
pub const XA_WM_SIZE_HINTS: Atom = 41;
pub const XA_WM_TRANSIENT_FOR: Atom = 68;

// Window creation.
const CW_BACK_PIXEL: c_ulong = 1 << 1;
const CW_BORDER_PIXEL: c_ulong = 1 << 3;
const CW_BIT_GRAVITY: c_ulong = 1 << 4;
const CW_EVENT_MASK: c_ulong = 1 << 11;
const CW_OVERRIDE_REDIRECT: c_ulong = 1 << 9;
const CW_SAVE_UNDER: c_ulong = 1 << 10;
const CW_COLORMAP: c_ulong = 1 << 13;
const TRUE_COLOR: c_int = 4;
const ALLOC_NONE: c_int = 0;
const IS_VIEWABLE: c_int = 2;
const Z_PIXMAP: c_int = 2;
const LSB_FIRST: c_int = 0;
const GRAB_MODE_ASYNC: c_int = 1;
const GRAB_SUCCESS: c_int = 0;
// libXext's shapes.
const SHAPE_BOUNDING: c_int = 0;
const SHAPE_INPUT: c_int = 2;
const SHAPE_SET: c_int = 0;
const UNSORTED: c_int = 0;
const NORTH_WEST_GRAVITY: c_int = 1;
const INPUT_OUTPUT: c_uint = 1;
const COPY_FROM_PARENT: c_int = 0;
const PROP_MODE_REPLACE: c_int = 0;
const ANY_PROPERTY_TYPE: Atom = 0;
const SUCCESS: Status = 0;

// The cursor font's shapes.
pub const XC_X_CURSOR: c_uint = 0;
pub const XC_CIRCLE: c_uint = 24;
pub const XC_CROSSHAIR: c_uint = 34;
pub const XC_FLEUR: c_uint = 52;
pub const XC_HAND2: c_uint = 60;
pub const XC_LEFT_PTR: c_uint = 68;
pub const XC_SB_H_DOUBLE_ARROW: c_uint = 108;
pub const XC_SB_V_DOUBLE_ARROW: c_uint = 116;
pub const XC_WATCH: c_uint = 150;
pub const XC_XTERM: c_uint = 152;
pub const XC_BOTTOM_LEFT_CORNER: c_uint = 12;
pub const XC_BOTTOM_RIGHT_CORNER: c_uint = 14;
pub const XC_BOTTOM_SIDE: c_uint = 16;
pub const XC_LEFT_SIDE: c_uint = 70;
pub const XC_RIGHT_SIDE: c_uint = 96;
pub const XC_TOP_LEFT_CORNER: c_uint = 134;
pub const XC_TOP_RIGHT_CORNER: c_uint = 136;
pub const XC_TOP_SIDE: c_uint = 138;

// The input method's styles and lookups.
const XIM_PREEDIT_CALLBACKS: c_ulong = 0x0002;
const XIM_PREEDIT_POSITION: c_ulong = 0x0004;
const XIM_PREEDIT_NOTHING: c_ulong = 0x0008;
const XIM_STATUS_NOTHING: c_ulong = 0x0400;
const X_BUFFER_OVERFLOW: Status = -1;
const X_LOOKUP_CHARS: Status = 2;
const X_LOOKUP_BOTH: Status = 4;
const XN_INPUT_STYLE: &CStr = c"inputStyle";
const XN_CLIENT_WINDOW: &CStr = c"clientWindow";
const XN_FOCUS_WINDOW: &CStr = c"focusWindow";
const XN_PREEDIT_ATTRIBUTES: &CStr = c"preeditAttributes";
const XN_SPOT_LOCATION: &CStr = c"spotLocation";
const XN_QUERY_INPUT_STYLE: &CStr = c"queryInputStyle";
const XN_DESTROY_CALLBACK: &CStr = c"destroyCallback";
const XN_PREEDIT_START_CALLBACK: &CStr = c"preeditStartCallback";
const XN_PREEDIT_DONE_CALLBACK: &CStr = c"preeditDoneCallback";
const XN_PREEDIT_DRAW_CALLBACK: &CStr = c"preeditDrawCallback";
const XN_PREEDIT_CARET_CALLBACK: &CStr = c"preeditCaretCallback";

// XInput 2.
pub const XI_BUTTON_PRESS: c_int = 4;
pub const XI_BUTTON_RELEASE: c_int = 5;
pub const XI_MOTION: c_int = 6;
pub const XI_ENTER: c_int = 7;
/// XSetInputFocus's revert_to: the focus to the window's parent as it goes away (Xlib's `RevertToParent`).
pub const REVERT_TO_PARENT: c_int = 2;
pub const XI_LEAVE: c_int = 8;
pub const XI_HIERARCHY_CHANGED: c_int = 11;
pub const XI_TOUCH_BEGIN: c_int = 18;
pub const XI_TOUCH_UPDATE: c_int = 19;
pub const XI_TOUCH_END: c_int = 20;
pub const XI_GESTURE_PINCH_BEGIN: c_int = 27;
pub const XI_GESTURE_PINCH_UPDATE: c_int = 28;
pub const XI_GESTURE_PINCH_END: c_int = 29;
/// `XI_LASTEVENT` (XI 2.4's `XI_GestureSwipeEnd`).
const XI_LAST_EVENT: c_int = 32;
/// `XIMaskLen(XI_LASTEVENT)`.
const XI_MASK_LEN: usize = (XI_LAST_EVENT as usize >> 3) + 1;
pub const XI_ALL_DEVICES: c_int = 0;
pub const XI_ALL_MASTER_DEVICES: c_int = 1;
pub const XI_SLAVE_POINTER: c_int = 3;
const XI_SCROLL_CLASS: c_int = 3;
const XI_TOUCH_CLASS: c_int = 8;
const XI_SCROLL_TYPE_VERTICAL: c_int = 1;
const XI_DIRECT_TOUCH: c_int = 1;
/// An event of a device emulated from another (a touch's pointer, a smooth wheel's buttons).
pub const XI_POINTER_EMULATED: c_int = 1 << 16;
pub const XI_NOTIFY_NORMAL: c_int = 0;
pub const XI_NOTIFY_GRAB: c_int = 1;
pub const XI_NOTIFY_UNGRAB: c_int = 2;

// XFixes (Xfixes.h): a selection's owner changed, its window went, its client closed.
const XFIXES_SELECTION_NOTIFY: c_int = 0;
const XFIXES_SELECTION_MASKS: c_ulong = (1 << 0) | (1 << 1) | (1 << 2);

// XRandR.
const RR_SCREEN_CHANGE_NOTIFY_MASK: c_int = 1 << 0;
const RR_CRTC_CHANGE_NOTIFY_MASK: c_int = 1 << 1;
const RR_SCREEN_CHANGE_NOTIFY: c_int = 0;
const RR_NOTIFY: c_int = 1;
pub const RR_INTERLACE: c_ulong = 0x10;
pub const RR_DOUBLE_SCAN: c_ulong = 0x20;

// ---- Structs (Xlib.h, Xutil.h, XInput2.h, Xrandr.h) -----------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
struct XAnyEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    window: Window,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XKeyEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    window: Window,
    root: Window,
    subwindow: Window,
    time: Time,
    x: c_int,
    y: c_int,
    x_root: c_int,
    y_root: c_int,
    state: c_uint,
    keycode: c_uint,
    same_screen: Bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XFocusChangeEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    window: Window,
    mode: c_int,
    detail: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XExposeEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    window: Window,
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
    count: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XConfigureEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    event: Window,
    window: Window,
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
    border_width: c_int,
    above: Window,
    override_redirect: Bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XPropertyEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    window: Window,
    atom: Atom,
    time: Time,
    state: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XSelectionClearEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    window: Window,
    selection: Atom,
    time: Time,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XSelectionRequestEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    owner: Window,
    requestor: Window,
    selection: Atom,
    target: Atom,
    property: Atom,
    time: Time,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XSelectionEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    requestor: Window,
    selection: Atom,
    target: Atom,
    property: Atom,
    time: Time,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XClientMessageEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    window: Window,
    message_type: Atom,
    format: c_int,
    /// (A union of 20 bytes, 10 shorts or 5 longs: the longs, as format 32 has them.)
    data: [c_long; 5],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XMappingEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    window: Window,
    request: c_int,
    first_keycode: c_int,
    count: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XGenericEventCookie {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    extension: c_int,
    evtype: c_int,
    cookie: c_uint,
    data: *mut c_void,
}

/// `XEvent`: 24 longs, read as the struct its type says.
#[repr(C)]
#[derive(Clone, Copy)]
union RawEvent {
    type_: c_int,
    any: XAnyEvent,
    key: XKeyEvent,
    focus: XFocusChangeEvent,
    expose: XExposeEvent,
    configure: XConfigureEvent,
    property: XPropertyEvent,
    selection_clear: XSelectionClearEvent,
    selection_request: XSelectionRequestEvent,
    selection: XSelectionEvent,
    client: XClientMessageEvent,
    mapping: XMappingEvent,
    cookie: XGenericEventCookie,
    fixes_selection: XFixesSelectionNotifyEvent,
    pad: [c_long; 24],
}

/// (stage 19) XFixes' `XFixesSelectionNotifyEvent`.
#[repr(C)]
#[derive(Clone, Copy)]
struct XFixesSelectionNotifyEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    window: Window,
    subtype: c_int,
    owner: Window,
    selection: Atom,
    timestamp: Time,
    selection_timestamp: Time,
}

#[repr(C)]
struct XSetWindowAttributes {
    background_pixmap: Xid,
    background_pixel: c_ulong,
    border_pixmap: Xid,
    border_pixel: c_ulong,
    bit_gravity: c_int,
    win_gravity: c_int,
    backing_store: c_int,
    backing_planes: c_ulong,
    backing_pixel: c_ulong,
    save_under: Bool,
    event_mask: c_long,
    do_not_propagate_mask: c_long,
    override_redirect: Bool,
    colormap: Xid,
    cursor: Cursor,
}

/// `XWindowAttributes`.
#[repr(C)]
struct XWindowAttributes {
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
    border_width: c_int,
    depth: c_int,
    visual: *mut c_void,
    root: Window,
    class: c_int,
    bit_gravity: c_int,
    win_gravity: c_int,
    backing_store: c_int,
    backing_planes: c_ulong,
    backing_pixel: c_ulong,
    save_under: Bool,
    colormap: Colormap,
    map_installed: Bool,
    map_state: c_int,
    all_event_masks: c_long,
    your_event_mask: c_long,
    do_not_propagate_mask: c_long,
    override_redirect: Bool,
    screen: *mut c_void,
}

/// `XVisualInfo`.
#[repr(C)]
struct XVisualInfo {
    visual: *mut c_void,
    visualid: c_ulong,
    screen: c_int,
    depth: c_int,
    class: c_int,
    red_mask: c_ulong,
    green_mask: c_ulong,
    blue_mask: c_ulong,
    colormap_size: c_int,
    bits_per_rgb: c_int,
}

/// `XImage`: an image of the client's memory to put on a drawable (its functions filled by `XInitImage`).
#[repr(C)]
struct XImage {
    width: c_int,
    height: c_int,
    xoffset: c_int,
    format: c_int,
    data: *mut c_char,
    byte_order: c_int,
    bitmap_unit: c_int,
    bitmap_bit_order: c_int,
    bitmap_pad: c_int,
    depth: c_int,
    bytes_per_line: c_int,
    bits_per_pixel: c_int,
    red_mask: c_ulong,
    green_mask: c_ulong,
    blue_mask: c_ulong,
    obdata: XPointer,
    f: [*mut c_void; 6],
}

/// (stage 20) `XColor`: a cursor's colors (an empty cursor's: unused).
#[repr(C)]
#[derive(Default)]
struct XColor {
    pixel: c_ulong,
    red: c_ushort,
    green: c_ushort,
    blue: c_ushort,
    flags: c_char,
    pad: c_char,
}

/// `XRectangle`.
#[repr(C)]
struct XRectangle {
    x: c_short,
    y: c_short,
    width: c_ushort,
    height: c_ushort,
}

#[repr(C)]
struct XClassHint {
    res_name: *mut c_char,
    res_class: *mut c_char,
}

#[repr(C)]
struct XimStyles {
    count_styles: c_ushort,
    supported_styles: *mut c_ulong,
}

#[repr(C)]
struct XimCallback {
    client_data: XPointer,
    callback: Option<unsafe extern "C" fn(Xim, XPointer, XPointer)>,
}

/// `XICCallback`: an input context's callback (the preedit's; what it returns counts only for the start's).
#[repr(C)]
struct XicCallback {
    client_data: XPointer,
    callback: Option<unsafe extern "C" fn(Xic, XPointer, XPointer) -> c_int>,
}

/// `XIMText`: what a preedit draw puts in (its string none: only the feedback changed).
#[repr(C)]
struct XimText {
    length: c_ushort,
    feedback: *mut c_ulong,
    encoding_is_wchar: Bool,
    /// `multi_byte` (a C string), or `wide_char` (`length` wchar_t's).
    string: *mut c_void,
}

/// `XIMPreeditDrawCallbackStruct`.
#[repr(C)]
struct XimPreeditDraw {
    caret: c_int,
    chg_first: c_int,
    chg_length: c_int,
    text: *mut XimText,
}

/// `XIMPreeditCaretCallbackStruct` (its position given back).
#[repr(C)]
struct XimPreeditCaret {
    position: c_int,
    direction: c_int,
    style: c_int,
}

/// `XPoint`: where an input method shows what is being composed.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct XPoint {
    pub x: c_short,
    pub y: c_short,
}

#[repr(C)]
struct XiEventMask {
    deviceid: c_int,
    mask_len: c_int,
    mask: *mut c_uchar,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XiModifierState {
    base: c_int,
    latched: c_int,
    locked: c_int,
    effective: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XiButtonState {
    mask_len: c_int,
    mask: *mut c_uchar,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XiValuatorState {
    mask_len: c_int,
    mask: *mut c_uchar,
    values: *mut f64,
}

#[repr(C)]
struct XiDeviceEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    extension: c_int,
    evtype: c_int,
    time: Time,
    deviceid: c_int,
    sourceid: c_int,
    detail: c_int,
    root: Window,
    event: Window,
    child: Window,
    root_x: f64,
    root_y: f64,
    event_x: f64,
    event_y: f64,
    flags: c_int,
    buttons: XiButtonState,
    valuators: XiValuatorState,
    mods: XiModifierState,
    group: XiModifierState,
}

#[repr(C)]
struct XiEnterEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    extension: c_int,
    evtype: c_int,
    time: Time,
    deviceid: c_int,
    sourceid: c_int,
    detail: c_int,
    root: Window,
    event: Window,
    child: Window,
    root_x: f64,
    root_y: f64,
    event_x: f64,
    event_y: f64,
    mode: c_int,
    focus: Bool,
    same_screen: Bool,
    buttons: XiButtonState,
    mods: XiModifierState,
    group: XiModifierState,
}

#[repr(C)]
struct XiGesturePinchEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: Bool,
    display: *mut RawDisplay,
    extension: c_int,
    evtype: c_int,
    time: Time,
    deviceid: c_int,
    sourceid: c_int,
    detail: c_int,
    root: Window,
    event: Window,
    child: Window,
    root_x: f64,
    root_y: f64,
    event_x: f64,
    event_y: f64,
    delta_x: f64,
    delta_y: f64,
    delta_unaccel_x: f64,
    delta_unaccel_y: f64,
    scale: f64,
    delta_angle: f64,
    flags: c_int,
    mods: XiModifierState,
    group: XiModifierState,
}

#[repr(C)]
struct XiDeviceInfo {
    deviceid: c_int,
    name: *mut c_char,
    use_: c_int,
    attachment: c_int,
    enabled: Bool,
    num_classes: c_int,
    classes: *mut *mut XiAnyClassInfo,
}

#[repr(C)]
struct XiAnyClassInfo {
    type_: c_int,
    sourceid: c_int,
}

#[repr(C)]
struct XiScrollClassInfo {
    type_: c_int,
    sourceid: c_int,
    number: c_int,
    scroll_type: c_int,
    increment: f64,
    flags: c_int,
}

#[repr(C)]
struct XiTouchClassInfo {
    type_: c_int,
    sourceid: c_int,
    mode: c_int,
    num_touches: c_int,
}

#[repr(C)]
struct XrrModeInfo {
    id: Xid,
    width: c_uint,
    height: c_uint,
    dot_clock: c_ulong,
    h_sync_start: c_uint,
    h_sync_end: c_uint,
    h_total: c_uint,
    h_skew: c_uint,
    v_sync_start: c_uint,
    v_sync_end: c_uint,
    v_total: c_uint,
    name: *mut c_char,
    name_length: c_uint,
    mode_flags: c_ulong,
}

#[repr(C)]
struct XrrScreenResources {
    timestamp: Time,
    config_timestamp: Time,
    ncrtc: c_int,
    crtcs: *mut Xid,
    noutput: c_int,
    outputs: *mut Xid,
    nmode: c_int,
    modes: *mut XrrModeInfo,
}

/// The start of libXrandr's `XRROutputInfo`: what is read of it (the CRTC it is on; none if 0).
#[repr(C)]
struct XrrOutputInfo {
    timestamp: Time,
    crtc: Xid,
}

#[repr(C)]
struct XrrCrtcInfo {
    timestamp: Time,
    x: c_int,
    y: c_int,
    width: c_uint,
    height: c_uint,
    mode: Xid,
    rotation: c_ushort,
    noutput: c_int,
    outputs: *mut Xid,
    rotations: c_ushort,
    npossible: c_int,
    possible: *mut Xid,
}

// ---- The functions --------------------------------------------------------------------------------------------------

type ErrorHandler = unsafe extern "C" fn(*mut RawDisplay, *mut c_void) -> c_int;
type EventPredicate = unsafe extern "C" fn(*mut RawDisplay, *mut RawEvent, XPointer) -> Bool;
type InstantiateCallback = unsafe extern "C" fn(*mut RawDisplay, XPointer, XPointer);
type D = *mut RawDisplay;

/// libX11's functions used (with the screen and connection macros' functions).
struct X11Functions {
    init_threads: unsafe extern "C" fn() -> Status,
    open_display: unsafe extern "C" fn(*const c_char) -> D,
    close_display: unsafe extern "C" fn(D) -> c_int,
    connection_number: unsafe extern "C" fn(D) -> c_int,
    default_screen: unsafe extern "C" fn(D) -> c_int,
    root_window: unsafe extern "C" fn(D, c_int) -> Window,
    set_error_handler: unsafe extern "C" fn(Option<ErrorHandler>) -> Option<ErrorHandler>,
    intern_atoms: unsafe extern "C" fn(D, *mut *mut c_char, c_int, Bool, *mut Atom) -> Status,
    get_atom_name: unsafe extern "C" fn(D, Atom) -> *mut c_char,
    create_window: unsafe extern "C" fn(
        D,
        Window,
        c_int,
        c_int,
        c_uint,
        c_uint,
        c_uint,
        c_int,
        c_uint,
        *mut c_void,
        c_ulong,
        *mut XSetWindowAttributes,
    ) -> Window,
    destroy_window: unsafe extern "C" fn(D, Window) -> c_int,
    map_window: unsafe extern "C" fn(D, Window) -> c_int,
    change_property: unsafe extern "C" fn(D, Window, Atom, Atom, c_int, c_int, *const c_uchar, c_int) -> c_int,
    delete_property: unsafe extern "C" fn(D, Window, Atom) -> c_int,
    #[allow(clippy::type_complexity)]
    get_window_property: unsafe extern "C" fn(
        D,
        Window,
        Atom,
        c_long,
        c_long,
        Bool,
        Atom,
        *mut Atom,
        *mut c_int,
        *mut c_ulong,
        *mut c_ulong,
        *mut *mut c_uchar,
    ) -> c_int,
    free: unsafe extern "C" fn(*mut c_void) -> c_int,
    set_wm_protocols: unsafe extern "C" fn(D, Window, *mut Atom, c_int) -> Status,
    set_class_hint: unsafe extern "C" fn(D, Window, *mut XClassHint) -> c_int,
    pending: unsafe extern "C" fn(D) -> c_int,
    next_event: unsafe extern "C" fn(D, *mut RawEvent) -> c_int,
    filter_event: unsafe extern "C" fn(*mut RawEvent, Window) -> Bool,
    flush: unsafe extern "C" fn(D) -> c_int,
    send_event: unsafe extern "C" fn(D, Window, Bool, c_long, *mut RawEvent) -> Status,
    resize_window: unsafe extern "C" fn(D, Window, c_uint, c_uint) -> c_int,
    move_resize_window: unsafe extern "C" fn(D, Window, c_int, c_int, c_uint, c_uint) -> c_int,
    unmap_window: unsafe extern "C" fn(D, Window) -> c_int,
    raise_window: unsafe extern "C" fn(D, Window) -> c_int,
    translate_coordinates:
        unsafe extern "C" fn(D, Window, Window, c_int, c_int, *mut c_int, *mut c_int, *mut Window) -> Bool,
    define_cursor: unsafe extern "C" fn(D, Window, Cursor) -> c_int,
    create_font_cursor: unsafe extern "C" fn(D, c_uint) -> Cursor,
    create_pixmap_cursor: unsafe extern "C" fn(D, Pixmap, Pixmap, *mut XColor, *mut XColor, c_uint, c_uint) -> Cursor,
    free_cursor: unsafe extern "C" fn(D, Cursor) -> c_int,
    set_selection_owner: unsafe extern "C" fn(D, Atom, Window, Time) -> c_int,
    get_selection_owner: unsafe extern "C" fn(D, Atom) -> Window,
    convert_selection: unsafe extern "C" fn(D, Atom, Atom, Atom, Window, Time) -> c_int,
    lookup_keysym: unsafe extern "C" fn(*mut XKeyEvent, c_int) -> KeySym,
    utf8_lookup_string:
        unsafe extern "C" fn(Xic, *mut XKeyEvent, *mut c_char, c_int, *mut KeySym, *mut Status) -> c_int,
    lookup_string: unsafe extern "C" fn(*mut XKeyEvent, *mut c_char, c_int, *mut KeySym, *mut c_void) -> c_int,
    open_im: unsafe extern "C" fn(D, *mut c_void, *mut c_char, *mut c_char) -> Xim,
    close_im: unsafe extern "C" fn(Xim) -> Status,
    create_ic: unsafe extern "C" fn(Xim, ...) -> Xic,
    destroy_ic: unsafe extern "C" fn(Xic),
    set_ic_focus: unsafe extern "C" fn(Xic),
    unset_ic_focus: unsafe extern "C" fn(Xic),
    utf8_reset_ic: unsafe extern "C" fn(Xic) -> *mut c_char,
    set_ic_values: unsafe extern "C" fn(Xic, ...) -> *mut c_char,
    set_im_values: unsafe extern "C" fn(Xim, ...) -> *mut c_char,
    get_im_values: unsafe extern "C" fn(Xim, ...) -> *mut c_char,
    va_create_nested_list: unsafe extern "C" fn(c_int, ...) -> *mut c_void,
    set_locale_modifiers: unsafe extern "C" fn(*const c_char) -> *mut c_char,
    register_im_instantiate_callback:
        unsafe extern "C" fn(D, *mut c_void, *mut c_char, *mut c_char, Option<InstantiateCallback>, XPointer) -> Bool,
    unregister_im_instantiate_callback:
        unsafe extern "C" fn(D, *mut c_void, *mut c_char, *mut c_char, Option<InstantiateCallback>, XPointer) -> Bool,
    xkb_set_detectable_auto_repeat: unsafe extern "C" fn(D, Bool, *mut Bool) -> Bool,
    select_input: unsafe extern "C" fn(D, Window, c_long) -> c_int,
    query_extension: unsafe extern "C" fn(D, *const c_char, *mut c_int, *mut c_int, *mut c_int) -> Bool,
    get_event_data: unsafe extern "C" fn(D, *mut XGenericEventCookie) -> Bool,
    free_event_data: unsafe extern "C" fn(D, *mut XGenericEventCookie),
    extended_max_request_size: unsafe extern "C" fn(D) -> c_long,
    max_request_size: unsafe extern "C" fn(D) -> c_long,
    refresh_keyboard_mapping: unsafe extern "C" fn(*mut XMappingEvent) -> c_int,
    check_if_event: unsafe extern "C" fn(D, *mut RawEvent, Option<EventPredicate>, XPointer) -> Bool,
    grab_keyboard: unsafe extern "C" fn(D, Window, Bool, c_int, c_int, Time) -> c_int,
    ungrab_keyboard: unsafe extern "C" fn(D, Time) -> c_int,
    query_tree: unsafe extern "C" fn(D, Window, *mut Window, *mut Window, *mut *mut Window, *mut c_uint) -> Status,
    get_window_attributes: unsafe extern "C" fn(D, Window, *mut XWindowAttributes) -> Status,
    match_visual_info: unsafe extern "C" fn(D, c_int, c_int, c_int, *mut XVisualInfo) -> Status,
    visual_id_from_visual: unsafe extern "C" fn(*mut c_void) -> c_ulong,
    create_colormap: unsafe extern "C" fn(D, Window, *mut c_void, c_int) -> Colormap,
    free_colormap: unsafe extern "C" fn(D, Colormap) -> c_int,
    create_pixmap: unsafe extern "C" fn(D, Xid, c_uint, c_uint, c_uint) -> Pixmap,
    free_pixmap: unsafe extern "C" fn(D, Pixmap) -> c_int,
    create_bitmap_from_data: unsafe extern "C" fn(D, Xid, *const c_char, c_uint, c_uint) -> Pixmap,
    create_gc: unsafe extern "C" fn(D, Xid, c_ulong, *mut c_void) -> Gc,
    free_gc: unsafe extern "C" fn(D, Gc) -> c_int,
    init_image: unsafe extern "C" fn(*mut XImage) -> Status,
    put_image: unsafe extern "C" fn(D, Xid, Gc, *mut XImage, c_int, c_int, c_int, c_int, c_uint, c_uint) -> c_int,
    set_window_background_pixmap: unsafe extern "C" fn(D, Window, Pixmap) -> c_int,
    clear_window: unsafe extern "C" fn(D, Window) -> c_int,
    move_window: unsafe extern "C" fn(D, Window, c_int, c_int) -> c_int,
    set_input_focus: unsafe extern "C" fn(D, Window, c_int, Time) -> c_int,
    map_raised: unsafe extern "C" fn(D, Window) -> c_int,
    sync: unsafe extern "C" fn(D, Bool) -> c_int,
}

/// libXi's.
struct XiFunctions {
    query_version: unsafe extern "C" fn(D, *mut c_int, *mut c_int) -> Status,
    select_events: unsafe extern "C" fn(D, Window, *mut XiEventMask, c_int) -> c_int,
    query_device: unsafe extern "C" fn(D, c_int, *mut c_int) -> *mut XiDeviceInfo,
    free_device_info: unsafe extern "C" fn(*mut XiDeviceInfo),
    grab_device: unsafe extern "C" fn(D, c_int, Window, Time, Cursor, c_int, c_int, Bool, *mut XiEventMask) -> Status,
    ungrab_device: unsafe extern "C" fn(D, c_int, Time) -> Status,
}

/// libXext's shapes.
struct ShapeFunctions {
    query_extension: unsafe extern "C" fn(D, *mut c_int, *mut c_int) -> Bool,
    combine_mask: unsafe extern "C" fn(D, Window, c_int, c_int, c_int, Pixmap, c_int),
    combine_rectangles: unsafe extern "C" fn(D, Window, c_int, c_int, c_int, *mut XRectangle, c_int, c_int, c_int),
}

/// (stage 19 WP-N) libXext's sync counters (the X Synchronization extension): what `_NET_WM_SYNC_REQUEST` sets.
struct SyncFunctions {
    query_extension: unsafe extern "C" fn(D, *mut c_int, *mut c_int) -> Bool,
    initialize: unsafe extern "C" fn(D, *mut c_int, *mut c_int) -> Status,
    create_counter: unsafe extern "C" fn(D, XSyncValue) -> Xid,
    set_counter: unsafe extern "C" fn(D, Xid, XSyncValue) -> Status,
    destroy_counter: unsafe extern "C" fn(D, Xid) -> Status,
    query_counter: unsafe extern "C" fn(D, Xid, *mut XSyncValue) -> Status,
}

/// A sync counter's value (sync.h's `XSyncValue`: its high half signed, its low half not).
#[repr(C)]
#[derive(Clone, Copy)]
struct XSyncValue {
    hi: c_int,
    lo: c_uint,
}

/// (stage 19) libXfixes' selections followed.
struct FixesFunctions {
    query_extension: unsafe extern "C" fn(D, *mut c_int, *mut c_int) -> Bool,
    select_selection_input: unsafe extern "C" fn(D, Window, Atom, c_ulong),
}

/// libXrandr's.
struct RandrFunctions {
    query_extension: unsafe extern "C" fn(D, *mut c_int, *mut c_int) -> Bool,
    select_input: unsafe extern "C" fn(D, Window, c_int),
    get_screen_resources_current: unsafe extern "C" fn(D, Window) -> *mut XrrScreenResources,
    free_screen_resources: unsafe extern "C" fn(*mut XrrScreenResources),
    get_crtc_info: unsafe extern "C" fn(D, *mut XrrScreenResources, Xid) -> *mut XrrCrtcInfo,
    free_crtc_info: unsafe extern "C" fn(*mut XrrCrtcInfo),
    get_output_primary: unsafe extern "C" fn(D, Window) -> Xid,
    get_output_info: unsafe extern "C" fn(D, *mut XrrScreenResources, Xid) -> *mut XrrOutputInfo,
    free_output_info: unsafe extern "C" fn(*mut XrrOutputInfo),
}

/// The libraries, loaded once for the process, and their functions.
struct Xlib {
    x: X11Functions,
    xi: XiFunctions,
    /// libXcursor's `XcursorLibraryLoadCursor`.
    xcursor_load: Option<unsafe extern "C" fn(D, *const c_char) -> Cursor>,
    randr: Option<RandrFunctions>,
    /// libXfixes' (stage 19: the clipboard followed).
    fixes: Option<FixesFunctions>,
    /// libXext's shapes.
    shape: Option<ShapeFunctions>,
    /// (stage 19 WP-N) libXext's sync counters.
    sync: Option<SyncFunctions>,
    /// libX11-xcb's `XGetXCBConnection` (the keyboard's keymap through xkbcommon-x11).
    xcb_connection: Option<unsafe extern "C" fn(D) -> *mut c_void>,
    _libraries: Vec<Library>,
}

/// Looks `name` up in `library` as a function pointer of type `F`.
///
/// # Safety
/// `F` must be the symbol's C signature as an `unsafe extern "C" fn`.
unsafe fn function<F: Copy>(library: &Library, name: &CStr) -> Result<F, String> {
    let p = library.symbol(name).ok_or_else(|| format!("no {}", name.to_string_lossy()))?;
    debug_assert_eq!(std::mem::size_of::<F>(), std::mem::size_of::<*mut c_void>());
    // SAFETY: the caller says `F` is the symbol's signature, a function pointer as big as `p`.
    Ok(unsafe { std::mem::transmute_copy::<*mut c_void, F>(&p) })
}

impl Xlib {
    fn load() -> Result<Xlib, String> {
        let x11 = Library::open(&["libX11.so.6", "libX11.so"])?;
        let xi = Library::open(&["libXi.so.6", "libXi.so"])?;
        let l = &x11;
        // SAFETY: each `function` call's type is Xlib.h's (Xutil.h's, XKBlib.h's) signature of its symbol, as
        // `X11Functions` declares it.
        let x = unsafe {
            X11Functions {
                init_threads: function(l, c"XInitThreads")?,
                open_display: function(l, c"XOpenDisplay")?,
                close_display: function(l, c"XCloseDisplay")?,
                connection_number: function(l, c"XConnectionNumber")?,
                default_screen: function(l, c"XDefaultScreen")?,
                root_window: function(l, c"XRootWindow")?,
                set_error_handler: function(l, c"XSetErrorHandler")?,
                intern_atoms: function(l, c"XInternAtoms")?,
                get_atom_name: function(l, c"XGetAtomName")?,
                create_window: function(l, c"XCreateWindow")?,
                destroy_window: function(l, c"XDestroyWindow")?,
                map_window: function(l, c"XMapWindow")?,
                change_property: function(l, c"XChangeProperty")?,
                delete_property: function(l, c"XDeleteProperty")?,
                get_window_property: function(l, c"XGetWindowProperty")?,
                free: function(l, c"XFree")?,
                set_wm_protocols: function(l, c"XSetWMProtocols")?,
                set_class_hint: function(l, c"XSetClassHint")?,
                pending: function(l, c"XPending")?,
                next_event: function(l, c"XNextEvent")?,
                filter_event: function(l, c"XFilterEvent")?,
                flush: function(l, c"XFlush")?,
                send_event: function(l, c"XSendEvent")?,
                resize_window: function(l, c"XResizeWindow")?,
                move_resize_window: function(l, c"XMoveResizeWindow")?,
                unmap_window: function(l, c"XUnmapWindow")?,
                raise_window: function(l, c"XRaiseWindow")?,
                translate_coordinates: function(l, c"XTranslateCoordinates")?,
                define_cursor: function(l, c"XDefineCursor")?,
                create_font_cursor: function(l, c"XCreateFontCursor")?,
                create_pixmap_cursor: function(l, c"XCreatePixmapCursor")?,
                free_cursor: function(l, c"XFreeCursor")?,
                set_selection_owner: function(l, c"XSetSelectionOwner")?,
                get_selection_owner: function(l, c"XGetSelectionOwner")?,
                convert_selection: function(l, c"XConvertSelection")?,
                lookup_keysym: function(l, c"XLookupKeysym")?,
                utf8_lookup_string: function(l, c"Xutf8LookupString")?,
                lookup_string: function(l, c"XLookupString")?,
                open_im: function(l, c"XOpenIM")?,
                close_im: function(l, c"XCloseIM")?,
                create_ic: function(l, c"XCreateIC")?,
                destroy_ic: function(l, c"XDestroyIC")?,
                set_ic_focus: function(l, c"XSetICFocus")?,
                unset_ic_focus: function(l, c"XUnsetICFocus")?,
                utf8_reset_ic: function(l, c"Xutf8ResetIC")?,
                set_ic_values: function(l, c"XSetICValues")?,
                set_im_values: function(l, c"XSetIMValues")?,
                get_im_values: function(l, c"XGetIMValues")?,
                va_create_nested_list: function(l, c"XVaCreateNestedList")?,
                set_locale_modifiers: function(l, c"XSetLocaleModifiers")?,
                register_im_instantiate_callback: function(l, c"XRegisterIMInstantiateCallback")?,
                unregister_im_instantiate_callback: function(l, c"XUnregisterIMInstantiateCallback")?,
                xkb_set_detectable_auto_repeat: function(l, c"XkbSetDetectableAutoRepeat")?,
                select_input: function(l, c"XSelectInput")?,
                query_extension: function(l, c"XQueryExtension")?,
                get_event_data: function(l, c"XGetEventData")?,
                free_event_data: function(l, c"XFreeEventData")?,
                extended_max_request_size: function(l, c"XExtendedMaxRequestSize")?,
                max_request_size: function(l, c"XMaxRequestSize")?,
                refresh_keyboard_mapping: function(l, c"XRefreshKeyboardMapping")?,
                check_if_event: function(l, c"XCheckIfEvent")?,
                grab_keyboard: function(l, c"XGrabKeyboard")?,
                ungrab_keyboard: function(l, c"XUngrabKeyboard")?,
                query_tree: function(l, c"XQueryTree")?,
                get_window_attributes: function(l, c"XGetWindowAttributes")?,
                match_visual_info: function(l, c"XMatchVisualInfo")?,
                visual_id_from_visual: function(l, c"XVisualIDFromVisual")?,
                create_colormap: function(l, c"XCreateColormap")?,
                free_colormap: function(l, c"XFreeColormap")?,
                create_pixmap: function(l, c"XCreatePixmap")?,
                free_pixmap: function(l, c"XFreePixmap")?,
                create_bitmap_from_data: function(l, c"XCreateBitmapFromData")?,
                create_gc: function(l, c"XCreateGC")?,
                free_gc: function(l, c"XFreeGC")?,
                init_image: function(l, c"XInitImage")?,
                put_image: function(l, c"XPutImage")?,
                set_window_background_pixmap: function(l, c"XSetWindowBackgroundPixmap")?,
                clear_window: function(l, c"XClearWindow")?,
                move_window: function(l, c"XMoveWindow")?,
                set_input_focus: function(l, c"XSetInputFocus")?,
                map_raised: function(l, c"XMapRaised")?,
                sync: function(l, c"XSync")?,
            }
        };
        let l = &xi;
        // SAFETY: as above, XInput2.h's signatures.
        let xi_functions = unsafe {
            XiFunctions {
                query_version: function(l, c"XIQueryVersion")?,
                select_events: function(l, c"XISelectEvents")?,
                query_device: function(l, c"XIQueryDevice")?,
                free_device_info: function(l, c"XIFreeDeviceInfo")?,
                grab_device: function(l, c"XIGrabDevice")?,
                ungrab_device: function(l, c"XIUngrabDevice")?,
            }
        };
        let mut libraries = vec![x11, xi];
        let xcursor = Library::open(&["libXcursor.so.1", "libXcursor.so"]).ok();
        // SAFETY: Xcursor.h's signature.
        let xcursor_load = xcursor.as_ref().and_then(|l| unsafe { function(l, c"XcursorLibraryLoadCursor") }.ok());
        let randr_library = Library::open(&["libXrandr.so.2", "libXrandr.so"]).ok();
        let randr = randr_library.as_ref().and_then(|l| {
            // SAFETY: as above, Xrandr.h's signatures.
            unsafe {
                Some(RandrFunctions {
                    query_extension: function(l, c"XRRQueryExtension").ok()?,
                    select_input: function(l, c"XRRSelectInput").ok()?,
                    get_screen_resources_current: function(l, c"XRRGetScreenResourcesCurrent").ok()?,
                    free_screen_resources: function(l, c"XRRFreeScreenResources").ok()?,
                    get_crtc_info: function(l, c"XRRGetCrtcInfo").ok()?,
                    free_crtc_info: function(l, c"XRRFreeCrtcInfo").ok()?,
                    get_output_primary: function(l, c"XRRGetOutputPrimary").ok()?,
                    get_output_info: function(l, c"XRRGetOutputInfo").ok()?,
                    free_output_info: function(l, c"XRRFreeOutputInfo").ok()?,
                })
            }
        });
        let fixes_library = Library::open(&["libXfixes.so.3", "libXfixes.so"]).ok();
        let fixes = fixes_library.as_ref().and_then(|l| {
            // SAFETY: as above, Xfixes.h's signatures.
            unsafe {
                Some(FixesFunctions {
                    query_extension: function(l, c"XFixesQueryExtension").ok()?,
                    select_selection_input: function(l, c"XFixesSelectSelectionInput").ok()?,
                })
            }
        });
        let xext = Library::open(&["libXext.so.6", "libXext.so"]).ok();
        let shape = xext.as_ref().and_then(|l| {
            // SAFETY: as above, shape.h's signatures.
            unsafe {
                Some(ShapeFunctions {
                    query_extension: function(l, c"XShapeQueryExtension").ok()?,
                    combine_mask: function(l, c"XShapeCombineMask").ok()?,
                    combine_rectangles: function(l, c"XShapeCombineRectangles").ok()?,
                })
            }
        });
        let sync = xext.as_ref().and_then(|l| {
            // SAFETY: as above, sync.h's signatures (an XSyncValue passed by value, as its C functions take it).
            unsafe {
                Some(SyncFunctions {
                    query_extension: function(l, c"XSyncQueryExtension").ok()?,
                    initialize: function(l, c"XSyncInitialize").ok()?,
                    create_counter: function(l, c"XSyncCreateCounter").ok()?,
                    set_counter: function(l, c"XSyncSetCounter").ok()?,
                    destroy_counter: function(l, c"XSyncDestroyCounter").ok()?,
                    query_counter: function(l, c"XSyncQueryCounter").ok()?,
                })
            }
        });
        let xcb = Library::open(&["libX11-xcb.so.1", "libX11-xcb.so"]).ok();
        // SAFETY: Xlib-xcb.h's signature (an xcb_connection_t* as a pointer).
        let xcb_connection = xcb.as_ref().and_then(|l| unsafe { function(l, c"XGetXCBConnection") }.ok());
        libraries.extend([xcursor, randr_library, fixes_library, xext, xcb].into_iter().flatten());
        // SAFETY: XInitThreads before any other of Xlib's calls in the process (the library only just loaded, and
        // only this module calls it), once (the libraries are loaded once).
        if unsafe { (x.init_threads)() } == 0 {
            return Err("Xlib can't be used from several threads".into());
        }
        Ok(Xlib { x, xi: xi_functions, xcursor_load, randr, fixes, shape, sync, xcb_connection, _libraries: libraries })
    }
}

/// The libraries, loaded the first time they are asked for, Xlib made safe to use from several threads
/// (`XInitThreads`: the GPU driver's threads use the display too); they stay loaded for the process (Xlib keeps
/// state of its own, its threads' locks among it). Why not if libX11 or libXi isn't there.
fn xlib() -> Result<&'static Xlib, String> {
    static XLIB: OnceLock<Result<Xlib, String>> = OnceLock::new();
    XLIB.get_or_init(Xlib::load).as_ref().map_err(Clone::clone)
}

/// An X error is the request's own failure, ignored where it is made.
unsafe extern "C" fn ignore_error(_: *mut RawDisplay, _: *mut c_void) -> c_int {
    0
}

// ---- Vulkan ---------------------------------------------------------------------------------------------------------

/// What presenting to `window` with Vulkan needs (`VK_KHR_xlib_surface`): the surface
/// made on the display, on the render thread (where the device lives). Only the display's address goes there (an
/// `Rc<Display>` can't): the platform keeps the display open until the device is gone (the core lets go of it on the
/// render thread before the platform's window and display go), and Xlib is XInitThreads'd (the driver's WSI talks to
/// the server through the display's XCB connection, which is thread-safe).
pub fn vulkan_surface(display: &Rc<Display>, window: Window) -> VulkanSurface {
    let raw = display.raw as usize;
    VulkanSurface {
        instance_extensions: vec![khr::surface::NAME, khr::xlib_surface::NAME],
        create_surface: Box::new(move |entry, instance| {
            let loader = khr::xlib_surface::Instance::new(entry, instance);
            let info = vk::XlibSurfaceCreateInfoKHR::default().dpy(raw as *mut _).window(window);
            // SAFETY: the instance was made with VK_KHR_xlib_surface (these instance_extensions); the display is open
            // (its platform keeps it so while the device lives) and the window is its.
            unsafe { loader.create_xlib_surface(&info, None) }.ok()
        }),
        native_window: None,
        size_is_drawable: false,
        transparent: None,
        frame_sink: None,
    }
}

/// (stage 20) What presenting to `window` with OpenGL ES needs (EGL's X11 platform): the display's address (open, as
/// for Vulkan, until the device is gone; XInitThreads'd), the window and its visual (EGL's configuration is that
/// visual's: a transparent window's 32-bit one has the alpha a compositing manager shows it with). Its alpha the
/// visual's for good (a native layer on X11 is a child window over the app's, needing none).
pub fn gles_surface(display: &Rc<Display>, window: Window) -> kompoz_gpu::device::GlesSurface {
    // SAFETY: an all-zero XWindowAttributes is a valid out struct.
    let mut a: XWindowAttributes = unsafe { std::mem::zeroed() };
    // SAFETY: the display is open; `a` a valid out struct; its visual (when asked) the server's, alive with the
    // display.
    let visual = unsafe {
        if (display.x.x.get_window_attributes)(display.raw, window, &mut a) != 0 && !a.visual.is_null() {
            (display.x.x.visual_id_from_visual)(a.visual) as u64
        } else {
            0
        }
    };
    kompoz_gpu::device::GlesSurface {
        window: kompoz_gpu::device::GlesWindow::X11 { display: display.raw as usize, window, visual },
        transparent: None,
    }
}

// ---- Layouts --------------------------------------------------------------------------------------------------------

/// The structs' sizes and fields' offsets as the system's headers have them on 64-bit Linux (a C program printing
/// `sizeof` and `offsetof` against /usr/include/X11, Xlib 1.8, XInput 2.4, XRandR 1.6).
#[cfg(all(test, target_pointer_width = "64"))]
mod tests;
