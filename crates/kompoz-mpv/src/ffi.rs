//! libmpv's C API (client.h, render.h, render_gl.h of mpv's client API 2.x), loaded at run time — `dlopen` of
//! `libmpv.so.2` (Linux, the BSDs), `libmpv.2.dylib` (macOS), `LoadLibrary` of `libmpv-2.dll` / `mpv-2.dll`
//! (Windows) —, never linked: an app built with KompozR's mpv runs where mpv isn't installed, its player saying so
//! ([`load`]'s error). An app's own copy is loaded where it ships one (Linux: `mpv/libmpv.so.2` beside its program,
//! with the libraries it needs, [`open_shipped`]: `cargo xtask package linux`'s AppImage and Flatpak);
//! `KOMPOZ_MPV_LIBRARY` names another file to load; `KOMPOZ_NO_MPV=1` loads none (the showcase's shots: the same
//! pictures with mpv installed or not).
//!
//! The functions are a table ([`Api`]) the safe layer ([`crate::client`]) calls through — the library's, or a test's
//! own fake mpv. Every `unsafe` block of the crate says why it holds.

#![allow(non_camel_case_types, dead_code)]

use std::ffi::{CStr, c_char, c_double, c_int, c_ulong, c_void};
use std::sync::OnceLock;

pub(crate) type mpv_handle = c_void;
pub(crate) type mpv_render_context = c_void;

// ---- client.h -------------------------------------------------------------------------------------------------------

pub(crate) const MPV_FORMAT_NONE: c_int = 0;
pub(crate) const MPV_FORMAT_STRING: c_int = 1;
pub(crate) const MPV_FORMAT_OSD_STRING: c_int = 2;
pub(crate) const MPV_FORMAT_FLAG: c_int = 3;
pub(crate) const MPV_FORMAT_INT64: c_int = 4;
pub(crate) const MPV_FORMAT_DOUBLE: c_int = 5;
pub(crate) const MPV_FORMAT_NODE: c_int = 6;
pub(crate) const MPV_FORMAT_NODE_ARRAY: c_int = 7;
pub(crate) const MPV_FORMAT_NODE_MAP: c_int = 8;
pub(crate) const MPV_FORMAT_BYTE_ARRAY: c_int = 9;

pub(crate) const MPV_ERROR_SUCCESS: c_int = 0;
pub(crate) const MPV_ERROR_EVENT_QUEUE_FULL: c_int = -1;
pub(crate) const MPV_ERROR_NOMEM: c_int = -2;
pub(crate) const MPV_ERROR_UNINITIALIZED: c_int = -3;
pub(crate) const MPV_ERROR_INVALID_PARAMETER: c_int = -4;
pub(crate) const MPV_ERROR_OPTION_NOT_FOUND: c_int = -5;
pub(crate) const MPV_ERROR_OPTION_FORMAT: c_int = -6;
pub(crate) const MPV_ERROR_OPTION_ERROR: c_int = -7;
pub(crate) const MPV_ERROR_PROPERTY_NOT_FOUND: c_int = -8;
pub(crate) const MPV_ERROR_PROPERTY_FORMAT: c_int = -9;
pub(crate) const MPV_ERROR_PROPERTY_UNAVAILABLE: c_int = -10;
pub(crate) const MPV_ERROR_PROPERTY_ERROR: c_int = -11;
pub(crate) const MPV_ERROR_COMMAND: c_int = -12;
pub(crate) const MPV_ERROR_LOADING_FAILED: c_int = -13;
pub(crate) const MPV_ERROR_AO_INIT_FAILED: c_int = -14;
pub(crate) const MPV_ERROR_VO_INIT_FAILED: c_int = -15;
pub(crate) const MPV_ERROR_NOTHING_TO_PLAY: c_int = -16;
pub(crate) const MPV_ERROR_UNKNOWN_FORMAT: c_int = -17;
pub(crate) const MPV_ERROR_UNSUPPORTED: c_int = -18;
pub(crate) const MPV_ERROR_NOT_IMPLEMENTED: c_int = -19;
pub(crate) const MPV_ERROR_GENERIC: c_int = -20;

pub(crate) const MPV_EVENT_NONE: c_int = 0;
pub(crate) const MPV_EVENT_SHUTDOWN: c_int = 1;
pub(crate) const MPV_EVENT_LOG_MESSAGE: c_int = 2;
pub(crate) const MPV_EVENT_GET_PROPERTY_REPLY: c_int = 3;
pub(crate) const MPV_EVENT_SET_PROPERTY_REPLY: c_int = 4;
pub(crate) const MPV_EVENT_COMMAND_REPLY: c_int = 5;
pub(crate) const MPV_EVENT_START_FILE: c_int = 6;
pub(crate) const MPV_EVENT_END_FILE: c_int = 7;
pub(crate) const MPV_EVENT_FILE_LOADED: c_int = 8;
pub(crate) const MPV_EVENT_IDLE: c_int = 11;
pub(crate) const MPV_EVENT_TICK: c_int = 14;
pub(crate) const MPV_EVENT_CLIENT_MESSAGE: c_int = 16;
pub(crate) const MPV_EVENT_VIDEO_RECONFIG: c_int = 17;
pub(crate) const MPV_EVENT_AUDIO_RECONFIG: c_int = 18;
pub(crate) const MPV_EVENT_SEEK: c_int = 20;
pub(crate) const MPV_EVENT_PLAYBACK_RESTART: c_int = 21;
pub(crate) const MPV_EVENT_PROPERTY_CHANGE: c_int = 22;
pub(crate) const MPV_EVENT_QUEUE_OVERFLOW: c_int = 24;
pub(crate) const MPV_EVENT_HOOK: c_int = 25;

pub(crate) const MPV_END_FILE_REASON_EOF: c_int = 0;
pub(crate) const MPV_END_FILE_REASON_STOP: c_int = 2;
pub(crate) const MPV_END_FILE_REASON_QUIT: c_int = 3;
pub(crate) const MPV_END_FILE_REASON_ERROR: c_int = 4;
pub(crate) const MPV_END_FILE_REASON_REDIRECT: c_int = 5;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union mpv_node_u {
    pub string: *mut c_char,
    pub flag: c_int,
    pub int64: i64,
    pub double_: c_double,
    pub list: *mut mpv_node_list,
    pub ba: *mut mpv_byte_array,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct mpv_node {
    pub u: mpv_node_u,
    pub format: c_int,
}

impl mpv_node {
    pub(crate) const NONE: mpv_node = mpv_node { u: mpv_node_u { int64: 0 }, format: MPV_FORMAT_NONE };
}

#[repr(C)]
pub(crate) struct mpv_node_list {
    pub num: c_int,
    pub values: *mut mpv_node,
    pub keys: *mut *mut c_char,
}

#[repr(C)]
pub(crate) struct mpv_byte_array {
    pub data: *mut c_void,
    pub size: usize,
}

#[repr(C)]
pub(crate) struct mpv_event {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub(crate) struct mpv_event_property {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub(crate) struct mpv_event_log_message {
    pub prefix: *const c_char,
    pub level: *const c_char,
    pub text: *const c_char,
    pub log_level: c_int,
}

#[repr(C)]
pub(crate) struct mpv_event_start_file {
    pub playlist_entry_id: i64,
}

#[repr(C)]
pub(crate) struct mpv_event_end_file {
    pub reason: c_int,
    pub error: c_int,
    pub playlist_entry_id: i64,
    pub playlist_insert_id: i64,
    pub playlist_insert_num_entries: c_int,
}

#[repr(C)]
pub(crate) struct mpv_event_client_message {
    pub num_args: c_int,
    pub args: *mut *const c_char,
}

#[repr(C)]
pub(crate) struct mpv_event_hook {
    pub name: *const c_char,
    pub id: u64,
}

#[repr(C)]
pub(crate) struct mpv_event_command {
    pub result: mpv_node,
}

// ---- render.h, render_gl.h ------------------------------------------------------------------------------------------

pub(crate) const MPV_RENDER_PARAM_INVALID: c_int = 0;
pub(crate) const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
pub(crate) const MPV_RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
pub(crate) const MPV_RENDER_PARAM_OPENGL_FBO: c_int = 3;
pub(crate) const MPV_RENDER_PARAM_FLIP_Y: c_int = 4;
pub(crate) const MPV_RENDER_PARAM_X11_DISPLAY: c_int = 8;
pub(crate) const MPV_RENDER_PARAM_WL_DISPLAY: c_int = 9;
pub(crate) const MPV_RENDER_PARAM_ADVANCED_CONTROL: c_int = 10;
pub(crate) const MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;
pub(crate) const MPV_RENDER_PARAM_SW_SIZE: c_int = 17;
pub(crate) const MPV_RENDER_PARAM_SW_FORMAT: c_int = 18;
pub(crate) const MPV_RENDER_PARAM_SW_STRIDE: c_int = 19;
pub(crate) const MPV_RENDER_PARAM_SW_POINTER: c_int = 20;

pub(crate) const MPV_RENDER_API_TYPE_OPENGL: &CStr = c"opengl";
pub(crate) const MPV_RENDER_API_TYPE_SW: &CStr = c"sw";

pub(crate) const MPV_RENDER_UPDATE_FRAME: u64 = 1;

#[repr(C)]
pub(crate) struct mpv_render_param {
    pub type_: c_int,
    pub data: *mut c_void,
}

impl mpv_render_param {
    pub(crate) const END: mpv_render_param =
        mpv_render_param { type_: MPV_RENDER_PARAM_INVALID, data: std::ptr::null_mut() };
}

#[repr(C)]
pub(crate) struct mpv_opengl_init_params {
    pub get_proc_address: Option<unsafe extern "C" fn(ctx: *mut c_void, name: *const c_char) -> *mut c_void>,
    pub get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
pub(crate) struct mpv_opengl_fbo {
    pub fbo: c_int,
    pub w: c_int,
    pub h: c_int,
    pub internal_format: c_int,
}

pub(crate) type WakeupCallback = Option<unsafe extern "C" fn(*mut c_void)>;

// ---- The table ------------------------------------------------------------------------------------------------------

/// libmpv's functions the crate calls (the library's, or a test's fake mpv's).
pub(crate) struct Api {
    pub client_api_version: unsafe extern "C" fn() -> c_ulong,
    pub error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    pub free: unsafe extern "C" fn(*mut c_void),
    pub create: unsafe extern "C" fn() -> *mut mpv_handle,
    pub initialize: unsafe extern "C" fn(*mut mpv_handle) -> c_int,
    pub terminate_destroy: unsafe extern "C" fn(*mut mpv_handle),
    pub set_option_string: unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int,
    pub set_property: unsafe extern "C" fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int,
    pub set_property_string: unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int,
    pub set_property_async: unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int, *mut c_void) -> c_int,
    pub get_property: unsafe extern "C" fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int,
    pub free_node_contents: unsafe extern "C" fn(*mut mpv_node),
    pub command: unsafe extern "C" fn(*mut mpv_handle, *mut *const c_char) -> c_int,
    pub command_node: unsafe extern "C" fn(*mut mpv_handle, *mut mpv_node, *mut mpv_node) -> c_int,
    pub command_node_async: unsafe extern "C" fn(*mut mpv_handle, u64, *mut mpv_node) -> c_int,
    pub observe_property: unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int) -> c_int,
    pub unobserve_property: unsafe extern "C" fn(*mut mpv_handle, u64) -> c_int,
    pub request_log_messages: unsafe extern "C" fn(*mut mpv_handle, *const c_char) -> c_int,
    pub hook_add: unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int) -> c_int,
    pub hook_continue: unsafe extern "C" fn(*mut mpv_handle, u64) -> c_int,
    pub wait_event: unsafe extern "C" fn(*mut mpv_handle, c_double) -> *mut mpv_event,
    pub wakeup: unsafe extern "C" fn(*mut mpv_handle),
    pub set_wakeup_callback: unsafe extern "C" fn(*mut mpv_handle, WakeupCallback, *mut c_void),
    pub render_context_create:
        unsafe extern "C" fn(*mut *mut mpv_render_context, *mut mpv_handle, *mut mpv_render_param) -> c_int,
    pub render_context_set_update_callback: unsafe extern "C" fn(*mut mpv_render_context, WakeupCallback, *mut c_void),
    pub render_context_update: unsafe extern "C" fn(*mut mpv_render_context) -> u64,
    pub render_context_render: unsafe extern "C" fn(*mut mpv_render_context, *mut mpv_render_param) -> c_int,
    pub render_context_report_swap: unsafe extern "C" fn(*mut mpv_render_context),
    pub render_context_free: unsafe extern "C" fn(*mut mpv_render_context),
}

/// The client API's major version KompozR speaks (mpv 0.35 and later: 2.x).
pub(crate) const CLIENT_API_MAJOR: c_ulong = 2;

/// The files tried, in order, where `KOMPOZ_MPV_LIBRARY` names none.
pub(crate) fn library_names() -> &'static [&'static str] {
    if cfg!(target_os = "windows") {
        &["libmpv-2.dll", "mpv-2.dll"]
    } else if cfg!(target_vendor = "apple") {
        &["libmpv.2.dylib", "libmpv.dylib", "/opt/homebrew/lib/libmpv.2.dylib", "/usr/local/lib/libmpv.2.dylib"]
    } else {
        &["libmpv.so.2"]
    }
}

static LOADED: OnceLock<Result<Api, String>> = OnceLock::new();

/// libmpv's table, loaded the first time it is asked for (then kept for the process); why not where it can't be
/// (not installed, too old, turned off, a platform without it).
pub(crate) fn load() -> Result<&'static Api, String> {
    LOADED.get_or_init(load_now).as_ref().map_err(Clone::clone)
}

fn load_now() -> Result<Api, String> {
    if cfg!(any(target_os = "android", target_family = "wasm")) {
        return Err("mpv isn't supported on this platform (KompozR's mpv player is the desktops')".into());
    }
    if std::env::var_os("KOMPOZ_NO_MPV").is_some_and(|v| !v.is_empty() && v != "0") {
        return Err("libmpv isn't loaded: KOMPOZ_NO_MPV is set".into());
    }
    // (the one named, else the app's own beside its program, else the system's)
    let own = std::env::var("KOMPOZ_MPV_LIBRARY").ok().filter(|p| !p.is_empty()).or_else(shipped_beside);
    let names: Vec<String> = match &own {
        Some(path) => vec![path.clone()],
        None => library_names().iter().map(|s| s.to_string()).collect(),
    };
    let mut failures = Vec::new();
    if let Some(path) = &own {
        failures.extend(open_shipped(std::path::Path::new(path)));
    }
    for name in &names {
        match library::Library::open(name) {
            Ok(lib) => return table(lib, name),
            Err(why) => failures.push(why),
        }
    }
    Err(format!("libmpv isn't installed ({}): {}", names.join(", "), failures.join("; ")))
}

/// The folder an app's own libmpv is shipped in, beside its program (`cargo xtask package linux`'s AppImage and
/// Flatpak: `lib/<package>/mpv/`).
pub const SHIPPED_FOLDER: &str = "mpv";

/// The app's own libmpv beside its program, if it ships one (Linux's: elsewhere the system's loader looks beside the
/// program by itself).
fn shipped_beside() -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let path = exe.parent()?.join(SHIPPED_FOLDER).join(library_names().first()?);
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

/// The file listing the libraries shipped with an app's libmpv, beside it (`cargo xtask package linux` writes it).
pub const SHIPPED_LIST: &str = "kompoz-mpv-libraries.txt";

/// The libraries an app ships with its own libmpv (an AppImage's, a Flatpak's: `cargo xtask package linux`), opened
/// before it: [`SHIPPED_LIST`] beside `libmpv`, a file name a line, those a library needs before it (as the package
/// wrote them). Each opened stays open (as libmpv does), so as libmpv is opened its libraries are these — the
/// dynamic linker takes a library already loaded for a name it needs — not the system's, and none is looked for on
/// LD_LIBRARY_PATH (which the programs the app starts would inherit). Why those that didn't open didn't (none: all
/// did, or there is no list).
pub(crate) fn open_shipped(libmpv: &std::path::Path) -> Vec<String> {
    let Some(dir) = libmpv.parent() else { return Vec::new() };
    let Ok(list) = std::fs::read_to_string(dir.join(SHIPPED_LIST)) else { return Vec::new() };
    let mut failures = Vec::new();
    for name in list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let path = dir.join(name);
        if let Err(why) = library::Library::open(&path.to_string_lossy()) {
            failures.push(why);
        }
    }
    failures
}

/// The table of an opened library (kept open for the process: its functions are called until it ends).
fn table(lib: library::Library, name: &str) -> Result<Api, String> {
    macro_rules! sym {
        ($s:literal) => {{
            let p = lib.symbol(concat!($s, "\0")).ok_or_else(|| format!("{name} has no {}", $s))?;
            // SAFETY: libmpv's function of that name, whose C signature is the field's (client.h, render.h).
            unsafe { std::mem::transmute_copy::<*mut c_void, _>(&p) }
        }};
    }
    let api = Api {
        client_api_version: sym!("mpv_client_api_version"),
        error_string: sym!("mpv_error_string"),
        free: sym!("mpv_free"),
        create: sym!("mpv_create"),
        initialize: sym!("mpv_initialize"),
        terminate_destroy: sym!("mpv_terminate_destroy"),
        set_option_string: sym!("mpv_set_option_string"),
        set_property: sym!("mpv_set_property"),
        set_property_string: sym!("mpv_set_property_string"),
        set_property_async: sym!("mpv_set_property_async"),
        get_property: sym!("mpv_get_property"),
        free_node_contents: sym!("mpv_free_node_contents"),
        command: sym!("mpv_command"),
        command_node: sym!("mpv_command_node"),
        command_node_async: sym!("mpv_command_node_async"),
        observe_property: sym!("mpv_observe_property"),
        unobserve_property: sym!("mpv_unobserve_property"),
        request_log_messages: sym!("mpv_request_log_messages"),
        hook_add: sym!("mpv_hook_add"),
        hook_continue: sym!("mpv_hook_continue"),
        wait_event: sym!("mpv_wait_event"),
        wakeup: sym!("mpv_wakeup"),
        set_wakeup_callback: sym!("mpv_set_wakeup_callback"),
        render_context_create: sym!("mpv_render_context_create"),
        render_context_set_update_callback: sym!("mpv_render_context_set_update_callback"),
        render_context_update: sym!("mpv_render_context_update"),
        render_context_render: sym!("mpv_render_context_render"),
        render_context_report_swap: sym!("mpv_render_context_report_swap"),
        render_context_free: sym!("mpv_render_context_free"),
    };
    // SAFETY: a function of libmpv's without arguments.
    let version = unsafe { (api.client_api_version)() };
    if version >> 16 != CLIENT_API_MAJOR {
        return Err(format!(
            "{name} speaks mpv's client API {}.{}: KompozR needs {CLIENT_API_MAJOR}.x (mpv 0.35 or later)",
            version >> 16,
            version & 0xffff
        ));
    }
    // (the library stays open: a handle without a destructor, never closed)
    Ok(api)
}

/// A shared library opened by name or path (`dlopen`, `LoadLibraryW`).
pub(crate) mod library {
    use std::ffi::c_void;

    pub struct Library(*mut c_void);

    // SAFETY: a library handle is the process's, usable from any thread.
    unsafe impl Send for Library {}
    // SAFETY: as above.
    unsafe impl Sync for Library {}

    #[cfg(unix)]
    impl Library {
        pub(crate) fn open(name: &str) -> Result<Library, String> {
            let c = std::ffi::CString::new(name).map_err(|_| format!("{name}: a NUL in the name"))?;
            // SAFETY: dlopen of a NUL-terminated name; RTLD_LOCAL keeps its symbols to itself.
            let handle = unsafe { libc::dlopen(c.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
            if handle.is_null() {
                // SAFETY: dlerror's text is valid until the next dl call on this thread; copied at once.
                let why = unsafe { libc::dlerror() };
                let why = if why.is_null() {
                    format!("{name} can't be opened")
                } else {
                    // SAFETY: as above.
                    unsafe { std::ffi::CStr::from_ptr(why) }.to_string_lossy().into_owned()
                };
                return Err(why);
            }
            Ok(Library(handle))
        }

        /// A symbol's address (`name` NUL-terminated), none where it has none.
        pub(crate) fn symbol(&self, name: &str) -> Option<*mut c_void> {
            // SAFETY: dlsym on an open handle with a NUL-terminated name.
            let p = unsafe { libc::dlsym(self.0, name.as_ptr().cast()) };
            (!p.is_null()).then_some(p)
        }
    }

    #[cfg(windows)]
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        fn GetLastError() -> u32;
    }

    #[cfg(windows)]
    impl Library {
        pub(crate) fn open(name: &str) -> Result<Library, String> {
            let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: a NUL-terminated UTF-16 name.
            let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
            if handle.is_null() {
                // SAFETY: plain call.
                return Err(format!("{name} can't be loaded (error {})", unsafe { GetLastError() }));
            }
            Ok(Library(handle))
        }

        pub(crate) fn symbol(&self, name: &str) -> Option<*mut c_void> {
            // SAFETY: an open module and a NUL-terminated name.
            let p = unsafe { GetProcAddress(self.0, name.as_ptr()) };
            (!p.is_null()).then_some(p)
        }
    }

    #[cfg(not(any(unix, windows)))]
    impl Library {
        pub(crate) fn open(name: &str) -> Result<Library, String> {
            Err(format!("{name}: no shared libraries on this platform"))
        }

        pub(crate) fn symbol(&self, _name: &str) -> Option<*mut c_void> {
            None
        }
    }
}
