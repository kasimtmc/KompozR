//! (Linux) mpv in a Wayland native layer: a subsurface of the layer's surface (desynchronized, taking no input,
//! scaled by a viewport), an EGL window surface on it (`wl_egl_window`), mpv's OpenGL renderer drawing into it and
//! EGL presenting it — the compositor shows mpv's picture under the window's content, the composable's hole over
//! it; no copy into KompozR's frames. The picture's buffer is as big as the composable's box (px), its part that
//! shows cut by the viewport's source and scaled to the layer (its points): the compositor scales nothing else.
//!
//! The subsurface's objects are made on an event queue of their own (libwayland's display is the app's: its queue
//! is the platform's), with libwayland-client's C API (loaded at run time; `wp_viewporter`'s interface written
//! here). Requests on them are made on the render thread only, after they are made. Every `unsafe` block says why
//! it holds.

#![allow(non_camel_case_types)]

use crate::egl::{self, Context};
use crate::ffi::library::Library;
use crate::ffi::{self, mpv_opengl_fbo, mpv_opengl_init_params, mpv_render_param};
use crate::render::{Drawn, Placement, Target};
use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::OnceLock;

type Proxy = c_void;

#[repr(C)]
struct wl_message {
    name: *const c_char,
    signature: *const c_char,
    types: *const *const wl_interface,
}

#[repr(C)]
struct wl_interface {
    name: *const c_char,
    version: c_int,
    method_count: c_int,
    methods: *const wl_message,
    event_count: c_int,
    events: *const wl_message,
}

type Marshal = unsafe extern "C" fn(*mut Proxy, u32, *const wl_interface, u32, u32, ...) -> *mut Proxy;

const WL_MARSHAL_FLAG_DESTROY: u32 = 1;

/// libwayland-client's and libwayland-egl's functions, and the interfaces the requests name.
struct Wl {
    marshal_flags: Marshal,
    get_version: unsafe extern "C" fn(*mut Proxy) -> u32,
    add_listener: unsafe extern "C" fn(*mut Proxy, *const c_void, *mut c_void) -> c_int,
    create_wrapper: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    wrapper_destroy: unsafe extern "C" fn(*mut c_void),
    set_queue: unsafe extern "C" fn(*mut Proxy, *mut c_void),
    create_queue: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    queue_destroy: unsafe extern "C" fn(*mut c_void),
    roundtrip_queue: unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int,
    dispatch_queue_pending: unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int,
    flush: unsafe extern "C" fn(*mut c_void) -> c_int,
    registry: *const wl_interface,
    compositor: *const wl_interface,
    subcompositor: *const wl_interface,
    surface: *const wl_interface,
    subsurface: *const wl_interface,
    region: *const wl_interface,
    viewporter: &'static wl_interface,
    viewport: &'static wl_interface,
    egl_window_create: unsafe extern "C" fn(*mut Proxy, c_int, c_int) -> *mut c_void,
    egl_window_destroy: unsafe extern "C" fn(*mut c_void),
    egl_window_resize: unsafe extern "C" fn(*mut c_void, c_int, c_int, c_int, c_int),
}

// SAFETY: function pointers and pointers to immutable interface tables (libwayland's own, or leaked here), readable
// from any thread.
unsafe impl Send for Wl {}
// SAFETY: as above.
unsafe impl Sync for Wl {}

static WL: OnceLock<Result<Wl, String>> = OnceLock::new();

/// A pointer to an interface table kept for the process (the leaked tables below), to put into others.
struct Tables {
    viewporter: wl_interface,
    viewport: wl_interface,
}

fn wl() -> Result<&'static Wl, String> {
    WL.get_or_init(|| {
        let client = Library::open("libwayland-client.so.0")?;
        let egl = Library::open("libwayland-egl.so.1")?;
        macro_rules! sym {
            ($lib:expr, $s:literal) => {{
                let p = $lib.symbol(concat!($s, "\0")).ok_or(concat!("no ", $s))?;
                // SAFETY: libwayland's function of that name, whose C signature is the field's (wayland-client-core.h,
                // wayland-egl-core.h).
                unsafe { std::mem::transmute_copy::<*mut c_void, _>(&p) }
            }};
        }
        macro_rules! data {
            ($s:literal) => {
                client.symbol(concat!($s, "\0")).ok_or(concat!("no ", $s))? as *const wl_interface
            };
        }
        let surface = data!("wl_surface_interface");
        // wp_viewporter's interfaces (viewporter.xml, version 1): their tables leaked (they live for the process).
        let none: &'static [*const wl_interface] = Box::leak(Box::new([std::ptr::null(); 4]));
        let tables: &'static mut Tables = Box::leak(Box::new(Tables {
            viewporter: wl_interface {
                name: c"wp_viewporter".as_ptr(),
                version: 1,
                method_count: 0,
                methods: std::ptr::null(),
                event_count: 0,
                events: std::ptr::null(),
            },
            viewport: wl_interface {
                name: c"wp_viewport".as_ptr(),
                version: 1,
                method_count: 0,
                methods: std::ptr::null(),
                event_count: 0,
                events: std::ptr::null(),
            },
        }));
        let get_viewport_types: &'static [*const wl_interface] =
            Box::leak(Box::new([&tables.viewport as *const wl_interface, surface]));
        let viewporter_requests: &'static [wl_message] = Box::leak(Box::new([
            wl_message { name: c"destroy".as_ptr(), signature: c"".as_ptr(), types: none.as_ptr() },
            wl_message {
                name: c"get_viewport".as_ptr(),
                signature: c"no".as_ptr(),
                types: get_viewport_types.as_ptr(),
            },
        ]));
        let viewport_requests: &'static [wl_message] = Box::leak(Box::new([
            wl_message { name: c"destroy".as_ptr(), signature: c"".as_ptr(), types: none.as_ptr() },
            wl_message { name: c"set_source".as_ptr(), signature: c"ffff".as_ptr(), types: none.as_ptr() },
            wl_message { name: c"set_destination".as_ptr(), signature: c"ii".as_ptr(), types: none.as_ptr() },
        ]));
        tables.viewporter.method_count = viewporter_requests.len() as c_int;
        tables.viewporter.methods = viewporter_requests.as_ptr();
        tables.viewport.method_count = viewport_requests.len() as c_int;
        tables.viewport.methods = viewport_requests.as_ptr();
        let tables: &'static Tables = tables;
        let wl = Wl {
            marshal_flags: sym!(client, "wl_proxy_marshal_flags"),
            get_version: sym!(client, "wl_proxy_get_version"),
            add_listener: sym!(client, "wl_proxy_add_listener"),
            create_wrapper: sym!(client, "wl_proxy_create_wrapper"),
            wrapper_destroy: sym!(client, "wl_proxy_wrapper_destroy"),
            set_queue: sym!(client, "wl_proxy_set_queue"),
            create_queue: sym!(client, "wl_display_create_queue"),
            queue_destroy: sym!(client, "wl_event_queue_destroy"),
            roundtrip_queue: sym!(client, "wl_display_roundtrip_queue"),
            dispatch_queue_pending: sym!(client, "wl_display_dispatch_queue_pending"),
            flush: sym!(client, "wl_display_flush"),
            registry: data!("wl_registry_interface"),
            compositor: data!("wl_compositor_interface"),
            subcompositor: data!("wl_subcompositor_interface"),
            surface,
            subsurface: data!("wl_subsurface_interface"),
            region: data!("wl_region_interface"),
            viewporter: &tables.viewporter,
            viewport: &tables.viewport,
            egl_window_create: sym!(egl, "wl_egl_window_create"),
            egl_window_destroy: sym!(egl, "wl_egl_window_destroy"),
            egl_window_resize: sym!(egl, "wl_egl_window_resize"),
        };
        // (the libraries stay open for the process: handles without destructors)
        Ok(wl)
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// The globals a registry's roundtrip found (their names and versions).
#[derive(Default)]
struct Globals {
    compositor: Option<(u32, u32)>,
    subcompositor: Option<(u32, u32)>,
    viewporter: Option<(u32, u32)>,
}

unsafe extern "C" fn on_global(
    data: *mut c_void,
    _registry: *mut Proxy,
    name: u32,
    interface: *const c_char,
    version: u32,
) {
    // SAFETY: the `Globals` given with the listener, alive during the roundtrip that calls this; `interface` a
    // NUL-terminated string of libwayland's.
    let (globals, interface) = unsafe { (&mut *(data as *mut Globals), CStr::from_ptr(interface)) };
    match interface.to_bytes() {
        b"wl_compositor" => globals.compositor = Some((name, version)),
        b"wl_subcompositor" => globals.subcompositor = Some((name, version)),
        b"wp_viewporter" => globals.viewporter = Some((name, version)),
        _ => {}
    }
}

unsafe extern "C" fn on_global_remove(_data: *mut c_void, _registry: *mut Proxy, _name: u32) {}

/// wl_registry's listener, as libwayland calls it (its events in order: global, global_remove).
#[repr(C)]
struct RegistryListener {
    global: unsafe extern "C" fn(*mut c_void, *mut Proxy, u32, *const c_char, u32),
    global_remove: unsafe extern "C" fn(*mut c_void, *mut Proxy, u32),
}

static REGISTRY_LISTENER: RegistryListener = RegistryListener { global: on_global, global_remove: on_global_remove };

/// The target: the subsurface's objects, the EGL window on it, the context drawing into it.
pub(crate) struct WaylandTarget {
    wl: &'static Wl,
    display: *mut c_void,
    queue: *mut c_void,
    compositor: *mut Proxy,
    subcompositor: *mut Proxy,
    viewporter: *mut Proxy,
    surface: *mut Proxy,
    subsurface: *mut Proxy,
    viewport: *mut Proxy,
    window: *mut c_void,
    size: (i32, i32),
    /// What the viewport was last told (its source, px; its destination, points).
    told: Option<((i32, i32, i32, i32), (i32, i32))>,
    ctx: Option<Context>,
    init: mpv_opengl_init_params,
    fbo: mpv_opengl_fbo,
    flip: i32,
}

impl WaylandTarget {
    /// The target under the layer's `surface` of `display` (libwayland's pointers), made on this thread.
    pub(crate) fn new(display: usize, parent: usize) -> Result<WaylandTarget, String> {
        let wl = wl().map_err(|e| format!("Wayland: {e}"))?;
        let egl_fns = egl::egl().map_err(|e| format!("Wayland: {e}"))?;
        let display = display as *mut c_void;
        let parent = parent as *mut Proxy;
        // SAFETY (the block): libwayland's calls on the app's live display (a queue and a wrapper of our own), the
        // requests' arguments as their signatures say; objects made here destroyed by `Drop` (or below, failing).
        let mut target = unsafe {
            let queue = (wl.create_queue)(display);
            let wrapper = (wl.create_wrapper)(display);
            (wl.set_queue)(wrapper, queue);
            // wl_display.get_registry (opcode 1)
            let registry = (wl.marshal_flags)(
                wrapper,
                1,
                wl.registry,
                (wl.get_version)(wrapper),
                0,
                std::ptr::null_mut::<c_void>(),
            );
            (wl.wrapper_destroy)(wrapper);
            let mut globals = Globals::default();
            (wl.add_listener)(
                registry,
                (&REGISTRY_LISTENER as *const RegistryListener).cast(),
                (&mut globals as *mut Globals).cast(),
            );
            (wl.roundtrip_queue)(display, queue);
            // wl_registry.bind (opcode 0, "usun"): the globals' objects, on our queue (the registry's).
            let bind = |global: Option<(u32, u32)>, interface: *const wl_interface, max: u32| {
                let (name, version) = global?;
                let version = version.min(max);
                let p = (wl.marshal_flags)(
                    registry,
                    0,
                    interface,
                    version,
                    0,
                    name,
                    (*interface).name,
                    version,
                    std::ptr::null_mut::<c_void>(),
                );
                (!p.is_null()).then_some(p)
            };
            let compositor = bind(globals.compositor, wl.compositor, 4);
            let subcompositor = bind(globals.subcompositor, wl.subcompositor, 1);
            let viewporter = bind(globals.viewporter, wl.viewporter, 1);
            // (the registry destroyed: wl_registry has no destructor request)
            destroy_proxy(registry);
            let t = WaylandTarget {
                wl,
                display,
                queue,
                compositor: compositor.unwrap_or(std::ptr::null_mut()),
                subcompositor: subcompositor.unwrap_or(std::ptr::null_mut()),
                viewporter: viewporter.unwrap_or(std::ptr::null_mut()),
                surface: std::ptr::null_mut(),
                subsurface: std::ptr::null_mut(),
                viewport: std::ptr::null_mut(),
                window: std::ptr::null_mut(),
                size: (0, 0),
                told: None,
                ctx: None,
                init: mpv_opengl_init_params {
                    get_proc_address: Some(egl::get_proc_address),
                    get_proc_address_ctx: std::ptr::null_mut(),
                },
                fbo: mpv_opengl_fbo { fbo: 0, w: 0, h: 0, internal_format: 0 },
                flip: 1,
            };
            if t.compositor.is_null() || t.subcompositor.is_null() || t.viewporter.is_null() {
                return Err("Wayland: the compositor has no wl_subcompositor or wp_viewporter".into());
            }
            t
        };
        // SAFETY (the block): requests on the objects bound above, as their signatures say.
        unsafe {
            let version = (wl.get_version)(target.compositor);
            // wl_compositor.create_surface (0)
            target.surface =
                (wl.marshal_flags)(target.compositor, 0, wl.surface, version, 0, std::ptr::null_mut::<c_void>());
            // wl_subcompositor.get_subsurface (1, "noo")
            target.subsurface = (wl.marshal_flags)(
                target.subcompositor,
                1,
                wl.subsurface,
                1,
                0,
                std::ptr::null_mut::<c_void>(),
                target.surface,
                parent,
            );
            // wp_viewporter.get_viewport (1, "no")
            target.viewport = (wl.marshal_flags)(
                target.viewporter,
                1,
                target.wl.viewport,
                1,
                0,
                std::ptr::null_mut::<c_void>(),
                target.surface,
            );
            if target.surface.is_null() || target.subsurface.is_null() || target.viewport.is_null() {
                return Err("Wayland: the subsurface couldn't be made".into());
            }
            // wl_subsurface.set_desync (5): its frames shown as they are presented, not with the layer's.
            (wl.marshal_flags)(target.subsurface, 5, std::ptr::null(), 1, 0);
            // An empty input region: the window under the layer's hole takes the pointer.
            // wl_compositor.create_region (1), wl_surface.set_input_region (5), wl_region.destroy (0)
            let region =
                (wl.marshal_flags)(target.compositor, 1, wl.region, version, 0, std::ptr::null_mut::<c_void>());
            if !region.is_null() {
                (wl.marshal_flags)(target.surface, 5, std::ptr::null(), version, 0, region);
                (wl.marshal_flags)(region, 0, std::ptr::null(), version, WL_MARSHAL_FLAG_DESTROY);
            }
            target.window = (wl.egl_window_create)(target.surface, 1, 1);
            if target.window.is_null() {
                return Err("Wayland: wl_egl_window_create failed".into());
            }
            target.size = (1, 1);
            (wl.flush)(display);
        }
        let get = egl_fns.GetPlatformDisplayEXT.ok_or("Wayland: EGL has no eglGetPlatformDisplayEXT")?;
        let create =
            egl_fns.CreatePlatformWindowSurfaceEXT.ok_or("Wayland: EGL has no window surfaces of platforms")?;
        let none = [egl::EGL_NONE];
        // SAFETY: the app's display, which EGL's Wayland platform takes.
        let egl_display = unsafe { get(egl::EGL_PLATFORM_WAYLAND_KHR, display, none.as_ptr()) };
        let mut ctx = Context::new(egl_fns, egl_display, true).map_err(|e| format!("Wayland: {e}"))?;
        // SAFETY: the context's display and config, the EGL window made above.
        let surface = unsafe { create(ctx.display, ctx.config, target.window, none.as_ptr()) };
        if surface.is_null() {
            return Err("Wayland: eglCreatePlatformWindowSurface failed".into());
        }
        ctx.make_current(surface).map_err(|e| format!("Wayland: {e}"))?;
        // (no waiting for the compositor's frame callbacks: mpv paces the frames; a hidden layer doesn't block)
        // SAFETY: the current display.
        unsafe { (egl_fns.SwapInterval)(ctx.display, 0) };
        target.ctx = Some(ctx);
        Ok(target)
    }
}

/// Destroys a proxy without a request (`wl_proxy_destroy`).
///
/// # Safety
/// A live proxy of libwayland's, not used after.
unsafe fn destroy_proxy(proxy: *mut Proxy) {
    static DESTROY: OnceLock<Option<unsafe extern "C" fn(*mut Proxy)>> = OnceLock::new();
    let f = DESTROY.get_or_init(|| {
        let lib = Library::open("libwayland-client.so.0").ok()?;
        let p = lib.symbol("wl_proxy_destroy\0")?;
        // SAFETY: libwayland's wl_proxy_destroy.
        Some(unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut Proxy)>(p) })
    });
    if let Some(f) = f {
        // SAFETY: as the caller says.
        unsafe { f(proxy) };
    }
}

impl Target for WaylandTarget {
    fn name(&self) -> String {
        "a Wayland subsurface (OpenGL)".into()
    }

    fn create_params(&mut self) -> Vec<mpv_render_param> {
        vec![
            mpv_render_param {
                type_: ffi::MPV_RENDER_PARAM_API_TYPE,
                data: ffi::MPV_RENDER_API_TYPE_OPENGL.as_ptr() as *mut c_void,
            },
            mpv_render_param {
                type_: ffi::MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                data: (&mut self.init as *mut mpv_opengl_init_params).cast(),
            },
            // (for mpv's hardware decoding: VA-API's display of this Wayland connection)
            mpv_render_param { type_: ffi::MPV_RENDER_PARAM_WL_DISPLAY, data: self.display },
        ]
    }

    fn draw(&mut self, placement: &Placement, render: &mut dyn FnMut(&mut [mpv_render_param]) -> bool) -> Drawn {
        let (w, h) = (placement.width, placement.height);
        let (left, top, right, bottom) = placement.visible;
        let (lw, lh) = placement.layer;
        if w <= 0 || h <= 0 || right <= left || bottom <= top || lw <= 0 || lh <= 0 {
            return Drawn::Nothing;
        }
        let wl = self.wl;
        // SAFETY (the block): the target's objects, on the thread that draws; wl_fixed_t is 24.8 fixed point.
        unsafe {
            (wl.dispatch_queue_pending)(self.display, self.queue);
            if self.size != (w, h) {
                (wl.egl_window_resize)(self.window, w, h, 0, 0);
                self.size = (w, h);
            }
            let source = (left.clamp(0, w), top.clamp(0, h), right.clamp(0, w), bottom.clamp(0, h));
            let told = (source, (lw, lh));
            if self.told != Some(told) {
                self.told = Some(told);
                let fixed = |v: i32| v * 256;
                // wp_viewport.set_source (1) and set_destination (2), applied with the commit the swap makes
                (wl.marshal_flags)(
                    self.viewport,
                    1,
                    std::ptr::null(),
                    1,
                    0,
                    fixed(source.0),
                    fixed(source.1),
                    fixed(source.2 - source.0),
                    fixed(source.3 - source.1),
                );
                (wl.marshal_flags)(self.viewport, 2, std::ptr::null(), 1, 0, lw, lh);
            }
        }
        self.fbo = mpv_opengl_fbo { fbo: 0, w, h, internal_format: 0 };
        self.flip = 1;
        let mut params = [
            mpv_render_param {
                type_: ffi::MPV_RENDER_PARAM_OPENGL_FBO,
                data: (&mut self.fbo as *mut mpv_opengl_fbo).cast(),
            },
            mpv_render_param { type_: ffi::MPV_RENDER_PARAM_FLIP_Y, data: (&mut self.flip as *mut i32).cast() },
            mpv_render_param::END,
        ];
        if !render(&mut params) {
            return Drawn::Nothing;
        }
        let Some(ctx) = self.ctx.as_ref() else { return Drawn::Nothing };
        // SAFETY: the current display and its window surface; the swap commits the subsurface.
        unsafe {
            (ctx.egl.SwapBuffers)(ctx.display, ctx.surface);
            (wl.flush)(self.display);
        }
        Drawn::Presented
    }
}

impl Drop for WaylandTarget {
    fn drop(&mut self) {
        // The context and its window surface first, then the EGL window and the objects (children before parents).
        self.ctx = None;
        let wl = self.wl;
        // SAFETY (the block): the objects made by `new`, each destroyed once with its destructor request (opcode 0),
        // the registry's bound globals too; then our queue, empty of objects.
        unsafe {
            if !self.window.is_null() {
                (wl.egl_window_destroy)(self.window);
            }
            for proxy in [self.viewport, self.subsurface, self.surface, self.viewporter, self.subcompositor] {
                if !proxy.is_null() {
                    let version = (wl.get_version)(proxy);
                    (wl.marshal_flags)(proxy, 0, std::ptr::null(), version, WL_MARSHAL_FLAG_DESTROY);
                }
            }
            // (wl_compositor has no destructor request)
            if !self.compositor.is_null() {
                destroy_proxy(self.compositor);
            }
            (wl.flush)(self.display);
            (wl.queue_destroy)(self.queue);
        }
    }
}
