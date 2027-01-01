//! The Windows platform's windows: what the platform shares between them
//! ([`Shared`]: the loop's wait, the window class, the platform's own hidden window, the clipboard, the cursors, the
//! events of its own), each window's state as its window procedure keeps it ([`WindowState`]: its size, DPI,
//! placement, events), and the handle each app core has on its window ([`Win32Window`], the `Platform`).
//!
//! A window's frame (`frame`): the system's — DWM's caption in the system's theme, Mica behind it, round corners, a
//! menu bar of Windows' own for a `Window`'s `MenuBar` (its shortcuts an accelerator table the loop translates) —, or
//! KompozR's own (`KOMPOZ_DECORATIONS=kompoz`: the caption taken out of the frame by WM_NCCALCSIZE, the app's title
//! bar drawn in its place in Windows' style, WM_NCHITTEST telling Windows where its caption, its buttons (snap
//! layouts over Maximize) and the top resizing edge are, the buttons' non-client mouse messages the app's), or none
//! (undecorated: Compose Desktop's inner resizing edges told to Windows as the frame's). A transparent window is shown
//! through DirectComposition (stage 20): made without a redirection surface, its frames in a premultiplied
//! composition swapchain (Windows' Vulkan drivers present win32 swapchains opaque, Direct3D 11's flip model too), its
//! title bar KompozR's where it is decorated ([`super::native_layer`]); where DirectComposition can't be had (wine)
//! it is layered, its frames' pixels read back and shown by `UpdateLayeredWindow`. Where its last frame paints
//! nothing it lets the pointer through to the window behind it, any program's, as a layered window's transparent
//! pixels do (WM_NCHITTEST's HTTRANSPARENT, WS_EX_LAYERED | WS_EX_TRANSPARENT while the cursor is there).
//!
//! Win32 calls a window's procedure from inside the calls that change it (`SetWindowPos`, `ShowWindow`,
//! `DestroyWindow`) and from inside Windows' own loops (resizing, moving, the system menu): the procedure touches
//! only its window's state (cells, borrowed for a moment) and the platform's queue, never a core; a modal loop's
//! frames are stepped through the loop's stepper, which skips a step while one runs.

use super::clipboard::Clipboard;
use super::desktop::{self, Desktop, WM_DESKTOP_KEY};
use super::event_loop::{EventLoop, Waker};
use super::frame::{self, Frame, HitFrame};
use super::input_method::{self, InputMethod};
use super::keyboard::{self, Characters, VK_CONTROL, VK_F4, VK_MENU, VK_SPACE};
use super::layer;
use super::manipulation::{self, Manipulation};
use super::menus::MenuModel;
use super::ole::{self, DropAnswers, DropTarget, OwnDrag};
use super::pointer::{self, PointerInput};
use super::popup_menu::MENU_TIMER;
use super::settings::Changes;
use super::sys::{self, Accelerators, Cursor, Hwnd, Icon, LayeredSurface, Menu, Placed, WindowHandler, WindowMessage};
use super::uia_bridge::{UiaAction, UiaBridge};
use super::{Route, StepKind, now, route};
use crate::app::{
    Event, LayerSpec, LayerThickness, MenuBarShown, Metrics, MouseButton, PhysicalAnchor, Platform, TitleBar,
    TitleBarColors, TitleBarStyle, TrayImage, TrayMenuItem, WindowAction, WindowButton, WindowSpec,
};
use crate::system::{log, preferred_language};
use ::windows::Win32::UI::WindowsAndMessaging as wm;
use kompoz_gpu::device::{Backend, SharedSize, Surface};
use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
use kompoz_graphics::{Color, ImageBitmap, IntRect, IntSize, Rect};
use kompoz_ui::KompozHost;
use kompoz_ui::clipboard::ClipEntry;
use kompoz_ui::context_menu::PlatformContextMenuStyle;
use kompoz_ui::draganddrop::PlatformDragAndDrop;
use kompoz_ui::media_query::{MediaInfo, PointerPrecision};
use kompoz_ui::motion_duration_scale::MotionDurationScale;
use kompoz_ui::platform::{ImeOptions, PlatformCallbacks, PointerIcon, TextEditState};
use kompoz_ui::semantics::{SemanticsAction, SemanticsProperties};
use kompoz_ui::window::{
    LayerKeyboard, LayerLevel, WindowBackdrop, WindowHitArea, WindowId, WindowPlacement, WindowPopup,
};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// The class of the app's windows and the platform's own.
const CLASS: &str = "KompozWindow";

/// The timer that steps the app while Windows resizes or moves a window, or shows its system menu, in a loop of its
/// own (Windows' least period: 10 ms).
const MODAL_TIMER: usize = 1;
const MODAL_TIMER_MS: u32 = 10;

/// (stage 20) The timer that follows the cursor while a transparent window lets the pointer through (no mouse
/// message of its own comes then: it is WS_EX_TRANSPARENT), to take it again where it paints, or as the cursor
/// leaves it: about a frame's time.
const THROUGH_TIMER: usize = 3;
const THROUGH_TIMER_MS: u32 = 16;

/// The largest a window gets (Windows' own limit for a window's coordinates).
const MAX_SIZE: i32 = 32_767;

/// The mouse left the client area, the non-client area (winuser.h; the `windows` crate has them among the common
/// controls').
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_NCMOUSELEAVE: u32 = 0x02A2;

/// The window's system menu to show (KompozR's title bar asked: `WindowAction::Menu`), at the screen's point in
/// lParam: posted, so that its modal loop runs out of the app's frame.
const WM_SYSTEM_MENU: u32 = wm::WM_APP + 0x62;

/// (stage 20) A context menu of the app's to show (`Platform::show_context_menu`, kept in the window's state):
/// posted, so that its modal loop runs out of the app's frame.
const WM_CONTEXT_MENU: u32 = wm::WM_APP + 0x63;

/// (stage 20) The shell's word to a layer window that is an appbar (`ABN_*` in wParam: the taskbar or another appbar
/// moved, a full screen app came).
const WM_APPBAR: u32 = wm::WM_APP + 0x64;

/// WM_SETTINGCHANGE's wParam when the work area changed (`SPI_SETWORKAREA`).
const SPI_SETWORKAREA: usize = 0x2F;

/// (stage 20) A context menu of the app's asked for: its number, its anchor (px in the client area), its dark form
/// or its light one (the app's), and its items.
#[derive(Clone, Debug)]
struct ContextMenuAsk {
    id: u64,
    anchor: Rect,
    dark: bool,
    items: Vec<TrayMenuItem>,
}

/// (stage 20) Whether the app is dark: the system's apps' theme, the app's night mode applied
/// (`kompoz_ui::night_mode`).
fn app_dark(desktop: &Desktop) -> bool {
    kompoz_ui::night_mode::default_night_mode().is_dark(desktop.dark())
}

/// The command moving a window by the mouse (SC_MOVE with HTCAPTION in its low bits: what a press on a caption
/// starts).
const SC_DRAGMOVE: usize = 0xF012;

#[cfg(feature = "picture-in-picture")]
/// (stage 19) A window in picture-in-picture: its styles, rectangle, frame and placement before, its aspect ratio.
#[derive(Clone, Copy, Debug)]
struct WinPip {
    style: u32,
    ex_style: u32,
    rect: sys::Rect,
    frame: Frame,
    maximized: bool,
    aspect: Option<(i32, i32)>,
}

// DWM's window attributes (dwmapi.h) and their values.
/// Whether DWM renders the window's non-client area (a BOOL), read back: the policy below is only set.
#[cfg(test)]
const DWMWA_NCRENDERING_ENABLED: u32 = 1;
const DWMWA_NCRENDERING_POLICY: u32 = 2;
const DWMNCRP_DISABLED: u32 = 1;
const DWMNCRP_ENABLED: u32 = 2;
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
/// The same before Windows 10 20H1.
const DWMWA_USE_IMMERSIVE_DARK_MODE_OLD: u32 = 19;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
/// DWM's own corners for the window's kind (a framed window's round on Windows 11).
const DWMWCP_DEFAULT: u32 = 0;
const DWMWCP_DONOTROUND: u32 = 1;
const DWMWCP_ROUND: u32 = 2;
const DWMWA_CAPTION_COLOR: u32 = 35;
const DWMWA_TEXT_COLOR: u32 = 36;
/// A color attribute back to DWM's own.
const DWMWA_COLOR_DEFAULT: u32 = 0xFFFF_FFFF;
const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
const DWMSBT_MAINWINDOW: u32 = 2; // (Mica)
const DWMSBT_NONE: u32 = 1;

/// What the platform's windows share: the loop's wait, the platform's own window, the clipboard, the cursors, the
/// windows' states (by their cores' ids), the platform's own events, the stepper of Windows' modal loops, OLE's drags.
pub struct Shared {
    pub(super) event_loop: EventLoop,
    /// The platform's own hidden window: it owns the clipboard and hears the system's broadcasts.
    helper: Cell<Hwnd>,
    clipboard: Clipboard,
    /// (stage 19) The helper on the clipboard's listeners (WM_CLIPBOARDUPDATE) while the app follows its changes.
    watching_clipboard: Cell<bool>,
    /// OLE initialized on the thread (drags in and out; none without it).
    ole: Cell<bool>,
    /// A drag of the app's own a window's host handed to the platform, to run once the step that asked is over.
    drag_request: RefCell<Option<(Rc<WindowState>, PlatformDragAndDrop)>>,
    /// The app's own drag running (OLE's modal loop), and the window it is from.
    outgoing: RefCell<Option<(WindowId, OwnDrag)>>,
    /// A drag within the app runs (`in_app_drag_started`, until the mouse's buttons are let go or it went to OLE):
    /// a move that takes it out of its window has the loop step before it takes another message
    /// (`step_first`), so that OLE's loop finds the input that came after that move still queued.
    in_app_drag: Cell<bool>,
    step_first: Cell<bool>,
    /// The icon of the drag within the app, drawn as it began (`Some(None)`: nothing to show) for OLE's drag image
    /// if it leaves the window; `drag_icon_for` counts the drags, so that an icon read back late isn't taken for
    /// a later drag's.
    drag_icon: RefCell<Option<Option<ImageBitmap>>>,
    drag_icon_for: Cell<u64>,
    windows: RefCell<Vec<Rc<WindowState>>>,
    routed: RefCell<VecDeque<(Route, Event)>>,
    stepper: RefCell<Option<Rc<dyn Fn(StepKind)>>>,
    cursors: RefCell<[Option<Cursor>; 11]>,
    /// The root core's id.
    app_id: WindowId,
    /// The desktop's settings (the apps' theme, the accent, the text size …), followed.
    pub(super) desktop: Desktop,
    /// A microphone and a camera, once looked for.
    probed: Cell<Option<(bool, bool)>>,
    /// The display kept on (some window's host asks).
    kept_on: Cell<bool>,
}

impl Shared {
    /// The process made per-monitor DPI aware, the window class registered, the loop's wait made, the platform's
    /// own window; why not where the app can't run.
    pub fn connect(app_id: WindowId) -> Result<Rc<Shared>, String> {
        sys::set_per_monitor_dpi_awareness();
        if !sys::register_class(CLASS) {
            return Err(format!("no window class ({})", sys::last_error()));
        }
        let event_loop = EventLoop::new()?;
        let shared = Rc::new(Shared {
            event_loop,
            helper: Cell::new(Hwnd::NONE),
            clipboard: Clipboard::new(),
            watching_clipboard: Cell::new(false),
            ole: Cell::new(ole::initialize()),
            drag_request: RefCell::new(None),
            outgoing: RefCell::new(None),
            in_app_drag: Cell::new(false),
            step_first: Cell::new(false),
            drag_icon: RefCell::new(None),
            drag_icon_for: Cell::new(0),
            windows: RefCell::new(Vec::new()),
            routed: RefCell::new(VecDeque::new()),
            stepper: RefCell::new(None),
            cursors: RefCell::new([None; 11]),
            app_id,
            desktop: Desktop::new(),
            probed: Cell::new(None),
            kept_on: Cell::new(false),
        });
        let helper = sys::create_hidden_window(CLASS, Rc::new(Helper { shared: Rc::downgrade(&shared) }))
            .ok_or_else(|| format!("no window of the platform's own ({})", sys::last_error()))?;
        shared.helper.set(helper);
        kompoz_platform_sys::windows::helper::set_helper_window(Some(helper.value()));
        // (The lib's tests start it themselves where they test it: a test that changes the system's settings must
        // not reach the other tests' windows.)
        #[cfg(not(test))]
        shared.desktop.start(helper);
        Ok(shared)
    }

    /// The platform's own window gone (what the app put on the clipboard rendered first: WM_RENDERALLFORMATS), the
    /// display let sleep again, TSF deactivated, OLE let go.
    pub fn close(&self) {
        self.desktop.stop();
        let helper = self.helper.replace(Hwnd::NONE);
        if !helper.is_none() {
            kompoz_platform_sys::windows::helper::set_helper_window(None);
            helper.destroy();
        }
        self.drag_request.borrow_mut().take();
        self.drag_icon.borrow_mut().take();
        if self.ole.replace(false) {
            ole::uninitialize();
        }
        if self.kept_on.replace(false) {
            sys::keep_display_on(false);
        }
        if self.windows.borrow().iter().all(|w| w.hwnd.get().is_none()) {
            super::tsf::ThreadManager::shutdown();
        }
    }

    /// The field of window `id` as its core has it after handling what was typed (none: no session open): its
    /// input method answered.
    pub(super) fn answer_input_method(&self, id: WindowId, state: Option<TextEditState>) {
        let window = self.windows.borrow().iter().find(|w| w.id == id).cloned();
        if let Some(w) = window {
            w.ime.answer(state);
        }
    }

    pub(super) fn set_stepper(&self, stepper: Option<Rc<dyn Fn(StepKind)>>) {
        *self.stepper.borrow_mut() = stepper;
    }

    /// The loop stepped from inside a modal loop (its stepper skips a step while one runs).
    fn step(&self, kind: StepKind) {
        let stepper = self.stepper.borrow().clone();
        if let Some(step) = stepper {
            step(kind);
        }
    }

    pub(super) fn push(&self, route: Route, event: Event) {
        self.routed.borrow_mut().push_back((route, event));
    }

    /// The app's drag a window's host handed to the platform (it left the window) run through OLE, the step that
    /// queued it over: Windows' modal loop until it is dropped or called off, the app's frames stepped
    /// meanwhile by the window's modal timer; then the window's core told the mouse's release (OLE's loop took it)
    /// and how the drag ended. Its image is the icon drawn as the drag began (drawn now if it isn't read back yet).
    /// Whether one ran.
    pub(super) fn run_drag(&self) -> bool {
        let Some((state, drag)) = self.drag_request.borrow_mut().take() else { return false };
        self.in_app_drag.set(false);
        let icon = self.drag_icon.borrow_mut().take().unwrap_or_else(|| drag.render_icon(1.0));
        self.drag_icon_for.set(self.drag_icon_for.get() + 1);
        let hwnd = state.hwnd.get();
        if hwnd.is_none() {
            state.push(Event::OwnDragEnded { action: None });
            return true;
        }
        let was_modal = state.modal.replace(true);
        if !was_modal {
            hwnd.set_timer(MODAL_TIMER, MODAL_TIMER_MS);
        }
        let id = state.id;
        let action =
            ole::drag(self.clipboard.formats, &drag, icon, |own| *self.outgoing.borrow_mut() = Some((id, own)));
        self.outgoing.borrow_mut().take();
        if !was_modal {
            state.modal.set(false);
            hwnd.kill_timer(MODAL_TIMER);
        }
        state.buttons.set(0);
        if state.hwnd.get() == hwnd
            && let Some((sx, sy)) = sys::cursor_position()
        {
            let (x, y) = hwnd.screen_to_client(sx, sy);
            let (x, y, modifiers, time) = state.modifiers_event_at(x, y);
            state.push(Event::MouseUp { x, y, button: MouseButton::Left, modifiers, time });
        }
        state.push(Event::OwnDragEnded { action });
        true
    }

    /// Whether a move just took the drag within the app out of its window: the loop steps now, before it takes
    /// another message (what came after the move is OLE's loop's: Win32's DragDetect order, DoDragDrop called as
    /// the move that starts it comes). Taken from the queue first, a release would leave OLE's loop — which looks
    /// at the buttons only as input comes — waiting for input that may never come.
    pub(super) fn take_step_first(&self) -> bool {
        self.step_first.replace(false)
    }

    /// The events gathered since, each for its window.
    pub(super) fn take_events(&self) -> Vec<(WindowId, Event)> {
        let routed: Vec<(Route, Event)> = self.routed.borrow_mut().drain(..).collect();
        let windows = self.windows.borrow().clone();
        route(&windows, routed, self.app_id)
    }

    pub(super) fn waker(&self) -> Waker {
        self.event_loop.waker()
    }

    /// The system's cursor for `icon` (loaded once).
    fn cursor(&self, icon: PointerIcon) -> Option<Cursor> {
        let (i, id) = match icon {
            // (stage 20) None at all over the window (WM_SETCURSOR's `SetCursor(NULL)`).
            PointerIcon::Hidden => return Some(Cursor::hidden()),
            PointerIcon::Default => (0, wm::IDC_ARROW),
            PointerIcon::Hand => (1, wm::IDC_HAND),
            PointerIcon::Text | PointerIcon::Handwriting => (2, wm::IDC_IBEAM),
            PointerIcon::Crosshair => (3, wm::IDC_CROSS),
            PointerIcon::Move => (4, wm::IDC_SIZEALL),
            PointerIcon::ResizeHorizontal => (5, wm::IDC_SIZEWE),
            PointerIcon::ResizeVertical => (6, wm::IDC_SIZENS),
            PointerIcon::NotAllowed => (7, wm::IDC_NO),
            PointerIcon::Wait => (8, wm::IDC_WAIT),
            // (Windows' resize cursors are a side's or a diagonal's, both ends alike.)
            PointerIcon::Resize(edge) => {
                use kompoz_ui::window::ResizeEdge as E;
                match edge {
                    E::Left | E::Right => (5, wm::IDC_SIZEWE),
                    E::Top | E::Bottom => (6, wm::IDC_SIZENS),
                    E::TopLeft | E::BottomRight => (9, wm::IDC_SIZENWSE),
                    E::TopRight | E::BottomLeft => (10, wm::IDC_SIZENESW),
                }
            }
        };
        let mut cursors = self.cursors.borrow_mut();
        if cursors[i].is_none() {
            cursors[i] = Cursor::system(id);
        }
        cursors[i]
    }

    /// The display kept on while any window's host asks.
    fn keep_display_on(&self) {
        let on = self.windows.borrow().iter().any(|w| w.keep_on.get());
        if on != self.kept_on.get() {
            self.kept_on.set(on);
            sys::keep_display_on(on);
        }
    }

    /// A key's message turned into its window's menu command where it is one of the window's menu bar's shortcuts
    /// (TranslateAccelerator: WM_COMMAND sent to it); whether it was (then it isn't dispatched).
    pub(super) fn translate_accelerator(&self, message: &sys::Message) -> bool {
        if !(wm::WM_KEYDOWN..=wm::WM_SYSKEYUP).contains(&message.id()) || message.hwnd().is_none() {
            return false;
        }
        let root = message.hwnd().root();
        let window = self.windows.borrow().iter().find(|w| w.hwnd.get() == root).cloned();
        let Some(w) = window else { return false };
        let accelerators = w.accelerators.borrow();
        accelerators.as_ref().is_some_and(|a| a.translate(root, message))
    }

    /// The desktop followed (tests: where they test it).
    #[cfg(test)]
    pub(super) fn start_desktop(&self) {
        self.desktop.start(self.helper.get());
    }

    /// The platform's own window (tests).
    #[cfg(test)]
    pub(super) fn helper_window(&self) -> Hwnd {
        self.helper.get()
    }

    /// The desktop's settings changed (`desktop`): each window's caption with the theme and the accent, the cores
    /// told (MetricsChanged: the theme, the text size, high contrast, the view configuration; AccentChanged).
    fn desktop_changed(&self, changes: Changes) {
        if !changes.any() {
            return;
        }
        if changes.theme || changes.accent {
            for w in self.windows.borrow().iter() {
                let hwnd = w.hwnd.get();
                if !hwnd.is_none() {
                    w.dwm_frame(hwnd, &self.desktop);
                }
            }
        }
        if changes.metrics {
            self.push(Route::All, Event::MetricsChanged);
        }
        if changes.accent {
            self.push(Route::All, Event::AccentChanged);
        }
    }
}

/// The system's caption (DWM's frame, KompozR leaving it to the system) in the app's theme (the system's, the app's
/// night mode applied): dark or light;
/// Mica behind it where Windows 11 has the backdrop (22H2) and `mica` lets it (an opaque window's caption; a
/// transparent window's backdrop taken back has none: DWM's system backdrop is the window's `backdrop`, `None`
/// there), else the caption and its text in the colors KompozR's own
/// title bar would have (Material 3's surface container and on-surface: the accent's palette's where the system has
/// one, else the baseline's) — DWM's own (the accent) where the user shows the accent on the title bars; the borders
/// DWM's (the accent there too, as the user chose); round corners (Windows 11). What DWM doesn't know (Windows 10,
/// wine) it refuses: the frame stays as it is.
fn caption(hwnd: Hwnd, dark: bool, palette: Option<&DynamicTonalPalette>, accent_on_title_bars: bool, mica: bool) {
    dark_mode(hwnd, dark);
    hwnd.set_dwm_attribute(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
    if !(mica && hwnd.set_dwm_attribute(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW)) {
        let (caption, text) = if accent_on_title_bars {
            (DWMWA_COLOR_DEFAULT, DWMWA_COLOR_DEFAULT)
        } else {
            let colors = TitleBarColors::of(dark, palette);
            (colorref(colors.surface_container), colorref(colors.on_surface))
        };
        hwnd.set_dwm_attribute(DWMWA_CAPTION_COLOR, caption);
        hwnd.set_dwm_attribute(DWMWA_TEXT_COLOR, text);
    }
}

/// DWM's frame dark or light (the caption's, the borders', the system menu's).
fn dark_mode(hwnd: Hwnd, dark: bool) {
    let on = dark as u32;
    if !hwnd.set_dwm_attribute(DWMWA_USE_IMMERSIVE_DARK_MODE, on) {
        hwnd.set_dwm_attribute(DWMWA_USE_IMMERSIVE_DARK_MODE_OLD, on);
    }
}

/// A color as a COLORREF (0x00BBGGRR).
fn colorref(c: Color) -> u32 {
    let argb = c.to_argb();
    let (r, g, b) = ((argb >> 16) & 0xff, (argb >> 8) & 0xff, argb & 0xff);
    b << 16 | g << 8 | r
}

/// The platform's own window's messages: the clipboard's requests, the system's broadcasts, the notification area's
/// callbacks.
struct Helper {
    shared: Weak<Shared>,
}

impl WindowHandler for Helper {
    fn message(&self, hwnd: Hwnd, m: &WindowMessage) -> Option<isize> {
        let shared = self.shared.upgrade()?;
        let w = m.w();
        // (stage 20) The KompozR libraries' hooks first (kompoz_platform::backend::windows): their own messages
        // answered there, the broadcasts they hear handled here as well.
        if let Some(answer) = kompoz_platform_sys::windows::helper::message(hwnd.value(), m.id(), w, m.l()) {
            return Some(answer);
        }
        match m.id() {
            wm::WM_RENDERFORMAT => {
                shared.clipboard.render(w as u32);
                Some(0)
            }
            wm::WM_RENDERALLFORMATS => {
                shared.clipboard.render_all(hwnd);
                Some(0)
            }
            wm::WM_DESTROYCLIPBOARD => {
                shared.clipboard.lost(hwnd);
                Some(0)
            }
            // (stage 19) The clipboard changed (the app follows it).
            wm::WM_CLIPBOARDUPDATE => {
                shared.push(Route::App, Event::ClipboardChanged);
                Some(0)
            }
            // (The theme's "ImmersiveColorSet", the language's "intl", a system parameter's SPI_SET… among them.)
            wm::WM_SETTINGCHANGE => {
                let changes = shared.desktop.setting_changed(m.setting_name().as_deref());
                shared.desktop_changed(changes);
                None
            }
            // (stage 20 WP4c) A popup menu of a library's shown (a tray icon's: `popup_menu`), modal: the app stepped
            // meanwhile by its timer.
            wm::WM_TIMER if w == MENU_TIMER => {
                shared.step(StepKind::Frame);
                Some(0)
            }
            wm::WM_DWMCOLORIZATIONCOLORCHANGED => {
                shared.desktop_changed(shared.desktop.colorization_changed());
                None
            }
            WM_DESKTOP_KEY => {
                shared.desktop_changed(shared.desktop.key_changed());
                Some(0)
            }
            wm::WM_TIMECHANGE => {
                desktop::time_changed();
                shared.push(Route::All, Event::Wake);
                None
            }
            wm::WM_DEVICECHANGE => {
                const DBT_DEVNODES_CHANGED: usize = 0x0007;
                if w == DBT_DEVNODES_CHANGED {
                    shared.push(Route::All, Event::DevicesChanged);
                }
                None
            }
            wm::WM_QUERYENDSESSION => Some(1),
            wm::WM_ENDSESSION => {
                if w != 0 {
                    // (Windows ends the process once every window answered: the app's state written now.)
                    shared.step(StepKind::End);
                }
                Some(0)
            }
            _ => None,
        }
    }
}

/// (stage 20) How a window shows what is behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transparency {
    /// It doesn't (not `transparent`).
    Opaque,
    /// Shown through DirectComposition whole (WS_EX_NOREDIRECTIONBITMAP): its frames in a premultiplied composition
    /// swapchain, none read back where the renderer shares its textures.
    Composed,
    /// Layered (WS_EX_LAYERED), where DirectComposition can't be had (wine): its frames' pixels read back and shown by
    /// `UpdateLayeredWindow`.
    Layered,
}

/// A window's state as its procedure keeps it: what the core reads through its
/// handle, the events for its core.
pub struct WindowState {
    pub(super) id: WindowId,
    shared: Weak<Shared>,
    hwnd: Cell<Hwnd>,
    events: Rc<RefCell<VecDeque<Event>>>,
    /// Its input method: the focused field's composition and requests (IMM32's or TSF's).
    ime: Rc<InputMethod>,
    /// The client area's size, its pixels (what the swapchain is made at; kept as it was while minimized).
    size: SharedSize,
    dpi: Cell<u32>,
    refresh_rate: Cell<f32>,
    /// How it is placed, as Windows last said (full screen: the app's own).
    placement: Cell<WindowPlacement>,
    minimized: Cell<bool>,
    /// In Windows' own loop (resizing or moving it, its system menu): its frames stepped by a timer.
    modal: Cell<bool>,
    /// (stage 20) The context menu of the app's to show (posted: `WM_CONTEXT_MENU`), and the one shown now (its
    /// number: what `dismiss_context_menu` ends).
    context_menu: RefCell<Option<ContextMenuAsk>>,
    context_menu_shown: Cell<Option<u64>>,
    /// WM_MOUSELEAVE asked for.
    tracking_leave: Cell<bool>,
    /// The child window that has the keyboard's focus (a WebView2's input window: the page's keys), or had it as
    /// the window was deactivated (given back as it is activated again).
    focus_child: Cell<Hwnd>,
    /// Whether the app was last told the window has the keyboard's focus.
    focused: Cell<bool>,
    /// The mouse's buttons held (the mouse captured while any is).
    buttons: Cell<u32>,
    /// Whether another window took the mouse from a press of this one's (called off: `Event::MouseCancel`), whose
    /// releases still to come are then not the app's.
    press_cancelled: Cell<bool>,
    characters: RefCell<Characters>,
    cursor: Cell<PointerIcon>,
    title: RefCell<String>,
    /// Who frames it, and how it is transparent: as it opened.
    frame: Cell<Frame>,
    transparency: Cell<Transparency>,
    /// (stage 17 V7) Its DirectComposition tree while it has native layers, shared with the render thread's sink.
    composition: super::native_layer::CompositionSlot,
    /// A tray icon's panel (`WindowSpec::popup`): a `WS_POPUP` tool window, topmost, placed at its anchor.
    panel: Cell<Option<WindowPopup>>,
    /// (stage 20) A desktop layer (`WindowSpec::layer`): a `WS_POPUP` tool window, topmost for the levels above
    /// `Bottom`, placed by its anchor in its monitor; an appbar where it reserves its edge.
    layer: Cell<Option<LayerSpec>>,
    /// The room the layer reserved as an appbar (its strip on the screen), none while it is no appbar.
    appbar: Cell<Option<sys::Rect>>,
    /// (stage 21) The foreground window, any app's, as the layer last took the foreground from it (opened
    /// `Exclusive`, clicked, touched, brought to the front): where it goes back to as the layer closes.
    foreground_before: Cell<Option<(Hwnd, u32)>>,
    /// What a layered window shows (its frames' pixels), kept between frames.
    surface: RefCell<Option<LayeredSurface>>,
    /// (stage 20) A transparent window shown through DirectComposition: its last frame (where it paints), and
    /// whether it lets the pointer through to what is behind it now (WS_EX_LAYERED | WS_EX_TRANSPARENT).
    drawn: RefCell<Option<kompoz_ui::DisplayFrame>>,
    through: Cell<bool>,
    /// (stage 20) The room an undecorated transparent window keeps around itself for its shadow while it floats, dp:
    /// left, top, right, bottom (`WindowSpec::shadow`; none: no shadow). Its client area is the window and that room.
    shadow_dp: Cell<Option<[f32; 4]>>,
    /// (stage 20) An undecorated window's rounded corners' radius, dp (`WindowSpec::corner_radius`): a transparent
    /// one's input follows them (the pointer outside them let through), an opaque one is rounded by DWM.
    corner_radius: Cell<f32>,
    /// (stage 20) What the parts of the window's own chrome are, where (client px): its hit test's answers there.
    hit_areas: RefCell<Vec<(WindowHitArea, IntRect)>>,
    /// `KOMPOZ_SCALE`: px per dp instead of the DPI's.
    scale_override: Cell<Option<f64>>,
    /// WM_NCMOUSELEAVE asked for (the pointer over KompozR's caption).
    tracking_nc_leave: Cell<bool>,
    /// Its menu bar's menus as the app last gave them (shown again as the window opens again).
    menus: RefCell<Option<Vec<TrayMenuItem>>>,
    /// Windows' menu bar showing them, what its commands are, and its shortcuts' table.
    menu: RefCell<Option<(Menu, MenuModel)>>,
    accelerators: RefCell<Option<Accelerators>>,
    resizable: Cell<bool>,
    /// (stage 20) Whether the user minimizes and maximizes it (`WindowSpec::minimizable`, `maximizable`):
    /// `WS_MINIMIZEBOX` and `WS_MAXIMIZEBOX`, KompozR's own frame's buttons, the system menu's items.
    minimizable: Cell<bool>,
    maximizable: Cell<bool>,
    /// (stage 19) The least size its content needs, client px (none: none of the app's): its least track size.
    min_size: Cell<Option<(i32, i32)>>,
    /// What full screen left: its styles and its rectangle, to go back to.
    windowed: Cell<Option<(u32, u32, sys::Rect)>>,
    #[cfg(feature = "picture-in-picture")]
    /// (stage 19) The activity's picture-in-picture: what the window was (to go back to), its aspect ratio (kept as
    /// the user resizes it).
    pip: Cell<Option<WinPip>>,
    /// Its icon's picture as the app gave it (none: the program's), and the icons made of it at its DPI: small
    /// (its caption's, Alt+Tab's) and big (its taskbar button's).
    icon: RefCell<Option<TrayImage>>,
    icons: RefCell<Option<(Icon, Icon)>>,
    /// Where it was last (its frame's top left), to tell its core when it moves.
    position: Cell<Option<(i32, i32)>>,
    /// Its host asks for the display to be kept on.
    keep_on: Cell<bool>,
    /// Its UI Automation bridge while it is open (none: `KOMPOZ_UIA=0`).
    uia: RefCell<Option<UiaBridge>>,
    /// What its core answered of a drag over it, for its drop target.
    drop: Rc<DropAnswers>,
    /// Its semantics tree to publish to UI Automation (it changed), and when it was last (the platform's clock).
    uia_dirty: Cell<bool>,
    uia_last: Cell<Option<i64>>,
    /// Its pens and fingers (WM_POINTER).
    pointer: PointerInput,
    /// The icon a pen hovering over it shows (the host's; none: the mouse's).
    stylus_icon: Cell<Option<PointerIcon>>,
    /// Its touchpads' pinches and pans while it is open (none: DirectManipulation isn't there, or is off).
    manipulation: RefCell<Option<Manipulation>>,
    /// (stage 20) Its backdrop as its `Window` asks for it, and whether DWM shows it (Windows 11 22H2 took the
    /// system backdrop, the transparency effects on, the window shown through DirectComposition).
    backdrop: Cell<WindowBackdrop>,
    backdrop_shown: Cell<bool>,
}

impl WindowState {
    fn new(shared: &Rc<Shared>, id: WindowId) -> WindowState {
        let events = Rc::new(RefCell::new(VecDeque::new()));
        WindowState {
            id,
            shared: Rc::downgrade(shared),
            hwnd: Cell::new(Hwnd::NONE),
            ime: InputMethod::new(events.clone()),
            events,
            size: SharedSize::new((1, 1)),
            dpi: Cell::new(sys::system_dpi()),
            refresh_rate: Cell::new(60.0),
            placement: Cell::new(WindowPlacement::Floating),
            minimized: Cell::new(false),
            modal: Cell::new(false),
            context_menu: RefCell::new(None),
            context_menu_shown: Cell::new(None),
            tracking_leave: Cell::new(false),
            focus_child: Cell::new(Hwnd::NONE),
            focused: Cell::new(false),
            buttons: Cell::new(0),
            press_cancelled: Cell::new(false),
            characters: RefCell::new(Characters::default()),
            cursor: Cell::new(PointerIcon::Default),
            title: RefCell::new("KompozR".into()),
            frame: Cell::new(Frame::System),
            transparency: Cell::new(Transparency::Opaque),
            composition: Default::default(),
            panel: Cell::new(None),
            layer: Cell::new(None),
            appbar: Cell::new(None),
            foreground_before: Cell::new(None),
            surface: RefCell::new(None),
            drawn: RefCell::new(None),
            through: Cell::new(false),
            shadow_dp: Cell::new(None),
            corner_radius: Cell::new(0.0),
            hit_areas: RefCell::new(Vec::new()),
            scale_override: Cell::new(None),
            tracking_nc_leave: Cell::new(false),
            menus: RefCell::new(None),
            menu: RefCell::new(None),
            accelerators: RefCell::new(None),
            resizable: Cell::new(true),
            minimizable: Cell::new(true),
            maximizable: Cell::new(true),
            min_size: Cell::new(None),
            windowed: Cell::new(None),
            #[cfg(feature = "picture-in-picture")]
            pip: Cell::new(None),
            icon: RefCell::new(None),
            icons: RefCell::new(None),
            position: Cell::new(None),
            keep_on: Cell::new(false),
            uia: RefCell::new(None),
            drop: Rc::default(),
            uia_dirty: Cell::new(true),
            uia_last: Cell::new(None),
            pointer: PointerInput::default(),
            stylus_icon: Cell::new(None),
            manipulation: RefCell::new(None),
            backdrop: Cell::new(WindowBackdrop::None),
            backdrop_shown: Cell::new(false),
        }
    }

    /// The app told the window has the keyboard's focus, or not, if that changed.
    fn tell_focused(&self, focused: bool) {
        if self.focused.replace(focused) != focused {
            self.push(if focused { Event::FocusGained } else { Event::FocusLost });
        }
    }

    fn push(&self, event: Event) {
        self.events.borrow_mut().push_back(event);
    }

    /// The events gathered since (a UI Automation client's requests among them).
    pub(super) fn take_events(&self) -> Vec<Event> {
        if self.uia.borrow().as_ref().is_some_and(UiaBridge::take_pending) {
            self.push(Event::AccessibilityRequest);
        }
        self.events.borrow_mut().drain(..).collect()
    }

    /// The window's bridge, if it has one (cloned: what it calls may come back to the window's procedure).
    fn uia(&self) -> Option<UiaBridge> {
        self.uia.borrow().clone()
    }

    /// The client area's size as it is now; whether it changed (minimized: kept as it was).
    fn client_size(&self, hwnd: Hwnd) -> bool {
        let (w, h) = hwnd.client_size();
        if w <= 0 || h <= 0 || (w, h) == self.size.get() {
            return false;
        }
        self.size.set((w, h));
        true
    }

    /// The refresh rate of the monitor the window is on, told if it changed.
    fn refresh_rate_changed(&self, hwnd: Hwnd) {
        let rate = hwnd.monitor().and_then(|m| m.refresh_rate()).unwrap_or(60.0);
        if rate != self.refresh_rate.get() {
            self.refresh_rate.set(rate);
            self.push(Event::MetricsChanged);
        }
    }

    /// Whether the window has no frame of the system's (undecorated, or transparent without a backdrop under the
    /// system's frame): a popup, its client area the whole window.
    fn popup(&self) -> bool {
        match self.frame.get() {
            Frame::None => true,
            Frame::Own => self.transparency.get() != Transparency::Opaque,
            Frame::System => false,
        }
    }

    /// Whether it is a layered window (transparent where DirectComposition can't be had): its frames its pixels.
    fn layered(&self) -> bool {
        self.transparency.get() == Transparency::Layered
    }

    /// The window's styles for how it is to be (framed, layered, resizable). A popup keeps WS_THICKFRAME while it is
    /// resizable (Windows sizes only such windows by their edges: those WM_NCHITTEST names), its client area still
    /// the whole window (WM_NCCALCSIZE).
    fn styles(&self) -> (wm::WINDOW_STYLE, wm::WINDOW_EX_STYLE) {
        let layered = match self.transparency.get() {
            Transparency::Opaque => wm::WINDOW_EX_STYLE(0),
            Transparency::Composed => wm::WS_EX_NOREDIRECTIONBITMAP,
            Transparency::Layered => wm::WS_EX_LAYERED,
        };
        if self.panel.get().is_some() {
            // (A tray icon's panel: no frame, above the other windows, out of the taskbar and Alt+Tab.)
            return (wm::WS_POPUP, wm::WS_EX_TOOLWINDOW | wm::WS_EX_TOPMOST | layered);
        }
        if let Some(layer) = self.layer.get() {
            // (A desktop layer: no frame, out of the taskbar and Alt+Tab; above the other windows from `Top` up, never
            // activated by a click where it takes no keyboard.)
            let mut ex = wm::WS_EX_TOOLWINDOW | layered;
            if matches!(layer.level, LayerLevel::Top | LayerLevel::Overlay) {
                ex |= wm::WS_EX_TOPMOST;
            }
            if layer.keyboard == LayerKeyboard::None {
                ex |= wm::WS_EX_NOACTIVATE;
            }
            return (wm::WS_POPUP, ex);
        }
        let mut style = if self.popup() {
            // (A popup that still minimizes and restores from the taskbar, with a system menu.)
            wm::WS_POPUP | wm::WS_SYSMENU | wm::WS_MINIMIZEBOX | wm::WS_MAXIMIZEBOX | wm::WS_THICKFRAME
        } else {
            wm::WS_OVERLAPPEDWINDOW
        };
        if !self.resizable.get() {
            style &= !(wm::WS_THICKFRAME | wm::WS_MAXIMIZEBOX);
        }
        // (stage 20) A dialog's Close alone: no Minimize or Maximize box (nor their caption buttons, Aero Snap's
        // maximizing, the caption's double click maximizing).
        if !self.minimizable.get() {
            style &= !wm::WS_MINIMIZEBOX;
        }
        if !self.maximizable.get() {
            style &= !wm::WS_MAXIMIZEBOX;
        }
        (style, layered)
    }

    /// A tray icon's panel at its anchor's monitor's top or bottom (whichever the anchor is nearer: where the
    /// taskbar is) inside its work area, along it at the anchor, kept on it.
    fn place_panel(&self, hwnd: Hwnd) {
        let Some(at) = self.panel.get().and_then(|p| p.anchor) else { return };
        let Some(monitor) = sys::monitor_at(at.x, at.y) else { return };
        let rect = |r: sys::Rect| IntRect::new(r.left, r.top, r.right, r.bottom);
        let window = hwnd.window_rect();
        let size = IntSize::new(window.width(), window.height());
        let to = crate::app::popup_position(at, rect(monitor.rect), rect(monitor.work), size);
        hwnd.set_pos(None, to.x, to.y, 0, 0, wm::SWP_NOSIZE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE);
    }

    /// A layer window in its monitor's place by its anchor (the primary monitor: where it was made): along the work
    /// area's edge, the corners and the centre by its size, `Fill` all of the monitor; where it reserves its edge the
    /// appbar's room asked of the shell (`ABM_QUERYPOS`, `ABM_SETPOS`: the other windows then keep out of it, the
    /// work area shrinks) and the window in it. Again as the screen, the work area or the shell's appbars change.
    fn place_layer(&self, hwnd: Hwnd) {
        self.place_layer_from(hwnd, self.shadow_margin());
    }

    /// [`place_layer`](Self::place_layer) for a window whose rectangle holds `held` round the layer for its shadow
    /// (the room it was last placed with: a layer placed anew by another anchor may cut its room on other edges),
    /// the layer itself kept at its size.
    fn place_layer_from(&self, hwnd: Hwnd, held: [i32; 4]) {
        let Some(layer) = self.layer.get() else { return };
        let Some(monitor) = sys::primary_monitor() else { return };
        // (stage 21) The layer itself, inside the room round it for its shadow: placed and reserved, the room
        // round it after.
        let room = self.shadow_margin();
        let r = hwnd.window_rect();
        let size = (r.width() - held[0] - held[2], r.height() - held[1] - held[3]);
        let margin = self.layer_margin(&layer);
        let area = match (layer::appbar_edge(layer.anchor), layer.thickness()) {
            (Some(edge), Some(thickness)) if self.appbar.get().is_some() => {
                let across = match thickness {
                    LayerThickness::Height => size.1,
                    LayerThickness::Width => size.0,
                };
                let strip = layer::reserve(hwnd, edge, monitor.rect, across + margin, self.appbar.get());
                self.appbar.set(Some(strip));
                strip
            }
            _ if layer.anchor == PhysicalAnchor::Fill => monitor.rect,
            _ => monitor.work,
        };
        let to = layer::with_room(layer::place(layer.anchor, area, size, margin), room);
        let flags = wm::SWP_NOZORDER | wm::SWP_NOACTIVATE;
        hwnd.set_pos(None, to.left, to.top, to.width(), to.height(), flags);
    }

    /// A `Bottom` or `Background` layer behind the other windows (Windows has no layer below them but this: the
    /// desktop's icons stay behind it). Not for the others, which are topmost by their style.
    fn layer_to_bottom(&self, hwnd: Hwnd) {
        if self.layer.get().is_some_and(|l| matches!(l.level, LayerLevel::Background | LayerLevel::Bottom)) {
            let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOACTIVATE;
            hwnd.set_pos(Some(wm::HWND_BOTTOM.0 as isize), 0, 0, 0, 0, flags);
        }
    }

    /// (stage 21) A layer about to take the foreground: the window that has it now kept with its thread (a handle
    /// reused by then is another window), to go back to as the layer closes (not where it has it already).
    fn foreground_taken(&self, hwnd: Hwnd) {
        if self.layer.get().is_some() && !hwnd.is_foreground() {
            self.foreground_before.set(Hwnd::foreground().map(|f| (f, f.thread_id())));
        }
    }

    /// px per dp: `KOMPOZ_SCALE`, else the window's DPI / 96.
    fn scale(&self) -> f64 {
        self.scale_override.get().unwrap_or(self.dpi.get() as f64 / 96.0)
    }

    /// The window's size with its frame for a client area of `width` × `height` px (the frame's insets at its DPI,
    /// with its menu bar's row; none for a popup, KompozR's own frame without the top one).
    fn outer_size(&self, hwnd: Hwnd, width: i32, height: i32) -> (i32, i32) {
        let insets = sys::frame_insets(hwnd.style(), hwnd.ex_style(), self.dpi.get(), hwnd.has_menu());
        let popup = self.popup() || self.windowed.get().is_some();
        frame::outer_size(self.frame.get(), popup, width, height, insets)
    }

    /// The title bar the app draws: KompozR's own frame's, in Windows' style (its buttons as Windows has them:
    /// Maximize while resizable); none full screen or framed otherwise.
    fn title_bar(&self) -> Option<TitleBar> {
        if self.frame.get() != Frame::Own || self.windowed.get().is_some() {
            return None;
        }
        let mut end = Vec::with_capacity(3);
        if self.minimizable.get() {
            end.push(WindowButton::Minimize);
        }
        if self.resizable.get() && self.maximizable.get() {
            end.push(WindowButton::Maximize);
        }
        end.push(WindowButton::Close);
        let maximized = self.placement.get() == WindowPlacement::Maximized;
        Some(TitleBar { start: Vec::new(), end, maximized, style: TitleBarStyle::Windows })
    }

    /// What WM_NCHITTEST is answered by in the client area: KompozR's caption and its buttons, the top resizing
    /// band of its own frame (floating: the system's top border is left out), an undecorated or transparent window's
    /// inner resizing edges (floating, resizable).
    fn hit(&self, hwnd: Hwnd, x: i32, y: i32) -> isize {
        let bar = self.title_bar();
        let (width, height) = hwnd.client_size();
        let floating = !hwnd.is_maximized() && !hwnd.is_minimized();
        let resizing = floating && self.resizable.get();
        let top_band = if resizing && !self.popup() && self.frame.get() == Frame::Own {
            sys::frame_insets(self.styles().0, wm::WINDOW_EX_STYLE(0), self.dpi.get(), false).3
        } else {
            0
        };
        let scale = self.scale();
        // (An undecorated window's band is KompozR's own resize handles: `areas`.)
        let resizer = if resizing && self.popup() && self.frame.get() == Frame::Own {
            (frame::RESIZER_THICKNESS.0 as f64 * scale).round() as i32
        } else {
            0
        };
        let areas = self.hit_areas.borrow();
        let f =
            HitFrame { width, height, scale: scale as f32, top_band, resizer, title_bar: bar.as_ref(), areas: &areas };
        frame::hit(&f, x, y)
    }

    /// (stage 20) Whether the window takes the pointer at (x, y), client px, as its last frame paints there (a
    /// pixel's center; none: no frame drawn yet): a part of its own chrome takes it (a resize handle, a title bar's
    /// button), the room around it for its shadow doesn't (the shadow lets the pointer through to what is behind it),
    /// all of the window inside its rounded corners does where DWM shows its backdrop (the glass is the window's).
    fn paints_at(&self, x: i32, y: i32) -> Option<bool> {
        if frame::area_at(&self.hit_areas.borrow(), x, y).is_some() {
            return Some(true);
        }
        let (width, height) = self.size.get();
        let margin = self.shadow_margin();
        if frame::in_margin(margin, width, height, x, y) {
            return Some(false);
        }
        // (outside its rounded corners: let through)
        let floating = self.placement.get() == WindowPlacement::Floating && self.windowed.get().is_none();
        let radius = if floating && !self.in_pip() { self.corner_radius.get() } else { 0.0 };
        if radius > 0.0
            && !kompoz_ui::window::WindowShape::window(width, height, margin, (radius as f64 * self.scale()) as f32)
                .contains(x, y)
        {
            return Some(false);
        }
        if self.backdrop_shown.get() {
            return Some(true);
        }
        self.drawn.borrow().as_ref().map(|f| f.paints_at(x as f32 + 0.5, y as f32 + 0.5))
    }

    /// (stage 20) The room the window keeps around itself now for its shadow, client px (left, top, right, bottom):
    /// its shadow's while it floats, none otherwise (maximized, minimized, full screen, picture-in-picture). (stage
    /// 21) A layer's cut to its margin on its edges (`LayerSpec::shadow_room`: the layer where its margin says).
    pub(super) fn shadow_margin(&self) -> [i32; 4] {
        let floating = self.placement.get() == WindowPlacement::Floating && self.windowed.get().is_none();
        match self.shadow_dp.get() {
            Some(m) if floating && !self.in_pip() => {
                let insets = m.map(|d| (d as f64 * self.scale()).round() as i32);
                match self.layer.get() {
                    Some(layer) => layer.shadow_room(insets, self.layer_margin(&layer)),
                    None => insets,
                }
            }
            _ => [0; 4],
        }
    }

    /// A layer's margin, px.
    fn layer_margin(&self, layer: &LayerSpec) -> i32 {
        (layer.margin.0.max(0.0) as f64 * self.scale()).round() as i32
    }

    /// (stage 20) A transparent window shown through DirectComposition lets the pointer through where the cursor is
    /// over what it doesn't paint ([`frame::lets_through`]), or takes it: asked as a frame is recorded (what it
    /// paints under a resting cursor changed) and by the timer while it lets through.
    fn follow_cursor(&self, hwnd: Hwnd) {
        if self.transparency.get() != Transparency::Composed || hwnd.is_none() {
            return;
        }
        let at = sys::cursor_position().filter(|_| hwnd.is_visible()).and_then(|(sx, sy)| {
            let r = hwnd.window_rect();
            (sx >= r.left && sx < r.right && sy >= r.top && sy < r.bottom).then(|| hwnd.screen_to_client(sx, sy))
        });
        let held = self.buttons.get() != 0;
        let through = at.is_some_and(|(x, y)| frame::lets_through(true, self.paints_at(x, y), held));
        self.let_through(hwnd, through);
    }

    /// (stage 20) The pointer let through to the windows under it, any program's, or taken again: Windows' own
    /// pass-through, WS_EX_LAYERED | WS_EX_TRANSPARENT (WM_NCHITTEST's HTTRANSPARENT reaches only this thread's
    /// windows; a layered window's alpha 255 shows the DirectComposition content as it is). While it lets through,
    /// no mouse message of its own comes: a timer follows the cursor.
    fn let_through(&self, hwnd: Hwnd, on: bool) {
        if hwnd.is_none() || self.through.replace(on) == on {
            return;
        }
        let bits = wm::WS_EX_LAYERED.0 | wm::WS_EX_TRANSPARENT.0;
        let ex = hwnd.ex_style().0;
        if on {
            hwnd.set_ex_style(wm::WINDOW_EX_STYLE(ex | bits));
            hwnd.set_layered_alpha(255);
            hwnd.set_timer(THROUGH_TIMER, THROUGH_TIMER_MS);
        } else {
            hwnd.set_ex_style(wm::WINDOW_EX_STYLE(ex & !bits));
            hwnd.kill_timer(THROUGH_TIMER);
        }
    }

    /// DWM's look of the window as its frame has it: the system's caption in the system's theme (`caption`); KompozR's
    /// own frame's borders and corners in it (no backdrop: the app draws the caption); an undecorated window
    /// without DWM's border, shadow and round corners (Compose Desktop's undecorated windows are plain); a layered
    /// window DWM doesn't frame, a transparent one shown through DirectComposition is plain as an undecorated one —
    /// unless it has a backdrop (`backdrop_frame`).
    fn dwm_frame(&self, hwnd: Hwnd, desktop: &Desktop) {
        let frame = match self.transparency.get() {
            Transparency::Layered => {
                self.backdrop_shown.set(false); // (DWM shows nothing behind a layered window)
                return;
            }
            Transparency::Composed => {
                if self.backdrop_frame(hwnd, desktop) {
                    return;
                }
                // (a decorated one's backdrop taken back: still the system's caption)
                if self.frame.get() == Frame::System { Frame::System } else { Frame::None }
            }
            Transparency::Opaque => self.frame.get(),
        };
        // (the app's popup menus — its context menus, its menu bar's and its tray icons', the system menu — with
        // it: uxtheme's preferred app mode, the process's)
        let dark = app_dark(desktop);
        sys::menus_dark(dark);
        match frame {
            Frame::System => {
                // (Mica under an opaque window's caption; a transparent one's backdrop taken back leaves DWM's
                // system backdrop none, as `backdrop_frame` set it: the caption in KompozR's title bar's colors)
                let mica = self.transparency.get() == Transparency::Opaque;
                let palette = desktop.accent_palette();
                caption(hwnd, dark, palette.as_ref(), desktop.accent_on_title_bars(), mica);
            }
            Frame::Own => {
                dark_mode(hwnd, dark);
                hwnd.set_dwm_attribute(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
            }
            // (stage 20) An opaque undecorated window asking rounded corners: DWM's (Windows 11's radius, its shadow
            // and border); a transparent one draws its own corners and shadow.
            Frame::None if self.corner_radius.get() > 0.0 && self.transparency.get() == Transparency::Opaque => {
                dark_mode(hwnd, dark);
                hwnd.set_dwm_attribute(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
            }
            Frame::None => {
                hwnd.set_dwm_attribute(DWMWA_NCRENDERING_POLICY, DWMNCRP_DISABLED);
                hwnd.set_dwm_attribute(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND);
            }
        }
    }

    /// (stage 20) A transparent window's backdrop (KompozR's `Window(backdrop = …)`) as DWM shows it, behind its
    /// DirectComposition content: DWM's frame rendered and extended over the whole client area, the system backdrop
    /// (`DWMWA_SYSTEMBACKDROP_TYPE`: Mica, Acrylic, Mica Alt), DWM's corners (round, small, square:
    /// `DWMWA_WINDOW_CORNER_PREFERENCE`) and its frame dark or light with the app's theme (Mica's tint follows
    /// it). Whether it has one (none asked: the system backdrop, the extended frame and the corners taken back, the
    /// window plain again). Shown where DWM takes the attribute (Windows 11 22H2 on; Windows 10 and wine refuse it:
    /// the window stays just transparent) and the transparency effects are on (else DWM fills it with a plain color,
    /// told as not shown).
    fn backdrop_frame(&self, hwnd: Hwnd, desktop: &Desktop) -> bool {
        let backdrop = self.backdrop.get();
        if backdrop.is_none() {
            if self.backdrop_shown.replace(false)
                || hwnd.dwm_attribute(DWMWA_SYSTEMBACKDROP_TYPE).is_some_and(|t| t > DWMSBT_NONE)
            {
                hwnd.set_dwm_attribute(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE);
                hwnd.extend_frame(false);
            }
            return false;
        }
        dark_mode(hwnd, app_dark(desktop));
        hwnd.set_dwm_attribute(DWMWA_NCRENDERING_POLICY, DWMNCRP_ENABLED);
        hwnd.extend_frame(true);
        // (A decorated window's corners DWM's own, its caption's colors DWM's (a caption color of KompozR's, set while
        // its backdrop was taken back, would cover the material under the title bar); an undecorated one's the
        // nearest to its corner radius, KompozR's own title bar's DWM's round ones.)
        match self.frame.get() {
            Frame::System => {
                hwnd.set_dwm_attribute(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT);
                hwnd.set_dwm_attribute(DWMWA_CAPTION_COLOR, DWMWA_COLOR_DEFAULT);
                hwnd.set_dwm_attribute(DWMWA_TEXT_COLOR, DWMWA_COLOR_DEFAULT);
            }
            Frame::Own => {
                hwnd.set_dwm_attribute(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
            }
            Frame::None => {
                let floating = self.placement.get() == WindowPlacement::Floating && self.windowed.get().is_none();
                let radius = if floating && !self.in_pip() { self.corner_radius.get() } else { 0.0 };
                let corners = crate::app::backdrop::dwm_corner_preference(kompoz_graphics::Dp(radius));
                hwnd.set_dwm_attribute(DWMWA_WINDOW_CORNER_PREFERENCE, corners);
            }
        }
        let kind = crate::app::backdrop::dwm_system_backdrop(backdrop.material);
        let taken = hwnd.set_dwm_attribute(DWMWA_SYSTEMBACKDROP_TYPE, kind);
        self.backdrop_shown.set(taken && desktop.transparency_effects());
        true
    }

    /// The app's menus shown as Windows' menu bar where the window has the system's frame (else none: the app
    /// draws them), its shortcuts as the window's accelerators; who shows them.
    fn show_menus(&self, hwnd: Hwnd) -> MenuBarShown {
        let menus = self.menus.borrow().clone();
        // (A transparent window's non-client area has no surface of GDI's to draw Windows' menu bar on: drawn.)
        let native =
            self.frame.get() == Frame::System && !self.popup() && self.transparency.get() == Transparency::Opaque;
        let made = match (&menus, native, hwnd.is_none()) {
            // (No menus: no row of Windows' at all, nothing drawn either.)
            (Some(menus), true, false) if !menus.is_empty() => {
                let model = MenuModel::of(menus, &sys::key_of_character);
                Menu::bar(&model.menus).map(|m| (m, model))
            }
            _ => None,
        };
        let shown = if native && menus.is_some() { MenuBarShown::Native } else { MenuBarShown::Drawn };
        if hwnd.is_none() {
            return shown;
        }
        // (The window's client area keeps its size: the menu bar's row added to the frame, as Windows' own windows
        // grow theirs — Compose's content size stays the app's.)
        let had = hwnd.has_menu();
        let client = hwnd.client_size();
        hwnd.set_menu(made.as_ref().map(|(m, _)| m));
        *self.accelerators.borrow_mut() = made.as_ref().and_then(|(_, model)| Accelerators::new(&model.accelerators));
        *self.menu.borrow_mut() = made; // (the one before destroyed once off the window)
        if had != hwnd.has_menu() && self.windowed.get().is_none() && !hwnd.is_maximized() && !hwnd.is_minimized() {
            let (fw, fh) = self.outer_size(hwnd, client.0.max(1), client.1.max(1));
            hwnd.set_pos(None, 0, 0, fw, fh, wm::SWP_NOMOVE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE);
        }
        shown
    }

    /// A press or a move of the mouse in the non-client area over KompozR's caption, as the app's (its title bar's
    /// buttons hovered and pressed: Windows calls them non-client so that it shows its snap layouts over Maximize).
    fn caption_mouse(&self, hwnd: Hwnd, message: u32, l: isize) {
        let (sx, sy) = point_of(l);
        let (x, y) = hwnd.screen_to_client(sx, sy);
        let (x, y, modifiers, time) = self.modifiers_event_at(x, y);
        match message {
            wm::WM_NCMOUSEMOVE => {
                if !self.tracking_nc_leave.get() {
                    self.tracking_nc_leave.set(hwnd.track_mouse_leave_nonclient());
                }
                self.push(Event::MouseMove { x, y, modifiers, time });
            }
            wm::WM_NCLBUTTONDOWN | wm::WM_NCLBUTTONDBLCLK => {
                // (Captured, as a client press is: the release comes as the client's WM_LBUTTONUP.)
                let held = self.buttons.get() + 1;
                self.buttons.set(held);
                if held == 1 {
                    hwnd.capture();
                }
                self.push(Event::MouseDown { x, y, button: MouseButton::Left, modifiers, time });
            }
            _ => self.push(Event::MouseUp { x, y, button: MouseButton::Left, modifiers, time }),
        }
    }

    /// The mouse's capture went to `taker` (WM_CAPTURECHANGED's lParam; none: released). Taken from a press under
    /// way by another window (a system menu, another app's window, a window's modal loop) the press is called off
    /// (`Event::MouseCancel`: what it began ends, nothing clicked), Win32's controls' way and Compose's
    /// `cancelPointerInput`, rather than left held with no release ever coming; the release Windows may still send
    /// is left out. Not while the app's own drag runs through OLE (its modal loop holds the mouse; `run_drag` tells
    /// the release as it ends, AWT's drag gesture's end), nor as the window releases it or takes it again itself.
    /// (stage 20) The context menu asked for (`WM_CONTEXT_MENU`), if it is still asked: built as the menu bar is
    /// ([`MenuModel`]: mnemonics, shortcuts written after a tab, checks, radio dots, submenus, icons), in the app's
    /// theme (dark menus where the app is dark, as the window's frame: its night mode applied), shown at its anchor
    /// in Windows' own loop
    /// (the app's frames stepped meanwhile by the modal timer); then the app told the item picked, if any.
    fn show_context_menu(&self, hwnd: Hwnd) {
        let Some(ask) = self.context_menu.borrow_mut().take() else { return };
        let model = MenuModel::of(&ask.items, &sys::key_of_character);
        let picked = Menu::popup(&model.menus).and_then(|popup| {
            sys::menus_dark(ask.dark);
            let (ox, oy) = hwnd.client_origin();
            let a = ask.anchor;
            let anchor = sys::Rect {
                left: ox + a.left.floor() as i32,
                top: oy + a.top.floor() as i32,
                right: ox + a.right.ceil() as i32,
                bottom: oy + a.bottom.ceil() as i32,
            };
            self.context_menu_shown.set(Some(ask.id));
            let was_modal = self.modal.replace(true);
            if !was_modal {
                hwnd.set_timer(MODAL_TIMER, MODAL_TIMER_MS);
            }
            let command = hwnd.track_context_menu(&popup, anchor);
            if !was_modal {
                self.modal.set(false);
                hwnd.kill_timer(MODAL_TIMER);
            }
            self.context_menu_shown.set(None);
            u16::try_from(command).ok().and_then(|id| model.path_of(id)).map(<[usize]>::to_vec)
        });
        self.push(Event::ContextMenuClosed { id: ask.id, picked });
    }

    fn capture_changed(&self, shared: &Shared, hwnd: Hwnd, taker: isize) {
        if taker == hwnd.value() {
            return;
        }
        let held = self.buttons.replace(0);
        if held > 0 && shared.outgoing.borrow().is_none() && shared.drag_request.borrow().is_none() {
            self.press_cancelled.set(true);
            self.push(Event::MouseCancel);
        }
    }

    fn modifiers_event_at(&self, x: i32, y: i32) -> (f32, f32, kompoz_ui::input::KeyModifiers, i64) {
        (x as f32, y as f32, keyboard::modifiers(), now())
    }

    /// The mouse: moves (WM_MOUSELEAVE asked for as it comes in), its buttons (the mouse captured
    /// while any is held: their release comes outside the window too).
    fn mouse(&self, hwnd: Hwnd, message: u32, w: usize, l: isize) -> isize {
        if pointer::made_of_a_pen_or_a_finger(sys::message_extra_info()) {
            return 0; // (had as WM_POINTER already)
        }
        let (x, y) = point_of(l);
        let (x, y, modifiers, time) = self.modifiers_event_at(x, y);
        if message == wm::WM_MOUSEMOVE {
            if !self.tracking_leave.get() {
                // (the mouse come over the window)
                self.tracking_leave.set(hwnd.track_mouse_leave());
                // A panel with `focus_on_hover`: the keyboard's as the mouse comes (the foreground window).
                if self.panel.get().is_some_and(|p| p.focus_on_hover) && !hwnd.is_foreground() {
                    hwnd.set_foreground();
                }
            }
            // (A drag within the app taken out of the window by this move: the loop steps before the next message.)
            let (width, height) = self.size.get();
            if self.buttons.get() > 0
                && (x < 0.0 || y < 0.0 || x >= width as f32 || y >= height as f32)
                && let Some(shared) = self.shared.upgrade()
                && shared.in_app_drag.get()
            {
                shared.step_first.set(true);
            }
            self.push(Event::MouseMove { x, y, modifiers, time });
            return 0;
        }
        let down = matches!(message, wm::WM_LBUTTONDOWN | wm::WM_RBUTTONDOWN | wm::WM_MBUTTONDOWN | wm::WM_XBUTTONDOWN);
        let button = match message {
            wm::WM_LBUTTONDOWN | wm::WM_LBUTTONUP => MouseButton::Left,
            wm::WM_RBUTTONDOWN | wm::WM_RBUTTONUP => MouseButton::Right,
            wm::WM_MBUTTONDOWN | wm::WM_MBUTTONUP => MouseButton::Middle,
            // (XBUTTON1 in the high word: back; XBUTTON2: forward)
            _ if (w >> 16) & 0xffff == 1 => MouseButton::Back,
            _ => MouseButton::Forward,
        };
        if down {
            self.press_cancelled.set(false);
        } else if self.buttons.get() == 0 && self.press_cancelled.get() {
            // (The release of a press another window took: called off already, nothing of the app's to end.)
            return if matches!(message, wm::WM_XBUTTONUP) { 1 } else { 0 };
        }
        let held = if down { self.buttons.get() + 1 } else { self.buttons.get().saturating_sub(1) };
        self.buttons.set(held);
        if down && held == 1 {
            hwnd.capture();
        }
        if !down && held == 0 {
            sys::release_capture();
            if let Some(shared) = self.shared.upgrade() {
                shared.in_app_drag.set(false);
            }
        }
        self.push(if down {
            Event::MouseDown { x, y, button, modifiers, time }
        } else {
            Event::MouseUp { x, y, button, modifiers, time }
        });
        // (X buttons answer TRUE: Windows then sends no WM_APPCOMMAND of them.)
        if matches!(message, wm::WM_XBUTTONDOWN | wm::WM_XBUTTONUP) { 1 } else { 0 }
    }

    /// A key message: its key (scan code and extended bit: left and right, the keypad's
    /// Enter), the character it types, the modifiers; the left Ctrl Windows makes up for AltGr left out. Alt+F4
    /// and Alt+Space are Windows' (closing, the window's menu); the other Alt keys and F10 aren't (they would open
    /// a menu the window hasn't): answered.
    fn key(&self, hwnd: Hwnd, message: u32, w: usize, l: isize) -> Option<isize> {
        let vk = w as u16;
        let (scan, extended, _) = keyboard::key_parts(l);
        let down = matches!(message, wm::WM_KEYDOWN | wm::WM_SYSKEYDOWN);
        let system = matches!(message, wm::WM_SYSKEYDOWN | wm::WM_SYSKEYUP);
        let answer = if message == wm::WM_SYSKEYDOWN && (vk == VK_F4 || vk == VK_SPACE) { None } else { Some(0) };
        // (With Windows' menu bar, Alt, F10 and the menus' mnemonics are its: Windows' own handling.)
        let answer = if system && self.menu.borrow().is_none() { answer } else { None };
        // (An input method's key: its own, VK_PROCESSKEY.)
        if down {
            self.ime.key(vk);
        }
        if vk == input_method::VK_PROCESSKEY {
            return answer;
        }
        // (AltGr: the left Ctrl Windows sends first, at the right Alt's time.)
        if vk == VK_CONTROL && !extended {
            let time = sys::message_time();
            let next = sys::peek_next(hwnd, wm::WM_KEYFIRST, wm::WM_KEYLAST);
            if let Some((m, nw, nl, t)) = next
                && t == time
                && nw as u16 == VK_MENU
                && keyboard::key_parts(nl).1
                && (matches!(m, wm::WM_KEYDOWN | wm::WM_SYSKEYDOWN) == down)
            {
                return answer;
            }
        }
        let key = keyboard::key_of(vk, scan, extended, || keyboard::unshifted_character(vk, scan));
        let code_point = keyboard::code_point(vk, scan);
        let (modifiers, time) = (keyboard::modifiers(), now());
        self.push(if down {
            Event::KeyDown { key, code_point, modifiers, time, from_soft_keyboard: false }
        } else {
            Event::KeyUp { key, code_point, modifiers, time, from_soft_keyboard: false }
        });
        answer
    }

    /// Its icons made from its picture at its DPI (a small one, SM_CXSMICON; a big one, SM_CXICON) and shown; the
    /// program's where it has none.
    fn show_icons(&self, hwnd: Hwnd) {
        let dpi = hwnd.dpi();
        let made = self.icon.borrow().as_ref().and_then(|picture| {
            let icon = |metric| {
                let size = sys::system_metric_for_dpi(metric, dpi);
                let fitted = crate::app::fit_image(std::slice::from_ref(picture), size)?;
                Icon::from_rgba(fitted.width, fitted.height, &fitted.rgba)
            };
            Some((icon(wm::SM_CXSMICON)?, icon(wm::SM_CXICON)?))
        });
        hwnd.set_icons(made.as_ref().map(|m| &m.0), made.as_ref().map(|m| &m.1));
        *self.icons.borrow_mut() = made; // (those before destroyed once the window shows these)
    }

    #[cfg(feature = "picture-in-picture")]
    /// (stage 19) The window as the activity's picture-in-picture: no frame (resized by its inner edges), above the
    /// other windows, out of the taskbar and Alt+Tab (a tool window), at `pip`'s place and size (its client area),
    /// its aspect ratio kept as the user resizes it (WM_SIZING); `None`: back as it was (its styles, rectangle,
    /// frame; maximized again if it was).
    fn set_picture_in_picture(&self, hwnd: Hwnd, pip: Option<&crate::app::PipWindow>) {
        let flags = wm::SWP_NOACTIVATE | wm::SWP_FRAMECHANGED;
        let Some(pip) = pip else {
            let Some(saved) = self.pip.take() else { return };
            self.frame.set(saved.frame);
            // (hidden while its styles change: the taskbar button back as the tool window style goes)
            hwnd.show(wm::SW_HIDE);
            hwnd.set_styles(wm::WINDOW_STYLE(saved.style), wm::WINDOW_EX_STYLE(saved.ex_style));
            hwnd.set_topmost(saved.ex_style & wm::WS_EX_TOPMOST.0 != 0, wm::SWP_NOMOVE | wm::SWP_NOSIZE | flags);
            let r = saved.rect;
            hwnd.set_pos(None, r.left, r.top, r.width(), r.height(), wm::SWP_NOZORDER | flags);
            hwnd.show(if saved.maximized { wm::SW_SHOWMAXIMIZED } else { wm::SW_SHOWNORMAL });
            self.placement.set(if saved.maximized { WindowPlacement::Maximized } else { WindowPlacement::Floating });
            self.push(Event::MetricsChanged);
            return;
        };
        let aspect = pip.aspect.filter(|(n, d)| *n > 0 && *d > 0);
        if let Some(mut saved) = self.pip.get() {
            saved.aspect = aspect;
            self.pip.set(Some(saved));
        } else {
            self.set_fullscreen(hwnd, false);
            self.let_through(hwnd, false);
            let maximized = hwnd.is_maximized();
            if maximized || hwnd.is_minimized() {
                hwnd.show(wm::SW_RESTORE);
            }
            self.pip.set(Some(WinPip {
                style: hwnd.style().0 & !(wm::WS_VISIBLE.0 | wm::WS_MINIMIZE.0 | wm::WS_MAXIMIZE.0),
                ex_style: hwnd.ex_style().0,
                rect: hwnd.window_rect(),
                frame: self.frame.get(),
                maximized,
                aspect,
            }));
            self.frame.set(Frame::None);
            let layered = hwnd.ex_style() & (wm::WS_EX_LAYERED | wm::WS_EX_NOREDIRECTIONBITMAP);
            hwnd.show(wm::SW_HIDE);
            hwnd.set_styles(
                wm::WS_POPUP | wm::WS_THICKFRAME | wm::WS_SYSMENU,
                wm::WS_EX_TOOLWINDOW | wm::WS_EX_TOPMOST | layered,
            );
            self.placement.set(WindowPlacement::Floating);
        }
        let r = hwnd.window_rect();
        let (x, y) = pip.position.unwrap_or((r.left, r.top));
        hwnd.set_topmost(true, flags);
        hwnd.set_pos(None, x, y, pip.width.max(1), pip.height.max(1), flags);
        hwnd.show(wm::SW_SHOWNOACTIVATE);
        self.push(Event::MetricsChanged);
    }

    /// Whether the window is the activity's picture-in-picture (never without kompoz-pip).
    fn in_pip(&self) -> bool {
        #[cfg(feature = "picture-in-picture")]
        return self.pip.get().is_some();
        #[cfg(not(feature = "picture-in-picture"))]
        false
    }

    /// Full screen (the monitor's whole rectangle, no frame) or back to how it was.
    fn set_fullscreen(&self, hwnd: Hwnd, on: bool) {
        let flags = wm::SWP_NOZORDER | wm::SWP_NOACTIVATE | wm::SWP_FRAMECHANGED;
        if on {
            if self.windowed.get().is_some() {
                return;
            }
            // (its styles kept to go back to: not the pointer's pass-through's, which follows the cursor)
            self.let_through(hwnd, false);
            if hwnd.is_maximized() {
                hwnd.show(wm::SW_RESTORE);
            }
            let (style, ex_style) = (hwnd.style(), hwnd.ex_style());
            self.windowed.set(Some((style.0, ex_style.0, hwnd.window_rect())));
            let Some(monitor) = hwnd.monitor() else { return };
            let r = monitor.rect;
            hwnd.set_styles((style & !(wm::WS_OVERLAPPEDWINDOW | wm::WS_POPUP)) | wm::WS_POPUP, ex_style);
            hwnd.set_pos(None, r.left, r.top, r.width(), r.height(), flags);
            self.placement.set(WindowPlacement::Fullscreen);
        } else if let Some((style, ex_style, r)) = self.windowed.take() {
            hwnd.set_styles(wm::WINDOW_STYLE(style), wm::WINDOW_EX_STYLE(ex_style));
            hwnd.set_pos(None, r.left, r.top, r.width(), r.height(), flags);
            self.placement.set(WindowPlacement::Floating);
        }
        self.push(Event::MetricsChanged);
    }
}

/// Code points `start` and `end` of field `id`'s text as typed (what UI Automation's ranges are in) as its bytes
/// (what its SetSelection action takes).
fn typed_bytes(host: &KompozHost, id: u64, start: usize, end: usize) -> (i32, i32) {
    let typed = host
        .semantics_owner()
        .find(id, true)
        .and_then(|n| {
            let config = n.config();
            config.get(SemanticsProperties::InputText).or_else(|| config.get(SemanticsProperties::EditableText))
        })
        .map(|t| t.text().to_string())
        .unwrap_or_default();
    let byte = |at: usize| typed.char_indices().nth(at).map_or(typed.len(), |(i, _)| i) as i32;
    (byte(start), byte(end))
}

/// A mouse message's position (signed: outside the window while captured).
fn point_of(l: isize) -> (i32, i32) {
    ((l & 0xffff) as u16 as i16 as i32, ((l >> 16) & 0xffff) as u16 as i16 as i32)
}

impl WindowHandler for WindowState {
    /// A window message: its answer, or none for Windows' own handling.
    fn message(&self, hwnd: Hwnd, m: &WindowMessage) -> Option<isize> {
        let shared = self.shared.upgrade()?;
        let (message, w, l) = (m.id(), m.w(), m.l());
        if (wm::WM_IME_SETCONTEXT..=wm::WM_IME_KEYUP).contains(&message)
            || matches!(message, wm::WM_IME_STARTCOMPOSITION | wm::WM_IME_ENDCOMPOSITION | wm::WM_IME_COMPOSITION)
        {
            if message == wm::WM_IME_CHAR {
                // (An input method's character: left out where its result was committed already.)
                if !self.ime.typed_by_result(w as u16)
                    && let Some(text) = self.characters.borrow_mut().unit(w as u16)
                {
                    self.push(Event::Text(text));
                }
                return Some(0);
            }
            if let Some(answer) = self.ime.message(hwnd, m) {
                return Some(answer);
            }
            return None;
        }
        // (A window full screen is a plain popup: Windows' own handling of its frame.)
        let framed = self.windowed.get().is_none() && (self.frame.get() != Frame::System || self.popup());
        match message {
            wm::WM_CLOSE => {
                self.push(Event::CloseRequest);
                Some(0)
            }
            // The client area: a popup's the whole window; KompozR's own frame's the window less the system's borders
            // on the sides and at the bottom (Windows' own handling's), up to its top.
            wm::WM_NCCALCSIZE if framed => {
                if self.popup() {
                    return Some(0);
                }
                let window = m.calc_rect()?;
                hwnd.default_procedure(message, w, l);
                let computed = m.calc_rect()?;
                let r = frame::own_client_rect(
                    [window.left, window.top, window.right, window.bottom],
                    [computed.left, computed.top, computed.right, computed.bottom],
                    hwnd.is_maximized(),
                );
                m.set_calc_rect(sys::Rect { left: r[0], top: r[1], right: r[2], bottom: r[3] });
                Some(0)
            }
            // (stage 20) A transparent window shown through DirectComposition: the pointer let through where its last
            // frame paints nothing, as a layered window's fully transparent pixels let it through (Windows hit-tests
            // those, not DirectComposition's content); its frame's answer where it paints.
            wm::WM_NCHITTEST if self.transparency.get() == Transparency::Composed => {
                // (A decorated window's frame first, the system's: its caption, buttons and borders Windows' answers,
                // never let through.)
                if self.frame.get() == Frame::System && !self.popup() && self.windowed.get().is_none() {
                    let system = hwnd.default_procedure(message, w, l);
                    if system != frame::HTCLIENT {
                        self.let_through(hwnd, false);
                        return Some(system);
                    }
                }
                let (sx, sy) = point_of(l);
                let (x, y) = hwnd.screen_to_client(sx, sy);
                if frame::lets_through(true, self.paints_at(x, y), self.buttons.get() != 0) {
                    self.let_through(hwnd, true);
                    return Some(frame::HTTRANSPARENT);
                }
                self.let_through(hwnd, false);
                framed.then(|| self.hit(hwnd, x, y))
            }
            wm::WM_NCHITTEST if framed => {
                // (The system's borders around KompozR's own frame first: Windows' answer for them.)
                if !self.popup() {
                    let system = hwnd.default_procedure(message, w, l);
                    if system != frame::HTCLIENT {
                        return Some(system);
                    }
                }
                let (sx, sy) = point_of(l);
                let (x, y) = hwnd.screen_to_client(sx, sy);
                Some(self.hit(hwnd, x, y))
            }
            // KompozR's caption's buttons: their mouse messages the app's (not Windows' old buttons' tracking); the
            // pointer over the caption followed (the buttons' hover ends), its presses Windows' (a drag moves the
            // window, a double click maximizes it, the secondary button shows the system menu).
            wm::WM_NCMOUSEMOVE if framed && (self.frame.get() == Frame::Own || frame::is_button(w as isize)) => {
                self.caption_mouse(hwnd, message, l);
                frame::is_button(w as isize).then_some(0)
            }
            wm::WM_NCLBUTTONDOWN | wm::WM_NCLBUTTONDBLCLK | wm::WM_NCLBUTTONUP
                if framed && frame::is_button(w as isize) =>
            {
                self.caption_mouse(hwnd, message, l);
                Some(0)
            }
            WM_NCMOUSELEAVE => {
                if self.tracking_nc_leave.replace(false) {
                    self.push(Event::PointerLeft);
                }
                None
            }
            // (No non-client area of the system's to paint again as the window is activated or not.)
            wm::WM_NCACTIVATE if framed => Some(hwnd.default_procedure(message, w, -1)),
            WM_SYSTEM_MENU => {
                let (x, y) = point_of(l);
                let maximizable = self.resizable.get() && self.maximizable.get();
                hwnd.show_system_menu(x, y, self.resizable.get(), self.minimizable.get(), maximizable);
                Some(0)
            }
            WM_CONTEXT_MENU => {
                self.show_context_menu(hwnd);
                Some(0)
            }
            // The shell's word to an appbar: the taskbar's or another appbar's place changed (ABN_POSCHANGED), a full
            // screen app came or went (ABN_FULLSCREENAPP, lParam whether one is up, on any monitor): a `Top` layer
            // goes right behind the full-screen window where it is on the layer's monitor (the foreground one), as
            // Wayland's top layer and the taskbar do — still above the ordinary windows —, and is topmost again after.
            WM_APPBAR => {
                const ABN_POSCHANGED: usize = ::windows::Win32::UI::Shell::ABN_POSCHANGED as usize;
                const ABN_FULLSCREENAPP: usize = ::windows::Win32::UI::Shell::ABN_FULLSCREENAPP as usize;
                if w == ABN_POSCHANGED {
                    self.place_layer(hwnd);
                } else if w == ABN_FULLSCREENAPP && self.layer.get().is_some_and(|l| l.level == LayerLevel::Top) {
                    let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOACTIVATE;
                    if l == 0 {
                        hwnd.set_topmost(true, flags);
                    } else {
                        let foreground = Hwnd::foreground().map(|f| (f.value(), f.monitor_handle()));
                        let layer = (hwnd.value(), hwnd.monitor_handle());
                        if let Some(after) = layer::behind_full_screen(layer, foreground) {
                            // (not topmost, then just below the full-screen window: above the ordinary ones)
                            hwnd.set_topmost(false, flags);
                            hwnd.set_pos(Some(after), 0, 0, 0, 0, flags);
                        }
                    }
                }
                Some(0)
            }
            // (stage 21) An appbar destroyed by other means than its closing (which removes it first): its room given
            // back to the other windows.
            wm::WM_DESTROY if self.appbar.get().is_some() => {
                self.appbar.set(None);
                layer::remove(hwnd);
                None
            }
            // The work area changed (an appbar came or went), or the screen's resolution: a layer is placed again.
            wm::WM_SETTINGCHANGE if self.layer.get().is_some() && w == SPI_SETWORKAREA => {
                self.place_layer(hwnd);
                None
            }
            // A layer at the bottom stays there: a click that activates it would raise it above the other windows.
            wm::WM_WINDOWPOSCHANGING
                if self.layer.get().is_some_and(|l| matches!(l.level, LayerLevel::Background | LayerLevel::Bottom)) =>
            {
                m.keep_at_bottom();
                None
            }
            // A menu bar's item clicked, or its shortcut typed (lParam 0: a menu's or an accelerator's command).
            wm::WM_COMMAND if l == 0 => {
                let path =
                    self.menu.borrow().as_ref().and_then(|(_, model)| model.path_of(w as u16).map(<[_]>::to_vec));
                let path = path?;
                self.push(Event::MenuBarItem { window: self.id, path });
                Some(0)
            }
            // UI Automation asks for the window's root (the first time: its tree is to be published).
            wm::WM_GETOBJECT => {
                let (answer, first) = self.uia()?.answer(hwnd, w, l)?;
                if first {
                    self.push(Event::AccessibilityRequest);
                }
                Some(answer)
            }
            wm::WM_SIZE => {
                const SIZE_RESTORED: usize = 0;
                const SIZE_MINIMIZED: usize = 1;
                const SIZE_MAXIMIZED: usize = 2;
                match w {
                    SIZE_MINIMIZED => {
                        if !self.minimized.replace(true) {
                            self.push(Event::Minimized);
                        }
                        return Some(0);
                    }
                    SIZE_MAXIMIZED | SIZE_RESTORED => {
                        let was_minimized = self.minimized.replace(false);
                        let placement = if w == SIZE_MAXIMIZED {
                            WindowPlacement::Maximized
                        } else if self.windowed.get().is_some() {
                            WindowPlacement::Fullscreen
                        } else {
                            WindowPlacement::Floating
                        };
                        let before = self.placement.replace(placement);
                        if before != placement && self.frame.get() == Frame::Own {
                            self.push(Event::MetricsChanged); // (the title bar's Maximize is Restore, or back)
                        }
                        if placement == WindowPlacement::Maximized && before != placement {
                            self.push(Event::Maximized);
                        } else if was_minimized || (before == WindowPlacement::Maximized && placement != before) {
                            self.push(Event::Restored);
                        }
                    }
                    _ => {}
                }
                if self.client_size(hwnd) {
                    self.push(Event::Resized);
                }
                if self.modal.get() {
                    shared.step(StepKind::Frame); // (drawn as it is resized)
                }
                Some(0)
            }
            wm::WM_ENTERSIZEMOVE | wm::WM_ENTERMENULOOP => {
                self.modal.set(true);
                hwnd.set_timer(MODAL_TIMER, MODAL_TIMER_MS);
                Some(0)
            }
            wm::WM_EXITSIZEMOVE | wm::WM_EXITMENULOOP => {
                self.modal.set(false);
                hwnd.kill_timer(MODAL_TIMER);
                Some(0)
            }
            wm::WM_TIMER if w == MODAL_TIMER => {
                shared.step(StepKind::Frame);
                Some(0)
            }
            wm::WM_TIMER if w == THROUGH_TIMER => {
                self.follow_cursor(hwnd);
                Some(0)
            }
            wm::WM_PAINT => {
                hwnd.validate(); // (KompozR draws it)
                self.push(Event::Exposed);
                Some(0)
            }
            wm::WM_ERASEBKGND => Some(1),
            #[cfg(feature = "picture-in-picture")]
            // (stage 19) Picture-in-picture resized by the user: its aspect ratio kept.
            wm::WM_SIZING if self.pip.get().is_some_and(|p| p.aspect.is_some()) => {
                let (n, d) = self.pip.get().and_then(|p| p.aspect)?;
                let r = m.sizing_rect()?;
                let [left, top, right, bottom] = frame::sizing_with_aspect([r.left, r.top, r.right, r.bottom], w, n, d);
                m.set_sizing_rect(sys::Rect { left, top, right, bottom });
                Some(1)
            }
            wm::WM_GETMINMAXINFO => {
                // (Its size the app's to choose, larger than the screen too, as Compose Desktop's windows can be: a
                // test's taller window on a small CI screen.)
                m.set_max_track_size(MAX_SIZE, MAX_SIZE);
                // (stage 19) The least size its content needs, its frame added (not full screen, nor
                // picture-in-picture: their sizes are their own).
                if let Some((w, h)) = self.min_size.get()
                    && self.windowed.get().is_none()
                    && !self.in_pip()
                {
                    let [l, t, r, b] = self.shadow_margin();
                    let (fw, fh) = self.outer_size(hwnd, w + l + r, h + t + b);
                    m.set_min_track_size(fw, fh);
                }
                // (A popup maximized over its monitor's work area, not over the taskbar too.)
                if self.popup()
                    && self.windowed.get().is_none()
                    && let Some(monitor) = hwnd.monitor()
                {
                    let (r, work) = (monitor.rect, monitor.work);
                    m.set_maximized_rect(work.left - r.left, work.top - r.top, work.width(), work.height());
                }
                Some(0)
            }
            wm::WM_DPICHANGED => {
                self.dpi.set(((w >> 16) & 0xffff) as u32);
                // (The rectangle Windows suggests for the new DPI: the same size in dp.)
                let Some(r) = m.suggested_rect() else { return Some(0) };
                hwnd.set_pos(None, r.left, r.top, r.width(), r.height(), wm::SWP_NOZORDER | wm::SWP_NOACTIVATE);
                self.show_icons(hwnd); // (at the sizes of the new DPI)
                self.place_layer(hwnd);
                self.push(Event::MetricsChanged);
                Some(0)
            }
            wm::WM_WINDOWPOSCHANGED | wm::WM_DISPLAYCHANGE => {
                if message == wm::WM_DISPLAYCHANGE {
                    self.place_layer(hwnd); // (a layer follows the screen's new resolution)
                } else if self.appbar.get().is_some() {
                    layer::moved(hwnd); // (stage 21: an appbar's place or z-order told the shell, as it asks)
                }
                self.refresh_rate_changed(hwnd);
                // (Moved — by the user, by another app, by Windows —: its core told, its state follows at its step.)
                let at = (!hwnd.is_minimized()).then(|| {
                    let r = hwnd.window_rect();
                    (r.left, r.top)
                });
                if at.is_some() && self.position.replace(at) != at {
                    self.push(Event::Wake);
                }
                None
            }
            // The keyboard's focus: the app's while the window or one of its child windows has it (a WebView's page
            // takes it into WebView2's own input window): moving between them is no change to the app. A child's
            // focus ends unseen by the window as another window is activated (the app told then), and is given back
            // to that child as the window is activated again (Windows' own handling would give it to the window).
            wm::WM_SETFOCUS => {
                self.focus_child.set(Hwnd::NONE);
                self.tell_focused(true);
                None
            }
            wm::WM_KILLFOCUS => {
                let to = Hwnd::of_value(w);
                if hwnd.is_parent_of(to) {
                    self.focus_child.set(to);
                } else {
                    self.focus_child.set(Hwnd::NONE);
                    self.tell_focused(false);
                }
                None
            }
            wm::WM_ACTIVATE => {
                const WA_INACTIVE: usize = 0;
                if self.appbar.get().is_some() {
                    layer::activated(hwnd); // (stage 21: an appbar's activation told the shell, as it asks)
                }
                let child = self.focus_child.get();
                if w & 0xffff == WA_INACTIVE {
                    // (the child kept: where the focus goes back to)
                    if !child.is_none() {
                        self.tell_focused(false);
                    }
                    return None;
                }
                let minimized = (w >> 16) & 0xffff != 0;
                if !minimized && hwnd.is_parent_of(child) {
                    child.take_focus();
                    self.tell_focused(true);
                    return Some(0);
                }
                self.focus_child.set(Hwnd::NONE);
                None
            }
            wm::WM_SETCURSOR => {
                const HTCLIENT: isize = 1;
                if l & 0xffff != HTCLIENT {
                    return None;
                }
                // (A pen's hover icon while one is near, unless the mouse moved: what it sets the cursor for.)
                let by = ((l >> 16) & 0xffff) as u32;
                let icon = if self.pointer.pen_near() && !(wm::WM_MOUSEFIRST..=wm::WM_MOUSELAST).contains(&by) {
                    self.stylus_icon.get().unwrap_or(self.cursor.get())
                } else {
                    self.cursor.get()
                };
                if let Some(c) = shared.cursor(icon) {
                    c.show();
                }
                Some(1)
            }
            // Pens and fingers; a touchpad's contacts to DirectManipulation.
            wm::WM_POINTERDOWN
            | wm::WM_POINTERUPDATE
            | wm::WM_POINTERUP
            | wm::WM_POINTERENTER
            | wm::WM_POINTERLEAVE
            | wm::WM_POINTERCAPTURECHANGED => {
                let events = self.pointer.message(hwnd, message, w)?;
                let pen = events.iter().any(|e| matches!(e, Event::Stylus { .. }));
                for e in events {
                    self.push(e);
                }
                if pen
                    && let Some(icon) = self.stylus_icon.get()
                    && let Some(c) = shared.cursor(icon)
                {
                    c.show();
                }
                Some(0)
            }
            // (A pen's or a finger's touch activates the window as a click does, unless it isn't to take the focus.)
            wm::WM_POINTERACTIVATE => {
                let no_activate = hwnd.ex_style().0 & wm::WS_EX_NOACTIVATE.0 != 0;
                if !no_activate {
                    self.foreground_taken(hwnd);
                }
                Some(if no_activate { wm::PA_NOACTIVATE } else { wm::PA_ACTIVATE } as isize)
            }
            // (stage 21) The mouse's click: the same, said outright (a None layer never activated, whatever
            // DefWindowProc would answer); a layer that takes the keyboard keeps whose foreground it takes.
            wm::WM_MOUSEACTIVATE => {
                if hwnd.ex_style().0 & wm::WS_EX_NOACTIVATE.0 != 0 {
                    return Some(wm::MA_NOACTIVATE as isize);
                }
                self.foreground_taken(hwnd);
                None
            }
            wm::DM_POINTERHITTEST => {
                let taken = self.manipulation.borrow().as_ref().is_some_and(|m| m.hit_test((w & 0xffff) as u32, now()));
                taken.then_some(0)
            }
            wm::WM_MOUSEMOVE
            | wm::WM_LBUTTONDOWN
            | wm::WM_LBUTTONUP
            | wm::WM_RBUTTONDOWN
            | wm::WM_RBUTTONUP
            | wm::WM_MBUTTONDOWN
            | wm::WM_MBUTTONUP
            | wm::WM_XBUTTONDOWN
            | wm::WM_XBUTTONUP => Some(self.mouse(hwnd, message, w, l)),
            WM_MOUSELEAVE => {
                self.tracking_leave.set(false);
                self.push(Event::PointerLeft);
                Some(0)
            }
            wm::WM_CAPTURECHANGED => {
                self.capture_changed(&shared, hwnd, l);
                None
            }
            wm::WM_MOUSEWHEEL | wm::WM_MOUSEHWHEEL => {
                // (A notch is 120, a precision touchpad's less; up and right positive. The position is the
                // screen's.)
                let (sx, sy) = point_of(l);
                let (x, y) = hwnd.screen_to_client(sx, sy);
                let notches = ((w >> 16) & 0xffff) as u16 as i16 as f32 / 120.0;
                let (dx, dy) = if message == wm::WM_MOUSEWHEEL { (0.0, notches) } else { (notches, 0.0) };
                let (x, y, modifiers, time) = self.modifiers_event_at(x, y);
                self.push(Event::Wheel { x, y, dx, dy, modifiers, time });
                Some(0)
            }
            wm::WM_KEYDOWN | wm::WM_SYSKEYDOWN | wm::WM_KEYUP | wm::WM_SYSKEYUP => self.key(hwnd, message, w, l),
            // (Alt+key's characters: Windows' menu mnemonics, which the window has none of; Alt+Space its menu.)
            wm::WM_SYSCHAR => {
                if w as u16 == VK_SPACE || self.menu.borrow().is_some() {
                    None
                } else {
                    Some(0)
                }
            }
            // A character typed (an input method's too, a dead key's with the next), in UTF-16 halves.
            wm::WM_CHAR => {
                if self.ime.typed_by_result(w as u16) {
                    return Some(0);
                }
                if let Some(text) = self.characters.borrow_mut().unit(w as u16) {
                    self.push(Event::Text(text));
                }
                Some(0)
            }
            _ => None,
        }
    }
}

/// A window's side of its drop target: its handle, its core stepped as a drag's source asks, the app's own drag.
struct WindowDrops {
    state: Weak<WindowState>,
    shared: Weak<Shared>,
}

impl ole::DropSite for WindowDrops {
    fn hwnd(&self) -> Hwnd {
        self.state.upgrade().map_or(Hwnd::NONE, |s| s.hwnd.get())
    }

    /// The events pushed, then the app stepped at once (as a modal loop's timer steps it: nothing while a step runs).
    fn deliver(&self, events: Vec<Event>) {
        let (Some(state), Some(shared)) = (self.state.upgrade(), self.shared.upgrade()) else { return };
        for e in events {
            state.push(e);
        }
        shared.step(StepKind::Frame);
    }

    fn own_drag(&self) -> Option<OwnDrag> {
        let (state, shared) = (self.state.upgrade()?, self.shared.upgrade()?);
        let outgoing = shared.outgoing.borrow();
        outgoing.as_ref().filter(|(id, _)| *id == state.id).map(|(_, own)| own.clone())
    }
}

/// A window of the app's (the root core's, or a `Window`'s): its state, the platform it shares.
pub struct Win32Window {
    shared: Rc<Shared>,
    state: Rc<WindowState>,
    /// Settings a test gives its window (`KOMPOZ_DECORATIONS`), before the environment's: the lib's tests share it.
    #[cfg(test)]
    options: RefCell<Vec<(String, String)>>,
}

impl Win32Window {
    /// A handle on window `id` (opened by the core: `open_window`).
    pub fn new(shared: &Rc<Shared>, id: WindowId) -> Win32Window {
        let state = Rc::new(WindowState::new(shared, id));
        shared.windows.borrow_mut().push(state.clone());
        Win32Window {
            shared: shared.clone(),
            state,
            #[cfg(test)]
            options: RefCell::new(Vec::new()),
        }
    }

    fn hwnd(&self) -> Hwnd {
        self.state.hwnd.get()
    }

    /// Its frame's styles as its state is now (`styles`), its frame drawn again; KompozR's own title bar told.
    fn restyle(&mut self) {
        let hwnd = self.hwnd();
        if hwnd.is_none() || self.state.windowed.get().is_some() {
            return;
        }
        let (style, _) = self.state.styles();
        let keep = hwnd.style() & (wm::WS_VISIBLE | wm::WS_MINIMIZE | wm::WS_MAXIMIZE);
        hwnd.set_styles(style | keep, hwnd.ex_style());
        let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE | wm::SWP_FRAMECHANGED;
        hwnd.set_pos(None, 0, 0, 0, 0, flags);
        if self.state.frame.get() == Frame::Own {
            self.state.push(Event::MetricsChanged); // (the title bar's Minimize and Maximize there or not)
        }
    }

    /// Its window's handle (tests).
    #[cfg(test)]
    pub(super) fn handle(&self) -> Hwnd {
        self.state.hwnd.get()
    }

    /// Its input method (tests).
    #[cfg(test)]
    pub(super) fn input_method(&self) -> Rc<InputMethod> {
        self.state.ime.clone()
    }

    /// Its pens and fingers (tests: their reports' source).
    #[cfg(test)]
    pub(super) fn pointer_input(&self) -> &PointerInput {
        &self.state.pointer
    }

    /// px per dp: `KOMPOZ_SCALE`, else the window's DPI / 96.
    fn scale(&self) -> f64 {
        self.state.scale()
    }

    /// Its menu bar (tests): the menu Windows shows, its commands.
    #[cfg(test)]
    pub(super) fn with_menu<R>(&self, f: impl FnOnce(Option<&(Menu, MenuModel)>) -> R) -> R {
        f(self.state.menu.borrow().as_ref())
    }
}

impl Drop for Win32Window {
    fn drop(&mut self) {
        self.close_window();
        self.shared.windows.borrow_mut().retain(|w| !Rc::ptr_eq(w, &self.state));
        self.shared.keep_display_on();
    }
}

/// The callbacks the Windows platform gives a window's host: waking the loop, the cursor, the
/// clipboard, links.
struct Win32Callbacks {
    shared: Rc<Shared>,
    state: Rc<WindowState>,
    waker: Waker,
}

impl PlatformCallbacks for Win32Callbacks {
    fn waker(&self) -> Option<Arc<dyn Fn() + Send + Sync>> {
        Some(self.waker.as_fn())
    }

    /// (stage 20) The app's night mode: the window's frame (DWM's dark mode, the caption's colors) and the app's
    /// popup menus with it (`dwm_frame`; KompozR's own title bar draws with the host's theme).
    fn night_mode_changed(&self, _mode: kompoz_ui::night_mode::NightMode) {
        let hwnd = self.state.hwnd.get();
        if !hwnd.is_none() {
            self.state.dwm_frame(hwnd, &self.shared.desktop);
        }
    }

    /// (stage 17 V7) A DirectComposition visual under the content, the window shown through DirectComposition while
    /// it has one ([`super::native_layer`]; a transparent window's is so whole); none for a layered window.
    fn native_layer(&self) -> Option<Rc<dyn kompoz_ui::platform::NativeLayer>> {
        let hwnd = self.state.hwnd.get();
        if hwnd.is_none() || self.state.layered() {
            return None;
        }
        let hwnd = ::windows::Win32::Foundation::HWND(hwnd.value() as *mut std::ffi::c_void);
        Some(Rc::new(self.state.composition.layer(hwnd)?))
    }

    /// The window's HWND (a WebView's WebView2 controller is laid over it), while it is made.
    fn native_window(&self) -> Option<kompoz_ui::platform::NativeWindow> {
        let hwnd = self.state.hwnd.get();
        (!hwnd.is_none()).then(|| kompoz_ui::platform::NativeWindow::Win32 { hwnd: hwnd.value() })
    }

    /// The window's input method given the focused field (IMM32's context, TSF's document), or taken from it.
    fn text_input(&self, active: bool, area: Rect, state: &TextEditState, options: &ImeOptions) {
        self.state.ime.text_input(active, area, state, options);
    }

    fn text_input_changed(&self, state: &TextEditState) {
        self.state.ime.text_input_changed(state);
    }

    fn update_text_layout_result(&self, layout: &kompoz_ui::platform_text_layout::PlatformTextLayout) {
        self.state.ime.update_text_layout_result(layout);
    }

    /// Shown at once where the mouse is over the window, else as it comes in (WM_SETCURSOR).
    fn cursor(&self, icon: PointerIcon) {
        self.state.cursor.set(icon);
        let hwnd = self.state.hwnd.get();
        if !hwnd.is_none()
            && hwnd.under_cursor()
            && let Some(c) = self.shared.cursor(icon)
        {
            c.show();
        }
    }

    /// Shown at once where a pen hovers over the window, else as it comes (WM_SETCURSOR, its reports).
    fn stylus_hover_icon(&self, icon: Option<PointerIcon>) {
        self.state.stylus_icon.set(icon);
        let hwnd = self.state.hwnd.get();
        if !hwnd.is_none()
            && self.state.pointer.pen_near()
            && hwnd.under_cursor()
            && let Some(c) = self.shared.cursor(icon.unwrap_or(self.state.cursor.get()))
        {
            c.show();
        }
    }

    fn get_clip_entry(&self) -> Option<ClipEntry> {
        self.shared.clipboard.entry(self.shared.helper.get())
    }

    fn set_clip_entry(&self, entry: Option<ClipEntry>) {
        self.shared.clipboard.set(self.shared.helper.get(), entry);
    }

    /// (stage 19) The helper among the clipboard's listeners or not (`AddClipboardFormatListener`: each change, the
    /// app's own too, a WM_CLIPBOARDUPDATE, in the background as well).
    fn watch_clipboard(&self, watching: bool) {
        let s = &self.shared;
        if s.watching_clipboard.get() == watching {
            return;
        }
        let helper = s.helper.get();
        if !helper.is_none() && helper.listen_to_clipboard(watching) {
            s.watching_clipboard.set(watching);
        } else if watching {
            log(&format!("kompoz: the clipboard's changes can't be followed ({})", sys::last_error()));
        }
    }

    fn clipboard_watch_support(&self) -> kompoz_ui::clipboard_watch::ClipboardWatchSupport {
        kompoz_ui::clipboard_watch::ClipboardWatchSupport::InBackground
    }

    /// A drag within the app began: its icon drawn now, off the UI thread where the renderer is on the render
    /// thread (read back as it comes), for OLE's drag image if it leaves the window — as Android draws a drag's shadow
    /// as it starts and the web its `setDragImage`'s — so that the drag out doesn't wait for the renderer between
    /// the move that leaves the window and DoDragDrop; and the moves are watched for the one that leaves it.
    fn in_app_drag_started(&self, drag: &PlatformDragAndDrop) {
        let s = &self.shared;
        if !s.ole.get() {
            return;
        }
        s.in_app_drag.set(true);
        let this = s.drag_icon_for.get() + 1;
        s.drag_icon_for.set(this);
        s.drag_icon.borrow_mut().take();
        let shared = Rc::downgrade(s);
        drag.render_icon_async(
            1.0,
            Box::new(move |icon| {
                if let Some(s) = shared.upgrade()
                    && s.drag_icon_for.get() == this
                {
                    *s.drag_icon.borrow_mut() = Some(icon);
                }
            }),
        );
    }

    /// The app's drag that left the window taken by OLE: queued, run once the step that asked is over
    /// (`Shared::run_drag`); not where OLE isn't there, the window is closed, the source allows no action, or a drag
    /// runs already.
    fn start_drag_and_drop(&self, drag: &PlatformDragAndDrop) -> bool {
        let s = &self.shared;
        if !s.ole.get()
            || self.state.hwnd.get().is_none()
            || drag.transfer_data.supported_actions.is_empty()
            || s.drag_request.borrow().is_some()
            || s.outgoing.borrow().is_some()
        {
            return false;
        }
        *s.drag_request.borrow_mut() = Some((self.state.clone(), drag.clone()));
        true
    }

    /// Opened by the shell.
    fn open_uri(&self, uri: &str) {
        if !sys::shell_open(uri) {
            log(&format!("kompoz: can't open {uri} ({})", sys::last_error()));
        }
    }
}

impl Platform for Win32Window {
    fn option(&self, name: &str) -> Option<String> {
        #[cfg(test)]
        if let Some((_, v)) = self.options.borrow().iter().find(|(n, _)| n == name) {
            return Some(v.clone());
        }
        kompoz_runtime::environment::var(name)
    }

    fn log(&self, message: &str) {
        log(message);
    }

    fn now(&self) -> i64 {
        now()
    }

    /// (stage 19) Vulkan and Direct3D 11, in the order measured best: Vulkan first where a GPU has a Vulkan driver,
    /// else Direct3D 11 (WARP before lavapipe).
    fn backends(&self) -> Vec<Backend> {
        kompoz_gpu::device::platform_auto_order()
    }

    /// The window: made at its place (Windows' own, or the one asked for: there first, so
    /// that its DPI is that monitor's), sized from dp at that DPI with its frame around, its caption in the system's
    /// theme, its refresh rate read; then shown as it is to be (maximized, full screen, minimized, without taking
    /// the focus).
    fn open_window(&mut self, spec: &WindowSpec, backend: Backend) -> Result<Surface, String> {
        if !matches!(backend, Backend::Vulkan | Backend::D3D11) {
            return Err(format!("no {} on Windows", backend.name()));
        }
        let state = &self.state;
        *state.title.borrow_mut() = spec.title.clone();
        let own = self.option("KOMPOZ_DECORATIONS").is_some_and(|v| v.trim() == "kompoz");
        // (A transparent window: shown through DirectComposition where it can be had, made for it — no redirection
        // surface, a style fixed as the window is made —, else layered.)
        state.transparency.set(match spec.transparent {
            false => Transparency::Opaque,
            true if super::native_layer::available() => Transparency::Composed,
            true => Transparency::Layered,
        });
        // (stage 20) A decorated transparent window opened with a backdrop keeps the system's frame, DWM's material
        // under its caption (shown through DirectComposition: a layered window has no backdrop); decided as the
        // window is made, its style with it.
        let backdrop = !spec.backdrop.is_none() && state.transparency.get() == Transparency::Composed;
        state.frame.set(Frame::of(
            spec.undecorated || spec.popup.is_some() || spec.layer.is_some(),
            spec.transparent,
            own,
            backdrop,
        ));
        // (nothing drawn in it yet, nothing let through: a window opened again starts afresh)
        state.drawn.borrow_mut().take();
        state.through.set(false);
        state.panel.set(spec.popup);
        state.layer.set(spec.layer_shown()); // (stage 21: no keyboard where it isn't focusable)
        state.appbar.set(None);
        state.foreground_before.set(None);
        state.resizable.set(spec.resizable);
        state.minimizable.set(spec.minimizable);
        state.maximizable.set(spec.maximizable);
        // (stage 20) KompozR's shadow in room round the window; a window opened with a backdrop has DWM's instead
        // (DWM's backdrop fills all of the window: none in the room)
        let composed = state.transparency.get() == Transparency::Composed;
        let dwm_shadow = composed && !spec.backdrop.is_none();
        state.shadow_dp.set(spec.shadow.as_ref().filter(|_| spec.undecorated && spec.transparent && !dwm_shadow).map(
            |s| {
                let (l, t, r, b) = kompoz_ui::window::window_shadow_insets(s);
                [l.0, t.0, r.0, b.0]
            },
        ));
        state.hit_areas.borrow_mut().clear();
        state.corner_radius.set(if spec.undecorated { spec.corner_radius.0.max(0.0) } else { 0.0 });
        state
            .scale_override
            .set(self.option("KOMPOZ_SCALE").and_then(|v| v.trim().parse::<f64>().ok()).filter(|&s| s > 0.0));
        let (style, mut ex_style) = state.styles();
        if !spec.focusable && spec.layer.is_none() {
            // (Not activated by a click, still on the taskbar: a window that isn't activated isn't there otherwise.)
            ex_style |= wm::WS_EX_NOACTIVATE | wm::WS_EX_APPWINDOW;
        }
        if spec.always_on_top {
            ex_style |= wm::WS_EX_TOPMOST;
        }
        let system_scale = self
            .option("KOMPOZ_SCALE")
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|&s| s > 0.0)
            .unwrap_or(sys::system_dpi() as f64 / 96.0);
        // (stage 20) The position is the window's own (its geometry, as `set_position` and `window_position` have
        // it): a floating window's room for its shadow is outside it, the HWND that much up and to the left.
        let px = |d: f32| (d as f64 * system_scale).round() as i32;
        let [room_left, room_top] = match state.shadow_dp.get() {
            Some([l, t, ..]) if spec.placement == WindowPlacement::Floating => [px(l), px(t)],
            _ => [0; 2],
        };
        let at = match (spec.popup.and_then(|p| p.anchor), spec.position) {
            // (a panel made at its anchor — the screen's pixels —, so that its DPI is that monitor's)
            (Some(anchor), _) => Placed { x: anchor.x, y: anchor.y, width: 100, height: 100 },
            // (a layer made in the primary monitor, where it is placed: its DPI that monitor's)
            _ if spec.layer.is_some() => {
                let work = sys::primary_monitor().map(|m| m.work).unwrap_or_default();
                Placed { x: work.left, y: work.top, width: 100, height: 100 }
            }
            (None, Some((x, y))) => Placed { x: px(x.0) - room_left, y: px(y.0) - room_top, width: 100, height: 100 },
            (None, None) => Placed { x: wm::CW_USEDEFAULT, y: wm::CW_USEDEFAULT, width: 100, height: 100 },
        };
        let mut hwnd = sys::create_window(super::window::CLASS, &spec.title, style, ex_style, at, state.clone())
            .ok_or_else(|| format!("the window couldn't be made ({})", sys::last_error()))?;
        state.hwnd.set(hwnd);
        if state.transparency.get() == Transparency::Composed
            && !state.composition.make_whole(::windows::Win32::Foundation::HWND(hwnd.value() as *mut std::ffi::c_void))
        {
            // (No DirectComposition target for it after all: made again layered.)
            log("kompoz: Windows: no DirectComposition target for the transparent window: it is layered");
            hwnd.destroy();
            state.transparency.set(Transparency::Layered);
            let (style, layered) = state.styles();
            let ex_style = (ex_style & !wm::WS_EX_NOREDIRECTIONBITMAP) | layered;
            hwnd = sys::create_window(super::window::CLASS, &spec.title, style, ex_style, at, state.clone())
                .ok_or_else(|| format!("the window couldn't be made ({})", sys::last_error()))?;
            state.hwnd.set(hwnd);
        }
        state.ime.attach(hwnd, input_method::mode());
        if UiaBridge::enabled() {
            *state.uia.borrow_mut() = Some(UiaBridge::new(hwnd, self.shared.waker().as_fn()));
            state.uia_dirty.set(true);
            state.uia_last.set(None);
        }
        if self.shared.ole.get() {
            // (drags from other apps, and the app's own back over it)
            let site = WindowDrops { state: Rc::downgrade(state), shared: Rc::downgrade(&self.shared) };
            ole::register(hwnd, DropTarget::create(Box::new(site), state.drop.clone(), self.shared.clipboard.formats));
        }
        state.pointer.attach(hwnd);
        if self.shared.ole.get() && manipulation::enabled() {
            // (COM is OLE's: DirectManipulation's objects live in the UI thread's apartment.)
            let weak = Rc::downgrade(state);
            let sink = Box::new(move |gesture| {
                let Some(state) = weak.upgrade() else { return };
                let hwnd = state.hwnd.get();
                // (About the mouse: a touchpad's gestures don't move it.)
                let (x, y) = sys::cursor_position().map_or((0, 0), |(x, y)| hwnd.screen_to_client(x, y));
                state.push(manipulation::event_of(gesture, x as f32, y as f32));
            });
            match Manipulation::new(hwnd, sink) {
                Ok(m) => *state.manipulation.borrow_mut() = Some(m),
                Err(why) => manipulation::unavailable(&why),
            }
        }
        state.dpi.set(hwnd.dpi());
        state.show_menus(hwnd);
        let scale = self.scale();
        let [ml, mt, mr, mb] = state.shadow_margin();
        let width = ((spec.width.0 as f64 * scale).round() as i32).max(1) + ml + mr;
        let height = ((spec.height.0 as f64 * scale).round() as i32).max(1) + mt + mb;
        let (fw, fh) = state.outer_size(hwnd, width, height);
        // (SWP_FRAMECHANGED: the client area as the frame has it, WM_NCCALCSIZE asked again.)
        let flags = wm::SWP_NOMOVE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE | wm::SWP_FRAMECHANGED;
        hwnd.set_pos(None, 0, 0, fw, fh, flags);
        state.place_panel(hwnd);
        if let Some(layer) = spec.layer {
            // (an appbar where it reserves its edge: the shell then keeps the other windows out of its room)
            if layer.reserve_space && layer::appbar_edge(layer.anchor).is_some() && layer::register(hwnd, WM_APPBAR) {
                state.appbar.set(Some(sys::Rect::default()));
            }
            state.place_layer(hwnd);
        }
        state.client_size(hwnd);
        state.backdrop.set(spec.backdrop);
        state.backdrop_shown.set(false);
        state.dwm_frame(hwnd, &self.shared.desktop);
        state.refresh_rate.set(hwnd.monitor().and_then(|m| m.refresh_rate()).unwrap_or(60.0));
        state.show_icons(hwnd);
        let show = match (spec.minimized, spec.placement) {
            (true, _) => wm::SW_SHOWMINNOACTIVE,
            (false, WindowPlacement::Maximized) => wm::SW_SHOWMAXIMIZED,
            _ if !spec.focusable => wm::SW_SHOWNOACTIVATE,
            // (A layer takes the keyboard as it is clicked, not as it appears; `Exclusive` at once.)
            _ if spec.layer_shown().is_some_and(|l| l.keyboard != LayerKeyboard::Exclusive) => wm::SW_SHOWNOACTIVATE,
            _ => wm::SW_SHOWNORMAL,
        };
        hwnd.show(show);
        state.layer_to_bottom(hwnd);
        if spec.placement == WindowPlacement::Fullscreen {
            state.set_fullscreen(hwnd, true);
        }
        if spec.popup.is_some() && spec.focusable {
            hwnd.set_foreground(); // (the keyboard's: it closes as it loses it)
        }
        if spec.layer_shown().is_some_and(|l| l.keyboard == LayerKeyboard::Exclusive) {
            state.foreground_taken(hwnd);
            hwnd.set_foreground(); // (the keyboard's from the start)
        }
        state.push(Event::Shown);
        let size = state.size.clone();
        Ok(Surface {
            // (A layered window shows the frames' pixels the core hands it: `present_pixels`. Windows' Vulkan drivers
            // present win32 swapchains opaque only — composite alpha OPAQUE —, so a swapchain can't be transparent.)
            // (stage 17 V7) Shown through DirectComposition while a native layer is under the content; (stage 20) a
            // transparent window always, its frames the sink's alone (no swapchain made).
            vulkan: (!state.layered() && backend == Backend::Vulkan).then(|| {
                let mut surface = super::vulkan::surface(hwnd);
                surface.frame_sink = Some(state.composition.sink());
                surface
            }),
            // (stage 19) Direct3D 11's flip-model swapchain is opaque too: a transparent window's frames go to
            // DirectComposition's swapchain, or are its pixels where the window is layered, as Vulkan's.
            d3d11: (!state.layered() && backend == Backend::D3D11).then(|| kompoz_gpu::device::d3d11::D3D11Surface {
                hwnd: hwnd.value(),
                frame_sink: Some(state.composition.sink()),
            }),
            drawable_size: Some(Box::new(move || size.get())),
            pipeline_cache: None,
            transparent: spec.transparent,
            gpu_only: false,
        })
    }

    fn close_window(&mut self) {
        let hwnd = self.state.hwnd.replace(Hwnd::NONE);
        if hwnd.is_none() {
            return;
        }
        if self.state.buttons.replace(0) > 0 {
            sys::release_capture();
        }
        self.state.modal.set(false);
        self.state.tracking_leave.set(false);
        self.state.windowed.set(None);
        self.state.ime.detach();
        self.state.manipulation.borrow_mut().take();
        self.state.pointer.clear();
        let bridge = self.state.uia.borrow_mut().take();
        if let Some(bridge) = bridge {
            bridge.close();
        }
        ole::revoke(hwnd);
        self.state.drop.done(false); // (a drop under way let go)
        // (Its menu bar off the window first — DestroyWindow destroys a window's menu —, made again as it opens again.)
        hwnd.set_menu(None);
        self.state.menu.borrow_mut().take();
        self.state.accelerators.borrow_mut().take();
        self.state.surface.borrow_mut().take();
        self.state.tracking_nc_leave.set(false);
        // (Its DirectComposition tree is the window's: a window opened again makes its own.)
        self.state.composition.clear();
        // (An appbar gives its room back to the other windows before it goes.)
        if self.state.appbar.take().is_some() {
            layer::remove(hwnd);
        }
        // (stage 21) A layer with the foreground gives it back before it is destroyed, to the window it took it from
        // (the same handle of the same thread), else the nearest below that Windows would pick: left to the system,
        // the None panel got it (on a real Windows 11 PC; under wine, which activates the window below).
        let before = self.state.foreground_before.take();
        if self.state.layer.get().is_some() && hwnd.is_foreground() {
            let before = before.filter(|&(b, thread)| thread != 0 && b.thread_id() == thread).map(|(b, _)| b);
            let (takes, picked) = (Hwnd::takes_foreground, Hwnd::picked_for_foreground);
            if let Some(to) = frame::foreground_back(hwnd, before, hwnd.below(), takes, picked) {
                to.set_foreground();
            }
        }
        hwnd.destroy();
    }

    /// A message box, over the window where it has one.
    fn show_error(&mut self, message: &str) {
        let owner = Some(self.hwnd()).filter(|h| !h.is_none());
        sys::message_box(owner, &self.state.title.borrow(), message);
    }

    /// (stage 17 V7) The window's monitor's advanced color: HDR where its DXGI output is in HDR10's color space
    /// (Windows' HDR on), its peak and black as the display says; SDR white taken as BT.2408's 203 cd/m².
    fn hdr_capabilities(&self) -> kompoz_ui::platform::HdrCapabilities {
        if self.option("KOMPOZ_HDR").as_deref() == Some("1") {
            crate::backend::set_display_peak(Some(1000.0));
            return kompoz_ui::platform::HdrCapabilities::hdr(1000.0, 203.0);
        }
        let monitor = super::sys::monitor_hdr(self.state.hwnd.get());
        // (stage 18: the native video layers' frames follow it)
        crate::backend::set_display_peak(monitor.map(|m| m.0));
        monitor.map_or_else(kompoz_ui::platform::HdrCapabilities::default, |(peak, black)| {
            kompoz_ui::platform::HdrCapabilities {
                desired_min_luminance: black,
                ..kompoz_ui::platform::HdrCapabilities::hdr(peak, 203.0)
            }
        })
    }

    /// Points are the window's pixels; the scale its monitor's DPI / 96, the font scale the system's text size, the
    /// theme the apps' (`desktop`); `KOMPOZ_SCALE` and `KOMPOZ_FONT_SCALE` stand in for them.
    fn metrics(&self) -> Metrics {
        let (w, h) = self.state.size.get();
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
                .unwrap_or_else(|| self.shared.desktop.font_scale()),
            refresh_rate: self.state.refresh_rate.get(),
            safe_area: Some(Rect::new(0.0, 0.0, w as f32, h as f32)),
            dark_theme: self.shared.desktop.dark(),
            language: preferred_language().unwrap_or_default(),
            // (KompozR's own frame's: the app draws the caption in Windows' style; the system's frame: DWM does.)
            title_bar: self.state.title_bar(),
            shadow_margin: self.state.shadow_margin(),
        }
    }

    fn pixel_size(&self) -> (i32, i32) {
        self.state.size.get()
    }

    /// The client area resized to `width` × `height` pixels (its frame around it at its DPI).
    fn set_window_size(&mut self, width: i32, height: i32) {
        let hwnd = self.hwnd();
        if hwnd.is_none() {
            return;
        }
        // (the window itself: the room for its shadow around it)
        let [l, t, r, b] = self.state.shadow_margin();
        let (fw, fh) = self.state.outer_size(hwnd, width.max(1) + l + r, height.max(1) + t + b);
        hwnd.set_pos(None, 0, 0, fw, fh, wm::SWP_NOMOVE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE);
        self.state.place_panel(hwnd); // (a panel at the bottom grows upwards)
        self.state.place_layer(hwnd); // (a layer's room, an appbar's, follows its thickness)
    }

    /// (stage 20) The parts of the window's own chrome: its hit test's answers there; what it lets through
    /// followed again.
    fn set_window_hit_areas(&mut self, areas: &[(WindowHitArea, IntRect)]) {
        *self.state.hit_areas.borrow_mut() = areas.to_vec();
        self.state.follow_cursor(self.hwnd());
    }

    /// (stage 20) Windows' popup menus (`TrackPopupMenuEx`); no floating toolbar.
    fn shows_context_menus(&self, style: PlatformContextMenuStyle) -> bool {
        style == PlatformContextMenuStyle::Menu
    }

    /// (stage 20) A small icon's size at the window's DPI (`SM_CXSMICON`: what Windows' own menus show).
    fn context_menu_icon_size(&self) -> i32 {
        sys::system_metric_for_dpi(wm::SM_CXSMICON, self.state.dpi.get()).max(1)
    }

    /// (stage 20) Kept and posted (`WM_CONTEXT_MENU`): shown as the loop takes the message, out of the app's frame
    /// (the window's points are its pixels).
    fn show_context_menu(
        &mut self,
        id: u64,
        anchor: Rect,
        _style: PlatformContextMenuStyle,
        dark: bool,
        items: &[TrayMenuItem],
    ) {
        let hwnd = self.hwnd();
        if hwnd.is_none() {
            self.state.push(Event::ContextMenuClosed { id, picked: None });
            return;
        }
        // (one asked before and not shown yet: called off, as the host has it)
        let ask = ContextMenuAsk { id, anchor, dark, items: items.to_vec() };
        let before = self.state.context_menu.borrow_mut().replace(ask);
        if before.is_none() {
            hwnd.post(WM_CONTEXT_MENU, 0, 0);
        }
    }

    /// (stage 20) Not shown yet: not shown at all; shown: ended (`EndMenu`; its loop then returns as it would for a
    /// press outside it).
    fn dismiss_context_menu(&mut self, id: u64) {
        self.state.context_menu.borrow_mut().take_if(|a| a.id == id);
        if self.state.context_menu_shown.get() == Some(id) {
            sys::end_menu();
        }
    }

    /// What KompozR's title bar asks (Linux's): moved by the mouse it was dragged with (Windows'
    /// own move: its snapping, its sizes — posted, so that its modal loop runs out of the app's frame, the press let
    /// go as far as the app knows); minimized; maximized or restored; a close request; the system menu at (x, y).
    fn window_action(&mut self, action: WindowAction, x: f32, y: f32) {
        let hwnd = self.hwnd();
        if hwnd.is_none() {
            return;
        }
        match action {
            WindowAction::Move => {
                if self.state.buttons.replace(0) > 0 {
                    sys::release_capture();
                }
                let (sx, sy) = sys::cursor_position().unwrap_or_default();
                let (cx, cy) = hwnd.screen_to_client(sx, sy);
                let (cx, cy, modifiers, time) = self.state.modifiers_event_at(cx, cy);
                self.state.push(Event::MouseUp { x: cx, y: cy, button: MouseButton::Left, modifiers, time });
                hwnd.post(wm::WM_SYSCOMMAND, SC_DRAGMOVE, 0);
            }
            // (stage 19) Resized by the mouse from an edge (picture-in-picture's): Windows' own sizing loop.
            WindowAction::Resize(edge) => {
                if self.state.buttons.replace(0) > 0 {
                    sys::release_capture();
                }
                let (sx, sy) = sys::cursor_position().unwrap_or_default();
                let (cx, cy) = hwnd.screen_to_client(sx, sy);
                let (cx, cy, modifiers, time) = self.state.modifiers_event_at(cx, cy);
                self.state.push(Event::MouseUp { x: cx, y: cy, button: MouseButton::Left, modifiers, time });
                hwnd.post(wm::WM_SYSCOMMAND, frame::sc_size(edge), 0);
            }
            WindowAction::Minimize => {
                hwnd.show(wm::SW_MINIMIZE);
            }
            WindowAction::ToggleMaximize => {
                hwnd.show(if hwnd.is_maximized() { wm::SW_RESTORE } else { wm::SW_MAXIMIZE });
            }
            WindowAction::Close => self.state.push(Event::CloseRequest),
            WindowAction::CaptionDoubleClick => {} // (the core's: maximizing or restoring, Windows' own)
            WindowAction::Menu => {
                let (ox, oy) = hwnd.client_origin();
                let (sx, sy) = (ox + x.round() as i32, oy + y.round() as i32);
                let at = ((sy as i16 as u16 as isize) << 16) | (sx as i16 as u16 as isize);
                hwnd.post(WM_SYSTEM_MENU, 0, at);
            }
        }
    }

    /// A mouse is a fine pointer, a touch screen alone a coarse one; a physical keyboard as the raw input devices
    /// say; a microphone (waveIn) and a camera (its device interface) as probed; high contrast as
    /// the system has it.
    fn media(&mut self, probe: bool) -> MediaInfo {
        if probe && self.shared.probed.get().is_none() {
            self.shared.probed.set(Some((sys::has_microphone(), sys::has_camera())));
        }
        let (microphone, camera) = self.shared.probed.get().unwrap_or((false, false));
        let pointer = if sys::has_mouse() {
            PointerPrecision::Fine
        } else if sys::has_touch_screen() {
            PointerPrecision::Coarse
        } else {
            PointerPrecision::None
        };
        MediaInfo {
            pointer_precision: pointer,
            physical_keyboard: sys::has_keyboard(),
            has_microphone: microphone,
            has_camera: camera,
            high_contrast: self.shared.desktop.high_contrast(),
            ..MediaInfo::default()
        }
    }

    /// The desktop's palettes on the new host: the accent's (where it is known already).
    fn started(&mut self, host: &KompozHost) {
        if let Some(palette) = self.shared.desktop.accent_palette() {
            host.set_dynamic_tonal_palette(Some(palette));
        }
    }

    /// The mouse's and the caret's settings as the view configuration at the window's scale.
    fn metrics_updated(&mut self, host: &KompozHost) {
        host.set_view_configuration(self.shared.desktop.view_configuration(self.scale() as f32));
    }

    /// The client area's animations off: the app's end at once (read as each asks).
    fn motion_duration_scale(&self) -> Option<MotionDurationScale> {
        Some(self.shared.desktop.motion_duration_scale())
    }

    fn attach(&mut self, _: &KompozHost) -> Rc<dyn PlatformCallbacks> {
        Rc::new(Win32Callbacks { shared: self.shared.clone(), state: self.state.clone(), waker: self.shared.waker() })
    }

    /// What UI Automation clients asked of the window's nodes performed; its tree
    /// to publish again as the window's focus changes; the desktop's palettes as they change.
    fn handled(&mut self, host: &KompozHost, event: &Event) {
        match event {
            Event::AccessibilityRequest => {
                let Some(bridge) = self.state.uia() else { return };
                for r in bridge.take_requests() {
                    let action = match r.action {
                        UiaAction::Do(action) => action,
                        UiaAction::Select { start, end } => {
                            let (start, end) = typed_bytes(host, r.id, start, end);
                            SemanticsAction::SetSelection { start, end, relative_to_original_text: true }
                        }
                    };
                    host.perform_semantics_action(r.id, action);
                }
            }
            Event::FocusGained | Event::FocusLost => self.state.uia_dirty.set(true),
            // (The desktop's accent, as Linux's desktop services set it.)
            Event::AccentChanged => host.set_dynamic_tonal_palette(self.shared.desktop.accent_palette()),
            _ => {}
        }
    }

    /// The display kept on while the host asks (any window's: `SetThreadExecutionState`); the window's semantics
    /// tree published to UI Automation as its clients ask for it (at once when they do, else at most every 50 ms,
    /// 500 ms while the app is busy: Linux's AT-SPI bridge's pace), with the focused field's caret box.
    fn composed(&mut self, host: &KompozHost, redraw: bool, frame_time: i64) {
        let on = host.keep_screen_on() && !self.hwnd().is_none();
        if self.state.keep_on.replace(on) != on {
            self.shared.keep_display_on();
        }
        // (DirectManipulation's update manager on the frames, while a touchpad's gesture goes on.)
        if let Some(m) = self.state.manipulation.borrow().as_ref() {
            m.update(now());
        }
        let Some(bridge) = self.state.uia().filter(UiaBridge::active) else { return };
        let requested = bridge.take_tree_request();
        let state = &self.state;
        state.uia_dirty.set(state.uia_dirty.get() || redraw || requested || host.take_semantics_changed());
        let interval = if host.has_pending_work() { 500_000_000 } else { 50_000_000 };
        if state.uia_dirty.get() && (requested || state.uia_last.get().is_none_or(|t| frame_time - t > interval)) {
            state.uia_last.set(Some(frame_time));
            state.uia_dirty.set(false);
            bridge.publish(host.accessibility_tree(), state.ime.caret_box());
        }
    }

    /// What a drop over the window carries (read from its data object as targets ask, until `drop_done`).
    fn take_drop_entry(&mut self) -> Option<ClipEntry> {
        self.state.drop.take_entry()
    }

    /// The drop handled: its source answered with the effect (none unless taken), its data let go.
    fn drop_done(&mut self, taken: bool) {
        self.state.drop.done(taken);
    }

    /// Whether a target under the drag wants it: its source answered with the effect (none where nothing would).
    fn drop_over(&mut self, wanted: bool) {
        self.state.drop.over(wanted);
    }

    /// A layered window's frames are its pixels (a transparent window where DirectComposition can't be had).
    fn presents_pixels(&self) -> bool {
        self.state.layered() && !self.hwnd().is_none()
    }

    /// A layered window's frame shown: its pixels into the window's surface (made again at another size), shown by
    /// `UpdateLayeredWindow` blended by their alpha with what is behind; then until DWM composed it (what paces a
    /// window without a swapchain on the display's beat). A frame of another size than the window's now (it was
    /// resized meanwhile) isn't shown: Windows would size the window to it.
    fn present_pixels(&mut self, width: i32, height: i32, rgba: &[u8]) {
        let hwnd = self.hwnd();
        if hwnd.is_none() || hwnd.is_minimized() || hwnd.client_size() != (width, height) {
            return;
        }
        let mut slot = self.state.surface.borrow_mut();
        if slot.as_ref().is_none_or(|s| (s.width, s.height) != (width, height)) {
            *slot = LayeredSurface::new(width, height);
        }
        let Some(surface) = slot.as_mut() else { return };
        surface.write(rgba);
        if !hwnd.update_layered(surface) {
            log(&format!("kompoz: Windows: a layered window's frame not shown ({})", sys::last_error()));
        }
        drop(slot);
        sys::dwm_flush();
    }

    /// (stage 20) A transparent window shown through DirectComposition keeps its frame to answer where it paints
    /// (WM_NCHITTEST: the pointer let through elsewhere), and lets the pointer through or takes it as what the
    /// frame paints under the cursor changed.
    fn frame_recorded(&mut self, frame: &kompoz_ui::DisplayFrame) {
        if self.state.transparency.get() != Transparency::Composed {
            return;
        }
        *self.state.drawn.borrow_mut() = Some(frame.clone());
        self.state.follow_cursor(self.hwnd());
    }

    /// One more frame publishes the tree to UI Automation (it changed, or a client wants it); a touchpad's gesture
    /// runs DirectManipulation's update manager on each.
    fn wants_frames(&self) -> bool {
        (self.state.uia().is_some_and(|b| b.active()) && self.state.uia_dirty.get())
            || self.state.manipulation.borrow().as_ref().is_some_and(|m| m.active(now()))
    }

    fn set_window_secure(&mut self, on: bool) {
        let hwnd = self.hwnd();
        if !hwnd.is_none() && !hwnd.exclude_from_capture(on) {
            log("kompoz: secure_window: the window's display affinity couldn't be set");
        }
    }

    fn set_title(&mut self, title: &str) {
        *self.state.title.borrow_mut() = title.to_string();
        let hwnd = self.hwnd();
        if !hwnd.is_none() {
            hwnd.set_title(title);
        }
    }

    fn set_placement(&mut self, placement: WindowPlacement) {
        let hwnd = self.hwnd();
        if hwnd.is_none() {
            return;
        }
        match placement {
            WindowPlacement::Floating => {
                self.state.set_fullscreen(hwnd, false);
                if hwnd.is_maximized() {
                    hwnd.show(wm::SW_RESTORE);
                }
            }
            WindowPlacement::Maximized => {
                self.state.set_fullscreen(hwnd, false);
                hwnd.show(wm::SW_MAXIMIZE);
            }
            WindowPlacement::Fullscreen => self.state.set_fullscreen(hwnd, true),
        }
    }

    fn set_minimized(&mut self, minimized: bool) {
        let hwnd = self.hwnd();
        if !hwnd.is_none() {
            hwnd.show(if minimized { wm::SW_MINIMIZE } else { wm::SW_RESTORE });
        }
    }

    /// Its frame's top left to `x`, `y` on the virtual screen.
    fn set_position(&mut self, x: i32, y: i32) {
        let hwnd = self.hwnd();
        if !hwnd.is_none() {
            let [l, t, ..] = self.state.shadow_margin();
            hwnd.set_pos(None, x - l, y - t, 0, 0, wm::SWP_NOSIZE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE);
        }
    }

    /// Restored if minimized, and to the foreground (as far as Windows lets the app — its input was
    /// last in one of its windows). (stage 21) A `LayerKeyboard::None` layer only restored and raised, not activated.
    fn to_front(&mut self) {
        let hwnd = self.hwnd();
        if hwnd.is_none() {
            return;
        }
        // (stage 21) A layer that takes no keyboard is only raised, never activated (`SetForegroundWindow` would)
        if self.state.layer.get().is_some_and(|l| l.keyboard == LayerKeyboard::None) {
            if hwnd.is_minimized() {
                hwnd.show(wm::SW_SHOWNOACTIVATE);
            }
            hwnd.raise();
            return;
        }
        if hwnd.is_minimized() {
            hwnd.show(wm::SW_RESTORE);
        }
        self.state.foreground_taken(hwnd);
        hwnd.set_foreground();
    }

    /// Its resizing frame and maximize button there or not.
    fn set_resizable(&mut self, resizable: bool) {
        self.state.resizable.set(resizable);
        self.restyle();
    }

    /// (stage 20) Its Minimize and Maximize boxes there or not (KompozR's own frame's buttons with them).
    fn set_window_buttons(&mut self, minimizable: bool, maximizable: bool) {
        self.state.minimizable.set(minimizable);
        self.state.maximizable.set(maximizable);
        self.restyle();
    }

    /// (stage 19) Its least track size (WM_GETMINMAXINFO's: Windows' points are its pixels), the frame added there.
    fn set_min_size(&mut self, size: Option<(i32, i32)>) {
        self.state.min_size.set(size);
    }

    fn grows_to_min_size(&self) -> bool {
        true
    }

    fn set_always_on_top(&mut self, on_top: bool) {
        let hwnd = self.hwnd();
        if !hwnd.is_none() {
            hwnd.set_topmost(on_top, wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOACTIVATE);
        }
    }

    /// A layer window placed anew (its content's layout direction changed), the window kept: an appbar's room asked
    /// for along its new edge (`ABM_SETPOS`), the window moved.
    fn place_layer(&mut self, layer: &LayerSpec) {
        if self.state.layer.get().is_none() {
            return;
        }
        // (the room the window holds now, before the new anchor cuts its own: the layer's size kept)
        let held = self.state.shadow_margin();
        self.state.layer.set(Some(*layer));
        let hwnd = self.hwnd();
        if !hwnd.is_none() {
            self.state.place_layer_from(hwnd, held);
        }
    }

    /// (stage 20) DWM's system backdrop behind a transparent window shown through DirectComposition (Windows 11
    /// 22H2 on), its corners DWM's.
    fn set_backdrop(&mut self, backdrop: &WindowBackdrop) {
        self.state.backdrop.set(*backdrop);
        let hwnd = self.hwnd();
        if !hwnd.is_none() {
            self.state.dwm_frame(hwnd, &self.shared.desktop);
            // (what it lets through changed with it)
            self.state.follow_cursor(hwnd);
        }
    }

    fn backdrop_shown(&self) -> bool {
        self.state.backdrop_shown.get() && !self.hwnd().is_none()
    }

    #[cfg(feature = "picture-in-picture")]
    fn picture_in_picture_support(&self) -> crate::app::PipChange {
        crate::app::PipChange::InPlace
    }

    #[cfg(feature = "picture-in-picture")]
    fn set_picture_in_picture(&mut self, pip: Option<&crate::app::PipWindow>) {
        let hwnd = self.hwnd();
        if !hwnd.is_none() {
            self.state.set_picture_in_picture(hwnd, pip);
        }
    }

    /// Its icons (the taskbar button's, Alt+Tab's, the caption's) from the picture (none: the program's), each at
    /// the size Windows shows it at the window's DPI.
    fn set_icon(&mut self, icon: Option<&TrayImage>) {
        *self.state.icon.borrow_mut() = icon.cloned();
        let hwnd = self.hwnd();
        if !hwnd.is_none() {
            self.state.show_icons(hwnd);
        }
    }

    /// Its menu bar as Windows' own where it has the system's frame (its items' clicks and shortcuts — an accelerator
    /// table the loop translates — come back as `MenuBarItem`); else drawn by KompozR (KompozR's own frame, an
    /// undecorated or transparent window).
    fn set_menu_bar(&mut self, menus: Option<&[TrayMenuItem]>) -> MenuBarShown {
        *self.state.menus.borrow_mut() = menus.map(<[_]>::to_vec);
        self.state.show_menus(self.hwnd())
    }

    /// Its frame's top left on the virtual screen.
    fn window_position(&self) -> Option<(i32, i32)> {
        let hwnd = self.hwnd();
        (!hwnd.is_none() && !hwnd.is_minimized()).then(|| {
            let r = hwnd.window_rect();
            let [l, t, ..] = self.state.shadow_margin();
            (r.left + l, r.top + t)
        })
    }

    fn window_placement(&self) -> Option<WindowPlacement> {
        (!self.hwnd().is_none()).then(|| self.state.placement.get())
    }

    /// The monitor it is on (the primary one before it is open), its size.
    fn screen_size(&self) -> Option<(i32, i32)> {
        let hwnd = self.hwnd();
        let monitor = if hwnd.is_none() { sys::primary_monitor() } else { hwnd.monitor() }?;
        Some((monitor.rect.width(), monitor.rect.height()))
    }

    /// That monitor's work area (the taskbar and the docked bars left out: AWT's screen insets), on the virtual
    /// screen (from the primary monitor's top left, as positions are).
    fn screen_area(&self) -> Option<(i32, i32, i32, i32)> {
        let hwnd = self.hwnd();
        let monitor = if hwnd.is_none() { sys::primary_monitor() } else { hwnd.monitor() }?;
        let w = monitor.work;
        Some((w.left, w.top, w.width(), w.height()))
    }
}

/// Windows made and driven by messages sent to them as Windows sends them (on Windows, and under wine): what each
/// becomes, the sizes and the placements as Windows has them, the clipboard both ways (its formats promised and
/// rendered as another window asks).
#[cfg(test)]
mod tests {
    /// (The primary monitor's work area, which an appbar's test shrinks while it runs: the tests that read it and the
    /// one that changes it take turns, the test threads running them side by side otherwise.)
    static WORK_AREA: std::sync::Mutex<()> = std::sync::Mutex::new(());

    use super::*;
    use ::windows::Win32::UI::Input::Pointer::{POINTER_INFO, POINTER_PEN_INFO, POINTER_TOUCH_INFO};
    use kompoz_graphics::{Dp, ImageBitmap, IntOffset};
    use kompoz_ui::clipboard::{ClipItem, ClipValue};
    use kompoz_ui::input::{Key, KeyModifiers};

    /// A window opened as the app core opens it (no device: its surface left unused), its messages so far taken.
    fn open(shared: &Rc<Shared>, id: WindowId, title: &str) -> Win32Window {
        open_as(shared, id, title, |_| {}, &[])
    }

    /// The same, its spec as `change` makes it, with the test's settings `options`.
    fn open_as(
        shared: &Rc<Shared>,
        id: WindowId,
        title: &str,
        change: impl FnOnce(&mut WindowSpec),
        options: &[(&str, &str)],
    ) -> Win32Window {
        let mut w = Win32Window::new(shared, id);
        w.options.borrow_mut().extend(options.iter().map(|(n, v)| (n.to_string(), v.to_string())));
        let mut spec = WindowSpec::main(title, Dp(200.0), Dp(150.0));
        spec.id = id;
        change(&mut spec);
        let surface = w.open_window(&spec, Backend::Vulkan).expect("a window");
        drop(surface);
        pump();
        w
    }

    /// A point of the client area as a message's lParam of a screen position (WM_NCHITTEST's, WM_NCMOUSEMOVE's).
    fn screen_at(hwnd: Hwnd, x: i32, y: i32) -> isize {
        let (ox, oy) = hwnd.client_origin();
        let (sx, sy) = (ox + x, oy + y);
        ((sy as i16 as u16 as isize) << 16) | (sx as i16 as u16 as isize)
    }

    fn hit_at(hwnd: Hwnd, x: i32, y: i32) -> isize {
        hwnd.send(wm::WM_NCHITTEST, 0, screen_at(hwnd, x, y))
    }

    /// (stage 20) A point of the system's caption, as the client area's x, that is neither a caption button nor the
    /// window's icon: 12 px at 96 DPI left of its buttons (DWM's caption button bounds). The test windows are narrow (200 dp),
    /// so the middle of the client area's width is under the minimize button (HTMINBUTTON), not the caption.
    fn caption_x(hwnd: Hwnd) -> i32 {
        let buttons = hwnd.caption_button_bounds().expect("DWM's caption button bounds");
        let window_left = hwnd.window_rect().left;
        let (client_left, _) = hwnd.client_origin();
        let buttons_left = buttons.left + window_left - client_left;
        buttons_left - (12.0 * hwnd.dpi() as f64 / 96.0).round() as i32
    }

    /// (stage 20) A `width` × `height` px frame that paints its top, down to `bottom` px, and nothing below.
    fn painted(width: i32, height: i32, bottom: f32) -> kompoz_ui::DisplayFrame {
        use kompoz_ui::display_list::DisplayList;
        use kompoz_ui::graphics_context::{CornerRadii, GraphicsContext};
        let mut list = DisplayList::new();
        list.begin(kompoz_graphics::Size::new(width as f32, height as f32));
        list.begin_node(1);
        list.fill_round_rect(Rect::new(0.0, 0.0, width as f32, bottom), CornerRadii::Zero, Color::White);
        list.end_node();
        list.end();
        list.frame()
    }

    /// The events of the real mouse left out (under wine, the host's: its moves and leaving).
    fn without_the_real_mouse(events: Vec<Event>, sent: &[(f32, f32)]) -> Vec<Event> {
        events
            .into_iter()
            .filter(|e| match e {
                Event::MouseMove { x, y, .. } => sent.contains(&(*x, *y)),
                Event::PointerLeft => false,
                _ => true,
            })
            .collect()
    }

    #[test]
    fn kompozr_s_own_frame_is_told_to_windows() {
        use frame::*;
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let mut w = open_as(&shared, WindowId::MAIN, "Kendi çerçevesi", |_| {}, &[("KOMPOZ_DECORATIONS", "kompoz")]);
        let hwnd = w.hwnd();
        events(&shared, WindowId::MAIN);
        let scale = w.scale();
        // The client area the app's size, up to the window's top (no caption: the app draws it).
        let (cw, ch) = hwnd.client_size();
        assert_eq!((cw, ch), ((200.0 * scale).round() as i32, (150.0 * scale).round() as i32));
        let r = hwnd.window_rect();
        let (ox, oy) = hwnd.client_origin();
        assert_eq!(oy, r.top, "the client area reaches the window's top");
        assert!(ox > r.left || sys::under_wine(), "the system's side borders kept");
        // The title bar in the metrics: Windows' style, its three buttons.
        let bar = w.metrics().title_bar.expect("KompozR's title bar");
        assert_eq!(bar.style, TitleBarStyle::Windows);
        assert_eq!(bar.end, [WindowButton::Minimize, WindowButton::Maximize, WindowButton::Close]);
        assert!(!bar.maximized);
        // What each point is: the top band, the caption, the buttons (snap layouts over Maximize), the content.
        let px = |dp: f32| (dp as f64 * scale).round() as i32;
        let (button, bar_height) = (px(46.0), px(32.0));
        let band = sys::frame_insets(w.state.styles().0, wm::WINDOW_EX_STYLE(0), w.state.dpi.get(), false).3;
        assert!(band > 0);
        assert_eq!(hit_at(hwnd, cw / 2, 0), HTTOP);
        assert_eq!(hit_at(hwnd, 0, 0), HTTOPLEFT);
        assert_eq!(hit_at(hwnd, 20, bar_height - 2), HTCAPTION);
        assert_eq!(hit_at(hwnd, cw - 3 * button + 1, bar_height / 2), HTMINBUTTON);
        assert_eq!(hit_at(hwnd, cw - 2 * button + 1, bar_height / 2), HTMAXBUTTON);
        assert_eq!(hit_at(hwnd, cw - 1, bar_height / 2), HTCLOSE);
        assert_eq!(hit_at(hwnd, cw / 2, bar_height + 5), HTCLIENT);
        // The buttons' non-client mouse messages are the app's: hovered, pressed (captured), released.
        let (mx, my) = (cw - 2 * button + 10, bar_height / 2);
        hwnd.send(wm::WM_NCMOUSEMOVE, HTMAXBUTTON as usize, screen_at(hwnd, mx, my));
        assert_eq!(hwnd.send(wm::WM_NCLBUTTONDOWN, HTMAXBUTTON as usize, screen_at(hwnd, mx, my)), 0);
        let at = |x: i32, y: i32| ((y as isize) << 16) | (x as isize & 0xffff);
        hwnd.send(wm::WM_LBUTTONUP, 0, at(mx, my));
        let got = without_the_real_mouse(events(&shared, WindowId::MAIN), &[(mx as f32, my as f32)]);
        let kinds: Vec<String> =
            got.iter().map(|e| format!("{e:?}").split([' ', '{']).next().unwrap().to_string()).collect();
        assert_eq!(kinds, ["MouseMove", "MouseDown", "MouseUp"], "{got:?}");
        assert!(
            matches!(got[1], Event::MouseDown { x, y, button: MouseButton::Left, .. } if (x, y) == (mx as f32, my as f32))
        );
        // What the title bar asks: maximized and back (its bar says so, the metrics changed), a close request.
        w.window_action(WindowAction::ToggleMaximize, 0.0, 0.0);
        settle(|| w.window_placement() == Some(WindowPlacement::Maximized));
        let maximized = events(&shared, WindowId::MAIN);
        if w.window_placement() == Some(WindowPlacement::Maximized) {
            assert!(maximized.contains(&Event::MetricsChanged), "{maximized:?}");
            assert!(w.metrics().title_bar.is_some_and(|b| b.maximized));
            // (Maximized: no top band; the client area within the monitor, the caption from its top.)
            assert_eq!(hit_at(hwnd, hwnd.client_size().0 / 2, 1), HTCAPTION);
        }
        w.window_action(WindowAction::ToggleMaximize, 0.0, 0.0);
        settle(|| w.window_placement() == Some(WindowPlacement::Floating));
        events(&shared, WindowId::MAIN);
        w.window_action(WindowAction::Close, 0.0, 0.0);
        assert_eq!(events(&shared, WindowId::MAIN), [Event::CloseRequest]);
        // A move: the press let go as far as the app knows, Windows' own move posted (taken off here: no mouse
        // drags it); the system menu posted at the screen's point.
        w.window_action(WindowAction::Move, 10.0, 10.0);
        assert!(sys::take_posted(hwnd, wm::WM_SYSCOMMAND).is_some_and(|m| m.wparam() == SC_DRAGMOVE));
        assert!(events(&shared, WindowId::MAIN).iter().any(|e| matches!(e, Event::MouseUp { .. })));
        w.window_action(WindowAction::Menu, 30.0, 12.0);
        let asked = sys::take_posted(hwnd, WM_SYSTEM_MENU).expect("the system menu asked for");
        assert_eq!(asked.lparam(), screen_at(hwnd, 30, 12));
        // Not resizable: no Maximize, no top band.
        w.set_resizable(false);
        assert_eq!(w.metrics().title_bar.unwrap().end, [WindowButton::Minimize, WindowButton::Close]);
        assert_eq!(hit_at(hwnd, cw / 2, 0), HTCAPTION);
        // (stage 20) A dialog's Close alone (`minimizable`, `maximizable` false): neither box, nor their buttons;
        // back again.
        w.set_resizable(true);
        w.set_window_buttons(false, false);
        assert_eq!(w.metrics().title_bar.unwrap().end, [WindowButton::Close]);
        assert_eq!(hwnd.style() & (wm::WS_MINIMIZEBOX | wm::WS_MAXIMIZEBOX), wm::WINDOW_STYLE(0));
        w.set_window_buttons(false, true);
        assert_eq!(w.metrics().title_bar.unwrap().end, [WindowButton::Maximize, WindowButton::Close]);
        assert_eq!(hwnd.style() & (wm::WS_MINIMIZEBOX | wm::WS_MAXIMIZEBOX), wm::WS_MAXIMIZEBOX);
        w.set_window_buttons(true, true);
        assert_eq!(hwnd.style() & (wm::WS_MINIMIZEBOX | wm::WS_MAXIMIZEBOX), wm::WS_MINIMIZEBOX | wm::WS_MAXIMIZEBOX);
        // Its menu bar is drawn by KompozR (no system caption to hang Windows' under).
        assert_eq!(w.set_menu_bar(Some(&[])), MenuBarShown::Drawn);
        assert!(!hwnd.has_menu());
        drop(w);
        shared.close();
    }

    #[test]
    fn undecorated_and_transparent_windows() {
        use frame::*;
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        // Undecorated: the whole window its client area; Compose Desktop's 8 dp resizing edges inside it.
        let mut w = open_as(&shared, WindowId::MAIN, "Çerçevesiz", |s| s.undecorated = true, &[]);
        let hwnd = w.hwnd();
        let (cw, ch) = hwnd.client_size();
        let r = hwnd.window_rect();
        assert_eq!((r.width(), r.height()), (cw, ch));
        assert!(w.metrics().title_bar.is_none());
        let edge = (8.0 * w.scale()).round() as i32;
        // (The band is KompozR's resize handles, laid over the content by the app as Compose Desktop's
        // UndecoratedWindowResizer — its window's `resizer`, while resizable and floating —: none yet, the edges are
        // the client area's; the handles placed, their edges'.)
        assert_eq!(hit_at(hwnd, 1, ch / 2), HTCLIENT);
        use kompoz_ui::window::ResizeEdge;
        w.set_window_hit_areas(&[
            (WindowHitArea::Resize(ResizeEdge::Left), IntRect::new(0, edge, edge, ch - edge)),
            (WindowHitArea::Resize(ResizeEdge::Top), IntRect::new(edge, 0, cw - edge, edge)),
            (WindowHitArea::Resize(ResizeEdge::BottomRight), IntRect::new(cw - edge, ch - edge, cw, ch)),
        ]);
        assert_eq!(hit_at(hwnd, 1, ch / 2), HTLEFT);
        assert_eq!(hit_at(hwnd, cw - 1, ch - 1), HTBOTTOMRIGHT);
        assert_eq!(hit_at(hwnd, cw / 2, edge - 1), HTTOP);
        assert_eq!(hit_at(hwnd, cw / 2, edge), HTCLIENT);
        // (not resizable: the app takes its handles away)
        w.set_resizable(false);
        w.set_window_hit_areas(&[]);
        assert_eq!(hit_at(hwnd, 1, ch / 2), HTCLIENT);
        assert_eq!(w.set_menu_bar(Some(&[])), MenuBarShown::Drawn);
        assert!(!w.presents_pixels());
        // Maximized: over its monitor's work area (not the taskbar).
        w.set_resizable(true);
        w.set_placement(WindowPlacement::Maximized);
        settle(|| hwnd.is_maximized());
        if hwnd.is_maximized() && !sys::under_wine() {
            let work = hwnd.monitor().unwrap().work;
            assert_eq!(hwnd.window_rect(), work);
        }
        drop(w);
        // Transparent and decorated: shown through DirectComposition whole (no redirection surface, its frames the
        // composition's, not its pixels) where DirectComposition is there, else (wine) layered, its frames its
        // pixels; KompozR's title bar over it, its edges inside.
        let mut w = open_as(&shared, WindowId::MAIN, "Saydam", |s| s.transparent = true, &[]);
        let hwnd = w.hwnd();
        let composed = super::super::native_layer::available();
        let ex = hwnd.ex_style().0;
        assert_eq!(ex & wm::WS_EX_NOREDIRECTIONBITMAP.0 != 0, composed, "{ex:#x}");
        assert_eq!(ex & wm::WS_EX_LAYERED.0 != 0, !composed, "{ex:#x}");
        assert_eq!(w.presents_pixels(), !composed);
        assert_eq!(w.state.composition.whole(), composed);
        if composed {
            // (Its frames go to the composition's swapchain alone: the device makes no swapchain of its own.)
            let mut sink = w.state.composition.sink();
            assert!(sink.active() && sink.only());
        }
        let bar = w.metrics().title_bar.expect("KompozR's title bar over a transparent window");
        assert_eq!(bar.style, TitleBarStyle::Windows);
        let (cw, ch) = hwnd.client_size();
        assert_eq!((hwnd.window_rect().width(), hwnd.window_rect().height()), (cw, ch));
        let edge = (8.0 * w.scale()).round() as i32;
        let through = wm::WS_EX_LAYERED.0 | wm::WS_EX_TRANSPARENT.0;
        if composed {
            // (stage 20) Nothing drawn yet: the pointer let through, to any program's window under it
            // (WS_EX_TRANSPARENT), as a layered window's transparent pixels let it.
            assert_eq!(hit_at(hwnd, cw / 2, ch / 2), frame::HTTRANSPARENT);
            assert_eq!(hwnd.ex_style().0 & through, through);
            // A frame painting its top two thirds: its frame's answers there, the pointer let through below.
            w.frame_recorded(&painted(cw, ch, (ch * 2 / 3) as f32));
        }
        assert_eq!(hit_at(hwnd, cw / 2, 1), HTTOP);
        assert_eq!(hit_at(hwnd, edge + 20, edge + 2), HTCAPTION);
        assert_eq!(hit_at(hwnd, cw - edge - 2, edge + 2), HTCLOSE);
        assert_eq!(hit_at(hwnd, cw / 2, ch / 2), HTCLIENT);
        if composed {
            assert_eq!(hwnd.ex_style().0 & through, 0, "taken again over what it paints");
            // (below what it paints, inside its resizing edges)
            let low = ch - edge - 10;
            assert_eq!(hit_at(hwnd, cw / 2, low), frame::HTTRANSPARENT);
            assert_eq!(hwnd.ex_style().0 & through, through);
            // (a press of its own holds the mouse: the window's still, though it paints nothing there)
            w.state.buttons.set(1);
            assert_eq!(hit_at(hwnd, cw / 2, low), HTCLIENT);
            assert_eq!(hwnd.ex_style().0 & through, 0);
            w.state.buttons.set(0);
            // (its styles for full screen kept without the pass-through's bits, which follow the cursor)
            assert_eq!(hit_at(hwnd, cw / 2, low), frame::HTTRANSPARENT);
            w.state.set_fullscreen(hwnd, true);
            assert!(w.state.windowed.get().is_some_and(|(_, ex, _)| ex & through == 0));
            w.state.set_fullscreen(hwnd, false);
        }
        if composed {
            w.close_window();
            assert!(!w.state.composition.whole(), "the window's tree let go of as it closes");
            drop(w);
            // An opaque window opened after it: no tree, the sink idle (its frames the swapchain's).
            let w = open_as(&shared, WindowId::MAIN, "Opak", |_| {}, &[]);
            assert_eq!(w.hwnd().ex_style().0 & (wm::WS_EX_NOREDIRECTIONBITMAP.0 | wm::WS_EX_LAYERED.0), 0);
            let mut sink = w.state.composition.sink();
            assert!(!sink.active() && !sink.only());
            drop(w);
            shared.close();
            return;
        }
        // A frame shown: half transparent red over what is behind; one of another size than the window's isn't.
        let pixels: Vec<u8> = std::iter::repeat_n([128u8, 0, 0, 128], (cw * ch) as usize).flatten().collect();
        w.present_pixels(cw, ch, &pixels);
        let surface = w.state.surface.borrow();
        let s = surface.as_ref().expect("the layered window's surface");
        assert_eq!((s.width, s.height), (cw, ch));
        assert!(hwnd.update_layered(s), "UpdateLayeredWindow ({})", sys::last_error());
        drop(surface);
        w.present_pixels(cw + 1, ch, &[0; 4]);
        assert_eq!(w.state.surface.borrow().as_ref().map(|s| s.width), Some(cw));
        assert_eq!(hwnd.window_rect().width(), cw);
        w.close_window();
        assert!(w.state.surface.borrow().is_none());
        drop(w);
        shared.close();
    }

    /// (stage 20) An undecorated transparent window's backdrop (KompozR's `Window(backdrop = …)`, its corners the
    /// window's `cornerRadius`, 12 dp): where DWM takes the system backdrop (Windows 11 22H2 on), Mica asked for and
    /// read back, DWM's frame rendered, its corners round; shown as the transparency effects are on; no room kept for
    /// KompozR's shadow (DWM's shadow instead: its backdrop fills all of the window); the pointer not let through the
    /// glass where its frame paints nothing; changed live (Acrylic), then taken back: the window plain again, the
    /// pointer let through. Where DWM refuses it (Windows 10, wine): just transparent, not shown.
    #[test]
    fn a_transparent_window_s_backdrop() {
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let mut w = open_as(
            &shared,
            WindowId::MAIN,
            "Buzlu",
            |s| {
                s.transparent = true;
                s.undecorated = true;
                s.corner_radius = Dp(12.0);
                s.shadow = Some(kompoz_graphics::ShapeShadow::new(
                    Dp(12.0),
                    Dp(0.0),
                    kompoz_graphics::DpOffset::Zero,
                    Color::Black,
                    None,
                    0.5,
                    kompoz_graphics::BlendMode::SrcOver,
                ));
                s.backdrop = WindowBackdrop::Mica;
            },
            &[],
        );
        let hwnd = w.hwnd();
        let composed = super::super::native_layer::available();
        let taken = hwnd.dwm_attribute(DWMWA_SYSTEMBACKDROP_TYPE);
        if !composed || taken.is_none_or(|t| t <= DWMSBT_NONE) {
            println!("  (no system backdrop here: composed {composed}, DWM's answer {taken:?})");
            assert!(!w.backdrop_shown(), "not shown where DWM refuses it");
            drop(w);
            shared.close();
            return;
        }
        assert_eq!(taken, Some(2), "Mica (DWMSBT_MAINWINDOW)");
        assert_eq!(hwnd.dwm_attribute(DWMWA_NCRENDERING_ENABLED), Some(1), "DWM's frame rendered");
        assert_eq!(hwnd.dwm_attribute(DWMWA_WINDOW_CORNER_PREFERENCE), Some(DWMWCP_ROUND));
        assert_eq!(w.state.shadow_margin(), [0; 4], "DWM's shadow: no room for KompozR's");
        assert_eq!(w.backdrop_shown(), shared.desktop.transparency_effects(), "shown as the effects are on");
        let (cw, ch) = hwnd.client_size();
        if w.backdrop_shown() {
            // (nothing painted below its top third: the glass still the window's)
            w.frame_recorded(&painted(cw, ch, (ch / 3) as f32));
            assert_eq!(hit_at(hwnd, cw / 2, ch * 2 / 3), frame::HTCLIENT);
        }
        // Changed live: Acrylic, the corners still the window's.
        w.set_backdrop(&WindowBackdrop::Acrylic);
        assert_eq!(hwnd.dwm_attribute(DWMWA_SYSTEMBACKDROP_TYPE), Some(3), "Acrylic (DWMSBT_TRANSIENTWINDOW)");
        assert_eq!(hwnd.dwm_attribute(DWMWA_WINDOW_CORNER_PREFERENCE), Some(DWMWCP_ROUND));
        // Taken back: plain, the pointer let through where it paints nothing.
        w.set_backdrop(&WindowBackdrop::None);
        assert!(!w.backdrop_shown());
        assert_eq!(hwnd.dwm_attribute(DWMWA_SYSTEMBACKDROP_TYPE), Some(DWMSBT_NONE));
        assert_eq!(hwnd.dwm_attribute(DWMWA_WINDOW_CORNER_PREFERENCE), Some(DWMWCP_DONOTROUND));
        w.frame_recorded(&painted(cw, ch, (ch / 3) as f32));
        assert_eq!(hit_at(hwnd, cw / 2, ch * 2 / 3), frame::HTTRANSPARENT);
        // Asked again: the material, DWM's frame rendered and the window's corners back.
        w.set_backdrop(&WindowBackdrop::Mica);
        assert_eq!(hwnd.dwm_attribute(DWMWA_SYSTEMBACKDROP_TYPE), Some(2));
        assert_eq!(hwnd.dwm_attribute(DWMWA_NCRENDERING_ENABLED), Some(1));
        assert_eq!(hwnd.dwm_attribute(DWMWA_WINDOW_CORNER_PREFERENCE), Some(DWMWCP_ROUND));
        assert_eq!(w.backdrop_shown(), shared.desktop.transparency_effects());
        drop(w);
        shared.close();
    }

    /// (stage 20) A decorated transparent window's backdrop (the system's title bar kept, `Window(transparent = true,
    /// backdrop = WindowBackdrop.Mica)`): the system's frame and caption as any window's — its title bar dragging
    /// (HTCAPTION), its own close button (HTCLOSE) — and, where DWM takes the system backdrop, Mica under the title
    /// bar and the client area alike (DWM's frame extended over it, rendered), DWM's own corners (no preference of
    /// KompozR's), its edges resizing (HTLEFT, HTBOTTOMRIGHT) and the glass not let through where nothing is painted;
    /// taken back, the window plain transparent, its caption still the system's; asked again (Acrylic) and taken back
    /// again alike.
    #[test]
    fn a_decorated_transparent_window_s_backdrop() {
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let mut w = open_as(
            &shared,
            WindowId::MAIN,
            "Buzlu çerçeveli",
            |s| {
                s.transparent = true;
                s.backdrop = WindowBackdrop::Mica;
            },
            &[],
        );
        let hwnd = w.hwnd();
        let (cw, ch) = hwnd.client_size();
        let composed = super::super::native_layer::available();
        if !composed {
            // (layered where DirectComposition can't be had (wine): no backdrop, KompozR's title bar as any
            // transparent window's)
            assert_eq!(w.state.frame.get(), Frame::Own);
            assert!(!w.backdrop_shown(), "no backdrop behind a layered window");
            drop(w);
            shared.close();
            return;
        }
        assert_eq!(w.state.frame.get(), Frame::System, "the system's frame");
        assert_eq!(w.state.shadow_margin(), [0; 4]);
        assert_eq!(w.metrics().title_bar, None, "no title bar of KompozR's");
        // (the system's caption: its bar, left of its buttons, drags; its close button closes)
        let caption = caption_x(hwnd);
        assert_eq!(hit_at(hwnd, caption, -8), frame::HTCAPTION, "its title bar");
        assert_eq!(hit_at(hwnd, cw - 12, -8), frame::HTCLOSE, "its close button");
        let taken = hwnd.dwm_attribute(DWMWA_SYSTEMBACKDROP_TYPE);
        if !composed || taken.is_none_or(|t| t <= DWMSBT_NONE) {
            println!("  (no system backdrop here: composed {composed}, DWM's answer {taken:?})");
            assert!(!w.backdrop_shown(), "not shown where DWM refuses it");
            drop(w);
            shared.close();
            return;
        }
        assert_eq!(taken, Some(2), "Mica (DWMSBT_MAINWINDOW)");
        assert_eq!(hwnd.dwm_attribute(DWMWA_NCRENDERING_ENABLED), Some(1), "DWM's frame rendered");
        assert_eq!(
            hwnd.dwm_attribute(DWMWA_WINDOW_CORNER_PREFERENCE),
            Some(0),
            "DWM's own corners (DWMWCP_DEFAULT): none of KompozR's"
        );
        assert_eq!(hit_at(hwnd, -2, ch / 2), frame::HTLEFT, "its left edge resizes");
        assert_eq!(hit_at(hwnd, cw + 2, ch + 2), frame::HTBOTTOMRIGHT, "its corner resizes");
        assert_eq!(w.backdrop_shown(), shared.desktop.transparency_effects(), "shown as the effects are on");
        if w.backdrop_shown() {
            w.frame_recorded(&painted(cw, ch, (ch / 3) as f32));
            assert_eq!(hit_at(hwnd, cw / 2, ch * 2 / 3), frame::HTCLIENT, "the glass is the window's");
        }
        w.set_backdrop(&WindowBackdrop::None);
        assert!(!w.backdrop_shown());
        assert_eq!(hwnd.dwm_attribute(DWMWA_SYSTEMBACKDROP_TYPE), Some(DWMSBT_NONE));
        assert_eq!(w.state.frame.get(), Frame::System);
        assert_eq!(hit_at(hwnd, caption, -8), frame::HTCAPTION, "its title bar still the system's");
        // (asked again, another material: DWM's frame extended and rendered again, DWM's own corners, the frame
        // still the system's; taken back again, none)
        w.set_backdrop(&WindowBackdrop::Acrylic);
        assert_eq!(hwnd.dwm_attribute(DWMWA_SYSTEMBACKDROP_TYPE), Some(3), "Acrylic (DWMSBT_TRANSIENTWINDOW)");
        assert_eq!(hwnd.dwm_attribute(DWMWA_NCRENDERING_ENABLED), Some(1));
        assert_eq!(hwnd.dwm_attribute(DWMWA_WINDOW_CORNER_PREFERENCE), Some(0), "DWM's own corners again");
        assert_eq!(w.backdrop_shown(), shared.desktop.transparency_effects());
        assert_eq!(w.state.frame.get(), Frame::System);
        assert_eq!(hit_at(hwnd, caption, -8), frame::HTCAPTION);
        w.set_backdrop(&WindowBackdrop::None);
        assert!(!w.backdrop_shown());
        assert_eq!(hwnd.dwm_attribute(DWMWA_SYSTEMBACKDROP_TYPE), Some(DWMSBT_NONE));
        assert_eq!(hit_at(hwnd, caption, -8), frame::HTCAPTION);
        drop(w);
        shared.close();
    }

    /// (stage 19) Picture-in-picture: the window a frameless tool window kept on top (out of the taskbar), at its
    /// place and size, no title bar; resized by the user at its aspect ratio (WM_SIZING), from an edge by Windows'
    /// own sizing (`WindowAction::Resize`); back as it was.
    #[cfg(feature = "picture-in-picture")]
    #[test]
    fn picture_in_picture_is_a_topmost_tool_window_keeping_its_aspect() {
        use crate::app::{PipChange, PipWindow, ResizeEdge};
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let mut w = open_as(&shared, WindowId::MAIN, "Resim içinde resim", |_| {}, &[]);
        let hwnd = w.hwnd();
        let (style, before) = (hwnd.style().0, hwnd.window_rect());
        assert_eq!(w.picture_in_picture_support(), PipChange::InPlace);
        let pip = PipWindow { position: Some((40, 30)), width: 320, height: 180, aspect: Some((16, 9)) };
        w.set_picture_in_picture(Some(&pip));
        pump();
        assert_eq!(hwnd.style().0 & (wm::WS_POPUP.0 | wm::WS_CAPTION.0), wm::WS_POPUP.0, "no frame");
        let ex = hwnd.ex_style().0;
        assert_ne!(ex & wm::WS_EX_TOOLWINDOW.0, 0, "out of the taskbar and Alt+Tab");
        assert_ne!(ex & wm::WS_EX_TOPMOST.0, 0, "above the other windows");
        assert_eq!(hwnd.window_rect(), sys::Rect { left: 40, top: 30, right: 360, bottom: 210 });
        assert_eq!(hwnd.client_size(), (320, 180));
        assert!(w.metrics().title_bar.is_none());
        let mut r = ::windows::Win32::Foundation::RECT { left: 0, top: 0, right: 400, bottom: 100 };
        hwnd.send(wm::WM_SIZING, frame::WMSZ_RIGHT, &raw mut r as isize);
        assert_eq!((r.left, r.top, r.right, r.bottom), (0, 0, 400, 225), "16:9 kept");
        w.window_action(WindowAction::Resize(ResizeEdge::BottomRight), 0.0, 0.0);
        assert!(sys::take_posted(hwnd, wm::WM_SYSCOMMAND).is_some_and(|m| m.wparam() == 0xF008));
        // Back: its frame, its place and size; out of the top.
        w.set_picture_in_picture(None);
        pump();
        let mask = wm::WS_OVERLAPPEDWINDOW.0 | wm::WS_POPUP.0;
        assert_eq!(hwnd.style().0 & mask, style & mask);
        assert_eq!(hwnd.ex_style().0 & (wm::WS_EX_TOOLWINDOW.0 | wm::WS_EX_TOPMOST.0), 0);
        assert_eq!(hwnd.window_rect(), before);
        assert!(w.metrics().title_bar.is_some() || w.state.frame.get() == Frame::System);
        drop(w);
        shared.close();
    }

    #[test]
    fn a_menu_bar_of_windows_own() {
        use crate::app::TrayMenuItem;
        use kompoz_ui::window::MenuItemKind;
        let item = |text: &str, kind: MenuItemKind, mnemonic: Option<char>, items: Vec<TrayMenuItem>| TrayMenuItem {
            kind,
            text: text.into(),
            enabled: true,
            mnemonic,
            shortcut: None,
            icon: None,
            items,
            placement: Default::default(),
            role: None,
        };
        let mut open_item = item("Aç", MenuItemKind::Item, Some('a'), vec![]);
        open_item.shortcut = Some((KeyModifiers::Ctrl, "o".into()));
        let mut refresh = item("Yenile", MenuItemKind::Item, None, vec![]);
        refresh.shortcut = Some((KeyModifiers::None, "F5".into()));
        refresh.icon = Some(TrayImage { width: 2, height: 2, rgba: vec![255; 16] });
        let mut wrap = item("Kaydır", MenuItemKind::Checkbox { checked: true }, None, vec![]);
        wrap.enabled = false;
        let menus = vec![
            item(
                "Dosya",
                MenuItemKind::Menu,
                Some('d'),
                vec![open_item, item("", MenuItemKind::Separator, None, vec![]), refresh],
            ),
            item(
                "Görünüm",
                MenuItemKind::Menu,
                Some('g'),
                vec![wrap, item("Koyu", MenuItemKind::RadioButton { selected: true }, None, vec![])],
            ),
        ];
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let mut w = open(&shared, WindowId::MAIN, "Menü");
        let hwnd = w.hwnd();
        events(&shared, WindowId::MAIN);
        let client = hwnd.client_size();
        // Windows' own menu bar: its menus, their items' texts (mnemonics, shortcuts), states and commands.
        assert_eq!(w.set_menu_bar(Some(&menus)), MenuBarShown::Native);
        assert!(hwnd.has_menu());
        pump();
        assert_eq!(hwnd.client_size(), client, "the client area keeps its size");
        w.with_menu(|m| {
            let (menu, _) = m.expect("the menu bar");
            let bar: Vec<String> = menu.items(&[]).into_iter().map(|i| i.0).collect();
            assert_eq!(bar, ["&Dosya", "&Görünüm"]);
            assert_eq!(
                menu.items(&[0]),
                [
                    ("&Aç\tCtrl+O".into(), false, false, 1),
                    ("-".into(), false, false, 0),
                    ("Yenile\tF5".into(), false, false, 2)
                ]
            );
            assert_eq!(menu.items(&[1]), [("Kaydır".into(), true, true, 3), ("Koyu".into(), true, false, 4)]);
        });
        events(&shared, WindowId::MAIN); // (its client area kept as the menu came: resized and back)
        // A click on an item, and its shortcut (translated by the loop): its place in the bar.
        hwnd.send(wm::WM_COMMAND, 4, 0);
        assert_eq!(events(&shared, WindowId::MAIN), [Event::MenuBarItem { window: WindowId::MAIN, path: vec![1, 1] }]);
        hwnd.post(wm::WM_KEYDOWN, 0x74, key_l(0x3F, false, false)); // (F5)
        let message = sys::take_posted(hwnd, wm::WM_KEYDOWN).expect("the key's message");
        assert!(shared.translate_accelerator(&message), "F5 is a shortcut");
        assert_eq!(events(&shared, WindowId::MAIN), [Event::MenuBarItem { window: WindowId::MAIN, path: vec![0, 2] }]);
        // With Windows' menu bar, F10 and Alt's mnemonics are Windows'.
        assert!(w.state.menu.borrow().is_some());
        // Closed and opened again: shown again; taken away: none.
        w.close_window();
        let spec = WindowSpec::main("Menü", Dp(200.0), Dp(150.0));
        drop(w.open_window(&spec, Backend::Vulkan).expect("the window again"));
        assert!(w.hwnd().has_menu());
        assert_eq!(w.set_menu_bar(None), MenuBarShown::Drawn);
        assert!(!w.hwnd().has_menu());
        drop(w);
        shared.close();
    }

    /// (stage 20) The platform's own context menu: its popup menu made of the items (texts, shortcuts after a tab,
    /// checks, disabled items, separators, a submenu; each command's path); shown after the app's turn (a posted
    /// message) and closed by Windows' cancel (`WM_CANCELMODE`, as a press elsewhere): nothing picked told back;
    /// dismissed by the app before it shows: never shown, nothing told.
    #[test]
    fn a_context_menu_of_windows_own() {
        use crate::app::TrayMenuItem;
        use kompoz_ui::window::MenuItemKind;
        let item = |text: &str, kind: MenuItemKind, items: Vec<TrayMenuItem>| TrayMenuItem {
            kind,
            text: text.into(),
            enabled: true,
            mnemonic: None,
            shortcut: None,
            icon: None,
            items,
            placement: Default::default(),
            role: None,
        };
        let mut open_item = item("Aç", MenuItemKind::Item, vec![]);
        open_item.shortcut = Some((KeyModifiers::None, "F2".into()));
        let mut hidden = item("Gizli", MenuItemKind::Checkbox { checked: true }, vec![]);
        hidden.enabled = false;
        hidden.icon = Some(TrayImage { width: 2, height: 2, rgba: vec![255; 16] });
        let items = vec![
            open_item,
            item("", MenuItemKind::Separator, vec![]),
            hidden,
            item("Sırala", MenuItemKind::Menu, vec![item("Ada göre", MenuItemKind::Item, vec![])]),
        ];
        // The popup menu as it is made.
        let model = MenuModel::of(&items, &sys::key_of_character);
        let popup = Menu::popup(&model.menus).expect("a popup menu");
        let top = popup.items(&[]);
        assert_eq!(
            top[..3],
            [("Aç\tF2".into(), false, false, 1), ("-".into(), false, false, 0), ("Gizli".into(), true, true, 2),]
        );
        // (a submenu's id is its menu's: not a command)
        assert_eq!((top[3].0.as_str(), top[3].1, top[3].2), ("Sırala", false, false));
        assert_eq!(popup.items(&[3]), [("Ada göre".into(), false, false, 3)]);
        assert_eq!(model.path_of(3), Some(&[3, 0][..]));
        drop(popup);
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let mut w = open(&shared, WindowId::MAIN, "Bağlam");
        let hwnd = w.hwnd();
        events(&shared, WindowId::MAIN);
        assert!(w.shows_context_menus(PlatformContextMenuStyle::Menu));
        assert!(!w.shows_context_menus(PlatformContextMenuStyle::FloatingToolbar));
        // Shown (its loop Windows', modal) and cancelled from another thread as it shows.
        w.show_context_menu(7, Rect::new(20.0, 30.0, 20.0, 30.0), PlatformContextMenuStyle::Menu, true, &items);
        let raw = hwnd.value();
        let canceller = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(500));
            Hwnd::from_value(raw).post(::windows::Win32::UI::WindowsAndMessaging::WM_CANCELMODE, 0, 0);
        });
        let closed: Vec<Event> = events(&shared, WindowId::MAIN)
            .into_iter()
            .filter(|e| matches!(e, Event::ContextMenuClosed { .. }))
            .collect();
        canceller.join().unwrap();
        assert_eq!(closed, [Event::ContextMenuClosed { id: 7, picked: None }]);
        // Dismissed before its message came: never shown.
        w.show_context_menu(8, Rect::new(20.0, 30.0, 20.0, 30.0), PlatformContextMenuStyle::Menu, false, &items);
        w.dismiss_context_menu(8);
        let closed =
            events(&shared, WindowId::MAIN).into_iter().filter(|e| matches!(e, Event::ContextMenuClosed { .. }));
        assert_eq!(closed.count(), 0);
        drop(w);
        shared.close();
    }

    fn pump() {
        while let Some(m) = sys::peek_message() {
            sys::dispatch(&m);
        }
    }

    /// Messages handled until `done` (at most two seconds): under wine the host's window manager answers a size or
    /// a placement asked for later than Windows, which does it at once.
    fn settle(mut done: impl FnMut() -> bool) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !done() && std::time::Instant::now() < until {
            pump();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// The window's events, without focus changes: Windows gives the focus when its foreground rules allow (a CI
    /// runner's desktop moves it at any time), and no test here is about it.
    fn events(shared: &Shared, id: WindowId) -> Vec<Event> {
        pump();
        shared
            .take_events()
            .into_iter()
            .filter(|(w, e)| *w == id && !matches!(e, Event::FocusGained | Event::FocusLost))
            .map(|(_, e)| e)
            .collect()
    }

    /// A key message's lParam: its scan code, extended or not, going up or not.
    fn key_l(scan: u32, extended: bool, up: bool) -> isize {
        let mut l = 1 | (scan << 16) | ((extended as u32) << 24);
        if up {
            l |= 3 << 30;
        }
        l as i32 as isize
    }

    #[test]
    fn windows_become_events_and_sizes() {
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let mut w = open(&shared, WindowId::MAIN, "Pencere");
        let hwnd = w.hwnd();
        let opened = events(&shared, WindowId::MAIN);
        assert!(opened.contains(&Event::Shown), "{opened:?}");
        // Its client area at its DPI's size; metrics say it.
        let scale = w.scale();
        let (cw, ch) = hwnd.client_size();
        assert_eq!((cw, ch), ((200.0 * scale).round() as i32, (150.0 * scale).round() as i32));
        assert_eq!(w.pixel_size(), (cw, ch));
        assert_eq!(w.metrics().point_to_px, 1.0);
        // Resized by the core: Resized, the new size.
        w.set_window_size(300, 220);
        let mut resized = Vec::new();
        settle(|| {
            resized.extend(events(&shared, WindowId::MAIN));
            hwnd.client_size() == (300, 220)
        });
        assert!(resized.contains(&Event::Resized), "{resized:?}");
        assert_eq!(w.pixel_size(), (300, 220));
        assert_eq!(hwnd.client_size(), (300, 220));
        // The close button: a close request, the window still there.
        hwnd.send(wm::WM_CLOSE, 0, 0);
        assert_eq!(events(&shared, WindowId::MAIN), [Event::CloseRequest]);
        assert!(hwnd.is_visible());
        // The mouse: moves, a press and its release (captured meanwhile), the wheel's notches (a precision
        // touchpad's part of one), its leaving.
        let at = |x: i32, y: i32| ((y as isize) << 16) | (x as isize & 0xffff);
        hwnd.send(wm::WM_MOUSEMOVE, 0, at(10, 20));
        hwnd.send(wm::WM_LBUTTONDOWN, 1, at(10, 20));
        hwnd.send(wm::WM_LBUTTONUP, 0, at(-5, 30));
        let (sx, sy) = hwnd.client_origin();
        hwnd.send(wm::WM_MOUSEWHEEL, 60usize << 16, at(sx + 7, sy + 8));
        hwnd.send(wm::WM_MOUSEHWHEEL, (-120i16 as u16 as usize) << 16, at(sx + 7, sy + 8));
        hwnd.send(super::WM_MOUSELEAVE, 0, 0);
        let mut mouse = events(&shared, WindowId::MAIN);
        // (The real mouse's moves over the window — on a desktop where someone moves it, as wine's runs on — aren't
        // the ones sent.)
        mouse.retain(|e| !matches!(e, Event::MouseMove { x, y, .. } if (*x, *y) != (10.0, 20.0)));
        // (Nor what a UI Automation client of the desktop's — a runner's — asks of the window meanwhile.)
        mouse.retain(|e| *e != Event::AccessibilityRequest);
        let kinds: Vec<String> =
            mouse.iter().map(|e| format!("{e:?}").split([' ', '{']).next().unwrap().to_string()).collect();
        // (The real mouse isn't over the window: Windows' own WM_MOUSELEAVE may come too.)
        assert_eq!(kinds[..6], ["MouseMove", "MouseDown", "MouseUp", "Wheel", "Wheel", "PointerLeft"], "{mouse:?}");
        assert!(kinds[6..].iter().all(|k| k == "PointerLeft"), "{mouse:?}");
        assert!(matches!(mouse[1], Event::MouseDown { x: 10.0, y: 20.0, button: MouseButton::Left, .. }));
        assert!(matches!(mouse[2], Event::MouseUp { x: -5.0, y: 30.0, .. })); // (outside: captured)
        assert!(matches!(mouse[3], Event::Wheel { x: 7.0, y: 8.0, dx: 0.0, dy: 0.5, .. }), "{:?}", mouse[3]);
        assert!(matches!(mouse[4], Event::Wheel { dx: -1.0, dy: 0.0, .. }));
        // Another window takes the mouse from a press (Windows' WM_CAPTURECHANGED, the platform's hidden window
        // capturing it here): the press is called off; the release Windows then sends is left out. The window taking
        // it again itself, or letting it go after its release, calls nothing off.
        let pressed = |e: &Event| matches!(e, Event::MouseDown { .. } | Event::MouseUp { .. } | Event::MouseCancel);
        let presses = |shared: &Rc<Shared>| -> Vec<Event> {
            events(shared, WindowId::MAIN).into_iter().filter(|e| pressed(e)).collect()
        };
        hwnd.send(wm::WM_LBUTTONDOWN, 1, at(10, 20));
        hwnd.send(wm::WM_CAPTURECHANGED, 0, hwnd.value());
        shared.helper.get().capture();
        hwnd.send(wm::WM_LBUTTONUP, 0, at(12, 20));
        sys::release_capture();
        let got = presses(&shared);
        assert!(matches!(got[..], [Event::MouseDown { button: MouseButton::Left, .. }, Event::MouseCancel]), "{got:?}");
        hwnd.send(wm::WM_RBUTTONDOWN, 2, at(10, 20));
        hwnd.send(wm::WM_RBUTTONUP, 0, at(10, 20));
        let got = presses(&shared);
        assert!(
            matches!(
                got[..],
                [
                    Event::MouseDown { button: MouseButton::Right, .. },
                    Event::MouseUp { button: MouseButton::Right, .. }
                ]
            ),
            "{got:?}"
        );
        // Minimized and restored, maximized: as Windows says, the placement with it.
        hwnd.show(wm::SW_MINIMIZE);
        assert!(events(&shared, WindowId::MAIN).contains(&Event::Minimized));
        hwnd.show(wm::SW_RESTORE);
        assert!(events(&shared, WindowId::MAIN).contains(&Event::Restored));
        w.set_placement(WindowPlacement::Maximized);
        let mut maximized = Vec::new();
        settle(|| {
            maximized.extend(events(&shared, WindowId::MAIN));
            w.window_placement() == Some(WindowPlacement::Maximized) && maximized.contains(&Event::Maximized)
        });
        assert!(maximized.contains(&Event::Maximized), "{maximized:?}");
        // (Under wine the host's window manager may give the maximized window back floating afterwards — a
        // minimized and restored one, on KWin —: the placement is Windows' to keep, CI's runner checks it.)
        if !sys::under_wine() {
            assert_eq!(w.window_placement(), Some(WindowPlacement::Maximized));
        }
        w.set_placement(WindowPlacement::Floating);
        settle(|| w.window_placement() == Some(WindowPlacement::Floating));
        assert_eq!(w.window_placement(), Some(WindowPlacement::Floating));
        // Its title, its place.
        w.set_title("Başlık");
        w.set_position(120, 90);
        assert_eq!(w.window_position(), Some((120, 90)));
        w.close_window();
        assert!(!hwnd.is_visible());
        drop(w);
        shared.close();
    }

    #[test]
    fn keys_and_characters() {
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let w = open(&shared, WindowId::MAIN, "Tuşlar");
        let hwnd = w.hwnd();
        events(&shared, WindowId::MAIN);
        // A, its character; the keypad's Enter (extended); the right Ctrl; F10 answered (no menu).
        hwnd.send(wm::WM_KEYDOWN, 0x41, key_l(0x1E, false, false));
        hwnd.send(wm::WM_CHAR, 'a' as usize, key_l(0x1E, false, false));
        hwnd.send(wm::WM_KEYUP, 0x41, key_l(0x1E, false, true));
        hwnd.send(wm::WM_KEYDOWN, 0x0D, key_l(0x1C, true, false));
        hwnd.send(wm::WM_KEYDOWN, 0x11, key_l(0x1D, true, false));
        assert_eq!(hwnd.send(wm::WM_SYSKEYDOWN, 0x79, key_l(0x44, false, false)), 0);
        // A character beyond the BMP in its two halves; a control character left out.
        hwnd.send(wm::WM_CHAR, 0xD83D, 0);
        hwnd.send(wm::WM_CHAR, 0xDE00, 0);
        hwnd.send(wm::WM_CHAR, 0x08, 0);
        let got = events(&shared, WindowId::MAIN);
        let keys: Vec<(bool, Key)> = got
            .iter()
            .filter_map(|e| match e {
                Event::KeyDown { key, .. } => Some((true, *key)),
                Event::KeyUp { key, .. } => Some((false, *key)),
                _ => None,
            })
            .collect();
        assert_eq!(
            keys,
            [(true, Key::A), (false, Key::A), (true, Key::NumPadEnter), (true, Key::CtrlRight), (true, Key::F10)]
        );
        let texts: Vec<&str> =
            got.iter().filter_map(|e| if let Event::Text(t) = e { Some(t.as_str()) } else { None }).collect();
        assert_eq!(texts, ["a", "😀"]);
        // (The keys held as the messages were sent: none.)
        assert!(got.iter().all(|e| e.modifiers().is_none_or(|m| m == KeyModifiers::None)));
        drop(w);
        shared.close();
    }

    /// A test's pointer reports, what WM_POINTER messages sent to a window are read with (the seam: wine's user32
    /// reports no pens or touch screens of its own): each pointer's device, the touch frame, the pen's report, the
    /// histories; how many frames were done with.
    #[derive(Default)]
    struct Reports {
        kinds: RefCell<std::collections::HashMap<u32, pointer::Kind>>,
        frame: RefCell<Vec<POINTER_TOUCH_INFO>>,
        pen: RefCell<Option<POINTER_PEN_INFO>>,
        history: RefCell<std::collections::HashMap<u32, Vec<POINTER_INFO>>>,
        skipped: Cell<u32>,
    }

    impl pointer::Source for Reports {
        fn kind(&self, id: u32) -> pointer::Kind {
            self.kinds.borrow().get(&id).copied().unwrap_or(pointer::Kind::Other)
        }
        fn touch_frame(&self, _: u32) -> Vec<POINTER_TOUCH_INFO> {
            self.frame.borrow().clone()
        }
        fn pen(&self, _: u32) -> Option<POINTER_PEN_INFO> {
            *self.pen.borrow()
        }
        fn history(&self, id: u32, count: u32) -> Vec<POINTER_INFO> {
            self.history.borrow().get(&id).map(|h| h.iter().take(count as usize).copied().collect()).unwrap_or_default()
        }
        fn device_rects(&self, _: ::windows::Win32::Foundation::HANDLE) -> Option<([i32; 4], [i32; 4])> {
            None
        }
        fn skip_frame(&self, _: u32) {
            self.skipped.set(self.skipped.get() + 1);
        }
    }

    /// The events with their times left out (the platform's clock's at the message).
    fn timeless(events: Vec<Event>) -> Vec<Event> {
        events
            .into_iter()
            .map(|e| match e {
                Event::TouchDown { pointer, x, y, .. } => Event::TouchDown { pointer, x, y, time: 0 },
                Event::TouchUp { pointer, x, y, .. } => Event::TouchUp { pointer, x, y, time: 0 },
                Event::TouchMoves { moves, .. } => Event::TouchMoves { moves, time: 0 },
                Event::History { pointer, samples } => {
                    Event::History { pointer, samples: samples.into_iter().map(|(x, y, _)| (x, y, 0)).collect() }
                }
                Event::Stylus { pointer, eraser, x, y, down, pressure, buttons, .. } => {
                    Event::Stylus { pointer, eraser, x, y, down, pressure, buttons, time: 0 }
                }
                e => e,
            })
            .filter(|e| !matches!(e, Event::MouseMove { .. } | Event::PointerLeft)) // (the real mouse's, under wine)
            .collect()
    }

    #[test]
    fn pens_and_fingers_become_events() {
        use ::windows::Win32::Foundation::POINT;
        use ::windows::Win32::UI::Input::Pointer::POINTER_FLAGS;
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let w = open(&shared, WindowId::MAIN, "Kalem");
        let hwnd = w.handle();
        let reports = Rc::new(Reports::default());
        w.pointer_input().set_source(reports.clone());
        events(&shared, WindowId::MAIN);
        let (ox, oy) = hwnd.client_origin();
        const DOWN: u32 = pointer::flag::DOWN | pointer::flag::INRANGE | pointer::flag::INCONTACT;
        const MOVE: u32 = pointer::flag::UPDATE | pointer::flag::INRANGE | pointer::flag::INCONTACT;
        const UP: u32 = pointer::flag::UP | pointer::flag::INRANGE;
        let info = |id: u32, frame: u32, flags: u32, x: i32, y: i32, ms: u32| POINTER_INFO {
            pointerType: wm::PT_TOUCH,
            pointerId: id,
            frameId: frame,
            pointerFlags: POINTER_FLAGS(flags),
            ptPixelLocation: POINT { x: ox + x, y: oy + y },
            dwTime: ms,
            historyCount: 1,
            ..Default::default()
        };
        let touch = |info: POINTER_INFO| POINTER_TOUCH_INFO { pointerInfo: info, ..Default::default() };
        reports.kinds.borrow_mut().extend([(5, pointer::Kind::Touch), (6, pointer::Kind::Touch)]);
        // Two fingers down in a frame (each one's message: the frame once).
        *reports.frame.borrow_mut() = vec![touch(info(5, 1, DOWN, 10, 20, 100)), touch(info(6, 1, DOWN, 30, 40, 100))];
        assert_eq!(hwnd.send(wm::WM_POINTERDOWN, 5, 0), 0);
        hwnd.send(wm::WM_POINTERDOWN, 6, 0);
        // Both move, the first through a point between.
        let mut moved = info(5, 2, MOVE, 12, 22, 116);
        moved.historyCount = 2;
        *reports.frame.borrow_mut() = vec![touch(moved), touch(info(6, 2, MOVE, 31, 40, 116))];
        reports.history.borrow_mut().insert(5, vec![moved, info(5, 0, MOVE, 11, 21, 108)]);
        hwnd.send(wm::WM_POINTERUPDATE, 5, 0);
        // The first lifted; the second's capture lost: called off.
        *reports.frame.borrow_mut() = vec![touch(info(5, 3, UP, 12, 22, 132)), touch(info(6, 3, MOVE, 31, 40, 132))];
        hwnd.send(wm::WM_POINTERUP, 5, 0);
        hwnd.send(wm::WM_POINTERLEAVE, 5, 0);
        hwnd.send(wm::WM_POINTERCAPTURECHANGED, 6, 0);
        assert_eq!(
            timeless(events(&shared, WindowId::MAIN)),
            [
                Event::TouchDown { pointer: 6, x: 10.0, y: 20.0, time: 0 },
                Event::TouchDown { pointer: 7, x: 30.0, y: 40.0, time: 0 },
                Event::History { pointer: 6, samples: vec![(11.0, 21.0, 0)] },
                Event::TouchMoves { moves: vec![(6, 12.0, 22.0), (7, 31.0, 40.0)], time: 0 },
                Event::TouchUp { pointer: 6, x: 12.0, y: 22.0, time: 0 },
                Event::TouchCancel,
            ]
        );
        assert_eq!(reports.skipped.get(), 4); // (each frame's messages after the one handled dropped)
        // A pen hovering with its barrel button, touching at half its pressure, leaving.
        reports.kinds.borrow_mut().insert(9, pointer::Kind::Pen);
        let pen = |flags: u32, pressure: u32| POINTER_PEN_INFO {
            pointerInfo: POINTER_INFO { pointerType: wm::PT_PEN, ..info(9, 0, flags, 50, 60, 200) },
            penFlags: wm::PEN_FLAG_BARREL,
            penMask: wm::PEN_MASK_PRESSURE,
            pressure,
            ..Default::default()
        };
        *reports.pen.borrow_mut() = Some(pen(pointer::flag::INRANGE | pointer::flag::UPDATE, 0));
        hwnd.send(wm::WM_POINTERENTER, 9, 0);
        assert!(w.state.pointer.pen_near());
        *reports.pen.borrow_mut() = Some(pen(DOWN, 512));
        hwnd.send(wm::WM_POINTERDOWN, 9, 0);
        hwnd.send(wm::WM_POINTERLEAVE, 9, 0);
        let stylus = |down, pressure| Event::Stylus {
            pointer: 10,
            eraser: false,
            x: 50.0,
            y: 60.0,
            down,
            pressure,
            buttons: 1,
            time: 0,
        };
        assert_eq!(
            timeless(events(&shared, WindowId::MAIN)),
            [stylus(false, 0.0), stylus(true, 0.5), Event::StylusLeft { pointer: 10 }]
        );
        // The mouse's pointer messages are Windows' (its mouse messages follow them); those it makes of a pen or a
        // finger are left out.
        reports.kinds.borrow_mut().insert(1, pointer::Kind::Mouse);
        hwnd.send(wm::WM_POINTERUPDATE, 1, 0);
        let at = |x: i32, y: i32| ((y as isize) << 16) | (x as isize & 0xffff);
        sys::set_message_extra_info(0xFF51_5780u32 as i32 as isize); // (a finger's mouse message)
        let made = pointer::made_of_a_pen_or_a_finger(sys::message_extra_info());
        hwnd.send(wm::WM_LBUTTONDOWN, 1, at(3, 4));
        hwnd.send(wm::WM_LBUTTONUP, 0, at(3, 4));
        sys::set_message_extra_info(0);
        let left_out = timeless(events(&shared, WindowId::MAIN));
        if made {
            assert_eq!(left_out, [], "the mouse messages made of a finger");
        } else {
            eprintln!("(no SetMessageExtraInfo here: the signature's check is the pure test's)");
        }
        // A touch activates the window, unless it isn't to take the focus.
        assert_eq!(hwnd.send(wm::WM_POINTERACTIVATE, 5, 0), wm::PA_ACTIVATE as isize);
        // DirectManipulation's viewport where COM has it (wine's partial one may refuse): a hit test of no
        // touchpad's contact is Windows' own.
        eprintln!("(DirectManipulation {})", if w.state.manipulation.borrow().is_some() { "made" } else { "not here" });
        hwnd.send(wm::DM_POINTERHITTEST, 77, 0);
        assert_eq!(timeless(events(&shared, WindowId::MAIN)), []);
        drop(w);
        shared.close();
    }

    #[test]
    fn several_windows_each_their_events() {
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let a = open(&shared, WindowId::MAIN, "Bir");
        let b = open(&shared, WindowId(7), "İki");
        shared.take_events();
        b.hwnd().send(wm::WM_CLOSE, 0, 0);
        a.hwnd().send(wm::WM_PAINT, 0, 0);
        shared.push(Route::All, Event::Wake);
        pump();
        let all = shared.take_events();
        assert!(all.contains(&(WindowId(7), Event::CloseRequest)));
        assert!(all.contains(&(WindowId::MAIN, Event::Exposed)));
        assert!(all.contains(&(WindowId::MAIN, Event::Wake)) && all.contains(&(WindowId(7), Event::Wake)));
        assert!(!all.contains(&(WindowId::MAIN, Event::CloseRequest)));
        drop(b);
        assert_eq!(shared.windows.borrow().len(), 1);
        drop(a);
        shared.close();
    }

    #[test]
    fn the_clipboard_both_ways() {
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let owner = shared.helper.get();
        let image = ImageBitmap::from_pixels(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 128]).unwrap();
        let entry = ClipEntry::new(vec![
            ClipItem::with_html_text("kalın yazı", "<b>kalın</b> yazı"),
            ClipItem::with_image(image),
            ClipItem::of(vec![(
                "application/x-kompoz-meyve".into(),
                ClipValue::Bytes(std::rc::Rc::from(&[1u8, 2, 3][..])),
            )]),
        ]);
        shared.clipboard.set(owner, Some(entry.clone()));
        // The app's own, as it put it there.
        let own = shared.clipboard.entry(owner).expect("the app's entry");
        assert!(own.read_plain_text().is_some());
        // As another app reads it: each format rendered by the owner as it is asked for.
        let other = super::super::clipboard::clip_entry(shared.clipboard.formats, Hwnd::NONE).expect("an entry");
        let types = other.clip_metadata().mime_types().to_vec();
        for t in ["text/plain", "text/html", "image/png", "application/x-kompoz-meyve"] {
            assert!(types.iter().any(|x| x == t), "{t} in {types:?}");
        }
        assert_eq!(other.read_plain_text().as_deref(), Some("kalın yazı"));
        assert_eq!(other.items()[0].html_text().as_deref(), Some("<b>kalın</b> yazı"));
        let png = other.items()[0].bytes("image/png").expect("the image");
        let back = kompoz_graphics::decode_to_image_bitmap(&png).unwrap();
        assert_eq!(back.pixels().as_slice(), [255, 0, 0, 255, 0, 0, 255, 128]);
        assert_eq!(other.items()[0].bytes("application/x-kompoz-meyve").as_deref(), Some(&[1u8, 2, 3][..]));
        // Files: a DROPFILES, read back as their paths.
        shared.clipboard.set(owner, Some(ClipEntry::with_files(vec!["C:\\Users\\kasim\\Görüntü 1.png".into()])));
        let files = super::super::clipboard::clip_entry(shared.clipboard.formats, Hwnd::NONE).expect("files");
        assert_eq!(files.files(), ["C:\\Users\\kasim\\Görüntü 1.png"]);
        // A sensitive entry: marked for the clipboard's history and monitors.
        let secret = ClipEntry::with_metadata(
            vec![ClipItem::with_text("parola")],
            kompoz_ui::clipboard::ClipMetadata::new(vec!["text/plain".into()]).with_sensitive(true),
        );
        shared.clipboard.set(owner, Some(secret));
        let read = super::super::clipboard::clip_entry(shared.clipboard.formats, Hwnd::NONE).expect("the secret");
        assert!(read.clip_metadata().is_sensitive());
        // Emptied: nothing.
        shared.clipboard.set(owner, None);
        assert!(super::super::clipboard::clip_entry(shared.clipboard.formats, Hwnd::NONE).is_none());
        shared.close();
    }

    /// Aligned windows placed in the monitor's work area (before a window is open: the primary one's); a window moved
    /// by someone else tells its core (its state follows at the step); a window that doesn't take the focus still on
    /// the taskbar; a window's icons made at the sizes Windows shows at its DPI.
    #[test]
    fn windows_in_the_work_area_followed_on_the_taskbar() {
        let _work_area = WORK_AREA.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let unopened = Win32Window::new(&shared, WindowId(3));
        let work = sys::primary_monitor().expect("a monitor").work;
        assert_eq!(unopened.screen_area(), Some((work.left, work.top, work.width(), work.height())));
        drop(unopened);
        let mut w = open_as(&shared, WindowId::MAIN, "Kımıldayan", |s| s.focusable = false, &[]);
        let hwnd = w.hwnd();
        assert!(w.screen_area().is_some_and(|(_, _, aw, ah)| aw > 0 && ah > 0));
        assert_ne!(hwnd.ex_style().0 & wm::WS_EX_APPWINDOW.0, 0, "on the taskbar");
        shared.take_events();
        // Moved by another app: a wake, its place as Windows has it.
        hwnd.set_pos(None, 140, 110, 0, 0, wm::SWP_NOSIZE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE);
        let mut moved = Vec::new();
        settle(|| {
            moved.extend(events(&shared, WindowId::MAIN));
            w.window_position() == Some((140, 110)) && moved.contains(&Event::Wake)
        });
        assert!(moved.contains(&Event::Wake), "{moved:?}");
        assert_eq!(w.window_position(), Some((140, 110)));
        // Its icons: a small and a big one from a 64 px picture.
        let picture = TrayImage { width: 64, height: 64, rgba: [255, 0, 0, 255].repeat(64 * 64) };
        w.set_icon(Some(&picture));
        let (small, big) = (hwnd.send(wm::WM_GETICON, 0, 0), hwnd.send(wm::WM_GETICON, 1, 0));
        assert!(small != 0 && big != 0 && small != big, "{small:#x} {big:#x}");
        w.set_icon(None);
        assert_eq!(hwnd.send(wm::WM_GETICON, 1, 0), 0, "the program's (the class's) again");
        drop(w);
        shared.close();
    }

    /// A tray icon's panel (`WindowSpec::popup`): a `WS_POPUP` tool window kept on top
    /// (no frame: its client area all of it), at its anchor's monitor's work area's edge nearer the anchor, along
    /// it at the anchor (resized: placed again, a bottom one growing upwards).
    #[test]
    fn a_tray_panel_is_a_topmost_tool_window_at_its_anchor() {
        use kompoz_ui::window::WindowPopup;
        let _work_area = WORK_AREA.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let monitor = sys::primary_monitor().expect("a monitor");
        let rect = |r: sys::Rect| IntRect::new(r.left, r.top, r.right, r.bottom);
        // (the taskbar's corner: the bottom right of the primary monitor)
        let anchor = IntOffset { x: monitor.rect.right - 20, y: monitor.rect.bottom - 10 };
        let popup = WindowPopup { anchor: Some(anchor), dismiss_on_focus_loss: true, focus_on_hover: true };
        let mut w = open_as(&shared, WindowId::MAIN, "Panel", |s| s.popup = Some(popup), &[]);
        let hwnd = w.hwnd();
        assert_eq!(hwnd.style().0 & (wm::WS_POPUP.0 | wm::WS_CAPTION.0), wm::WS_POPUP.0, "no frame");
        let ex = hwnd.ex_style().0;
        assert_ne!(ex & wm::WS_EX_TOOLWINDOW.0, 0, "out of the taskbar and Alt+Tab");
        assert_ne!(ex & wm::WS_EX_TOPMOST.0, 0, "above the other windows");
        let scale = hwnd.dpi() as f64 / 96.0;
        let size = |dp: f64| (dp * scale).round() as i32;
        assert_eq!(w.pixel_size(), (size(200.0), size(150.0)), "its client area all of it");
        let placed = |w: &Win32Window| {
            let r = w.hwnd().window_rect();
            let size = IntSize::new(r.width(), r.height());
            let to = crate::app::popup_position(anchor, rect(monitor.rect), rect(monitor.work), size);
            (r.left, r.top) == (to.x, to.y) && r.right <= monitor.work.right && r.bottom <= monitor.work.bottom
        };
        assert!(placed(&w), "at the work area's bottom right: {:?} in {:?}", hwnd.window_rect(), monitor.work);
        w.set_window_size(size(200.0), size(300.0));
        assert!(placed(&w), "grown upwards: {:?}", hwnd.window_rect());
        // (focus_on_hover's foreground, which the tests running beside this one would take and give: in
        // tests/win32_windows.rs, a process of its own)
        drop(w);
        shared.close();
    }

    /// (stage 21) A reserving layer is an appbar (`ABM_NEW`) that tells the shell of its activations and moves
    /// (`ABM_ACTIVATE`, `ABM_WINDOWPOSCHANGED`: no return to see) and is no appbar once its window is destroyed — by
    /// its closing (`ABM_REMOVE` first) or by other means (its `WM_DESTROY`): its room the other windows' again. Where
    /// the shell takes no appbar (none to ask), said so.
    #[test]
    fn a_destroyed_appbar_gives_its_room_back() {
        use kompoz_graphics::LayoutDirection;
        use kompoz_ui::window::WindowLayer;
        let _work_area = WORK_AREA.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let mut asked = WindowLayer::default();
        asked.reserve_space = true;
        asked.keyboard = LayerKeyboard::None;
        let layer = LayerSpec::resolved(&asked, LayoutDirection::Ltr);
        let w = open_as(&shared, WindowId::MAIN, "Appbar", |s| s.layer = Some(layer), &[]);
        if w.state.appbar.get().is_none() {
            eprintln!("skipped: the shell took no appbar");
            return;
        }
        let hwnd = w.hwnd();
        // (its activation and its moves told the shell: nothing to see but that nothing breaks)
        hwnd.set_pos(None, 0, 0, 0, 0, wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE);
        pump();
        assert!(w.state.appbar.get().is_some(), "still an appbar");
        hwnd.destroy();
        pump();
        assert_eq!(w.state.appbar.get(), None, "no appbar once destroyed: its room given back");
    }

    /// (stage 20) A layer (`WindowSpec::layer`): a `WS_POPUP` tool window, topmost from `Top` up and never activated
    /// where it takes no keyboard, along its anchor's edge of the primary monitor's work area (a `Bottom` one not
    /// topmost). (An appbar's room is the shell's: tried by hand.)
    #[test]
    fn a_layer_is_a_tool_window_along_its_anchor() {
        use kompoz_graphics::LayoutDirection;
        use kompoz_ui::window::{LayerAnchor, WindowLayer};
        let _work_area = WORK_AREA.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let monitor = sys::primary_monitor().expect("a monitor");
        let mut asked = WindowLayer::default();
        asked.anchor = LayerAnchor::Bottom;
        asked.keyboard = LayerKeyboard::None;
        let layer = LayerSpec::resolved(&asked, LayoutDirection::Ltr);
        let w = open_as(&shared, WindowId::MAIN, "Layer", |s| s.layer = Some(layer), &[]);
        let hwnd = w.hwnd();
        assert_eq!(hwnd.style().0 & (wm::WS_POPUP.0 | wm::WS_CAPTION.0), wm::WS_POPUP.0, "no frame");
        let ex = hwnd.ex_style().0;
        assert_ne!(ex & wm::WS_EX_TOOLWINDOW.0, 0, "out of the taskbar and Alt+Tab");
        assert_ne!(ex & wm::WS_EX_TOPMOST.0, 0, "the Top level is above the other windows");
        assert_ne!(ex & wm::WS_EX_NOACTIVATE.0, 0, "no keyboard: never activated");
        let r = hwnd.window_rect();
        assert_eq!((r.left, r.right, r.bottom), (monitor.work.left, monitor.work.right, monitor.work.bottom));
        drop(w);
        let mut asked = WindowLayer::default();
        asked.level = LayerLevel::Bottom;
        let layer = LayerSpec::resolved(&asked, LayoutDirection::Ltr);
        let w = open_as(&shared, WindowId::MAIN, "Layer", |s| s.layer = Some(layer), &[]);
        assert_eq!(w.hwnd().ex_style().0 & wm::WS_EX_TOPMOST.0, 0, "the Bottom level is not");
        // (a plain visible window of the test's own, shown without activating it, which the layer must stay below:
        // opened after it, since wine orders its windows as the X server stacks them when they map, the later one
        // on top, without a WM_WINDOWPOSCHANGING to the layer)
        let control = open_as(&shared, WindowId(9), "Control", |s| s.focusable = false, &[]);
        // (at the bottom as it opens; raised, it goes back: below the control window, and no window seen is below it,
        // the desktop's own windows aside, which Windows keeps below every other)
        let hwnd = w.hwnd();
        let chain = |when: &str| {
            eprintln!("z-order below the Bottom layer {when}:");
            for b in hwnd.chain_below() {
                let (class, visible, cloaked, shell) = (&b.class, b.visible, b.cloaked, b.shell);
                eprintln!("  {class:?} visible={visible} cloaked={cloaked} shell_window={shell}");
            }
        };
        chain("at open");
        assert!(control.hwnd().is_above(hwnd), "opened below the control window");
        assert_eq!(hwnd.seen_below(), Vec::<String>::new(), "opened at the bottom");
        hwnd.set_pos(Some(wm::HWND_TOP.0 as isize), 0, 0, 0, 0, wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOACTIVATE);
        chain("after a raise");
        assert!(control.hwnd().is_above(hwnd), "raised, still below the control window");
        assert_eq!(hwnd.seen_below(), Vec::<String>::new(), "still at the bottom");
        drop(w);
        drop(control);
        // A corner at its content's start: the top left, then (laid out right to left now) moved to the top right,
        // the same window.
        let mut asked = WindowLayer::default();
        asked.anchor = LayerAnchor::TopStart;
        let mut w = open_as(&shared, WindowId::MAIN, "Layer", |s| s.layer = Some(layer_of(asked)), &[]);
        let hwnd = w.hwnd();
        let r = hwnd.window_rect();
        assert_eq!((r.left, r.top), (monitor.work.left, monitor.work.top), "at the start: the left");
        w.place_layer(&LayerSpec::resolved(&asked, LayoutDirection::Rtl));
        let r = w.hwnd().window_rect();
        assert_eq!(w.hwnd(), hwnd, "the same window");
        assert_eq!((r.right, r.top), (monitor.work.right, monitor.work.top), "right to left: the right");
        drop(w);
        shared.close();
    }

    /// (stage 21) A layer that took the keyboard gives the foreground back, as it closes, to the window that had it
    /// before (here a control window of the test's own), never to a layer that takes no keyboard (the panel, topmost,
    /// right below it in the z-order: what Windows itself activates in its place, `WS_EX_NOACTIVATE` or not); a
    /// click never activates that one (`WM_MOUSEACTIVATE`'s `MA_NOACTIVATE`). The foreground printed at each step.
    #[test]
    fn a_closing_keyboard_layer_gives_the_foreground_back_not_to_a_panel() {
        use kompoz_ui::window::{LayerAnchor, WindowLayer};
        // (the foreground followed step by step: no other test's window on the desktop meanwhile, which a plain
        // window, shown activated, would take from the test's)
        crate::windows::test_desktop::alone();
        let shared = Shared::connect(WindowId::MAIN).expect("the platform");
        let named = |h: Option<Hwnd>, ours: &[(&str, Hwnd)]| match h {
            None => "none".to_string(),
            Some(h) => match ours.iter().find(|(_, o)| *o == h) {
                Some((name, _)) => format!("{name} {:#x} ({})", h.value(), h.class_name()),
                None => format!("another {:#x} ({})", h.value(), h.class_name()),
            },
        };
        // (under wine on a Wayland desktop the compositor activates a window it maps a little later: the foreground
        // waited for until it holds for a while)
        let steady = |held: &dyn Fn() -> bool| {
            settle(held);
            let until = std::time::Instant::now() + std::time::Duration::from_millis(300);
            while held() && std::time::Instant::now() < until {
                pump();
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            settle(held);
        };
        let mut control = open_as(&shared, WindowId(9), "Control", |_| {}, &[]);
        control.to_front();
        steady(&|| control.hwnd().is_foreground());
        let mut ours = vec![("control", control.hwnd())];
        eprintln!("foreground with the control window open: {}", named(Hwnd::foreground(), &ours));
        if !control.hwnd().is_foreground() {
            // (Windows' foreground rules: a process not started by the foreground one, a desktop of a CI runner's;
            // `KOMPOZ_REQUIRE_FOREGROUND=1`, a run by hand from the terminal in front, fails instead)
            let why = "the control window couldn't take the foreground: nothing to give back to";
            assert!(std::env::var("KOMPOZ_REQUIRE_FOREGROUND").as_deref() != Ok("1"), "{why}");
            eprintln!("SKIPPED: {why}; the foreground isn't checked here (KOMPOZ_REQUIRE_FOREGROUND=1 fails instead)");
            drop(control);
            shared.close();
            return;
        }
        let mut asked = WindowLayer::default();
        asked.anchor = LayerAnchor::Bottom;
        asked.keyboard = LayerKeyboard::None;
        let panel = open_as(&shared, WindowId::MAIN, "Panel", |s| s.layer = Some(layer_of(asked)), &[]);
        ours.push(("panel", panel.hwnd()));
        eprintln!("foreground with the None panel open: {}", named(Hwnd::foreground(), &ours));
        assert!(control.hwnd().is_foreground(), "a None layer takes nothing as it opens");
        // A click on the panel: not activated.
        let hit = (frame::HTCLIENT as usize) | ((wm::WM_LBUTTONDOWN as usize) << 16);
        let answer = panel.hwnd().send(wm::WM_MOUSEACTIVATE, panel.hwnd().value() as usize, hit as isize);
        assert_eq!(answer, wm::MA_NOACTIVATE as isize, "a click doesn't activate a None layer");
        let mut asked = WindowLayer::default();
        asked.anchor = LayerAnchor::Center;
        asked.keyboard = LayerKeyboard::Exclusive;
        let mut launcher = open_as(&shared, WindowId(4), "Launcher", |s| s.layer = Some(layer_of(asked)), &[]);
        let hwnd = launcher.hwnd();
        ours.push(("launcher", hwnd));
        settle(|| hwnd.is_foreground());
        eprintln!("foreground with the Exclusive launcher open: {}", named(Hwnd::foreground(), &ours));
        let order: Vec<String> =
            hwnd.below().filter(|h| h.is_visible()).take(4).map(|h| named(Some(h), &ours)).collect();
        eprintln!("visible windows below the launcher: {order:?}");
        assert!(hwnd.is_foreground(), "an Exclusive layer takes the foreground as it opens");
        launcher.close_window();
        settle(|| Hwnd::foreground().is_some_and(|f| f != hwnd));
        let after = Hwnd::foreground();
        eprintln!("foreground with the launcher closed: {}", named(after, &ours));
        assert_ne!(panel.hwnd().ex_style().0 & wm::WS_EX_NOACTIVATE.0, 0, "the panel still WS_EX_NOACTIVATE");
        assert_ne!(after, Some(panel.hwnd()), "never the None panel");
        assert_eq!(after, Some(control.hwnd()), "back to the window that had it before");
        drop(launcher);
        // An OnDemand launcher clicked (its WM_MOUSEACTIVATE, then the activation Windows gives it), then closed,
        // another window of the test's above the control window then (below the panel): not the nearest window below
        // that takes the foreground, the one that had it.
        let other = open_as(&shared, WindowId(6), "Other", |_| {}, &[]);
        ours.push(("other", other.hwnd()));
        steady(&|| other.hwnd().is_foreground());
        control.to_front();
        steady(&|| control.hwnd().is_foreground());
        let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOACTIVATE;
        other.hwnd().set_pos(Some(wm::HWND_TOP.0 as isize), 0, 0, 0, 0, flags);
        settle(|| other.hwnd().is_above(control.hwnd()));
        assert!(control.hwnd().is_foreground(), "the control window has the foreground again");
        assert!(other.hwnd().is_above(control.hwnd()), "the other window above it");
        let mut asked = WindowLayer::default();
        asked.anchor = LayerAnchor::Center;
        asked.keyboard = LayerKeyboard::OnDemand;
        let mut launcher = open_as(&shared, WindowId(5), "Launcher", |s| s.layer = Some(layer_of(asked)), &[]);
        let hwnd = launcher.hwnd();
        ours.push(("on-demand launcher", hwnd));
        eprintln!("foreground with the OnDemand launcher open: {}", named(Hwnd::foreground(), &ours));
        assert!(control.hwnd().is_foreground(), "an OnDemand layer takes nothing as it opens");
        assert_eq!(hwnd.send(wm::WM_MOUSEACTIVATE, hwnd.value() as usize, hit as isize), wm::MA_ACTIVATE as isize);
        hwnd.set_foreground();
        settle(|| hwnd.is_foreground());
        eprintln!("foreground with the OnDemand launcher clicked: {}", named(Hwnd::foreground(), &ours));
        let order: Vec<String> =
            hwnd.below().filter(|h| h.is_visible()).take(4).map(|h| named(Some(h), &ours)).collect();
        eprintln!("visible windows below the OnDemand launcher: {order:?}");
        assert!(hwnd.is_foreground(), "clicked: it takes the keyboard");
        launcher.close_window();
        settle(|| Hwnd::foreground().is_some_and(|f| f != hwnd));
        let after = Hwnd::foreground();
        eprintln!("foreground with the OnDemand launcher closed: {}", named(after, &ours));
        assert_eq!(after, Some(control.hwnd()), "back to the window it was clicked from, not the other");
        drop(launcher);
        drop(other);
        drop(panel);
        drop(control);
        shared.close();
    }

    fn layer_of(asked: kompoz_ui::window::WindowLayer) -> LayerSpec {
        LayerSpec::resolved(&asked, kompoz_graphics::LayoutDirection::Ltr)
    }
}
