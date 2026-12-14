//! (Linux) EGL and OpenGL as mpv's OpenGL renderer needs them, loaded at run time (`libEGL.so.1`; GL's functions
//! through `eglGetProcAddress`): a display — the renderer's GPU's (`EGL_EXT_platform_device`, its DRM render node),
//! one without a window system (`EGL_MESA_platform_surfaceless`) or a Wayland one —, a context made current on the
//! render thread, and the GL calls the targets make around mpv's (textures, framebuffers, reading back). Every
//! `unsafe` block says why it holds.

#![allow(non_snake_case, clippy::upper_case_acronyms)]

use crate::ffi::library::Library;
use std::ffi::{CStr, c_char, c_void};
use std::sync::OnceLock;

pub(crate) type EGLDisplay = *mut c_void;
pub(crate) type EGLContext = *mut c_void;
pub(crate) type EGLSurface = *mut c_void;
pub(crate) type EGLConfig = *mut c_void;
pub(crate) type EGLImage = *mut c_void;
pub(crate) type EGLDevice = *mut c_void;
pub(crate) type EGLint = i32;
pub(crate) type EGLBoolean = u32;

pub(crate) const EGL_NONE: EGLint = 0x3038;
pub(crate) const EGL_EXTENSIONS: EGLint = 0x3055;
pub(crate) const EGL_SURFACE_TYPE: EGLint = 0x3033;
pub(crate) const EGL_WINDOW_BIT: EGLint = 0x0004;
pub(crate) const EGL_RENDERABLE_TYPE: EGLint = 0x3040;
pub(crate) const EGL_OPENGL_BIT: EGLint = 0x0008;
pub(crate) const EGL_OPENGL_ES3_BIT: EGLint = 0x0040;
pub(crate) const EGL_RED_SIZE: EGLint = 0x3024;
pub(crate) const EGL_GREEN_SIZE: EGLint = 0x3023;
pub(crate) const EGL_BLUE_SIZE: EGLint = 0x3022;
pub(crate) const EGL_ALPHA_SIZE: EGLint = 0x3021;
pub(crate) const EGL_OPENGL_API: u32 = 0x30A2;
pub(crate) const EGL_OPENGL_ES_API: u32 = 0x30A0;
pub(crate) const EGL_CONTEXT_MAJOR_VERSION: EGLint = 0x3098;
pub(crate) const EGL_PLATFORM_DEVICE_EXT: u32 = 0x313F;
pub(crate) const EGL_PLATFORM_SURFACELESS_MESA: u32 = 0x31DD;
pub(crate) const EGL_PLATFORM_WAYLAND_KHR: u32 = 0x31D8;
pub(crate) const EGL_DRM_RENDER_NODE_FILE_EXT: EGLint = 0x3377;
pub(crate) const EGL_GL_TEXTURE_2D: u32 = 0x30B1;

pub(crate) const GL_TEXTURE_2D: u32 = 0x0DE1;
pub(crate) const GL_RGBA: u32 = 0x1908;
pub(crate) const GL_RGBA8: u32 = 0x8058;
pub(crate) const GL_UNSIGNED_BYTE: u32 = 0x1401;
pub(crate) const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
pub(crate) const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
pub(crate) const GL_LINEAR: i32 = 0x2601;
pub(crate) const GL_FRAMEBUFFER: u32 = 0x8D40;
pub(crate) const GL_COLOR_ATTACHMENT0: u32 = 0x8CE0;
pub(crate) const GL_FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;
pub(crate) const GL_PACK_ALIGNMENT: u32 = 0x0D05;
pub(crate) const GL_PACK_ROW_LENGTH: u32 = 0x0D02;

/// libEGL's functions, and the extensions' got through it.
pub(crate) struct Egl {
    pub GetProcAddress: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    pub Initialize: unsafe extern "C" fn(EGLDisplay, *mut EGLint, *mut EGLint) -> EGLBoolean,
    pub Terminate: unsafe extern "C" fn(EGLDisplay) -> EGLBoolean,
    pub QueryString: unsafe extern "C" fn(EGLDisplay, EGLint) -> *const c_char,
    pub BindAPI: unsafe extern "C" fn(u32) -> EGLBoolean,
    pub ChooseConfig:
        unsafe extern "C" fn(EGLDisplay, *const EGLint, *mut EGLConfig, EGLint, *mut EGLint) -> EGLBoolean,
    pub CreateContext: unsafe extern "C" fn(EGLDisplay, EGLConfig, EGLContext, *const EGLint) -> EGLContext,
    pub DestroyContext: unsafe extern "C" fn(EGLDisplay, EGLContext) -> EGLBoolean,
    pub MakeCurrent: unsafe extern "C" fn(EGLDisplay, EGLSurface, EGLSurface, EGLContext) -> EGLBoolean,
    pub DestroySurface: unsafe extern "C" fn(EGLDisplay, EGLSurface) -> EGLBoolean,
    pub SwapBuffers: unsafe extern "C" fn(EGLDisplay, EGLSurface) -> EGLBoolean,
    pub SwapInterval: unsafe extern "C" fn(EGLDisplay, EGLint) -> EGLBoolean,
    pub GetError: unsafe extern "C" fn() -> EGLint,
    pub GetPlatformDisplayEXT: Option<unsafe extern "C" fn(u32, *mut c_void, *const EGLint) -> EGLDisplay>,
    pub CreatePlatformWindowSurfaceEXT:
        Option<unsafe extern "C" fn(EGLDisplay, EGLConfig, *mut c_void, *const EGLint) -> EGLSurface>,
    pub QueryDevicesEXT: Option<unsafe extern "C" fn(EGLint, *mut EGLDevice, *mut EGLint) -> EGLBoolean>,
    pub QueryDeviceStringEXT: Option<unsafe extern "C" fn(EGLDevice, EGLint) -> *const c_char>,
    pub CreateImageKHR:
        Option<unsafe extern "C" fn(EGLDisplay, EGLContext, u32, *mut c_void, *const EGLint) -> EGLImage>,
    pub DestroyImageKHR: Option<unsafe extern "C" fn(EGLDisplay, EGLImage) -> EGLBoolean>,
    pub ExportDMABUFImageQueryMESA:
        Option<unsafe extern "C" fn(EGLDisplay, EGLImage, *mut i32, *mut i32, *mut u64) -> EGLBoolean>,
    pub ExportDMABUFImageMESA:
        Option<unsafe extern "C" fn(EGLDisplay, EGLImage, *mut i32, *mut EGLint, *mut EGLint) -> EGLBoolean>,
}

static EGL: OnceLock<Result<Egl, String>> = OnceLock::new();

/// libEGL, loaded the first time (kept for the process).
pub(crate) fn egl() -> Result<&'static Egl, String> {
    EGL.get_or_init(|| {
        let lib = Library::open("libEGL.so.1")?;
        macro_rules! sym {
            ($s:literal) => {{
                let p = lib.symbol(concat!("egl", $s, "\0")).ok_or(concat!("libEGL has no egl", $s))?;
                // SAFETY: EGL's function of that name, whose C signature is the field's (egl.h).
                unsafe { std::mem::transmute_copy::<*mut c_void, _>(&p) }
            }};
        }
        let GetProcAddress: unsafe extern "C" fn(*const c_char) -> *mut c_void = sym!("GetProcAddress");
        macro_rules! ext {
            ($s:literal) => {{
                // SAFETY: eglGetProcAddress of a NUL-terminated name.
                let p = unsafe { GetProcAddress(concat!("egl", $s, "\0").as_ptr().cast()) };
                // SAFETY: EGL's extension function of that name, whose C signature is the field's (eglext.h); none
                // where the library has none.
                (!p.is_null()).then(|| unsafe { std::mem::transmute_copy::<*mut c_void, _>(&p) })
            }};
        }
        Ok(Egl {
            GetProcAddress,
            Initialize: sym!("Initialize"),
            Terminate: sym!("Terminate"),
            QueryString: sym!("QueryString"),
            BindAPI: sym!("BindAPI"),
            ChooseConfig: sym!("ChooseConfig"),
            CreateContext: sym!("CreateContext"),
            DestroyContext: sym!("DestroyContext"),
            MakeCurrent: sym!("MakeCurrent"),
            DestroySurface: sym!("DestroySurface"),
            SwapBuffers: sym!("SwapBuffers"),
            SwapInterval: sym!("SwapInterval"),
            GetError: sym!("GetError"),
            GetPlatformDisplayEXT: ext!("GetPlatformDisplayEXT"),
            CreatePlatformWindowSurfaceEXT: ext!("CreatePlatformWindowSurfaceEXT"),
            QueryDevicesEXT: ext!("QueryDevicesEXT"),
            QueryDeviceStringEXT: ext!("QueryDeviceStringEXT"),
            CreateImageKHR: ext!("CreateImageKHR"),
            DestroyImageKHR: ext!("DestroyImageKHR"),
            ExportDMABUFImageQueryMESA: ext!("ExportDMABUFImageQueryMESA"),
            ExportDMABUFImageMESA: ext!("ExportDMABUFImageMESA"),
        })
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// The GL functions the targets call (got through `eglGetProcAddress` with the context current).
pub(crate) struct Gl {
    pub GenTextures: unsafe extern "C" fn(i32, *mut u32),
    pub DeleteTextures: unsafe extern "C" fn(i32, *const u32),
    pub BindTexture: unsafe extern "C" fn(u32, u32),
    pub TexImage2D: unsafe extern "C" fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void),
    pub TexParameteri: unsafe extern "C" fn(u32, u32, i32),
    pub GenFramebuffers: unsafe extern "C" fn(i32, *mut u32),
    pub DeleteFramebuffers: unsafe extern "C" fn(i32, *const u32),
    pub BindFramebuffer: unsafe extern "C" fn(u32, u32),
    pub FramebufferTexture2D: unsafe extern "C" fn(u32, u32, u32, u32, i32),
    pub CheckFramebufferStatus: unsafe extern "C" fn(u32) -> u32,
    pub ReadPixels: unsafe extern "C" fn(i32, i32, i32, i32, u32, u32, *mut c_void),
    pub PixelStorei: unsafe extern "C" fn(u32, i32),
    pub Finish: unsafe extern "C" fn(),
    pub GetError: unsafe extern "C" fn() -> u32,
}

/// What `mpv_opengl_init_params.get_proc_address` is: EGL's (its context: none).
pub(crate) unsafe extern "C" fn get_proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    match egl() {
        // SAFETY: a NUL-terminated name mpv gives.
        Ok(egl) => unsafe { (egl.GetProcAddress)(name) },
        Err(_) => std::ptr::null_mut(),
    }
}

/// A display initialized, a context of it (and the surface it is current with: none, or a window's), current on
/// this thread while it lives.
pub(crate) struct Context {
    pub egl: &'static Egl,
    pub display: EGLDisplay,
    pub config: EGLConfig,
    pub context: EGLContext,
    pub surface: EGLSurface,
    gl: Option<Gl>,
    pub es: bool,
}

impl Context {
    /// Whether `display`'s extensions include `name`.
    pub(crate) fn has_extension(egl: &Egl, display: EGLDisplay, name: &str) -> bool {
        // SAFETY: eglQueryString's string is EGL's, alive while the display is.
        let s = unsafe { (egl.QueryString)(display, EGL_EXTENSIONS) };
        if s.is_null() {
            return false;
        }
        // SAFETY: as above.
        unsafe { CStr::from_ptr(s) }.to_string_lossy().split(' ').any(|e| e == name)
    }

    /// A context on `display` (initialized here, terminated as it is dropped): desktop OpenGL where the display
    /// has it, else OpenGL ES 3; its config `window`'s (a Wayland window surface's) or any.
    pub(crate) fn new(egl: &'static Egl, display: EGLDisplay, window: bool) -> Result<Context, String> {
        if display.is_null() {
            return Err("no EGL display".into());
        }
        initialize(egl, display)?;
        let made = Context::make(egl, display, window);
        if made.is_err() {
            terminate(egl, display);
        }
        made
    }

    fn make(egl: &'static Egl, display: EGLDisplay, window: bool) -> Result<Context, String> {
        let mut last = String::new();
        for es in [false, true] {
            let (api, renderable) =
                if es { (EGL_OPENGL_ES_API, EGL_OPENGL_ES3_BIT) } else { (EGL_OPENGL_API, EGL_OPENGL_BIT) };
            // SAFETY: plain call.
            if unsafe { (egl.BindAPI)(api) } == 0 {
                last = format!("eglBindAPI({api:#x}) failed");
                continue;
            }
            let surface_type = if window { EGL_WINDOW_BIT } else { 0 };
            let attribs = [
                EGL_SURFACE_TYPE,
                surface_type,
                EGL_RENDERABLE_TYPE,
                renderable,
                EGL_RED_SIZE,
                8,
                EGL_GREEN_SIZE,
                8,
                EGL_BLUE_SIZE,
                8,
                EGL_ALPHA_SIZE,
                if window { 0 } else { 8 },
                EGL_NONE,
            ];
            let mut config: EGLConfig = std::ptr::null_mut();
            let mut count = 0;
            // SAFETY: an initialized display, an EGL_NONE-terminated list, room for one config.
            let chose = unsafe { (egl.ChooseConfig)(display, attribs.as_ptr(), &mut config, 1, &mut count) };
            if chose == 0 || count < 1 {
                // (a display without configs — surfaceless on some drivers —: none, which KHR_no_config_context takes)
                if window || !Context::has_extension(egl, display, "EGL_KHR_no_config_context") {
                    last = "no EGL config".into();
                    continue;
                }
                config = std::ptr::null_mut();
            }
            let version: &[EGLint] = if es { &[EGL_CONTEXT_MAJOR_VERSION, 3, EGL_NONE] } else { &[EGL_NONE] };
            // SAFETY: an initialized display, its config (or none), an EGL_NONE-terminated list.
            let context = unsafe { (egl.CreateContext)(display, config, std::ptr::null_mut(), version.as_ptr()) };
            if context.is_null() {
                // SAFETY: plain call.
                last = format!("eglCreateContext failed ({:#x})", unsafe { (egl.GetError)() });
                continue;
            }
            return Ok(Context { egl, display, config, context, surface: std::ptr::null_mut(), gl: None, es });
        }
        Err(last)
    }

    /// Makes it current on this thread with `surface` (none: surfaceless) and loads GL's functions.
    pub(crate) fn make_current(&mut self, surface: EGLSurface) -> Result<(), String> {
        // SAFETY: the display's context and surface (or none), on the thread that keeps them.
        if unsafe { (self.egl.MakeCurrent)(self.display, surface, surface, self.context) } == 0 {
            // SAFETY: plain call.
            return Err(format!("eglMakeCurrent failed ({:#x})", unsafe { (self.egl.GetError)() }));
        }
        self.surface = surface;
        self.gl = Some(Gl::load(self.egl)?);
        Ok(())
    }

    /// GL's functions (loaded once it was made current).
    pub(crate) fn gl(&self) -> &Gl {
        self.gl.as_ref().expect("kompoz-mpv: GL used before its context was made current")
    }
}

/// The contexts of each display this crate initialized: EGL's displays are the process's (the same device or
/// Wayland display gives the same one to every caller), so one is terminated only as its last context goes: another
/// player's render thread may be drawing on it.
static DISPLAYS: parking_lot::Mutex<Vec<(usize, usize)>> = parking_lot::Mutex::new(Vec::new());

fn initialize(egl: &Egl, display: EGLDisplay) -> Result<(), String> {
    let mut displays = DISPLAYS.lock();
    if let Some(entry) = displays.iter_mut().find(|(d, _)| *d == display as usize) {
        entry.1 += 1;
        return Ok(());
    }
    let (mut major, mut minor) = (0, 0);
    // SAFETY: a display EGL gave.
    if unsafe { (egl.Initialize)(display, &mut major, &mut minor) } == 0 {
        // SAFETY: plain call.
        return Err(format!("eglInitialize failed ({:#x})", unsafe { (egl.GetError)() }));
    }
    displays.push((display as usize, 1));
    Ok(())
}

fn terminate(egl: &Egl, display: EGLDisplay) {
    let mut displays = DISPLAYS.lock();
    let Some(at) = displays.iter().position(|(d, _)| *d == display as usize) else { return };
    displays[at].1 -= 1;
    if displays[at].1 == 0 {
        displays.swap_remove(at);
        // SAFETY: a display initialized by `initialize`, its last context gone.
        unsafe { (egl.Terminate)(display) };
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: the context and display made by `new`, released once, on the thread they are current on.
        unsafe {
            (self.egl.MakeCurrent)(self.display, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            if !self.surface.is_null() {
                (self.egl.DestroySurface)(self.display, self.surface);
            }
            (self.egl.DestroyContext)(self.display, self.context);
        }
        terminate(self.egl, self.display);
    }
}

impl Gl {
    fn load(egl: &Egl) -> Result<Gl, String> {
        macro_rules! gl {
            ($s:literal) => {{
                // SAFETY: eglGetProcAddress of a NUL-terminated name, a context current.
                let p = unsafe { (egl.GetProcAddress)(concat!("gl", $s, "\0").as_ptr().cast()) };
                if p.is_null() {
                    return Err(concat!("no gl", $s).into());
                }
                // SAFETY: GL's function of that name, whose C signature is the field's (gl.h).
                unsafe { std::mem::transmute_copy::<*mut c_void, _>(&p) }
            }};
        }
        Ok(Gl {
            GenTextures: gl!("GenTextures"),
            DeleteTextures: gl!("DeleteTextures"),
            BindTexture: gl!("BindTexture"),
            TexImage2D: gl!("TexImage2D"),
            TexParameteri: gl!("TexParameteri"),
            GenFramebuffers: gl!("GenFramebuffers"),
            DeleteFramebuffers: gl!("DeleteFramebuffers"),
            BindFramebuffer: gl!("BindFramebuffer"),
            FramebufferTexture2D: gl!("FramebufferTexture2D"),
            CheckFramebufferStatus: gl!("CheckFramebufferStatus"),
            ReadPixels: gl!("ReadPixels"),
            PixelStorei: gl!("PixelStorei"),
            Finish: gl!("Finish"),
            GetError: gl!("GetError"),
        })
    }
}
