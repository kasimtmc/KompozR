//! The Win32 calls the tray's Windows backend makes (stage 20 WP4c: moved here from the core platform's `sys` with
//! the tray): the notification area's icons (`Shell_NotifyIconW`), icons made from pixels, the metrics and DPI the
//! pictures are made at, the helper window's timers and message filter. `unsafe` stays in this module.

use ::windows::Win32::Foundation::{HWND, POINT};
use ::windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, HBITMAP,
    HGDIOBJ, MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint,
};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, HICON, ICONINFO, KillTimer, LoadIconW, SYSTEM_METRICS_INDEX, SetTimer,
};
use ::windows::core::{BOOL, PCWSTR};
use std::ffi::c_void;

/// A window's handle (its value): the platform's helper window, where the icons' callbacks come.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hwnd(pub isize);

impl Hwnd {
    fn raw(self) -> HWND {
        HWND(self.0 as *mut c_void)
    }

    /// A timer of the window's own: WM_TIMER with `id` every `ms`.
    pub(crate) fn set_timer(self, id: usize, ms: u32) {
        // SAFETY: no timer procedure: WM_TIMER messages to the window.
        unsafe { SetTimer(Some(self.raw()), id, ms, None) };
    }

    pub(crate) fn kill_timer(self, id: usize) {
        // SAFETY: the window's own timer.
        let _ = unsafe { KillTimer(Some(self.raw()), id) };
    }

    /// Message `message` let in from processes of lower integrity too (an elevated app's window still hears the
    /// shell's "TaskbarCreated"); where Windows has no such filter (wine), nothing.
    pub(crate) fn allow_message(self, message: u32) {
        use ::windows::Win32::UI::WindowsAndMessaging::{ChangeWindowMessageFilterEx, MSGFLT_ALLOW};
        // SAFETY: the window's own filter; no information asked back.
        let _ = unsafe { ChangeWindowMessageFilterEx(self.raw(), message, MSGFLT_ALLOW, None) };
    }
}

/// The UTF-16 of `s`, zero-terminated.
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The process's module (the executable's).
fn instance() -> ::windows::Win32::Foundation::HINSTANCE {
    // SAFETY: the process's own module (none: the executable's).
    unsafe { GetModuleHandleW(PCWSTR::null()) }
        .map(|m| ::windows::Win32::Foundation::HINSTANCE(m.0))
        .unwrap_or_default()
}

/// The last Win32 error, as text (for the log).
pub(crate) fn last_error() -> String {
    std::io::Error::last_os_error().to_string()
}

/// The system metric `index` at `dpi`.
pub(crate) fn system_metric_for_dpi(index: SYSTEM_METRICS_INDEX, dpi: u32) -> i32 {
    // SAFETY: a query.
    unsafe { ::windows::Win32::UI::HiDpi::GetSystemMetricsForDpi(index, dpi) }
}

/// The system's DPI.
fn system_dpi() -> u32 {
    // SAFETY: a query.
    unsafe { ::windows::Win32::UI::HiDpi::GetDpiForSystem() }.max(1)
}

/// An icon made from straight RGBA pixels (a tray icon's picture), destroyed when it goes.
#[derive(Debug)]
pub(crate) struct Icon(HICON);

impl Icon {
    /// `rgba` (`width` × `height`, the top row first) as an icon with an alpha channel (a 32-bit DIB with a mask
    /// all zeros); none if it can't be made.
    pub(crate) fn from_rgba(width: i32, height: i32, rgba: &[u8]) -> Option<Icon> {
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

impl Icon {
    /// The program's icon (its resource 1, else Windows' application icon) at `size` pixels, owned.
    pub(crate) fn program(size: i32) -> Option<Icon> {
        use ::windows::Win32::UI::WindowsAndMessaging as w;
        // SAFETY: loads the program's own resource by id (MAKEINTRESOURCE(1)) as a new icon (not shared: destroyed by
        // its `Icon`), else copies Windows' shared application icon into one of ours.
        unsafe {
            let own = w::LoadImageW(
                Some(instance()),
                PCWSTR(std::ptr::without_provenance(1)),
                w::IMAGE_ICON,
                size,
                size,
                w::LR_DEFAULTCOLOR,
            );
            if let Ok(h) = own
                && !h.is_invalid()
            {
                return Some(Icon(HICON(h.0)));
            }
            let shared = LoadIconW(None, w::IDI_APPLICATION).ok()?;
            w::CopyIcon(shared).ok().map(Icon)
        }
    }
}

/// What an icon of the notification area is told (`Shell_NotifyIconW`): its picture, its tooltip, a notification.
pub(crate) struct NotifyIcon<'a> {
    pub hwnd: Hwnd,
    pub id: u32,
    /// The message its callbacks come to the window as (NIF_MESSAGE).
    pub callback: Option<u32>,
    pub icon: Option<&'a Icon>,
    /// Its tooltip, zero-terminated, at most 128 units (NIF_TIP | NIF_SHOWTIP: the shell's own tooltip).
    pub tip: Option<&'a [u16]>,
    /// A notification: its title (64 units), its text (256), its icon's flags (NIIF_*), the picture of NIIF_USER.
    pub info: Option<(&'a [u16], &'a [u16], u32, Option<&'a Icon>)>,
}

impl NotifyIcon<'_> {
    fn data(&self) -> ::windows::Win32::UI::Shell::NOTIFYICONDATAW {
        use ::windows::Win32::UI::Shell as s;
        let mut d = s::NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<s::NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd.raw(),
            uID: self.id,
            ..Default::default()
        };
        let copy = |into: &mut [u16], text: &[u16]| {
            let n = text.len().min(into.len());
            into[..n].copy_from_slice(&text[..n]);
            if let Some(last) = into.last_mut() {
                *last = 0;
            }
        };
        if let Some(message) = self.callback {
            d.uFlags |= s::NIF_MESSAGE;
            d.uCallbackMessage = message;
        }
        if let Some(icon) = self.icon {
            d.uFlags |= s::NIF_ICON;
            d.hIcon = icon.0;
        }
        if let Some(tip) = self.tip {
            d.uFlags |= s::NIF_TIP | s::NIF_SHOWTIP;
            copy(&mut d.szTip, tip);
        }
        if let Some((title, text, flags, picture)) = self.info {
            d.uFlags |= s::NIF_INFO;
            copy(&mut d.szInfoTitle, title);
            copy(&mut d.szInfo, text);
            d.dwInfoFlags = s::NOTIFY_ICON_INFOTIP_FLAGS(flags);
            if let Some(p) = picture {
                d.hBalloonIcon = p.0;
            }
        }
        d
    }

    /// Put in the notification area, then told it speaks NOTIFYICON_VERSION_4 (its callbacks' events and anchors);
    /// whether the shell took it.
    pub(crate) fn add(&self) -> bool {
        use ::windows::Win32::UI::Shell as s;
        let mut d = self.data();
        // SAFETY: `d` is a NOTIFYICONDATAW whose cbSize says so, its handles the caller's (alive through the call:
        // the shell copies the icons).
        unsafe {
            if !s::Shell_NotifyIconW(s::NIM_ADD, &d).as_bool() {
                return false;
            }
            d.Anonymous.uVersion = s::NOTIFYICON_VERSION_4;
            let _ = s::Shell_NotifyIconW(s::NIM_SETVERSION, &d);
        }
        true
    }

    /// What it says changed on the icon there (a notification shown); whether the shell took it.
    pub(crate) fn modify(&self) -> bool {
        use ::windows::Win32::UI::Shell as s;
        let d = self.data();
        // SAFETY: as `add`'s.
        unsafe { s::Shell_NotifyIconW(s::NIM_MODIFY, &d) }.as_bool()
    }

    /// Taken out of the notification area.
    pub(crate) fn delete(&self) -> bool {
        use ::windows::Win32::UI::Shell as s;
        let d = self.data();
        // SAFETY: as `add`'s.
        unsafe { s::Shell_NotifyIconW(s::NIM_DELETE, &d) }.as_bool()
    }
}

/// The number of the message named `name` (the same in every process of the session: "TaskbarCreated"); 0 if none.
pub(crate) fn register_window_message(name: &str) -> u32 {
    let name = wide(name);
    // SAFETY: the name lives through the call.
    unsafe { ::windows::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW(PCWSTR(name.as_ptr())) }
}

/// Whether a top-level window of class `class` is there (the taskbar's: "Shell_TrayWnd").
pub(crate) fn window_of_class_exists(class: &str) -> bool {
    let class = wide(class);
    // SAFETY: the class name lives through the call; no title asked for.
    unsafe { ::windows::Win32::UI::WindowsAndMessaging::FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()) }
        .is_ok_and(|h| !h.is_invalid())
}

/// (stage 19) The system's double click time, ms (`GetDoubleClickTime`; 500 where it says none).
pub(crate) fn double_click_time() -> u32 {
    // SAFETY: a query of the user's setting.
    let ms = unsafe { ::windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime() };
    if ms > 0 { ms } else { 500 }
}

/// The primary monitor's DPI (where the taskbar's notification area is); the system's where it isn't told.
pub(crate) fn primary_monitor_dpi() -> u32 {
    use ::windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    let (mut x, mut y) = (0u32, 0u32);
    // SAFETY: the primary monitor's handle (a query), the DPIs written.
    let ok = unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y)
    };
    if ok.is_ok() && x > 0 { x } else { system_dpi() }
}
