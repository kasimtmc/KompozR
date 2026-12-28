//! libcurl, loaded at run time (`dlopen` of libcurl.so.4: a binary that runs where it isn't installed, its images
//! from URLs then not loading), and the one transfer made with it: a GET. The only `unsafe` code of the
//! HTTP client, each block saying why it holds.

#![allow(unsafe_code)]

use crate::linux::sys::Library;
use std::ffi::{CStr, CString, c_char, c_int, c_long, c_void};
use std::sync::OnceLock;

type Ptr = *mut c_void;
/// `curl_off_t`: 64 bits on every Linux (`long` on LP64, `long long` on 32-bit targets).
type OffT = i64;

/// `CURLE_OK`.
const OK: c_int = 0;
/// `CURL_GLOBAL_DEFAULT` (`CURL_GLOBAL_ALL`: SSL and Win32's sockets).
const GLOBAL_DEFAULT: c_long = 3;
/// `CURLOPTTYPE_LONG`, `CURLOPTTYPE_OBJECTPOINT` (strings, data pointers), `CURLOPTTYPE_FUNCTIONPOINT`.
const OPT_LONG: c_int = 0;
const OPT_POINTER: c_int = 10000;
const OPT_FUNCTION: c_int = 20000;
/// The options set (curl.h's numbers).
const OPT_WRITEDATA: c_int = OPT_POINTER + 1;
const OPT_URL: c_int = OPT_POINTER + 2;
const OPT_WRITEFUNCTION: c_int = OPT_FUNCTION + 11;
const OPT_TIMEOUT: c_int = OPT_LONG + 13;
const OPT_NOPROGRESS: c_int = OPT_LONG + 43;
const OPT_FOLLOWLOCATION: c_int = OPT_LONG + 52;
const OPT_XFERINFODATA: c_int = OPT_POINTER + 57;
const OPT_NOSIGNAL: c_int = OPT_LONG + 99;
const OPT_XFERINFOFUNCTION: c_int = OPT_FUNCTION + 219;
const OPT_RANGE: c_int = OPT_POINTER + 7;
const OPT_HTTPHEADER: c_int = OPT_POINTER + 23;
const OPT_HEADERDATA: c_int = OPT_POINTER + 29;
const OPT_HEADERFUNCTION: c_int = OPT_FUNCTION + 79;
const OPT_CONNECTTIMEOUT: c_int = OPT_LONG + 78;
/// `CURLINFO_EFFECTIVE_URL` (`CURLINFO_STRING + 1`).
const INFO_EFFECTIVE_URL: c_int = 0x0010_0000 + 1;
/// `CURLINFO_RESPONSE_CODE` (`CURLINFO_LONG + 2`).
const INFO_RESPONSE_CODE: c_int = 0x0020_0000 + 2;

/// `curl_write_callback`.
type WriteFn = extern "C" fn(*const c_char, usize, usize, Ptr) -> usize;
/// `curl_xferinfo_callback`.
type XferInfoFn = extern "C" fn(Ptr, OffT, OffT, OffT, OffT) -> c_int;

/// The functions used, looked up once.
struct Functions {
    global_init: unsafe extern "C" fn(c_long) -> c_int,
    easy_init: unsafe extern "C" fn() -> Ptr,
    easy_setopt: unsafe extern "C" fn(Ptr, c_int, ...) -> c_int,
    easy_perform: unsafe extern "C" fn(Ptr) -> c_int,
    easy_getinfo: unsafe extern "C" fn(Ptr, c_int, ...) -> c_int,
    easy_cleanup: unsafe extern "C" fn(Ptr),
    easy_strerror: unsafe extern "C" fn(c_int) -> *const c_char,
    slist_append: unsafe extern "C" fn(Ptr, *const c_char) -> Ptr,
    slist_free_all: unsafe extern "C" fn(Ptr),
}

/// The library, loaded and initialized, and its functions. Kept for the process's life (as linking it would be):
/// libcurl is never cleaned up globally.
struct Lib {
    f: Functions,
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

impl Lib {
    fn load() -> Result<Lib, String> {
        let library = Library::open(&["libcurl.so.4", "libcurl-gnutls.so.4", "libcurl.so"])?;
        let l = &library;
        // SAFETY: each `function` call's type is curl.h's (easy.h's) signature of its symbol, as `Functions`
        // declares it: CURLcode, CURLoption and CURLINFO are C enums (ints), the handle a pointer.
        let f = unsafe {
            Functions {
                global_init: function(l, c"curl_global_init")?,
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
        Ok(Lib { f, _library: library })
    }

    fn error(&self, code: c_int) -> String {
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
fn lib() -> Result<&'static Lib, String> {
    static LIB: OnceLock<Result<Lib, String>> = OnceLock::new();
    LIB.get_or_init(Lib::load).as_ref().map_err(Clone::clone)
}

/// Whether libcurl could be loaded (why not if not).
pub(super) fn load() -> Result<(), String> {
    lib().map(|_| ())
}

/// What a transfer's callbacks are handed: the body as it comes, and what says to give up.
struct Sink {
    body: Vec<u8>,
    /// The most of the body kept; the transfer is given up where more comes.
    limit: usize,
    cut: bool,
    cancelled: fn() -> bool,
}

/// `CURLOPT_WRITEFUNCTION`: the body's bytes as they come, kept.
extern "C" fn write(data: *const c_char, size: usize, count: usize, sink: Ptr) -> usize {
    let n = size.saturating_mul(count);
    if n == 0 || data.is_null() {
        return n;
    }
    // SAFETY: `sink` is the `Sink` given as CURLOPT_WRITEDATA, alive and not otherwise used while
    // curl_easy_perform runs (which is when this is called, on the thread that called it).
    let sink = unsafe { &mut *sink.cast::<Sink>() };
    // SAFETY: libcurl hands `size * count` readable bytes at `data` for the call.
    let part = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), n) };
    let kept = n.min(sink.limit.saturating_sub(sink.body.len()));
    sink.body.extend_from_slice(&part[..kept]);
    sink.cut = kept < n;
    // (fewer than were handed over: libcurl ends the transfer)
    kept
}

/// `CURLOPT_XFERINFOFUNCTION`: called as the transfer goes (about once a second at least, while nothing comes too);
/// not 0 aborts it (the app is quitting).
extern "C" fn progress(sink: Ptr, _: OffT, _: OffT, _: OffT, _: OffT) -> c_int {
    // SAFETY: `sink` is the `Sink` given as CURLOPT_XFERINFODATA, alive while curl_easy_perform runs; only its
    // `cancelled` is read (the write callback is never running at the same time: one thread).
    let cancelled = unsafe { (*sink.cast::<Sink>()).cancelled };
    c_int::from(cancelled())
}

/// What a GET came to: the response's status (the last one, redirects followed) and its body.
pub struct Response {
    pub status: i64,
    pub body: Vec<u8>,
}

/// An easy handle, cleaned up when dropped.
struct Easy<'a> {
    lib: &'a Lib,
    raw: Ptr,
}

impl Drop for Easy<'_> {
    fn drop(&mut self) {
        // SAFETY: the handle from curl_easy_init, cleaned up once, no transfer running on it.
        unsafe { (self.lib.f.easy_cleanup)(self.raw) };
    }
}

impl Easy<'_> {
    /// Sets a `long` option.
    fn long(&self, option: c_int, value: c_long) -> Result<(), String> {
        // SAFETY: the handle is valid; `option` is a CURLOPTTYPE_LONG one, which takes a `long`.
        self.check(unsafe { (self.lib.f.easy_setopt)(self.raw, option, value) })
    }

    fn check(&self, code: c_int) -> Result<(), String> {
        if code == OK { Ok(()) } else { Err(self.lib.error(code)) }
    }
}

/// A GET of `url`: redirects followed, 30 seconds at most in all, no signals
/// (it runs on a worker thread), the body gathered, given up when `cancelled` says so. Its status and body; why not
/// if the transfer failed (no libcurl, no connection, timed out, given up).
pub(super) fn get(url: &str, cancelled: fn() -> bool) -> Result<Response, String> {
    let lib = lib()?;
    let url = CString::new(url).map_err(|_| "a NUL in the URL".to_string())?;
    // SAFETY: a plain call; libcurl is initialized (lib()).
    let raw = unsafe { (lib.f.easy_init)() };
    if raw.is_null() {
        return Err("curl_easy_init failed".into());
    }
    let easy = Easy { lib, raw };
    let mut sink = Sink { body: Vec::new(), limit: usize::MAX, cut: false, cancelled };
    let sink_ptr: Ptr = (&raw mut sink).cast();
    // SAFETY: the handle is valid; CURLOPT_URL takes a C string, which libcurl copies (and `url` outlives the
    // transfer anyway).
    easy.check(unsafe { (lib.f.easy_setopt)(raw, OPT_URL, url.as_ptr()) })?;
    easy.long(OPT_FOLLOWLOCATION, 1)?;
    easy.long(OPT_TIMEOUT, 30)?;
    easy.long(OPT_NOSIGNAL, 1)?;
    // SAFETY: the handle is valid; CURLOPT_WRITEFUNCTION takes a curl_write_callback, which `write` is, and
    // CURLOPT_WRITEDATA the pointer handed to it: `sink`, which lives until the transfer is over (below).
    unsafe {
        easy.check((lib.f.easy_setopt)(raw, OPT_WRITEFUNCTION, write as WriteFn))?;
        easy.check((lib.f.easy_setopt)(raw, OPT_WRITEDATA, sink_ptr))?;
    }
    easy.long(OPT_NOPROGRESS, 0)?;
    // SAFETY: as above: `progress` is a curl_xferinfo_callback, handed `sink`.
    unsafe {
        easy.check((lib.f.easy_setopt)(raw, OPT_XFERINFOFUNCTION, progress as XferInfoFn))?;
        easy.check((lib.f.easy_setopt)(raw, OPT_XFERINFODATA, sink_ptr))?;
    }
    // SAFETY: the handle is set up; the callbacks' `sink` is alive and untouched here until it returns.
    easy.check(unsafe { (lib.f.easy_perform)(raw) })?;
    let mut status: c_long = 0;
    // SAFETY: CURLINFO_RESPONSE_CODE writes a `long` through the pointer, which points at `status`.
    easy.check(unsafe { (lib.f.easy_getinfo)(raw, INFO_RESPONSE_CODE, &raw mut status) })?;
    drop(easy);
    // (`long` is 32 bits on 32-bit targets: the conversion is a no-op only on 64-bit ones.)
    #[allow(clippy::useless_conversion)]
    let status = i64::from(status);
    Ok(Response { status, body: sink.body })
}

/// What a request came to: the last response's status, its headers (names lowercase) and body, and the URL it
/// answered for (redirects followed).
pub struct FullResponse {
    pub status: i64,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub url: String,
}

/// `CURLOPT_HEADERFUNCTION`: each response header line, kept (a status line starts them over: a redirect's).
extern "C" fn header(data: *const c_char, size: usize, count: usize, lines: Ptr) -> usize {
    let n = size.saturating_mul(count);
    if n == 0 || data.is_null() {
        return n;
    }
    // SAFETY: `lines` is the `Vec` given as CURLOPT_HEADERDATA, alive and only used here while curl_easy_perform runs
    // on this thread.
    let lines = unsafe { &mut *lines.cast::<Vec<(String, String)>>() };
    // SAFETY: libcurl hands `size * count` readable bytes at `data` for the call.
    let line = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(data.cast::<u8>(), n) }).into_owned();
    if line.starts_with("HTTP/") {
        lines.clear();
    } else if let Some((k, v)) = line.split_once(':') {
        lines.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
    }
    n
}

/// A curl string list (request headers), freed when dropped.
struct HeaderList<'a> {
    lib: &'a Lib,
    raw: Ptr,
}

impl Drop for HeaderList<'_> {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            // SAFETY: the list curl_slist_append made, freed once (after the handle using it is cleaned up).
            unsafe { (self.lib.f.slist_free_all)(self.raw) };
        }
    }
}

/// A GET of `url` with `headers` (`Name: value` each), `range` (`a-b`, or `a-`) of it when given: redirects followed,
/// 15 seconds to connect, `timeout` seconds in all, no signals, given up when `cancelled` says so, ended once `limit`
/// bytes of the body came.
pub(super) fn request(
    url: &str,
    headers: &[(String, String)],
    range: Option<&str>,
    limit: usize,
    timeout: c_long,
    cancelled: fn() -> bool,
) -> Result<FullResponse, String> {
    let lib = lib()?;
    let url_c = CString::new(url).map_err(|_| "a NUL in the URL".to_string())?;
    let mut names = HeaderList { lib, raw: std::ptr::null_mut() };
    for (name, value) in headers {
        let line = CString::new(format!("{name}: {value}")).map_err(|_| "a NUL in a header".to_string())?;
        // SAFETY: curl_slist_append copies the string; the list (null at first) is the one it returned before.
        let next = unsafe { (lib.f.slist_append)(names.raw, line.as_ptr()) };
        if next.is_null() {
            return Err("curl_slist_append failed".into());
        }
        names.raw = next;
    }
    // SAFETY: a plain call; libcurl is initialized (lib()).
    let raw = unsafe { (lib.f.easy_init)() };
    if raw.is_null() {
        return Err("curl_easy_init failed".into());
    }
    let easy = Easy { lib, raw };
    let range_c = range.map(CString::new).transpose().map_err(|_| "a NUL in the range".to_string())?;
    let mut sink = Sink { body: Vec::new(), limit, cut: false, cancelled };
    let sink_ptr: Ptr = (&raw mut sink).cast();
    let mut lines: Vec<(String, String)> = Vec::new();
    let lines_ptr: Ptr = (&raw mut lines).cast();
    // SAFETY: the handle is valid; string options take C strings, which libcurl copies (and they outlive the
    // transfer anyway); CURLOPT_HTTPHEADER takes the list, alive until the handle is cleaned up (`names` is dropped
    // after `easy`, which is declared after it).
    unsafe {
        easy.check((lib.f.easy_setopt)(raw, OPT_URL, url_c.as_ptr()))?;
        if !names.raw.is_null() {
            easy.check((lib.f.easy_setopt)(raw, OPT_HTTPHEADER, names.raw))?;
        }
        if let Some(r) = &range_c {
            easy.check((lib.f.easy_setopt)(raw, OPT_RANGE, r.as_ptr()))?;
        }
    }
    easy.long(OPT_FOLLOWLOCATION, 1)?;
    easy.long(OPT_TIMEOUT, timeout)?;
    easy.long(OPT_CONNECTTIMEOUT, 15)?;
    easy.long(OPT_NOSIGNAL, 1)?;
    // SAFETY: the callbacks are curl's types (write, header, xferinfo), each handed a pointer to what it fills, all
    // alive until the transfer is over and touched by nothing else while it runs.
    unsafe {
        easy.check((lib.f.easy_setopt)(raw, OPT_WRITEFUNCTION, write as WriteFn))?;
        easy.check((lib.f.easy_setopt)(raw, OPT_WRITEDATA, sink_ptr))?;
        easy.check((lib.f.easy_setopt)(raw, OPT_HEADERFUNCTION, header as WriteFn))?;
        easy.check((lib.f.easy_setopt)(raw, OPT_HEADERDATA, lines_ptr))?;
    }
    easy.long(OPT_NOPROGRESS, 0)?;
    // SAFETY: as above.
    unsafe {
        easy.check((lib.f.easy_setopt)(raw, OPT_XFERINFOFUNCTION, progress as XferInfoFn))?;
        easy.check((lib.f.easy_setopt)(raw, OPT_XFERINFODATA, sink_ptr))?;
    }
    // SAFETY: the handle is set up; the callbacks' data are alive and untouched here until it returns.
    let performed = unsafe { (lib.f.easy_perform)(raw) };
    if !sink.cut {
        easy.check(performed)?;
    }
    let mut status: c_long = 0;
    // SAFETY: CURLINFO_RESPONSE_CODE writes a `long` through the pointer, which points at `status`.
    easy.check(unsafe { (lib.f.easy_getinfo)(raw, INFO_RESPONSE_CODE, &raw mut status) })?;
    let mut effective: *const c_char = std::ptr::null();
    // SAFETY: CURLINFO_EFFECTIVE_URL writes a `char *` owned by the handle, valid until it's cleaned up (read here,
    // before `easy` drops).
    let final_url = match unsafe { (lib.f.easy_getinfo)(raw, INFO_EFFECTIVE_URL, &raw mut effective) } {
        OK if !effective.is_null() => {
            // SAFETY: not null: a NUL-terminated string of the handle's.
            unsafe { CStr::from_ptr(effective) }.to_string_lossy().into_owned()
        }
        _ => url.to_string(),
    };
    drop(easy);
    drop(names);
    // (`long` is 32 bits on 32-bit targets: the conversion is a no-op only on 64-bit ones.)
    #[allow(clippy::useless_conversion)]
    let status = i64::from(status);
    Ok(FullResponse { status, headers: lines, body: sink.body, url: final_url })
}

/// `CURLOPT_LOW_SPEED_LIMIT`, `CURLOPT_LOW_SPEED_TIME`: a transfer slower than the limit (bytes a second) for that
/// many seconds fails (a stream that stalls: a read timing out).
const OPT_LOW_SPEED_LIMIT: c_int = OPT_LONG + 19;
const OPT_LOW_SPEED_TIME: c_int = OPT_LONG + 20;

/// What a streamed transfer's callbacks are handed: the last response's status and headers as they come, and the
/// caller's callbacks (its head told once, before the first bytes of the body).
struct Streaming<'a> {
    status: i64,
    lines: Vec<(String, String)>,
    told: bool,
    /// The head refused, or the body: the transfer ended on purpose.
    stopped: bool,
    on_head: &'a mut dyn FnMut(i64, &[(String, String)]) -> bool,
    on_data: &'a mut dyn FnMut(&[u8]) -> bool,
    cancelled: &'a dyn Fn() -> bool,
}

impl Streaming<'_> {
    /// Tells the head once; whether the body is wanted.
    fn tell_head(&mut self) -> bool {
        if !self.told {
            self.told = true;
            if !(self.on_head)(self.status, &self.lines) {
                self.stopped = true;
            }
        }
        !self.stopped
    }
}

/// `CURLOPT_HEADERFUNCTION` of a streamed transfer: each header line of each response (a status line starts them
/// over: a redirect's).
extern "C" fn stream_header(data: *const c_char, size: usize, count: usize, s: Ptr) -> usize {
    let n = size.saturating_mul(count);
    if n == 0 || data.is_null() {
        return n;
    }
    // SAFETY: `s` is the `Streaming` given as CURLOPT_HEADERDATA, alive and only used by these callbacks while
    // curl_easy_perform runs on this thread.
    let s = unsafe { &mut *s.cast::<Streaming<'_>>() };
    // SAFETY: libcurl hands `size * count` readable bytes at `data` for the call.
    let line = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(data.cast::<u8>(), n) }).into_owned();
    if line.starts_with("HTTP/") {
        s.lines.clear();
        s.status = line.split(' ').nth(1).and_then(|c| c.trim().parse().ok()).unwrap_or(0);
    } else if let Some((k, v)) = line.split_once(':') {
        s.lines.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
    }
    n
}

/// `CURLOPT_WRITEFUNCTION` of a streamed transfer: the head told before the body's first bytes, then each part.
extern "C" fn stream_write(data: *const c_char, size: usize, count: usize, s: Ptr) -> usize {
    let n = size.saturating_mul(count);
    // SAFETY: `s` is the `Streaming` given as CURLOPT_WRITEDATA, as in `stream_header`.
    let s = unsafe { &mut *s.cast::<Streaming<'_>>() };
    if !s.tell_head() {
        return 0;
    }
    if n == 0 || data.is_null() {
        return n;
    }
    // SAFETY: libcurl hands `size * count` readable bytes at `data` for the call.
    let part = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), n) };
    if (s.on_data)(part) {
        n
    } else {
        // (fewer than were handed over: libcurl ends the transfer)
        s.stopped = true;
        0
    }
}

/// `CURLOPT_XFERINFOFUNCTION` of a streamed transfer: not 0 aborts it (its caller gave up).
extern "C" fn stream_progress(s: Ptr, _: OffT, _: OffT, _: OffT, _: OffT) -> c_int {
    // SAFETY: `s` is the `Streaming` given as CURLOPT_XFERINFODATA; only its `cancelled` is read (no other callback
    // runs at the same time: one thread).
    let cancelled = unsafe { (*s.cast::<Streaming<'_>>()).cancelled };
    c_int::from(cancelled())
}

/// A GET of `url` with `headers` (`Name: value` each) and no range, its body read as it arrives: redirects followed,
/// 15 seconds to connect, no time limit on the whole (a live stream's lasts as long as it plays) but none of
/// `stall` seconds without a byte, no signals; `on_head` told the last response's status and headers (names
/// lowercase) before its body (false: the body isn't wanted), `on_data` each part of the body (false: no more is),
/// given up when `cancelled` says so. Ok once the body ended or a callback stopped it; why not if the transfer
/// failed.
pub(super) fn stream(
    url: &str,
    headers: &[(String, String)],
    stall: c_long,
    on_head: &mut dyn FnMut(i64, &[(String, String)]) -> bool,
    on_data: &mut dyn FnMut(&[u8]) -> bool,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    let lib = lib()?;
    let url_c = CString::new(url).map_err(|_| "a NUL in the URL".to_string())?;
    let mut names = HeaderList { lib, raw: std::ptr::null_mut() };
    for (name, value) in headers {
        let line = CString::new(format!("{name}: {value}")).map_err(|_| "a NUL in a header".to_string())?;
        // SAFETY: curl_slist_append copies the string; the list (null at first) is the one it returned before.
        let next = unsafe { (lib.f.slist_append)(names.raw, line.as_ptr()) };
        if next.is_null() {
            return Err("curl_slist_append failed".into());
        }
        names.raw = next;
    }
    // SAFETY: a plain call; libcurl is initialized (lib()).
    let raw = unsafe { (lib.f.easy_init)() };
    if raw.is_null() {
        return Err("curl_easy_init failed".into());
    }
    let easy = Easy { lib, raw };
    let mut s = Streaming { status: 0, lines: Vec::new(), told: false, stopped: false, on_head, on_data, cancelled };
    let s_ptr: Ptr = (&raw mut s).cast();
    // SAFETY: the handle is valid; the URL a C string libcurl copies; CURLOPT_HTTPHEADER takes the list, alive until
    // the handle is cleaned up (`names` is dropped after `easy`, which is declared after it).
    unsafe {
        easy.check((lib.f.easy_setopt)(raw, OPT_URL, url_c.as_ptr()))?;
        if !names.raw.is_null() {
            easy.check((lib.f.easy_setopt)(raw, OPT_HTTPHEADER, names.raw))?;
        }
    }
    easy.long(OPT_FOLLOWLOCATION, 1)?;
    easy.long(OPT_TIMEOUT, 0)?;
    easy.long(OPT_CONNECTTIMEOUT, 15)?;
    easy.long(OPT_LOW_SPEED_LIMIT, 1)?;
    easy.long(OPT_LOW_SPEED_TIME, stall)?;
    easy.long(OPT_NOSIGNAL, 1)?;
    // SAFETY: the callbacks are curl's types (write, header, xferinfo), each handed `s`, alive until the transfer is
    // over and touched by nothing else while it runs.
    unsafe {
        easy.check((lib.f.easy_setopt)(raw, OPT_WRITEFUNCTION, stream_write as WriteFn))?;
        easy.check((lib.f.easy_setopt)(raw, OPT_WRITEDATA, s_ptr))?;
        easy.check((lib.f.easy_setopt)(raw, OPT_HEADERFUNCTION, stream_header as WriteFn))?;
        easy.check((lib.f.easy_setopt)(raw, OPT_HEADERDATA, s_ptr))?;
    }
    easy.long(OPT_NOPROGRESS, 0)?;
    // SAFETY: as above.
    unsafe {
        easy.check((lib.f.easy_setopt)(raw, OPT_XFERINFOFUNCTION, stream_progress as XferInfoFn))?;
        easy.check((lib.f.easy_setopt)(raw, OPT_XFERINFODATA, s_ptr))?;
    }
    // SAFETY: the handle is set up; the callbacks' `s` is alive and untouched here until it returns.
    let performed = unsafe { (lib.f.easy_perform)(raw) };
    drop(easy);
    drop(names);
    if s.stopped {
        return Ok(());
    }
    if performed != OK {
        return Err(lib.error(performed));
    }
    // (a body of no bytes: its head told now)
    s.tell_head();
    Ok(())
}
