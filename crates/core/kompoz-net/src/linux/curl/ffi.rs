//! libcurl, loaded at run time (`dlopen` of libcurl.so.4: a binary that runs where it isn't installed, its requests
//! then failing with [`NoClient`](crate::http::HttpError::NoClient)): the functions used, looked up once, the
//! options' and infos' numbers (curl.h's), and the easy handle and header list as owned values. The exchange made
//! with them is the `http` module's; the WebSocket API's functions (`curl_ws_*`, libcurl 7.86 on, where it was built
//! with it) and the raw connection's (`curl_easy_send`/`curl_easy_recv`) are looked up beside them, where they are
//! there, for the `ws` module.

#![allow(unsafe_code)]

use kompoz_platform_sys::linux::sys::Library;
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_long, c_uint, c_void};
use std::sync::OnceLock;

pub(super) type Ptr = *mut c_void;
/// `curl_off_t`: 64 bits on every Linux (`long` on LP64, `long long` on 32-bit targets).
pub(super) type OffT = i64;

/// `CURLE_OK` and the codes told apart.
pub(super) const OK: c_int = 0;
pub(super) const E_UNSUPPORTED_PROTOCOL: c_int = 1;
pub(super) const E_URL_MALFORMAT: c_int = 3;
pub(super) const E_COULDNT_RESOLVE_PROXY: c_int = 5;
pub(super) const E_COULDNT_RESOLVE_HOST: c_int = 6;
pub(super) const E_COULDNT_CONNECT: c_int = 7;
pub(super) const E_PARTIAL_FILE: c_int = 18;
pub(super) const E_WRITE_ERROR: c_int = 23;
pub(super) const E_OPERATION_TIMEDOUT: c_int = 28;
pub(super) const E_SSL_CONNECT_ERROR: c_int = 35;
pub(super) const E_ABORTED_BY_CALLBACK: c_int = 42;
pub(super) const E_SEND_ERROR: c_int = 55;
pub(super) const E_RECV_ERROR: c_int = 56;
pub(super) const E_PEER_FAILED_VERIFICATION: c_int = 60;
pub(super) const E_BAD_CONTENT_ENCODING: c_int = 61;
pub(super) const E_SSL_CACERT_BADFILE: c_int = 77;
#[cfg(feature = "websocket")]
pub(super) const E_GOT_NOTHING: c_int = 52;
#[cfg(feature = "websocket")]
pub(super) const E_AGAIN: c_int = 81;
pub(super) const E_HTTP2_STREAM: c_int = 92;
/// `CURL_GLOBAL_DEFAULT` (`CURL_GLOBAL_ALL`: SSL and Win32's sockets).
const GLOBAL_DEFAULT: c_long = 3;
/// `CURLOPTTYPE_LONG`, `CURLOPTTYPE_OBJECTPOINT` (strings, data pointers), `CURLOPTTYPE_FUNCTIONPOINT`,
/// `CURLOPTTYPE_OFF_T`.
const OPT_LONG: c_int = 0;
const OPT_POINTER: c_int = 10000;
const OPT_FUNCTION: c_int = 20000;
const OPT_OFF_T: c_int = 30000;
/// The options set (curl.h's numbers).
pub(super) const OPT_WRITEDATA: c_int = OPT_POINTER + 1;
pub(super) const OPT_URL: c_int = OPT_POINTER + 2;
pub(super) const OPT_READDATA: c_int = OPT_POINTER + 9;
pub(super) const OPT_ERRORBUFFER: c_int = OPT_POINTER + 10;
pub(super) const OPT_WRITEFUNCTION: c_int = OPT_FUNCTION + 11;
pub(super) const OPT_READFUNCTION: c_int = OPT_FUNCTION + 12;
pub(super) const OPT_POSTFIELDS: c_int = OPT_POINTER + 15;
pub(super) const OPT_HTTPHEADER: c_int = OPT_POINTER + 23;
pub(super) const OPT_HEADERDATA: c_int = OPT_POINTER + 29;
pub(super) const OPT_CUSTOMREQUEST: c_int = OPT_POINTER + 36;
pub(super) const OPT_NOPROGRESS: c_int = OPT_LONG + 43;
pub(super) const OPT_NOBODY: c_int = OPT_LONG + 44;
pub(super) const OPT_UPLOAD: c_int = OPT_LONG + 46;
pub(super) const OPT_POST: c_int = OPT_LONG + 47;
pub(super) const OPT_FOLLOWLOCATION: c_int = OPT_LONG + 52;
#[cfg(feature = "websocket")]
pub(super) const OPT_HTTPPROXYTUNNEL: c_int = OPT_LONG + 61;
#[cfg(feature = "websocket")]
pub(super) const OPT_HTTP_VERSION: c_int = OPT_LONG + 84;
pub(super) const OPT_XFERINFODATA: c_int = OPT_POINTER + 57;
pub(super) const OPT_HEADERFUNCTION: c_int = OPT_FUNCTION + 79;
pub(super) const OPT_HTTPGET: c_int = OPT_LONG + 80;
pub(super) const OPT_NOSIGNAL: c_int = OPT_LONG + 99;
pub(super) const OPT_ACCEPT_ENCODING: c_int = OPT_POINTER + 102;
pub(super) const OPT_INFILESIZE_LARGE: c_int = OPT_OFF_T + 115;
pub(super) const OPT_POSTFIELDSIZE_LARGE: c_int = OPT_OFF_T + 120;
#[cfg(feature = "websocket")]
pub(super) const OPT_CONNECT_ONLY: c_int = OPT_LONG + 141;
#[cfg(feature = "websocket")]
pub(super) const OPT_TIMEOUT_MS: c_int = OPT_LONG + 155;
pub(super) const OPT_CONNECTTIMEOUT_MS: c_int = OPT_LONG + 156;
pub(super) const OPT_XFERINFOFUNCTION: c_int = OPT_FUNCTION + 219;
#[cfg(feature = "websocket")]
pub(super) const OPT_PROTOCOLS_STR: c_int = OPT_POINTER + 318;
/// `CURL_HTTP_VERSION_1_1` (`CURLOPT_HTTP_VERSION`'s): only HTTP/1.1 offered (TLS's ALPN too).
#[cfg(feature = "websocket")]
pub(super) const HTTP_VERSION_1_1: c_long = 2;
/// `CURL_ERROR_SIZE`: what `CURLOPT_ERRORBUFFER` writes at most.
pub(super) const ERROR_SIZE: usize = 256;
/// `CURL_READFUNC_ABORT`: what a read callback returns to fail the transfer.
pub(super) const READFUNC_ABORT: usize = 0x1000_0000;
/// `CURLINFO_RESPONSE_CODE` (`CURLINFO_LONG + 2`), `CURLINFO_CONNECT_TIME` and `CURLINFO_APPCONNECT_TIME`
/// (`CURLINFO_DOUBLE + 5`, `+ 33`).
pub(super) const INFO_RESPONSE_CODE: c_int = 0x0020_0000 + 2;
pub(super) const INFO_CONNECT_TIME: c_int = 0x0030_0000 + 5;
pub(super) const INFO_APPCONNECT_TIME: c_int = 0x0030_0000 + 33;
/// `CURLINFO_LASTSOCKET` (`CURLINFO_LONG + 29`) and `CURLINFO_ACTIVESOCKET` (`CURLINFO_SOCKET + 44`, 7.45 on): the
/// connection's socket.
#[cfg(feature = "websocket")]
pub(super) const INFO_LASTSOCKET: c_int = 0x0020_0000 + 29;
#[cfg(feature = "websocket")]
pub(super) const INFO_ACTIVESOCKET: c_int = 0x0050_0000 + 44;
/// `curl_ws_frame`'s flags (websockets.h).
#[cfg(feature = "websocket")]
pub(super) const WS_TEXT: c_int = 1 << 0;
#[cfg(feature = "websocket")]
pub(super) const WS_BINARY: c_int = 1 << 1;
#[cfg(feature = "websocket")]
pub(super) const WS_CONT: c_int = 1 << 2;
#[cfg(feature = "websocket")]
pub(super) const WS_CLOSE: c_int = 1 << 3;
#[cfg(feature = "websocket")]
pub(super) const WS_PING: c_int = 1 << 4;
#[cfg(feature = "websocket")]
pub(super) const WS_PONG: c_int = 1 << 6;
/// `curl_version_info_data`'s `features` bits: HTTP/2 and HTTP/3 built in.
const VERSION_HTTP2: c_int = 1 << 16;
const VERSION_HTTP3: c_int = 1 << 25;

/// `curl_write_callback` (also the header callback's and, with a buffer to fill, the read callback's type).
pub(super) type WriteFn = extern "C" fn(*const c_char, usize, usize, Ptr) -> usize;
/// `curl_read_callback`.
pub(super) type ReadFn = extern "C" fn(*mut c_char, usize, usize, Ptr) -> usize;
/// `curl_xferinfo_callback`.
pub(super) type XferInfoFn = extern "C" fn(Ptr, OffT, OffT, OffT, OffT) -> c_int;

/// `curl_version_info_data`'s first fields (`CURLVERSION_FIRST`'s: the struct only grows after them).
#[repr(C)]
struct VersionInfo {
    age: c_int,
    version: *const c_char,
    version_num: c_uint,
    host: *const c_char,
    features: c_int,
    ssl_version: *const c_char,
    ssl_version_num: c_long,
    libz_version: *const c_char,
    /// The protocols it was built with: a null-terminated array of names.
    protocols: *const *const c_char,
}

/// `struct curl_ws_frame` (websockets.h; age 0).
#[repr(C)]
#[cfg(feature = "websocket")]
pub(super) struct WsFrame {
    pub age: c_int,
    pub flags: c_int,
    pub offset: OffT,
    pub bytesleft: OffT,
    pub len: usize,
}

/// The WebSocket API (libcurl 7.86 on, where it was built with it).
#[cfg(feature = "websocket")]
pub(super) struct WsFunctions {
    pub recv: unsafe extern "C" fn(Ptr, *mut c_void, usize, *mut usize, *mut *const WsFrame) -> c_int,
    pub send: unsafe extern "C" fn(Ptr, *const c_void, usize, *mut usize, OffT, c_uint) -> c_int,
}

/// A connection's raw bytes after `CURLOPT_CONNECT_ONLY` (libcurl 7.18 on).
#[cfg(feature = "websocket")]
pub(super) struct RawFunctions {
    pub send: unsafe extern "C" fn(Ptr, *const c_void, usize, *mut usize) -> c_int,
    pub recv: unsafe extern "C" fn(Ptr, *mut c_void, usize, *mut usize) -> c_int,
}

/// The functions used, looked up once.
pub(super) struct Functions {
    global_init: unsafe extern "C" fn(c_long) -> c_int,
    version_info: unsafe extern "C" fn(c_int) -> *const VersionInfo,
    pub easy_init: unsafe extern "C" fn() -> Ptr,
    pub easy_setopt: unsafe extern "C" fn(Ptr, c_int, ...) -> c_int,
    pub easy_perform: unsafe extern "C" fn(Ptr) -> c_int,
    pub easy_getinfo: unsafe extern "C" fn(Ptr, c_int, ...) -> c_int,
    pub easy_cleanup: unsafe extern "C" fn(Ptr),
    easy_strerror: unsafe extern "C" fn(c_int) -> *const c_char,
    slist_append: unsafe extern "C" fn(Ptr, *const c_char) -> Ptr,
    slist_free_all: unsafe extern "C" fn(Ptr),
}

/// The library, loaded and initialized, and its functions. Kept for the process's life (as linking it would be):
/// libcurl is never cleaned up globally.
pub(super) struct Lib {
    pub f: Functions,
    /// Its version (`8.11.1`) and what it was built with.
    pub version: String,
    pub http2: bool,
    pub http3: bool,
    /// The WebSocket API, where libcurl has it (exported, and `ws` among the protocols it was built with).
    #[cfg(feature = "websocket")]
    pub ws: Option<WsFunctions>,
    /// The raw connection's calls.
    #[cfg(feature = "websocket")]
    pub raw: Option<RawFunctions>,
    _library: Library,
}

/// Looks `name` up in `library` as a function pointer of type `F`.
///
/// # Safety
/// `F` must be the symbol's C signature as an `unsafe extern "C" fn`.
unsafe fn function<F: Copy>(library: &Library, name: &CStr) -> Result<F, String> {
    let p = library.symbol(name).ok_or_else(|| format!("libcurl has no {}", name.to_string_lossy()))?;
    debug_assert_eq!(std::mem::size_of::<F>(), std::mem::size_of::<*mut c_void>());
    // SAFETY: the caller says `F` is the symbol's signature, a function pointer as big as `p`.
    Ok(unsafe { std::mem::transmute_copy::<*mut c_void, F>(&p) })
}

/// Looks `name` up in `library` as a function pointer of type `F`, if it is there.
///
/// # Safety
/// As [`function`]'s.
#[cfg(feature = "websocket")]
unsafe fn optional<F: Copy>(library: &Library, name: &CStr) -> Option<F> {
    // SAFETY: the caller's.
    unsafe { function(library, name) }.ok()
}

impl Lib {
    fn load() -> Result<Lib, String> {
        let library = Library::open(&["libcurl.so.4", "libcurl-gnutls.so.4", "libcurl.so"])?;
        let l = &library;
        // SAFETY: each `function` call's type is curl.h's (easy.h's) signature of its symbol, as `Functions`
        // declares it: CURLcode, CURLoption, CURLINFO and CURLversion are C enums (ints), the handle a pointer.
        let f = unsafe {
            Functions {
                global_init: function(l, c"curl_global_init")?,
                version_info: function(l, c"curl_version_info")?,
                easy_init: function(l, c"curl_easy_init")?,
                easy_setopt: function(l, c"curl_easy_setopt")?,
                easy_perform: function(l, c"curl_easy_perform")?,
                easy_getinfo: function(l, c"curl_easy_getinfo")?,
                easy_cleanup: function(l, c"curl_easy_cleanup")?,
                easy_strerror: function(l, c"curl_easy_strerror")?,
                slist_append: function(l, c"curl_slist_append")?,
                slist_free_all: function(l, c"curl_slist_free_all")?,
            }
        };
        // Once for the process, before any transfer: the OnceLock this runs in makes it once.
        // SAFETY: a plain call with curl.h's flags; nothing else uses libcurl yet (the lock is held).
        let code = unsafe { (f.global_init)(GLOBAL_DEFAULT) };
        if code != OK {
            return Err(format!("curl_global_init failed ({code})"));
        }
        // SAFETY: curl_version_info returns a pointer to a static struct of libcurl's (CURLVERSION_FIRST: 0), whose
        // first fields are `VersionInfo`'s; its version string is static and NUL-terminated.
        let (version, features) = unsafe {
            let info = (f.version_info)(0);
            if info.is_null() || (*info).version.is_null() {
                (String::new(), 0)
            } else {
                (CStr::from_ptr((*info).version).to_string_lossy().into_owned(), (*info).features)
            }
        };
        // SAFETY: as above, its protocols' names likewise: static, NUL-terminated, the array ended by a null. Each
        // type is websockets.h's or easy.h's signature of its symbol, as `WsFunctions` and `RawFunctions` declare
        // them (CURLcode an int, curl_off_t 64 bits, the flags an unsigned int).
        #[cfg(feature = "websocket")]
        let (ws, raw) = unsafe {
            let info = (f.version_info)(0);
            let mut protocols = Vec::new();
            let mut p = if info.is_null() { std::ptr::null() } else { (*info).protocols };
            while !p.is_null() && !(*p).is_null() {
                protocols.push(CStr::from_ptr(*p).to_string_lossy().into_owned());
                p = p.add(1);
            }
            let ws = match (optional(l, c"curl_ws_recv"), optional(l, c"curl_ws_send")) {
                (Some(recv), Some(send)) if protocols.iter().any(|p| p == "ws") => Some(WsFunctions { recv, send }),
                _ => None,
            };
            let raw = match (optional(l, c"curl_easy_send"), optional(l, c"curl_easy_recv")) {
                (Some(send), Some(recv)) => Some(RawFunctions { send, recv }),
                _ => None,
            };
            (ws, raw)
        };
        Ok(Lib {
            f,
            version,
            http2: features & VERSION_HTTP2 != 0,
            http3: features & VERSION_HTTP3 != 0,
            #[cfg(feature = "websocket")]
            ws,
            #[cfg(feature = "websocket")]
            raw,
            _library: library,
        })
    }

    /// What libcurl says a code means.
    pub fn error(&self, code: c_int) -> String {
        // SAFETY: curl_easy_strerror returns a static C string for any code.
        let text = unsafe { (self.f.easy_strerror)(code) };
        if text.is_null() {
            return format!("libcurl error {code}");
        }
        // SAFETY: not null: a static, NUL-terminated string.
        unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
    }
}

/// libcurl, loaded once; why not if it can't be had.
pub(super) fn lib() -> Result<&'static Lib, String> {
    static LIB: OnceLock<Result<Lib, String>> = OnceLock::new();
    LIB.get_or_init(Lib::load).as_ref().map_err(Clone::clone)
}

/// An easy handle, cleaned up when dropped.
pub(super) struct Easy<'a> {
    pub lib: &'a Lib,
    pub raw: Ptr,
}

impl Drop for Easy<'_> {
    fn drop(&mut self) {
        // SAFETY: the handle from curl_easy_init, cleaned up once, no transfer running on it.
        unsafe { (self.lib.f.easy_cleanup)(self.raw) };
    }
}

impl<'a> Easy<'a> {
    /// A new handle.
    pub fn new(lib: &'a Lib) -> Result<Easy<'a>, String> {
        // SAFETY: a plain call; libcurl is initialized (lib()).
        let raw = unsafe { (lib.f.easy_init)() };
        if raw.is_null() { Err("curl_easy_init failed".into()) } else { Ok(Easy { lib, raw }) }
    }

    /// Sets a `long` option.
    pub fn long(&self, option: c_int, value: c_long) -> Result<(), String> {
        // SAFETY: the handle is valid; `option` is a CURLOPTTYPE_LONG one, which takes a `long`.
        self.check(unsafe { (self.lib.f.easy_setopt)(self.raw, option, value) })
    }

    /// Sets a `curl_off_t` option.
    pub fn off_t(&self, option: c_int, value: OffT) -> Result<(), String> {
        // SAFETY: the handle is valid; `option` is a CURLOPTTYPE_OFF_T one, which takes a `curl_off_t`.
        self.check(unsafe { (self.lib.f.easy_setopt)(self.raw, option, value) })
    }

    /// Sets a string option (libcurl copies the string).
    pub fn string(&self, option: c_int, value: &CStr) -> Result<(), String> {
        // SAFETY: the handle is valid; `option` is a CURLOPTTYPE_STRINGPOINT one, which takes a C string and copies
        // it (curl_easy_setopt's "the application does not have to keep the string around").
        self.check(unsafe { (self.lib.f.easy_setopt)(self.raw, option, value.as_ptr()) })
    }

    /// Sets a pointer option.
    ///
    /// # Safety
    /// `value` must be what `option` takes, alive and as libcurl may use it for as long as the handle uses it.
    pub unsafe fn pointer(&self, option: c_int, value: *const c_void) -> Result<(), String> {
        // SAFETY: the handle is valid; the caller says `value` is right for `option`.
        self.check(unsafe { (self.lib.f.easy_setopt)(self.raw, option, value) })
    }

    /// A `long` info of the transfer.
    pub fn info_long(&self, info: c_int) -> Option<c_long> {
        let mut value: c_long = 0;
        // SAFETY: a CURLINFO_LONG info writes a `long` through the pointer, which points at `value`.
        let code = unsafe { (self.lib.f.easy_getinfo)(self.raw, info, &raw mut value) };
        (code == OK).then_some(value)
    }

    /// The connection's socket (`CURLINFO_ACTIVESOCKET`, else `CURLINFO_LASTSOCKET` on a libcurl before 7.45).
    #[cfg(feature = "websocket")]
    pub fn info_socket(&self) -> Option<c_int> {
        // (curl_socket_t is an int on Linux)
        let mut socket: c_int = -1;
        // SAFETY: CURLINFO_ACTIVESOCKET writes a curl_socket_t through the pointer, which points at `socket`.
        let code = unsafe { (self.lib.f.easy_getinfo)(self.raw, INFO_ACTIVESOCKET, &raw mut socket) };
        if code == OK && socket >= 0 {
            return Some(socket);
        }
        self.info_long(INFO_LASTSOCKET).and_then(|s| c_int::try_from(s).ok()).filter(|&s| s >= 0)
    }

    /// A `double` info of the transfer.
    pub fn info_double(&self, info: c_int) -> Option<f64> {
        let mut value: c_double = 0.0;
        // SAFETY: a CURLINFO_DOUBLE info writes a `double` through the pointer, which points at `value`.
        let code = unsafe { (self.lib.f.easy_getinfo)(self.raw, info, &raw mut value) };
        (code == OK).then_some(value)
    }

    /// Runs the transfer set up.
    ///
    /// # Safety
    /// Every pointer set on the handle (callbacks' data, buffers, lists) must be alive and untouched by anything
    /// else until it returns.
    pub unsafe fn perform(&self) -> c_int {
        // SAFETY: the caller says the handle's pointers are alive.
        unsafe { (self.lib.f.easy_perform)(self.raw) }
    }

    pub fn check(&self, code: c_int) -> Result<(), String> {
        if code == OK { Ok(()) } else { Err(self.lib.error(code)) }
    }
}

/// A curl string list (request headers), freed when dropped.
pub(super) struct HeaderList<'a> {
    lib: &'a Lib,
    pub raw: Ptr,
}

impl Drop for HeaderList<'_> {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            // SAFETY: the list curl_slist_append made, freed once (after the handle using it is cleaned up).
            unsafe { (self.lib.f.slist_free_all)(self.raw) };
        }
    }
}

impl<'a> HeaderList<'a> {
    /// `lines` (`Name: value`, or `Name:` to send none of a header libcurl adds) as a list.
    pub fn new(lib: &'a Lib, lines: &[String]) -> Result<HeaderList<'a>, String> {
        let mut list = HeaderList { lib, raw: std::ptr::null_mut() };
        for line in lines {
            let line = CString::new(line.as_str()).map_err(|_| "a NUL in a header".to_string())?;
            // SAFETY: curl_slist_append copies the string; the list (null at first) is the one it returned before.
            let next = unsafe { (lib.f.slist_append)(list.raw, line.as_ptr()) };
            if next.is_null() {
                return Err("curl_slist_append failed".into());
            }
            list.raw = next;
        }
        Ok(list)
    }
}
