//! A renderer of the app's own drawing into an external surface: here a colour filling it, through the NDK's
//! `ANativeWindow_lock` (a software renderer's way; a player's GPU renderer makes an EGL or Vulkan surface of the same
//! `ANativeWindow`, libmpv takes the `android.view.Surface` as its `wid`). Off Android there is no surface: nothing.

use kompoz::foundation::external_surface::AndroidSurface;

/// Fills `surface` (`width` by `height` px) with `rgba`: whether it could.
#[cfg(target_os = "android")]
pub fn fill(surface: &AndroidSurface, width: i32, height: i32, rgba: [u8; 4]) -> bool {
    use std::ffi::c_void;

    /// The NDK's `ANativeWindow_Buffer`.
    #[repr(C)]
    struct Buffer {
        width: i32,
        height: i32,
        stride: i32,
        format: i32,
        bits: *mut c_void,
        reserved: [u32; 6],
    }

    #[link(name = "android")]
    unsafe extern "C" {
        fn ANativeWindow_setBuffersGeometry(window: *mut c_void, width: i32, height: i32, format: i32) -> i32;
        fn ANativeWindow_lock(window: *mut c_void, buffer: *mut Buffer, dirty: *mut c_void) -> i32;
        fn ANativeWindow_unlockAndPost(window: *mut c_void) -> i32;
    }

    /// `AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM` (`WINDOW_FORMAT_RGBA_8888`).
    const RGBA_8888: i32 = 1;

    let window = surface.native_window();
    if window.is_null() || !surface.is_valid() || width <= 0 || height <= 0 {
        return false;
    }
    let mut buffer = Buffer { width: 0, height: 0, stride: 0, format: 0, bits: std::ptr::null_mut(), reserved: [0; 6] };
    // SAFETY: the window is the surface's, valid until its `on_destroyed` returns (this runs on the UI thread, where
    // that is told, so it can't go meanwhile); the buffer is locked, written within its stride and height, and posted.
    unsafe {
        ANativeWindow_setBuffersGeometry(window, width, height, RGBA_8888);
        if ANativeWindow_lock(window, &mut buffer, std::ptr::null_mut()) != 0 || buffer.bits.is_null() {
            return false;
        }
        let pixel = u32::from_ne_bytes(rgba);
        let rows = buffer.height.max(0) as usize;
        let stride = buffer.stride.max(0) as usize;
        let words = std::slice::from_raw_parts_mut(buffer.bits.cast::<u32>(), rows * stride);
        for row in words.chunks_mut(stride.max(1)) {
            row[..buffer.width.max(0) as usize].fill(pixel);
        }
        ANativeWindow_unlockAndPost(window);
    }
    true
}

/// Fills `surface` (none off Android: false).
#[cfg(not(target_os = "android"))]
pub fn fill(surface: &AndroidSurface, width: i32, height: i32, rgba: [u8; 4]) -> bool {
    let _ = (surface, width, height, rgba);
    false
}
