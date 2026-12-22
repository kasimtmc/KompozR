//! EGL natively (Linux, Android): libEGL loaded at run time, a display of the window system's (Wayland's, X11's,
//! Android's; none: Mesa's surfaceless platform, else the default display), an OpenGL ES 3.0 context, and a window
//! surface presented to (Wayland's through a `wl_egl_window` of libwayland-egl). Used on the thread that made it.

#![allow(unsafe_code)]

use std::ffi::{CStr, c_void};

use kompoz_gpu::device::{GlesSurface, GlesWindow};
use kompoz_platform_sys::dl::Library;

use crate::gl::Gl;

type EglDisplay = *mut c_void;
type EglConfig = *mut c_void;
type EglContext = *mut c_void;
type EglSurface = *mut c_void;

const NONE: i32 = 0x3038;
const SUCCESS: i32 = 0x3000;
const CONTEXT_LOST: i32 = 0x300E;
const SURFACE_TYPE: i32 = 0x3033;
const WINDOW_BIT: i32 = 0x0004;
const RENDERABLE_TYPE: i32 = 0x3040;
const OPENGL_ES3_BIT: i32 = 0x0040;
const RED_SIZE: i32 = 0x3024;
const GREEN_SIZE: i32 = 0x3023;
const BLUE_SIZE: i32 = 0x3022;
const ALPHA_SIZE: i32 = 0x3021;
const NATIVE_VISUAL_ID: i32 = 0x302E;
const OPENGL_ES_API: u32 = 0x30A0;
const CONTEXT_MAJOR_VERSION: i32 = 0x3098;
const CONTEXT_MINOR_VERSION: i32 = 0x30FB;
const EXTENSIONS: i32 = 0x3055;
const WIDTH: i32 = 0x3057;
const HEIGHT: i32 = 0x3056;
const PLATFORM_X11_KHR: u32 = 0x31D5;
const PLATFORM_WAYLAND_KHR: u32 = 0x31D8;
const PLATFORM_SURFACELESS_MESA: u32 = 0x31DD;
const PLATFORM_DEVICE_EXT: u32 = 0x313F;
const DEVICE_EXT: isize = 0x322C;
const DRM_DEVICE_FILE_EXT: i32 = 0x3233;
const DRM_RENDER_NODE_FILE_EXT: i32 = 0x3377;
const RENDERER_EXT: i32 = 0x335F;

/// libEGL's functions the device calls.
struct Functions {
    get_proc_address: unsafe extern "C" fn(*const u8) -> *mut c_void,
    get_display: unsafe extern "C" fn(*mut c_void) -> EglDisplay,
    initialize: unsafe extern "C" fn(EglDisplay, *mut i32, *mut i32) -> u32,
    query_string: unsafe extern "C" fn(EglDisplay, i32) -> *const u8,
    bind_api: unsafe extern "C" fn(u32) -> u32,
    choose_config: unsafe extern "C" fn(EglDisplay, *const i32, *mut EglConfig, i32, *mut i32) -> u32,
    get_config_attrib: unsafe extern "C" fn(EglDisplay, EglConfig, i32, *mut i32) -> u32,
    create_context: unsafe extern "C" fn(EglDisplay, EglConfig, EglContext, *const i32) -> EglContext,
    destroy_context: unsafe extern "C" fn(EglDisplay, EglContext) -> u32,
    create_window_surface: unsafe extern "C" fn(EglDisplay, EglConfig, *mut c_void, *const i32) -> EglSurface,
    destroy_surface: unsafe extern "C" fn(EglDisplay, EglSurface) -> u32,
    query_surface: unsafe extern "C" fn(EglDisplay, EglSurface, i32, *mut i32) -> u32,
    make_current: unsafe extern "C" fn(EglDisplay, EglSurface, EglSurface, EglContext) -> u32,
    get_current_context: unsafe extern "C" fn() -> EglContext,
    swap_buffers: unsafe extern "C" fn(EglDisplay, EglSurface) -> u32,
    swap_interval: unsafe extern "C" fn(EglDisplay, i32) -> u32,
    get_error: unsafe extern "C" fn() -> i32,
}

/// libwayland-egl's: a `wl_egl_window` for a `wl_surface`.
struct WaylandEgl {
    _library: Library,
    create: unsafe extern "C" fn(*mut c_void, i32, i32) -> *mut c_void,
    resize: unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32),
    destroy: unsafe extern "C" fn(*mut c_void),
}

/// The window presented to, as EGL has it.
enum Window {
    None,
    Wayland { surface: usize, egl_window: *mut c_void, wayland: WaylandEgl },
    X11 { window: u64 },
    Android { now: Box<dyn Fn() -> usize + Send>, window: usize },
}

/// An OpenGL ES 3.0 context of EGL's, current on this thread, and the window surface it presents to.
pub(crate) struct Egl {
    _egl: Library,
    gles: Library,
    f: Functions,
    display: EglDisplay,
    config: EglConfig,
    context: EglContext,
    surface: EglSurface,
    window: Window,
    /// The window surface's size as last made (Wayland's `wl_egl_window` resized to the drawable's).
    size: (i32, i32),
    lost: bool,
}

/// An OpenGL ES 3 configuration of `display` (of 8-bit red, green and blue, at least `alpha` bits of alpha; for
/// windows where `window`): EGL's first, or the first of the X11 visual `visual`; none if it has none.
fn choose_config(
    f: &Functions,
    display: EglDisplay,
    window: bool,
    alpha: i32,
    visual: Option<u64>,
) -> Option<EglConfig> {
    let attributes = [
        SURFACE_TYPE,
        if window { WINDOW_BIT } else { 0 },
        RENDERABLE_TYPE,
        OPENGL_ES3_BIT,
        RED_SIZE,
        8,
        GREEN_SIZE,
        8,
        BLUE_SIZE,
        8,
        ALPHA_SIZE,
        alpha,
        NONE,
    ];
    let mut configs = [std::ptr::null_mut(); 256];
    let wanted = if visual.is_some() { configs.len() as i32 } else { 1 };
    let mut count = 0;
    // SAFETY: attributes ending in NONE; `wanted` configs written at most, into an array that long.
    let chosen = unsafe { (f.choose_config)(display, attributes.as_ptr(), configs.as_mut_ptr(), wanted, &mut count) };
    if chosen == 0 || count <= 0 {
        return None;
    }
    let configs = &configs[..count.min(wanted) as usize];
    let Some(visual) = visual else { return configs.first().copied() };
    configs.iter().copied().find(|&config| {
        let mut id = 0;
        // SAFETY: one of the display's configs; one integer written.
        let asked = unsafe { (f.get_config_attrib)(display, config, NATIVE_VISUAL_ID, &mut id) };
        asked != 0 && id as u32 as u64 == visual
    })
}

/// A symbol of `library` as the function type `F` (a C function of that signature, as EGL's headers have it).
///
/// # Safety
/// `F` must be the symbol's C function type.
unsafe fn function<F: Copy>(library: &Library, name: &CStr) -> Result<F, String> {
    let p = library.symbol(name).ok_or_else(|| format!("libEGL has no {}", name.to_string_lossy()))?;
    // SAFETY: the caller's: `F` is the symbol's function pointer type, a pointer's size.
    Ok(unsafe { std::mem::transmute_copy::<*mut c_void, F>(&p) })
}

impl Egl {
    /// A context presenting to `surface`'s window (none: drawing only into textures), current on this thread.
    pub(crate) fn new(surface: Option<GlesSurface>) -> Result<(Egl, Gl), String> {
        let android = cfg!(target_os = "android");
        let egl = Library::open(if android { &["libEGL.so"] } else { &["libEGL.so.1", "libEGL.so"] })
            .map_err(|e| format!("no EGL: {e}"))?;
        let gles = Library::open(if android { &["libGLESv2.so"] } else { &["libGLESv2.so.2", "libGLESv2.so"] })
            .map_err(|e| format!("no OpenGL ES: {e}"))?;
        // SAFETY: each EGL function by its name, its signature as egl.h has it.
        let f = unsafe {
            Functions {
                get_proc_address: function(&egl, c"eglGetProcAddress")?,
                get_display: function(&egl, c"eglGetDisplay")?,
                initialize: function(&egl, c"eglInitialize")?,
                query_string: function(&egl, c"eglQueryString")?,
                bind_api: function(&egl, c"eglBindAPI")?,
                choose_config: function(&egl, c"eglChooseConfig")?,
                get_config_attrib: function(&egl, c"eglGetConfigAttrib")?,
                create_context: function(&egl, c"eglCreateContext")?,
                destroy_context: function(&egl, c"eglDestroyContext")?,
                create_window_surface: function(&egl, c"eglCreateWindowSurface")?,
                destroy_surface: function(&egl, c"eglDestroySurface")?,
                query_surface: function(&egl, c"eglQuerySurface")?,
                make_current: function(&egl, c"eglMakeCurrent")?,
                get_current_context: function(&egl, c"eglGetCurrentContext")?,
                swap_buffers: function(&egl, c"eglSwapBuffers")?,
                swap_interval: function(&egl, c"eglSwapInterval")?,
                get_error: function(&egl, c"eglGetError")?,
            }
        };
        let window = surface.map(|s| s.window);
        let display = Egl::display(&f, &egl, window.as_ref())?;
        // SAFETY: a plain call.
        unsafe { (f.bind_api)(OPENGL_ES_API) };
        // (An X11 window's visual's configuration — a transparent window's 32-bit visual has the alpha a compositing
        // manager shows; an opaque one's may have none —, else RGBA8: Wayland's buffers ARGB8888, composited with
        // their alpha while the window shows what is behind it, Android's RGBA_8888.)
        let visual = match &window {
            Some(GlesWindow::X11 { visual, .. }) if *visual != 0 => Some(*visual),
            _ => None,
        };
        let config = visual
            .and_then(|visual| choose_config(&f, display, window.is_some(), 0, Some(visual)))
            .or_else(|| choose_config(&f, display, window.is_some(), 8, None))
            .ok_or("EGL has no OpenGL ES 3 configuration (RGBA8)")?;
        let context_attributes = [CONTEXT_MAJOR_VERSION, 3, CONTEXT_MINOR_VERSION, 0, NONE];
        // SAFETY: the display's config; attributes ending in NONE; no shared context.
        let context = unsafe { (f.create_context)(display, config, std::ptr::null_mut(), context_attributes.as_ptr()) };
        if context.is_null() {
            return Err(format!("eglCreateContext (OpenGL ES 3.0) failed ({:#x})", last_error(&f)));
        }
        let mut this = Egl {
            _egl: egl,
            gles,
            f,
            display,
            config,
            context,
            surface: std::ptr::null_mut(),
            window: Window::None,
            size: (0, 0),
            lost: false,
        };
        this.window = match window {
            None => Window::None,
            Some(GlesWindow::Wayland { surface, .. }) => {
                Window::Wayland { surface, egl_window: std::ptr::null_mut(), wayland: wayland_egl()? }
            }
            Some(GlesWindow::X11 { window, .. }) => Window::X11 { window },
            Some(GlesWindow::Android(now)) => Window::Android { now, window: 0 },
            Some(GlesWindow::Canvas(_)) => return Err("a canvas is the web's".into()),
        };
        // (Without a window the context is current on no surface: EGL_KHR_surfaceless_context, which Mesa and
        // Android's drivers have.)
        this.make_current()?;
        let gl = Gl::load(&|name| this.gles.symbol(name), &|name| {
            // SAFETY: a NUL-terminated name.
            let p = unsafe { (this.f.get_proc_address)(name.as_ptr().cast()) };
            (!p.is_null()).then_some(p)
        })?;
        Ok((this, gl))
    }

    /// The window system's display, initialized (none: the GPU [`pick_device`] picks, else Mesa's surfaceless
    /// platform, else the default display). A window's on the GPU it picks where it was asked for by name
    /// (`KOMPOZ_GPU_DEVICE`) or the app's priority is the discrete GPU (EGL_EXT_explicit_device; else, or where
    /// that display doesn't start, the window system's own: the GPU its screen is on, PRIME's offload GPU with
    /// `__NV_PRIME_RENDER_OFFLOAD=1` / `DRI_PRIME=1`).
    fn display(f: &Functions, egl: &Library, window: Option<&GlesWindow>) -> Result<EglDisplay, String> {
        type GetPlatformDisplay = unsafe extern "C" fn(u32, *mut c_void, *const isize) -> EglDisplay;
        // SAFETY: EGL 1.5's function, its signature egl.h's (a library of 1.4 hasn't it: the default display then).
        let platform: Option<GetPlatformDisplay> = unsafe { function(egl, c"eglGetPlatformDisplay") }.ok();
        // SAFETY: EGL_NO_DISPLAY's client extensions.
        let client = unsafe { c_string((f.query_string)(std::ptr::null_mut(), EXTENSIONS)) };
        // (A window's GPU is the window system's unless another was asked for: no GPU enumerated — waking an
        // Optimus laptop's sleeping one — for nothing.)
        let asked = std::env::var_os("KOMPOZ_GPU_DEVICE").is_some_and(|v| !v.is_empty())
            || kompoz_gpu::device::gpu_priority() == kompoz_gpu::device::GpuPriority::Discrete;
        let device = (!cfg!(target_os = "android") && platform.is_some() && (window.is_none() || asked))
            .then(|| pick_device(f, &client))
            .flatten();
        let initialize = |display: EglDisplay| {
            let (mut major, mut minor) = (0, 0);
            // SAFETY: a display of EGL's (or none: refused); two integers written.
            let done = !display.is_null() && unsafe { (f.initialize)(display, &mut major, &mut minor) } != 0;
            done.then_some(display)
        };
        let (kind, native) = match window {
            Some(GlesWindow::Wayland { display, .. }) => (Some(PLATFORM_WAYLAND_KHR), *display as *mut c_void),
            Some(GlesWindow::X11 { display, .. }) => (Some(PLATFORM_X11_KHR), *display as *mut c_void),
            None => {
                if let (Some(device), Some(get)) = (&device, platform)
                    // SAFETY: a device EGL enumerated, no attributes.
                    && let Some(display) = initialize(unsafe { get(PLATFORM_DEVICE_EXT, device.device, std::ptr::null()) })
                {
                    return Ok(display);
                }
                if !cfg!(target_os = "android") && client.contains("EGL_MESA_platform_surfaceless") {
                    (Some(PLATFORM_SURFACELESS_MESA), std::ptr::null_mut())
                } else {
                    (None, std::ptr::null_mut())
                }
            }
            _ => (None, std::ptr::null_mut()),
        };
        if let (Some(kind), Some(device), Some(get)) = (kind, &device, platform)
            && window.is_some()
            && client.contains("EGL_EXT_explicit_device")
        {
            let attributes = [DEVICE_EXT, device.device as isize, NONE as isize];
            // SAFETY: the window system's display (alive while the window is), the device EGL enumerated.
            if let Some(display) = initialize(unsafe { get(kind, native, attributes.as_ptr()) })
                && on_device(f, display, device.device)
            {
                return Ok(display);
            }
            kompoz_gpu::device::log("kompoz: OpenGL ES: the GPU asked for doesn't draw for this display: its own");
        }
        let display = match (kind, platform) {
            // SAFETY: the window system's display (alive while the window is), no attributes.
            (Some(kind), Some(get)) => unsafe { get(kind, native, std::ptr::null()) },
            // SAFETY: the native display (EGL 1.4: the platform's own kind).
            _ => unsafe { (f.get_display)(native) },
        };
        if display.is_null() {
            return Err("EGL has no display here".into());
        }
        initialize(display).ok_or_else(|| format!("eglInitialize failed ({:#x})", last_error(f)))
    }

    /// The context current on this thread with the window's surface (made, or made again for another window).
    fn make_current(&mut self) -> Result<(), String> {
        if let Window::Android { now, window } = &mut self.window {
            let native = now();
            if native != *window {
                if !self.surface.is_null() {
                    // SAFETY: the surface made for the window before, no longer current after this.
                    unsafe {
                        (self.f.make_current)(self.display, std::ptr::null_mut(), std::ptr::null_mut(), self.context);
                        (self.f.destroy_surface)(self.display, self.surface);
                    }
                    self.surface = std::ptr::null_mut();
                }
                *window = native;
            }
        }
        if self.surface.is_null() {
            let native: *mut c_void = match &mut self.window {
                Window::None => std::ptr::null_mut(),
                // (Made once the drawable's size is known — `resize` — at that size: one made smaller first, its
                // first buffer would be committed at that size (Mesa's buffers follow a resize a frame late), the
                // window mapped at 1x1 for a frame. Until then the context is current on no surface.)
                Window::Wayland { surface, egl_window, wayland } => {
                    if egl_window.is_null() && self.size.0 > 0 && self.size.1 > 0 {
                        // SAFETY: the window's wl_surface (alive while the device is).
                        *egl_window = unsafe { (wayland.create)(*surface as *mut c_void, self.size.0, self.size.1) };
                    }
                    *egl_window
                }
                Window::X11 { window } => *window as usize as *mut c_void,
                Window::Android { window, .. } => *window as *mut c_void,
            };
            if !native.is_null() {
                // SAFETY: the window system's window for this display's config, no attributes.
                self.surface =
                    unsafe { (self.f.create_window_surface)(self.display, self.config, native, [NONE].as_ptr()) };
                if self.surface.is_null() {
                    return Err(format!("eglCreateWindowSurface failed ({:#x})", last_error(&self.f)));
                }
                // (Presented as the compositor shows frames; a platform's loop paces them.)
                // SAFETY: the surface current below.
                unsafe { (self.f.swap_interval)(self.display, 1) };
            }
        }
        // SAFETY: the display's context and surface (or none).
        if unsafe { (self.f.make_current)(self.display, self.surface, self.surface, self.context) } == 0 {
            let error = last_error(&self.f);
            self.lost |= error == CONTEXT_LOST;
            return Err(format!("eglMakeCurrent failed ({error:#x})"));
        }
        Ok(())
    }

    /// Whether a window is presented to now (Android's: none while the app is in the background; Wayland's always,
    /// its surface made at the first `resize`).
    pub(crate) fn has_window(&mut self) -> bool {
        if matches!(self.window, Window::None) {
            return false;
        }
        let _ = self.make_current();
        !self.surface.is_null() || matches!(self.window, Window::Wayland { .. })
    }

    /// The context made current on this thread again if another's is (a thread's one current context: two devices
    /// on one thread, as an app's windows and its bitmaps' on the render thread, each make theirs current first).
    pub(crate) fn current(&mut self) {
        // SAFETY: eglGetCurrentContext takes nothing and reads the thread's EGL state.
        if unsafe { (self.f.get_current_context)() } != self.context {
            let _ = self.make_current();
        }
    }

    /// The window's surface sized `size` (Wayland's resized; the others follow their windows).
    pub(crate) fn resize(&mut self, size: (i32, i32)) {
        if size == self.size {
            return;
        }
        self.size = size;
        match &self.window {
            Window::Wayland { egl_window, wayland, .. } if !egl_window.is_null() => {
                // SAFETY: the window made for the surface.
                unsafe { (wayland.resize)(*egl_window, size.0.max(1), size.1.max(1), 0, 0) };
                // (Mesa's software buffers — llvmpipe's — follow a resize a frame late: the next frame would be
                // presented at the old size, cut or short of the window's new one. The surface made again then, at
                // the window's size.)
                if !self.surface.is_null() && self.surface_size() != size {
                    // SAFETY: the surface made for the window, no longer current after this.
                    unsafe {
                        (self.f.make_current)(self.display, std::ptr::null_mut(), std::ptr::null_mut(), self.context);
                        (self.f.destroy_surface)(self.display, self.surface);
                    }
                    self.surface = std::ptr::null_mut();
                    if let Err(error) = self.make_current() {
                        kompoz_gpu::device::log(&format!("the Wayland window's EGL surface: {error}"));
                    }
                }
            }
            // (The first size: the window's surface made at it, current.)
            Window::Wayland { .. } => {
                if let Err(error) = self.make_current() {
                    kompoz_gpu::device::log(&format!("the Wayland window's EGL surface: {error}"));
                }
            }
            _ => {}
        }
    }

    /// The window surface's size where it isn't the size it was made or resized to (Wayland's, whose buffers EGL
    /// sizes as asked: a frame presented at another size is a bug), else none.
    pub(crate) fn wrong_size(&self) -> Option<(i32, i32)> {
        let size = self.surface_size();
        (matches!(self.window, Window::Wayland { .. }) && !self.surface.is_null() && size != self.size).then_some(size)
    }

    /// The window surface's size as EGL has it.
    pub(crate) fn surface_size(&self) -> (i32, i32) {
        if self.surface.is_null() {
            return (0, 0);
        }
        let (mut w, mut h) = (0, 0);
        // SAFETY: the display's surface; one integer written each.
        unsafe {
            (self.f.query_surface)(self.display, self.surface, WIDTH, &mut w);
            (self.f.query_surface)(self.display, self.surface, HEIGHT, &mut h);
        }
        (w, h)
    }

    /// The window's surface shown (what default framebuffer 0 holds).
    pub(crate) fn swap(&mut self) {
        if self.surface.is_null() {
            return;
        }
        // SAFETY: the display's surface, current.
        if unsafe { (self.f.swap_buffers)(self.display, self.surface) } == 0 {
            let error = last_error(&self.f);
            if error == CONTEXT_LOST {
                self.lost = true;
            } else if error != SUCCESS {
                kompoz_gpu::device::log(&format!("eglSwapBuffers failed ({error:#x})"));
            }
        }
    }

    /// The window's surface let go of (Android's surfaceDestroyed): made again for the next window.
    pub(crate) fn surface_changed(&mut self) {
        if let Window::Android { now, .. } = &self.window
            && now() == 0
            && !self.surface.is_null()
        {
            // SAFETY: the surface made for the window, no longer current after this.
            unsafe {
                (self.f.make_current)(self.display, std::ptr::null_mut(), std::ptr::null_mut(), self.context);
                (self.f.destroy_surface)(self.display, self.surface);
            }
            self.surface = std::ptr::null_mut();
            if let Window::Android { window, .. } = &mut self.window {
                *window = 0;
            }
            let _ = self.make_current();
        }
    }

    /// The context lost (a GPU's reset): the device is made again.
    pub(crate) fn lost(&self) -> bool {
        self.lost
    }
}

impl Drop for Egl {
    fn drop(&mut self) {
        // SAFETY: the display's context and surface, made by this and let go of once; the display itself is left
        // initialized (another of the process's may share it: EGL counts no references).
        // (The thread's current context let go of only if it is this one: another device's stays current.)
        unsafe {
            if (self.f.get_current_context)() == self.context {
                (self.f.make_current)(self.display, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            }
            if !self.surface.is_null() {
                (self.f.destroy_surface)(self.display, self.surface);
            }
            (self.f.destroy_context)(self.display, self.context);
        }
        if let Window::Wayland { egl_window, wayland, .. } = &self.window
            && !egl_window.is_null()
        {
            // SAFETY: the window made for the surface, its EGL surface gone.
            unsafe { (wayland.destroy)(*egl_window) };
        }
    }
}

/// EGL's last error on this thread.
fn last_error(f: &Functions) -> i32 {
    // SAFETY: eglGetError takes nothing and only reads the thread's EGL state.
    unsafe { (f.get_error)() }
}

/// A GPU EGL enumerated (EGL_EXT_device_enumeration) as [`pick_device`] ranks it.
#[derive(Clone, Debug, PartialEq)]
struct Gpu {
    /// Its renderer's name where EGL tells it (EGL_EXT_device_query_name), and its vendor's.
    name: String,
    /// Mesa's software device (llvmpipe).
    cpu: bool,
    /// Linux's: its DRM node is the screen's GPU's (the firmware's VGA device).
    screen: bool,
    /// Linux's: it has a DRM node (a GPU of the kernel's).
    drm: bool,
}

/// How much `gpu` is wanted, as Vulkan's choice ranks its GPUs: the CPU asked for (`software`: the app's
/// `GpuBackend::Software`, `KOMPOZ_GPU_SOFTWARE=1`, Mesa's `LIBGL_ALWAYS_SOFTWARE=1`), the one whose name has
/// `wanted` (`KOMPOZ_GPU_DEVICE`), the screen's (Auto: an Optimus laptop's NVIDIA GPU left asleep), the app's priority
/// (Discrete: another than the screen's), any GPU, the CPU last.
fn rank(gpu: &Gpu, wanted: Option<&str>, priority: kompoz_gpu::device::GpuPriority, software: bool) -> i32 {
    use kompoz_gpu::device::GpuPriority;
    if gpu.cpu && software {
        20
    } else if wanted.is_some_and(|w| gpu.name.contains(w)) {
        10
    } else if gpu.cpu {
        0
    } else if !gpu.drm {
        1
    } else if priority == GpuPriority::Auto && gpu.screen {
        5
    } else if gpu.screen == (priority != GpuPriority::Discrete) {
        4
    } else {
        3
    }
}

/// The GPU a device draws on, of those EGL enumerates (EGL_EXT_device_enumeration, EGL_EXT_platform_device): the
/// one [`rank`] ranks first (none: EGL can't tell them). Without it the surfaceless platform's GPU is libglvnd's
/// first vendor's — NVIDIA's on an Optimus laptop, woken from its sleep though the screen is on the other GPU.
fn pick_device(f: &Functions, client: &str) -> Option<EglDevice> {
    type QueryDevices = unsafe extern "C" fn(i32, *mut *mut c_void, *mut i32) -> u32;
    type QueryDeviceString = unsafe extern "C" fn(*mut c_void, i32) -> *const u8;
    if !client.contains("EGL_EXT_device_enumeration") || !client.contains("EGL_EXT_platform_device") {
        return None;
    }
    // SAFETY: NUL-terminated names; the functions' signatures eglext.h's.
    let (query_devices, query_string) = unsafe {
        let devices = (f.get_proc_address)(c"eglQueryDevicesEXT".as_ptr().cast());
        let string = (f.get_proc_address)(c"eglQueryDeviceStringEXT".as_ptr().cast());
        if devices.is_null() || string.is_null() {
            return None;
        }
        (
            std::mem::transmute::<*mut c_void, QueryDevices>(devices),
            std::mem::transmute::<*mut c_void, QueryDeviceString>(string),
        )
    };
    let mut devices = [std::ptr::null_mut(); 16];
    let mut count = 0;
    // SAFETY: at most the array's length written.
    if unsafe { query_devices(devices.len() as i32, devices.as_mut_ptr(), &mut count) } == 0 {
        return None;
    }
    let wanted = std::env::var("KOMPOZ_GPU_DEVICE").ok().filter(|w| !w.is_empty());
    let software = kompoz_gpu::device::software() || std::env::var("LIBGL_ALWAYS_SOFTWARE").is_ok_and(|v| v == "1");
    let priority = kompoz_gpu::device::gpu_priority();
    let mut best: Option<(i32, EglDevice)> = None;
    for &device in &devices[..count.clamp(0, devices.len() as i32) as usize] {
        // SAFETY: a device EGL enumerated; its strings EGL's (or none).
        let string = |name: i32| unsafe { c_string(query_string(device, name)) };
        let extensions = string(EXTENSIONS);
        let node = if extensions.contains("EGL_EXT_device_drm_render_node") {
            string(DRM_RENDER_NODE_FILE_EXT)
        } else if extensions.contains("EGL_EXT_device_drm") {
            string(DRM_DEVICE_FILE_EXT)
        } else {
            String::new()
        };
        let pci = |file: &str| {
            let name = std::path::Path::new(&node).file_name()?.to_str()?.to_string();
            let text = std::fs::read_to_string(format!("/sys/class/drm/{name}/device/{file}")).ok()?;
            Some(text.trim().to_string())
        };
        let vendor = match pci("vendor").as_deref() {
            Some("0x8086") => "Intel",
            Some("0x10de") => "NVIDIA",
            Some("0x1002") => "AMD",
            _ => "",
        };
        let renderer = if extensions.contains("EGL_EXT_device_query_name") { string(RENDERER_EXT) } else { "".into() };
        let cpu = extensions.contains("EGL_MESA_device_software");
        let gpu = Gpu {
            // (Mesa's software device named as its renderer is, where EGL doesn't tell)
            name: format!("{renderer} {vendor}{}", if cpu && renderer.is_empty() { "llvmpipe" } else { "" }),
            cpu,
            screen: pci("boot_vga").as_deref() == Some("1"),
            drm: !node.is_empty(),
        };
        let rank = rank(&gpu, wanted.as_deref(), priority, software);
        if best.as_ref().is_none_or(|(r, _)| rank > *r) {
            best = Some((rank, EglDevice { device }));
        }
    }
    best.map(|(_, device)| device)
}

/// Whether `display` draws on `device` (EGL_EXT_device_query; unknown: yes). Mesa's window system display asked
/// for a GPU whose buffers the compositor can't take (a nested compositor's) draws on the CPU instead.
fn on_device(f: &Functions, display: EglDisplay, device: *mut c_void) -> bool {
    type QueryDisplayAttrib = unsafe extern "C" fn(EglDisplay, i32, *mut isize) -> u32;
    // SAFETY: a NUL-terminated name.
    let query = unsafe { (f.get_proc_address)(c"eglQueryDisplayAttribEXT".as_ptr().cast()) };
    if query.is_null() {
        return true;
    }
    // SAFETY: the function's signature eglext.h's.
    let query = unsafe { std::mem::transmute::<*mut c_void, QueryDisplayAttrib>(query) };
    let mut on = 0isize;
    // SAFETY: an initialized display; one attribute written.
    unsafe { query(display, DEVICE_EXT as i32, &mut on) == 0 || on as *mut c_void == device }
}

/// An EGL device (EGLDeviceEXT).
struct EglDevice {
    device: *mut c_void,
}

/// libwayland-egl's functions.
fn wayland_egl() -> Result<WaylandEgl, String> {
    let library =
        Library::open(&["libwayland-egl.so.1", "libwayland-egl.so"]).map_err(|e| format!("no libwayland-egl: {e}"))?;
    // SAFETY: each function by its name, its signature as wayland-egl-core.h has it.
    unsafe {
        Ok(WaylandEgl {
            create: function(&library, c"wl_egl_window_create")?,
            resize: function(&library, c"wl_egl_window_resize")?,
            destroy: function(&library, c"wl_egl_window_destroy")?,
            _library: library,
        })
    }
}

/// A C string of EGL's (none: empty).
///
/// # Safety
/// `p` is null or a NUL-terminated string alive during the call.
unsafe fn c_string(p: *const u8) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: the caller's.
    unsafe { CStr::from_ptr(p.cast()) }.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_gpu::device::GpuPriority;

    fn gpu(name: &str, screen: bool) -> Gpu {
        Gpu { name: name.into(), cpu: false, screen, drm: true }
    }

    /// The GPU of [`pick_device`]'s ranks among `gpus`.
    fn first<'a>(gpus: &'a [Gpu], wanted: Option<&str>, priority: GpuPriority, software: bool) -> &'a str {
        let ranks = gpus.iter().map(|g| rank(g, wanted, priority, software));
        let best = ranks.enumerate().fold((0, i32::MIN), |b, (i, r)| if r > b.1 { (i, r) } else { b });
        &gpus[best.0].name
    }

    #[test]
    fn an_optimus_laptops_screen_gpu_is_drawn_on_unless_another_is_asked_for() {
        let llvmpipe = Gpu { name: "llvmpipe".into(), cpu: true, screen: false, drm: false };
        // (enumerated as NVIDIA's EGL lists its own first)
        let gpus = [gpu("NVIDIA GeForce RTX 4060 NVIDIA", false), gpu("Mesa Intel(R) Graphics Intel", true), llvmpipe];
        assert_eq!(first(&gpus, None, GpuPriority::Auto, false), "Mesa Intel(R) Graphics Intel");
        assert_eq!(first(&gpus, None, GpuPriority::Integrated, false), "Mesa Intel(R) Graphics Intel");
        assert_eq!(first(&gpus, None, GpuPriority::Discrete, false), "NVIDIA GeForce RTX 4060 NVIDIA");
        assert_eq!(first(&gpus, Some("NVIDIA"), GpuPriority::Auto, false), "NVIDIA GeForce RTX 4060 NVIDIA");
        assert_eq!(first(&gpus, Some("llvmpipe"), GpuPriority::Auto, false), "llvmpipe");
        assert_eq!(first(&gpus, None, GpuPriority::Auto, true), "llvmpipe");
        assert_eq!(first(&gpus, Some("nothing"), GpuPriority::Auto, false), "Mesa Intel(R) Graphics Intel");
    }

    #[test]
    fn the_cpu_is_last_and_a_gpu_without_a_node_before_it() {
        let llvmpipe = Gpu { name: "llvmpipe".into(), cpu: true, screen: false, drm: false };
        let unknown = Gpu { name: "a GPU".into(), cpu: false, screen: false, drm: false };
        assert_eq!(first(&[llvmpipe.clone(), unknown], None, GpuPriority::Auto, false), "a GPU");
        assert_eq!(first(&[llvmpipe], None, GpuPriority::Auto, false), "llvmpipe");
    }
}
