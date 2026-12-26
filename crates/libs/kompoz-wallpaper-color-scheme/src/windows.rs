//! The wallpaper's own colors on Windows (Linux's backend's counterpart): the wallpaper of the monitor the app's
//! window is on (IDesktopWallpaper: each monitor's own, a slideshow's picture now), else the desktop's (the
//! `Control Panel\Desktop` key's `Wallpaper`, what SPI_GETDESKWALLPAPER says), else the copy Windows keeps of it
//! (`%APPDATA%\Microsoft\Windows\Themes\TranscodedWallpaper`, the picture a slideshow or a deleted file leaves);
//! its palette worked out by what Linux's shares ([`palette`](crate::palette)) on a thread of its own, and again
//! whenever it may have changed — Windows tells the platform's helper window (WM_SETTINGCHANGE's
//! SPI_SETDESKWALLPAPER, a display changed: this library's hook on it, `kompoz_platform_sys::windows::helper`), and
//! the picture is looked at again every 30 seconds (a slideshow's next one, a picture replaced in place, its file's
//! time, the app's window on another monitor). A palette that came is told (the library's notify). (Stage 20 U2: the
//! core's desktop services' until then.)

#![allow(unsafe_code)]

use crate::palette::{PaletteWork, report_unusable};
use crate::{Notify, WallpaperSource};
use ::windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, HWND, LPARAM, MAX_PATH, RECT};
use ::windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use ::windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use ::windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use ::windows::Win32::System::Threading::{CreateEventW, GetCurrentThreadId, SetEvent, WaitForSingleObject};
use ::windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper};
use ::windows::Win32::UI::WindowsAndMessaging as wm;
use ::windows::core::{BOOL, PCWSTR, PWSTR};
use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

/// The desktop's key: its `Wallpaper` value.
const DESKTOP: &str = r"Control Panel\Desktop";

/// WM_SETTINGCHANGE's wParam for the wallpaper (SPI_SETDESKWALLPAPER).
const SPI_SETDESKWALLPAPER: usize = 0x0014;

/// A monitor's rectangle on the virtual screen.
type Rect = RECT;

/// `s` as a 0-terminated UTF-16 string.
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A REG_SZ (or REG_EXPAND_SZ, expanded) value of the user's (none: not there).
fn user_string(key: &str, value: &str) -> Option<String> {
    let (key, value) = (wide(key), wide(value));
    let mut text = vec![0u16; 1024];
    let mut size = (text.len() * 2) as u32;
    // SAFETY: the strings live through the call; `text` is `size` writable bytes, the size said; the call writes a
    // 0-terminated string of at most that many.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ, // (a REG_EXPAND_SZ too, expanded)
            None,
            Some(text.as_mut_ptr() as *mut c_void),
            Some(&mut size),
        )
    };
    if read != ERROR_SUCCESS {
        return None;
    }
    let n = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..n]))
}

/// The monitor the first visible window of thread `thread` (the app's UI thread) is on: its rectangle.
fn app_monitor(thread: u32) -> Option<Rect> {
    unsafe extern "system" fn first_visible(hwnd: HWND, found: LPARAM) -> BOOL {
        // SAFETY: a window of the enumeration, alive through the callback.
        if unsafe { wm::IsWindowVisible(hwnd) }.as_bool() {
            // SAFETY: `found` is the address of the caller's `Option<HWND>`, alive through the enumeration.
            unsafe { *(found.0 as *mut Option<HWND>) = Some(hwnd) };
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut found: Option<HWND> = None;
    // SAFETY: the callback writes `found` (alive through the call) and nothing else.
    let _ = unsafe { wm::EnumThreadWindows(thread, Some(first_visible), LPARAM(&mut found as *mut _ as isize)) };
    let hwnd = found?;
    // SAFETY: a window of the app's; the nearest monitor is always one.
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: `info` is a MONITORINFO with its size set, written by the call.
    unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool().then_some(info.rcMonitor)
}

kompoz_runtime::tls::thread_local! {
    /// The source the helper window's messages wake (the UI thread's).
    static WATCHED: RefCell<Weak<Shared>> = const { RefCell::new(Weak::new()) };
}

/// The helper window's messages (this library's hook): the wallpaper set, a display changed — looked at again.
fn helper_message(_hwnd: isize, message: u32, wparam: usize, _lparam: isize) -> Option<isize> {
    let wallpaper = message == wm::WM_SETTINGCHANGE && wparam == SPI_SETDESKWALLPAPER;
    if wallpaper || message == wm::WM_DISPLAYCHANGE {
        WATCHED.with(|w| {
            if let Some(shared) = w.borrow().upgrade() {
                shared.wake();
            }
        });
    }
    None
}

/// The library's source on Windows (on the UI thread: the app's windows are its).
pub(crate) fn source(notify: Notify) -> Option<Box<dyn WallpaperSource>> {
    // SAFETY: no arguments.
    let thread = unsafe { GetCurrentThreadId() };
    let wallpaper = Wallpaper::start(notify, thread)?;
    WATCHED.with(|w| *w.borrow_mut() = Arc::downgrade(&wallpaper.shared));
    kompoz_platform_sys::windows::helper::on_message(helper_message);
    Some(Box::new(wallpaper))
}

impl WallpaperSource for Wallpaper {
    fn palette(&self) -> Option<DynamicTonalPalette> {
        Wallpaper::palette(self)
    }
}

/// How often the picture is looked at again without being told.
const LOOK_AGAIN: Duration = Duration::from_secs(30);

/// What the thread and the platform share.
struct Shared {
    running: AtomicBool,
    palette: Mutex<Option<DynamicTonalPalette>>,
    /// The app's UI thread: its window's monitor's wallpaper.
    thread: u32,
    /// The thread's wake (an auto-reset event's handle: look again, a palette came, stop).
    wake: isize,
    notify: Notify,
}

impl Shared {
    fn wake(&self) {
        // SAFETY: the event is open while this is (closed as the last of the threads holding it lets it go).
        let _ = unsafe { SetEvent(HANDLE(self.wake as *mut c_void)) };
    }

    /// The palette now: told if it changed.
    fn tell(&self, value: Option<DynamicTonalPalette>) {
        {
            let mut palette = self.palette.lock().unwrap_or_else(|e| e.into_inner());
            if *palette == value {
                return;
            }
            *palette = value;
        }
        (self.notify)();
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: made by `Wallpaper::start`, closed once, here: no thread holds it any more.
        let _ = unsafe { CloseHandle(HANDLE(self.wake as *mut c_void)) };
    }
}

/// The wallpaper's colors, found and followed on a thread of its own.
pub(crate) struct Wallpaper {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Wallpaper {
    /// Looking for it from now on, for the monitor of thread `thread`'s window; each palette that comes told.
    pub(crate) fn start(notify: Notify, thread: u32) -> Option<Wallpaper> {
        // SAFETY: no attributes, no name: an anonymous auto-reset event, not set.
        let wake = unsafe { CreateEventW(None, false, false, PCWSTR::null()) }.ok()?;
        let shared = Arc::new(Shared {
            running: AtomicBool::new(true),
            palette: Mutex::new(None),
            thread,
            wake: wake.0 as isize,
            notify,
        });
        let theirs = shared.clone();
        let thread = std::thread::Builder::new().name("kompoz-wallpaper".into()).spawn(move || run(&theirs)).ok()?;
        Some(Wallpaper { shared, thread: Some(thread) })
    }

    /// The latest palette; none: no wallpaper found (or it couldn't be read).
    pub(crate) fn palette(&self) -> Option<DynamicTonalPalette> {
        *self.shared.palette.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for Wallpaper {
    fn drop(&mut self) {
        self.shared.running.store(false, Ordering::SeqCst);
        self.shared.wake();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Which wallpaper: its path and its file's time.
type Key = (Option<String>, Option<SystemTime>);

/// The thread: COM for IDesktopWallpaper, then the wallpaper read whenever it may have changed (its path or its
/// file's time differ), its palette worked out on a thread of its own and told when it comes, unless the wallpaper
/// changed again by then (Linux's loop).
fn run(shared: &Arc<Shared>) {
    // SAFETY: this thread's COM, in the multithreaded apartment (no messages to pump); balanced below.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let mut told: Option<Key> = None;
    let mut working: Option<(Key, PaletteWork)> = None;
    while shared.running.load(Ordering::SeqCst) {
        let monitor = app_monitor(shared.thread);
        let path = find_wallpaper(monitor, com);
        let stamp = path.as_ref().and_then(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
        let key: Key = (path.clone(), stamp);
        let ready = working.as_ref().filter(|(k, _)| *k == key).and_then(|(_, work)| work.take());
        if let Some(palette) = ready {
            working = None;
            if palette.is_none()
                && let Some(path) = &key.0
            {
                report_unusable(path);
            }
            told = Some(key);
            shared.tell(palette);
        } else if told.as_ref() == Some(&key) {
            working = None; // (back to the one told before another's palette came: that one stops)
        } else if working.as_ref().is_none_or(|(k, _)| *k != key) {
            working = None; // (one for a wallpaper no longer shown stops)
            match path {
                Some(path) => {
                    let wake = shared.clone();
                    working = Some((key, PaletteWork::start(path, move || wake.wake())));
                }
                None => {
                    told = Some(key);
                    shared.tell(None);
                }
            }
        }
        // SAFETY: the event is open while `shared` is.
        let _ = unsafe { WaitForSingleObject(HANDLE(shared.wake as *mut c_void), LOOK_AGAIN.as_millis() as u32) };
    }
    drop(working); // (a palette still being worked out told to stop, not waited for)
    if com {
        // SAFETY: balanced with the CoInitializeEx above, on this thread.
        unsafe { CoUninitialize() };
    }
}

/// Where the wallpaper is: the one of the monitor at `monitor` (IDesktopWallpaper, where COM is there and has it),
/// else the desktop's, else the copy Windows keeps; none if no picture is (a solid color).
fn find_wallpaper(monitor: Option<Rect>, com: bool) -> Option<String> {
    // (A picture Windows names that isn't there is told once, then the next place looked at.)
    let usable = |p: &str| {
        let file = !p.is_empty() && std::path::Path::new(p).is_file();
        if !file && !p.is_empty() {
            report_unusable(p);
        }
        file
    };
    if com && let Some(p) = monitor_wallpaper(monitor).filter(|p| usable(p)) {
        return Some(p);
    }
    // (The key's value first: what SPI_GETDESKWALLPAPER says on Windows, kept by it; wine's SPI_GETDESKWALLPAPER is
    // a process's copy, not told when another process sets the wallpaper.)
    if let Some(p) = user_string(DESKTOP, "Wallpaper").filter(|p| usable(p)) {
        return Some(p);
    }
    if let Some(p) = desk_wallpaper().filter(|p| usable(p)) {
        return Some(p);
    }
    let transcoded = std::env::var_os("APPDATA")
        .map(|d| PathBuf::from(d).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"))
        .filter(|p| p.is_file())?;
    // (empty when the desktop is a solid color)
    std::fs::metadata(&transcoded).ok().filter(|m| m.len() > 0)?;
    Some(transcoded.to_string_lossy().into_owned())
}

/// SPI_GETDESKWALLPAPER: the desktop's picture's path (empty: none).
fn desk_wallpaper() -> Option<String> {
    let mut path = [0u16; MAX_PATH as usize + 1];
    // SAFETY: pvParam is `path`, uiParam its length in characters; the call writes a 0-terminated path into it.
    let read = unsafe {
        wm::SystemParametersInfoW(
            wm::SPI_GETDESKWALLPAPER,
            path.len() as u32,
            Some(path.as_mut_ptr() as *mut c_void),
            wm::SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.ok()?;
    let n = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    Some(String::from_utf16_lossy(&path[..n]))
}

/// A COM string the callee allocated, as a String (freed).
fn take_string(s: PWSTR) -> Option<String> {
    if s.is_null() {
        return None;
    }
    // SAFETY: a 0-terminated string from the call that returned it; read before it is freed, freed once.
    let text = unsafe { s.to_string() }.ok();
    // SAFETY: allocated with CoTaskMemAlloc by the callee (IDesktopWallpaper's strings are).
    unsafe { CoTaskMemFree(Some(s.0 as *const c_void)) };
    text
}

/// IDesktopWallpaper's picture for the monitor at `monitor` (the one containing its middle; the first where none
/// does, or none is given): a slideshow's current picture too.
fn monitor_wallpaper(monitor: Option<Rect>) -> Option<String> {
    // SAFETY: COM is initialized on this thread (the caller's `com`); the object is released as it goes.
    let wallpaper: IDesktopWallpaper = unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }.ok()?;
    // SAFETY: a call on the object made above.
    let count = unsafe { wallpaper.GetMonitorDevicePathCount() }.ok()?;
    let mut first = None;
    for i in 0..count {
        // SAFETY: as above; the path is the callee's, taken (freed) at once.
        let Some(id) = take_string(unsafe { wallpaper.GetMonitorDevicePathAt(i) }.unwrap_or(PWSTR::null())) else {
            continue;
        };
        let wide = wide(&id);
        // SAFETY: as above; `wide` is 0-terminated and lives through the calls.
        let rect = unsafe { wallpaper.GetMonitorRECT(PCWSTR(wide.as_ptr())) };
        // SAFETY: as above.
        let path = take_string(unsafe { wallpaper.GetWallpaper(PCWSTR(wide.as_ptr())) }.unwrap_or(PWSTR::null()));
        let Some(path) = path.filter(|p| !p.is_empty()) else { continue };
        let contains = match (monitor, rect) {
            (Some(m), Ok(r)) => {
                let (x, y) = ((m.left + m.right) / 2, (m.top + m.bottom) / 2);
                r.left <= x && x < r.right && r.top <= y && y < r.bottom
            }
            _ => false,
        };
        if contains {
            return Some(path);
        }
        first.get_or_insert(path);
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_graphics::Color;
    use kompoz_graphics::material_color::hct::Hct;
    use std::time::Instant;

    /// The wallpaper set as Settings sets it (written, its change told to the windows: SPIF_SENDCHANGE).
    fn set_wallpaper(path: &str) -> bool {
        let mut w = wide(path);
        // SAFETY: pvParam is the path's 0-terminated string, alive through the call.
        unsafe {
            wm::SystemParametersInfoW(
                wm::SPI_SETDESKWALLPAPER,
                0,
                Some(w.as_mut_ptr() as *mut c_void),
                wm::SPIF_UPDATEINIFILE | wm::SPIF_SENDCHANGE,
            )
        }
        .is_ok()
    }

    /// The wallpaper set (as the core's desktop test set it before stage 20 U2): its palette comes, the wallpaper
    /// put back after. Unless KOMPOZ_NO_WALLPAPER_COLORS.
    #[test]
    fn the_wallpaper_gives_its_palette() {
        if kompoz_runtime::environment::var_os("KOMPOZ_NO_WALLPAPER_COLORS").is_some() {
            return;
        }
        struct Restore(Option<String>);
        impl Drop for Restore {
            fn drop(&mut self) {
                if let Some(path) = &self.0 {
                    set_wallpaper(path);
                }
            }
        }
        let _restore = Restore(desk_wallpaper());
        let path = std::env::temp_dir().join(format!("kompoz-wallpaper-{}.bmp", std::process::id()));
        std::fs::write(&path, crate::palette::test_bmp(0xD32F2F, 64, 48)).unwrap();
        assert!(set_wallpaper(&path.to_string_lossy()), "the wallpaper set");
        // SAFETY: no arguments.
        let thread = unsafe { GetCurrentThreadId() };
        let told = Arc::new(AtomicBool::new(false));
        let t = told.clone();
        let wallpaper = Wallpaper::start(Arc::new(move || t.store(true, Ordering::SeqCst)), thread).expect("started");
        let hue = Hct::from_color(DynamicTonalPalette::from_seed(Color::hex(0xD32F2F)).accent1[8]).hue();
        let red = || wallpaper.palette().is_some_and(|p| (Hct::from_color(p.accent1[8]).hue() - hue).abs() < 8.0);
        let deadline = Instant::now() + Duration::from_secs(20);
        while !red() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(red(), "the wallpaper's palette");
        assert!(told.load(Ordering::SeqCst), "told");
        drop(wallpaper);
        let _ = std::fs::remove_file(path);
    }
}
