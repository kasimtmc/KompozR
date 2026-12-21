//! KompozR's OpenGL ES 3 / WebGL 2 GPU backend, a KompozR library (stage 20): for old and limited hardware — a GPU
//! without a Vulkan driver (or with one on the broken-driver list), a browser without WebGPU. OpenGL ES 3.0 through
//! EGL on Linux (Wayland, X11, or no window: the GPU picked as Vulkan picks it, else Mesa's surfaceless platform) and
//! Android, WebGL 2 on the web; the core's renderer draws through it as through its own backends, with the same
//! shaders (their GLSL ES 3.00, generated from the Slang sources with the others by `cargo xtask shaders`,
//! kompoz-gpu's `gles` feature: a build without this library carries none of it). No desktop OpenGL.
//!
//! Registered as the platform starts ([`install`]: `Backend::Gles`, kompoz-gpu's [`register_backend`]), it is the
//! app's to choose (`GpuBackend::Gles`, `KOMPOZ_GPU=gles`) and the platform's automatic order's after its own:
//! Linux Vulkan on a GPU, then OpenGL ES on a GPU (a renderer on the CPU refused there: `Surface::gpu_only`), then
//! Vulkan on the CPU (lavapipe), then OpenGL ES on whatever there is; Android Vulkan, then OpenGL ES; the web WebGPU,
//! then WebGL 2. Elsewhere (Windows, Apple's systems) it registers nothing.
//!
//! What it can't, beside the core's backends (docs/limits.md): HDR, zero-copy video (decoded frames are uploaded;
//! the web copies a `<video>`'s frames), GPU timing, pipelines made on another thread; 16-bit normalized textures
//! and float targets only where the driver has them.
//!
//! A KompozR library: the umbrella `kompoz` links it with its `gles` feature; an app on the crates directly names it
//! once: `kompoz_platform::link_libraries!(kompoz_gpu_gles);`. A test making devices itself calls [`install`].
//!
//! [`register_backend`]: https://docs.rs/kompoz-gpu (kompoz_gpu::device::register_backend)

#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

#[cfg(any(target_os = "linux", target_os = "android", target_family = "wasm"))]
mod device;
#[cfg(any(target_os = "linux", target_os = "android"))]
mod egl;
#[cfg(any(target_os = "linux", target_os = "android", target_family = "wasm"))]
mod gl;

/// Registers the OpenGL ES backend with the device layer (where it is: Linux, Android, the web; once is enough, again
/// does nothing). The library's registration hook calls it; a test making devices itself calls it first.
pub fn install() {
    #[cfg(any(target_os = "linux", target_os = "android", target_family = "wasm"))]
    {
        use kompoz_gpu::device::{Backend, BackendFactory, Device, Surface};
        fn create(surface: Surface) -> Result<Box<dyn Device>, String> {
            Ok(Box::new(device::GlesDevice::new(surface)?))
        }
        if kompoz_gpu::device::registered(Backend::Gles).is_none() {
            kompoz_gpu::device::register_backend(BackendFactory { backend: Backend::Gles, create });
        }
    }
}

fn register() {
    install();
}

kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-gpu-gles").on_register(register));
