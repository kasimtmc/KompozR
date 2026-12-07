//! The view's Vulkan surface (C++'s openWindow's Vulkan part): `VK_KHR_android_surface` on the `ANativeWindow` the
//! view's surface has now. Android gives the view another window each time the app comes back from the background
//! (none while it is away): the device asks [`VulkanSurface::native_window`] which one it is before each frame and
//! makes its surface again for a new one; its swapchain is made at the view's size as it last changed (the keyboard,
//! a split screen, a rotation), the display's turn drawn by us; its alpha the compositor's (the view translucent)
//! only while an external surface is behind it (`external_surface`), else opaque. An FFI module: its one `unsafe`
//! block says why it holds.

#![allow(unsafe_code)]

use kompoz_gpu::device::vulkan::VulkanSurface;
use kompoz_gpu::device::vulkan::ash::{self, vk};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// KompozView is translucent now (an external surface's picture behind it, shown through the app's transparent
/// pixels; KompozView's `nativeTranslucent`, before its surface is made again for it — its format —, so that the
/// next swapchain is made for it); the process's one view's.
pub(super) static TRANSLUCENT: AtomicBool = AtomicBool::new(false);

/// What the GPU device presents with: a surface of the native window `window` holds (its address; 0 while the view
/// has none). The platform keeps each window alive until the device has let go of its surface
/// (`AppCore::surface_changed`, which waits for the render thread, where the device is, before the window is released).
/// Its alpha is the compositor's while [`TRANSLUCENT`] says so.
pub(super) fn surface(window: Arc<AtomicUsize>) -> VulkanSurface {
    let made_for = window.clone();
    VulkanSurface {
        instance_extensions: vec![ash::khr::surface::NAME, ash::khr::android_surface::NAME],
        create_surface: Box::new(move |entry, instance| {
            let native = made_for.load(Ordering::Acquire);
            if native == 0 {
                return None;
            }
            let loader = ash::khr::android_surface::Instance::new(entry, instance);
            let info = vk::AndroidSurfaceCreateInfoKHR::default().window(native as *mut vk::ANativeWindow);
            // SAFETY: the instance was made with VK_KHR_android_surface (this surface's instance_extensions); the
            // window is alive (the platform holds a reference on it until the device let go of this surface).
            unsafe { loader.create_android_surface(&info, None) }.ok()
        }),
        native_window: Some(Box::new(move || window.load(Ordering::Acquire))),
        // (The SurfaceView's size as surfaceChanged last told it: the loader's own keeps the last swapchain's.)
        size_is_drawable: true,
        transparent: Some(Box::new(|| TRANSLUCENT.load(Ordering::Acquire))),
        frame_sink: None,
    }
}
