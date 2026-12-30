//! Win32 as the Windows platform uses it, through the `windows` crate's bindings, made safe here (Linux's `sys` and
//! FFI modules' counterpart): wide strings, events and high-resolution timers, the thread's message queue and the
//! wait on it, the console (Ctrl+C, a GUI program's parent's console), the process's DPI awareness, the window class
//! and its windows (a window's messages handed to a [`WindowHandler`] of the platform's, a panic in it carried out of
//! the window procedure and resumed on the loop), monitors, the keyboard's state and layout, cursors and icons, the
//! clipboard's formats and memory, the registry, power requests, the shell, message boxes, the media devices.
//!
//! A window's handle ([`Hwnd`]) is a plain value: Win32 checks the handles it is given, so a call on a window gone
//! fails (and does nothing) rather than touching freed memory. The one module of the platform with `unsafe` code
//! besides the Vulkan surface's and WinHTTP's: each block says why it holds.

#![allow(unsafe_code)]

use ::windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW, CR_SUCCESS,
};
use ::windows::Win32::Foundation::GlobalFree;
use ::windows::Win32::Foundation::{
    CloseHandle, GetLastError, HANDLE, HGLOBAL, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_OBJECT_0, WPARAM,
};
use ::windows::Win32::Graphics::Dwm::{DWMWINDOWATTRIBUTE, DwmSetWindowAttribute};
use ::windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DEVMODEW, DIB_RGB_COLORS, DeleteObject,
    ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW, HBITMAP, HGDIOBJ, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MONITORINFOEXW, MonitorFromPoint, MonitorFromWindow, ScreenToClient,
    ValidateRect,
};
use ::windows::Win32::Media::Audio::waveInGetNumDevs;
use ::windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use ::windows::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, CTRL_BREAK_EVENT, CTRL_C_EVENT, GetStdHandle, STD_ERROR_HANDLE,
    SetConsoleCtrlHandler, SetStdHandle,
};
use ::windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardFormatNameW, GetClipboardOwner,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use ::windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use ::windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use ::windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};
use ::windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use ::windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CancelWaitableTimer, CreateEventW, CreateWaitableTimerExW, INFINITE,
    SetEvent, SetWaitableTimer, TIMER_ALL_ACCESS,
};
use ::windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardLayout, GetKeyboardState, HKL, MAP_VIRTUAL_KEY_TYPE, MapVirtualKeyExW, ReleaseCapture,
    SetCapture, TME_LEAVE, TRACKMOUSEEVENT, ToUnicodeEx, TrackMouseEvent,
};
use ::windows::Win32::UI::Input::{GetRawInputDeviceList, RAWINPUTDEVICELIST, RIM_TYPEKEYBOARD};
use ::windows::Win32::UI::Shell::ShellExecuteW;
use ::windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyWindow, DispatchMessageW, GWL_EXSTYLE, GWL_STYLE, GWLP_USERDATA, GetClientRect, GetCursorPos,
    GetForegroundWindow, GetMessageExtraInfo, GetSystemMetrics, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect,
    HCURSOR, HICON, HWND_NOTOPMOST, HWND_TOPMOST, ICONINFO, IsIconic, IsWindowVisible, IsZoomed, KillTimer,
    LoadCursorW, LoadIconW, MB_ICONERROR, MB_OK, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
    PeekMessageW, PostMessageW, QS_ALLINPUT, RegisterClassExW, SET_WINDOW_POS_FLAGS, SHOW_WINDOW_CMD, SM_DIGITIZER,
    SM_MOUSEPRESENT, SW_SHOWNORMAL, SYSTEM_METRICS_INDEX, SendMessageW, SetCursor, SetForegroundWindow, SetTimer,
    SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, WDA_EXCLUDEFROMCAPTURE,
    WDA_MONITOR, WDA_NONE, WINDOW_EX_STYLE, WINDOW_STYLE, WINDOWPLACEMENT, WM_NCCREATE, WM_NCDESTROY, WNDCLASSEXW,
    WindowFromPoint,
};
use ::windows::core::{BOOL, GUID, PCWSTR};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

// (Wide strings, errors, the AppUserModelID, the debugger's output, panics kept out of Win32's frames, wine:
// kompoz-platform-sys's, which the KompozR libraries' Windows backends use too.)
pub use kompoz_platform_sys::windows::sys::*;

// ---- Events, timers, the wait -----------------------------------------------------------------------------------

/// A kernel object's handle, closed when it goes. Kernel handles are the process's, usable from any thread.
#[derive(Debug)]
struct OwnedHandle(HANDLE);

// SAFETY: a kernel object's handle is a process-wide value; the functions called on it (SetEvent, the waits,
// SetWaitableTimer) are thread-safe.
unsafe impl Send for OwnedHandle {}
// SAFETY: as above: shared use only calls thread-safe functions.
unsafe impl Sync for OwnedHandle {}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle is ours (made by CreateEventW / CreateWaitableTimerExW) and closed once, here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// An auto-reset event: set from any thread, it wakes one wait and resets.
#[derive(Clone, Debug)]
pub struct EventHandle(Arc<OwnedHandle>);

impl EventHandle {
    /// A new event, not set; none if the system can't make one.
    pub fn new() -> Option<EventHandle> {
        // SAFETY: no attributes, no name: an anonymous auto-reset event.
        let handle = unsafe { CreateEventW(None, false, false, PCWSTR::null()) }.ok()?;
        Some(EventHandle(Arc::new(OwnedHandle(handle))))
    }

    /// Set (any thread).
    pub fn set(&self) {
        // SAFETY: the event is alive (held by this Arc).
        let _ = unsafe { SetEvent(self.0.0) };
    }

    fn raw(&self) -> HANDLE {
        self.0.0
    }
}

/// A waitable timer, high-resolution where the system has those (Windows 10 1803: a millisecond and better rather
/// than the scheduler's tick, 15.6 ms by default), else an ordinary one.
#[derive(Debug)]
pub struct WaitableTimer(OwnedHandle);

impl WaitableTimer {
    pub fn new() -> Option<WaitableTimer> {
        // SAFETY: no attributes, no name; the flag is refused (ERROR_INVALID_PARAMETER) before 1803, then the plain
        // timer is made.
        let made = unsafe {
            CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)
        }
        // SAFETY: as above, without the flag.
        .or_else(|_| unsafe { CreateWaitableTimerExW(None, PCWSTR::null(), 0, TIMER_ALL_ACCESS.0) })
        .ok()?;
        Some(WaitableTimer(OwnedHandle(made)))
    }

    /// Signalled `ns` from now (once).
    pub fn set_in(&self, ns: i64) {
        let due: i64 = -(ns / 100).max(1); // (relative: negative, in 100 ns units)
        // SAFETY: the timer is alive; `due` lives through the call; no completion routine.
        let _ = unsafe { SetWaitableTimer(self.0.0, &due, 0, None, None, false) };
    }

    /// Not signalled until set again.
    pub fn cancel(&self) {
        // SAFETY: the timer is alive.
        let _ = unsafe { CancelWaitableTimer(self.0.0) };
    }
}

/// What ended a wait on the thread's queue and two objects.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Woken {
    /// The first object (`wait_for_messages`'s order) was signalled.
    First,
    Second,
    /// Messages (or input) came.
    Messages,
    /// The wait failed (the objects gone).
    Failed,
}

/// Until a message comes to the thread's queue (any: input, sent, posted, timers, paints) or `first` or `second` is
/// signalled (`MsgWaitForMultipleObjectsEx(…, QS_ALLINPUT, MWMO_INPUTAVAILABLE)`: messages already queued but
/// not yet looked at end it too).
pub fn wait_for_messages(first: &EventHandle, second: &WaitableTimer) -> Woken {
    let handles = [first.raw(), second.0.0];
    // SAFETY: both handles are alive (borrowed for the call).
    let woken = unsafe { MsgWaitForMultipleObjectsEx(Some(&handles), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    match woken.0.wrapping_sub(WAIT_OBJECT_0.0) {
        0 => Woken::First,
        1 => Woken::Second,
        2 => Woken::Messages,
        _ => Woken::Failed,
    }
}

/// A message of the thread's queue, as `PeekMessageW` took it.
pub struct Message(MSG);

impl Message {
    pub fn id(&self) -> u32 {
        self.0.message
    }
    pub fn wparam(&self) -> usize {
        self.0.wParam.0
    }
    pub fn lparam(&self) -> isize {
        self.0.lParam.0
    }
}

/// The next message of the thread's queue, taken off it (sent messages are delivered to their windows meanwhile);
/// none if there is none.
pub fn peek_message() -> Option<Message> {
    let mut msg = MSG::default();
    // SAFETY: `msg` is written by the call; any window of the thread, any message.
    let got = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) };
    got.as_bool().then_some(Message(msg))
}

/// The next message of the thread's queue for `hwnd` in `first..=last` (left on it), with its time: what a key
/// message looks ahead at (the right Alt's message after the left Ctrl Windows makes up for AltGr).
pub fn peek_next(hwnd: Hwnd, first: u32, last: u32) -> Option<(u32, usize, isize, i32)> {
    let mut msg = MSG::default();
    // SAFETY: `msg` is written; the message stays queued (PM_NOREMOVE).
    let got = unsafe {
        PeekMessageW(&mut msg, Some(hwnd.raw()), first, last, ::windows::Win32::UI::WindowsAndMessaging::PM_NOREMOVE)
    };
    got.as_bool().then_some((msg.message, msg.wParam.0, msg.lParam.0, msg.time as i32))
}

/// The first message `message` queued for `hwnd`, taken off the queue (tests: a posted message looked at rather than
/// dispatched).
#[cfg(test)]
pub fn take_posted(hwnd: Hwnd, message: u32) -> Option<Message> {
    let mut msg = MSG::default();
    // SAFETY: `msg` is written; only that window's message of that id is taken.
    let got = unsafe { PeekMessageW(&mut msg, Some(hwnd.raw()), message, message, PM_REMOVE) };
    got.as_bool().then_some(Message(msg))
}

/// The time of the message handled (`GetMessageTime`, ms on the tick count).
pub fn message_time() -> i32 {
    // SAFETY: a query of the thread's last message.
    unsafe { ::windows::Win32::UI::WindowsAndMessaging::GetMessageTime() }
}

/// A message translated (a key's characters posted as WM_CHAR) and handed to its window's procedure.
pub fn dispatch(message: &Message) {
    // SAFETY: the message is one PeekMessageW gave; TranslateMessage and DispatchMessageW take it by pointer for the
    // call. (A modal loop a window enters in its procedure runs inside DispatchMessageW.)
    unsafe {
        let _ = ::windows::Win32::UI::WindowsAndMessaging::TranslateMessage(&message.0);
        DispatchMessageW(&message.0);
    }
    resume_panic();
}

// ---- The console, the debugger's output -------------------------------------------------------------------------

static CTRL_C: AtomicBool = AtomicBool::new(false);
/// The event Ctrl+C sets (its handle's value; 0: none), kept alive by the platform while the handler is installed.
static CTRL_C_WAKE: AtomicIsize = AtomicIsize::new(0);
/// The event behind `CTRL_C_WAKE`, kept for as long as the process (the handler may run at any time).
static CTRL_C_EVENT_KEPT: std::sync::OnceLock<EventHandle> = std::sync::OnceLock::new();

unsafe extern "system" fn console_handler(kind: u32) -> BOOL {
    if kind != CTRL_C_EVENT && kind != CTRL_BREAK_EVENT {
        return BOOL(0);
    }
    CTRL_C.store(true, Ordering::SeqCst);
    let raw = CTRL_C_WAKE.load(Ordering::SeqCst);
    if raw != 0 {
        // SAFETY: the event is kept for the process's life (CTRL_C_EVENT_KEPT); SetEvent is thread-safe (the
        // handler runs on a thread of the console's).
        let _ = unsafe { SetEvent(HANDLE(raw as *mut c_void)) };
    }
    BOOL(1)
}

/// Ctrl+C and Ctrl+Break in the console the program runs in: a quit (taken with [`take_ctrl_c`]), `wake` set (the app
/// writes its state on the way out). Once per process.
pub fn on_ctrl_c(wake: &EventHandle) {
    let kept = CTRL_C_EVENT_KEPT.get_or_init(|| wake.clone());
    CTRL_C_WAKE.store(kept.raw().0 as isize, Ordering::SeqCst);
    // SAFETY: the handler is a plain function with the routine's signature, alive for the process's life.
    let _ = unsafe { SetConsoleCtrlHandler(Some(console_handler), true) };
}

/// Whether Ctrl+C came since last asked.
pub fn take_ctrl_c() -> bool {
    CTRL_C.swap(false, Ordering::SeqCst)
}

/// A program of the GUI subsystem (no console of its own) started from a console: its log lines to that console
/// (its standard error attached to the parent's console, where it wasn't given one: not redirected). Nothing for a
/// console program, or one whose standard error goes somewhere already.
pub fn attach_parent_console() {
    // SAFETY: reads the process's standard handle.
    let given = unsafe { GetStdHandle(STD_ERROR_HANDLE) }.is_ok_and(|h| !h.is_invalid() && !h.0.is_null());
    if given {
        return;
    }
    // SAFETY: attaching fails (harmlessly) where the process has a console or the parent has none.
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }.is_err() {
        return;
    }
    let name = wide("CONOUT$");
    // SAFETY: opens the console's output for writing; the name lives through the call.
    let out = unsafe {
        CreateFileW(
            PCWSTR(name.as_ptr()),
            FILE_GENERIC_WRITE.0,
            FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    };
    if let Ok(out) = out {
        // SAFETY: the handle is the process's from now on (never closed: standard error's for its life).
        let _ = unsafe { SetStdHandle(STD_ERROR_HANDLE, out) };
    }
}

// ---- The process's DPI awareness ---------------------------------------------------------------------------------

/// The process aware of each monitor's DPI (per-monitor v2: its windows get WM_DPICHANGED, their frames drawn at
/// their DPI), looked up at run time (Windows 10 1703; a manifest's `PerMonitorV2` does the same before the program
/// starts); else aware of the system's DPI. Whether per-monitor v2 is on.
pub fn set_per_monitor_dpi_awareness() -> bool {
    type SetContext = unsafe extern "system" fn(isize) -> BOOL;
    let user32 = wide("user32.dll");
    // SAFETY: user32 is loaded in every GUI process; the name lives through the calls; the function, where it is
    // there, has the signature SetProcessDpiAwarenessContext has (a context handle, BOOL).
    unsafe {
        if let Ok(module) = GetModuleHandleW(PCWSTR(user32.as_ptr()))
            && let Some(f) = GetProcAddress(module, ::windows::core::s!("SetProcessDpiAwarenessContext"))
        {
            let set: SetContext = std::mem::transmute(f);
            const PER_MONITOR_AWARE_V2: isize = -4;
            if set(PER_MONITOR_AWARE_V2).as_bool() {
                return true;
            }
            // (already set, by the manifest: as asked)
            return ::windows::Win32::UI::HiDpi::GetAwarenessFromDpiAwarenessContext(
                ::windows::Win32::UI::HiDpi::GetThreadDpiAwarenessContext(),
            ) == ::windows::Win32::UI::HiDpi::DPI_AWARENESS_PER_MONITOR_AWARE;
        }
        let _ = ::windows::Win32::UI::WindowsAndMessaging::SetProcessDPIAware();
    }
    false
}

/// The system's DPI (the primary monitor's at the session's start).
pub fn system_dpi() -> u32 {
    // SAFETY: a query.
    unsafe { GetDpiForSystem() }.max(1)
}

// ---- Windows ----------------------------------------------------------------------------------------------------

/// What a window's messages are handed to: its answer, or none for Windows' own handling (`DefWindowProcW`).
pub trait WindowHandler {
    fn message(&self, hwnd: Hwnd, message: &WindowMessage) -> Option<isize>;
}

/// A message a window's procedure is handling: its id and parameters, and what its parameters point to for the
/// messages whose lParam is a pointer (read here, while the message is handled: only a message the procedure was
/// given is one of these).
pub struct WindowMessage {
    id: u32,
    w: usize,
    l: isize,
}

impl WindowMessage {
    pub fn id(&self) -> u32 {
        self.id
    }
    pub fn w(&self) -> usize {
        self.w
    }
    pub fn l(&self) -> isize {
        self.l
    }

    /// WM_SETTINGCHANGE's setting area's name ("ImmersiveColorSet", "intl"…), where it says one.
    pub fn setting_name(&self) -> Option<String> {
        if self.id != ::windows::Win32::UI::WindowsAndMessaging::WM_SETTINGCHANGE || self.l == 0 {
            return None;
        }
        // SAFETY: WM_SETTINGCHANGE's lParam, when not 0, points to a 0-terminated wide string valid while the
        // message is handled (this value lives only that long: made by the window procedure for the handler).
        let text = unsafe { PCWSTR(self.l as *const u16).to_string() };
        text.ok()
    }

    /// WM_GETMINMAXINFO answered: the window's largest size, the user's dragging and the app's own resizing alike,
    /// `width` × `height` (its frame's), rather than the screen's.
    pub fn set_max_track_size(&self, width: i32, height: i32) {
        if self.id != ::windows::Win32::UI::WindowsAndMessaging::WM_GETMINMAXINFO || self.l == 0 {
            return;
        }
        // SAFETY: WM_GETMINMAXINFO's lParam points to a MINMAXINFO the window may change while the message is
        // handled (see `setting_name`).
        let info = unsafe { &mut *(self.l as *mut ::windows::Win32::UI::WindowsAndMessaging::MINMAXINFO) };
        info.ptMaxTrackSize = POINT { x: width, y: height };
    }

    /// (stage 19) WM_GETMINMAXINFO answered: the window's least size as the user drags it, `width` × `height` (its
    /// frame's).
    pub fn set_min_track_size(&self, width: i32, height: i32) {
        if self.id != ::windows::Win32::UI::WindowsAndMessaging::WM_GETMINMAXINFO || self.l == 0 {
            return;
        }
        // SAFETY: as `set_max_track_size`'s.
        let info = unsafe { &mut *(self.l as *mut ::windows::Win32::UI::WindowsAndMessaging::MINMAXINFO) };
        info.ptMinTrackSize = POINT { x: width.max(info.ptMinTrackSize.x), y: height.max(info.ptMinTrackSize.y) };
    }

    /// (stage 19) WM_SIZING's rectangle (the window's as the user drags its edge, on the screen).
    pub fn sizing_rect(&self) -> Option<Rect> {
        if self.id != ::windows::Win32::UI::WindowsAndMessaging::WM_SIZING || self.l == 0 {
            return None;
        }
        // SAFETY: WM_SIZING's lParam points to a RECT the window may change while the message is handled (see
        // `setting_name`).
        Some(Rect::of(unsafe { *(self.l as *const RECT) }))
    }

    /// WM_SIZING answered: the window's rectangle `r` instead.
    pub fn set_sizing_rect(&self, r: Rect) {
        if self.id != ::windows::Win32::UI::WindowsAndMessaging::WM_SIZING || self.l == 0 {
            return;
        }
        // SAFETY: see `sizing_rect`.
        unsafe { *(self.l as *mut RECT) = r.raw() };
    }

    /// WM_DPICHANGED's suggested rectangle for the window at its new DPI.
    pub fn suggested_rect(&self) -> Option<Rect> {
        if self.id != ::windows::Win32::UI::WindowsAndMessaging::WM_DPICHANGED || self.l == 0 {
            return None;
        }
        // SAFETY: WM_DPICHANGED's lParam points to a RECT valid while the message is handled (see above).
        Some(Rect::of(unsafe { *(self.l as *const RECT) }))
    }
}

/// The handler a window was made with, kept in its `GWLP_USERDATA` from WM_NCCREATE to WM_NCDESTROY.
type Handler = Rc<dyn WindowHandler>;

unsafe extern "system" fn window_procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: WM_NCCREATE's lParam is the CREATESTRUCTW of CreateWindowExW, whose lpCreateParams is the
    // `Box<Handler>` `create_window` leaked; it is the window's from here (its user data) until WM_NCDESTROY takes
    // it back. The handler is cloned before it is called: a window destroyed while its handler runs keeps it alive.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(l.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let data = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Handler;
        if data.is_null() {
            return DefWindowProcW(hwnd, message, w, l);
        }
        let handler = (*data).clone();
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(data as *mut Handler));
        }
        let at = Hwnd(hwnd.0 as isize);
        let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            handler.message(at, &WindowMessage { id: message, w: w.0, l: l.0 })
        }));
        match answer {
            Ok(Some(result)) => LRESULT(result),
            Ok(None) => DefWindowProcW(hwnd, message, w, l),
            Err(payload) => {
                keep_panic(payload);
                DefWindowProcW(hwnd, message, w, l)
            }
        }
    }
}

/// The program's module (what its resources and classes are of).
fn instance() -> HINSTANCE {
    // SAFETY: the process's own module (none: the executable's).
    unsafe { GetModuleHandleW(PCWSTR::null()) }.map(|m| HINSTANCE(m.0)).unwrap_or_default()
}

/// The window class `name` registered (its windows drawn again in whole as they are resized: CS_HREDRAW |
/// CS_VREDRAW; the arrow cursor; the program's icon of resource id 1, else Windows' application icon). Whether it is
/// (registered before too).
pub fn register_class(name: &str) -> bool {
    let class = wide(name);
    let hinstance = instance();
    // SAFETY: loads resources by id (MAKEINTRESOURCE(1)) and the system's; the class's strings live through
    // RegisterClassExW, which copies them; the procedure is a plain function alive for the process's life.
    unsafe {
        let icon = LoadIconW(Some(hinstance), PCWSTR(std::ptr::without_provenance(1)))
            .or_else(|_| LoadIconW(None, ::windows::Win32::UI::WindowsAndMessaging::IDI_APPLICATION))
            .unwrap_or_default();
        let c = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_procedure),
            hInstance: hinstance,
            hIcon: icon,
            hCursor: LoadCursorW(None, ::windows::Win32::UI::WindowsAndMessaging::IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        RegisterClassExW(&c) != 0 || GetLastError() == ::windows::Win32::Foundation::ERROR_CLASS_ALREADY_EXISTS
    }
}

/// A window's place and size as made (`CW_USEDEFAULT` for Windows' own place).
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// A window of class `class` (registered), its messages to `handler` (from WM_NCCREATE on); none if it can't be
/// made (logged by the caller, `last_error`).
pub fn create_window(
    class: &str,
    title: &str,
    style: WINDOW_STYLE,
    ex_style: WINDOW_EX_STYLE,
    at: Placed,
    handler: Handler,
) -> Option<Hwnd> {
    // (the crate's tests: a window on the desktop they share, see `test_desktop`)
    #[cfg(test)]
    super::test_desktop::share();
    let (class, title) = (wide(class), wide(title));
    let data = Box::into_raw(Box::new(handler));
    // SAFETY: the strings live through the call; `data` is the handler box the window procedure takes at
    // WM_NCCREATE (and frees at WM_NCDESTROY); if the window isn't made it is freed here (a window that got as far
    // as WM_NCCREATE and then failed got WM_NCDESTROY, which freed it: its user data is the sign).
    unsafe {
        let made = CreateWindowExW(
            ex_style,
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            style,
            at.x,
            at.y,
            at.width,
            at.height,
            None,
            None,
            Some(instance()),
            Some(data as *const c_void),
        );
        match made {
            Ok(hwnd) if !hwnd.is_invalid() => Some(Hwnd(hwnd.0 as isize)),
            _ => None,
        }
    }
}

/// A hidden top-level window of class `class`: what owns the clipboard and hears the system's broadcasts (settings,
/// the session ending, displays) whatever windows the app has.
pub fn create_hidden_window(class: &str, handler: Handler) -> Option<Hwnd> {
    create_window(
        class,
        "",
        WINDOW_STYLE(0),
        ::windows::Win32::UI::WindowsAndMessaging::WS_EX_TOOLWINDOW,
        Placed { x: 0, y: 0, width: 0, height: 0 },
        handler,
    )
}

/// (tests) A window below another in the z-order, as [`Hwnd::chain_below`] finds it.
#[cfg(test)]
#[derive(Clone, Debug)]
pub struct BelowWindow {
    pub hwnd: Hwnd,
    pub class: String,
    pub visible: bool,
    /// DWM's `DWMWA_CLOAKED` (a suspended store app's window).
    pub cloaked: bool,
    /// `GetShellWindow()`'s.
    pub shell: bool,
    /// The desktop's own: the shell window, `Progman`, a `WorkerW`.
    pub desktop: bool,
}

/// A window's handle (its value: see the module's notes). `Hwnd::NONE`: no window.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Hwnd(isize);

/// A rectangle in pixels: its left, top, right, bottom.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
    fn of(r: RECT) -> Rect {
        Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
    }
    fn raw(&self) -> RECT {
        RECT { left: self.left, top: self.top, right: self.right, bottom: self.bottom }
    }
}

/// A monitor as a window sees it: its whole rectangle and its work area (without the taskbar), pixels on the
/// virtual screen; its device's name (what its display settings are asked by).
#[derive(Clone, Debug, Default)]
pub struct Monitor {
    pub rect: Rect,
    pub work: Rect,
    device: Vec<u16>,
}

impl Monitor {
    /// Its current refresh rate (`EnumDisplaySettingsW`), Hz; none if it isn't told (1 and 0 mean the hardware's
    /// default).
    pub fn refresh_rate(&self) -> Option<f32> {
        let mut mode = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
        // SAFETY: the device name is 0-terminated (from MONITORINFOEXW) and lives through the call; `mode` is
        // written.
        let ok = unsafe { EnumDisplaySettingsW(PCWSTR(self.device.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode) };
        (ok.as_bool() && mode.dmDisplayFrequency > 1).then_some(mode.dmDisplayFrequency as f32)
    }
}

fn monitor_info(monitor: ::windows::Win32::Graphics::Gdi::HMONITOR) -> Option<Monitor> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `info` is a MONITORINFOEXW whose cbSize says so (the call writes the device name too).
    let ok = unsafe { GetMonitorInfoW(monitor, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO) };
    ok.as_bool().then(|| Monitor {
        rect: Rect::of(info.monitorInfo.rcMonitor),
        work: Rect::of(info.monitorInfo.rcWork),
        device: info.szDevice.to_vec(),
    })
}

/// The monitor at (`x`, `y`) on the virtual screen (the nearest where none is there).
pub fn monitor_at(x: i32, y: i32) -> Option<Monitor> {
    // SAFETY: a query.
    monitor_info(unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) })
}

/// The primary monitor.
pub fn primary_monitor() -> Option<Monitor> {
    // SAFETY: a query.
    monitor_info(unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) })
}

/// The window's place and its restored rectangle, as `GetWindowPlacement` tells them.
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowPlacementInfo {
    /// SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED, SW_SHOWNORMAL…
    pub show: u32,
    /// Where it goes when restored (workspace coordinates).
    pub normal: Rect,
}

impl Hwnd {
    pub const NONE: Hwnd = Hwnd(0);

    fn raw(self) -> HWND {
        HWND(self.0 as *mut c_void)
    }

    pub fn is_none(self) -> bool {
        self.0 == 0
    }

    /// Its value (what Vulkan's surface is made with).
    pub fn value(self) -> isize {
        self.0
    }

    /// (stage 20 WP4c) The window of handle value `value` (the helper window's, as kompoz-platform-sys keeps it).
    pub fn from_value(value: isize) -> Hwnd {
        Hwnd(value)
    }

    /// The program's module's handle's value (what its windows are made with: Vulkan's surface's `hinstance`).
    pub fn module_handle(self) -> isize {
        instance().0 as isize
    }

    /// Destroyed (WM_DESTROY, WM_NCDESTROY sent to it first).
    pub fn destroy(self) {
        // SAFETY: a window of this thread's (DestroyWindow fails for another thread's or one gone).
        let _ = unsafe { DestroyWindow(self.raw()) };
    }

    /// `ShowWindow` with `command` (SW_*); whether it was visible before.
    pub fn show(self, command: SHOW_WINDOW_CMD) -> bool {
        // SAFETY: see the module's notes on handles.
        unsafe { ShowWindow(self.raw(), command) }.as_bool()
    }

    /// Shown normally (its first show: the program's start-up info may say otherwise, as Windows does).
    pub fn show_normal(self) {
        self.show(SW_SHOWNORMAL);
    }

    /// `SetWindowDisplayAffinity`: left out of what captures the screen (before Windows 10 2004: shown black there), or
    /// captured again; whether the system did.
    pub fn exclude_from_capture(self, on: bool) -> bool {
        // SAFETY: a window's handle of this process (one that is gone is an error).
        unsafe {
            if !on {
                return SetWindowDisplayAffinity(self.raw(), WDA_NONE).is_ok();
            }
            SetWindowDisplayAffinity(self.raw(), WDA_EXCLUDEFROMCAPTURE).is_ok()
                || SetWindowDisplayAffinity(self.raw(), WDA_MONITOR).is_ok()
        }
    }

    /// `SetWindowPos`: placed after `after` in the z-order (none: kept), at (x, y), w × h, as `flags` say.
    pub fn set_pos(self, after: Option<isize>, x: i32, y: i32, width: i32, height: i32, flags: SET_WINDOW_POS_FLAGS) {
        let after = after.map(|a| HWND(a as *mut c_void));
        // SAFETY: see the module's notes on handles.
        let _ = unsafe { SetWindowPos(self.raw(), after, x, y, width, height, flags) };
    }

    /// Above all others (topmost) or not.
    pub fn set_topmost(self, on_top: bool, flags: SET_WINDOW_POS_FLAGS) {
        let after = if on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
        self.set_pos(Some(after.0 as isize), 0, 0, 0, 0, flags);
    }

    /// The client area's size (0 × 0 minimized).
    pub fn client_size(self) -> (i32, i32) {
        let mut r = RECT::default();
        // SAFETY: `r` is written.
        let _ = unsafe { GetClientRect(self.raw(), &mut r) };
        (r.right - r.left, r.bottom - r.top)
    }

    /// The window's rectangle with its frame, pixels on the virtual screen.
    pub fn window_rect(self) -> Rect {
        let mut r = RECT::default();
        // SAFETY: `r` is written.
        let _ = unsafe { GetWindowRect(self.raw(), &mut r) };
        Rect::of(r)
    }

    /// The windows below it in the z-order that are seen (tests): their class names, none where it is at the bottom.
    /// Left out: hidden and cloaked windows (a suspended store app's), and the desktop's own (the shell window,
    /// `Progman`, its `WorkerW`s), which Windows keeps below every other: `HWND_BOTTOM` places a window above them.
    #[cfg(test)]
    pub fn seen_below(self) -> Vec<String> {
        self.chain_below().into_iter().filter(|w| w.visible && !w.cloaked && !w.desktop).map(|w| w.class).collect()
    }

    /// Every window below it in the z-order, nothing left out (tests: what a real desktop has there, printed).
    #[cfg(test)]
    pub fn chain_below(self) -> Vec<BelowWindow> {
        use ::windows::Win32::UI::WindowsAndMessaging::{GW_HWNDNEXT, GetClassNameW, GetShellWindow, GetWindow};
        // (dwmapi.h's DWMWA_CLOAKED, a u32: not 0 where the window is cloaked)
        const DWMWA_CLOAKED: u32 = 14;
        // SAFETY: queries; `name` is written up to its length.
        unsafe {
            let shell_window = GetShellWindow();
            let mut below = Vec::new();
            let mut at = self.raw();
            while let Ok(next) = GetWindow(at, GW_HWNDNEXT) {
                at = next;
                let mut name = [0u16; 256];
                let n = GetClassNameW(at, &mut name).max(0) as usize;
                let class = String::from_utf16_lossy(&name[..n]);
                let cloaked = Hwnd(at.0 as isize).dwm_attribute(DWMWA_CLOAKED).unwrap_or(0) != 0;
                let shell = at == shell_window;
                let desktop = shell || class == "Progman" || class == "WorkerW";
                let visible = IsWindowVisible(at).as_bool();
                below.push(BelowWindow { hwnd: Hwnd(at.0 as isize), class, visible, cloaked, shell, desktop });
            }
            below
        }
    }

    /// Whether `other` is below it in the z-order (tests).
    #[cfg(test)]
    pub fn is_above(self, other: Hwnd) -> bool {
        self.chain_below().iter().any(|w| w.hwnd == other)
    }

    /// Its DPI (its monitor's, per-monitor aware; the system's otherwise).
    pub fn dpi(self) -> u32 {
        // SAFETY: see the module's notes on handles.
        let dpi = unsafe { GetDpiForWindow(self.raw()) };
        if dpi == 0 { system_dpi() } else { dpi }
    }

    pub fn style(self) -> WINDOW_STYLE {
        // SAFETY: see the module's notes on handles.
        WINDOW_STYLE(unsafe { GetWindowLongPtrW(self.raw(), GWL_STYLE) } as u32)
    }

    pub fn ex_style(self) -> WINDOW_EX_STYLE {
        // SAFETY: see the module's notes on handles.
        WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(self.raw(), GWL_EXSTYLE) } as u32)
    }

    /// Its styles changed (the frame recomputed by a `set_pos` with SWP_FRAMECHANGED after).
    pub fn set_styles(self, style: WINDOW_STYLE, ex_style: WINDOW_EX_STYLE) {
        // SAFETY: see the module's notes on handles.
        unsafe {
            SetWindowLongPtrW(self.raw(), GWL_STYLE, style.0 as isize);
            SetWindowLongPtrW(self.raw(), GWL_EXSTYLE, ex_style.0 as isize);
        }
    }

    /// (stage 20) Its extended styles alone changed (what needs no frame recomputed: WS_EX_TRANSPARENT's, as a
    /// transparent window lets the pointer through or takes it again).
    pub fn set_ex_style(self, ex_style: WINDOW_EX_STYLE) {
        // SAFETY: see the module's notes on handles.
        unsafe { SetWindowLongPtrW(self.raw(), GWL_EXSTYLE, ex_style.0 as isize) };
    }

    /// (stage 20) A layered window's alpha for all of it (`SetLayeredWindowAttributes` with LWA_ALPHA): 255 shows its
    /// content as it is drawn (a window made layered only for WS_EX_TRANSPARENT's hit testing).
    pub fn set_layered_alpha(self, alpha: u8) {
        use ::windows::Win32::Foundation::COLORREF;
        use ::windows::Win32::UI::WindowsAndMessaging::{LWA_ALPHA, SetLayeredWindowAttributes};
        // SAFETY: see the module's notes on handles.
        let _ = unsafe { SetLayeredWindowAttributes(self.raw(), COLORREF(0), alpha, LWA_ALPHA) };
    }

    /// The window's size with its frame for a client area of `width` × `height` at `dpi`, with its styles.
    pub fn frame_size(self, width: i32, height: i32, dpi: u32) -> (i32, i32) {
        frame_size(self.style(), self.ex_style(), width, height, dpi)
    }

    pub fn set_title(self, title: &str) {
        let text = wide(title);
        // SAFETY: a 0-terminated wide string living through the call (WM_SETTEXT is sent to the window).
        let _ = unsafe { SetWindowTextW(self.raw(), PCWSTR(text.as_ptr())) };
    }

    pub fn is_minimized(self) -> bool {
        // SAFETY: see the module's notes on handles.
        unsafe { IsIconic(self.raw()) }.as_bool()
    }

    pub fn is_maximized(self) -> bool {
        // SAFETY: see the module's notes on handles.
        unsafe { IsZoomed(self.raw()) }.as_bool()
    }

    pub fn is_visible(self) -> bool {
        // SAFETY: see the module's notes on handles.
        unsafe { IsWindowVisible(self.raw()) }.as_bool()
    }

    /// (stage 21) The foreground window (the one the keyboard's input goes to), any app's; none where there is none.
    pub fn foreground() -> Option<Hwnd> {
        // SAFETY: a query.
        let h = unsafe { GetForegroundWindow() };
        (!h.is_invalid()).then_some(Hwnd(h.0 as isize))
    }

    /// Whether it is the foreground window (the one the keyboard's input goes to).
    pub fn is_foreground(self) -> bool {
        // SAFETY: a query.
        (unsafe { GetForegroundWindow() }) == self.raw()
    }

    /// (stage 21) To the top of its band of the z-order (the topmost windows' for a topmost one), not activated.
    pub fn raise(self) {
        use ::windows::Win32::UI::WindowsAndMessaging::{HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE};
        self.set_pos(Some(HWND_TOP.0 as isize), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }

    /// To the foreground (as far as Windows lets the app: when its input was last).
    pub fn set_foreground(self) {
        // SAFETY: see the module's notes on handles.
        let _ = unsafe { SetForegroundWindow(self.raw()) };
    }

    /// (stage 21) Whether the foreground could be given to it: a window still there, visible, enabled, not
    /// minimized, not cloaked, not `WS_EX_NOACTIVATE` (one that never takes the keyboard).
    pub fn takes_foreground(self) -> bool {
        use ::windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
        use ::windows::Win32::UI::WindowsAndMessaging::{IsWindow, WS_EX_NOACTIVATE};
        // (dwmapi.h's DWMWA_CLOAKED, a u32: not 0 where the window is cloaked)
        const DWMWA_CLOAKED: u32 = 14;
        // SAFETY: queries (of a handle that may be gone: IsWindow first).
        unsafe {
            !self.is_none()
                && IsWindow(Some(self.raw())).as_bool()
                && IsWindowVisible(self.raw()).as_bool()
                && IsWindowEnabled(self.raw()).as_bool()
                && !IsIconic(self.raw()).as_bool()
                && self.ex_style().0 & WS_EX_NOACTIVATE.0 == 0
                && self.dwm_attribute(DWMWA_CLOAKED).unwrap_or(0) == 0
        }
    }

    /// (stage 21) Whether Windows would pick it itself for the foreground as another window goes: not a tool window
    /// (the taskbar, another app's topmost overlay), not `WS_EX_NOACTIVATE`, not of no size.
    pub fn picked_for_foreground(self) -> bool {
        use ::windows::Win32::UI::WindowsAndMessaging::{WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW};
        let r = self.window_rect();
        self.ex_style().0 & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) == 0 && r.width() > 0 && r.height() > 0
    }

    /// (stage 21) The thread that made it (`GetWindowThreadProcessId`); 0 for a window gone. A handle seen again
    /// with another thread is another window.
    pub fn thread_id(self) -> u32 {
        use ::windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
        // SAFETY: a query (no process id asked for).
        unsafe { GetWindowThreadProcessId(self.raw(), None) }
    }

    /// (stage 21) The windows below it in the z-order, nearest first (top-level ones for a top-level window).
    pub fn below(self) -> impl Iterator<Item = Hwnd> {
        use ::windows::Win32::UI::WindowsAndMessaging::{GW_HWNDNEXT, GetWindow};
        // SAFETY: a query; a window gone ends the walk.
        let next = |at: &Hwnd| unsafe { GetWindow(at.raw(), GW_HWNDNEXT) }.ok().map(|h| Hwnd(h.0 as isize));
        std::iter::successors(Some(self), next).skip(1).filter(|h| !h.is_none())
    }

    /// Its window class's name (tests: what a window is, printed).
    #[cfg(test)]
    pub fn class_name(self) -> String {
        use ::windows::Win32::UI::WindowsAndMessaging::GetClassNameW;
        let mut name = [0u16; 256];
        // SAFETY: `name` is written up to its length.
        let n = unsafe { GetClassNameW(self.raw(), &mut name) }.max(0) as usize;
        String::from_utf16_lossy(&name[..n])
    }

    /// The mouse captured by the window (its moves and its buttons' release come to it, outside it too).
    pub fn capture(self) {
        // SAFETY: see the module's notes on handles.
        unsafe { SetCapture(self.raw()) };
    }

    /// WM_MOUSELEAVE asked for when the mouse leaves the client area (once); whether Windows will send it.
    pub fn track_mouse_leave(self) -> bool {
        let mut track = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.raw(),
            dwHoverTime: 0,
        };
        // SAFETY: `track` lives through the call.
        unsafe { TrackMouseEvent(&mut track) }.is_ok()
    }

    /// A point on the screen in the client area's pixels.
    pub fn screen_to_client(self, x: i32, y: i32) -> (i32, i32) {
        let mut p = POINT { x, y };
        // SAFETY: `p` is read and written.
        let _ = unsafe { ScreenToClient(self.raw(), &mut p) };
        (p.x, p.y)
    }

    /// The client area's top left on the screen.
    pub fn client_origin(self) -> (i32, i32) {
        let mut p = POINT { x: 0, y: 0 };
        // SAFETY: `p` is read and written.
        let _ = unsafe { ::windows::Win32::Graphics::Gdi::ClientToScreen(self.raw(), &mut p) };
        (p.x, p.y)
    }

    /// (stage 21) The handle of the monitor the window is on (the nearest), as a raw value (to compare).
    pub fn monitor_handle(self) -> isize {
        // SAFETY: a query.
        unsafe { MonitorFromWindow(self.raw(), MONITOR_DEFAULTTONEAREST) }.0 as isize
    }

    /// The monitor the window is on (the nearest).
    pub fn monitor(self) -> Option<Monitor> {
        // SAFETY: a query.
        monitor_info(unsafe { MonitorFromWindow(self.raw(), MONITOR_DEFAULTTONEAREST) })
    }

    /// Whether the mouse is over the window now (its topmost window at the cursor is this one).
    pub fn under_cursor(self) -> bool {
        let mut p = POINT::default();
        // SAFETY: `p` is written; WindowFromPoint is a query.
        unsafe { GetCursorPos(&mut p).is_ok() && WindowFromPoint(p) == self.raw() }
    }

    /// A timer of the window's own: WM_TIMER with `id` every `ms` (Windows' least: 10 ms).
    pub fn set_timer(self, id: usize, ms: u32) {
        // SAFETY: no timer procedure: WM_TIMER messages to the window.
        unsafe { SetTimer(Some(self.raw()), id, ms, None) };
    }

    pub fn kill_timer(self, id: usize) {
        // SAFETY: see the module's notes on handles.
        let _ = unsafe { KillTimer(Some(self.raw()), id) };
    }

    /// Its paint validated (KompozR draws it all: no WM_PAINT again until something is invalid again).
    pub fn validate(self) {
        // SAFETY: the whole client area.
        let _ = unsafe { ValidateRect(Some(self.raw()), None) };
    }

    /// A message posted to it (handled by the loop, after what is queued).
    pub fn post(self, message: u32, w: usize, l: isize) {
        // SAFETY: see the module's notes on handles.
        let _ = unsafe { PostMessageW(Some(self.raw()), message, WPARAM(w), LPARAM(l)) };
    }

    /// The keyboard's focus given to it (its thread's: its input context made active).
    #[cfg(test)]
    pub fn focus(self) {
        // SAFETY: see the module's notes on handles.
        let _ = unsafe { ::windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(self.raw())) };
    }

    /// The window of the given handle's value (`WPARAM`s of focus messages), `Hwnd::NONE` for 0.
    pub fn of_value(value: usize) -> Hwnd {
        Hwnd(value as isize)
    }

    /// Whether `other` is one of its child windows (at any depth; a page view's, a WebView2's own input window).
    pub fn is_parent_of(self, other: Hwnd) -> bool {
        // SAFETY: a query; any handle's value may be asked about (a gone one: false).
        !self.is_none()
            && !other.is_none()
            && unsafe { ::windows::Win32::UI::WindowsAndMessaging::IsChild(self.raw(), other.raw()) }.as_bool()
    }

    /// The window that has the keyboard's focus on its thread (`Hwnd::NONE`: none).
    pub fn focused() -> Hwnd {
        // SAFETY: a query of the thread's focus.
        Hwnd(unsafe { ::windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() }.0 as isize)
    }

    /// The keyboard's focus given to it, unless it is gone.
    pub fn take_focus(self) {
        // SAFETY: see the module's notes on handles (a gone window: the call fails, nothing changes).
        let _ = unsafe { ::windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(self.raw())) };
    }

    /// Whether it has the keyboard's focus.
    pub fn has_focus(self) -> bool {
        // SAFETY: a query of the thread's focus.
        !self.is_none() && unsafe { ::windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() } == self.raw()
    }

    /// Windows' own handling of a message (`DefWindowProcW`), with parameters of the platform's (WM_IME_SETCONTEXT's
    /// without the input method's composition window).
    pub fn default_procedure(self, message: u32, w: usize, l: isize) -> isize {
        // SAFETY: see the module's notes on handles; the parameters are the message's (or plain flags).
        unsafe { DefWindowProcW(self.raw(), message, WPARAM(w), LPARAM(l)) }.0
    }

    /// A message sent to it (its procedure called now).
    pub fn send(self, message: u32, w: usize, l: isize) -> isize {
        // SAFETY: see the module's notes on handles; the message's arguments are plain values.
        unsafe { SendMessageW(self.raw(), message, Some(WPARAM(w)), Some(LPARAM(l))) }.0
    }

    /// `GetWindowPlacement`: how it is shown and where it goes restored.
    pub fn placement(self) -> WindowPlacementInfo {
        let mut p = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        // SAFETY: `p` is written; its length says what it is.
        let _ = unsafe { GetWindowPlacement(self.raw(), &mut p) };
        WindowPlacementInfo { show: p.showCmd, normal: Rect::of(p.rcNormalPosition) }
    }

    /// A DWM attribute set (a `u32`/BOOL/COLORREF/enum value, as each is); whether DWM took it (older systems and
    /// wine refuse those they don't know).
    pub fn set_dwm_attribute(self, attribute: u32, value: u32) -> bool {
        // SAFETY: the value lives through the call; its size is said.
        unsafe {
            DwmSetWindowAttribute(
                self.raw(),
                DWMWINDOWATTRIBUTE(attribute as i32),
                &value as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            )
        }
        .is_ok()
    }

    /// (stage 20) DWM's frame extended over its whole client area (`DwmExtendFrameIntoClientArea`, margins of -1:
    /// what a system backdrop shows behind), or back to none of it.
    pub fn extend_frame(self, whole: bool) -> bool {
        let m = if whole { -1 } else { 0 };
        let margins = ::windows::Win32::UI::Controls::MARGINS {
            cxLeftWidth: m,
            cxRightWidth: m,
            cyTopHeight: m,
            cyBottomHeight: m,
        };
        // SAFETY: the margins live through the call.
        unsafe { ::windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea(self.raw(), &margins) }.is_ok()
    }

    /// (stage 20) A DWM attribute read back (a `u32`'s); none where DWM doesn't know it.
    pub fn dwm_attribute(self, attribute: u32) -> Option<u32> {
        let mut value = 0u32;
        // SAFETY: `value` is written, its size said.
        unsafe {
            ::windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(
                self.raw(),
                DWMWINDOWATTRIBUTE(attribute as i32),
                &mut value as *mut u32 as *mut c_void,
                std::mem::size_of::<u32>() as u32,
            )
        }
        .ok()
        .map(|()| value)
    }

    /// (stage 20) Where the caption's buttons are (`DWMWA_CAPTION_BUTTON_BOUNDS`): pixels from the window's top left
    /// (its frame's, the invisible resize borders included); none where DWM doesn't tell it.
    #[cfg(test)]
    pub fn caption_button_bounds(self) -> Option<Rect> {
        // (dwmapi.h's DWMWA_CAPTION_BUTTON_BOUNDS, a RECT)
        const DWMWA_CAPTION_BUTTON_BOUNDS: i32 = 5;
        let mut r = RECT::default();
        // SAFETY: `r` is written, its size said.
        unsafe {
            ::windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(
                self.raw(),
                DWMWINDOWATTRIBUTE(DWMWA_CAPTION_BUTTON_BOUNDS),
                &mut r as *mut RECT as *mut c_void,
                std::mem::size_of::<RECT>() as u32,
            )
        }
        .ok()
        .map(|()| Rect::of(r))
    }

    /// Its icons (WM_SETICON: the small one of its caption and Alt+Tab's list, the big one of the taskbar's button)
    /// (kept by the caller while the window shows them); none: the class's.
    pub fn set_icons(self, small: Option<&Icon>, big: Option<&Icon>) {
        for (kind, icon) in [(0usize, small), (1, big)] {
            // (ICON_SMALL, ICON_BIG)
            let handle = icon.map_or(0, |i| i.0.0 as isize);
            self.send(::windows::Win32::UI::WindowsAndMessaging::WM_SETICON, kind, handle);
        }
    }
}

/// The window's size with its frame for a client area of `width` × `height` at `dpi`, with `style` and `ex_style`.
pub fn frame_size(style: WINDOW_STYLE, ex_style: WINDOW_EX_STYLE, width: i32, height: i32, dpi: u32) -> (i32, i32) {
    let mut r = Rect { left: 0, top: 0, right: width, bottom: height }.raw();
    // SAFETY: `r` is read and written.
    let _ = unsafe { AdjustWindowRectExForDpi(&mut r, style, false, ex_style, dpi) };
    (r.right - r.left, r.bottom - r.top)
}

/// The mouse let go (by whichever window had it).
pub fn release_capture() {
    // SAFETY: no arguments.
    let _ = unsafe { ReleaseCapture() };
}

/// `GetMessageExtraInfo` of the message handled: what tells mouse messages Windows made of a touch or a pen apart
/// (their signature 0xFF515700, the low byte's top bit: touch).
pub fn message_extra_info() -> isize {
    // SAFETY: a query of the thread's last message.
    unsafe { GetMessageExtraInfo() }.0
}

/// The address of user32's function `name` where this system's user32 has it (one of Windows 8's that wine's lacks:
/// imported, its call would end the process there), none otherwise; the caller transmutes it to its signature.
pub fn user32_function(name: ::windows::core::PCSTR) -> Option<usize> {
    let user32 = wide("user32.dll");
    // SAFETY: user32 is loaded in every GUI process; the names live through the calls.
    unsafe {
        let module = GetModuleHandleW(PCWSTR(user32.as_ptr())).ok()?;
        GetProcAddress(module, name).map(|f| f as usize)
    }
}

/// The thread's message extra information set to `extra` (tests: what Windows sets for the mouse messages it makes
/// of a pen or a finger).
#[cfg(test)]
pub fn set_message_extra_info(extra: isize) {
    // SAFETY: the thread's own value set.
    unsafe { ::windows::Win32::UI::WindowsAndMessaging::SetMessageExtraInfo(LPARAM(extra)) };
}

/// A message box with `text`, the error icon and OK.
pub fn message_box(owner: Option<Hwnd>, title: &str, text: &str) {
    let (title, text) = (wide(title), wide(text));
    // SAFETY: the strings live through the call (a modal loop of its own).
    unsafe {
        ::windows::Win32::UI::WindowsAndMessaging::MessageBoxW(
            owner.map(Hwnd::raw),
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
    resume_panic();
}

// ---- The keyboard ------------------------------------------------------------------------------------------------

/// Where the mouse's cursor is on the screen (none where Windows can't say: another desktop has the input).
pub fn cursor_position() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    // SAFETY: writes the point.
    unsafe { GetCursorPos(&mut p) }.ok().map(|()| (p.x, p.y))
}

/// Whether virtual key `vk` is down now (as of the message being handled: `GetKeyState`'s top bit).
pub fn key_down(vk: u16) -> bool {
    // SAFETY: a query.
    (unsafe { GetKeyState(vk as i32) } as u16 & 0x8000) != 0
}

/// Whether toggle key `vk` (Caps Lock, Num Lock) is on.
pub fn key_toggled(vk: u16) -> bool {
    // SAFETY: a query.
    (unsafe { GetKeyState(vk as i32) } & 1) != 0
}

/// The thread's keyboard layout (its HKL's value).
pub fn keyboard_layout() -> isize {
    // SAFETY: a query (0: this thread).
    unsafe { GetKeyboardLayout(0) }.0 as isize
}

/// `MapVirtualKeyExW` in the thread's layout: `code` mapped as `kind` says (MAPVK_*).
pub fn map_virtual_key(code: u32, kind: u32) -> u32 {
    // SAFETY: a query.
    unsafe { MapVirtualKeyExW(code, MAP_VIRTUAL_KEY_TYPE(kind), Some(HKL(keyboard_layout() as *mut c_void))) }
}

/// The characters key `vk` (scan code `scan`) types in the thread's layout with the keyboard's state now, its own
/// state left as it is (`ToUnicodeEx`'s flag 4, Windows 10 1607: a dead key isn't taken); with `without_modifiers`,
/// as it types alone (its key's own character: what a shortcut names it by). A dead key's character comes as
/// `Err`.
pub fn key_characters(vk: u16, scan: u16, without_modifiers: bool) -> Result<String, String> {
    let mut state = [0u8; 256];
    if !without_modifiers {
        // SAFETY: `state` is written.
        let _ = unsafe { GetKeyboardState(&mut state) };
    }
    let mut buffer = [0u16; 8];
    let layout = HKL(keyboard_layout() as *mut c_void);
    // SAFETY: the state and the buffer live through the call; flag 4 keeps the keyboard's state.
    let n = unsafe { ToUnicodeEx(vk as u32, scan as u32, &state, &mut buffer, 4, Some(layout)) };
    let text = String::from_utf16_lossy(&buffer[..n.unsigned_abs().min(8) as usize]);
    if n < 0 { Err(text) } else { Ok(text) }
}

// ---- Cursors and icons -------------------------------------------------------------------------------------------

/// One of the system's cursors (shared: never destroyed).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cursor(HCURSOR);

impl Cursor {
    /// The system's cursor `id` (IDC_*); none if it isn't there.
    pub fn system(id: PCWSTR) -> Option<Cursor> {
        // SAFETY: a system cursor by id (no module).
        unsafe { LoadCursorW(None, id) }.ok().map(Cursor)
    }

    /// (stage 20) No cursor at all (`SetCursor(NULL)`: the pointer hidden over the window that sets it).
    pub fn hidden() -> Cursor {
        Cursor(HCURSOR::default())
    }

    /// The cursor shown (until the mouse moves into another window's area that sets its own); none for
    /// [`Cursor::hidden`].
    pub fn show(self) {
        let cursor = (!self.0.is_invalid()).then_some(self.0);
        // SAFETY: a cursor loaded from the system, never destroyed, or none.
        unsafe { SetCursor(cursor) };
    }
}

// ---- The clipboard -----------------------------------------------------------------------------------------------

/// A clipboard format registered by name (the same number in every process of the session); 0 if it can't be.
pub fn register_clipboard_format(name: &str) -> u32 {
    let name = wide(name);
    // SAFETY: a 0-terminated wide string living through the call.
    unsafe { RegisterClipboardFormatW(PCWSTR(name.as_ptr())) }
}

/// A registered format's name (none for the predefined ones).
pub fn clipboard_format_name(format: u32) -> Option<String> {
    let mut buffer = [0u16; 256];
    // SAFETY: the buffer is written up to its length.
    let n = unsafe { GetClipboardFormatNameW(format, &mut buffer) };
    (n > 0).then(|| narrow(&buffer[..n as usize]))
}

/// The clipboard's sequence number (counted up as anything puts something on it).
pub fn clipboard_sequence() -> u32 {
    // SAFETY: a query.
    unsafe { GetClipboardSequenceNumber() }
}

/// Whether the clipboard has `format` (without opening it).
pub fn clipboard_has(format: u32) -> bool {
    // SAFETY: a query.
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

/// The window owning the clipboard (none: nobody).
pub fn clipboard_owner() -> Hwnd {
    // SAFETY: a query.
    unsafe { GetClipboardOwner() }.map_or(Hwnd::NONE, |h| Hwnd(h.0 as isize))
}

/// The clipboard opened by a window, closed when this goes (one process at a time has it open: others' opens fail
/// meanwhile, so it is held briefly).
pub struct OpenClipboardGuard(());

impl OpenClipboardGuard {
    /// Opened for `owner` (the window that owns what is put on it after `empty`); none if another has it open (tried
    /// a few times, a few ms apart, as clipboard managers hold it briefly after each change).
    pub fn open(owner: Hwnd) -> Option<OpenClipboardGuard> {
        for attempt in 0..5 {
            // SAFETY: opens the clipboard for the window (or the task, with none).
            if unsafe { OpenClipboard((!owner.is_none()).then(|| owner.raw())) }.is_ok() {
                return Some(OpenClipboardGuard(()));
            }
            std::thread::sleep(std::time::Duration::from_millis(2 << attempt));
        }
        None
    }

    /// Emptied: the opener's window owns the clipboard from here (what it holds is the owner's to give).
    pub fn empty(&self) -> bool {
        // SAFETY: the clipboard is open (this guard).
        unsafe { EmptyClipboard() }.is_ok()
    }

    /// The formats it has, in the order their owner put them there.
    pub fn formats(&self) -> Vec<u32> {
        let mut formats = Vec::new();
        let mut f = 0;
        loop {
            // SAFETY: the clipboard is open (this guard); 0 starts the enumeration, 0 ends it.
            f = unsafe { EnumClipboardFormats(f) };
            if f == 0 {
                break;
            }
            formats.push(f);
        }
        formats
    }

    /// `format`'s bytes (its global memory's; a delayed one rendered by its owner first).
    pub fn get(&self, format: u32) -> Option<Vec<u8>> {
        // SAFETY: the clipboard is open (this guard); the data handle is the clipboard's, read (locked) here only.
        let handle = unsafe { GetClipboardData(format) }.ok()?;
        global_bytes(HGLOBAL(handle.0))
    }

    /// `bytes` put on it as `format` (the clipboard owns their memory from here).
    pub fn set(&self, format: u32, bytes: &[u8]) -> bool {
        set_clipboard_data(format, Some(bytes))
    }

    /// `format` promised (delayed rendering: its owner is asked for it with WM_RENDERFORMAT when someone wants it).
    pub fn promise(&self, format: u32) -> bool {
        set_clipboard_data(format, None)
    }
}

impl Drop for OpenClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: the clipboard is open (this guard), closed once.
        let _ = unsafe { CloseClipboard() };
    }
}

/// `SetClipboardData`: `bytes` as `format` (in global memory the clipboard owns once it takes it), or promised
/// (none). Called with the clipboard open, or (rendering a promised format: WM_RENDERFORMAT) without.
pub fn set_clipboard_data(format: u32, bytes: Option<&[u8]>) -> bool {
    let Some(bytes) = bytes else {
        // SAFETY: a promise: no memory. (Its answer is no handle whether it took it or not: whether the clipboard
        // has the format now says.)
        let _ = unsafe { SetClipboardData(format, None) };
        return clipboard_has(format);
    };
    let Some(memory) = global_of(bytes) else { return false };
    // SAFETY: the memory is a movable global block of ours; the clipboard owns it once it took it, else it is ours
    // to free.
    unsafe {
        if SetClipboardData(format, Some(HANDLE(memory.0))).is_err() {
            let _ = GlobalFree(Some(memory));
            return false;
        }
    }
    true
}

/// A global block's bytes (all of it: its size may be rounded up past what was put there).
pub fn global_bytes(memory: HGLOBAL) -> Option<Vec<u8>> {
    // SAFETY: the block is locked while it is read, its size as Windows tells it.
    unsafe {
        let p = GlobalLock(memory);
        if p.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(p as *const u8, GlobalSize(memory)).to_vec();
        let _ = GlobalUnlock(memory);
        Some(bytes)
    }
}

/// `bytes` in a new movable global block (the caller's to give away or free).
pub fn global_of(bytes: &[u8]) -> Option<HGLOBAL> {
    // SAFETY: a new block of at least one byte, written while locked.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).ok()?;
        let p = GlobalLock(memory);
        if p.is_null() {
            let _ = GlobalFree(Some(memory));
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p as *mut u8, bytes.len());
        let _ = GlobalUnlock(memory);
        Some(memory)
    }
}

// ---- The registry, power, the shell, devices ---------------------------------------------------------------------

/// A DWORD value under HKEY_CURRENT_USER (`key`'s `value`); none if it isn't there.
pub fn user_dword(key: &str, value: &str) -> Option<u32> {
    registry_dword(HKEY_CURRENT_USER, key, value)
}

fn registry_dword(root: HKEY, key: &str, value: &str) -> Option<u32> {
    let (key, value) = (wide(key), wide(value));
    let mut data = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: the strings live through the call; `data` (its size said) is written.
    let error = unsafe {
        RegGetValueW(
            root,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    error.is_ok().then_some(data)
}

/// The display (and the system) kept on, or let sleep again (`SetThreadExecutionState`: the thread's request,
/// which the UI thread holds while it runs).
pub fn keep_display_on(on: bool) {
    let flags = if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
    // SAFETY: a request of the thread's.
    unsafe { SetThreadExecutionState(flags) };
}

/// `target` opened by the shell (`ShellExecuteW`'s "open": a URL in the browser, a file in its app); whether it
/// was.
pub fn shell_open(target: &str) -> bool {
    let (verb, file) = (wide("open"), wide(target));
    // SAFETY: the strings live through the call; no window, parameters or directory.
    let result = unsafe {
        ShellExecuteW(None, PCWSTR(verb.as_ptr()), PCWSTR(file.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL)
    };
    resume_panic();
    result.0 as isize > 32
}

/// A system metric (`GetSystemMetrics`).
pub fn system_metric(index: SYSTEM_METRICS_INDEX) -> i32 {
    // SAFETY: a query.
    unsafe { GetSystemMetrics(index) }
}

/// Whether a mouse is there.
pub fn has_mouse() -> bool {
    system_metric(SM_MOUSEPRESENT) != 0
}

/// Whether a touch screen is there and ready (`SM_DIGITIZER`: NID_READY with an integrated or external touch).
pub fn has_touch_screen() -> bool {
    let digitizer = system_metric(SM_DIGITIZER);
    const NID_INTEGRATED_TOUCH: i32 = 0x01;
    const NID_EXTERNAL_TOUCH: i32 = 0x02;
    const NID_READY: i32 = 0x80;
    digitizer & NID_READY != 0 && digitizer & (NID_INTEGRATED_TOUCH | NID_EXTERNAL_TOUCH) != 0
}

/// Whether a keyboard is attached (a raw input device of the keyboard's kind).
pub fn has_keyboard() -> bool {
    let size = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0u32;
    // SAFETY: the count is written (no list asked for).
    unsafe { GetRawInputDeviceList(None, &mut count, size) };
    if count == 0 {
        return false;
    }
    let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize];
    // SAFETY: the list has room for `count` entries, as said.
    let got = unsafe { GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, size) };
    got != u32::MAX && list[..got.min(count) as usize].iter().any(|d| d.dwType == RIM_TYPEKEYBOARD)
}

/// Whether a microphone is there (a wave input device).
pub fn has_microphone() -> bool {
    // SAFETY: a query.
    unsafe { waveInGetNumDevs() > 0 }
}

/// Whether a camera is there: a present device interface of KSCATEGORY_VIDEO_CAMERA.
pub fn has_camera() -> bool {
    const VIDEO_CAMERAS: GUID = GUID::from_u128(0xe5323777_f976_4f5b_9b55_b94699c46e44);
    let mut size = 0u32;
    // SAFETY: the size (in characters of the list) is written; no device id.
    let result = unsafe {
        CM_Get_Device_Interface_List_SizeW(
            &mut size,
            &VIDEO_CAMERAS,
            PCWSTR::null(),
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        )
    };
    result == CR_SUCCESS && size > 1 // (an empty list is its terminating 0)
}

use ::windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, HMENU};

// ---- Frames, menus, layered windows (W7) ------------------------------------------------------------------------

impl Message {
    /// The window it is for (none: the thread's).
    pub fn hwnd(&self) -> Hwnd {
        Hwnd(self.0.hwnd.0 as isize)
    }
}

impl WindowMessage {
    /// WM_NCCALCSIZE's rectangle: the window's proposed one (wParam TRUE: NCCALCSIZE_PARAMS' first; else the RECT),
    /// which the client area's is to replace.
    pub fn calc_rect(&self) -> Option<Rect> {
        if self.id != ::windows::Win32::UI::WindowsAndMessaging::WM_NCCALCSIZE || self.l == 0 {
            return None;
        }
        // SAFETY: WM_NCCALCSIZE's lParam points to an NCCALCSIZE_PARAMS (wParam TRUE), whose first member is the
        // RECT, or to a RECT (FALSE): valid while the message is handled (see `setting_name`).
        Some(Rect::of(unsafe { *(self.l as *const RECT) }))
    }

    /// WM_NCCALCSIZE answered: the client area's rectangle `r` (in the window's parent's coordinates, as given).
    pub fn set_calc_rect(&self, r: Rect) {
        if self.id != ::windows::Win32::UI::WindowsAndMessaging::WM_NCCALCSIZE || self.l == 0 {
            return;
        }
        // SAFETY: see `calc_rect`; the handler may write the rectangle.
        unsafe { *(self.l as *mut RECT) = r.raw() };
    }

    /// WM_WINDOWPOSCHANGING answered: the window kept at the bottom of the z-order, whatever the change was (an
    /// activation that would raise it included).
    pub fn keep_at_bottom(&self) {
        if self.id != ::windows::Win32::UI::WindowsAndMessaging::WM_WINDOWPOSCHANGING || self.l == 0 {
            return;
        }
        // SAFETY: WM_WINDOWPOSCHANGING's lParam points to a WINDOWPOS the handler may change, valid while the
        // message is handled (see `setting_name`).
        let pos = unsafe { &mut *(self.l as *mut ::windows::Win32::UI::WindowsAndMessaging::WINDOWPOS) };
        pos.hwndInsertAfter = ::windows::Win32::UI::WindowsAndMessaging::HWND_BOTTOM;
        pos.flags &= !::windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER;
    }

    /// WM_GETMINMAXINFO answered: maximized, the window is `width` × `height` at (x, y), relative to its monitor's
    /// top left (an undecorated window maximized over the work area, not the whole monitor).
    pub fn set_maximized_rect(&self, x: i32, y: i32, width: i32, height: i32) {
        if self.id != ::windows::Win32::UI::WindowsAndMessaging::WM_GETMINMAXINFO || self.l == 0 {
            return;
        }
        // SAFETY: see `set_max_track_size`.
        let info = unsafe { &mut *(self.l as *mut ::windows::Win32::UI::WindowsAndMessaging::MINMAXINFO) };
        info.ptMaxPosition = POINT { x, y };
        info.ptMaxSize = POINT { x: width, y: height };
    }
}

/// The frame's insets with `style` and `ex_style` at `dpi` (what `AdjustWindowRectExForDpi` adds around a client
/// area; `menu`: a menu bar's row in the top one): left, top, right, bottom.
pub fn frame_insets(style: WINDOW_STYLE, ex_style: WINDOW_EX_STYLE, dpi: u32, menu: bool) -> (i32, i32, i32, i32) {
    let mut r = RECT::default();
    // SAFETY: `r` is read and written.
    let _ = unsafe { AdjustWindowRectExForDpi(&mut r, style, menu, ex_style, dpi) };
    (-r.left, -r.top, r.right, r.bottom)
}

impl Hwnd {
    /// WM_NCMOUSELEAVE asked for when the mouse leaves the window's non-client area (once); whether Windows will.
    pub fn track_mouse_leave_nonclient(self) -> bool {
        let mut track = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE | ::windows::Win32::UI::Input::KeyboardAndMouse::TME_NONCLIENT,
            hwndTrack: self.raw(),
            dwHoverTime: 0,
        };
        // SAFETY: `track` lives through the call.
        unsafe { TrackMouseEvent(&mut track) }.is_ok()
    }

    /// Its top-level window (itself for one).
    pub fn root(self) -> Hwnd {
        // SAFETY: a query; a window gone gives none.
        let root = unsafe { ::windows::Win32::UI::WindowsAndMessaging::GetAncestor(self.raw(), GA_ROOT) };
        Hwnd(root.0 as isize)
    }

    /// Its system menu shown at (x, y) on the screen, its items as the window is (Restore while maximized or
    /// minimized, Move and Size while floating, Size while resizable, Minimize while `minimizable`, Maximize while
    /// `maximizable`, Close the default), and the command picked carried out (posted as WM_SYSCOMMAND, as Windows' own
    /// menu does). Modal (its own loop) until done.
    pub fn show_system_menu(self, x: i32, y: i32, resizable: bool, minimizable: bool, maximizable: bool) {
        use ::windows::Win32::UI::WindowsAndMessaging as w;
        let (maximized, minimized) = (self.is_maximized(), self.is_minimized());
        let floating = !maximized && !minimized;
        // SAFETY: the window's own system menu (Windows keeps it); its items enabled by command; the popup tracked
        // on the window, its command returned (TPM_RETURNCMD) rather than sent.
        unsafe {
            let menu = w::GetSystemMenu(self.raw(), false);
            if menu.is_invalid() {
                return;
            }
            let state = |on: bool| if on { w::MF_ENABLED } else { w::MF_GRAYED };
            let _ = w::EnableMenuItem(menu, w::SC_RESTORE, w::MF_BYCOMMAND | state(!floating));
            let _ = w::EnableMenuItem(menu, w::SC_MOVE, w::MF_BYCOMMAND | state(floating));
            let _ = w::EnableMenuItem(menu, w::SC_SIZE, w::MF_BYCOMMAND | state(floating && resizable));
            let _ = w::EnableMenuItem(menu, w::SC_MINIMIZE, w::MF_BYCOMMAND | state(!minimized && minimizable));
            let _ = w::EnableMenuItem(menu, w::SC_MAXIMIZE, w::MF_BYCOMMAND | state(!maximized && maximizable));
            let _ = w::EnableMenuItem(menu, w::SC_CLOSE, w::MF_BYCOMMAND | w::MF_ENABLED);
            let _ = w::SetMenuDefaultItem(menu, w::SC_CLOSE, 0);
            let flags = w::TPM_RETURNCMD | w::TPM_LEFTALIGN | w::TPM_TOPALIGN | w::TPM_RIGHTBUTTON;
            let command = w::TrackPopupMenu(menu, flags, x, y, None, self.raw(), None).0;
            if command != 0 {
                self.post(w::WM_SYSCOMMAND, command as usize, 0);
            }
        }
    }

    /// Its menu bar `menu` (none: none), shown at once.
    pub fn set_menu(self, menu: Option<&Menu>) {
        // SAFETY: a menu this module made (kept by the caller while the window shows it), or none.
        unsafe {
            let _ = ::windows::Win32::UI::WindowsAndMessaging::SetMenu(self.raw(), menu.map(|m| m.raw()));
            let _ = ::windows::Win32::UI::WindowsAndMessaging::DrawMenuBar(self.raw());
        }
    }

    /// Whether it has a menu bar.
    pub fn has_menu(self) -> bool {
        // SAFETY: a query.
        !unsafe { ::windows::Win32::UI::WindowsAndMessaging::GetMenu(self.raw()) }.is_invalid()
    }

    /// A layered window's picture (`surface`'s pixels) shown, at its size, blended with what is behind by its
    /// alpha (premultiplied); whether Windows took it.
    pub fn update_layered(self, surface: &LayeredSurface) -> bool {
        use ::windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
        let size = ::windows::Win32::Foundation::SIZE { cx: surface.width, cy: surface.height };
        let origin = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: the surface's DC holds its DIB section (selected while it lives); the sizes and points live through
        // the call; the window keeps its place (no destination point).
        unsafe {
            ::windows::Win32::UI::WindowsAndMessaging::UpdateLayeredWindow(
                self.raw(),
                None,
                None,
                Some(&size),
                Some(surface.dc),
                Some(&origin),
                ::windows::Win32::Foundation::COLORREF(0),
                Some(&blend),
                ::windows::Win32::UI::WindowsAndMessaging::ULW_ALPHA,
            )
        }
        .is_ok()
    }
}

/// An icon made from straight RGBA pixels (a window's), destroyed when it goes.
#[derive(Debug)]
pub struct Icon(HICON);

impl Icon {
    /// `rgba` (`width` × `height`, the top row first) as an icon with an alpha channel (a 32-bit DIB with a mask
    /// all zeros); none if it can't be made.
    pub fn from_rgba(width: i32, height: i32, rgba: &[u8]) -> Option<Icon> {
        if width <= 0 || height <= 0 || rgba.len() < (width * height * 4) as usize {
            return None;
        }
        let header = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // (top-down)
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: the info lives through the call; the section's memory (width × height × 4 bytes, BGRA) is
        // written below while the bitmap lives; the mask is a 1-bit bitmap of zeros (the alpha decides).
        unsafe {
            let color: HBITMAP = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            if bits.is_null() {
                let _ = DeleteObject(HGDIOBJ(color.0));
                return None;
            }
            let pixels = std::slice::from_raw_parts_mut(bits as *mut u8, (width * height * 4) as usize);
            for (out, p) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(rgba.as_chunks::<4>().0) {
                out.copy_from_slice(&[p[2], p[1], p[0], p[3]]);
            }
            let mask_bytes = vec![0u8; (((width + 15) / 16 * 2) * height) as usize];
            let mask = CreateBitmap(width, height, 1, 1, Some(mask_bytes.as_ptr() as *const c_void));
            let icon_info = ICONINFO { fIcon: BOOL(1), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
            let icon = CreateIconIndirect(&icon_info);
            let _ = DeleteObject(HGDIOBJ(color.0));
            let _ = DeleteObject(HGDIOBJ(mask.0));
            icon.ok().map(Icon)
        }
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: an icon this made (CreateIconIndirect), destroyed once.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

/// The system metric `index` at `dpi` (per-monitor: a border's width at the window's DPI).
pub fn system_metric_for_dpi(index: SYSTEM_METRICS_INDEX, dpi: u32) -> i32 {
    // SAFETY: a query.
    unsafe { ::windows::Win32::UI::HiDpi::GetSystemMetricsForDpi(index, dpi) }
}

/// Until DWM has composed the next frame (what paces a window presented without a swapchain); at once where it
/// can't say.
pub fn dwm_flush() {
    // SAFETY: no arguments.
    let _ = unsafe { ::windows::Win32::Graphics::Dwm::DwmFlush() };
}

/// The virtual key typing `c` on the keyboard's layout, and whether Shift is held for it (`VkKeyScanW`); none where
/// no key types it (or only with Ctrl and Alt: AltGr's).
pub fn key_of_character(c: char) -> Option<(u16, bool)> {
    let mut units = [0u16; 2];
    let [unit] = c.encode_utf16(&mut units) else { return None };
    // SAFETY: a query of the thread's layout.
    let scan = unsafe { ::windows::Win32::UI::Input::KeyboardAndMouse::VkKeyScanW(*unit) };
    let (vk, shifts) = ((scan as u16) & 0xff, ((scan as u16) >> 8) & 0xff);
    (scan != -1 && shifts & 0b110 == 0).then_some((vk, shifts & 1 != 0))
}

/// A menu (a window's menu bar, its submenus with it) made from its entries, destroyed when it goes with their icons'
/// bitmaps.
pub struct Menu {
    menu: HMENU,
    bitmaps: Vec<HBITMAP>,
}

impl Menu {
    /// A menu bar of `menus` (each a submenu with its items); none if Windows can't make it.
    pub fn bar(menus: &[super::menus::Entry]) -> Option<Menu> {
        // SAFETY: a new menu, ours until it is destroyed (with the submenus inserted into it).
        let menu = unsafe { ::windows::Win32::UI::WindowsAndMessaging::CreateMenu() }.ok()?;
        let mut made = Menu { menu, bitmaps: Vec::new() };
        for (i, entry) in menus.iter().enumerate() {
            made.insert(menu, i as u32, entry);
        }
        Some(made)
    }

    fn raw(&self) -> HMENU {
        self.menu
    }

    /// `entry` inserted into `into` at `at`: a submenu with its items, a separator, or a command (checked, a radio
    /// item's dot, disabled as it says; its icon an alpha bitmap beside it).
    fn insert(&mut self, into: HMENU, at: u32, entry: &super::menus::Entry) {
        use ::windows::Win32::UI::WindowsAndMessaging as w;
        use kompoz_ui::window::MenuItemKind;
        let mut text = wide(&entry.label);
        let mut info = w::MENUITEMINFOW {
            cbSize: std::mem::size_of::<w::MENUITEMINFOW>() as u32,
            fMask: w::MIIM_FTYPE | w::MIIM_STATE,
            ..Default::default()
        };
        if entry.kind == MenuItemKind::Separator {
            info.fType = w::MFT_SEPARATOR;
        } else {
            info.fMask |= w::MIIM_STRING;
            info.dwTypeData = ::windows::core::PWSTR(text.as_mut_ptr());
            info.cch = (text.len() - 1) as u32;
        }
        if matches!(entry.kind, MenuItemKind::RadioButton { .. }) {
            info.fType |= w::MFT_RADIOCHECK;
        }
        if matches!(entry.kind, MenuItemKind::Checkbox { checked: true } | MenuItemKind::RadioButton { selected: true })
        {
            info.fState |= w::MFS_CHECKED;
        }
        if !entry.enabled {
            info.fState |= w::MFS_DISABLED;
        }
        if let Some(id) = entry.id {
            info.fMask |= w::MIIM_ID;
            info.wID = id as u32;
        }
        if let Some(bitmap) = entry.icon.as_ref().and_then(|i| premultiplied_bitmap(i.width, i.height, &i.rgba)) {
            info.fMask |= w::MIIM_BITMAP;
            info.hbmpItem = bitmap;
            self.bitmaps.push(bitmap);
        }
        if entry.kind == MenuItemKind::Menu {
            // SAFETY: a new popup menu, owned by `into` once inserted (destroyed with it).
            if let Ok(sub) = unsafe { w::CreatePopupMenu() } {
                for (i, child) in entry.items.iter().enumerate() {
                    self.insert(sub, i as u32, child);
                }
                info.fMask |= w::MIIM_SUBMENU;
                info.hSubMenu = sub;
            }
        }
        // SAFETY: `info` and its text live through the call (Windows copies the text); the menu is ours.
        let _ = unsafe { w::InsertMenuItemW(into, at, true, &info) };
    }

    /// The items' texts and states as Windows has them (tests): a menu's (`path`: indexes at each level) items'
    /// labels, whether each is checked, disabled, a separator, and its command id.
    #[cfg(test)]
    pub fn items(&self, path: &[usize]) -> Vec<(String, bool, bool, u32)> {
        use ::windows::Win32::UI::WindowsAndMessaging as w;
        let mut menu = self.menu;
        // SAFETY: queries of the menu (and its submenus) this made; the text buffer is written up to its length.
        unsafe {
            for &i in path {
                menu = w::GetSubMenu(menu, i as i32);
            }
            let count = w::GetMenuItemCount(Some(menu)).max(0);
            (0..count as u32)
                .map(|i| {
                    let mut text = [0u16; 128];
                    let mut info = w::MENUITEMINFOW {
                        cbSize: std::mem::size_of::<w::MENUITEMINFOW>() as u32,
                        fMask: w::MIIM_FTYPE | w::MIIM_STATE | w::MIIM_ID | w::MIIM_STRING,
                        dwTypeData: ::windows::core::PWSTR(text.as_mut_ptr()),
                        cch: text.len() as u32,
                        ..Default::default()
                    };
                    let _ = w::GetMenuItemInfoW(menu, i, true, &mut info);
                    let label = String::from_utf16_lossy(&text[..info.cch as usize]);
                    let separator = info.fType.0 & w::MFT_SEPARATOR.0 != 0;
                    let label = if separator { "-".to_string() } else { label };
                    // (A real Windows reports every separator disabled, wine doesn't: a separator's state isn't ours.)
                    let disabled = !separator && info.fState.0 & w::MFS_DISABLED.0 != 0;
                    (label, info.fState.0 & w::MFS_CHECKED.0 != 0, disabled, info.wID)
                })
                .collect()
        }
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        // SAFETY: the menu this made (taken off its window first by the caller: a window's menu is destroyed with
        // it otherwise), its submenus destroyed with it; the bitmaps its items showed, no longer shown.
        unsafe {
            let _ = ::windows::Win32::UI::WindowsAndMessaging::DestroyMenu(self.menu);
            for b in self.bitmaps.drain(..) {
                let _ = DeleteObject(HGDIOBJ(b.0));
            }
        }
    }
}

/// Straight RGBA as a 32-bit top-down DIB section of premultiplied BGRA (what a menu item's bitmap blends by its
/// alpha with); none if it can't be made.
fn premultiplied_bitmap(width: i32, height: i32, rgba: &[u8]) -> Option<HBITMAP> {
    if width <= 0 || height <= 0 || rgba.len() < (width * height * 4) as usize {
        return None;
    }
    let header = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width,
        biHeight: -height,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        ..Default::default()
    };
    let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
    let mut bits: *mut c_void = std::ptr::null_mut();
    // SAFETY: the info lives through the call; the section's memory (width × height × 4 bytes) is written below.
    unsafe {
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            return None;
        }
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u8, (width * height * 4) as usize);
        for (out, p) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(rgba.as_chunks::<4>().0) {
            let a = p[3] as u32;
            let pm = |c: u8| ((c as u32 * a + 127) / 255) as u8;
            out.copy_from_slice(&[pm(p[2]), pm(p[1]), pm(p[0]), p[3]]);
        }
        Some(bitmap)
    }
}

/// An accelerator table (a window's menu bar's shortcuts), destroyed when it goes.
pub struct Accelerators(::windows::Win32::UI::WindowsAndMessaging::HACCEL);

impl Accelerators {
    /// The table of `accels`; none if there are none or Windows can't make it.
    pub fn new(accels: &[super::menus::Accel]) -> Option<Accelerators> {
        use ::windows::Win32::UI::WindowsAndMessaging as w;
        if accels.is_empty() {
            return None;
        }
        let table: Vec<w::ACCEL> = accels
            .iter()
            .map(|a| w::ACCEL { fVirt: w::ACCEL_VIRT_FLAGS(a.flags), key: a.key, cmd: a.command })
            .collect();
        // SAFETY: the table lives through the call (Windows copies it).
        unsafe { w::CreateAcceleratorTableW(&table) }.ok().map(Accelerators)
    }

    /// `message` (a key's, for `hwnd` or a window in it) turned into `hwnd`'s WM_COMMAND if it is one of the
    /// table's shortcuts (and its item isn't disabled); whether it was (then it isn't dispatched).
    pub fn translate(&self, hwnd: Hwnd, message: &Message) -> bool {
        // SAFETY: the table is alive; the message is one PeekMessageW gave.
        unsafe { ::windows::Win32::UI::WindowsAndMessaging::TranslateAcceleratorW(hwnd.raw(), self.0, &message.0) != 0 }
    }
}

impl Drop for Accelerators {
    fn drop(&mut self) {
        // SAFETY: the table this made, destroyed once.
        let _ = unsafe { ::windows::Win32::UI::WindowsAndMessaging::DestroyAcceleratorTable(self.0) };
    }
}

/// What a layered window shows: a 32-bit top-down DIB section of premultiplied BGRA selected into a memory DC of
/// its own, `width` × `height`, kept between frames (made again at another size).
pub struct LayeredSurface {
    dc: ::windows::Win32::Graphics::Gdi::HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    pub width: i32,
    pub height: i32,
}

impl LayeredSurface {
    /// A surface `width` × `height`; none if it can't be made.
    pub fn new(width: i32, height: i32) -> Option<LayeredSurface> {
        use ::windows::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC, SelectObject};
        if width <= 0 || height <= 0 {
            return None;
        }
        let header = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: a memory DC compatible with the screen, the DIB section selected into it (the old bitmap kept to
        // put back before both go); freed on failure.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            if bits.is_null() {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
                let _ = DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, HGDIOBJ(bitmap.0));
            Some(LayeredSurface { dc, bitmap, old, bits: bits as *mut u8, width, height })
        }
    }

    /// `rgba` (premultiplied, `width` × `height` as the surface, the top row first) copied in as BGRA.
    pub fn write(&mut self, rgba: &[u8]) {
        let len = (self.width * self.height * 4) as usize;
        if rgba.len() < len {
            return;
        }
        // SAFETY: the section's memory is `len` bytes, alive while the surface is (GDI isn't using it meanwhile:
        // UpdateLayeredWindow reads it only during its call, on this thread).
        let pixels = unsafe { std::slice::from_raw_parts_mut(self.bits, len) };
        for (out, p) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(rgba.as_chunks::<4>().0) {
            *out = [p[2], p[1], p[0], p[3]];
        }
    }
}

impl Drop for LayeredSurface {
    fn drop(&mut self) {
        use ::windows::Win32::Graphics::Gdi::{DeleteDC, SelectObject};
        // SAFETY: the DC and bitmap this made: the old bitmap put back, then both freed once.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

impl Hwnd {
    /// (stage 19) The window among the clipboard's format listeners (`on`: each change a WM_CLIPBOARDUPDATE) or no
    /// longer; whether it is as asked.
    pub fn listen_to_clipboard(self, on: bool) -> bool {
        use ::windows::Win32::System::DataExchange::{AddClipboardFormatListener, RemoveClipboardFormatListener};
        // SAFETY: see the module's notes on handles.
        unsafe {
            if on { AddClipboardFormatListener(self.raw()) } else { RemoveClipboardFormatListener(self.raw()) }.is_ok()
        }
    }

    /// `menu` (a popup) shown at (x, y) of the screen for this window — brought to the foreground first, as a
    /// notification icon's popup needs to close when the user clicks elsewhere; WM_NULL posted after it, Windows'
    /// documented need —, above the point and on the side menus drop on where it fits; the command picked (0: none).
    /// Modal (its own loop) until done.
    pub fn track_popup(self, menu: &Menu, x: i32, y: i32) -> u32 {
        use ::windows::Win32::UI::WindowsAndMessaging as w;
        let right = system_metric(w::SM_MENUDROPALIGNMENT) != 0;
        let flags = w::TPM_RETURNCMD
            | w::TPM_NONOTIFY
            | w::TPM_RIGHTBUTTON
            | w::TPM_BOTTOMALIGN
            | if right { w::TPM_RIGHTALIGN } else { w::TPM_LEFTALIGN };
        self.set_foreground();
        // SAFETY: a popup menu this module made, alive through the call; the window ours.
        let command = unsafe { w::TrackPopupMenu(menu.raw(), flags, x, y, None, self.raw(), None) }.0;
        self.post(w::WM_NULL, 0, 0);
        command.max(0) as u32
    }

    /// (stage 20) `menu` (a popup) shown as the window's context menu at `anchor` (the screen's px: a point's empty
    /// rectangle, or a part's bounds): its top corner at the anchor's bottom (left, or right where the system drops
    /// menus to the left), kept off the anchor (`TPM_VERTICAL` with the anchor excluded: above it where there is no
    /// room below); the command picked (0: none). Modal (its own loop) until done.
    pub fn track_context_menu(self, menu: &Menu, anchor: Rect) -> u32 {
        use ::windows::Win32::UI::WindowsAndMessaging as w;
        let right = system_metric(w::SM_MENUDROPALIGNMENT) != 0;
        let flags = w::TPM_RETURNCMD
            | w::TPM_NONOTIFY
            | w::TPM_RIGHTBUTTON
            | w::TPM_TOPALIGN
            | w::TPM_VERTICAL
            | if right { w::TPM_RIGHTALIGN } else { w::TPM_LEFTALIGN };
        let params = w::TPMPARAMS {
            cbSize: std::mem::size_of::<w::TPMPARAMS>() as u32,
            rcExclude: RECT { left: anchor.left, top: anchor.top, right: anchor.right, bottom: anchor.bottom },
        };
        let x = if right { anchor.right } else { anchor.left };
        // SAFETY: a popup menu this module made, alive through the call; the window ours; the parameters live
        // through it.
        let command = unsafe { w::TrackPopupMenuEx(menu.raw(), flags.0, x, anchor.bottom, self.raw(), Some(&params)) };
        self.post(w::WM_NULL, 0, 0);
        command.0.max(0) as u32
    }
}

/// (stage 20) The popup menu shown now on the thread ended (`EndMenu`), as a press outside it would.
pub fn end_menu() {
    // SAFETY: no arguments; nothing if no menu is shown.
    let _ = unsafe { ::windows::Win32::UI::WindowsAndMessaging::EndMenu() };
}

/// (stage 20) Windows' popup menus of the process (a context menu's, a tray icon's) dark or light as `dark` says —
/// the window's frame's theme (the system's) —, through uxtheme's preferred app mode (Windows 10 1903's, looked up by
/// ordinal: what the system's own programs' menus follow, as Explorer's and the Terminal's); nothing before 1903
/// (light menus there, the ordinals another function's), nor where uxtheme hasn't them (wine).
pub fn menus_dark(dark: bool) {
    use std::sync::OnceLock;
    type SetPreferredAppMode = unsafe extern "system" fn(i32) -> i32;
    type FlushMenuThemes = unsafe extern "system" fn();
    static FUNCTIONS: OnceLock<Option<(usize, usize)>> = OnceLock::new();
    let functions = *FUNCTIONS.get_or_init(|| {
        if windows_build() < 18362 {
            return None;
        }
        let uxtheme = wide("uxtheme.dll");
        // SAFETY: uxtheme loaded from the system's folder (kept for the process); ordinals 135 and 136 are
        // SetPreferredAppMode and FlushMenuThemes from 1903 on.
        unsafe {
            use ::windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
            let module = LoadLibraryExW(PCWSTR(uxtheme.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let ordinal = |n: usize| ::windows::core::PCSTR(n as *const u8);
            let set = GetProcAddress(module, ordinal(135))?;
            let flush = GetProcAddress(module, ordinal(136))?;
            Some((set as usize, flush as usize))
        }
    });
    let Some((set, flush)) = functions else { return };
    // (PreferredAppMode: 2 ForceDark, 3 ForceLight)
    // SAFETY: the functions looked up above, of these signatures.
    unsafe {
        let set: SetPreferredAppMode = std::mem::transmute(set);
        let flush: FlushMenuThemes = std::mem::transmute(flush);
        set(if dark { 2 } else { 3 });
        flush();
    }
}

/// (stage 20) The system's build number (ntdll's `RtlGetVersion`: the true one, whatever the program's manifest
/// says); 0 where it can't be had.
pub fn windows_build() -> u32 {
    #[repr(C)]
    struct OsVersionInfo {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        csd: [u16; 128],
    }
    type RtlGetVersion = unsafe extern "system" fn(*mut OsVersionInfo) -> i32;
    let ntdll = wide("ntdll.dll");
    // SAFETY: ntdll is loaded in every process; RtlGetVersion fills the structure whose size it is given.
    unsafe {
        let Ok(module) = GetModuleHandleW(PCWSTR(ntdll.as_ptr())) else { return 0 };
        let Some(f) = GetProcAddress(module, ::windows::core::s!("RtlGetVersion")) else { return 0 };
        let get: RtlGetVersion = std::mem::transmute(f);
        let mut info = OsVersionInfo { size: 0, major: 0, minor: 0, build: 0, platform: 0, csd: [0; 128] };
        info.size = std::mem::size_of::<OsVersionInfo>() as u32;
        if get(&mut info) == 0 { info.build } else { 0 }
    }
}

impl Menu {
    /// A popup menu of `items` (a notification icon's); none if Windows can't make it.
    pub fn popup(items: &[super::menus::Entry]) -> Option<Menu> {
        // SAFETY: a new popup menu, ours until it is destroyed (with its submenus).
        let menu = unsafe { ::windows::Win32::UI::WindowsAndMessaging::CreatePopupMenu() }.ok()?;
        let mut made = Menu { menu, bitmaps: Vec::new() };
        for (i, entry) in items.iter().enumerate() {
            made.insert(menu, i as u32, entry);
        }
        Some(made)
    }
}

/// (stage 17 V7) The HDR of the monitor `hwnd` is on (its peak and black, cd/m²), where Windows' HDR is on there (its
/// DXGI output in HDR10's color space); none on an SDR one.
pub fn monitor_hdr(hwnd: Hwnd) -> Option<(f32, f32)> {
    use ::windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
    use ::windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput6};
    use ::windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
    use ::windows_core::Interface;
    // SAFETY: the monitor the window is on; DXGI's factory, adapters and outputs enumerated, their descriptions read.
    unsafe {
        let monitor = MonitorFromWindow(hwnd.raw(), MONITOR_DEFAULTTONEAREST);
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut a = 0;
        while let Ok(adapter) = factory.EnumAdapters1(a) {
            let mut o = 0;
            while let Ok(output) = adapter.EnumOutputs(o) {
                if let Ok(output) = output.cast::<IDXGIOutput6>()
                    && let Ok(desc) = output.GetDesc1()
                    && desc.Monitor == monitor
                {
                    return (desc.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)
                        .then_some((desc.MaxLuminance.max(203.0), desc.MinLuminance.max(0.0)));
                }
                o += 1;
            }
            a += 1;
        }
        None
    }
}
