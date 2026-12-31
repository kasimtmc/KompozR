//! KompozR's platform on X11: its window an X window the window manager decorates, drawn into
//! with Vulkan (`VK_KHR_xlib_surface`), at the desktop's scale (`Xft.dpi`, followed as it changes; `KOMPOZ_SCALE`
//! instead), its frames on the display's beat (the present waits for it; the refresh rate from XRandR's mode under
//! the window); the pointer, its wheel (smooth, as XInput 2 tells it), touch and touchpad pinches through XInput 2
//! (`input`), the keyboard through xkbcommon with an input method (XIM, `keyboard`; what it composes shown in the
//! field on the spot where it can, `preedit`), the clipboard and drops as selections (ICCCM with INCR, `selection`;
//! XDND 5, `dnd`), the app's own drags out to other apps (XDND 5's source: `dnd_source`, `drag`), the cursors of the
//! desktop's theme (libXcursor). A tray icon's panel (`Window(popup = …)`): an undecorated utility window (Motif's
//! hints) kept above, out of the taskbar and the pager, at its anchor's monitor's work area's edge nearer the anchor
//! (`_NET_WORKAREA`, XRandR's monitors), the input focus set as the pointer enters with `focus_on_hover`.
//! libX11, libXi, libXcursor, libXrandr and libX11-xcb are loaded at run time (`ffi`); where libX11 or XInput 2.2
//! isn't there, or `$DISPLAY` isn't set, the app runs on another platform.
//!
//! `KOMPOZ_PLATFORM=x11` runs it on X11 (Xwayland on a Wayland desktop) instead of Wayland.
//!
//! The desktop's services ([`DesktopServices`]: the portal's theme, accent and text size, the
//! screen readers' AT-SPI bridge with the window's place on the screen ([`X11Platform::window_bounds`]), the screen
//! saver held off, a microphone and a camera, the tray icons and notifications) run as on Wayland, through the
//! platform's hooks.
//!
//! All the app's windows are on one connection (the main one and each `Window`'s: [`X11Window`], a handle on it by
//! its id), each an X window of its own, drawn into by a Vulkan device of its own; the events are routed to the
//! window they are for by their X window. The platform works on one window at a time ([`X11Platform::select`]: its
//! state the platform's `win`, the others parked). The clipboard is owned by a window of its own that is never
//! shown (it outlives the app's windows: an `application { }` has none at times).

#[cfg(test)]
mod display_tests;
mod dnd;
mod dnd_source;
mod drag;
pub mod ffi;
mod input;
mod keyboard;
mod layer;
mod metrics;
mod preedit;
mod selection;

use self::dnd::XdndTarget;
use self::drag::{OutgoingDrag, PointerAt};
use self::ffi::{
    Atom, Cursor, Decoded, Display, InputMethod, NONE, Time, Window, XEvent, XPoint, XiEvent, gles_surface,
    vulkan_surface,
};
use self::input::{Devices, Input};
use self::keyboard::X11Keyboard;
use self::selection::{Clipboard, IncrReader, part_size};
use super::desktop::{DesktopServices, open_uri};
use super::event_loop::{EventLoop, Waker};
use super::pointer_settings;
use super::sys::{self, PollFd};
use crate::app::backdrop::kde_blur_region_words;
use crate::app::{
    AppConfig, AppContent, AppWindows, DisplayPlatform, Event, MenuBarShown, Metrics, MouseButton, Platform, TrayImage,
    TrayMenuItem, WindowAction, WindowSpec,
};
use crate::linux::transfer::{Payload, X11_TEXT_TYPES};
use crate::system::{log, preferred_language};
use kompoz_gpu::device::{Backend, SharedSize, Surface};
use kompoz_graphics::{IntOffset, IntRect, IntSize, Rect};
use kompoz_ui::KompozHost;
use kompoz_ui::clipboard::{ClipDataReader, ClipEntry, ClipItem, ClipMetadata, is_plain_text_type};
use kompoz_ui::draganddrop::PlatformDragAndDrop;
use kompoz_ui::media_query::{MediaInfo, PointerPrecision};
use kompoz_ui::platform::{ImeOptions, PlatformCallbacks, PointerIcon, TextEditState};
use kompoz_ui::platform_text_layout::{PlatformTextLayout, caret_area};
use kompoz_ui::window::{LayerLevel, WindowBackdrop, WindowId, WindowPlacement, WindowPopup, WindowRequest};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::collections::VecDeque;
use std::ffi::{CStr, c_long};
use std::process::ExitCode;
use std::rc::Rc;
use std::rc::Weak;
use std::sync::Arc;
use std::time::Duration;

/// X11 among the display platforms ([`DISPLAY_PLATFORMS`](crate::app::DISPLAY_PLATFORMS)).
pub const PLATFORM: DisplayPlatform = DisplayPlatform { name: "x11", run };

/// The app on X11 until it quits (what the program returns), or none where it can't run there: no
/// X display, its libraries or XInput 2.2 missing. Its windows share one connection: the root core's (the main
/// window's, or the app's composition's without one) and each `Window`'s, a handle on it by id.
fn run(config: &AppConfig, content: AppContent) -> Option<ExitCode> {
    let platform = match X11Platform::connect() {
        Ok(platform) => platform,
        Err(why) => {
            if std::env::var("KOMPOZ_PLATFORM").is_ok_and(|p| p == "x11") {
                log(&format!("kompoz: X11: {why}"));
            }
            return None;
        }
    };
    let x11 = Rc::new(RefCell::new(platform));
    let app_id = match content {
        AppContent::Application(_) => WindowId::APPLICATION,
        AppContent::Window(_) => WindowId::MAIN,
    };
    x11.borrow_mut().app_id = app_id;
    // (stage 19: the file manager and handlers with their answer, folders watched)
    crate::linux::shell::install();
    // (stage 20: whether the desktop keeps the dark theme as its own setting, for the apps' own to be hidden)
    crate::linux::desktop::tell_system_settings(true);
    // (stage 20: the KompozR libraries' installers — each linked or added library's start hook, after the
    // platform's own services, before the first window: kompoz_platform_sys::library)
    kompoz_platform_sys::library::start_libraries(kompoz_platform_sys::library::Start::new(
        kompoz_platform_sys::library::PlatformKind::X11,
    ));
    let root = content.core(X11Window::new(&x11, app_id), config);
    let make = {
        let x11 = x11.clone();
        Box::new(move |r: &WindowRequest| Some(X11Window::new(&x11, r.id())))
    };
    let mut windows = AppWindows::new(root, make);
    if !windows.start() {
        kompoz_platform_sys::library::stop_libraries(kompoz_platform_sys::library::PlatformKind::X11);
        crate::linux::desktop::tell_system_settings(false);
        return Some(ExitCode::FAILURE);
    }
    run_loop(&mut windows, &x11);
    drop(windows); // (the windows and their devices before the connection)
    kompoz_platform_sys::library::stop_libraries(kompoz_platform_sys::library::PlatformKind::X11);
    crate::linux::desktop::tell_system_settings(false);
    Some(ExitCode::SUCCESS)
}

/// (stage 20) A place in ICCCM's WM_SIZE_HINTS (`hints`: flags, x, y, ...): the flags USPosition | PPosition (the
/// place the app's own, as AWT asks for a window not placed by the platform and GTK's `gtk_window_move` — a window
/// manager keeps such a place rather than its own placing, KWin and Mutter included), and `at`, the X window's outer
/// place.
fn position_hint(hints: &mut [c_long; 18], at: (i32, i32)) {
    hints[0] |= 1 | 4;
    hints[1] = at.0 as c_long;
    hints[2] = at.1 as c_long;
}

/// (stage 20) The Motif hints (`_MOTIF_WM_HINTS`: flags, functions, decorations, input mode, status) of a window the
/// window manager `decorated` or not, that the user minimizes and maximizes or not (`WindowSpec::minimizable`,
/// `maximizable`): an undecorated window's decorations none; Minimize and Maximize taken out of what the window
/// manager does and of its frame's buttons where the window has them not (`MWM_FUNC_ALL` and `MWM_DECOR_ALL` with
/// the ones left out). None: no hints (decorated, both).
fn motif_hints(decorated: bool, minimizable: bool, maximizable: bool) -> Option<[c_long; 5]> {
    const FUNCTIONS: c_long = 1; // (MWM_HINTS_FUNCTIONS)
    const DECORATIONS: c_long = 2; // (MWM_HINTS_DECORATIONS)
    const ALL: c_long = 1; // (MWM_FUNC_ALL, MWM_DECOR_ALL: all but those named)
    let (mut functions, mut decorations) = (ALL, ALL);
    if !minimizable {
        functions |= 8; // (MWM_FUNC_MINIMIZE)
        decorations |= 32; // (MWM_DECOR_MINIMIZE)
    }
    if !maximizable {
        functions |= 16; // (MWM_FUNC_MAXIMIZE)
        decorations |= 64; // (MWM_DECOR_MAXIMIZE)
    }
    let flags = if functions == ALL { 0 } else { FUNCTIONS };
    match decorated {
        true if flags == 0 => None,
        true => Some([flags | DECORATIONS, functions, decorations, 0, 0]),
        false => Some([flags | DECORATIONS, if flags == 0 { 0 } else { functions }, 0, 0, 0]),
    }
}

/// ICCCM's WM_NORMAL_HINTS for a window of `size` (its X window's): not `resizable`, that size its least and its
/// largest; else the least size `min_size` where there is one (the room for its shadow in it); and the place the app
/// asked for, if it did. (flags, x, y, width, height, min w/h, max w/h, increments, aspects, base w/h, gravity)
fn normal_hints(
    resizable: bool,
    size: (i32, i32),
    min_size: Option<(i32, i32)>,
    asked_position: Option<(i32, i32)>,
) -> [c_long; 18] {
    let mut hints = [0 as c_long; 18];
    if !resizable {
        hints[0] = 16 | 32; // (PMinSize | PMaxSize)
        hints[5] = size.0 as c_long;
        hints[6] = size.1 as c_long;
        hints[7] = size.0 as c_long;
        hints[8] = size.1 as c_long;
    } else if let Some((mw, mh)) = min_size {
        hints[0] = 16; // (PMinSize)
        hints[5] = mw as c_long;
        hints[6] = mh as c_long;
    }
    if let Some(at) = asked_position {
        position_hint(&mut hints, at);
    }
    hints
}

/// (stage 19) EWMH's `_NET_WM_MOVERESIZE` direction resizing from `edge` (`_NET_WM_MOVERESIZE_SIZE_TOPLEFT` 0 …
/// `_LEFT` 7, clockwise).
fn moveresize_direction(edge: crate::app::ResizeEdge) -> c_long {
    use crate::app::ResizeEdge as E;
    match edge {
        E::TopLeft => 0,
        E::Top => 1,
        E::TopRight => 2,
        E::Right => 3,
        E::BottomRight => 4,
        E::Bottom => 5,
        E::BottomLeft => 6,
        E::Left => 7,
    }
}

/// The loop: the X events read (each through the input method first) and handed to the cores of the
/// windows they are for, the windows synced with their requests, then a frame of each window that wants one — the
/// pause until the earliest is due the hosts' for work between frames, and what comes meanwhile handled before it
/// (the present waits for the display's beat: frames are paced, not sent ahead) — or a wait for an X event, a wake
/// (the hosts' waker, a signal) or the next coroutine delay.
fn run_loop(windows: &mut AppWindows<X11Window>, x11: &Rc<RefCell<X11Platform>>) {
    let mut need_frame: HashMap<WindowId, bool> = HashMap::new();
    let mut busy: HashMap<WindowId, bool> = HashMap::new();
    loop {
        x11.borrow_mut().pump();
        let mut quit = false;
        let events = x11.borrow_mut().take_events();
        for (id, e) in events {
            quit |= e == Event::Quit;
            windows.handle(id, &e);
            need_frame.insert(id, true);
        }
        if quit {
            break;
        }
        windows.sync();
        let ids = windows.ids();
        let wanted: Vec<WindowId> = ids
            .iter()
            .copied()
            .filter(|id| {
                *need_frame.get(id).unwrap_or(&true)
                    || *busy.get(id).unwrap_or(&false)
                    || windows.core(*id).is_some_and(|c| c.scripted())
            })
            .collect();
        if !wanted.is_empty() {
            let due = wanted.iter().filter_map(|&id| windows.core(id).and_then(|c| c.frame_due())).min();
            if let Some(due) = due {
                let at = sys::monotonic_now();
                if at < due {
                    for core in windows.cores_mut() {
                        core.idle(due - at);
                    }
                    let at = sys::monotonic_now();
                    if at < due {
                        if !x11.borrow_mut().wait(Some(Duration::from_nanos((due - at) as u64))) {
                            break;
                        }
                        continue;
                    }
                }
            }
            let mut wake_at: Option<i64> = None;
            for id in wanted {
                need_frame.insert(id, false);
                let Some(core) = windows.core_mut(id) else { continue };
                let next = core.frame(None);
                quit |= next.quit;
                busy.insert(id, next.busy);
                if !next.busy {
                    wake_at = match (wake_at, next.wake_at) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        (a, b) => a.or(b),
                    };
                }
            }
            windows.sync();
            if quit || windows.quitting() {
                break;
            }
            let any_busy = busy.values().any(|b| *b);
            x11.borrow().event_loop.set_deadline(if any_busy { None } else { wake_at });
            continue;
        }
        if windows.quitting() {
            break;
        }
        if !x11.borrow_mut().wait(None) {
            break; // (the X server went away)
        }
    }
    windows.quit();
}

/// The atoms the window speaks with, by their names.
macro_rules! atoms {
    ($($field:ident = $name:literal),* $(,)?) => {
        #[allow(non_snake_case)]
        #[derive(Clone, Copy, Debug)]
        struct Atoms { $($field: Atom),* }

        impl Atoms {
            fn intern(display: &Display) -> Atoms {
                let names: &[&CStr] = &[$($name),*];
                let mut atoms = display.intern_atoms(names).into_iter();
                Atoms { $($field: atoms.next().unwrap_or(NONE)),* }
            }
        }
    };
}

atoms! {
    WM_PROTOCOLS = c"WM_PROTOCOLS",
    WM_CHANGE_STATE = c"WM_CHANGE_STATE",
    _NET_WM_STATE = c"_NET_WM_STATE",
    _NET_WM_STATE_MAXIMIZED_VERT = c"_NET_WM_STATE_MAXIMIZED_VERT",
    _NET_WM_STATE_MAXIMIZED_HORZ = c"_NET_WM_STATE_MAXIMIZED_HORZ",
    _NET_WM_STATE_FULLSCREEN = c"_NET_WM_STATE_FULLSCREEN",
    _NET_WM_STATE_HIDDEN = c"_NET_WM_STATE_HIDDEN",
    _NET_WM_STATE_ABOVE = c"_NET_WM_STATE_ABOVE",
    _NET_WM_STATE_BELOW = c"_NET_WM_STATE_BELOW",
    _NET_WM_STATE_SKIP_TASKBAR = c"_NET_WM_STATE_SKIP_TASKBAR",
    _NET_WM_STATE_SKIP_PAGER = c"_NET_WM_STATE_SKIP_PAGER",
    _NET_WM_STATE_STICKY = c"_NET_WM_STATE_STICKY",
    _NET_WM_DESKTOP = c"_NET_WM_DESKTOP",
    _NET_WM_MOVERESIZE = c"_NET_WM_MOVERESIZE",
    _GTK_SHOW_WINDOW_MENU = c"_GTK_SHOW_WINDOW_MENU",
    _GTK_FRAME_EXTENTS = c"_GTK_FRAME_EXTENTS",
    _NET_FRAME_EXTENTS = c"_NET_FRAME_EXTENTS",
    _GTK_THEME_VARIANT = c"_GTK_THEME_VARIANT",
    _NET_WORKAREA = c"_NET_WORKAREA",
    _NET_ACTIVE_WINDOW = c"_NET_ACTIVE_WINDOW",
    _NET_STARTUP_ID = c"_NET_STARTUP_ID",
    _NET_WM_USER_TIME = c"_NET_WM_USER_TIME",
    _NET_WM_ICON = c"_NET_WM_ICON",
    _MOTIF_WM_HINTS = c"_MOTIF_WM_HINTS",
    WM_DELETE_WINDOW = c"WM_DELETE_WINDOW",
    _NET_WM_PING = c"_NET_WM_PING",
    _NET_WM_SYNC_REQUEST = c"_NET_WM_SYNC_REQUEST",
    _NET_WM_SYNC_REQUEST_COUNTER = c"_NET_WM_SYNC_REQUEST_COUNTER",
    _NET_WM_NAME = c"_NET_WM_NAME",
    _NET_WM_PID = c"_NET_WM_PID",
    _NET_WM_WINDOW_TYPE = c"_NET_WM_WINDOW_TYPE",
    _NET_WM_WINDOW_TYPE_DOCK = c"_NET_WM_WINDOW_TYPE_DOCK",
    _NET_WM_STRUT = c"_NET_WM_STRUT",
    _NET_WM_STRUT_PARTIAL = c"_NET_WM_STRUT_PARTIAL",
    _NET_WM_WINDOW_TYPE_NORMAL = c"_NET_WM_WINDOW_TYPE_NORMAL",
    _NET_WM_WINDOW_TYPE_UTILITY = c"_NET_WM_WINDOW_TYPE_UTILITY",
    UTF8_STRING = c"UTF8_STRING",
    CLIPBOARD = c"CLIPBOARD",
    TARGETS = c"TARGETS",
    INCR = c"INCR",
    TEXT = c"TEXT",
    RESOURCE_MANAGER = c"RESOURCE_MANAGER",
    MANAGER = c"MANAGER",
    _XSETTINGS_SETTINGS = c"_XSETTINGS_SETTINGS",
    KOMPOZ_SELECTION = c"KOMPOZ_SELECTION",
    XdndAware = c"XdndAware",
    XdndEnter = c"XdndEnter",
    XdndPosition = c"XdndPosition",
    XdndStatus = c"XdndStatus",
    XdndLeave = c"XdndLeave",
    XdndDrop = c"XdndDrop",
    XdndFinished = c"XdndFinished",
    XdndSelection = c"XdndSelection",
    XdndTypeList = c"XdndTypeList",
    XdndActionCopy = c"XdndActionCopy",
    XdndActionMove = c"XdndActionMove",
    XdndActionLink = c"XdndActionLink",
    XdndProxy = c"XdndProxy",
    _NET_WM_WINDOW_TYPE_DND = c"_NET_WM_WINDOW_TYPE_DND",
    _KDE_NET_WM_APPMENU_SERVICE_NAME = c"_KDE_NET_WM_APPMENU_SERVICE_NAME",
    _KDE_NET_WM_APPMENU_OBJECT_PATH = c"_KDE_NET_WM_APPMENU_OBJECT_PATH",
    _KDE_NET_WM_BLUR_BEHIND_REGION = c"_KDE_NET_WM_BLUR_BEHIND_REGION",
}

/// (stage 19) How long a later launch's startup notification id is kept for a `to_front`.
const HANDED_STARTUP_NS: i64 = 10_000_000_000;

/// (stage 19) The time a startup notification id carries (the spec's `…_TIME<server time>`), if it has one.
fn startup_time(id: &str) -> Option<Time> {
    let at = id.rfind("_TIME")?;
    id[at + 5..].parse::<Time>().ok().filter(|&t| t != 0)
}

/// The X connection's token in the event loop.
const DISPLAY_SOURCE: u32 = 0;

/// The longest a selection's owner is waited for.
const SELECTION_WAIT_NS: i64 = 1_000_000_000;

/// The input method and what it is told: whether a field takes typing, whether the window has the focus, where the
/// field's caret is (what is composed shows under it); whether what it composes on the spot is shown in the field.
struct Ime {
    method: InputMethod,
    active: bool,
    focused: bool,
    spot: XPoint,
    composing: bool,
}

impl Ime {
    /// The context focused while a field takes typing in the focused window, told where.
    fn tell(&mut self) {
        self.method.focus(self.active && self.focused, self.spot);
    }

    /// What the input method composes on the spot, if it changed: as the core's event while a field takes typing
    /// (none composed: told only if something was shown — an empty composing text takes the field's selection).
    fn preedit(&mut self) -> Option<Event> {
        let (text, (start, end)) = self.method.take_preedit()?;
        if !self.active || (text.is_empty() && !self.composing) {
            return None;
        }
        self.composing = !text.is_empty();
        let cursor = (!text.is_empty()).then_some((start, end));
        Some(Event::Preedit { text, cursor })
    }

    /// What the input method composes given up, not told (the field it was for went, or the app changed it).
    fn reset(&mut self) {
        self.method.reset();
        self.composing = false;
    }
}

/// The cursors made, as X's, for each of KompozR's, and each window's (its host's).
struct Cursors {
    made: [Cursor; 18],
    icons: HashMap<Window, PointerIcon>,
}

/// What the platform and the host's callbacks share; each cell borrowed only for a moment, never across a call into
/// the host.
struct Shared {
    display: Rc<Display>,
    atoms: Atoms,
    /// The window the platform works on (its `win`'s).
    window: Cell<Window>,
    /// A window never shown that owns the clipboard and asks for selections (the app's, whichever windows it has).
    selection: Window,
    /// The last input event's time (what selections are owned and asked for at).
    last_time: Cell<Time>,
    clipboard: RefCell<Clipboard>,
    /// The names of the atoms read (they never change on a server).
    atom_names: RefCell<HashMap<Atom, String>>,
    /// Counted up as each drop is done with: what a drop offers is read only until then.
    drop_generation: Cell<u64>,
    cursors: RefCell<Cursors>,
    ime: RefCell<Ime>,
    waker: Waker,
    /// A drag of the app's own the host asked the platform to take, started once the event that moved it out of
    /// the window is handled ([`Platform::handled`]).
    drag_request: RefCell<Option<PlatformDragAndDrop>>,
    /// A drag can be taken: the window is open and the pointer (or a finger) has been seen.
    can_drag: Cell<bool>,
    /// A drag of the app's own runs.
    dragging: Cell<bool>,
}

impl Shared {
    /// The desktop theme's cursor for the one `window`'s host shows (libXcursor), else X's own: X keeps a cursor for
    /// each window.
    fn show_cursor(&self, window: Window) {
        if window == NONE {
            return;
        }
        let mut cursors = self.cursors.borrow_mut();
        let icon = cursors.icons.get(&window).copied().unwrap_or_default();
        let (i, name, shape) = match icon {
            PointerIcon::Default => (0, c"default", ffi::XC_LEFT_PTR),
            PointerIcon::Hand => (1, c"pointer", ffi::XC_HAND2),
            PointerIcon::Text | PointerIcon::Handwriting => (2, c"text", ffi::XC_XTERM),
            PointerIcon::Crosshair => (3, c"crosshair", ffi::XC_CROSSHAIR),
            PointerIcon::Move => (4, c"move", ffi::XC_FLEUR),
            PointerIcon::ResizeHorizontal => (5, c"ew-resize", ffi::XC_SB_H_DOUBLE_ARROW),
            PointerIcon::ResizeVertical => (6, c"ns-resize", ffi::XC_SB_V_DOUBLE_ARROW),
            PointerIcon::NotAllowed => (7, c"not-allowed", ffi::XC_X_CURSOR),
            PointerIcon::Wait => (8, c"wait", ffi::XC_WATCH),
            // (stage 20) No cursor over the window: an empty one of its own (made once)
            PointerIcon::Hidden => {
                if cursors.made[17] == NONE {
                    cursors.made[17] = self.display.empty_cursor(window);
                }
                self.display.define_cursor(window, cursors.made[17]);
                self.display.flush();
                return;
            }
            PointerIcon::Resize(edge) => {
                use kompoz_ui::window::ResizeEdge as E;
                match edge {
                    E::Top => (9, c"n-resize", ffi::XC_TOP_SIDE),
                    E::Bottom => (10, c"s-resize", ffi::XC_BOTTOM_SIDE),
                    E::Left => (11, c"w-resize", ffi::XC_LEFT_SIDE),
                    E::Right => (12, c"e-resize", ffi::XC_RIGHT_SIDE),
                    E::TopLeft => (13, c"nw-resize", ffi::XC_TOP_LEFT_CORNER),
                    E::TopRight => (14, c"ne-resize", ffi::XC_TOP_RIGHT_CORNER),
                    E::BottomLeft => (15, c"sw-resize", ffi::XC_BOTTOM_LEFT_CORNER),
                    E::BottomRight => (16, c"se-resize", ffi::XC_BOTTOM_RIGHT_CORNER),
                }
            }
        };
        if cursors.made[i] == NONE {
            cursors.made[i] = self.display.theme_cursor(name).unwrap_or_else(|| self.display.font_cursor(shape));
        }
        self.display.define_cursor(window, cursors.made[i]);
        self.display.flush();
    }

    /// `atom`'s name (asked of the server once).
    fn atom_name(&self, atom: Atom) -> Option<String> {
        if let Some(name) = self.atom_names.borrow().get(&atom) {
            return Some(name.clone());
        }
        let name = self.display.atom_name(atom)?;
        self.atom_names.borrow_mut().insert(atom, name.clone());
        Some(name)
    }

    /// An event `matches` takes waited for (what else comes stays queued), a second at most.
    fn wait_for(&self, matches: &mut dyn FnMut(&XEvent) -> bool) -> Option<XEvent> {
        let deadline = sys::monotonic_now() + SELECTION_WAIT_NS;
        self.display.flush();
        loop {
            if let Some(e) = self.display.check_if_event(matches) {
                return Some(e);
            }
            let left = deadline - sys::monotonic_now();
            if left <= 0 {
                return None;
            }
            let mut fds = [PollFd::readable(self.display.connection_fd())];
            let _ = sys::poll(&mut fds, Some(Duration::from_nanos(left as u64)));
        }
    }

    /// `selection` asked for as `target` (into our KOMPOZ_SELECTION) and its answer read, in parts if it comes in
    /// parts (INCR): its bytes and type; none if refused, or no answer within a second.
    fn convert(&self, selection: Atom, target: Atom, time: Time) -> Option<(Vec<u8>, Atom)> {
        let (d, a, window) = (&self.display, &self.atoms, self.selection);
        if window == NONE {
            return None;
        }
        d.delete_property(window, a.KOMPOZ_SELECTION);
        d.convert_selection(selection, target, a.KOMPOZ_SELECTION, window, time);
        let answer = self.wait_for(&mut |e| {
            matches!(e.decode(), Decoded::SelectionNotify { requestor, selection: s, .. }
                if requestor == window && s == selection)
        })?;
        let Decoded::SelectionNotify { property, .. } = answer.decode() else { return None };
        if property == NONE {
            return None;
        }
        let first = d.property(window, a.KOMPOZ_SELECTION, true)?;
        if first.kind != a.INCR {
            return Some((first.bytes, first.kind));
        }
        // INCR: each part a new value of the property, deleted once read; an empty one ends it. (A new value whose
        // property is gone was read already: the INCR's own, its notice still queued, or a part read early.)
        let mut reader = IncrReader::default();
        let mut kind = target;
        loop {
            self.wait_for(&mut |e| {
                matches!(e.decode(), Decoded::Property { window: w, atom, state }
                    if w == window && atom == a.KOMPOZ_SELECTION && state == ffi::PROPERTY_NEW_VALUE)
            })?;
            let Some(part) = d.property(window, a.KOMPOZ_SELECTION, true) else { continue };
            if !part.bytes.is_empty() {
                kind = part.kind;
            }
            if let Some(all) = reader.part(&part.bytes) {
                return Some((all, kind));
            }
        }
    }

    /// The types `selection`'s owner offers (its `TARGETS`, as names), asked for at `time`; none if it doesn't
    /// say.
    fn targets_of(&self, selection: Atom, time: Time) -> Option<Vec<String>> {
        let (bytes, kind) = self.convert(selection, self.atoms.TARGETS, time)?;
        if kind != ffi::XA_ATOM && kind != self.atoms.TARGETS {
            return None;
        }
        let (atoms, _) = bytes.as_chunks::<{ std::mem::size_of::<c_long>() }>();
        Some(atoms.iter().filter_map(|&a| self.atom_name(c_long::from_ne_bytes(a) as Atom)).collect())
    }

    /// What the clipboard holds (all of it): the app's own entry if it holds it; else the
    /// owner's, of the types it offers (UTF-8 and Latin-1 text if it doesn't say), read as they are asked for while
    /// it owns the clipboard.
    fn clip_entry(self: &Rc<Self>) -> Option<ClipEntry> {
        let owner = self.display.selection_owner(self.atoms.CLIPBOARD);
        {
            let c = self.clipboard.borrow();
            if owner == self.selection && c.owned {
                return c.payload.as_ref().map(|p| p.entry().clone());
            }
        }
        if owner == NONE {
            return None;
        }
        let time = self.last_time.get();
        let types = self
            .targets_of(self.atoms.CLIPBOARD, time)
            .unwrap_or_else(|| vec!["UTF8_STRING".to_string(), "STRING".to_string()]);
        let metadata = ClipMetadata::of_offered(&types);
        let data: Vec<String> = types.into_iter().filter(|t| metadata.mime_types().contains(t)).collect();
        if data.is_empty() {
            return None;
        }
        let reader = SelectionReader {
            shared: Rc::downgrade(self),
            selection: self.atoms.CLIPBOARD,
            owner,
            time,
            drop_generation: None,
        };
        Some(ClipEntry::with_metadata(vec![ClipItem::from_reader(data, Rc::new(reader))], metadata))
    }

    /// `entry` on the clipboard (all its types: [`Payload::for_linux_clipboard`]): the clipboard's own hidden window
    /// (made with the connection, kept while it lives: the app copies with no window of its own open, from
    /// `application { }` or a tray icon) owns CLIPBOARD, answering for it with each type the entry is offered as;
    /// none: the clipboard let go.
    fn set_clip_entry(&self, entry: Option<ClipEntry>) {
        let window = self.selection;
        let Some(entry) = entry else {
            let owned = std::mem::take(&mut self.clipboard.borrow_mut().owned);
            if owned {
                self.display.set_selection_owner(self.atoms.CLIPBOARD, NONE, self.last_time.get());
            }
            let mut c = self.clipboard.borrow_mut();
            c.payload = None;
            c.targets.clear();
            return;
        };
        let payload = Payload::for_linux_clipboard(&entry); // (another app's read now: it goes once the app owns it)
        let names = payload.offered(X11_TEXT_TYPES);
        let targets: Vec<(Atom, String)> = names.into_iter().map(|n| (self.display.intern_atom(&n), n)).collect();
        self.display.set_selection_owner(self.atoms.CLIPBOARD, window, self.last_time.get());
        let mut c = self.clipboard.borrow_mut();
        c.payload = Some(payload);
        c.targets = targets;
        c.owned = window != NONE && self.display.selection_owner(self.atoms.CLIPBOARD) == window;
    }

    /// Another app asking for the clipboard the app holds: what types it can have, or one
    /// of them (in parts when it is larger than a request carries).
    fn answer_selection(&self, requestor: Window, selection: Atom, target: Atom, property: Atom, time: Time) {
        let (d, a) = (&self.display, &self.atoms);
        let into = if property != NONE { property } else { target }; // (an obsolete client's)
        let mut answered = NONE;
        let mut c = self.clipboard.borrow_mut();
        if selection == a.CLIPBOARD && c.owned {
            if target == a.TARGETS {
                let mut targets = vec![a.TARGETS as c_long];
                targets.extend(c.targets.iter().map(|t| t.0 as c_long));
                d.set_property_32(requestor, into, ffi::XA_ATOM, &targets);
                answered = into;
            } else if let Some(name) = c.target_name(target).map(str::to_string)
                && let Some(bytes) = c.payload.as_ref().and_then(|p| p.bytes(&name, X11_TEXT_TYPES))
            {
                let kind = if target == a.TEXT { a.UTF8_STRING } else { target };
                if bytes.len() > part_size(d.max_request_bytes()) {
                    d.select_input(requestor, ffi::PROPERTY_CHANGE_MASK);
                    d.set_property_32(requestor, into, a.INCR, &[bytes.len() as c_long]);
                    c.transfers.start(requestor, into, kind, bytes);
                } else {
                    d.set_property_8(requestor, into, kind, &bytes);
                }
                answered = into;
            }
        }
        drop(c);
        d.send_selection_notify(requestor, selection, target, answered, time);
        d.flush();
    }

    /// A requestor took a part of a transfer (deleted the property): the next one, and an empty one after the last
    ///.
    fn send_next_part(&self, window: Window, property: Atom) {
        let d = &self.display;
        let next = self.clipboard.borrow_mut().transfers.next_part(window, property, part_size(d.max_request_bytes()));
        let Some((part, data)) = next else { return };
        d.set_property_8(window, property, part.kind, &data[part.range]);
        if part.done {
            d.select_input(window, ffi::NO_EVENT_MASK);
        }
        d.flush();
    }

    /// What a drop from another app offers (`offered`: its types, the drag's `XdndSelection` asked for at `time`),
    /// read as it is asked for until the drop is done.
    fn drop_entry(self: &Rc<Self>, offered: &[(Atom, String)], time: Time) -> ClipEntry {
        let names: Vec<String> = offered.iter().map(|t| t.1.clone()).collect();
        let metadata = ClipMetadata::of_offered(&names);
        let reader = SelectionReader {
            shared: Rc::downgrade(self),
            selection: self.atoms.XdndSelection,
            owner: NONE,
            time,
            drop_generation: Some(self.drop_generation.get()),
        };
        ClipEntry::with_metadata(vec![ClipItem::from_reader(names, Rc::new(reader))], metadata)
    }
}

/// Reads a type of another app's selection: the clipboard while the same window owns it, or a drop's
/// `XdndSelection` until that drop is done.
struct SelectionReader {
    shared: Weak<Shared>,
    selection: Atom,
    /// The clipboard's owner when it was read (a drop's: none).
    owner: Window,
    time: Time,
    /// The drop it is of (the shared count then).
    drop_generation: Option<u64>,
}

impl ClipDataReader for SelectionReader {
    fn read(&self, mime_type: &str) -> Option<Vec<u8>> {
        let shared = self.shared.upgrade()?;
        match self.drop_generation {
            Some(g) if shared.drop_generation.get() != g => return None,
            None if shared.display.selection_owner(self.selection) != self.owner => return None,
            _ => {}
        }
        let target = shared.display.intern_atom(mime_type);
        let (bytes, kind) = shared.convert(self.selection, target, self.time)?;
        // (Text asked for by a UTF-8 name and given as Latin-1 `STRING`: made UTF-8, as the name says.)
        if kind == ffi::XA_STRING && mime_type != "STRING" && is_plain_text_type(mime_type) {
            return Some(bytes.iter().map(|&b| char::from(b)).collect::<String>().into_bytes());
        }
        Some(bytes)
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        for &c in &self.cursors.borrow().made {
            if c != NONE {
                self.display.free_cursor(c);
            }
        }
        self.display.destroy_window(self.selection);
    }
}

/// The callbacks the X11 platform gives a window's host: waking the loop, the input method told
/// about the field taking typing (while the window has the focus), its cursor, the clipboard, links.
struct X11Callbacks {
    shared: Rc<Shared>,
    /// The window's X window (another as it is hidden and shown again).
    window: Rc<Cell<Window>>,
    /// The field its host told last: whether it takes typing, where (the window's pixels).
    field: Rc<Cell<(bool, XPoint)>>,
    /// The X window the input method's context is on (the focused one).
    ime_window: Rc<Cell<Window>>,
    /// The field's caret box (px) and text as its host told them, and its text layout while its session is open:
    /// where the spot goes (under the caret's glyph, where the layout is known).
    place: RefCell<(Rect, TextEditState, Option<PlatformTextLayout>)>,
}

impl X11Callbacks {
    /// The input method's spot for the field: under its caret (its glyph's, where its layout is known).
    fn spot(&self) -> XPoint {
        let place = self.place.borrow();
        let area = caret_area(place.0, &place.1, place.2.as_ref());
        let spot = |v: f32| v.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16;
        XPoint { x: spot(area.left), y: spot(area.bottom) }
    }

    /// The field (taking typing or not) at `at` told the input method, if its context is on this window.
    fn tell_field(&self, active: bool, at: XPoint) {
        self.field.set((active, at));
        if self.ime_window.get() != self.window.get() {
            return; // (told it as the window gets the focus)
        }
        let mut ime = self.shared.ime.borrow_mut();
        if !active && ime.active {
            ime.reset();
        }
        ime.active = active;
        ime.spot = at;
        ime.tell();
    }
}

impl std::ops::Deref for X11Callbacks {
    type Target = Rc<Shared>;
    fn deref(&self) -> &Rc<Shared> {
        &self.shared
    }
}

/// (stage 17 V7) A native layer on X11 ([`kompoz_ui::platform::NativeLayer`]: a video's): a child window of the
/// app's at the layer's place, over its content (X composites no sibling with another's alpha), its outline cut
/// (shapes) to the part that shows less what the app draws over it — the app's controls and subtitles show there —,
/// taking no input (the app's window under it takes the mouse); a player's X video sink draws into it. What the app
/// draws translucently over the picture shows the app's own frame there, not the picture blended under it.
struct X11Layer {
    display: Rc<Display>,
    window: Window,
    bounds: Cell<Option<kompoz_graphics::IntRect>>,
    visible: Cell<Option<kompoz_graphics::IntRect>>,
    covered: RefCell<Vec<kompoz_graphics::IntRect>>,
}

impl X11Layer {
    fn lay_out(&self) {
        use kompoz_graphics::IntRect;
        let Some(b) = self.bounds.get() else { return };
        let visible = self.visible.get().filter(|v| v.right > v.left && v.bottom > v.top);
        let covered: Vec<IntRect> = self
            .covered
            .borrow()
            .iter()
            .map(|r| IntRect::new(r.left - b.left, r.top - b.top, r.right - b.left, r.bottom - b.top))
            .collect();
        // (what shows of it: the visible part less what covers it, from the visible part's top left — all of it as is
        // where nothing covers it)
        let parts = visible.map(|v| {
            let parts = kompoz_ui::platform::visible_parts(v, &covered);
            if parts.len() == 1 && parts[0] == v {
                return vec![v];
            }
            let (x, y) = (v.left, v.top);
            parts.into_iter().map(|p| IntRect::new(p.left - x, p.top - y, p.right - x, p.bottom - y)).collect()
        });
        match parts.filter(|p| !p.is_empty()) {
            None => self.display.unmap_window(self.window),
            Some(parts) => {
                let rects: Vec<_> =
                    parts.iter().map(|p| (p.left, p.top, p.width().max(0) as u32, p.height().max(0) as u32)).collect();
                self.display.set_shape_rectangles(self.window, &rects);
                self.display.place_child(self.window, b.left, b.top, b.width().max(1) as u32, b.height().max(1) as u32);
            }
        }
        self.display.flush();
    }
}

impl kompoz_ui::platform::NativeLayer for X11Layer {
    fn handle(&self) -> kompoz_ui::platform::NativeLayerHandle {
        kompoz_ui::platform::NativeLayerHandle::X11 { window: self.window }
    }
    fn place(&self, bounds: kompoz_graphics::IntRect, visible: Option<kompoz_graphics::IntRect>) {
        self.bounds.set(Some(bounds));
        self.visible.set(visible);
        self.lay_out();
    }
    fn set_covered(&self, covered: &[kompoz_graphics::IntRect]) {
        *self.covered.borrow_mut() = covered.to_vec();
        self.lay_out();
    }
    fn size(&self) -> (i32, i32) {
        match (self.bounds.get(), self.visible.get()) {
            (Some(b), Some(_)) => (b.width(), b.height()),
            _ => (0, 0),
        }
    }
}

impl Drop for X11Layer {
    fn drop(&mut self) {
        self.display.destroy_window(self.window);
        self.display.flush();
    }
}

impl PlatformCallbacks for X11Callbacks {
    fn waker(&self) -> Option<Arc<dyn Fn() + Send + Sync>> {
        Some(self.shared.waker.as_fn())
    }

    /// (stage 17 V7) A child window over the content, cut where the app draws over it ([`X11Layer`]).
    fn native_layer(&self) -> Option<Rc<dyn kompoz_ui::platform::NativeLayer>> {
        let parent = self.window.get();
        if parent == 0 {
            return None;
        }
        let display = self.shared.display.clone();
        let window = display.create_child_window(parent)?;
        display.set_no_input(window);
        Some(Rc::new(X11Layer {
            display,
            window,
            bounds: Cell::new(None),
            visible: Cell::new(None),
            covered: RefCell::new(Vec::new()),
        }))
    }

    /// The input method's context focused while a field takes typing, what is composed shown under the field's
    /// caret (`area`, px: the window's pixels); what it composed for a field that no longer takes typing given up.
    fn text_input(&self, active: bool, area: Rect, state: &TextEditState, _: &ImeOptions) {
        {
            let mut place = self.place.borrow_mut();
            (place.0, place.1) = (area, state.clone());
            if !active {
                place.2 = None; // (the session closed: its layout goes with it)
            }
        }
        self.tell_field(active, self.spot());
    }

    /// The focused field was laid out again or moved: the spot goes under its caret's glyph.
    fn update_text_layout_result(&self, layout: &PlatformTextLayout) {
        self.place.borrow_mut().2 = Some(layout.clone());
        if self.field.get().0 {
            self.tell_field(true, self.spot());
        }
    }

    /// The app changed the field's text: what the input method composes on the spot given up unless the field
    /// still holds it as its composition; the spot follows the caret.
    fn text_input_changed(&self, state: &TextEditState) {
        self.place.borrow_mut().1 = state.clone();
        if self.field.get().0 {
            self.tell_field(true, self.spot());
        }
        if self.ime_window.get() != self.window.get() {
            return;
        }
        let mut ime = self.shared.ime.borrow_mut();
        if !ime.composing {
            return;
        }
        let held = state.composition.and_then(|(a, b)| state.text.get(a.min(b)..a.max(b)));
        if held != Some(ime.method.preedit_text().as_str()) {
            ime.reset();
        }
    }

    fn cursor(&self, icon: PointerIcon) {
        let window = self.window.get();
        self.shared.cursors.borrow_mut().icons.insert(window, icon);
        self.shared.show_cursor(window);
    }

    fn get_clip_entry(&self) -> Option<ClipEntry> {
        self.shared.clip_entry()
    }

    fn set_clip_entry(&self, entry: Option<ClipEntry>) {
        self.shared.set_clip_entry(entry);
    }

    /// (stage 19) CLIPBOARD's owner followed through XFixes (the app's own copies too, as it takes the selection).
    /// PRIMARY isn't: KompozR reads and writes the clipboard alone.
    fn watch_clipboard(&self, watching: bool) {
        self.shared.display.follow_selection(self.shared.atoms.CLIPBOARD, watching);
    }

    fn clipboard_watch_support(&self) -> kompoz_ui::clipboard_watch::ClipboardWatchSupport {
        use kompoz_ui::clipboard_watch::ClipboardWatchSupport;
        if self.shared.display.follows_selections() {
            ClipboardWatchSupport::InBackground
        } else {
            ClipboardWatchSupport::Unsupported
        }
    }

    fn open_uri(&self, uri: &str) {
        open_uri(uri);
    }

    /// The window as the desktop portal names it: `x11:<window>`.
    fn portal_parent_window(&self) -> Option<String> {
        let window = self.window.get();
        (window != NONE).then(|| format!("x11:{window:x}"))
    }

    /// Taken where the window is open and the pointer known, for a source allowing an action; started (XDND's
    /// source) once the event is handled.
    fn start_drag_and_drop(&self, drag: &PlatformDragAndDrop) -> bool {
        let s = &self.shared;
        if !s.can_drag.get() || s.dragging.get() || drag.transfer_data.supported_actions.is_empty() {
            return false;
        }
        *s.drag_request.borrow_mut() = Some(drag.clone());
        true
    }
}

/// A window's state on the connection (the main window's, a `Window`'s, the app's composition's without one): its X
/// window (none while it has none), title, size, place, refresh rate, how the window manager placed it, its events
/// for its core.
struct XWindowData {
    id: WindowId,
    /// Its X window, as its host's callbacks read it (none: not open).
    x: Rc<Cell<Window>>,
    events: VecDeque<Event>,
    title: String,
    /// The window's size, its pixels (what the swapchain is made at).
    size: SharedSize,
    /// Where its X window is on the screen (its content's top left; a window manager's frame round it).
    position: (i32, i32),
    /// (stage 20) The window manager's frame round it, px: left, top, right, bottom (EWMH's `_NET_FRAME_EXTENTS`,
    /// followed as it changes; none: no window manager, or an undecorated window). Its place, as the app asks for and
    /// is told it, is its frame's top left (Compose's, AWT's), the X window that much down and to the right.
    frame_extents: [i32; 4],
    /// (stage 20) The place the app asked for (its X window's, the room for a shadow outside it), told the window
    /// manager in WM_NORMAL_HINTS as the user's own (`position_hint`); none: the window manager places it.
    asked_position: Option<(i32, i32)>,
    refresh_rate: f32,
    /// As `_NET_WM_STATE` last said: maximized, full screen, hidden (minimized).
    placement: WindowPlacement,
    minimized: bool,
    /// (stage 20) The room an undecorated transparent window keeps around itself for its shadow while it floats, px:
    /// left, top, right, bottom (`WindowSpec::shadow`; none: no shadow).
    shadow_insets: Option<[i32; 4]>,
    /// A layer window (`WindowSpec::layer`, its margin in dp) and the size its app asked for (dp: as it opened, then
    /// as `set_window_size` asks), turned into pixels at the scale of each placing ([`layer_in_pixels`]
    /// (X11Platform::layer_in_pixels): the desktop's scale may change while it is open).
    layer: Option<(crate::app::LayerSpec, (f64, f64))>,
    /// (stage 20) An undecorated transparent window's rounded corners' radius, dp (`WindowSpec::corner_radius`), and
    /// the input shape last set (none: all of the window).
    corner_radius: f32,
    /// (stage 20) Whether KompozR's band resizes the undecorated window (resizable, `WindowSpec::resize_band`).
    resize_band: bool,
    input_shape: Option<kompoz_ui::window::WindowShape>,
    /// Its host's field (the input method told it while the window has the focus).
    field: Rc<Cell<(bool, XPoint)>>,
    /// A transparent window's colormap (its 32-bit visual's), freed after it; NONE: the root's visual.
    colormap: ffi::Colormap,
    /// A tray icon's panel (`WindowSpec::popup`): with `focus_on_hover`, the input focus set as the pointer enters.
    popup: Option<WindowPopup>,
    #[cfg(feature = "picture-in-picture")]
    /// (stage 19) The window as it was before it became picture-in-picture (none: it isn't).
    pip_saved: Option<PipSaved>,
    /// Whether the user can resize it (its size hints otherwise its size).
    resizable: bool,
    /// (stage 20) Whether the window manager decorates it (not undecorated, a popup or a layer), and whether the
    /// user minimizes and maximizes it (`WindowSpec::minimizable`, `maximizable`): its Motif hints ([`motif_hints`]).
    decorated: bool,
    minimizable: bool,
    maximizable: bool,
    /// (stage 19) The least size its content needs, its pixels (none: none of the app's).
    min_size: Option<(i32, i32)>,
    /// (stage 19 WP-N) Its `_NET_WM_SYNC_REQUEST_COUNTER` (none: the server has no sync extension), and the value the
    /// window manager asked it to be set to once the frame after its request is drawn: a resize the window manager
    /// paces by the app's frames, never showing the window at a size its content wasn't drawn for.
    sync_counter: Option<ffi::Xid>,
    sync_value: Option<i64>,
    /// (stage 20) Its backdrop as its `Window` asks for it, and KWin's blur region last set on it for it (none: none).
    backdrop: WindowBackdrop,
    blur_region: Option<Vec<c_long>>,
    /// (stage 20) The X window and the theme (dark or not) `_GTK_THEME_VARIANT` was last set on it for.
    theme_variant: Option<(Window, bool)>,
}

#[cfg(feature = "picture-in-picture")]
/// (stage 19) What picture-in-picture changes of a window, as it was: its place, size and placement, its Motif hints,
/// `_NET_WM_STATE` and size hints.
#[derive(Clone, Debug)]
struct PipSaved {
    position: (i32, i32),
    size: (i32, i32),
    placement: WindowPlacement,
    motif: Option<Vec<c_long>>,
    states: Vec<c_long>,
    normal_hints: Option<Vec<c_long>>,
    /// Its desktop (`_NET_WM_DESKTOP`), if the window manager said.
    desktop: Option<c_long>,
}

impl XWindowData {
    /// Whether the window is the activity's picture-in-picture (never without kompoz-pip).
    fn in_pip(&self) -> bool {
        #[cfg(feature = "picture-in-picture")]
        return self.pip_saved.is_some();
        #[cfg(not(feature = "picture-in-picture"))]
        false
    }
}

impl XWindowData {
    fn new(id: WindowId) -> XWindowData {
        XWindowData {
            id,
            x: Rc::new(Cell::new(NONE)),
            events: VecDeque::new(),
            title: "KompozR".into(),
            size: SharedSize::new((1, 1)),
            position: (0, 0),
            frame_extents: [0; 4],
            asked_position: None,
            refresh_rate: 60.0,
            placement: WindowPlacement::Floating,
            minimized: false,
            shadow_insets: None,
            layer: None,
            corner_radius: 0.0,
            resize_band: true,
            input_shape: None,
            field: Rc::new(Cell::new((false, XPoint::default()))),
            colormap: NONE,
            popup: None,
            #[cfg(feature = "picture-in-picture")]
            pip_saved: None,
            resizable: true,
            decorated: true,
            minimizable: true,
            maximizable: true,
            min_size: None,
            sync_counter: None,
            sync_value: None,
            backdrop: WindowBackdrop::None,
            blur_region: None,
            theme_variant: None,
        }
    }
}

/// Where an event of the platform's own goes: the app's root core, every window's, the focused window's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Route {
    App,
    All,
    Focused,
}

/// The X11 platform: the display, the app's windows, the loop, the input as KompozR's events.
pub struct X11Platform {
    shared: Rc<Shared>,
    event_loop: EventLoop,
    /// The window worked on, and the others.
    win: XWindowData,
    parked: Vec<XWindowData>,
    /// The root core's id (the main window's, or the app's composition's).
    app_id: WindowId,
    /// The window with the keyboard's focus.
    focused: Option<WindowId>,
    /// The X window the input method's context is on.
    ime_window: Rc<Cell<Window>>,
    /// Events of the platform's own, for the cores they go to.
    routed: VecDeque<(Route, Event)>,
    /// (stage 19) A later launch's startup notification id (a single instance's) and when it came: the next
    /// `to_front` asks for the focus at its time.
    handed_startup: Option<(String, i64)>,
    desktop_started: bool,
    /// The desktop's scale (Xft.dpi / 96).
    dpi_scale: f64,
    input: Input,
    keyboard: X11Keyboard,
    drag: XdndTarget,
    /// What the last drop carries, until the core takes it (`take_drop_entry`).
    dropped: Option<ClipEntry>,
    /// The action the window last took a drag over it with, and a drop's finish to send once the core says
    /// whether it was taken (its source, the action).
    drop_action: Atom,
    pending_finish: Option<(Window, Atom)>,
    /// Where the pointer (or a finger) last was: what a drag of the app's own follows.
    pointer: Option<PointerAt>,
    /// A drag of the app's own out to other apps.
    outgoing: Option<OutgoingDrag>,
    desktop: DesktopServices,
    /// (stage 20) The XSETTINGS manager's selection (`_XSETTINGS_S<screen>`) and its owner followed (none: none).
    xsettings_selection: Atom,
    xsettings_owner: Window,
    /// (stage 20) KWin blurs behind windows now: its blur effect announces `_KDE_NET_WM_BLUR_BEHIND_REGION` on the
    /// root window while it is loaded (followed as it comes and goes).
    blur_supported: bool,
}

impl X11Platform {
    /// The display, XInput 2.2 and the atoms, the devices, the keyboard, the desktop's scale, the loop; why
    /// not where the app can't run here.
    pub fn connect() -> Result<X11Platform, String> {
        if std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
            return Err("DISPLAY isn't set".into());
        }
        let display = Rc::new(Display::open()?);
        let atoms = Atoms::intern(&display);
        let root = display.root();
        // (the desktop's resources: Xft.dpi; an XSETTINGS manager's coming: its MANAGER message)
        display.select_input(root, ffi::PROPERTY_CHANGE_MASK | ffi::STRUCTURE_NOTIFY_MASK);
        let xsettings_selection = display.intern_atom(&format!("_XSETTINGS_S{}", display.screen()));
        display.xi_select_events(root, ffi::XI_ALL_DEVICES, &[ffi::XI_HIERARCHY_CHANGED]);
        let input = Input::new(Devices::new(&display.xi_devices()));
        display.set_detectable_auto_repeat(); // (a held key's repeats come as presses alone)
        let keyboard = X11Keyboard::new(&display);
        let mut event_loop = EventLoop::new().map_err(|e| format!("no event loop: {e}"))?;
        event_loop.watch(display.connection_fd(), DISPLAY_SOURCE);
        event_loop.quit_on_signals().map_err(|e| format!("no signal handlers: {e}"))?;
        let selection = display.create_window(1, 1, ffi::PROPERTY_CHANGE_MASK).ok_or("no window for the clipboard")?;
        let shared = Rc::new(Shared {
            atoms,
            window: Cell::new(NONE),
            selection,
            last_time: Cell::new(ffi::CURRENT_TIME),
            clipboard: RefCell::new(Clipboard::default()),
            atom_names: RefCell::new(HashMap::new()),
            drop_generation: Cell::new(0),
            cursors: RefCell::new(Cursors { made: [NONE; 18], icons: HashMap::new() }),
            ime: RefCell::new(Ime {
                method: InputMethod::new(display.clone()),
                active: false,
                focused: false,
                spot: XPoint::default(),
                composing: false,
            }),
            waker: event_loop.waker(),
            display,
            drag_request: RefCell::new(None),
            can_drag: Cell::new(false),
            dragging: Cell::new(false),
        });
        let mut platform = X11Platform {
            shared,
            event_loop,
            win: XWindowData::new(WindowId::MAIN),
            parked: Vec::new(),
            app_id: WindowId::MAIN,
            focused: None,
            ime_window: Rc::new(Cell::new(NONE)),
            routed: VecDeque::new(),
            handed_startup: None,
            desktop_started: false,
            dpi_scale: 1.0,
            input,
            keyboard,
            drag: XdndTarget::default(),
            dropped: None,
            drop_action: NONE,
            pending_finish: None,
            pointer: None,
            outgoing: None,
            desktop: DesktopServices::new(),
            xsettings_selection,
            xsettings_owner: NONE,
            blur_supported: false,
        };
        platform.dpi_scale = platform.desktop_scale();
        platform.blur_supported = platform.blur_announced();
        platform.follow_xsettings();
        Ok(platform)
    }

    fn display(&self) -> &Display {
        &self.shared.display
    }

    fn window(&self) -> Window {
        self.shared.window.get()
    }

    /// The window's place on the screen and its size, in its pixels (what a screen reader's bridge reports as the
    /// app's extents).
    pub fn window_bounds(&self) -> Rect {
        let (w, h) = self.win.size.get();
        let (x, y) = self.win.position;
        Rect::new(x as f32, y as f32, (x + w) as f32, (y + h) as f32)
    }

    /// The events gathered since, each for its window; the platform's own to the cores they go to.
    fn take_events(&mut self) -> Vec<(WindowId, Event)> {
        let mut out = Vec::new();
        let ids = self.window_ids();
        for (route, e) in std::mem::take(&mut self.routed) {
            match route {
                Route::App => out.push((self.app_id, e)),
                Route::Focused => out.push((self.focused.unwrap_or(self.app_id), e)),
                Route::All => out.extend(ids.iter().map(|&id| (id, e.clone()))),
            }
        }
        for w in std::iter::once(&mut self.win).chain(self.parked.iter_mut()) {
            out.extend(w.events.drain(..).map(|e| (w.id, e)));
        }
        out
    }

    /// The ids of the windows the platform has, the root's among them.
    fn window_ids(&self) -> Vec<WindowId> {
        std::iter::once(self.win.id).chain(self.parked.iter().map(|w| w.id)).collect()
    }

    /// Window `id` worked on from here (its state the platform's `win`; the one before parked): made if it is new.
    pub(crate) fn select(&mut self, id: WindowId) {
        if self.win.id != id {
            let data = match self.parked.iter().position(|w| w.id == id) {
                Some(i) => self.parked.swap_remove(i),
                None => XWindowData::new(id),
            };
            let before = std::mem::replace(&mut self.win, data);
            self.parked.push(before);
        }
        self.shared.window.set(self.win.x.get());
    }

    /// The window whose X window is `x`.
    fn window_of(&self, x: Window) -> Option<WindowId> {
        if x == NONE {
            return None;
        }
        std::iter::once(&self.win).chain(self.parked.iter()).find(|w| w.x.get() == x).map(|w| w.id)
    }

    /// Window `id`'s state gone (its handle dropped: its window closed before).
    fn forget_window(&mut self, id: WindowId) {
        if self.win.id == id {
            self.win = self.parked.pop().unwrap_or_else(|| XWindowData::new(self.app_id));
            self.shared.window.set(self.win.x.get());
        } else {
            self.parked.retain(|w| w.id != id);
        }
        if self.focused == Some(id) {
            self.focused = None;
        }
    }

    /// The input method's context on the focused window's X window (made afresh as the focus moves between the
    /// app's windows), told that window's field.
    fn ime_to(&mut self, x: Window) {
        if self.ime_window.get() == x {
            return;
        }
        self.ime_window.set(x);
        let (active, spot) = self.win.field.get();
        let mut ime = self.shared.ime.borrow_mut();
        ime.method.destroy_context();
        ime.active = active;
        ime.spot = spot;
        if ime.method.open() {
            ime.method.create_context(x, spot);
        }
        ime.tell();
    }

    /// px per dp: `KOMPOZ_SCALE`, else the desktop's.
    fn scale(&self) -> f64 {
        self.option("KOMPOZ_SCALE")
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|&s| s > 0.0)
            .unwrap_or(self.dpi_scale)
    }

    /// The desktop's scale: Xft.dpi in the root window's resources, / 96.
    fn desktop_scale(&self) -> f64 {
        let resources = self.display().property(self.display().root(), self.shared.atoms.RESOURCE_MANAGER, false);
        metrics::xft_dpi_scale(&resources.map(|p| String::from_utf8_lossy(&p.bytes).into_owned()).unwrap_or_default())
    }

    /// (stage 20) The XSETTINGS manager (its selection's owner) followed — its settings' changes, its going — and
    /// its mouse settings told to the desktop's services: whether they changed.
    fn follow_xsettings(&mut self) -> bool {
        let d = self.shared.display.clone();
        let owner = d.selection_owner(self.xsettings_selection);
        if owner != self.xsettings_owner {
            self.xsettings_owner = owner;
            if owner != NONE {
                d.select_input(owner, ffi::STRUCTURE_NOTIFY_MASK | ffi::PROPERTY_CHANGE_MASK);
            }
        }
        self.read_xsettings()
    }

    /// The XSETTINGS manager's settings read again: whether its mouse settings changed. (stage 21) The property is
    /// kept for the libraries (kompoz-platform-sys's `linux::xsettings`: the icon theme's name).
    fn read_xsettings(&mut self) -> bool {
        let property = (self.xsettings_owner != NONE)
            .then(|| self.display().property(self.xsettings_owner, self.shared.atoms._XSETTINGS_SETTINGS, false))
            .flatten();
        kompoz_platform_sys::linux::xsettings::set_property(property.as_ref().map(|p| &p.bytes[..]));
        let read = property.and_then(|p| pointer_settings::parse_xsettings(&p.bytes));
        self.desktop.set_xsettings(read)
    }

    // ---- The loop ----

    /// The X events that came, each through the input method first; then what the input method's
    /// callbacks told acted on, and what the desktop's services told.
    fn pump(&mut self) {
        while self.display().pending() > 0 {
            let mut e = self.display().next_event();
            if !self.display().filter_event(&mut e) {
                self.handle(&e);
            }
            // (What the input method composes, told in its place among the events: its callbacks ran in the filter
            // or the key's lookup.)
            let preedit = self.shared.ime.borrow_mut().preedit();
            self.routed.extend(preedit.into_iter().map(|e| (Route::Focused, e)));
        }
        let window = Some(self.ime_window.get()).filter(|&w| w != NONE);
        let mut ime = self.shared.ime.borrow_mut();
        let spot = ime.spot;
        if ime.method.update(window, spot) {
            ime.tell();
        }
        let preedit = ime.preedit(); // (a method gone takes what it composed with it)
        drop(ime);
        self.routed.extend(preedit.into_iter().map(|e| (Route::Focused, e)));
        // What the desktop's services told: to all the windows (an assistive technology's requests: each window takes
        // those for its own nodes), a menu bar's clicks to the app's core.
        for e in self.desktop.take_events() {
            let route = match e {
                Event::MenuBarItem { .. } => Route::App,
                _ => Route::All,
            };
            self.routed.push_back((route, e));
        }
        self.drag_timeouts();
    }

    /// Up to `timeout` (none: until one) for an X event, a wake, the deadline or a signal.
    /// False if the connection broke.
    fn wait(&mut self, timeout: Option<Duration>) -> bool {
        self.display().flush();
        if self.display().pending() > 0 {
            return true;
        }
        // (A drag's target not answering: woken when it is given up on.)
        let timeout = match self.drag_deadline() {
            Some(at) => {
                let left = Duration::from_nanos((at - sys::monotonic_now()).max(0) as u64);
                Some(timeout.map_or(left, |t| t.min(left)))
            }
            None => timeout,
        };
        let Ok(ready) = self.event_loop.wait(timeout) else { return false };
        if ready.woken || ready.deadline {
            self.routed.push_back((Route::All, Event::Wake));
        }
        if self.event_loop.take_quit_signal() {
            self.routed.push_back((Route::App, Event::Quit));
        }
        !(ready.source(DISPLAY_SOURCE) && self.display().connection_closed())
    }

    /// An event from the X server, or for it to answer.
    fn handle(&mut self, e: &XEvent) {
        if let Some((xi, window)) = self.display().xi_event_in(e) {
            if let Some(id) = self.window_of(window) {
                self.select(id);
            }
            if self.outgoing.as_ref().is_some_and(|o| o.is_dragging()) && xi != XiEvent::Hierarchy {
                return self.drag_input(&xi); // (the drag has the pointer: the app none of it)
            }
            return self.xi_input(xi);
        }
        // (The window it is for: its own, a drag's target, a requestor of the clipboard is another's.)
        if let Some(id) = self.window_of(e.window()) {
            self.select(id);
        }
        if self.display().is_randr_event(e) {
            // (the screen changed: every layer window follows it, not only the one the event was routed to)
            let current = self.win.id;
            for id in self.window_ids() {
                self.select(id);
                self.place_layer_window();
            }
            self.select(current);
            return self.displays_changed();
        }
        let a = self.shared.atoms;
        // (stage 19) The clipboard's owner changed (XFixes), while the app follows it.
        if let Some((selection, _)) = self.display().selection_changed(e) {
            if selection == a.CLIPBOARD {
                self.routed.push_back((Route::App, Event::ClipboardChanged));
            }
            return;
        }
        match e.decode() {
            Decoded::Key(key) => {
                self.shared.last_time.set(key.time());
                let keysym = self.display().lookup_keysym(&key, 0);
                if let Some(p) = &mut self.pointer {
                    p.mods = drag::modifiers_after(key.state(), keysym, key.is_press()); // (what a drag starts with)
                }
                if self.outgoing.as_ref().is_some_and(|o| o.is_dragging())
                    && !self.drag_key(keysym, key.state(), key.is_press())
                {
                    return;
                }
                let ime = self.shared.ime.borrow();
                let events =
                    self.keyboard.key(&self.shared.display, &ime.method, &key, sys::monotonic_now(), ime.active);
                drop(ime);
                self.win.events.extend(events);
            }
            Decoded::Mapping { request } => {
                if request == ffi::MAPPING_KEYBOARD || request == ffi::MAPPING_MODIFIER {
                    self.display().refresh_keyboard_mapping(e);
                    self.keyboard.refresh(&self.shared.display);
                }
            }
            Decoded::Focus { focus_in, mode, detail } => {
                if mode == ffi::NOTIFY_GRAB
                    || mode == ffi::NOTIFY_UNGRAB
                    || detail == ffi::NOTIFY_INFERIOR
                    || detail == ffi::NOTIFY_POINTER
                {
                    return;
                }
                if focus_in {
                    self.focused = Some(self.win.id);
                    let x = self.win.x.get();
                    self.ime_to(x);
                } else if self.focused == Some(self.win.id) {
                    self.focused = None;
                }
                {
                    let mut ime = self.shared.ime.borrow_mut();
                    ime.focused = self.focused.is_some();
                    ime.tell();
                }
                if !focus_in {
                    self.keyboard.leave();
                }
                self.win.events.push_back(if focus_in { Event::FocusGained } else { Event::FocusLost });
            }
            Decoded::Configure { window, width, height, x, y, send_event } => {
                if window != self.window() {
                    return;
                }
                if (width, height) != self.win.size.get() {
                    self.win.size.set((width, height));
                    self.apply_shadow_margin(); // (the input shape the window's new size)
                    self.win.events.push_back(Event::Resized);
                    self.apply_backdrop(); // (stage 20: its region at its size)
                }
                self.moved(x, y, send_event);
            }
            Decoded::Expose { count } => {
                if count == 0 {
                    self.win.events.push_back(Event::Exposed);
                }
            }
            Decoded::Property { window, atom, state } => {
                if window == self.display().root() && atom == a.RESOURCE_MANAGER {
                    let s = self.desktop_scale();
                    if s != self.dpi_scale {
                        // (stage 21) Every layer window's margin and size (dp) in pixels at the new scale: placed
                        // again (the room for its shadow as it was before the change: its frame told again with it)
                        let current = self.win.id;
                        let held: Vec<(WindowId, [i32; 4])> = self
                            .window_ids()
                            .into_iter()
                            .map(|id| {
                                self.select(id);
                                (id, self.shadow_margin())
                            })
                            .collect();
                        self.dpi_scale = s;
                        for (id, room) in held {
                            self.select(id);
                            self.replace_layer_window(room);
                        }
                        self.select(current);
                        self.routed.push_back((Route::All, Event::MetricsChanged));
                    }
                } else if window == self.xsettings_owner && window != NONE && atom == a._XSETTINGS_SETTINGS {
                    if self.read_xsettings() {
                        self.routed.push_back((Route::All, Event::MetricsChanged));
                    }
                } else if window == self.display().root() && atom == a._KDE_NET_WM_BLUR_BEHIND_REGION {
                    // (stage 20) KWin's blur effect loaded or unloaded: the windows' backdrops shown or not.
                    self.blur_supported = self.blur_announced();
                } else if window == self.window() && atom == a._NET_WM_STATE {
                    self.wm_state_changed();
                } else if window == self.window() && atom == a._NET_FRAME_EXTENTS {
                    self.frame_extents_changed();
                } else if state == ffi::PROPERTY_DELETE && !self.send_next_drag_part(window, atom) {
                    self.shared.send_next_part(window, atom);
                }
            }
            Decoded::ClientMessage { message_type, data, .. }
                if message_type == a.MANAGER && data[1] as Atom == self.xsettings_selection =>
            {
                // (an XSETTINGS manager took the selection)
                if self.follow_xsettings() {
                    self.routed.push_back((Route::All, Event::MetricsChanged));
                }
            }
            Decoded::ClientMessage { message_type, data, .. } => self.message(message_type, data),
            Decoded::Destroy { window } if window == self.xsettings_owner && window != NONE => {
                self.xsettings_owner = NONE;
                if self.follow_xsettings() {
                    self.routed.push_back((Route::All, Event::MetricsChanged));
                }
            }
            Decoded::SelectionRequest { requestor, selection, target, property, time } => {
                if selection == a.XdndSelection && self.answer_drag_selection(requestor, target, property, time) {
                    return;
                }
                self.shared.answer_selection(requestor, selection, target, property, time);
            }
            Decoded::SelectionClear { selection } => {
                if selection == a.CLIPBOARD {
                    self.shared.clipboard.borrow_mut().owned = false;
                }
            }
            Decoded::SelectionNotify { .. } | Decoded::Destroy { .. } | Decoded::Other => {}
        }
    }

    /// XInput 2's events: the pointer, its wheel, touch, pinches; the devices.
    fn xi_input(&mut self, e: XiEvent) {
        if let XiEvent::Device(d) = &e {
            self.shared.last_time.set(d.time);
            if let Some(at) = PointerAt::of(d) {
                self.pointer = Some(at);
                self.shared.can_drag.set(self.window() != NONE);
            }
        }
        if e == XiEvent::Hierarchy {
            self.input.devices = Devices::new(&self.display().xi_devices());
            self.win.events.push_back(Event::DevicesChanged);
            return;
        }
        // A panel with `focus_on_hover`: the keyboard's as the pointer comes, at the entering's time.
        if let XiEvent::Crossing { enter: true, mode, time, .. } = e
            && (mode == ffi::XI_NOTIFY_NORMAL || mode == ffi::XI_NOTIFY_UNGRAB)
            && self.win.popup.is_some_and(|p| p.focus_on_hover)
            && self.window() != NONE
        {
            self.display().set_input_focus(self.window(), time);
        }
        let events = self.input.events(&e, sys::monotonic_now());
        self.win.events.extend(events);
    }

    // ---- Sizes and displays ----

    /// Where the window is on the screen (a window manager's own configure tells it; else asked), and the refresh
    /// rate of the display it is on.
    fn moved(&mut self, x: i32, y: i32, send_event: bool) {
        self.win.position = if send_event {
            (x, y)
        } else {
            self.display()
                .translate_coordinates(self.window(), self.display().root(), 0, 0)
                .unwrap_or(self.win.position)
        };
        self.displays_changed();
    }

    /// (stage 20) The window's outer top left on the screen: its window manager's frame's (`_NET_FRAME_EXTENTS`), the
    /// X window's without one. (What the window's place is asked as: ICCCM's default NorthWestGravity has a window
    /// manager put the frame's top left where the X window is asked to be — on mapping, by its size hints, and on a
    /// configure request while mapped.)
    fn frame_position(&self) -> (i32, i32) {
        let [l, t, ..] = self.win.frame_extents;
        (self.win.position.0 - l, self.win.position.1 - t)
    }

    /// (stage 20) The window manager's frame round the window changed (as it decorates it, a moment after it manages
    /// it, or as its decorations change): kept, and where the X window is now asked (it was moved into the frame).
    fn frame_extents_changed(&mut self) {
        let d = self.display();
        let extents = match d.property(self.window(), self.shared.atoms._NET_FRAME_EXTENTS, false).map(|p| p.longs()) {
            // (left, right, top, bottom)
            Some(e) if e.len() >= 4 => [e[0], e[2], e[1], e[3]].map(|v| v.max(0) as i32),
            _ => [0; 4],
        };
        if extents != self.win.frame_extents {
            self.win.frame_extents = extents;
            self.moved(0, 0, false);
        }
    }

    /// The refresh rate of the display under the window's middle (XRandR's mode on its CRTC), told if it changed.
    fn displays_changed(&mut self) {
        let (w, h) = self.win.size.get();
        let (x, y) = self.win.position;
        let rate = metrics::refresh_rate_at(&self.display().crtcs(), x + w / 2, y + h / 2);
        if rate != self.win.refresh_rate {
            self.win.refresh_rate = rate;
            self.win.events.push_back(Event::MetricsChanged);
        }
    }

    // ---- The window manager's messages and drags (XDND) ----

    fn message(&mut self, kind: Atom, data: [c_long; 5]) {
        let a = self.shared.atoms;
        let d = self.shared.display.clone();
        if kind == a.WM_PROTOCOLS {
            let what = data[0] as Atom;
            if what == a.WM_DELETE_WINDOW {
                self.win.events.push_back(Event::CloseRequest);
            } else if what == a._NET_WM_SYNC_REQUEST && self.win.sync_counter.is_some() {
                // (the value the counter is set to after the next frame: its low half, then its high half)
                // (a message's longs are 32-bit items: each half's own bits, whatever a C long's size)
                let value = i64::from(data[2] as u32) | (i64::from(data[3] as i32) << 32);
                self.win.sync_value = Some(value);
                self.win.events.push_back(Event::Exposed); // (a frame for it, even at the same size)
            } else if what == a._NET_WM_PING {
                let root = d.root();
                d.send_client_message(
                    root,
                    root,
                    kind,
                    data,
                    ffi::SUBSTRUCTURE_NOTIFY_MASK | ffi::SUBSTRUCTURE_REDIRECT_MASK,
                );
                d.flush();
            }
            return;
        }
        if kind == a.XdndStatus || kind == a.XdndFinished {
            // (A target answering the app's own drag.)
            return self.drag_reply(kind, data);
        }
        if kind == a.XdndEnter {
            // The types it offers (three in the message, or its XdndTypeList), with their names.
            let list = XdndTarget::has_type_list(&data)
                .then(|| d.property(data[0] as Window, a.XdndTypeList, false).map(|p| p.longs()).unwrap_or_default());
            let offered = XdndTarget::offered_atoms(&data, list.as_deref())
                .into_iter()
                .filter_map(|t| Some((t, self.shared.atom_name(t)?)))
                .collect();
            self.drag.enter(&data, offered, self.window());
        } else if kind == a.XdndPosition {
            let Some((root_x, root_y)) = self.drag.position_on_screen(&data) else { return };
            let (x, y) = d
                .translate_coordinates(d.root(), self.window(), root_x, root_y)
                .unwrap_or((root_x - self.win.position.0, root_y - self.win.position.1));
            // (Another app's drag taken as a copy; the app's own as asked: Move, Ctrl Copy, Ctrl+Shift Link.)
            let asked = data[4] as Atom;
            let own_action = [a.XdndActionCopy, a.XdndActionMove, a.XdndActionLink].contains(&asked);
            let action = match self.drag.is_own() {
                true if own_action => asked,
                true => NONE,
                false => a.XdndActionCopy,
            };
            let (events, flags, action) = self.drag.moved(x, y, action);
            self.win.events.extend(events);
            self.drop_action = action;
            self.reply_to(self.drag.source(), a.XdndStatus, flags, action);
        } else if kind == a.XdndLeave {
            let events = self.drag.leave(&data);
            self.win.events.extend(events);
        } else if kind == a.XdndDrop {
            // (What it carries read from its source as a target asks for it, until the core says it is done.)
            let Some(time) = self.drag.drop_time(&data) else { return };
            self.dropped = time.map(|t| self.shared.drop_entry(self.drag.offered(), t));
            let source = self.drag.source();
            let events = self.drag.dropped(self.dropped.is_some());
            self.win.events.extend(events);
            // (Finished once the core says whether a target took it: `drop_done`.)
            if let Some((old, _)) = self.pending_finish.replace((source, self.drop_action)) {
                self.reply_to(old, a.XdndFinished, 0, NONE);
            }
        }
    }

    /// A message to a drag's `source`: whether the window takes it (XdndStatus) or took it (XdndFinished).
    fn reply_to(&self, source: Window, kind: Atom, flags: c_long, action: Atom) {
        if source == NONE {
            return;
        }
        let mut data = [self.window() as c_long, flags, 0, 0, 0];
        data[if kind == self.shared.atoms.XdndStatus { 4 } else { 2 }] = action as c_long;
        self.display().send_client_message(source, source, kind, data, ffi::NO_EVENT_MASK);
        self.display().flush();
    }
}

impl X11Platform {
    /// How the window manager has the window now (`_NET_WM_STATE`): maximized, full screen, hidden (minimized),
    /// each change told.
    /// (stage 20) Whether KWin's blur effect is loaded: its property announced on the root window.
    fn blur_announced(&self) -> bool {
        let d = self.display();
        d.property(d.root(), self.shared.atoms._KDE_NET_WM_BLUR_BEHIND_REGION, false).is_some()
    }

    /// (stage 20) The window's backdrop as KWin reads it: its blur region (`_KDE_NET_WM_BLUR_BEHIND_REGION` on the
    /// app's own X window, which KWin maps into the frame it reparents a decorated one into: the window's shape as
    /// rectangles — all of a decorated window, an undecorated one without the room around it for its shadow, its
    /// corners the window's own radius, square while maximized or full screen) set where it changed, deleted once none
    /// is asked for. Only a window of a 32-bit visual (transparent) has one: an opaque
    /// one would show nothing of it. Set whether KWin blurs now or not: its blur effect reads it as it loads.
    fn apply_backdrop(&mut self) {
        let window = self.window();
        if window == NONE {
            return;
        }
        let words = (!self.win.backdrop.is_none() && self.win.colormap != NONE).then(|| {
            let (w, h) = self.win.size.get();
            let shape = kompoz_ui::window::WindowShape::window(w, h, self.shadow_margin(), self.corner_radius_px());
            kde_blur_region_words(&shape.rects())
        });
        if words == self.win.blur_region {
            return;
        }
        let d = self.display();
        let a = self.shared.atoms;
        match &words {
            Some(words) => d.set_property_32(window, a._KDE_NET_WM_BLUR_BEHIND_REGION, ffi::XA_CARDINAL, words),
            None => d.delete_property(window, a._KDE_NET_WM_BLUR_BEHIND_REGION),
        }
        d.flush();
        self.win.blur_region = words;
    }

    fn wm_state_changed(&mut self) {
        let a = self.shared.atoms;
        let atoms: Vec<Atom> = self
            .display()
            .property(self.window(), a._NET_WM_STATE, false)
            .map(|p| p.longs().into_iter().map(|l| l as Atom).collect())
            .unwrap_or_default();
        let has = |atom: Atom| atoms.contains(&atom);
        let placement = if has(a._NET_WM_STATE_FULLSCREEN) {
            WindowPlacement::Fullscreen
        } else if has(a._NET_WM_STATE_MAXIMIZED_VERT) && has(a._NET_WM_STATE_MAXIMIZED_HORZ) {
            WindowPlacement::Maximized
        } else {
            WindowPlacement::Floating
        };
        let minimized = has(a._NET_WM_STATE_HIDDEN);
        if placement != self.win.placement {
            self.win.placement = placement;
            self.apply_shadow_margin();
            self.win.events.push_back(Event::MetricsChanged);
            self.apply_backdrop(); // (stage 20: its corners square while maximized or full screen)
        }
        if minimized != self.win.minimized {
            self.win.minimized = minimized;
            self.win.events.push_back(if minimized { Event::Minimized } else { Event::Restored });
        }
    }

    /// What the app asks of its window from its content (`WindowDraggableArea`'s move; the actions of KompozR's own
    /// title bar where one is drawn): moved by the window manager with the pointer or finger last pressed on it
    /// (EWMH's `_NET_WM_MOVERESIZE`, as GTK and Qt begin a move: the press's grab let go first, the window manager
    /// taking the pointer, so the press is let go here too — its release never comes), minimized, maximized or
    /// restored, closed (as the window manager's close: the app's close request), the window manager's menu
    /// (`_GTK_SHOW_WINDOW_MENU`, which KWin, Mutter and others read).
    fn act(&mut self, action: WindowAction, x: f32, y: f32) {
        let window = self.window();
        if window == NONE {
            return;
        }
        let a = self.shared.atoms;
        let d = self.shared.display.clone();
        let mask = ffi::SUBSTRUCTURE_NOTIFY_MASK | ffi::SUBSTRUCTURE_REDIRECT_MASK;
        // (Where the pointer is on the screen: the press's own place, else the window's point given.)
        let root = self.pointer.map(|p| (p.root.0 as c_long, p.root.1 as c_long)).or_else(|| {
            d.translate_coordinates(window, d.root(), x as i32, y as i32).map(|(x, y)| (x as c_long, y as c_long))
        });
        match action {
            WindowAction::Move | WindowAction::Resize(_) => {
                let (Some((rx, ry)), Some(at)) = (root, self.pointer) else { return };
                if let drag::Follow::Mouse { device } = at.follow {
                    d.xi_ungrab_device(device, ffi::CURRENT_TIME);
                    self.input.let_go(); // (the window manager's grab that follows calls nothing off)
                }
                // (8: _NET_WM_MOVERESIZE_MOVE, else the edge's _NET_WM_MOVERESIZE_SIZE_*; the first button; 1: a
                // normal application asks)
                let direction = match action {
                    WindowAction::Resize(edge) => moveresize_direction(edge),
                    _ => 8,
                };
                d.send_client_message(d.root(), window, a._NET_WM_MOVERESIZE, [rx, ry, direction, 1, 1], mask);
                d.flush();
                let (wx, wy) =
                    d.translate_coordinates(d.root(), window, rx as i32, ry as i32).unwrap_or((x as i32, y as i32));
                let time = sys::monotonic_now();
                self.win.events.push_back(match at.follow {
                    drag::Follow::Mouse { .. } => Event::MouseUp {
                        x: wx as f32,
                        y: wy as f32,
                        button: MouseButton::Left,
                        modifiers: input::modifiers_of(at.mods),
                        time,
                    },
                    drag::Follow::Touch { touch, .. } => {
                        Event::TouchUp { pointer: touch as i64, x: wx as f32, y: wy as f32, time }
                    }
                });
            }
            WindowAction::Minimize => self.set_minimized(true),
            WindowAction::ToggleMaximize => {
                let maximized = self.win.placement == WindowPlacement::Maximized;
                self.set_placement(if maximized { WindowPlacement::Floating } else { WindowPlacement::Maximized });
            }
            WindowAction::Close => self.win.events.push_back(Event::CloseRequest),
            WindowAction::Menu => {
                let Some((rx, ry)) = root else { return };
                let device = match self.pointer.map(|p| p.follow) {
                    Some(drag::Follow::Mouse { device } | drag::Follow::Touch { device, .. }) => device as c_long,
                    None => 0,
                };
                d.send_client_message(d.root(), window, a._GTK_SHOW_WINDOW_MENU, [device, rx, ry, 0, 0], mask);
                d.flush();
            }
            WindowAction::CaptionDoubleClick => {} // (the core's: what the desktop says it does)
        }
    }

    /// A `_NET_WM_STATE` change asked of the window manager (EWMH: 1 adds, 0 removes the states).
    /// (stage 19) The window manager asked to move the window to `desktop` (EWMH's `_NET_WM_DESKTOP`: 0xFFFFFFFF
    /// every desktop), as an application asks.
    #[cfg(feature = "picture-in-picture")]
    fn ask_desktop(&self, desktop: c_long) {
        let (d, a) = (self.display(), self.shared.atoms);
        let data = [desktop, 1, 0, 0, 0];
        d.send_client_message(
            d.root(),
            self.window(),
            a._NET_WM_DESKTOP,
            data,
            ffi::SUBSTRUCTURE_NOTIFY_MASK | ffi::SUBSTRUCTURE_REDIRECT_MASK,
        );
        d.flush();
    }

    fn ask_wm_state(&self, add: bool, first: Atom, second: Atom) {
        let (d, a) = (self.display(), self.shared.atoms);
        let data = [add as c_long, first as c_long, second as c_long, 1, 0];
        let root = d.root();
        d.send_client_message(
            root,
            self.window(),
            a._NET_WM_STATE,
            data,
            ffi::SUBSTRUCTURE_NOTIFY_MASK | ffi::SUBSTRUCTURE_REDIRECT_MASK,
        );
        d.flush();
    }

    /// The monitor a layer window goes on, the screen's size and every monitor showing something, in that order: the
    /// primary one (XRandR's), else the one at the screen's origin, else the first one showing anything, else the
    /// screen ([`layer::pick_monitor`]).
    fn layer_monitor(&self) -> (IntRect, IntSize, Vec<IntRect>) {
        let d = self.shared.display.clone();
        let (rw, rh) = d.geometry(d.root()).map_or((1, 1), |g| (g.width, g.height));
        let rect = |c: &ffi::Crtc| IntRect::new(c.x, c.y, c.x + c.width as i32, c.y + c.height as i32);
        let monitors: Vec<IntRect> =
            d.crtcs().iter().filter(|c| c.mode.is_some() && c.width > 0 && c.height > 0).map(rect).collect();
        let primary = d.primary_crtc().filter(|c| c.width > 0 && c.height > 0).map(|c| rect(&c));
        let monitor = layer::pick_monitor(&monitors, primary, IntRect::new(0, 0, rw, rh));
        (monitor, IntSize::new(rw, rh), monitors)
    }

    /// (stage 21) The layer window's layer and the size its app asked for in pixels at the scale now (the margin and
    /// the size are dp: turned into pixels at each placing, so that a change of the desktop's scale is followed).
    fn layer_in_pixels(&self) -> Option<(crate::app::LayerSpec, IntSize)> {
        let (layer, (w, h)) = self.win.layer?;
        let scale = self.scale();
        let px = |dp: f64| ((dp * scale).round() as i32).max(1);
        Some((layer::in_pixels(&layer, scale), IntSize::new(px(w), px(h))))
    }

    /// (stage 21) The layer window placed anew where it is (its layer, its asked size or the scale changed): moved and
    /// sized, its strut and size hints told again; where the room round it for its shadow changed with it (`held`:
    /// the room it had), its frame extents, input shape and blur region given again and the core told to draw with the
    /// new room (the X window may keep its size: no configure tells it).
    fn replace_layer_window(&mut self, held: [i32; 4]) {
        self.place_layer_window();
        if held != self.shadow_margin() {
            self.apply_shadow_margin();
            self.apply_backdrop();
            self.win.events.push_back(Event::Resized);
        }
    }

    /// A layer window put where its layer says on its monitor, and the room it reserves told (`_NET_WM_STRUT_PARTIAL`
    /// and the older `_NET_WM_STRUT`): as it opens, and again when the screen changes (a resolution, a monitor, the
    /// primary one), so that the window follows. A window manager is told the place is the app's own (USPosition).
    /// (The size it takes comes back as the X server's configure event.)
    fn place_layer_window(&mut self) {
        let Some((layer, asked)) = self.layer_in_pixels() else { return };
        let window = self.window();
        if window == NONE {
            return;
        }
        let d = self.shared.display.clone();
        let a = self.shared.atoms;
        let (monitor, root, monitors) = self.layer_monitor();
        let place = layer::layer_geometry(&layer, monitor, asked);
        let panel = IntSize::new(place.right - place.left, place.bottom - place.top);
        // (stage 21) The X window the panel and the room round it for its shadow (none without one).
        let place = layer::with_room(place, self.shadow_margin());
        let size = IntSize::new(place.right - place.left, place.bottom - place.top);
        d.move_resize(window, place.left, place.top, size.width as u32, size.height as u32);
        self.win.position = (place.left, place.top);
        self.win.asked_position = Some((place.left, place.top));
        // (its bounds the placed size: a layer that isn't resizable is held to it, not to the size it had)
        self.size_hints_at(self.win.resizable, (size.width, size.height));
        // (the panel's thickness reserved, not its shadow's room: the shadow lies over the other windows; none on an
        // edge between two monitors, which EWMH's struts, counted from the screen's edge, can't reserve alone)
        match layer::strut_partial(&layer, monitor, &monitors, root, panel) {
            Some(strut) => {
                let longs = strut.map(|v| v as c_long);
                d.set_property_32(window, a._NET_WM_STRUT_PARTIAL, ffi::XA_CARDINAL, &longs);
                // (the older four values, for window managers which read only them)
                d.set_property_32(window, a._NET_WM_STRUT, ffi::XA_CARDINAL, &longs[..4]);
            }
            None => {
                d.delete_property(window, a._NET_WM_STRUT_PARTIAL);
                d.delete_property(window, a._NET_WM_STRUT);
            }
        }
        d.flush();
    }

    /// A tray icon's panel at its anchor's monitor's top or bottom (whichever the anchor is nearer: where the panel
    /// is) inside its work area (`_NET_WORKAREA`: the panels left out), along it at the anchor, kept on the monitor;
    /// the window manager told the position is the user's own (ICCCM's USPosition), so that it keeps it.
    fn place_popup(&mut self, at: IntOffset) {
        let d = self.shared.display.clone();
        let (width, height) = self.win.size.get();
        let screen =
            d.geometry(d.root()).map_or(IntRect::new(0, 0, width, height), |g| IntRect::new(0, 0, g.width, g.height));
        let monitor = d
            .crtcs()
            .iter()
            .filter(|c| c.mode.is_some())
            .map(|c| IntRect::new(c.x, c.y, c.x + c.width as i32, c.y + c.height as i32))
            .find(|r| r.contains(at))
            .unwrap_or(screen);
        // (the current desktop's: the first of its rectangles, x, y, width, height)
        let work = match d.property(d.root(), self.shared.atoms._NET_WORKAREA, false).map(|p| p.longs()) {
            Some(a) if a.len() >= 4 => {
                IntRect::new(a[0] as i32, a[1] as i32, (a[0] + a[2]) as i32, (a[1] + a[3]) as i32)
            }
            _ => monitor,
        };
        let IntOffset { x, y } = crate::app::popup_position(at, monitor, work, IntSize::new(width, height));
        d.move_window(self.window(), x, y);
        self.win.position = (x, y);
        // (the place in WM_NORMAL_HINTS, the size bounds as they are)
        self.win.asked_position = Some((x, y));
        self.size_hints(self.win.resizable);
    }

    #[cfg(feature = "picture-in-picture")]
    /// (stage 19) The window as the activity's picture-in-picture (EWMH): out of the Motif decorations, above the
    /// others, on every desktop, out of the taskbar and the pager; its size hints keeping `pip`'s aspect ratio (ICCCM's
    /// PAspect) and its place the user's (USPosition); un-maximized, mapped again if minimized, moved, resized and
    /// activated. `None`: all of it back as it was.
    fn picture_in_picture(&mut self, pip: Option<&crate::app::PipWindow>) {
        let window = self.window();
        if window == NONE {
            return;
        }
        let d = self.shared.display.clone();
        let a = self.shared.atoms;
        let Some(pip) = pip else {
            let Some(saved) = self.win.pip_saved.take() else { return };
            match &saved.motif {
                Some(m) => d.set_property_32(window, a._MOTIF_WM_HINTS, a._MOTIF_WM_HINTS, m),
                None => d.delete_property(window, a._MOTIF_WM_HINTS),
            }
            match &saved.normal_hints {
                Some(h) => d.set_property_32(window, ffi::XA_WM_NORMAL_HINTS, ffi::XA_WM_SIZE_HINTS, h),
                None => d.delete_property(window, ffi::XA_WM_NORMAL_HINTS),
            }
            let had = |atom: Atom| saved.states.contains(&(atom as c_long));
            self.ask_wm_state(had(a._NET_WM_STATE_ABOVE), a._NET_WM_STATE_ABOVE, NONE);
            self.ask_wm_state(had(a._NET_WM_STATE_STICKY), a._NET_WM_STATE_STICKY, NONE);
            self.ask_wm_state(had(a._NET_WM_STATE_SKIP_TASKBAR), a._NET_WM_STATE_SKIP_TASKBAR, NONE);
            self.ask_wm_state(had(a._NET_WM_STATE_SKIP_PAGER), a._NET_WM_STATE_SKIP_PAGER, NONE);
            if let Some(desktop) = saved.desktop {
                self.ask_desktop(desktop as u32 as c_long);
            }
            d.move_window(window, saved.position.0, saved.position.1);
            d.resize_window(window, saved.size.0.max(1) as u32, saved.size.1.max(1) as u32);
            if saved.placement != WindowPlacement::Floating {
                self.set_placement(saved.placement);
            }
            d.flush();
            return;
        };
        if self.win.pip_saved.is_none() {
            let longs = |atom: Atom| d.property(window, atom, false).map(|p| p.longs());
            self.win.pip_saved = Some(PipSaved {
                position: self.frame_position(),
                size: self.win.size.get(),
                placement: self.win.placement,
                motif: longs(a._MOTIF_WM_HINTS),
                states: longs(a._NET_WM_STATE).unwrap_or_default(),
                normal_hints: longs(ffi::XA_WM_NORMAL_HINTS),
                desktop: longs(a._NET_WM_DESKTOP).and_then(|l| l.first().copied()),
            });
            if self.win.placement != WindowPlacement::Floating {
                self.set_placement(WindowPlacement::Floating);
            }
            if self.win.minimized {
                d.map_window(window);
            }
            // (Motif's hints: the decorations field, none.)
            d.set_property_32(window, a._MOTIF_WM_HINTS, a._MOTIF_WM_HINTS, &[2, 0, 0, 0, 0]);
            self.ask_wm_state(true, a._NET_WM_STATE_ABOVE, a._NET_WM_STATE_STICKY);
            self.ask_wm_state(true, a._NET_WM_STATE_SKIP_TASKBAR, a._NET_WM_STATE_SKIP_PAGER);
            // (on every desktop: EWMH's desktop 0xFFFFFFFF, what KWin follows; the sticky state is others')
            self.ask_desktop(0xFFFF_FFFF);
        }
        // (flags PMinSize | PAspect, and USPosition | PPosition with x, y where it is placed; the least size; the
        // aspect ratio as least and most)
        let mut hints = [0 as c_long; 18];
        hints[0] = 16;
        if let Some(at) = pip.position {
            position_hint(&mut hints, at);
        }
        hints[5] = 96;
        hints[6] = 96;
        if let Some((n, den)) = pip.aspect.filter(|(n, den)| *n > 0 && *den > 0) {
            hints[0] |= 128;
            hints[11] = n as c_long;
            hints[12] = den as c_long;
            hints[13] = n as c_long;
            hints[14] = den as c_long;
        }
        d.set_property_32(window, ffi::XA_WM_NORMAL_HINTS, ffi::XA_WM_SIZE_HINTS, &hints);
        if let Some((x, y)) = pip.position {
            d.move_window(window, x, y);
        }
        d.resize_window(window, pip.width.max(1) as u32, pip.height.max(1) as u32);
        d.flush();
        self.to_front();
    }

    /// (stage 20) The room the window keeps around itself now for its shadow, px (left, top, right, bottom): its
    /// shadow's while it floats, none otherwise (maximized, full screen; picture-in-picture).
    fn shadow_margin(&self) -> [i32; 4] {
        match self.win.shadow_insets {
            Some(m) if self.win.placement == WindowPlacement::Floating && !self.win.in_pip() => match &self.win.layer {
                // (stage 21) A layer's cut to its margin on its edges: the window where its margin says.
                Some(_) => self.layer_in_pixels().map_or(m, |(l, _)| layer::shadow_room(&l, m)),
                None => m,
            },
            _ => [0; 4],
        }
    }

    /// (stage 20) The window's rounded corners' radius now, px: its own while it floats, none otherwise (maximized,
    /// full screen, picture-in-picture: square).
    fn corner_radius_px(&self) -> f32 {
        let floating = self.win.placement == WindowPlacement::Floating && !self.win.in_pip();
        if floating { (self.win.corner_radius as f64 * self.scale()) as f32 } else { 0.0 }
    }

    /// (stage 20) The window's theme told the window manager (`_GTK_THEME_VARIANT`: `dark` or `light`, what Mutter
    /// and xfwm4 draw its frame in), as the app is — the desktop's theme, the app's night mode applied
    /// (`kompoz_ui::night_mode`) —, where it changed.
    fn theme_variant(&mut self) {
        let window = self.win.x.get();
        let dark = kompoz_ui::night_mode::default_night_mode().is_dark(self.desktop.dark_theme());
        if window == NONE || self.win.theme_variant == Some((window, dark)) {
            return;
        }
        self.win.theme_variant = Some((window, dark));
        let (d, a) = (&self.shared.display, self.shared.atoms);
        d.set_property_8(window, a._GTK_THEME_VARIANT, a.UTF8_STRING, if dark { b"dark" } else { b"light" });
        d.flush();
    }

    /// (stage 20) The room for the shadow as it is now told the window manager (GTK's `_GTK_FRAME_EXTENTS`: what it
    /// places, snaps, maximizes and resizes is the window inside it) and the X server (the input shape: the window
    /// and the resizing band reaching into the room, the pointer elsewhere going to what is behind it). (The window
    /// isn't resized for it: restored from maximized, the window manager gives back the size it had, its room in it.)
    fn apply_shadow_margin(&mut self) {
        let window = self.window();
        if window == NONE || (self.win.shadow_insets.is_none() && self.win.corner_radius <= 0.0) {
            return;
        }
        let margin = self.shadow_margin();
        let (d, a) = (self.shared.display.clone(), self.shared.atoms);
        let [l, t, r, b] = margin;
        if margin == [0; 4] {
            d.delete_property(window, a._GTK_FRAME_EXTENTS);
        } else {
            let extents = [l, r, t, b].map(|v| v as c_long);
            d.set_property_32(window, a._GTK_FRAME_EXTENTS, ffi::XA_CARDINAL, &extents);
        }
        // (the input: the window, its corners rounded (square unless it floats), and the band reaching into the room)
        let scale = self.scale();
        let band = if self.win.resize_band {
            (kompoz_ui::window::RESIZER_THICKNESS.0 as f64 * scale).round() as i32
        } else {
            0
        };
        let (w, h) = self.win.size.get();
        let shape = kompoz_ui::window::WindowShape::input(w, h, margin, band, self.corner_radius_px());
        let shape = (!shape.is_whole(w, h)).then_some(shape);
        if shape != self.win.input_shape {
            self.win.input_shape = shape;
            let rects: Option<Vec<(i32, i32, u32, u32)>> =
                shape.map(|s| s.rects().iter().map(|r| (r.left, r.top, r.width() as u32, r.height() as u32)).collect());
            d.set_input_shape(window, rects.as_deref());
        }
        d.flush();
    }

    /// (stage 20) `window` the child of `parent` (ICCCM's WM_TRANSIENT_FOR: the portal spec's meaning of an `x11:`
    /// parent), or of none (the property deleted). A Wayland parent is no X window: none (told once).
    fn apply_foreign_parent(&self, window: Window, parent: Option<&kompoz_ui::window::ForeignParent>) {
        use kompoz_ui::window::ForeignParent;
        let d = &self.shared.display;
        match parent {
            Some(ForeignParent::X11(id)) => {
                d.set_property_32(window, ffi::XA_WM_TRANSIENT_FOR, ffi::XA_WINDOW, &[*id as c_long]);
            }
            Some(other) => {
                static TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                if !TOLD.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    log(&format!("kompoz: X11: '{other}' isn't an X11 window: the window opens unparented"));
                }
                d.delete_property(window, ffi::XA_WM_TRANSIENT_FOR);
            }
            None => d.delete_property(window, ffi::XA_WM_TRANSIENT_FOR),
        }
    }

    /// The window's size bounds (ICCCM's WM_NORMAL_HINTS): its size now, or (resizable) the least size its content
    /// needs where it told one (stage 19), else none; (stage 20) and the place the app asked for, if it did.
    fn size_hints(&self, resizable: bool) {
        self.size_hints_at(resizable, self.win.size.get());
    }

    /// The same for a window about to be `size` (a layer just placed: the X server's configure event, which `size`
    /// follows, not come yet).
    fn size_hints_at(&self, resizable: bool, size: (i32, i32)) {
        // (the window's own least size with the room for its shadow around it)
        let [ml, mt, mr, mb] = self.shadow_margin();
        let min_size = self.win.min_size.map(|(mw, mh)| (mw + ml + mr, mh + mt + mb));
        let hints = normal_hints(resizable, size, min_size, self.win.asked_position);
        self.display().set_property_32(self.window(), ffi::XA_WM_NORMAL_HINTS, ffi::XA_WM_SIZE_HINTS, &hints);
        self.display().flush();
    }
}

impl Platform for X11Platform {
    fn option(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    fn log(&self, message: &str) {
        log(message);
    }

    fn now(&self) -> i64 {
        sys::monotonic_now()
    }

    /// Vulkan, and (stage 20) OpenGL ES where kompoz-gpu-gles registered it: in the platform's order.
    fn backends(&self) -> Vec<Backend> {
        kompoz_gpu::device::platform_auto_order()
    }

    /// The window: its names, its process, what it answers (closing, the window manager's
    /// ping), its kind, drops (XDND 5); the pointer, touch and pinches through XInput 2 (the keyboard's events are
    /// the core ones, which the input method filters); where it goes, how it is placed, whether it is decorated,
    /// takes the focus, may be resized, stays on top; then shown.
    fn open_window(&mut self, app: &WindowSpec, backend: Backend) -> Result<Surface, String> {
        if backend != Backend::Vulkan && backend != Backend::Gles {
            return Err(format!("no {} on X11", backend.name()));
        }
        self.win.title = app.title.clone();
        let scale = self.scale();
        self.win.shadow_insets = app.shadow.as_ref().filter(|_| app.undecorated && app.transparent).map(|s| {
            let (l, t, r, b) = kompoz_ui::window::window_shadow_insets(s);
            [l, t, r, b].map(|d| (d.0 as f64 * scale).round() as i32)
        });
        self.win.corner_radius = if app.undecorated && app.transparent { app.corner_radius.0.max(0.0) } else { 0.0 };
        // (a layer's size is its layer's: no band reaches into the room for its shadow)
        self.win.resize_band = app.resizable && app.resize_band && app.layer.is_none();
        self.win.input_shape = None;
        self.win.placement = app.placement;
        let asked = (
            ((app.width.0 as f64 * scale).round() as i32).max(1),
            ((app.height.0 as f64 * scale).round() as i32).max(1),
        );
        // (a layer window: its place and size on the primary monitor, along its edge the monitor's whole length;
        // (stage 21) the room for its shadow round it, cut to its margin on its edges: `shadow_margin`)
        // (its margin and size kept in dp, turned into pixels at each placing: `layer_in_pixels`)
        self.win.layer = app.layer_shown().map(|l| (l, (app.width.0 as f64, app.height.0 as f64)));
        let layer = self.layer_in_pixels().map(|(l, _)| l);
        let [ml, mt, mr, mb] = self.shadow_margin();
        let (mut width, mut height) = (asked.0 + ml + mr, asked.1 + mt + mb);
        if let Some((l, layer_asked)) = self.layer_in_pixels() {
            let (monitor, ..) = self.layer_monitor();
            let place = layer::with_room(layer::layer_geometry(&l, monitor, layer_asked), self.shadow_margin());
            (width, height) = (place.right - place.left, place.bottom - place.top);
        }
        let events = ffi::STRUCTURE_NOTIFY_MASK
            | ffi::FOCUS_CHANGE_MASK
            | ffi::EXPOSURE_MASK
            | ffi::PROPERTY_CHANGE_MASK
            | ffi::KEY_PRESS_MASK
            | ffi::KEY_RELEASE_MASK;
        let d = self.shared.display.clone();
        let a = self.shared.atoms;
        // A transparent window: of the screen's 32-bit visual (what a compositing manager shows with its alpha);
        // without one, opaque.
        let argb = if app.transparent { d.create_argb_window(width as u32, height as u32, events) } else { None };
        if app.transparent && argb.is_none() {
            log("kompoz: X11: no 32-bit visual: the transparent window is opaque");
        }
        let window = match argb {
            Some((window, colormap)) => {
                self.win.colormap = colormap;
                window
            }
            None => d.create_window(width as u32, height as u32, events).ok_or("the window couldn't be made")?,
        };
        self.win.x.set(window);
        self.shared.window.set(window);
        self.win.size.set((width, height));
        d.set_property_8(window, a._NET_WM_NAME, a.UTF8_STRING, self.win.title.as_bytes());
        // (Older tools read a Latin-1 one.)
        let name_type = if self.win.title.is_ascii() { ffi::XA_STRING } else { a.UTF8_STRING };
        d.set_property_8(window, ffi::XA_WM_NAME, name_type, self.win.title.as_bytes());
        // (WM_CLASS: its instance the program's name — ICCCM's, `RESOURCE_NAME` where it is set —, its class the
        // app's id, which its desktop entry's StartupWMClass names)
        let instance = std::env::var("RESOURCE_NAME")
            .ok()
            .filter(|n| !n.is_empty())
            .or_else(crate::system::program_name)
            .unwrap_or_else(crate::system::app_id);
        let c_string = |s: String| std::ffi::CString::new(s.replace('\0', "")).unwrap_or_default();
        d.set_class_hint(window, &c_string(instance), &c_string(crate::system::app_id()));
        d.set_property_32(window, a._NET_WM_PID, ffi::XA_CARDINAL, &[std::process::id() as c_long]);
        self.enable_sync_request(window);
        // (a tray icon's panel: a utility window, which window managers keep out of the task switcher)
        // (a layer window attached to an edge: a dock, which window managers put at the screen's edge; else a utility
        // window)
        let kind = match &layer {
            Some(l) if layer::is_dock(l) => a._NET_WM_WINDOW_TYPE_DOCK,
            Some(_) => a._NET_WM_WINDOW_TYPE_UTILITY,
            None if app.popup.is_some() => a._NET_WM_WINDOW_TYPE_UTILITY,
            None => a._NET_WM_WINDOW_TYPE_NORMAL,
        };
        d.set_property_32(window, a._NET_WM_WINDOW_TYPE, ffi::XA_ATOM, &[kind as c_long]);
        d.set_property_32(window, a.XdndAware, ffi::XA_ATOM, &[5]);
        self.win.popup = app.popup;
        // (Motif's hints: an undecorated window's decorations none; (stage 20) Minimize and Maximize as it asks.)
        self.win.decorated = !(app.undecorated || app.popup.is_some() || layer.is_some());
        (self.win.minimizable, self.win.maximizable) = (app.minimizable, app.maximizable);
        if let Some(hints) = motif_hints(self.win.decorated, app.minimizable, app.maximizable) {
            d.set_property_32(window, a._MOTIF_WM_HINTS, a._MOTIF_WM_HINTS, &hints);
        }
        // (stage 20) The child of another app's window (a portal's dialog): ICCCM's WM_TRANSIENT_FOR, before it maps.
        let parent = app.foreign_parent.as_ref().filter(|_| app.popup.is_none() && layer.is_none());
        self.apply_foreign_parent(window, parent);
        let open_focus = layer.as_ref().map(layer::open_focus);
        if !app.focusable || open_focus == Some(layer::OpenFocus::Never) {
            // (ICCCM's WM_HINTS: InputHint, no input; the window manager gives it no focus.)
            d.set_property_32(window, ffi::XA_WM_HINTS, ffi::XA_WM_HINTS, &[1, 0, 0, 0, 0, 0, 0, 0, 0]);
        }
        if open_focus == Some(layer::OpenFocus::OnClick) {
            // (EWMH's _NET_WM_USER_TIME 0: not to be focused as it maps, a click's then)
            d.set_property_32(window, a._NET_WM_USER_TIME, ffi::XA_CARDINAL, &[0]);
        }
        // States the window maps with (EWMH: set before mapping).
        let mut states = Vec::new();
        match app.placement {
            WindowPlacement::Maximized => {
                states.extend([a._NET_WM_STATE_MAXIMIZED_VERT as c_long, a._NET_WM_STATE_MAXIMIZED_HORZ as c_long])
            }
            WindowPlacement::Fullscreen => states.push(a._NET_WM_STATE_FULLSCREEN as c_long),
            WindowPlacement::Floating => {}
        }
        if app.always_on_top || app.popup.is_some() {
            states.push(a._NET_WM_STATE_ABOVE as c_long);
        }
        if app.popup.is_some() {
            // (a panel: out of the taskbar and the pager, as the panels' own applets are)
            states.extend([a._NET_WM_STATE_SKIP_TASKBAR as c_long, a._NET_WM_STATE_SKIP_PAGER as c_long]);
        }
        if let Some(l) = &layer {
            // (on every desktop, out of the taskbar and the pager; above the other windows or below them)
            let level = match l.level {
                LayerLevel::Top | LayerLevel::Overlay => a._NET_WM_STATE_ABOVE,
                LayerLevel::Background | LayerLevel::Bottom => a._NET_WM_STATE_BELOW,
            };
            for state in [level, a._NET_WM_STATE_STICKY, a._NET_WM_STATE_SKIP_TASKBAR, a._NET_WM_STATE_SKIP_PAGER] {
                if !states.contains(&(state as c_long)) {
                    states.push(state as c_long);
                }
            }
        }
        if app.minimized {
            states.push(a._NET_WM_STATE_HIDDEN as c_long);
        }
        if !states.is_empty() {
            d.set_property_32(window, a._NET_WM_STATE, ffi::XA_ATOM, &states);
        }
        self.win.resizable = app.resizable;
        // (stage 20) The place the app asked for (Compose's `WindowPosition(x, y)`; not a tray panel's, placed at its
        // anchor below): the window's own, as `set_position` and `window_position` have it — a floating window's room
        // for its shadow outside it, the X window that much up and to the left —, there and in its size hints as the
        // user's own before it maps, so that the window manager keeps it, its frame's top left put there (Compose's
        // place, AWT's: the frame's) and the X window inside (`WindowPosition.PlatformDefault`: none, the window
        // manager places it).
        self.win.asked_position = None;
        self.win.frame_extents = [0; 4];
        self.place_layer_window();
        if let Some((x, y)) =
            app.position.filter(|_| app.popup.and_then(|p| p.anchor).is_none()).filter(|_| app.layer.is_none())
        {
            let [l, t, ..] = self.shadow_margin();
            let (x, y) = ((x.0 as f64 * scale).round() as i32 - l, (y.0 as f64 * scale).round() as i32 - t);
            d.move_window(window, x, y);
            self.win.position = (x, y);
            self.win.asked_position = Some((x, y));
        }
        // (a layer's told as it was placed, its placed size's: this window's size is the one it had)
        if app.layer.is_none() && (!app.resizable || self.win.min_size.is_some() || self.win.asked_position.is_some()) {
            self.size_hints(app.resizable);
        }
        // (stage 20) The room for its shadow told the window manager and the X server, as it maps.
        self.apply_shadow_margin();
        // (stage 20) Its backdrop: KWin's blur region, set before it maps.
        self.win.backdrop = app.backdrop;
        self.win.blur_region = None;
        self.apply_backdrop();
        let mut pointer = vec![
            ffi::XI_MOTION,
            ffi::XI_BUTTON_PRESS,
            ffi::XI_BUTTON_RELEASE,
            ffi::XI_ENTER,
            ffi::XI_LEAVE,
            ffi::XI_TOUCH_BEGIN,
            ffi::XI_TOUCH_UPDATE,
            ffi::XI_TOUCH_END,
        ];
        if d.xi_minor() >= 4 {
            pointer.extend([ffi::XI_GESTURE_PINCH_BEGIN, ffi::XI_GESTURE_PINCH_UPDATE, ffi::XI_GESTURE_PINCH_END]);
        }
        d.xi_select_events(window, ffi::XI_ALL_MASTER_DEVICES, &pointer);
        if self.ime_window.get() == NONE {
            // (The input method's context on the first window; it moves with the focus.)
            self.ime_to(window);
        }
        self.shared.show_cursor(window);
        if let Some(anchor) = app.popup.and_then(|p| p.anchor) {
            self.place_popup(anchor);
        }
        d.map_window(window);
        if app.minimized {
            self.minimize();
        }
        d.flush();
        if app.popup.is_some() && app.focusable {
            self.to_front(); // (the keyboard's: it closes as it loses it)
        }
        if open_focus == Some(layer::OpenFocus::Activated) {
            self.to_front(); // (the keyboard's from the start)
        }
        self.win.events.push_back(Event::Shown);
        let size = self.win.size.clone();
        let transparent = self.win.colormap != NONE;
        if backend == Backend::Gles {
            // (stage 20) OpenGL ES through EGL's X11 platform: the display (open while the device lives) and the
            // window.
            return Ok(Surface {
                gles: Some(gles_surface(&d, window)),
                drawable_size: Some(Box::new(move || size.get())),
                transparent,
                ..Surface::default()
            });
        }
        Ok(Surface {
            vulkan: Some(vulkan_surface(&d, window)),
            drawable_size: Some(Box::new(move || size.get())),
            transparent,
            ..Surface::default()
        })
    }

    fn close_window(&mut self) {
        if self.outgoing.is_some() {
            self.cancel_outgoing_drag();
        }
        self.shared.can_drag.set(false);
        let window = self.shared.window.replace(NONE);
        self.win.x.set(NONE);
        self.desktop.window_closed(self.win.id); // (its tree gone from the screen readers)
        if window != NONE {
            if self.ime_window.get() == window {
                self.ime_window.set(NONE);
                self.shared.ime.borrow_mut().method.destroy_context();
            }
            self.shared.cursors.borrow_mut().icons.remove(&window);
            self.display().destroy_window(window);
            if let Some(counter) = self.win.sync_counter.take() {
                self.display().destroy_sync_counter(counter);
            }
            self.win.sync_value = None;
            let colormap = std::mem::replace(&mut self.win.colormap, NONE);
            self.display().free_colormap(colormap);
            self.display().flush();
        }
    }

    fn show_error(&mut self, message: &str) {
        log(message);
    }

    /// Points are the window's pixels; the scale is the desktop's (Xft.dpi / 96), the text size the portal's;
    /// `KOMPOZ_SCALE` and `KOMPOZ_FONT_SCALE` stand in for them.
    fn metrics(&self) -> Metrics {
        let (w, h) = self.win.size.get();
        Metrics {
            pixel_width: w,
            pixel_height: h,
            point_width: w,
            point_height: h,
            scale: self.scale() as f32,
            point_to_px: 1.0,
            font_scale: self
                .option("KOMPOZ_FONT_SCALE")
                .and_then(|v| v.trim().parse::<f32>().ok())
                .map(|s| s.max(0.5))
                .unwrap_or_else(|| self.desktop.font_scale().unwrap_or(1.0)),
            refresh_rate: self.win.refresh_rate,
            safe_area: Some(Rect::new(0.0, 0.0, w as f32, h as f32)),
            dark_theme: self.desktop.dark_theme(),
            language: preferred_language().unwrap_or_default(),
            title_bar: None, // (the window manager decorates the window)
            shadow_margin: self.shadow_margin(),
        }
    }

    fn pixel_size(&self) -> (i32, i32) {
        self.win.size.get()
    }

    fn set_window_size(&mut self, width: i32, height: i32) {
        // (stage 21) A layer's size asked anew: kept (dp) and the layer placed again — along an edge it stretches on
        // the monitor's whole length still, across it the new size; its place, strut and size hints told again.
        if self.win.layer.is_some() && self.window() != NONE {
            let scale = self.scale();
            let held = self.shadow_margin();
            if let Some((_, asked)) = &mut self.win.layer {
                *asked = (width.max(1) as f64 / scale, height.max(1) as f64 / scale);
            }
            self.replace_layer_window(held);
            return;
        }
        if self.window() != NONE {
            // (the window itself: the room for its shadow around it)
            let [l, t, r, b] = self.shadow_margin();
            let (width, height) = (width.max(1) + l + r, height.max(1) + t + b);
            self.display().resize_window(self.window(), width as u32, height as u32);
            self.display().flush();
        }
    }

    /// A mouse is a fine pointer, a touch screen alone a coarse one; a keyboard is there; a microphone and a camera
    /// as probed.
    fn media(&mut self, probe: bool) -> MediaInfo {
        let d = &self.input.devices;
        let pointer = if d.has_mouse {
            PointerPrecision::Fine
        } else if d.has_touch {
            PointerPrecision::Coarse
        } else {
            PointerPrecision::None
        };
        self.desktop.media(probe, pointer, true)
    }

    /// The window's host's callbacks; the desktop's services started with the first, waking the loop.
    fn attach(&mut self, _: &KompozHost) -> Rc<dyn PlatformCallbacks> {
        if !self.desktop_started {
            self.desktop_started = true;
            let title = self.win.title.clone();
            self.desktop.start(&title, self.event_loop.waker().as_fn());
        }
        Rc::new(X11Callbacks {
            shared: self.shared.clone(),
            window: self.win.x.clone(),
            field: self.win.field.clone(),
            ime_window: self.ime_window.clone(),
            place: RefCell::new((Rect::Zero, TextEditState::default(), None)),
        })
    }

    fn handled(&mut self, host: &KompozHost, event: &Event) {
        self.desktop.handled(self.win.id, host, event);
        self.start_outgoing_drag(); // (one the host asked for as it handled the event)
    }

    /// (stage 20) The mouse's settings (the desktop's: XSETTINGS', kdeglobals', GSettings') as the view
    /// configuration at the host's density.
    fn metrics_updated(&mut self, host: &KompozHost) {
        host.set_view_configuration(self.desktop.view_configuration(host.density().density));
    }

    /// The drop's finish sent to its source: taken (with the action the window took it with) or refused.
    fn take_drop_entry(&mut self) -> Option<ClipEntry> {
        self.dropped.take()
    }

    fn drop_done(&mut self, taken: bool) {
        // (What the drop offered can't be read from here on.)
        self.shared.drop_generation.set(self.shared.drop_generation.get() + 1);
        let Some((source, action)) = self.pending_finish.take() else { return };
        let a = self.shared.atoms;
        if taken && action != NONE {
            self.reply_to(source, a.XdndFinished, 1, action);
        } else {
            self.reply_to(source, a.XdndFinished, 0, NONE);
        }
    }

    /// The screen saver held off while the app keeps the screen on (D-Bus: X11 has no inhibitor of its own; any of
    /// its windows); the window's semantics tree published to the screen readers (each open window's, a frame of
    /// the app's each), where it is on the screen.
    fn composed(&mut self, host: &KompozHost, redraw: bool, frame_time: i64) {
        let title = self.win.title.clone();
        if self.win.x.get() == NONE {
            return;
        }
        self.theme_variant();
        self.desktop.keep_screen_on(host.keep_screen_on(), &title);
        let bounds = self.window_bounds();
        self.desktop.composed(self.win.id, host, redraw, frame_time, bounds, 1.0, &title);
    }

    fn wants_frames(&self) -> bool {
        self.win.x.get() != NONE && (self.desktop.wants_frames(self.win.id) || self.win.sync_value.is_some())
    }

    fn frame_done(&mut self, _drawn: bool) {
        // (stage 19 WP-N) The frame the window manager waits for is drawn (or there was nothing new to draw: what the
        // window shows is current): its counter set, the next resize step let through.
        if let (Some(counter), Some(value)) = (self.win.sync_counter, self.win.sync_value.take()) {
            let d = self.display();
            d.set_sync_counter(counter, value);
            d.flush();
        }
    }

    fn set_title(&mut self, title: &str) {
        self.win.title = title.to_string();
        let window = self.window();
        if window == NONE {
            return;
        }
        let (d, a) = (self.display(), self.shared.atoms);
        d.set_property_8(window, a._NET_WM_NAME, a.UTF8_STRING, title.as_bytes());
        let name_type = if title.is_ascii() { ffi::XA_STRING } else { a.UTF8_STRING };
        d.set_property_8(window, ffi::XA_WM_NAME, name_type, title.as_bytes());
        d.flush();
    }

    /// Maximized, full screen or neither, asked of the window manager (EWMH's `_NET_WM_STATE`).
    fn set_placement(&mut self, placement: WindowPlacement) {
        if self.window() == NONE {
            return;
        }
        let a = self.shared.atoms;
        let (vert, horz, full) =
            (a._NET_WM_STATE_MAXIMIZED_VERT, a._NET_WM_STATE_MAXIMIZED_HORZ, a._NET_WM_STATE_FULLSCREEN);
        match placement {
            WindowPlacement::Floating => {
                self.ask_wm_state(false, full, NONE);
                self.ask_wm_state(false, vert, horz);
            }
            WindowPlacement::Maximized => {
                self.ask_wm_state(false, full, NONE);
                self.ask_wm_state(true, vert, horz);
            }
            WindowPlacement::Fullscreen => self.ask_wm_state(true, full, NONE),
        }
    }

    /// Minimized (ICCCM's WM_CHANGE_STATE to IconicState, as XIconifyWindow asks), or mapped again and brought
    /// forward.
    fn set_minimized(&mut self, minimized: bool) {
        if self.window() == NONE {
            return;
        }
        if minimized {
            self.minimize();
        } else {
            self.display().map_window(self.window());
            self.to_front();
        }
    }

    /// Its outer top left moved to `x`, `y` (a window manager's frame's: ICCCM's NorthWestGravity has it put the
    /// frame where the X window is asked to be; it follows a mapped window's configure request), and (stage 20) the
    /// place kept in its size hints as the user's own (not picture-in-picture's, whose hints are its own until it is
    /// back), so that it is kept when it is mapped again.
    fn set_position(&mut self, x: i32, y: i32) {
        if self.window() != NONE {
            let [l, t, ..] = self.shadow_margin();
            self.display().move_window(self.window(), x - l, y - t);
            if !self.win.in_pip() {
                self.win.asked_position = Some((x - l, y - t));
                self.size_hints(self.win.resizable);
            }
            self.display().flush();
        }
    }

    fn caption_double_click(&self) -> Option<WindowAction> {
        self.desktop.caption_double_click()
    }

    fn window_action(&mut self, action: WindowAction, x: f32, y: f32) {
        self.act(action, x, y);
    }

    /// To the front with the focus: EWMH's `_NET_ACTIVE_WINDOW` (from an application: source 1), the last input's
    /// time.
    fn to_front(&mut self) {
        let window = self.window();
        if window == NONE {
            return;
        }
        // (stage 19) A later launch's startup notification: its id on the window, its time the request's (the
        // window manager's focus stealing prevention weighs the launch's time, not the app's last input's).
        let handed = self.handed_startup.take().filter(|(_, at)| sys::monotonic_now() - at < HANDED_STARTUP_NS);
        let time = match &handed {
            Some((id, _)) => {
                let (d, a) = (self.display(), self.shared.atoms);
                d.set_property_8(window, a._NET_STARTUP_ID, a.UTF8_STRING, id.as_bytes());
                startup_time(id).unwrap_or(self.shared.last_time.get())
            }
            None => self.shared.last_time.get(),
        };
        let (d, a) = (self.display(), self.shared.atoms);
        let data = [1, time as c_long, 0, 0, 0];
        let root = d.root();
        let mask = ffi::SUBSTRUCTURE_NOTIFY_MASK | ffi::SUBSTRUCTURE_REDIRECT_MASK;
        d.send_client_message(root, window, a._NET_ACTIVE_WINDOW, data, mask);
        d.flush();
    }

    /// (stage 19) Kept for the next `to_front`.
    fn set_activation_token(&mut self, token: &str) {
        self.handed_startup = Some((token.to_string(), sys::monotonic_now()));
    }

    fn set_resizable(&mut self, resizable: bool) {
        self.win.resizable = resizable;
        if self.window() != NONE {
            self.size_hints(resizable);
        }
    }

    /// (stage 19) WM_NORMAL_HINTS' least size (X11's points are its pixels), while it is resizable and not
    /// picture-in-picture (whose hints are its own until it is back).
    fn set_min_size(&mut self, size: Option<(i32, i32)>) {
        self.win.min_size = size;
        if self.window() != NONE && self.win.resizable && !self.win.in_pip() {
            self.size_hints(true);
        }
    }

    fn grows_to_min_size(&self) -> bool {
        true
    }

    fn set_always_on_top(&mut self, on_top: bool) {
        if self.window() != NONE {
            self.ask_wm_state(on_top, self.shared.atoms._NET_WM_STATE_ABOVE, NONE);
        }
    }

    /// (stage 20) The Motif hints anew ([`motif_hints`]): the window manager's buttons and functions (while the window
    /// is picture-in-picture, the hints it goes back to).
    fn set_window_buttons(&mut self, minimizable: bool, maximizable: bool) {
        (self.win.minimizable, self.win.maximizable) = (minimizable, maximizable);
        let window = self.window();
        if window == NONE {
            return;
        }
        let hints = motif_hints(self.win.decorated, minimizable, maximizable);
        #[cfg(feature = "picture-in-picture")]
        if let Some(saved) = &mut self.win.pip_saved {
            saved.motif = hints.map(|h| h.to_vec());
            return;
        }
        let (d, a) = (self.shared.display.clone(), self.shared.atoms);
        match hints {
            Some(h) => d.set_property_32(window, a._MOTIF_WM_HINTS, a._MOTIF_WM_HINTS, &h),
            None => d.delete_property(window, a._MOTIF_WM_HINTS),
        }
        d.flush();
    }

    /// (stage 20) WM_TRANSIENT_FOR anew ([`apply_foreign_parent`](Self::apply_foreign_parent)).
    fn set_foreign_parent(&mut self, parent: Option<&kompoz_ui::window::ForeignParent>) {
        let window = self.window();
        if window != NONE && self.win.popup.is_none() && self.win.layer.is_none() {
            self.apply_foreign_parent(window, parent);
            self.shared.display.flush();
        }
    }

    /// A layer window placed anew (its content's layout direction changed): moved, its strut told again; its size as
    /// its app asked, its kind (a dock or not) as it opened (an edge anchor resolves to an edge in both directions).
    fn place_layer(&mut self, layer: &crate::app::LayerSpec) {
        let Some((_, asked)) = self.win.layer else { return };
        let room = self.shadow_margin();
        self.win.layer = Some((*layer, asked));
        // (stage 21) The room for its shadow cut on other edges now (Start to Left, now Right, its margin smaller
        // than its shadow): given again with it.
        self.replace_layer_window(room);
    }

    /// (stage 20) KWin's blur behind the window (`_KDE_NET_WM_BLUR_BEHIND_REGION`), where its 32-bit visual shows
    /// what is behind it.
    fn set_backdrop(&mut self, backdrop: &WindowBackdrop) {
        self.win.backdrop = *backdrop;
        self.apply_backdrop();
    }

    fn backdrop_shown(&self) -> bool {
        self.blur_supported && self.win.blur_region.is_some() && self.window() != NONE
    }

    #[cfg(feature = "picture-in-picture")]
    fn picture_in_picture_support(&self) -> crate::app::PipChange {
        crate::app::PipChange::InPlace
    }

    #[cfg(feature = "picture-in-picture")]
    fn set_picture_in_picture(&mut self, pip: Option<&crate::app::PipWindow>) {
        self.picture_in_picture(pip);
    }

    /// (stage 19) The work area of the monitor the window is on (its center's; `_NET_WORKAREA`: the panels left out).
    fn screen_area(&self) -> Option<(i32, i32, i32, i32)> {
        let d = self.display();
        let g = d.geometry(d.root())?;
        let screen = IntRect::new(0, 0, g.width, g.height);
        let (w, h) = self.win.size.get();
        let center = IntOffset { x: self.win.position.0 + w / 2, y: self.win.position.1 + h / 2 };
        let monitor = d
            .crtcs()
            .iter()
            .filter(|c| c.mode.is_some())
            .map(|c| IntRect::new(c.x, c.y, c.x + c.width as i32, c.y + c.height as i32))
            .find(|r| r.contains(center))
            .unwrap_or(screen);
        let work = match d.property(d.root(), self.shared.atoms._NET_WORKAREA, false).map(|p| p.longs()) {
            Some(a) if a.len() >= 4 => {
                IntRect::new(a[0] as i32, a[1] as i32, (a[0] + a[2]) as i32, (a[1] + a[3]) as i32)
            }
            _ => monitor,
        };
        let area = monitor.intersect(work);
        let area = if area.is_empty() { monitor } else { area };
        Some((area.left, area.top, area.width(), area.height()))
    }

    /// EWMH's `_NET_WM_ICON`: its width, height, then ARGB pixels (a CARDINAL each); none: deleted.
    fn set_icon(&mut self, icon: Option<&TrayImage>) {
        let window = self.window();
        if window == NONE {
            return;
        }
        let (d, a) = (self.display(), self.shared.atoms);
        match icon {
            Some(i) => {
                let mut data = vec![i.width as c_long, i.height as c_long];
                data.extend(
                    i.rgba.as_chunks::<4>().0.iter().map(|p| {
                        ((p[3] as u32) << 24 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32) as c_long
                    }),
                );
                d.set_property_32(window, a._NET_WM_ICON, ffi::XA_CARDINAL, &data);
            }
            None => d.delete_property(window, a._NET_WM_ICON),
        }
        d.flush();
    }

    /// Exported to the desktop's global menu where there is one (the registrar given the window's id; KDE's
    /// window properties naming where its menus are, as Qt's apps set them), else drawn by KompozR.
    fn set_menu_bar(&mut self, menus: Option<&[TrayMenuItem]>) -> MenuBarShown {
        let window = self.window();
        let id = self.win.id;
        let shown = self.desktop.set_window_menu(id, menus, (window != NONE).then_some(window as u32), window != NONE);
        if window != NONE {
            let (d, a) = (self.display(), self.shared.atoms);
            match self.desktop.window_menu_address(id).filter(|_| shown == MenuBarShown::Exported) {
                Some((name, path)) => {
                    d.set_property_8(window, a._KDE_NET_WM_APPMENU_SERVICE_NAME, a.UTF8_STRING, name.as_bytes());
                    d.set_property_8(window, a._KDE_NET_WM_APPMENU_OBJECT_PATH, a.UTF8_STRING, path.as_bytes());
                }
                None => {
                    d.delete_property(window, a._KDE_NET_WM_APPMENU_SERVICE_NAME);
                    d.delete_property(window, a._KDE_NET_WM_APPMENU_OBJECT_PATH);
                }
            }
            d.flush();
        }
        shown
    }

    fn window_position(&self) -> Option<(i32, i32)> {
        let [l, t, ..] = self.shadow_margin();
        let (x, y) = self.frame_position();
        (self.window() != NONE).then_some((x + l, y + t))
    }

    fn window_placement(&self) -> Option<WindowPlacement> {
        (self.window() != NONE).then_some(self.win.placement)
    }

    /// The root window's size (the screen's, all of its outputs).
    fn screen_size(&self) -> Option<(i32, i32)> {
        let g = self.display().geometry(self.display().root())?;
        Some((g.width, g.height))
    }
}

impl X11Platform {
    /// Minimized as XIconifyWindow does it: ICCCM's WM_CHANGE_STATE (IconicState) to the root.
    fn minimize(&self) {
        let (d, a) = (self.display(), self.shared.atoms);
        let root = d.root();
        let mask = ffi::SUBSTRUCTURE_NOTIFY_MASK | ffi::SUBSTRUCTURE_REDIRECT_MASK;
        d.send_client_message(root, self.window(), a.WM_CHANGE_STATE, [3, 0, 0, 0, 0], mask);
        d.flush();
    }

    /// (stage 19 WP-N) `window`'s protocols, with the window manager's resizes synchronized with the app's frames
    /// where the server can (`_NET_WM_SYNC_REQUEST`, as GTK's and Qt's windows do: the window manager waits for the
    /// frame of each size before it goes on, so the window is never shown at a size its content wasn't drawn for).
    /// Its counter, if it has one.
    fn enable_sync_request(&mut self, window: Window) -> Option<ffi::Xid> {
        let a = self.shared.atoms;
        let d = self.shared.display.clone();
        let counter = d.create_sync_counter();
        self.win.sync_counter = counter;
        self.win.sync_value = None;
        match counter {
            Some(counter) => {
                d.set_property_32(window, a._NET_WM_SYNC_REQUEST_COUNTER, ffi::XA_CARDINAL, &[counter as c_long]);
                d.set_wm_protocols(window, &[a.WM_DELETE_WINDOW, a._NET_WM_PING, a._NET_WM_SYNC_REQUEST]);
            }
            None => d.set_wm_protocols(window, &[a.WM_DELETE_WINDOW, a._NET_WM_PING]),
        }
        counter
    }

    /// A window made by a test, not shown, as the platform's own (the clipboard's and drops' tests).
    #[cfg(test)]
    fn adopt(&mut self, window: Window) {
        self.win.x.set(window);
        self.shared.window.set(window);
    }
}

impl Drop for X11Platform {
    /// The desktop's services' threads ended, then the windows closed.
    fn drop(&mut self) {
        self.desktop.stop();
        for id in self.window_ids() {
            self.select(id);
            self.close_window();
        }
    }
}

/// A window of the app's on the X connection (the root core's, or a `Window`'s): the platform it shares, by the
/// window's id; each call works on its window.
pub struct X11Window {
    platform: Rc<RefCell<X11Platform>>,
    id: WindowId,
}

impl X11Window {
    fn new(platform: &Rc<RefCell<X11Platform>>, id: WindowId) -> X11Window {
        platform.borrow_mut().select(id);
        X11Window { platform: platform.clone(), id }
    }

    /// The platform, its window selected.
    fn on(&self) -> std::cell::RefMut<'_, X11Platform> {
        let mut p = self.platform.borrow_mut();
        p.select(self.id);
        p
    }
}

impl Drop for X11Window {
    fn drop(&mut self) {
        if let Ok(mut p) = self.platform.try_borrow_mut() {
            p.select(self.id);
            p.close_window();
            p.forget_window(self.id);
        }
    }
}

impl Platform for X11Window {
    fn option(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
    fn log(&self, message: &str) {
        log(message);
    }
    fn now(&self) -> i64 {
        sys::monotonic_now()
    }
    fn backends(&self) -> Vec<Backend> {
        self.on().backends()
    }
    fn open_window(&mut self, window: &WindowSpec, backend: Backend) -> Result<Surface, String> {
        self.on().open_window(window, backend)
    }
    fn close_window(&mut self) {
        self.on().close_window();
    }
    fn show_error(&mut self, message: &str) {
        log(message);
    }
    fn metrics(&self) -> Metrics {
        self.on().metrics()
    }
    fn pixel_size(&self) -> (i32, i32) {
        self.on().pixel_size()
    }
    fn set_window_size(&mut self, width: i32, height: i32) {
        self.on().set_window_size(width, height);
    }
    fn media(&mut self, probe: bool) -> MediaInfo {
        self.on().media(probe)
    }
    fn attach(&mut self, host: &KompozHost) -> Rc<dyn PlatformCallbacks> {
        self.on().attach(host)
    }
    fn metrics_updated(&mut self, host: &KompozHost) {
        self.on().metrics_updated(host);
    }
    fn handled(&mut self, host: &KompozHost, event: &Event) {
        self.on().handled(host, event);
    }
    fn composed(&mut self, host: &KompozHost, redraw: bool, frame_time: i64) {
        self.on().composed(host, redraw, frame_time);
    }
    fn take_drop_entry(&mut self) -> Option<ClipEntry> {
        self.on().take_drop_entry()
    }
    fn drop_done(&mut self, taken: bool) {
        self.on().drop_done(taken);
    }
    fn wants_frames(&self) -> bool {
        self.on().wants_frames()
    }
    fn frame_done(&mut self, drawn: bool) {
        self.on().frame_done(drawn);
    }
    fn set_title(&mut self, title: &str) {
        self.on().set_title(title);
    }
    fn set_placement(&mut self, placement: WindowPlacement) {
        self.on().set_placement(placement);
    }
    fn set_minimized(&mut self, minimized: bool) {
        self.on().set_minimized(minimized);
    }
    fn set_position(&mut self, x: i32, y: i32) {
        self.on().set_position(x, y);
    }
    fn window_action(&mut self, action: WindowAction, x: f32, y: f32) {
        self.on().act(action, x, y);
    }
    fn to_front(&mut self) {
        self.on().to_front();
    }
    fn set_activation_token(&mut self, token: &str) {
        self.on().set_activation_token(token);
    }
    fn set_resizable(&mut self, resizable: bool) {
        self.on().set_resizable(resizable);
    }
    fn set_min_size(&mut self, size: Option<(i32, i32)>) {
        self.on().set_min_size(size);
    }
    fn grows_to_min_size(&self) -> bool {
        true
    }
    fn set_always_on_top(&mut self, on_top: bool) {
        self.on().set_always_on_top(on_top);
    }
    fn caption_double_click(&self) -> Option<WindowAction> {
        self.on().caption_double_click()
    }
    fn set_window_buttons(&mut self, minimizable: bool, maximizable: bool) {
        self.on().set_window_buttons(minimizable, maximizable);
    }
    fn set_foreign_parent(&mut self, parent: Option<&kompoz_ui::window::ForeignParent>) {
        self.on().set_foreign_parent(parent);
    }
    fn place_layer(&mut self, layer: &crate::app::LayerSpec) {
        self.on().place_layer(layer);
    }
    fn set_backdrop(&mut self, backdrop: &WindowBackdrop) {
        self.on().set_backdrop(backdrop);
    }
    fn backdrop_shown(&self) -> bool {
        self.on().backdrop_shown()
    }
    #[cfg(feature = "picture-in-picture")]
    fn picture_in_picture_support(&self) -> crate::app::PipChange {
        crate::app::PipChange::InPlace
    }
    #[cfg(feature = "picture-in-picture")]
    fn set_picture_in_picture(&mut self, pip: Option<&crate::app::PipWindow>) {
        self.on().set_picture_in_picture(pip);
    }
    fn screen_area(&self) -> Option<(i32, i32, i32, i32)> {
        self.on().screen_area()
    }
    fn set_icon(&mut self, icon: Option<&TrayImage>) {
        self.on().set_icon(icon);
    }
    fn set_menu_bar(&mut self, menus: Option<&[TrayMenuItem]>) -> MenuBarShown {
        self.on().set_menu_bar(menus)
    }
    fn window_position(&self) -> Option<(i32, i32)> {
        self.on().window_position()
    }
    fn window_placement(&self) -> Option<WindowPlacement> {
        self.on().window_placement()
    }
    fn screen_size(&self) -> Option<(i32, i32)> {
        self.on().screen_size()
    }
}

#[cfg(test)]
mod motif_tests {
    use super::motif_hints;

    #[test]
    fn a_dialogs_motif_hints_leave_minimize_and_maximize_out() {
        // (decorated, every button: no hints; undecorated: no decorations, as before)
        assert_eq!(motif_hints(true, true, true), None);
        assert_eq!(motif_hints(false, true, true), Some([2, 0, 0, 0, 0]));
        // (Close alone: all the functions and decorations but Minimize and Maximize)
        assert_eq!(motif_hints(true, false, false), Some([3, 1 | 8 | 16, 1 | 32 | 64, 0, 0]));
        assert_eq!(motif_hints(true, false, true), Some([3, 1 | 8, 1 | 32, 0, 0]));
        assert_eq!(motif_hints(true, true, false), Some([3, 1 | 16, 1 | 64, 0, 0]));
        // (undecorated: the window manager's own minimizing and maximizing left out too, no decorations)
        assert_eq!(motif_hints(false, false, false), Some([3, 1 | 8 | 16, 0, 0, 0]));
    }
}
