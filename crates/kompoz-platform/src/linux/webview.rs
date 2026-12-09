//! The WebView's engine on Linux: WPE WebKit 2.x with its WPE Platform API (C++ Kompoz's webview_wpe.cpp), loaded at
//! run time (`dlopen` of libWPEWebKit-2.0.so.1: a binary that runs where it isn't installed, its WebViews then saying
//! pages can't be shown), drawing on the CPU into shared memory that the WebView shows as frames of its own (clipped,
//! turned, drawn over as any content).
//!
//! WebKit takes the thread that first uses it for its main thread, so every WebView's page lives on one thread of
//! KompozR's own ("the web thread"), with its own GLib main loop, and one display of KompozR's: a `WPEDisplay` without
//! EGL (WebKit draws on the CPU into `WPEBufferSHM`s), its toplevels and views — GObject subclasses registered here by
//! hand, their class structures' function pointers written at the offsets the WPE Platform API's headers give them
//! (checked against the classes' sizes the library reports: another layout, no engine). Calls go to the web thread
//! through its main context; what it reports goes to the WebView through its `EngineEvents` (which reach the UI
//! thread). The web thread's objects never leave it: what the two threads share is an engine's id.
//!
//! The page's cursor is told by WebKit through the view's `set_cursor_from_name` (its CSS names): the WebView's hover
//! icon. The mouse's hover reaches the page as the view's pointer events (enter, move, leave), as presses do.
//!
//! Text from KompozR's input method reaches the page through an input method context of the display's (a
//! `WPEInputMethodContext` subclass): WebKit tells it when an editable element takes and loses the focus and where its
//! caret is (the WebView opens a text input session meanwhile), and is given its commits, compositions and
//! deletions as the context's signals.
//!
//! The only `unsafe` code of the engine is here, each block saying why it holds.

#![allow(unsafe_code)]

use crate::linux::sys::Library;
use crate::webview_overlay::{
    PageMessage, bridge_script, console_script, file_path, file_url, page_message, scroll_script, scroll_to_script,
};
use kompoz_graphics::IntRect;
use kompoz_ui::input::{Key, KeyEvent, KeyEventType, KeyModifiers};
use kompoz_ui::platform::PointerIcon;
use kompoz_webview::engine::{
    EngineContext, EngineEvents, PointerKind, WebCookieStore, WebEngine, WebFrame, pointer_icon_of_css,
    set_web_cookie_store, set_web_engine_factory,
};
use kompoz_webview::{
    Cookie, HTTPCookieSameSitePolicy, LoadingState, WebContent, WebRequest, WebSettings, WebViewError,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

type Ptr = *mut c_void;
type GType = usize;
type Gboolean = c_int;
/// `GCallback`, any signal handler (its own signature cast to it, as `G_CALLBACK` does).
type GCallback = *const c_void;
/// `GAsyncReadyCallback`.
type AsyncReady = unsafe extern "C" fn(Ptr, Ptr, Ptr);

/// `GTypeQuery`.
#[repr(C)]
struct TypeQuery {
    r#type: GType,
    type_name: *const c_char,
    class_size: c_uint,
    instance_size: c_uint,
}

/// `GList`.
#[repr(C)]
struct GList {
    data: Ptr,
    next: *mut GList,
    prev: *mut GList,
}

/// `GError`.
#[repr(C)]
struct GError {
    domain: u32,
    code: c_int,
    message: *const c_char,
}

/// `WebKitColor`.
#[repr(C)]
struct WebKitColor {
    red: f64,
    green: f64,
    blue: f64,
    alpha: f64,
}

// The enums' values (the headers').
const LOAD_COMMITTED: c_int = 2;
const LOAD_FINISHED: c_int = 3;
const DECISION_NAVIGATION: c_int = 0;
const DECISION_NEW_WINDOW: c_int = 1;
const POLICY_ERROR_INTERRUPTED: c_int = 102;
const INJECT_TOP_FRAME: c_int = 1;
const INJECT_AT_START: c_int = 0;
const WEBSITE_DATA_COOKIES: c_uint = 1 << 6;
const TOPLEVEL_STATE_ACTIVE: c_uint = 1 << 2;
const DISPLAY_ERROR_NOT_SUPPORTED: c_int = 0;
const SIGNAL_MATCH_DATA: c_uint = 1 << 4;
const EVENT_POINTER_DOWN: c_int = 1;
const EVENT_POINTER_UP: c_int = 2;
const EVENT_POINTER_MOVE: c_int = 3;
const EVENT_POINTER_ENTER: c_int = 4;
const EVENT_POINTER_LEAVE: c_int = 5;
const EVENT_KEY_DOWN: c_int = 7;
const EVENT_KEY_UP: c_int = 8;
const SOURCE_MOUSE: c_int = 0;
const SOURCE_KEYBOARD: c_int = 2;
const MOD_CONTROL: c_uint = 1;
const MOD_SHIFT: c_uint = 1 << 1;
const MOD_ALT: c_uint = 1 << 2;
const MOD_META: c_uint = 1 << 3;
const MOD_BUTTON1: c_uint = 1 << 8;

/// The size of `GObjectClass` and its function pointers' offsets (gobject's ABI: stable).
const DISPOSE: usize = 5 * 8;
const CONSTRUCTED: usize = 9 * 8;

macro_rules! functions {
    ($($field:ident: fn($($arg:ty),* $(; $dots:tt)?) $(-> $ret:ty)? = $sym:literal;)*) => {
        /// The functions used, looked up once.
        struct Functions {
            $($field: unsafe extern "C" fn($($arg),* $(, $dots)?) $(-> $ret)?,)*
        }
        impl Functions {
            /// Looks each up in one of `libs`.
            fn load(libs: &[&Library]) -> Result<Functions, String> {
                Ok(Functions {
                    $($field: {
                        let p = libs
                            .iter()
                            .find_map(|l| l.symbol($sym))
                            .ok_or_else(|| format!("WPE WebKit has no {}", $sym.to_string_lossy()))?;
                        // SAFETY: the field's type is the symbol's C signature as the headers declare it (GLib's,
                        // GObject's, libsoup's, WPE's and WebKit's), a function pointer as big as `p`.
                        unsafe { std::mem::transmute_copy::<*mut c_void, unsafe extern "C" fn($($arg),* $(, $dots)?) $(-> $ret)?>(&p) }
                    },)*
                })
            }
        }
    };
}

functions! {
    // GLib
    g_main_context_new: fn() -> Ptr = c"g_main_context_new";
    g_main_context_push_thread_default: fn(Ptr) = c"g_main_context_push_thread_default";
    g_main_context_invoke_full: fn(Ptr, c_int, unsafe extern "C" fn(Ptr) -> Gboolean, Ptr, Ptr) = c"g_main_context_invoke_full";
    g_main_loop_new: fn(Ptr, Gboolean) -> Ptr = c"g_main_loop_new";
    g_main_loop_run: fn(Ptr) = c"g_main_loop_run";
    g_idle_source_new: fn() -> Ptr = c"g_idle_source_new";
    g_source_set_callback: fn(Ptr, unsafe extern "C" fn(Ptr) -> Gboolean, Ptr, Ptr) = c"g_source_set_callback";
    g_source_attach: fn(Ptr, Ptr) -> c_uint = c"g_source_attach";
    g_source_destroy: fn(Ptr) = c"g_source_destroy";
    g_source_unref: fn(Ptr) = c"g_source_unref";
    g_main_context_get_thread_default: fn() -> Ptr = c"g_main_context_get_thread_default";
    g_bytes_new: fn(*const c_void, usize) -> Ptr = c"g_bytes_new";
    g_bytes_get_data: fn(Ptr, *mut usize) -> *const u8 = c"g_bytes_get_data";
    g_bytes_unref: fn(Ptr) = c"g_bytes_unref";
    g_free: fn(Ptr) = c"g_free";
    g_strdup: fn(*const c_char) -> *mut c_char = c"g_strdup";
    g_error_free: fn(*mut GError) = c"g_error_free";
    g_set_error_literal: fn(*mut *mut GError, u32, c_int, *const c_char) = c"g_set_error_literal";
    g_get_monotonic_time: fn() -> i64 = c"g_get_monotonic_time";
    g_list_free: fn(*mut GList) = c"g_list_free";
    g_date_time_new_from_unix_utc: fn(i64) -> Ptr = c"g_date_time_new_from_unix_utc";
    g_date_time_to_unix: fn(Ptr) -> i64 = c"g_date_time_to_unix";
    g_date_time_unref: fn(Ptr) = c"g_date_time_unref";
    g_uri_unescape_string: fn(*const c_char, *const c_char) -> *mut c_char = c"g_uri_unescape_string";
    // GObject
    g_type_query: fn(GType, *mut TypeQuery) = c"g_type_query";
    g_type_register_static_simple: fn(GType, *const c_char, c_uint, unsafe extern "C" fn(Ptr, Ptr), c_uint, unsafe extern "C" fn(Ptr, Ptr), c_uint) -> GType = c"g_type_register_static_simple";
    g_type_class_peek_parent: fn(Ptr) -> Ptr = c"g_type_class_peek_parent";
    g_type_check_instance_is_a: fn(Ptr, GType) -> Gboolean = c"g_type_check_instance_is_a";
    g_object_new: fn(GType, *const c_char; ...) -> Ptr = c"g_object_new";
    g_object_ref: fn(Ptr) -> Ptr = c"g_object_ref";
    g_object_unref: fn(Ptr) = c"g_object_unref";
    g_signal_connect_data: fn(Ptr, *const c_char, GCallback, Ptr, Ptr, c_uint) -> u64 = c"g_signal_connect_data";
    g_signal_handlers_disconnect_matched: fn(Ptr, c_uint, c_uint, u32, Ptr, Ptr, Ptr) -> c_uint = c"g_signal_handlers_disconnect_matched";
    g_signal_emit_by_name: fn(Ptr, *const c_char; ...) = c"g_signal_emit_by_name";
    g_signal_lookup: fn(*const c_char, GType) -> c_uint = c"g_signal_lookup";
    // WPE's platform
    wpe_display_get_type: fn() -> GType = c"wpe_display_get_type";
    wpe_view_get_type: fn() -> GType = c"wpe_view_get_type";
    wpe_toplevel_get_type: fn() -> GType = c"wpe_toplevel_get_type";
    wpe_input_method_context_get_type: fn() -> GType = c"wpe_input_method_context_get_type";
    wpe_buffer_shm_get_type: fn() -> GType = c"wpe_buffer_shm_get_type";
    wpe_display_error_quark: fn() -> u32 = c"wpe_display_error_quark";
    wpe_display_connect: fn(Ptr, *mut *mut GError) -> Gboolean = c"wpe_display_connect";
    wpe_keymap_xkb_new: fn() -> Ptr = c"wpe_keymap_xkb_new";
    wpe_view_get_toplevel: fn(Ptr) -> Ptr = c"wpe_view_get_toplevel";
    wpe_view_resized: fn(Ptr, c_int, c_int) = c"wpe_view_resized";
    wpe_view_map: fn(Ptr) = c"wpe_view_map";
    wpe_view_unmap: fn(Ptr) = c"wpe_view_unmap";
    wpe_view_buffer_rendered: fn(Ptr, Ptr) = c"wpe_view_buffer_rendered";
    wpe_view_buffer_released: fn(Ptr, Ptr) = c"wpe_view_buffer_released";
    wpe_view_event: fn(Ptr, Ptr) = c"wpe_view_event";
    wpe_view_focus_in: fn(Ptr) = c"wpe_view_focus_in";
    wpe_view_focus_out: fn(Ptr) = c"wpe_view_focus_out";
    wpe_view_get_has_focus: fn(Ptr) -> Gboolean = c"wpe_view_get_has_focus";
    wpe_toplevel_get_size: fn(Ptr, *mut c_int, *mut c_int) = c"wpe_toplevel_get_size";
    wpe_toplevel_resize: fn(Ptr, c_int, c_int) -> Gboolean = c"wpe_toplevel_resize";
    wpe_toplevel_resized: fn(Ptr, c_int, c_int) = c"wpe_toplevel_resized";
    wpe_toplevel_state_changed: fn(Ptr, c_uint) = c"wpe_toplevel_state_changed";
    wpe_toplevel_scale_changed: fn(Ptr, f64) = c"wpe_toplevel_scale_changed";
    wpe_toplevel_foreach_view: fn(Ptr, unsafe extern "C" fn(Ptr, Ptr, Ptr) -> Gboolean, Ptr) = c"wpe_toplevel_foreach_view";
    wpe_buffer_get_width: fn(Ptr) -> c_int = c"wpe_buffer_get_width";
    wpe_buffer_get_height: fn(Ptr) -> c_int = c"wpe_buffer_get_height";
    wpe_buffer_shm_get_data: fn(Ptr) -> Ptr = c"wpe_buffer_shm_get_data";
    wpe_buffer_shm_get_stride: fn(Ptr) -> c_uint = c"wpe_buffer_shm_get_stride";
    wpe_event_pointer_button_new: fn(c_int, Ptr, c_int, u32, c_uint, c_uint, f64, f64, c_uint) -> Ptr = c"wpe_event_pointer_button_new";
    wpe_event_pointer_move_new: fn(c_int, Ptr, c_int, u32, c_uint, f64, f64, f64, f64) -> Ptr = c"wpe_event_pointer_move_new";
    wpe_event_scroll_new: fn(Ptr, c_int, u32, c_uint, f64, f64, Gboolean, Gboolean, f64, f64) -> Ptr = c"wpe_event_scroll_new";
    wpe_event_keyboard_new: fn(c_int, Ptr, c_int, u32, c_uint, c_uint, c_uint) -> Ptr = c"wpe_event_keyboard_new";
    wpe_event_unref: fn(Ptr) = c"wpe_event_unref";
    wpe_unicode_to_keyval: fn(u32) -> c_uint = c"wpe_unicode_to_keyval";
    // WebKit
    webkit_get_major_version: fn() -> c_uint = c"webkit_get_major_version";
    webkit_get_minor_version: fn() -> c_uint = c"webkit_get_minor_version";
    webkit_web_view_get_type: fn() -> GType = c"webkit_web_view_get_type";
    webkit_web_context_get_default: fn() -> Ptr = c"webkit_web_context_get_default";
    webkit_network_session_get_default: fn() -> Ptr = c"webkit_network_session_get_default";
    webkit_network_session_get_cookie_manager: fn(Ptr) -> Ptr = c"webkit_network_session_get_cookie_manager";
    webkit_network_session_get_website_data_manager: fn(Ptr) -> Ptr = c"webkit_network_session_get_website_data_manager";
    webkit_web_view_get_wpe_view: fn(Ptr) -> Ptr = c"webkit_web_view_get_wpe_view";
    webkit_uri_request_new: fn(*const c_char) -> Ptr = c"webkit_uri_request_new";
    webkit_uri_request_get_uri: fn(Ptr) -> *const c_char = c"webkit_uri_request_get_uri";
    webkit_uri_request_get_http_method: fn(Ptr) -> *const c_char = c"webkit_uri_request_get_http_method";
    webkit_uri_request_get_http_headers: fn(Ptr) -> Ptr = c"webkit_uri_request_get_http_headers";
    soup_message_headers_append: fn(Ptr, *const c_char, *const c_char) = c"soup_message_headers_append";
    soup_message_headers_foreach: fn(Ptr, unsafe extern "C" fn(*const c_char, *const c_char, Ptr), Ptr) = c"soup_message_headers_foreach";
    webkit_web_view_load_request: fn(Ptr, Ptr) = c"webkit_web_view_load_request";
    webkit_web_view_load_bytes: fn(Ptr, Ptr, *const c_char, *const c_char, *const c_char) = c"webkit_web_view_load_bytes";
    webkit_web_view_load_uri: fn(Ptr, *const c_char) = c"webkit_web_view_load_uri";
    webkit_web_view_load_html: fn(Ptr, *const c_char, *const c_char) = c"webkit_web_view_load_html";
    webkit_web_view_go_back: fn(Ptr) = c"webkit_web_view_go_back";
    webkit_web_view_go_forward: fn(Ptr) = c"webkit_web_view_go_forward";
    webkit_web_view_reload: fn(Ptr) = c"webkit_web_view_reload";
    webkit_web_view_stop_loading: fn(Ptr) = c"webkit_web_view_stop_loading";
    webkit_web_view_can_go_back: fn(Ptr) -> Gboolean = c"webkit_web_view_can_go_back";
    webkit_web_view_can_go_forward: fn(Ptr) -> Gboolean = c"webkit_web_view_can_go_forward";
    webkit_web_view_get_title: fn(Ptr) -> *const c_char = c"webkit_web_view_get_title";
    webkit_web_view_get_uri: fn(Ptr) -> *const c_char = c"webkit_web_view_get_uri";
    webkit_web_view_is_loading: fn(Ptr) -> Gboolean = c"webkit_web_view_is_loading";
    webkit_web_view_get_estimated_load_progress: fn(Ptr) -> f64 = c"webkit_web_view_get_estimated_load_progress";
    webkit_web_view_evaluate_javascript: fn(Ptr, *const c_char, isize, *const c_char, *const c_char, Ptr, Option<AsyncReady>, Ptr) = c"webkit_web_view_evaluate_javascript";
    webkit_web_view_evaluate_javascript_finish: fn(Ptr, Ptr, *mut *mut GError) -> Ptr = c"webkit_web_view_evaluate_javascript_finish";
    jsc_value_to_json: fn(Ptr, c_uint) -> *mut c_char = c"jsc_value_to_json";
    jsc_value_to_string: fn(Ptr) -> *mut c_char = c"jsc_value_to_string";
    jsc_value_is_undefined: fn(Ptr) -> Gboolean = c"jsc_value_is_undefined";
    webkit_web_view_get_settings: fn(Ptr) -> Ptr = c"webkit_web_view_get_settings";
    webkit_settings_set_enable_javascript: fn(Ptr, Gboolean) = c"webkit_settings_set_enable_javascript";
    webkit_settings_set_user_agent: fn(Ptr, *const c_char) = c"webkit_settings_set_user_agent";
    webkit_settings_set_allow_file_access_from_file_urls: fn(Ptr, Gboolean) = c"webkit_settings_set_allow_file_access_from_file_urls";
    webkit_settings_set_allow_universal_access_from_file_urls: fn(Ptr, Gboolean) = c"webkit_settings_set_allow_universal_access_from_file_urls";
    webkit_web_view_set_zoom_level: fn(Ptr, f64) = c"webkit_web_view_set_zoom_level";
    webkit_web_view_set_background_color: fn(Ptr, *const WebKitColor) = c"webkit_web_view_set_background_color";
    webkit_web_view_get_user_content_manager: fn(Ptr) -> Ptr = c"webkit_web_view_get_user_content_manager";
    webkit_user_content_manager_register_script_message_handler: fn(Ptr, *const c_char, *const c_char) -> Gboolean = c"webkit_user_content_manager_register_script_message_handler";
    webkit_user_content_manager_add_script: fn(Ptr, Ptr) = c"webkit_user_content_manager_add_script";
    webkit_user_content_manager_remove_script: fn(Ptr, Ptr) = c"webkit_user_content_manager_remove_script";
    webkit_user_script_new: fn(*const c_char, c_int, c_int, *const *const c_char, *const *const c_char) -> Ptr = c"webkit_user_script_new";
    webkit_user_script_unref: fn(Ptr) = c"webkit_user_script_unref";
    webkit_web_view_get_back_forward_list: fn(Ptr) -> Ptr = c"webkit_web_view_get_back_forward_list";
    webkit_back_forward_list_get_current_item: fn(Ptr) -> Ptr = c"webkit_back_forward_list_get_current_item";
    webkit_web_view_go_to_back_forward_list_item: fn(Ptr, Ptr) = c"webkit_web_view_go_to_back_forward_list_item";
    webkit_navigation_policy_decision_get_navigation_action: fn(Ptr) -> Ptr = c"webkit_navigation_policy_decision_get_navigation_action";
    webkit_navigation_action_get_request: fn(Ptr) -> Ptr = c"webkit_navigation_action_get_request";
    webkit_navigation_action_is_redirect: fn(Ptr) -> Gboolean = c"webkit_navigation_action_is_redirect";
    webkit_response_policy_decision_is_main_frame_main_resource: fn(Ptr) -> Gboolean = c"webkit_response_policy_decision_is_main_frame_main_resource";
    webkit_response_policy_decision_get_request: fn(Ptr) -> Ptr = c"webkit_response_policy_decision_get_request";
    webkit_response_policy_decision_is_mime_type_supported: fn(Ptr) -> Gboolean = c"webkit_response_policy_decision_is_mime_type_supported";
    webkit_policy_decision_use: fn(Ptr) = c"webkit_policy_decision_use";
    webkit_policy_decision_ignore: fn(Ptr) = c"webkit_policy_decision_ignore";
    webkit_policy_error_quark: fn() -> u32 = c"webkit_policy_error_quark";
    webkit_web_view_get_session_state: fn(Ptr) -> Ptr = c"webkit_web_view_get_session_state";
    webkit_web_view_session_state_serialize: fn(Ptr) -> Ptr = c"webkit_web_view_session_state_serialize";
    webkit_web_view_session_state_new: fn(Ptr) -> Ptr = c"webkit_web_view_session_state_new";
    webkit_web_view_session_state_unref: fn(Ptr) = c"webkit_web_view_session_state_unref";
    webkit_web_view_restore_session_state: fn(Ptr, Ptr) = c"webkit_web_view_restore_session_state";
    webkit_cookie_manager_add_cookie: fn(Ptr, Ptr, Ptr, Option<AsyncReady>, Ptr) = c"webkit_cookie_manager_add_cookie";
    webkit_cookie_manager_add_cookie_finish: fn(Ptr, Ptr, *mut *mut GError) -> Gboolean = c"webkit_cookie_manager_add_cookie_finish";
    webkit_cookie_manager_get_cookies: fn(Ptr, *const c_char, Ptr, Option<AsyncReady>, Ptr) = c"webkit_cookie_manager_get_cookies";
    webkit_cookie_manager_get_cookies_finish: fn(Ptr, Ptr, *mut *mut GError) -> *mut GList = c"webkit_cookie_manager_get_cookies_finish";
    webkit_cookie_manager_delete_cookie: fn(Ptr, Ptr, Ptr, Option<AsyncReady>, Ptr) = c"webkit_cookie_manager_delete_cookie";
    webkit_cookie_manager_delete_cookie_finish: fn(Ptr, Ptr, *mut *mut GError) -> Gboolean = c"webkit_cookie_manager_delete_cookie_finish";
    webkit_website_data_manager_clear: fn(Ptr, c_uint, i64, Ptr, Option<AsyncReady>, Ptr) = c"webkit_website_data_manager_clear";
    webkit_website_data_manager_clear_finish: fn(Ptr, Ptr, *mut *mut GError) -> Gboolean = c"webkit_website_data_manager_clear_finish";
    // libsoup's cookies
    soup_cookie_new: fn(*const c_char, *const c_char, *const c_char, *const c_char, c_int) -> Ptr = c"soup_cookie_new";
    soup_cookie_free: fn(Ptr) = c"soup_cookie_free";
    soup_cookie_set_expires: fn(Ptr, Ptr) = c"soup_cookie_set_expires";
    soup_cookie_set_secure: fn(Ptr, Gboolean) = c"soup_cookie_set_secure";
    soup_cookie_set_http_only: fn(Ptr, Gboolean) = c"soup_cookie_set_http_only";
    soup_cookie_set_same_site_policy: fn(Ptr, c_int) = c"soup_cookie_set_same_site_policy";
    soup_cookie_get_name: fn(Ptr) -> *const c_char = c"soup_cookie_get_name";
    soup_cookie_get_value: fn(Ptr) -> *const c_char = c"soup_cookie_get_value";
    soup_cookie_get_domain: fn(Ptr) -> *const c_char = c"soup_cookie_get_domain";
    soup_cookie_get_path: fn(Ptr) -> *const c_char = c"soup_cookie_get_path";
    soup_cookie_get_expires: fn(Ptr) -> Ptr = c"soup_cookie_get_expires";
    soup_cookie_get_secure: fn(Ptr) -> Gboolean = c"soup_cookie_get_secure";
    soup_cookie_get_http_only: fn(Ptr) -> Gboolean = c"soup_cookie_get_http_only";
    soup_cookie_get_same_site_policy: fn(Ptr) -> c_int = c"soup_cookie_get_same_site_policy";
}

/// The libraries, their functions, and KompozR's own classes of WPE's.
struct Lib {
    f: Functions,
    display_type: GType,
    toplevel_type: GType,
    view_type: GType,
    im_type: GType,
    _libraries: Vec<Library>,
}

// SAFETY: the function pointers and types are plain values usable from any thread; the libraries are only kept open.
unsafe impl Send for Lib {}
// SAFETY: as above: nothing in it changes after it is made.
unsafe impl Sync for Lib {}

/// The WPE Platform API's class structures as KompozR writes into them: their sizes (`GObjectClass`'s 136 bytes,
/// then the function pointers, then 32 (8 for an input method context's) pointers of padding), checked against what
/// the library says before anything is written.
const DISPLAY_CLASS: usize = 136 + 13 * 8 + 32 * 8;
const VIEW_CLASS: usize = 136 + 9 * 8 + 32 * 8;
const TOPLEVEL_CLASS: usize = 136 + 7 * 8 + 32 * 8;
const IM_CLASS: usize = 136 + 7 * 8 + 8 * 8;

/// The library, loaded once (none: why, logged once).
fn lib() -> Option<&'static Lib> {
    static LIB: OnceLock<Result<Lib, String>> = OnceLock::new();
    match LIB.get_or_init(Lib::load) {
        Ok(lib) => Some(lib),
        Err(why) => {
            static TOLD: AtomicBool = AtomicBool::new(false);
            if !TOLD.swap(true, Ordering::Relaxed) {
                crate::system::log(&format!("kompoz: webview: no WPE WebKit ({why}): WebViews can't show pages"));
            }
            None
        }
    }
}

/// A type's class size as GObject knows it.
fn class_size(f: &Functions, t: GType) -> usize {
    let mut q = TypeQuery { r#type: 0, type_name: std::ptr::null(), class_size: 0, instance_size: 0 };
    // SAFETY: `t` is a registered type; `q` is written by GObject.
    unsafe { (f.g_type_query)(t, &mut q) };
    q.class_size as usize
}

fn instance_size(f: &Functions, t: GType) -> usize {
    let mut q = TypeQuery { r#type: 0, type_name: std::ptr::null(), class_size: 0, instance_size: 0 };
    // SAFETY: as in `class_size`.
    unsafe { (f.g_type_query)(t, &mut q) };
    q.instance_size as usize
}

impl Lib {
    fn load() -> Result<Lib, String> {
        let webkit = Library::open(&["libWPEWebKit-2.0.so.1", "libWPEWebKit-2.0.so"])?;
        let glib = Library::open(&["libglib-2.0.so.0"])?;
        let gobject = Library::open(&["libgobject-2.0.so.0"])?;
        let soup = Library::open(&["libsoup-3.0.so.0"])?;
        let f = Functions::load(&[&webkit, &glib, &gobject, &soup])?;
        // SAFETY: plain getters of the library's version and its types (registering them is GObject's own work).
        let (major, minor, display, view, toplevel, im) = unsafe {
            (
                (f.webkit_get_major_version)(),
                (f.webkit_get_minor_version)(),
                (f.wpe_display_get_type)(),
                (f.wpe_view_get_type)(),
                (f.wpe_toplevel_get_type)(),
                (f.wpe_input_method_context_get_type)(),
            )
        };
        let sizes = [
            (class_size(&f, display), DISPLAY_CLASS),
            (class_size(&f, view), VIEW_CLASS),
            (class_size(&f, toplevel), TOPLEVEL_CLASS),
            (class_size(&f, im), IM_CLASS),
        ];
        if major != 2 || sizes.iter().any(|(got, want)| got != want) {
            return Err(format!(
                "WPE WebKit {major}.{minor}'s platform API isn't the one KompozR knows (2.5x's: class sizes {sizes:?})"
            ));
        }
        let register =
            |parent: GType, name: &CStr, init: unsafe extern "C" fn(Ptr, Ptr), inst: unsafe extern "C" fn(Ptr, Ptr)| {
                // SAFETY: a subclass of `parent` of its class and instance sizes (nothing added: what KompozR keeps of
                // its objects is in maps of the web thread's), its class written by `init` within the parent's layout.
                unsafe {
                    (f.g_type_register_static_simple)(
                        parent,
                        name.as_ptr(),
                        class_size(&f, parent) as c_uint,
                        init,
                        instance_size(&f, parent) as c_uint,
                        inst,
                        0,
                    )
                }
            };
        let display_type = register(display, c"KompozWpeDisplay", display_class_init, no_instance_init);
        let toplevel_type = register(toplevel, c"KompozWpeToplevel", toplevel_class_init, no_instance_init);
        let view_type = register(view, c"KompozWpeView", view_class_init, view_instance_init);
        let im_type = register(im, c"KompozWpeInputMethodContext", im_class_init, no_instance_init);
        if [display_type, toplevel_type, view_type, im_type].contains(&0) {
            return Err("its classes couldn't be registered".into());
        }
        Ok(Lib { f, display_type, toplevel_type, view_type, im_type, _libraries: vec![webkit, glib, gobject, soup] })
    }
}

/// The functions (once the library loaded: every caller runs after `lib()` gave one).
fn fns() -> &'static Functions {
    &lib().expect("WPE WebKit loaded").f
}

/// A C string of `s` (an interior NUL cut there).
fn cstr(s: &str) -> CString {
    CString::new(s.split('\0').next().unwrap_or("")).unwrap_or_default()
}

/// A C string's text (null: none).
fn text(p: *const c_char) -> Option<String> {
    // SAFETY: a valid C string from GLib/WebKit, or null.
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

/// Writes function pointer `value` at `offset` of class structure `klass`.
///
/// # Safety
/// `offset` must be a function pointer field of `klass`'s structure, of `value`'s signature.
unsafe fn set_vfunc(klass: Ptr, offset: usize, value: *const c_void) {
    // SAFETY: the caller's.
    unsafe { *(klass.cast::<u8>().add(offset).cast::<*const c_void>()) = value };
}

/// The function pointer at `offset` of `klass`.
///
/// # Safety
/// As `set_vfunc`.
unsafe fn vfunc(klass: Ptr, offset: usize) -> *const c_void {
    // SAFETY: the caller's.
    unsafe { *(klass.cast::<u8>().add(offset).cast::<*const c_void>()) }
}

/// A class structure's own function pointers start after GObjectClass's.
const OWN: usize = 136;

/// The parent classes, for chaining up (set as the classes are made).
static VIEW_PARENT: AtomicU64 = AtomicU64::new(0);
static TOPLEVEL_PARENT: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn no_instance_init(_: Ptr, _: Ptr) {}

// ---- The display ----------------------------------------------------------------------------------------------------

unsafe extern "C" fn display_class_init(klass: Ptr, _: Ptr) {
    // SAFETY: WPEDisplayClass's fields, in the headers' order: connect, create_view, get_egl_display, get_keymap, …,
    // create_input_method_context (10), create_toplevel (11); each of its signature.
    unsafe {
        set_vfunc(klass, OWN, display_connect as *const c_void);
        set_vfunc(klass, OWN + 8, display_create_view as *const c_void);
        set_vfunc(klass, OWN + 2 * 8, display_get_egl_display as *const c_void);
        set_vfunc(klass, OWN + 3 * 8, display_get_keymap as *const c_void);
        set_vfunc(klass, OWN + 10 * 8, display_create_input_method_context as *const c_void);
        set_vfunc(klass, OWN + 11 * 8, display_create_toplevel as *const c_void);
    }
}

unsafe extern "C" fn display_connect(_: Ptr, _: *mut *mut GError) -> Gboolean {
    1
}

unsafe extern "C" fn display_create_view(display: Ptr) -> Ptr {
    let lib = lib().expect("loaded");
    // SAFETY: a view of KompozR's class on `display`, as WPE asks the display for one.
    unsafe { (lib.f.g_object_new)(lib.view_type, c"display".as_ptr(), display, std::ptr::null::<c_char>()) }
}

unsafe extern "C" fn display_create_toplevel(display: Ptr, _: c_uint) -> Ptr {
    let lib = lib().expect("loaded");
    // SAFETY: as `display_create_view`, a toplevel.
    unsafe { (lib.f.g_object_new)(lib.toplevel_type, c"display".as_ptr(), display, std::ptr::null::<c_char>()) }
}

/// No EGL: WebKit draws on the CPU, into shared memory.
unsafe extern "C" fn display_get_egl_display(_: Ptr, error: *mut *mut GError) -> Ptr {
    let f = fns();
    // SAFETY: `error` is WPE's out parameter (or null), set as GError says.
    unsafe {
        (f.g_set_error_literal)(
            error,
            (f.wpe_display_error_quark)(),
            DISPLAY_ERROR_NOT_SUPPORTED,
            c"KompozR's WPE display draws on the CPU".as_ptr(),
        )
    };
    std::ptr::null_mut()
}

unsafe extern "C" fn display_get_keymap(_: Ptr) -> Ptr {
    WEB.with(|w| {
        let mut w = w.borrow_mut();
        if w.keymap.is_null() {
            // SAFETY: an XKB keymap of WPE's, kept by the display for the process's life.
            w.keymap = unsafe { (fns().wpe_keymap_xkb_new)() };
        }
        w.keymap
    })
}

unsafe extern "C" fn display_create_input_method_context(_: Ptr, view: Ptr) -> Ptr {
    let lib = lib().expect("loaded");
    // SAFETY: an input method context of KompozR's class on `view` (its "view" property), as WebKit asks for one.
    let context = unsafe { (lib.f.g_object_new)(lib.im_type, c"view".as_ptr(), view, std::ptr::null::<c_char>()) };
    WEB.with(|w| {
        w.borrow_mut().contexts.insert(context as usize, view as usize);
    });
    context
}

// ---- The toplevel ---------------------------------------------------------------------------------------------------

unsafe extern "C" fn toplevel_class_init(klass: Ptr, _: Ptr) {
    // SAFETY: GObjectClass's `constructed`, WPEToplevelClass's `resize` (its third), of their signatures; the parent
    // class kept to chain up.
    unsafe {
        TOPLEVEL_PARENT.store((fns().g_type_class_peek_parent)(klass) as u64, Ordering::Relaxed);
        set_vfunc(klass, CONSTRUCTED, toplevel_constructed as *const c_void);
        set_vfunc(klass, OWN + 2 * 8, toplevel_resize as *const c_void);
    }
}

unsafe extern "C" fn toplevel_constructed(object: Ptr) {
    let parent = TOPLEVEL_PARENT.load(Ordering::Relaxed) as Ptr;
    // SAFETY: the parent's `constructed` (GObject's own, at least), then the toplevel said to be active (WebKit draws
    // only for an active, mapped view).
    unsafe {
        let up: Option<unsafe extern "C" fn(Ptr)> = std::mem::transmute(vfunc(parent, CONSTRUCTED));
        if let Some(up) = up {
            up(object);
        }
        (fns().wpe_toplevel_state_changed)(object, TOPLEVEL_STATE_ACTIVE);
    }
}

unsafe extern "C" fn resize_view(toplevel: Ptr, view: Ptr, _: Ptr) -> Gboolean {
    let (mut w, mut h) = (0, 0);
    // SAFETY: WPE's toplevel and its view, during its foreach.
    unsafe {
        (fns().wpe_toplevel_get_size)(toplevel, &mut w, &mut h);
        (fns().wpe_view_resized)(view, w, h);
    }
    0
}

unsafe extern "C" fn toplevel_resize(toplevel: Ptr, width: c_int, height: c_int) -> Gboolean {
    // SAFETY: the toplevel told its size, and each of its views.
    unsafe {
        (fns().wpe_toplevel_resized)(toplevel, width, height);
        (fns().wpe_toplevel_foreach_view)(toplevel, resize_view, std::ptr::null_mut());
    }
    1
}

// ---- The view: its frames -------------------------------------------------------------------------------------------

unsafe extern "C" fn view_class_init(klass: Ptr, _: Ptr) {
    // SAFETY: GObjectClass's `dispose`, WPEViewClass's `render_buffer` (its second), `set_cursor_from_name` (its
    // fifth) and `set_cursor_from_bytes` (its sixth), of their signatures.
    unsafe {
        VIEW_PARENT.store((fns().g_type_class_peek_parent)(klass) as u64, Ordering::Relaxed);
        set_vfunc(klass, DISPOSE, view_dispose as *const c_void);
        set_vfunc(klass, OWN + 8, view_render_buffer as *const c_void);
        set_vfunc(klass, OWN + 4 * 8, view_set_cursor_from_name as *const c_void);
        set_vfunc(klass, OWN + 5 * 8, view_set_cursor_from_bytes as *const c_void);
    }
}

/// The page's cursor where the pointer is (its CSS name, WebKit's names for them: `default`, `pointer`, `text`…): the
/// WebView's hover icon.
unsafe extern "C" fn view_set_cursor_from_name(view: Ptr, name: *const c_char) {
    // SAFETY: WebKit's 0-terminated name, alive through the call (none: the default).
    let name = (!name.is_null()).then(|| unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned());
    let engine = WEB.with(|w| w.borrow().engine_of_view(view as usize));
    if let Some(events) = engine {
        events.cursor(pointer_icon_of_css(name.as_deref().unwrap_or("default")));
    }
}

/// A cursor of the page's own image (CSS `cursor: url(..)`): KompozR's hover icons are the platform's own, so the
/// default one (as a browser shows where it can't load the image and the page gives no fallback).
unsafe extern "C" fn view_set_cursor_from_bytes(
    view: Ptr,
    _: Ptr,
    _: c_uint,
    _: c_uint,
    _: c_uint,
    _: c_uint,
    _: c_uint,
) {
    let engine = WEB.with(|w| w.borrow().engine_of_view(view as usize));
    if let Some(events) = engine {
        events.cursor(PointerIcon::Default);
    }
}

/// Added to a toplevel: its size, and shown.
unsafe extern "C" fn view_toplevel_changed(view: Ptr, _: Ptr, _: Ptr) {
    let f = fns();
    // SAFETY: WPE's view, in its own signal.
    unsafe {
        let toplevel = (f.wpe_view_get_toplevel)(view);
        if toplevel.is_null() {
            (f.wpe_view_unmap)(view);
            return;
        }
        let (mut w, mut h) = (0, 0);
        (f.wpe_toplevel_get_size)(toplevel, &mut w, &mut h);
        if w > 0 && h > 0 {
            (f.wpe_view_resized)(view, w, h);
        }
        (f.wpe_view_map)(view);
    }
}

unsafe extern "C" fn view_instance_init(view: Ptr, _: Ptr) {
    WEB.with(|w| {
        w.borrow_mut().views.insert(view as usize, ViewFrames::default());
    });
    // SAFETY: the view's own notify signal, the handler of its signature (object, pspec, data).
    unsafe {
        (fns().g_signal_connect_data)(
            view,
            c"notify::toplevel".as_ptr(),
            view_toplevel_changed as GCallback,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
        )
    };
}

/// A view's frames: the latest, shown at the next commit; the one shown (released when the next one is).
#[derive(Default)]
struct ViewFrames {
    pending: usize,
    committed: usize,
    commit: usize,
}

unsafe extern "C" fn view_dispose(view: Ptr) {
    let frames = WEB.with(|w| w.borrow_mut().views.remove(&(view as usize)));
    let f = fns();
    if let Some(v) = frames {
        // SAFETY: what the view held: its commit source and its buffers' references.
        unsafe {
            if v.commit != 0 {
                (f.g_source_destroy)(v.commit as Ptr);
            }
            for b in [v.pending, v.committed] {
                if b != 0 {
                    (f.g_object_unref)(b as Ptr);
                }
            }
        }
    }
    let parent = VIEW_PARENT.load(Ordering::Relaxed) as Ptr;
    // SAFETY: the parent's dispose, chained up as GObject requires.
    unsafe {
        let up: Option<unsafe extern "C" fn(Ptr)> = std::mem::transmute(vfunc(parent, DISPOSE));
        if let Some(up) = up {
            up(view);
        }
    }
}

unsafe extern "C" fn view_render_buffer(view: Ptr, buffer: Ptr, _: Ptr, _: c_uint, _: *mut *mut GError) -> Gboolean {
    let f = fns();
    WEB.with(|w| {
        let mut w = w.borrow_mut();
        let Some(v) = w.views.get_mut(&(view as usize)) else { return };
        // SAFETY: the buffer WPE gives, referenced while it is kept; an idle source on the web thread's context to
        // commit it on a later turn (telling WebKit it was rendered inside render_buffer stops the frames).
        unsafe {
            if v.pending != 0 {
                (f.g_object_unref)(v.pending as Ptr);
            }
            v.pending = (f.g_object_ref)(buffer) as usize;
            if v.commit == 0 {
                let source = (f.g_idle_source_new)();
                (f.g_source_set_callback)(source, commit_frame, view, std::ptr::null_mut());
                (f.g_source_attach)(source, (f.g_main_context_get_thread_default)());
                (f.g_source_unref)(source);
                v.commit = source as usize;
            }
        }
    });
    1
}

/// A frame shown: the one before released, this one's pixels to its engine, WebKit told it was rendered.
unsafe extern "C" fn commit_frame(view: Ptr) -> Gboolean {
    let f = fns();
    let (previous, buffer, engine) = WEB.with(|w| {
        let mut w = w.borrow_mut();
        let engine = w.engine_of_view(view as usize);
        match w.views.get_mut(&(view as usize)) {
            Some(v) => {
                v.commit = 0;
                let previous = std::mem::replace(&mut v.committed, std::mem::take(&mut v.pending));
                (previous, v.committed, engine)
            }
            None => (0, 0, None),
        }
    });
    // SAFETY: the view's buffers, released and rendered as WPE asks.
    unsafe {
        if previous != 0 {
            (f.wpe_view_buffer_released)(view, previous as Ptr);
            (f.g_object_unref)(previous as Ptr);
        }
        if buffer != 0 {
            if let Some(events) = engine
                && let Some(frame) = frame_of(buffer as Ptr)
            {
                events.frame(frame);
            }
            (f.wpe_view_buffer_rendered)(view, buffer as Ptr);
        }
    }
    0
}

/// An SHM buffer's pixels (premultiplied BGRA in memory: WPE's ARGB8888) as premultiplied RGBA.
fn frame_of(buffer: Ptr) -> Option<WebFrame> {
    let lib = lib()?;
    let f = &lib.f;
    // SAFETY: WPE's buffer: its type checked, its data the GBytes it holds while it is referenced.
    unsafe {
        if (f.g_type_check_instance_is_a)(buffer, (f.wpe_buffer_shm_get_type)()) == 0 {
            return None;
        }
        let (w, h) = ((f.wpe_buffer_get_width)(buffer), (f.wpe_buffer_get_height)(buffer));
        let stride = (f.wpe_buffer_shm_get_stride)(buffer) as usize;
        let bytes = (f.wpe_buffer_shm_get_data)(buffer);
        let mut size = 0usize;
        let p = (f.g_bytes_get_data)(bytes, &mut size);
        if p.is_null() || w <= 0 || h <= 0 || size < stride * h as usize || stride < w as usize * 4 {
            return None;
        }
        let data = std::slice::from_raw_parts(p, size);
        let mut rgba = vec![0u8; w as usize * h as usize * 4];
        for y in 0..h as usize {
            let row = &data[y * stride..y * stride + w as usize * 4];
            let out = &mut rgba[y * w as usize * 4..(y + 1) * w as usize * 4];
            for (o, i) in out.as_chunks_mut::<4>().0.iter_mut().zip(row.as_chunks::<4>().0) {
                *o = [i[2], i[1], i[0], i[3]];
            }
        }
        Some(WebFrame { width: w, height: h, rgba })
    }
}

// ---- The input method context ---------------------------------------------------------------------------------------

unsafe extern "C" fn im_class_init(klass: Ptr, _: Ptr) {
    // SAFETY: WPEInputMethodContextClass's fields in the headers' order: get_preedit_string, filter_key_event,
    // focus_in, focus_out, set_cursor_area, set_surrounding, reset; of their signatures.
    unsafe {
        set_vfunc(klass, OWN, im_get_preedit_string as *const c_void);
        set_vfunc(klass, OWN + 8, im_filter_key_event as *const c_void);
        set_vfunc(klass, OWN + 2 * 8, im_focus_in as *const c_void);
        set_vfunc(klass, OWN + 3 * 8, im_focus_out as *const c_void);
        set_vfunc(klass, OWN + 4 * 8, im_set_cursor_area as *const c_void);
        set_vfunc(klass, OWN + 5 * 8, im_set_surrounding as *const c_void);
        set_vfunc(klass, OWN + 6 * 8, im_reset as *const c_void);
    }
}

/// The composing text WebKit shows (the engine's, set by KompozR's input method) and the caret in it.
unsafe extern "C" fn im_get_preedit_string(
    context: Ptr,
    text: *mut *mut c_char,
    underlines: *mut *mut GList,
    cursor: *mut c_uint,
) {
    let (preedit, at) = WEB.with(|w| {
        let w = w.borrow();
        w.side_of_context(context as usize)
            .map(|s| (s.preedit.borrow().clone(), s.preedit_cursor.get()))
            .unwrap_or_default()
    });
    // SAFETY: WebKit's out parameters (each may be null); the text a copy WebKit frees with g_free.
    unsafe {
        if !text.is_null() {
            *text = (fns().g_strdup)(cstr(&preedit).as_ptr());
        }
        if !underlines.is_null() {
            *underlines = std::ptr::null_mut();
        }
        if !cursor.is_null() {
            *cursor = preedit[..at.min(preedit.len())].chars().count() as c_uint;
        }
    }
}

/// Keys go to the page as they are (KompozR's input method has already had them).
unsafe extern "C" fn im_filter_key_event(_: Ptr, _: Ptr) -> Gboolean {
    0
}

unsafe extern "C" fn im_focus_in(context: Ptr) {
    with_context_side(context, |s| {
        s.editing.set(true);
        s.events.input_method(true, s.caret.get());
    });
}

unsafe extern "C" fn im_focus_out(context: Ptr) {
    with_context_side(context, |s| {
        s.editing.set(false);
        s.preedit.borrow_mut().clear();
        s.events.input_method(false, None);
    });
}

unsafe extern "C" fn im_set_cursor_area(context: Ptr, x: c_int, y: c_int, width: c_int, height: c_int) {
    with_context_side(context, |s| {
        // (WebKit's in the view's logical px: the page's px at its scale)
        let k = s.scale.get();
        let r = IntRect::new(
            (x as f32 * k) as i32,
            (y as f32 * k) as i32,
            ((x + width) as f32 * k) as i32,
            ((y + height) as f32 * k) as i32,
        );
        s.caret.set(Some(r));
        if s.editing.get() {
            s.events.input_method(true, Some(r));
        }
    });
}

unsafe extern "C" fn im_set_surrounding(_: Ptr, _: *const c_char, _: c_uint, _: c_uint, _: c_uint) {}

unsafe extern "C" fn im_reset(context: Ptr) {
    with_context_side(context, |s| s.preedit.borrow_mut().clear());
}

/// Runs `f` with the side of the engine whose view `context` is of.
fn with_context_side(context: Ptr, f: impl FnOnce(&Side)) {
    let side = WEB.with(|w| w.borrow().side_of_context(context as usize));
    if let Some(s) = side {
        f(&s);
    }
}

// ---- The web thread -------------------------------------------------------------------------------------------------

/// What the web thread keeps of its WebKit objects (they never leave it).
#[derive(Default)]
struct Web {
    display: usize,
    keymap: Ptr,
    /// Each engine's side, by its id.
    sides: HashMap<u64, Rc<Side>>,
    /// The views' frames, by their address.
    views: HashMap<usize, ViewFrames>,
    /// Which engine each WebKit view is (by the WPE view's address).
    view_engines: HashMap<usize, u64>,
    /// The input method contexts' views.
    contexts: HashMap<usize, usize>,
}

impl Web {
    fn engine_of_view(&self, view: usize) -> Option<EngineEvents> {
        self.view_engines.get(&view).and_then(|id| self.sides.get(id)).map(|s| s.events.clone())
    }
    fn side_of_context(&self, context: usize) -> Option<Rc<Side>> {
        self.contexts.get(&context).and_then(|v| self.view_engines.get(v)).and_then(|id| self.sides.get(id)).cloned()
    }
}

kompoz_runtime::tls::thread_local! {
    static WEB: RefCell<Web> = RefCell::new(Web::default());
}

/// An engine's WebKit view and what it was told, on the web thread.
struct Side {
    events: EngineEvents,
    shared: Arc<Shared>,
    web: Ptr,
    view: Ptr,
    scale: Cell<f32>,
    /// The pointer's buttons held (bits: 1, 2, 4 for WPE's 1, 2, 3).
    buttons: Cell<c_uint>,
    bridge_script: Cell<Ptr>,
    console_script: Cell<Ptr>,
    intercepting: Cell<bool>,
    /// A Modify's load: its response not asked.
    skip_next: Cell<bool>,
    /// The main frame's navigations that were redirects, until its response.
    redirects: RefCell<HashSet<String>>,
    /// A restored page's scroll, once it has loaded.
    scroll_back: Cell<Option<(i32, i32)>>,
    /// DesktopWebSettings.disable_popup_windows: a popup's page loads in the WebView itself.
    popups_here: Cell<bool>,
    editing: Cell<bool>,
    caret: Cell<Option<IntRect>>,
    preedit: RefCell<String>,
    preedit_cursor: Cell<usize>,
}

/// What the web thread and the UI thread share of an engine: its session and the page's scroll (kept as they
/// change, for the UI thread to save at once).
#[derive(Default)]
struct Shared {
    session: Mutex<Option<Vec<u8>>>,
    scroll: Mutex<(i32, i32)>,
}

/// The web thread's main context, made with its thread and display on the first engine (never stopped: WebKit
/// doesn't tear down to start again).
fn web_context() -> usize {
    static CONTEXT: OnceLock<usize> = OnceLock::new();
    *CONTEXT.get_or_init(|| {
        let f = fns();
        let (tx, rx) = std::sync::mpsc::channel::<usize>();
        std::thread::Builder::new()
            .name("kompoz-web".into())
            .spawn(move || {
                let lib = lib().expect("loaded");
                let f = &lib.f;
                // SAFETY: a context of this thread's, its display (KompozR's, connected: nothing to connect to),
                // WebKit's defaults held here (released at exit on the process's main thread, which isn't WebKit's,
                // they abort), its loop run for the process's life.
                unsafe {
                    let context = (f.g_main_context_new)();
                    (f.g_main_context_push_thread_default)(context);
                    let display = (f.g_object_new)(lib.display_type, std::ptr::null::<c_char>());
                    let mut error: *mut GError = std::ptr::null_mut();
                    if (f.wpe_display_connect)(display, &mut error) == 0 && !error.is_null() {
                        (f.g_error_free)(error);
                    }
                    WEB.with(|w| w.borrow_mut().display = display as usize);
                    (f.g_object_ref)((f.webkit_web_context_get_default)());
                    (f.g_object_ref)((f.webkit_network_session_get_default)());
                    let main_loop = (f.g_main_loop_new)(context, 0);
                    let _ = tx.send(context as usize);
                    (f.g_main_loop_run)(main_loop);
                }
            })
            .expect("kompoz: the web thread");
        let _ = f;
        rx.recv().expect("the web thread started")
    })
}

type WebCall = Box<dyn FnOnce() + Send>;

unsafe extern "C" fn invoke(data: Ptr) -> Gboolean {
    // SAFETY: the box `run` leaked for this one call.
    let call = unsafe { Box::from_raw(data.cast::<WebCall>()) };
    call();
    0
}

/// Runs `call` on the web thread (now, if this is it).
fn run(call: impl FnOnce() + Send + 'static) {
    let context = web_context();
    let boxed: Box<WebCall> = Box::new(Box::new(call));
    // SAFETY: the web thread's context; the call's box taken back by `invoke`, which GLib calls once.
    unsafe {
        (fns().g_main_context_invoke_full)(context as Ptr, 0, invoke, Box::into_raw(boxed).cast(), std::ptr::null_mut())
    };
}

/// Runs `f` on the web thread with engine `id`'s side (while it is there).
fn on_side(id: u64, f: impl FnOnce(&Side) + Send + 'static) {
    run(move || {
        // (the map not borrowed while `f` runs: WebKit may call back into it)
        let side = WEB.with(|w| w.borrow().sides.get(&id).cloned());
        if let Some(side) = side {
            f(&side);
        }
    });
}

/// An engine's id as a signal's data.
fn data_of(id: u64) -> Ptr {
    id as usize as Ptr
}

/// Runs `f` with the side whose id a signal's data is.
fn with_side(data: Ptr, f: impl FnOnce(&Side)) {
    let id = data as usize as u64;
    let side = WEB.with(|w| w.borrow().sides.get(&id).cloned());
    if let Some(side) = side {
        f(&side);
    }
}

/// Connects `handler` (of the signal's own signature) to `signal` of `instance`, with engine `id` as its data.
///
/// # Safety
/// `handler` must be of `signal`'s signature.
unsafe fn connect(instance: Ptr, signal: &CStr, handler: *const c_void, id: u64) {
    // SAFETY: the caller's.
    unsafe { (fns().g_signal_connect_data)(instance, signal.as_ptr(), handler, data_of(id), std::ptr::null_mut(), 0) };
}

/// The channel the page's scripts post to.
const POST: &str = "window.webkit.messageHandlers.kompoz.postMessage";

static NEXT_ENGINE: AtomicU64 = AtomicU64::new(1);

impl Side {
    fn create(id: u64, events: EngineEvents, shared: Arc<Shared>) {
        let lib = lib().expect("loaded");
        let f = &lib.f;
        let display = WEB.with(|w| w.borrow().display) as Ptr;
        // SAFETY: a WebKit view on KompozR's display; its signals' handlers each of their signal's signature, their
        // data the engine's id (looked up, never dereferenced).
        unsafe {
            let web = (f.g_object_new)(
                (f.webkit_web_view_get_type)(),
                c"display".as_ptr(),
                display,
                std::ptr::null::<c_char>(),
            );
            let view = (f.webkit_web_view_get_wpe_view)(web);
            WEB.with(|w| {
                let mut w = w.borrow_mut();
                w.view_engines.insert(view as usize, id);
                w.sides.insert(
                    id,
                    Side {
                        events,
                        shared,
                        web,
                        view,
                        scale: Cell::new(1.0),
                        buttons: Cell::new(0),
                        bridge_script: Cell::new(std::ptr::null_mut()),
                        console_script: Cell::new(std::ptr::null_mut()),
                        intercepting: Cell::new(false),
                        skip_next: Cell::new(false),
                        redirects: RefCell::new(HashSet::new()),
                        scroll_back: Cell::new(None),
                        popups_here: Cell::new(false),
                        editing: Cell::new(false),
                        caret: Cell::new(None),
                        preedit: RefCell::new(String::new()),
                        preedit_cursor: Cell::new(0),
                    }
                    .into(),
                );
            });
            connect(web, c"load-changed", load_changed as *const c_void, id);
            connect(web, c"notify::estimated-load-progress", progress_changed as *const c_void, id);
            connect(web, c"notify::title", title_changed as *const c_void, id);
            connect(web, c"notify::uri", uri_changed as *const c_void, id);
            connect(web, c"load-failed", load_failed as *const c_void, id);
            connect(web, c"decide-policy", decide_policy as *const c_void, id);
            connect((f.webkit_web_view_get_back_forward_list)(web), c"changed", history_changed as *const c_void, id);
            let manager = (f.webkit_web_view_get_user_content_manager)(web);
            (f.webkit_user_content_manager_register_script_message_handler)(
                manager,
                c"kompoz".as_ptr(),
                std::ptr::null(),
            );
            connect(manager, c"script-message-received::kompoz", script_message as *const c_void, id);
            let scroll = cstr(&scroll_script(POST));
            let script = (f.webkit_user_script_new)(
                scroll.as_ptr(),
                INJECT_TOP_FRAME,
                INJECT_AT_START,
                std::ptr::null(),
                std::ptr::null(),
            );
            (f.webkit_user_content_manager_add_script)(manager, script);
            (f.webkit_user_script_unref)(script);
        }
    }

    fn destroy(id: u64) {
        let Some(side) = WEB.with(|w| w.borrow_mut().sides.remove(&id)) else { return };
        let f = fns();
        WEB.with(|w| {
            let mut w = w.borrow_mut();
            w.view_engines.remove(&(side.view as usize));
        });
        // SAFETY: the handlers this engine connected (by their data), its scripts, and its view, let go.
        unsafe {
            let data = data_of(id);
            let none = std::ptr::null_mut();
            let list = (f.webkit_web_view_get_back_forward_list)(side.web);
            let manager = (f.webkit_web_view_get_user_content_manager)(side.web);
            for instance in [list, side.web, manager] {
                (f.g_signal_handlers_disconnect_matched)(instance, SIGNAL_MATCH_DATA, 0, 0, none, none, data);
            }
            for script in [side.bridge_script.get(), side.console_script.get()] {
                if !script.is_null() {
                    (f.webkit_user_script_unref)(script);
                }
            }
            (f.g_object_unref)(side.web);
        }
    }

    fn evaluate(&self, script: &str, result: Option<Box<dyn FnOnce(String) + Send>>) {
        let f = fns();
        let s = cstr(script);
        let (callback, data): (Option<AsyncReady>, Ptr) = match result {
            Some(r) => (Some(evaluated), Box::into_raw(Box::new(r)).cast()),
            None => (None, std::ptr::null_mut()),
        };
        // SAFETY: the view's script run in its main world; the result's box taken back by `evaluated`.
        unsafe {
            (f.webkit_web_view_evaluate_javascript)(
                self.web,
                s.as_ptr(),
                -1,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                callback,
                data,
            )
        };
    }

    fn load(&self, content: &WebContent) {
        let f = fns();
        // SAFETY: the view's loads, their arguments C strings and GBytes living through the calls.
        unsafe {
            match content {
                WebContent::Url { url, additional_http_headers } => {
                    let u = cstr(url);
                    let request = (f.webkit_uri_request_new)(u.as_ptr());
                    let headers = (f.webkit_uri_request_get_http_headers)(request);
                    if !headers.is_null() {
                        for (k, v) in additional_http_headers {
                            (f.soup_message_headers_append)(headers, cstr(k).as_ptr(), cstr(v).as_ptr());
                        }
                    }
                    (f.webkit_web_view_load_request)(self.web, request);
                    (f.g_object_unref)(request);
                }
                WebContent::Data { data, base_url, encoding, mime_type, .. } => {
                    let bytes = (f.g_bytes_new)(data.as_ptr().cast(), data.len());
                    let mime = cstr(mime_type.as_deref().unwrap_or("text/html"));
                    let enc = cstr(encoding);
                    let base = base_url.as_deref().map(cstr);
                    (f.webkit_web_view_load_bytes)(
                        self.web,
                        bytes,
                        mime.as_ptr(),
                        enc.as_ptr(),
                        base.as_ref().map_or(std::ptr::null(), |b| b.as_ptr()),
                    );
                    (f.g_bytes_unref)(bytes);
                }
                WebContent::File { file_name, .. } => {
                    // (a path as it is, or from the working directory: the app's resource directory)
                    let path = file_path(file_name);
                    let url = cstr(&file_url(&path.to_string_lossy()));
                    (f.webkit_web_view_load_uri)(self.web, url.as_ptr());
                }
                WebContent::Post { url, post_data } => {
                    // (WebKit's API has no request body: a form that posts it, as a browser would)
                    let html = cstr(&post_form(url, post_data));
                    (f.webkit_web_view_load_html)(self.web, html.as_ptr(), std::ptr::null());
                }
                WebContent::NavigatorOnly => {}
            }
        }
    }

    fn apply(&self, settings: &WebSettings) {
        let f = fns();
        // SAFETY: the view's settings object and its setters.
        unsafe {
            let s = (f.webkit_web_view_get_settings)(self.web);
            (f.webkit_settings_set_enable_javascript)(s, settings.is_java_script_enabled.into());
            if let Some(agent) = &settings.custom_user_agent_string {
                (f.webkit_settings_set_user_agent)(s, cstr(agent).as_ptr());
            }
            (f.webkit_settings_set_allow_file_access_from_file_urls)(
                s,
                settings.allow_file_access_from_file_URLs.into(),
            );
            (f.webkit_settings_set_allow_universal_access_from_file_urls)(
                s,
                settings.allow_universal_access_from_file_URLs.into(),
            );
            (f.webkit_web_view_set_zoom_level)(self.web, settings.zoom_level);
            let c = settings.background_color.in_srgb();
            let color = WebKitColor {
                red: c.red() as f64,
                green: c.green() as f64,
                blue: c.blue() as f64,
                alpha: c.alpha() as f64,
            };
            (f.webkit_web_view_set_background_color)(self.web, &color);
        }
        self.popups_here.set(settings.desktop_web_settings.disable_popup_windows);
    }

    /// The JS bridge as `window[name]` in every page (as compose-webview-multiplatform injects it), and the page
    /// shown now.
    fn set_bridge(&self, name: &str) {
        let script = if name.is_empty() { None } else { Some(bridge_script(name, POST)) };
        self.bridge_script.set(self.replace_script(self.bridge_script.get(), script.as_deref()));
    }

    /// The console's messages to the app, in every page and the one shown now.
    fn set_console(&self, capture: bool) {
        let script = capture.then(|| console_script(POST));
        self.console_script.set(self.replace_script(self.console_script.get(), script.as_deref()));
    }

    /// A user script replaced by `js` (none: removed), which also runs in the page now; the new one.
    fn replace_script(&self, old: Ptr, js: Option<&str>) -> Ptr {
        let f = fns();
        // SAFETY: the view's content manager and its scripts (each held by one reference of ours).
        unsafe {
            let manager = (f.webkit_web_view_get_user_content_manager)(self.web);
            if !old.is_null() {
                (f.webkit_user_content_manager_remove_script)(manager, old);
                (f.webkit_user_script_unref)(old);
            }
            let Some(js) = js else { return std::ptr::null_mut() };
            let s = cstr(js);
            let script = (f.webkit_user_script_new)(
                s.as_ptr(),
                INJECT_TOP_FRAME,
                INJECT_AT_START,
                std::ptr::null(),
                std::ptr::null(),
            );
            (f.webkit_user_content_manager_add_script)(manager, script);
            self.evaluate(js, None);
            script
        }
    }

    /// Its session as WebKit serializes it, kept for saving.
    fn keep_session(&self) {
        let f = fns();
        // SAFETY: the view's session state, serialized into GBytes copied at once, both released.
        unsafe {
            if (f.webkit_web_view_get_uri)(self.web).is_null() {
                return;
            }
            let state = (f.webkit_web_view_get_session_state)(self.web);
            let bytes = (f.webkit_web_view_session_state_serialize)(state);
            let mut size = 0;
            let p = (f.g_bytes_get_data)(bytes, &mut size);
            let copy = if p.is_null() { Vec::new() } else { std::slice::from_raw_parts(p, size).to_vec() };
            (f.g_bytes_unref)(bytes);
            (f.webkit_web_view_session_state_unref)(state);
            *self.shared.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(copy);
        }
    }

    /// A saved session shown again: its history, its page (loaded again), its scroll once loaded.
    fn restore(&self, saved: &[u8], at: (i32, i32)) {
        let f = fns();
        // SAFETY: a session state made of the saved bytes (none if they aren't one), restored into the view, its
        // current item loaded.
        unsafe {
            let bytes = (f.g_bytes_new)(saved.as_ptr().cast(), saved.len());
            let state = (f.webkit_web_view_session_state_new)(bytes);
            (f.g_bytes_unref)(bytes);
            if state.is_null() {
                return;
            }
            (f.webkit_web_view_restore_session_state)(self.web, state);
            (f.webkit_web_view_session_state_unref)(state);
            if at != (0, 0) {
                self.scroll_back.set(Some(at));
            }
            let item =
                (f.webkit_back_forward_list_get_current_item)((f.webkit_web_view_get_back_forward_list)(self.web));
            if !item.is_null() {
                (f.webkit_web_view_go_to_back_forward_list_item)(self.web, item);
            }
        }
    }

    fn send(&self, event: Ptr) {
        if event.is_null() {
            return;
        }
        // SAFETY: an event of ours on the view, released after.
        unsafe {
            (fns().wpe_view_event)(self.view, event);
            (fns().wpe_event_unref)(event);
        }
    }

    fn pointer(&self, kind: PointerKind, x: f64, y: f64, button: i32, modifiers: KeyModifiers, clicks: i32) {
        let f = fns();
        let wpe = wpe_button(button);
        let bit = match wpe {
            1 => 1,
            2 => 2,
            3 => 4,
            _ => 0,
        };
        let (view, time) = (self.view, now());
        // SAFETY: WPE's event constructors, on the view.
        let event = unsafe {
            match kind {
                PointerKind::Press => {
                    // (WebKit doesn't take the first press of a view without the focus: it has it first)
                    if (f.wpe_view_get_has_focus)(view) == 0 {
                        (f.wpe_view_focus_in)(view);
                    }
                    self.buttons.set(self.buttons.get() | bit);
                    let m = wpe_modifiers(modifiers, self.buttons.get());
                    (f.wpe_event_pointer_button_new)(
                        EVENT_POINTER_DOWN,
                        view,
                        SOURCE_MOUSE,
                        time,
                        m,
                        wpe,
                        x,
                        y,
                        clicks.max(1) as c_uint,
                    )
                }
                PointerKind::Release => {
                    self.buttons.set(self.buttons.get() & !bit);
                    // (a release has no press count)
                    let m = wpe_modifiers(modifiers, self.buttons.get());
                    (f.wpe_event_pointer_button_new)(EVENT_POINTER_UP, view, SOURCE_MOUSE, time, m, wpe, x, y, 0)
                }
                PointerKind::Move | PointerKind::Enter | PointerKind::Leave => {
                    let t = match kind {
                        PointerKind::Move => EVENT_POINTER_MOVE,
                        PointerKind::Enter => EVENT_POINTER_ENTER,
                        _ => EVENT_POINTER_LEAVE,
                    };
                    let m = wpe_modifiers(modifiers, self.buttons.get());
                    (f.wpe_event_pointer_move_new)(t, view, SOURCE_MOUSE, time, m, x, y, 0.0, 0.0)
                }
            }
        };
        self.send(event);
    }

    fn send_key(&self, keyval: c_uint, modifiers: c_uint, kinds: &[c_int]) {
        for &kind in kinds {
            // SAFETY: WPE's keyboard event on the view.
            let e = unsafe {
                (fns().wpe_event_keyboard_new)(kind, self.view, SOURCE_KEYBOARD, now(), modifiers, 0, keyval)
            };
            self.send(e);
        }
    }

    /// Text typed: each character a key press of its keysym.
    fn type_text(&self, text: &str, modifiers: c_uint) {
        for c in text.chars() {
            // SAFETY: a plain conversion of WPE's.
            let keyval = unsafe { (fns().wpe_unicode_to_keyval)(c as u32) };
            self.send_key(keyval, modifiers, &[EVENT_KEY_DOWN, EVENT_KEY_UP]);
        }
    }

    fn key(&self, event: &KeyEvent) {
        let modifiers = wpe_modifiers(event.modifiers, 0);
        if event.r#type == KeyEventType::Unknown {
            // (a character typed: KEY_TYPED's)
            if let Some(c) = char::from_u32(event.utf16_code_point as u32).filter(|c| !c.is_control()) {
                self.type_text(&c.to_string(), modifiers);
            }
            return;
        }
        // Keys that type text (that comes as KEY_TYPED) go as text, unless Ctrl or Alt is held.
        let typing = event.utf16_code_point > 0x1f && event.utf16_code_point != 0x7f;
        let shortcut = event.modifiers.contains(KeyModifiers::Ctrl) || event.modifiers.contains(KeyModifiers::Alt);
        if typing && !shortcut {
            return;
        }
        let keyval = keyval_of(event.key)
            .or_else(|| {
                // SAFETY: a plain conversion of WPE's.
                char::from_u32(event.utf16_code_point as u32)
                    .map(|c| unsafe { (fns().wpe_unicode_to_keyval)(c.to_ascii_lowercase() as u32) })
            })
            .filter(|k| *k != 0);
        let Some(keyval) = keyval else { return };
        let kind = if event.r#type == KeyEventType::KeyUp { EVENT_KEY_UP } else { EVENT_KEY_DOWN };
        self.send_key(keyval, modifiers, &[kind]);
    }

    /// The input method context of the view, if WebKit made one (an editable element has the focus).
    fn context(&self) -> Option<Ptr> {
        WEB.with(|w| w.borrow().contexts.iter().find(|(_, v)| **v == self.view as usize).map(|(c, _)| *c as Ptr))
    }

    /// Emits `signal` on the view's input method context (`args`: its arguments).
    fn emit(&self, signal: &CStr, args: impl FnOnce(&Functions, Ptr)) {
        let lib = lib().expect("loaded");
        let Some(context) = self.context() else { return };
        // SAFETY: a signal lookup by name on our context's class.
        if unsafe { (lib.f.g_signal_lookup)(signal.as_ptr(), lib.im_type) } == 0 {
            return;
        }
        args(&lib.f, context);
    }

    /// Emits `signal`, of no arguments, on the view's input method context.
    fn emit0(&self, signal: &CStr) {
        // SAFETY: a signal of our context's class (looked up by `emit`) taking no arguments.
        self.emit(signal, |f, c| unsafe { (f.g_signal_emit_by_name)(c, signal.as_ptr()) });
    }

    fn commit_text(&self, text: &str) {
        if self.context().is_none() || !self.editing.get() {
            // (no editable element: typed as keys)
            self.type_text(text, 0);
            return;
        }
        if !self.preedit.borrow().is_empty() {
            self.preedit.borrow_mut().clear();
            self.emit0(c"preedit-changed");
            self.emit0(c"preedit-finished");
        }
        let t = cstr(text);
        // SAFETY: "committed" takes the text (a C string living through the emission).
        self.emit(c"committed", |f, c| unsafe { (f.g_signal_emit_by_name)(c, c"committed".as_ptr(), t.as_ptr()) });
    }

    fn set_composing(&self, text: &str, cursor: usize) {
        if self.context().is_none() {
            return;
        }
        let started = self.preedit.borrow().is_empty() && !text.is_empty();
        let finished = !self.preedit.borrow().is_empty() && text.is_empty();
        *self.preedit.borrow_mut() = text.to_string();
        self.preedit_cursor.set(cursor);
        if started {
            self.emit0(c"preedit-started");
        }
        self.emit0(c"preedit-changed");
        if finished {
            self.emit0(c"preedit-finished");
        }
    }

    fn delete_surrounding(&self, before: usize, after: usize) {
        // (WebKit's offset and count are characters; KompozR's bytes: the composition's text isn't known here, the
        // page's surrounding text isn't either, so counted as one character a byte — what input methods delete
        // around the caret is ASCII in practice, as Backspace's emulations are)
        let (offset, count) = (-(before as c_int), (before + after) as c_uint);
        // SAFETY: "delete-surrounding" takes an int offset and an unsigned count.
        self.emit(c"delete-surrounding", |f, c| unsafe {
            (f.g_signal_emit_by_name)(c, c"delete-surrounding".as_ptr(), offset, count)
        });
    }
}

/// The page's posted form of `url`'s `body` (`a=1&b=2`), submitted as it loads.
fn post_form(url: &str, body: &[u8]) -> String {
    let escape = |s: &str| s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;");
    let unescape = |s: &str| -> String {
        let plus = cstr(&s.replace('+', " "));
        // SAFETY: GLib's unescaping of a C string, its copy freed.
        unsafe {
            let p = (fns().g_uri_unescape_string)(plus.as_ptr(), std::ptr::null());
            let out = text(p).unwrap_or_else(|| s.replace('+', " "));
            (fns().g_free)(p.cast());
            out
        }
    };
    let body = String::from_utf8_lossy(body);
    let mut html = format!("<html><body><form id=f method=post action=\"{}\">", escape(url));
    for field in body.split('&').filter(|f| !f.is_empty()) {
        let (name, value) = field.split_once('=').unwrap_or((field, ""));
        html.push_str(&format!(
            "<input type=hidden name=\"{}\" value=\"{}\">",
            escape(&unescape(name)),
            escape(&unescape(value))
        ));
    }
    html.push_str("</form><script>document.getElementById('f').submit()</script></body></html>");
    html
}

fn now() -> u32 {
    // SAFETY: GLib's clock.
    (unsafe { (fns().g_get_monotonic_time)() } / 1000) as u32
}

fn wpe_modifiers(m: KeyModifiers, buttons: c_uint) -> c_uint {
    let mut out = 0;
    for (k, w) in [
        (KeyModifiers::Ctrl, MOD_CONTROL),
        (KeyModifiers::Shift, MOD_SHIFT),
        (KeyModifiers::Alt, MOD_ALT),
        (KeyModifiers::Meta, MOD_META),
    ] {
        if m.contains(k) {
            out |= w;
        }
    }
    out | (buttons * MOD_BUTTON1)
}

/// KompozR's buttons (1 primary, 2 secondary, 3 tertiary, 4 back, 5 forward) as WPE's (X11's).
fn wpe_button(button: i32) -> c_uint {
    match button {
        2 => 3,
        3 => 2,
        4 => 8,
        5 => 9,
        _ => 1,
    }
}

/// A key that doesn't type text, as its keysym.
fn keyval_of(key: Key) -> Option<c_uint> {
    let code = key.native_key_code();
    Some(match key {
        Key::Enter | Key::NumPadEnter => 0xff0d,
        Key::Escape => 0xff1b,
        Key::Tab => 0xff09,
        Key::Backspace => 0xff08,
        Key::Delete => 0xffff,
        Key::DirectionLeft => 0xff51,
        Key::DirectionUp => 0xff52,
        Key::DirectionRight => 0xff53,
        Key::DirectionDown => 0xff54,
        Key::MoveHome => 0xff50,
        Key::MoveEnd => 0xff57,
        Key::PageUp => 0xff55,
        Key::PageDown => 0xff56,
        Key::Insert => 0xff63,
        Key::Spacebar => 0x20,
        Key::Minus => 0x2d,
        Key::Equals => 0x3d,
        Key::Plus => 0x2b,
        _ if (Key::F1.native_key_code()..=Key::F12.native_key_code()).contains(&code) => {
            0xffbe + (code - Key::F1.native_key_code()) as c_uint
        }
        _ if (Key::A.native_key_code()..=Key::Z.native_key_code()).contains(&code) => {
            0x61 + (code - Key::A.native_key_code()) as c_uint
        }
        _ if (Key::Zero.native_key_code()..=Key::Nine.native_key_code()).contains(&code) => {
            0x30 + (code - Key::Zero.native_key_code()) as c_uint
        }
        _ => return None,
    })
}

// ---- WebKit's signals ------------------------------------------------------------------------------------------------

unsafe extern "C" fn load_changed(web: Ptr, event: c_int, data: Ptr) {
    with_side(data, |s| {
        let f = fns();
        if event == LOAD_COMMITTED {
            *s.shared.scroll.lock().unwrap_or_else(|e| e.into_inner()) = (0, 0); // (a new page, at its top)
        }
        if event == LOAD_FINISHED {
            s.keep_session();
            if let Some((x, y)) = s.scroll_back.take() {
                s.evaluate(&scroll_to_script(x, y), None);
            }
            s.events.loading(LoadingState::Finished);
        } else {
            // SAFETY: the view's progress.
            let progress = unsafe { (f.webkit_web_view_get_estimated_load_progress)(web) } as f32;
            s.events.loading(LoadingState::Loading { progress });
        }
    });
}

unsafe extern "C" fn progress_changed(web: Ptr, _: Ptr, data: Ptr) {
    with_side(data, |s| {
        let f = fns();
        // SAFETY: the view's state.
        unsafe {
            if (f.webkit_web_view_is_loading)(web) != 0 {
                let progress = (f.webkit_web_view_get_estimated_load_progress)(web) as f32;
                s.events.loading(LoadingState::Loading { progress });
            }
        }
    });
}

unsafe extern "C" fn title_changed(web: Ptr, _: Ptr, data: Ptr) {
    // SAFETY: the view's title (a C string it owns), copied.
    let title = text(unsafe { (fns().webkit_web_view_get_title)(web) }).unwrap_or_default();
    with_side(data, |s| s.events.title_changed(title));
}

unsafe extern "C" fn uri_changed(web: Ptr, _: Ptr, data: Ptr) {
    // SAFETY: the view's URI (a C string it owns), copied.
    let uri = text(unsafe { (fns().webkit_web_view_get_uri)(web) }).unwrap_or_default();
    with_side(data, |s| s.events.url_changed(uri));
}

unsafe extern "C" fn load_failed(_: Ptr, _: c_int, _: *const c_char, error: *mut GError, data: Ptr) -> Gboolean {
    let f = fns();
    // SAFETY: WebKit's error (or null), read.
    let (domain, code, message) = unsafe {
        if error.is_null() {
            (0, 0, String::new())
        } else {
            ((*error).domain, (*error).code, text((*error).message).unwrap_or_default())
        }
    };
    // (a load the interceptor stopped: no error of the page's)
    // SAFETY: a plain getter.
    if domain == unsafe { (f.webkit_policy_error_quark)() } && code == POLICY_ERROR_INTERRUPTED {
        return 0;
    }
    with_side(data, |s| s.events.error(WebViewError::new(code, message, true)));
    0 // (WebKit shows its error page)
}

unsafe extern "C" fn history_changed(_: Ptr, _: Ptr, _: Ptr, data: Ptr) {
    with_side(data, |s| {
        s.keep_session();
        let f = fns();
        // SAFETY: the view's history.
        let (back, forward) =
            unsafe { ((f.webkit_web_view_can_go_back)(s.web) != 0, (f.webkit_web_view_can_go_forward)(s.web) != 0) };
        s.events.history_changed(back, forward);
    });
}

unsafe extern "C" fn script_message(_: Ptr, value: Ptr, data: Ptr) {
    let f = fns();
    // SAFETY: the message's value, as a string WebKit makes (freed).
    let message = unsafe {
        let p = (f.jsc_value_to_string)(value);
        let t = text(p);
        (f.g_free)(p.cast());
        t
    };
    let Some(message) = message.as_deref().and_then(page_message) else { return };
    with_side(data, |s| match message {
        PageMessage::Bridge(json) => s.events.js_message(json),
        PageMessage::Console { level, content, source_id, line_number } => {
            s.events.console(level, content, source_id, line_number)
        }
        PageMessage::Scroll(x, y) => *s.shared.scroll.lock().unwrap_or_else(|e| e.into_inner()) = (x, y),
        // (no cursor script here: WebKit tells the view's cursor itself)
        PageMessage::Cursor(_) => {}
    });
}

unsafe extern "C" fn collect_header(name: *const c_char, value: *const c_char, out: Ptr) {
    // SAFETY: `out` is the map `decide_policy` gave; the strings libsoup's.
    let map = unsafe { &mut *out.cast::<BTreeMap<String, String>>() };
    map.insert(text(name).unwrap_or_default(), text(value).unwrap_or_default());
}

/// A popup's navigation (WebKit opens none of its own here: in the WebView itself when popups are disabled), and
/// the interceptor's: asked of the main frame's page as its response comes (WebKit's navigation decisions don't tell
/// the main frame's from a subframe's before 2.56; its response decisions do), whether it was a redirect told by the
/// navigation before it.
unsafe extern "C" fn decide_policy(web: Ptr, decision: Ptr, kind: c_int, data: Ptr) -> Gboolean {
    let f = fns();
    let mut handled = 0;
    with_side(data, |s| {
        // SAFETY: WebKit's decision of `kind`, read through its type's getters; kept (referenced) while the UI
        // thread decides, used and released on this thread.
        unsafe {
            if kind == DECISION_NEW_WINDOW {
                let action = (f.webkit_navigation_policy_decision_get_navigation_action)(decision);
                let uri = text((f.webkit_uri_request_get_uri)((f.webkit_navigation_action_get_request)(action)));
                if s.popups_here.get()
                    && let Some(uri) = uri.filter(|u| !u.is_empty())
                {
                    (f.webkit_web_view_load_uri)(web, cstr(&uri).as_ptr());
                }
                (f.webkit_policy_decision_ignore)(decision);
                handled = 1;
                return;
            }
            if !s.intercepting.get() {
                return;
            }
            if kind == DECISION_NAVIGATION {
                let action = (f.webkit_navigation_policy_decision_get_navigation_action)(decision);
                let uri = text((f.webkit_uri_request_get_uri)((f.webkit_navigation_action_get_request)(action)));
                if (f.webkit_navigation_action_is_redirect)(action) != 0
                    && let Some(uri) = uri
                {
                    s.redirects.borrow_mut().insert(uri);
                }
                return;
            }
            if (f.webkit_response_policy_decision_is_main_frame_main_resource)(decision) == 0 {
                return;
            }
            if s.skip_next.take() {
                return;
            }
            let r = (f.webkit_response_policy_decision_get_request)(decision);
            let url = text((f.webkit_uri_request_get_uri)(r)).unwrap_or_default();
            let method = text((f.webkit_uri_request_get_http_method)(r)).filter(|m| !m.is_empty());
            let mut request = WebRequest {
                is_redirect: s.redirects.borrow_mut().remove(&url),
                url,
                is_for_main_frame: true,
                method: method.unwrap_or_else(|| "GET".into()),
                ..WebRequest::default()
            };
            s.redirects.borrow_mut().clear();
            let headers = (f.webkit_uri_request_get_http_headers)(r);
            if !headers.is_null() {
                (f.soup_message_headers_foreach)(
                    headers,
                    collect_header,
                    (&mut request.headers as *mut BTreeMap<String, String>).cast(),
                );
            }
            let supported = (f.webkit_response_policy_decision_is_mime_type_supported)(decision) != 0;
            (f.g_object_ref)(decision);
            let decision = decision as usize;
            // (decided on the UI thread; WebKit's load waiting for it; let go, as WebKit would: shown if it can be)
            s.events.navigation(request, move |allow| {
                run(move || {
                    let f = fns();
                    // (the decision referenced above, used once and released: in the enclosing block's unsafe)
                    {
                        if allow && supported {
                            (f.webkit_policy_decision_use)(decision as Ptr);
                        } else {
                            (f.webkit_policy_decision_ignore)(decision as Ptr);
                        }
                        (f.g_object_unref)(decision as Ptr);
                    }
                });
            });
            handled = 1;
        }
    });
    handled
}

unsafe extern "C" fn evaluated(source: Ptr, result: Ptr, data: Ptr) {
    let f = fns();
    // SAFETY: the box `evaluate` leaked for this result; WebKit's result finished once, its value as JSON (undefined:
    // "null"), released.
    unsafe {
        let callback = Box::from_raw(data.cast::<Box<dyn FnOnce(String) + Send>>());
        let mut error: *mut GError = std::ptr::null_mut();
        let value = (f.webkit_web_view_evaluate_javascript_finish)(source, result, &mut error);
        let mut json = String::new();
        if !value.is_null() {
            if (f.jsc_value_is_undefined)(value) != 0 {
                json = "null".into();
            } else {
                let p = (f.jsc_value_to_json)(value, 0);
                json = text(p).unwrap_or_default();
                (f.g_free)(p.cast());
            }
            (f.g_object_unref)(value);
        } else if !error.is_null() {
            (f.g_error_free)(error);
        }
        callback(json);
    }
}

// ---- The engine -----------------------------------------------------------------------------------------------------

/// A WebView's page in WPE WebKit: its view on the web thread, told what the WebView says.
struct WpeEngine {
    id: u64,
    shared: Arc<Shared>,
    events: EngineEvents,
}

impl WpeEngine {
    fn new(events: EngineEvents) -> Option<WpeEngine> {
        lib()?;
        let id = NEXT_ENGINE.fetch_add(1, Ordering::Relaxed);
        let shared = Arc::new(Shared::default());
        let (e, s) = (events.clone(), shared.clone());
        run(move || Side::create(id, e, s));
        Some(WpeEngine { id, shared, events })
    }

    fn on_web(&self, f: impl FnOnce(&Side) + Send + 'static) {
        on_side(self.id, f);
    }
}

impl Drop for WpeEngine {
    fn drop(&mut self) {
        let id = self.id;
        run(move || Side::destroy(id));
    }
}

impl WebEngine for WpeEngine {
    fn resize(&mut self, width_px: i32, height_px: i32, scale: f32) {
        self.on_web(move |s| {
            s.scale.set(if scale > 0.0 { scale } else { 1.0 });
            let f = fns();
            // SAFETY: the view's toplevel (none before it has one), told its scale and its size in logical px.
            unsafe {
                let toplevel = (f.wpe_view_get_toplevel)(s.view);
                if toplevel.is_null() {
                    return;
                }
                let scale = s.scale.get();
                (f.wpe_toplevel_scale_changed)(toplevel, scale as f64);
                let (w, h) = ((width_px as f32 / scale) as c_int, (height_px as f32 / scale) as c_int);
                (f.wpe_toplevel_resize)(toplevel, w.max(1), h.max(1));
            }
        });
    }
    fn load(&mut self, content: &WebContent) {
        let content = content.clone();
        self.on_web(move |s| s.load(&content));
    }
    fn go_back(&mut self) {
        // SAFETY: the view's own command.
        self.on_web(|s| unsafe { (fns().webkit_web_view_go_back)(s.web) });
    }
    fn go_forward(&mut self) {
        // SAFETY: as above.
        self.on_web(|s| unsafe { (fns().webkit_web_view_go_forward)(s.web) });
    }
    fn reload(&mut self) {
        // SAFETY: as above.
        self.on_web(|s| unsafe { (fns().webkit_web_view_reload)(s.web) });
    }
    fn stop_loading(&mut self) {
        // SAFETY: as above.
        self.on_web(|s| unsafe { (fns().webkit_web_view_stop_loading)(s.web) });
    }
    fn evaluate_javascript(&mut self, script: &str, callback: Option<u64>) {
        let script = script.to_string();
        let events = self.events.clone();
        self.on_web(move |s| {
            let result = callback.map(|id| {
                let events = events.clone();
                Box::new(move |json: String| events.js_result(id, json)) as Box<dyn FnOnce(String) + Send>
            });
            s.evaluate(&script, result);
        });
    }
    fn apply_settings(&mut self, settings: &WebSettings) {
        let settings = settings.clone();
        self.on_web(move |s| s.apply(&settings));
    }
    fn pointer(&mut self, kind: PointerKind, x: f32, y: f32, button: i32, modifiers: KeyModifiers, click_count: i32) {
        self.on_web(move |s| {
            let k = s.scale.get() as f64;
            s.pointer(kind, x as f64 / k, y as f64 / k, button, modifiers, click_count);
        });
    }
    fn scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, modifiers: KeyModifiers) {
        self.on_web(move |s| {
            let k = s.scale.get() as f64;
            let m = wpe_modifiers(modifiers, s.buttons.get());
            // (wheel notches, down positive; WPE's deltas: a notch a step, down positive too)
            // SAFETY: WPE's scroll event on the view.
            let e = unsafe {
                (fns().wpe_event_scroll_new)(
                    s.view,
                    SOURCE_MOUSE,
                    now(),
                    m,
                    dx as f64,
                    dy as f64,
                    0,
                    0,
                    x as f64 / k,
                    y as f64 / k,
                )
            };
            s.send(e);
        });
    }
    fn key(&mut self, event: &KeyEvent) {
        let event = *event;
        self.on_web(move |s| s.key(&event));
    }
    fn commit_text(&mut self, text: &str) {
        let text = text.to_string();
        self.on_web(move |s| s.commit_text(&text));
    }
    fn set_composing_text(&mut self, text: &str, cursor: usize) {
        let text = text.to_string();
        self.on_web(move |s| s.set_composing(&text, cursor));
    }
    fn delete_surrounding_text(&mut self, before: usize, after: usize) {
        self.on_web(move |s| s.delete_surrounding(before, after));
    }
    fn focus(&mut self, focused: bool) {
        self.on_web(move |s| {
            // SAFETY: the view's focus.
            unsafe {
                if focused {
                    (fns().wpe_view_focus_in)(s.view);
                } else {
                    (fns().wpe_view_focus_out)(s.view);
                }
            }
        });
    }
    fn set_js_bridge(&mut self, name: &str) {
        let name = name.to_string();
        self.on_web(move |s| s.set_bridge(&name));
    }
    fn set_console_capture(&mut self, capture: bool) {
        self.on_web(move |s| s.set_console(capture));
    }
    fn set_intercepting(&mut self, intercepting: bool) {
        self.on_web(move |s| s.intercepting.set(intercepting));
    }
    fn skip_next_decision(&mut self) {
        self.on_web(|s| s.skip_next.set(true));
    }
    fn save_state(&mut self) -> Option<Vec<u8>> {
        self.shared.session.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn scroll_offset(&mut self) -> (i32, i32) {
        *self.shared.scroll.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn restore_state(&mut self, session: &[u8], scroll: (i32, i32)) {
        let session = session.to_vec();
        self.on_web(move |s| s.restore(&session, scroll));
    }
}

// ---- Cookies --------------------------------------------------------------------------------------------------------

/// The WebViews' cookies: WebKit's default network session's (WebKitCookieManager), on the web thread.
struct WpeCookieStore;

/// The cookie manager.
fn cookie_manager() -> Ptr {
    let f = fns();
    // SAFETY: WebKit's default network session and its cookie manager (both held for the process's life).
    unsafe { (f.webkit_network_session_get_cookie_manager)((f.webkit_network_session_get_default)()) }
}

/// A done call through GLib's async callback (its box taken back there).
type Done = Box<dyn FnOnce(Ptr, Ptr) + Send>;

unsafe extern "C" fn finished(source: Ptr, result: Ptr, data: Ptr) {
    // SAFETY: the box handed to the call, taken back once.
    let done = unsafe { Box::from_raw(data.cast::<Done>()) };
    done(source, result);
}

fn hand(done: impl FnOnce(Ptr, Ptr) + Send + 'static) -> Ptr {
    let boxed: Box<Done> = Box::new(Box::new(done));
    Box::into_raw(boxed).cast()
}

/// A cookie of libsoup's as KompozR's.
fn cookie_of(c: Ptr) -> Cookie {
    let f = fns();
    // SAFETY: libsoup's cookie's getters (strings it owns, copied; its expiry a GDateTime it owns).
    unsafe {
        let expires = (f.soup_cookie_get_expires)(c);
        let expires_date = (!expires.is_null()).then(|| (f.g_date_time_to_unix)(expires));
        Cookie {
            name: text((f.soup_cookie_get_name)(c)).unwrap_or_default(),
            value: text((f.soup_cookie_get_value)(c)).unwrap_or_default(),
            domain: text((f.soup_cookie_get_domain)(c)),
            path: text((f.soup_cookie_get_path)(c)),
            expires_date,
            is_session_only: expires_date.is_none(),
            same_site: match (f.soup_cookie_get_same_site_policy)(c) {
                0 => Some(HTTPCookieSameSitePolicy::NONE),
                1 => Some(HTTPCookieSameSitePolicy::LAX),
                2 => Some(HTTPCookieSameSitePolicy::STRICT),
                _ => None,
            },
            is_secure: Some((f.soup_cookie_get_secure)(c) != 0),
            is_http_only: Some((f.soup_cookie_get_http_only)(c) != 0),
            max_age: None,
        }
    }
}

/// The cookies of `url` (WebKit's list given to `then` on the web thread, freed after).
fn with_cookies(url: &str, then: impl FnOnce(Vec<Ptr>) + Send + 'static) {
    let url = url.to_string();
    run(move || {
        let f = fns();
        let u = cstr(&url);
        let data = hand(move |source, result| {
            let f = fns();
            // SAFETY: the call's list of cookies (each freed with libsoup's free, the list with GLib's).
            unsafe {
                let list = (f.webkit_cookie_manager_get_cookies_finish)(source, result, std::ptr::null_mut());
                let mut cookies = Vec::new();
                let mut l = list;
                while !l.is_null() {
                    cookies.push((*l).data);
                    l = (*l).next;
                }
                then(cookies.clone());
                for c in cookies {
                    (f.soup_cookie_free)(c);
                }
                (f.g_list_free)(list);
            }
        });
        // SAFETY: the cookie manager's call, its callback `finished` with the box above.
        unsafe {
            (f.webkit_cookie_manager_get_cookies)(
                cookie_manager(),
                u.as_ptr(),
                std::ptr::null_mut(),
                Some(finished),
                data,
            )
        };
    });
}

impl WebCookieStore for WpeCookieStore {
    fn set(&self, url: &str, cookie: &Cookie, done: Box<dyn FnOnce() + Send>) {
        let (url, cookie) = (url.to_string(), cookie.clone());
        run(move || {
            let f = fns();
            // (a cookie without a domain or a path: the URL's host, the whole site; seconds since the epoch)
            let domain = cookie.domain.clone().unwrap_or_else(|| crate::webview_overlay::host_of(&url));
            let max_age = if cookie.is_session_only { -1 } else { cookie.max_age.map_or(-1, |a| a as c_int) };
            // SAFETY: a libsoup cookie made, set and handed to WebKit (which copies it), then freed.
            unsafe {
                let c = (f.soup_cookie_new)(
                    cstr(&cookie.name).as_ptr(),
                    cstr(&cookie.value).as_ptr(),
                    cstr(&domain).as_ptr(),
                    cstr(cookie.path.as_deref().unwrap_or("/")).as_ptr(),
                    max_age,
                );
                if let Some(at) = cookie.expires_date.filter(|_| !cookie.is_session_only && cookie.max_age.is_none()) {
                    let t = (f.g_date_time_new_from_unix_utc)(at);
                    (f.soup_cookie_set_expires)(c, t);
                    (f.g_date_time_unref)(t);
                }
                if let Some(secure) = cookie.is_secure {
                    (f.soup_cookie_set_secure)(c, secure.into());
                }
                if let Some(http_only) = cookie.is_http_only {
                    (f.soup_cookie_set_http_only)(c, http_only.into());
                }
                if let Some(policy) = cookie.same_site {
                    let p = match policy {
                        HTTPCookieSameSitePolicy::NONE => 0,
                        HTTPCookieSameSitePolicy::LAX => 1,
                        HTTPCookieSameSitePolicy::STRICT => 2,
                    };
                    (f.soup_cookie_set_same_site_policy)(c, p);
                }
                let data = hand(move |source, result| {
                    // (the call's result, finished once: in the enclosing block's unsafe)
                    (fns().webkit_cookie_manager_add_cookie_finish)(source, result, std::ptr::null_mut());
                    done();
                });
                (f.webkit_cookie_manager_add_cookie)(cookie_manager(), c, std::ptr::null_mut(), Some(finished), data);
                (f.soup_cookie_free)(c);
            }
        });
    }
    fn get(&self, url: &str, done: Box<dyn FnOnce(Vec<Cookie>) + Send>) {
        with_cookies(url, move |cookies| done(cookies.into_iter().map(cookie_of).collect()));
    }
    fn remove_all(&self, done: Box<dyn FnOnce() + Send>) {
        run(move || {
            let f = fns();
            let data = hand(move |source, result| {
                // SAFETY: the call's result, finished once.
                unsafe { (fns().webkit_website_data_manager_clear_finish)(source, result, std::ptr::null_mut()) };
                done();
            });
            // SAFETY: the default session's data manager, its cookies cleared (all of them: timespan 0).
            unsafe {
                let manager =
                    (f.webkit_network_session_get_website_data_manager)((f.webkit_network_session_get_default)());
                (f.webkit_website_data_manager_clear)(
                    manager,
                    WEBSITE_DATA_COOKIES,
                    0,
                    std::ptr::null_mut(),
                    Some(finished),
                    data,
                );
            }
        });
    }
    fn remove(&self, url: &str, done: Box<dyn FnOnce() + Send>) {
        // (the URL's cookies, each deleted; done when the last is)
        with_cookies(url, move |cookies| {
            let f = fns();
            if cookies.is_empty() {
                done();
                return;
            }
            let left = Arc::new(Mutex::new((cookies.len(), Some(done))));
            for c in cookies {
                let left = left.clone();
                let data = hand(move |source, result| {
                    // SAFETY: the call's result, finished once.
                    unsafe { (fns().webkit_cookie_manager_delete_cookie_finish)(source, result, std::ptr::null_mut()) };
                    let mut l = left.lock().unwrap_or_else(|e| e.into_inner());
                    l.0 -= 1;
                    if l.0 == 0
                        && let Some(done) = l.1.take()
                    {
                        done();
                    }
                });
                // SAFETY: a cookie of the list (WebKit copies what it needs before `with_cookies` frees it).
                unsafe {
                    (f.webkit_cookie_manager_delete_cookie)(
                        cookie_manager(),
                        c,
                        std::ptr::null_mut(),
                        Some(finished),
                        data,
                    )
                };
            }
        });
    }
}

/// Linux's WebView engine and cookie store, set as the platform starts (on the UI thread): WPE WebKit where it is
/// installed (looked for when the first WebView is made), else WebViews say pages can't be shown.
pub fn install_web_engine() {
    if std::env::var_os("KOMPOZ_WEBVIEW").is_some_and(|v| v == "0") {
        return;
    }
    set_web_engine_factory(Some(Rc::new(|events: EngineEvents, _: &EngineContext| {
        WpeEngine::new(events).map(|e| Box::new(e) as Box<dyn WebEngine>)
    })));
    set_web_cookie_store(Some(Rc::new(WpeCookieStore)));
}

/// Whether WPE WebKit can be used here (its library and the platform API KompozR knows).
pub fn wpe_available() -> bool {
    lib().is_some()
}
