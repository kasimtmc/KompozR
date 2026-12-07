//! (stage 17 V7) Native layers on Windows ([`NativeLayer`]: a video's, media3's SurfaceView way): a child window of
//! the app's at the layer's place, cut by its window region to the part that shows less what the app draws over it
//! (the WebView's way on macOS: the app's controls and subtitles show there), transparent to the mouse (the app's
//! window takes it), the player presenting into it with a flip swapchain of its own (Media Foundation's engine
//! transferring its frames into its back buffer: composited by DWM, nothing copied to the app). What the app draws
//! translucently over the picture shows the app's own frame there, not the picture blended under it.

#![allow(unsafe_code)]

use crate::webview_overlay::shown_parts;
use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use ::windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, HRGN, RGN_OR, SetWindowRgn};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::UI::WindowsAndMessaging as wm;
use ::windows::core::w;
use kompoz_graphics::IntRect;
use kompoz_ui::platform::{NativeLayer, NativeLayerHandle};
use std::cell::{Cell, RefCell};
use std::sync::OnceLock;

/// The child windows' procedure: transparent to the mouse (the app's window under it takes it).
unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == wm::WM_NCHITTEST {
        return LRESULT(wm::HTTRANSPARENT as isize);
    }
    // SAFETY: the default procedure with what the system gave.
    unsafe { wm::DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// The child windows' class, registered once.
fn class() -> bool {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    *REGISTERED.get_or_init(|| {
        // SAFETY: a window class of this module's, registered once with a procedure that lives forever.
        unsafe {
            let Ok(module) = GetModuleHandleW(None) else { return false };
            let class = wm::WNDCLASSEXW {
                cbSize: std::mem::size_of::<wm::WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(procedure),
                hInstance: module.into(),
                lpszClassName: w!("KompozVideoLayer"),
                ..Default::default()
            };
            wm::RegisterClassExW(&class) != 0
        }
    })
}

pub(super) struct WinLayer {
    hwnd: HWND,
    bounds: Cell<Option<IntRect>>,
    visible: Cell<Option<IntRect>>,
    covered: RefCell<Vec<IntRect>>,
}

impl WinLayer {
    /// A child window of `parent`'s, hidden until placed.
    pub(super) fn new(parent: HWND) -> Option<WinLayer> {
        if !class() {
            return None;
        }
        // SAFETY: a child window of the app's window (alive while it is: a child goes with its parent), of this
        // module's class.
        let hwnd = unsafe {
            wm::CreateWindowExW(
                wm::WS_EX_NOACTIVATE,
                w!("KompozVideoLayer"),
                w!(""),
                wm::WS_CHILD | wm::WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                Some(parent),
                None,
                GetModuleHandleW(None).ok().map(Into::into),
                None,
            )
            .ok()?
        };
        Some(WinLayer { hwnd, bounds: Cell::new(None), visible: Cell::new(None), covered: RefCell::new(Vec::new()) })
    }

    /// The window at the layer's bounds, its region the visible part less what is covered (none left: hidden).
    fn lay_out(&self) {
        let Some(b) = self.bounds.get() else { return };
        let visible = self.visible.get().filter(|v| v.right > v.left && v.bottom > v.top);
        let covered: Vec<IntRect> = self
            .covered
            .borrow()
            .iter()
            .map(|r| IntRect::new(r.left - b.left, r.top - b.top, r.right - b.left, r.bottom - b.top))
            .collect();
        let parts = visible.map(|v| shown_parts(v, &covered).unwrap_or_else(|| vec![v]));
        // SAFETY: our child window placed, its region set (the system owns a region once set) or hidden.
        unsafe {
            match parts.filter(|p| !p.is_empty()) {
                None => {
                    let _ = wm::ShowWindow(self.hwnd, wm::SW_HIDE);
                }
                Some(parts) => {
                    let region: HRGN = CreateRectRgn(0, 0, 0, 0);
                    for p in &parts {
                        let part = CreateRectRgn(p.left, p.top, p.right, p.bottom);
                        CombineRgn(Some(region), Some(region), Some(part), RGN_OR);
                        let _ = DeleteObject(part.into());
                    }
                    let _ = wm::SetWindowPos(
                        self.hwnd,
                        Some(wm::HWND_TOP),
                        b.left,
                        b.top,
                        b.width().max(1),
                        b.height().max(1),
                        wm::SWP_NOACTIVATE | wm::SWP_SHOWWINDOW,
                    );
                    SetWindowRgn(self.hwnd, Some(region), true);
                }
            }
        }
    }
}

impl NativeLayer for WinLayer {
    fn handle(&self) -> NativeLayerHandle {
        NativeLayerHandle::Win32 { hwnd: self.hwnd.0 as isize }
    }

    fn place(&self, bounds: IntRect, visible: Option<IntRect>) {
        self.bounds.set(Some(bounds));
        self.visible.set(visible);
        self.lay_out();
    }

    fn set_covered(&self, covered: &[IntRect]) {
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

impl Drop for WinLayer {
    fn drop(&mut self) {
        // SAFETY: our child window, destroyed once.
        let _ = unsafe { wm::DestroyWindow(self.hwnd) };
    }
}
