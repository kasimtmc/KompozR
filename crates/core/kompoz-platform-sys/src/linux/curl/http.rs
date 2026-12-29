//! [`http_execute`](crate::http::http_execute) on Linux: each hop one easy transfer of libcurl's (redirects followed
//! by the core's [`redirect`](crate::http::redirect) rules, never by libcurl), its head told as its header lines end,
//! its body handed over from the write callback, a streamed body read by the read callback, progress, cancel and the
//! whole exchange's deadline and a stall (no byte either way once connected) from the transfer-info callback (about
//! once a second while nothing moves), the connect timeout libcurl's. libcurl's cookie engine is
//! never started (no `CURLOPT_COOKIEFILE`): cookies are kompoz-http's.

#![allow(unsafe_code)]

use super::ffi::{self, Easy, HeaderList, OffT, Ptr, ReadFn, WriteFn, XferInfoFn};
use crate::http::head::{HeaderLines, make_head, status_line};
use crate::http::{
    HttpBodyReader, HttpError, HttpExchange, HttpMethod, HttpRequest, HttpRequestBody, HttpVersion, redirect,
};
use std::ffi::{CStr, CString, c_char, c_int, c_long};
use std::time::{Duration, Instant};

/// `request` through libcurl, its redirects followed hop by hop.
pub(crate) fn execute(request: HttpRequest<'_>, exchange: &mut dyn HttpExchange) -> Result<(), HttpError> {
    let lib = ffi::lib().map_err(|why| HttpError::NoClient(format!("libcurl can't be loaded ({why})")))?;
    redirect::follow(request, exchange, &mut |hop, exchange| one(lib, hop, exchange))
}

/// What a transfer's callbacks share (on the thread running curl_easy_perform, one callback at a time).
struct Transfer<'t, 'r> {
    exchange: &'t mut dyn HttpExchange,
    url: &'t str,
    /// The current response's status line and header lines (a 1xx's are dropped as the final one starts).
    status: Option<(HttpVersion, u16, String)>,
    lines: HeaderLines,
    /// The body was decoded from its `Content-Encoding` (libcurl was asked to).
    decoded: bool,
    told: bool,
    /// The exchange ended on purpose (the head or the body not wanted).
    stopped: bool,
    cancelled: bool,
    timed_out: bool,
    deadline: Option<Instant>,
    read: Option<HttpBodyReader<'r>>,
    read_failed: Option<String>,
    /// A streamed body's bytes handed over so far (what was sent of it: libcurl's count has the chunks' framing).
    read_total: u64,
    upload_total: Option<u64>,
    uploaded: u64,
    /// The socket timeout: nothing moving either way for this long once connected.
    stall: Option<Duration>,
    /// When bytes last moved (none until connected), and the counts then.
    moved_at: Option<Instant>,
    counts: (OffT, OffT),
    stalled: bool,
    https: bool,
    easy: &'t Easy<'t>,
}

impl Transfer<'_, '_> {
    /// The head told once its lines ended (the final response's: not a 1xx).
    fn end_of_head(&mut self) {
        let Some((version, status, reason)) = self.status.take() else { return };
        if status < 200 {
            self.lines = HeaderLines::default();
            return;
        }
        let headers = std::mem::take(&mut self.lines.headers);
        let head = make_head(version, status, reason, headers, self.url.to_string(), self.decoded);
        self.told = true;
        if !self.exchange.on_head(&head) {
            self.stopped = true;
        }
    }
}

/// `CURLOPT_HEADERFUNCTION`: each line of each response's head (a status line starts one).
extern "C" fn header(data: *const c_char, size: usize, count: usize, t: Ptr) -> usize {
    let n = size.saturating_mul(count);
    if n == 0 || data.is_null() {
        return n;
    }
    // SAFETY: `t` is the `Transfer` given as CURLOPT_HEADERDATA, alive and only used by these callbacks (one at a
    // time) while curl_easy_perform runs on this thread.
    let t = unsafe { &mut *t.cast::<Transfer<'_, '_>>() };
    // SAFETY: libcurl hands `size * count` readable bytes at `data` for the call.
    let line = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(data.cast::<u8>(), n) }).into_owned();
    if let Some(status) = status_line(&line) {
        t.status = Some(status);
        t.lines = HeaderLines::default();
    } else if line.trim_end_matches(['\r', '\n']).is_empty() {
        t.end_of_head();
        if t.stopped {
            return 0;
        }
    } else {
        t.lines.push(&line);
    }
    n
}

/// `CURLOPT_WRITEFUNCTION`: the body's parts as they come.
extern "C" fn write(data: *const c_char, size: usize, count: usize, t: Ptr) -> usize {
    let n = size.saturating_mul(count);
    // SAFETY: `t` is the `Transfer` given as CURLOPT_WRITEDATA, as in `header`.
    let t = unsafe { &mut *t.cast::<Transfer<'_, '_>>() };
    if t.stopped {
        return 0;
    }
    if n == 0 || data.is_null() {
        return n;
    }
    // SAFETY: libcurl hands `size * count` readable bytes at `data` for the call.
    let part = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), n) };
    if t.exchange.on_data(part) {
        n
    } else {
        // (fewer than were handed over: libcurl ends the transfer)
        t.stopped = true;
        0
    }
}

/// `CURLOPT_READFUNCTION`: a streamed body's next part.
extern "C" fn read(buffer: *mut c_char, size: usize, count: usize, t: Ptr) -> usize {
    let n = size.saturating_mul(count);
    // SAFETY: `t` is the `Transfer` given as CURLOPT_READDATA, as in `header`.
    let t = unsafe { &mut *t.cast::<Transfer<'_, '_>>() };
    let Some(reader) = t.read.as_mut() else { return 0 };
    if n == 0 || buffer.is_null() {
        return 0;
    }
    // SAFETY: libcurl hands `size * count` writable bytes at `buffer` for the call.
    let part = unsafe { std::slice::from_raw_parts_mut(buffer.cast::<u8>(), n) };
    match reader(part) {
        Ok(k) => {
            let k = k.min(n);
            t.read_total += k as u64;
            k
        }
        Err(e) => {
            t.read_failed = Some(e.to_string());
            ffi::READFUNC_ABORT
        }
    }
}

/// `CURLOPT_XFERINFOFUNCTION`: called as the transfer goes (about once a second at least, while nothing moves too);
/// upload progress told, and not 0 ends it (given up, or the whole exchange's time is up).
extern "C" fn progress(t: Ptr, _: OffT, dlnow: OffT, ultotal: OffT, ulnow: OffT) -> c_int {
    // SAFETY: `t` is the `Transfer` given as CURLOPT_XFERINFODATA, as in `header`.
    let t = unsafe { &mut *t.cast::<Transfer<'_, '_>>() };
    let now = Instant::now();
    if let Some(stall) = t.stall {
        match t.moved_at {
            None => {
                let info = if t.https { ffi::INFO_APPCONNECT_TIME } else { ffi::INFO_CONNECT_TIME };
                if t.easy.info_double(info).is_some_and(|s| s > 0.0) {
                    t.moved_at = Some(now);
                    t.counts = (dlnow, ulnow);
                }
            }
            Some(_) if (dlnow, ulnow) != t.counts => {
                t.moved_at = Some(now);
                t.counts = (dlnow, ulnow);
            }
            Some(at) if now.duration_since(at) >= stall => {
                t.stalled = true;
                return 1;
            }
            Some(_) => {}
        }
    }
    let sent = if t.read.is_some() { t.read_total } else { u64::try_from(ulnow).unwrap_or(0) };
    if sent > t.uploaded {
        t.uploaded = sent;
        let total = t.upload_total.or(u64::try_from(ultotal).ok().filter(|&n| n > 0));
        t.exchange.on_upload(sent, total);
    }
    if t.exchange.cancelled() {
        t.cancelled = true;
        return 1;
    }
    if t.deadline.is_some_and(|d| now >= d) {
        t.timed_out = true;
        return 1;
    }
    0
}

/// One hop: the request sent as it is (no redirect followed), its answer told to `exchange`.
fn one(lib: &ffi::Lib, request: HttpRequest<'_>, exchange: &mut dyn HttpExchange) -> Result<(), HttpError> {
    let other = |why: String| HttpError::Other(why);
    let url = CString::new(request.url).map_err(|_| other("a NUL in the URL".into()))?;
    let has = |name: &str| request.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name));
    let mut lines: Vec<String> = request.headers.iter().map(|(k, v)| format!("{k}: {v}")).collect();
    // (no `Expect: 100-continue` wait before a body: the clients Ktor's engines are built on send none)
    if !has("expect") {
        lines.push("Expect:".into());
    }
    let (bytes, stream) = match request.body {
        HttpRequestBody::None => (None, None),
        HttpRequestBody::Bytes(b) => (Some(b), None),
        HttpRequestBody::Stream { length, read } => (None, Some((length, read))),
    };
    if let Some((None, _)) = &stream
        && !has("transfer-encoding")
    {
        lines.push("Transfer-Encoding: chunked".into());
    }
    let list = HeaderList::new(lib, &lines).map_err(other)?;
    let easy = Easy::new(lib).map_err(other)?;
    let decoded = !has("accept-encoding");
    let upload_total = bytes.map(|b| b.len() as u64).or(stream.as_ref().and_then(|(l, _)| *l));
    let (stream_length, reader) = match stream {
        Some((length, read)) => (Some(length), Some(read)),
        None => (None, None),
    };
    let mut t = Transfer {
        exchange,
        url: request.url,
        status: None,
        lines: HeaderLines::default(),
        decoded,
        told: false,
        stopped: false,
        cancelled: false,
        timed_out: false,
        deadline: request.request_timeout.map(|d| Instant::now() + d),
        read: reader,
        read_failed: None,
        read_total: 0,
        upload_total,
        uploaded: 0,
        stall: request.socket_timeout,
        moved_at: None,
        counts: (0, 0),
        stalled: false,
        https: request.url.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("https:")),
        easy: &easy,
    };
    let t_ptr: Ptr = (&raw mut t).cast();
    let mut error_text = [0 as c_char; ffi::ERROR_SIZE];
    let set = |r: Result<(), String>| r.map_err(other);
    set(easy.string(ffi::OPT_URL, &url))?;
    set(easy.long(ffi::OPT_NOSIGNAL, 1))?;
    set(easy.long(ffi::OPT_FOLLOWLOCATION, 0))?;
    if decoded {
        // (every encoding libcurl was built with, decoded as it comes: as the other platforms' clients do)
        set(easy.string(ffi::OPT_ACCEPT_ENCODING, c""))?;
    }
    if let Some(connect) = request.connect_timeout {
        set(easy.long(ffi::OPT_CONNECTTIMEOUT_MS, millis(connect)))?;
    }
    let method = &request.method;
    let custom = CString::new(method.as_str()).map_err(|_| other("a NUL in the method".into()))?;
    match (method, bytes, &stream_length) {
        (HttpMethod::Head, None, None) => set(easy.long(ffi::OPT_NOBODY, 1))?,
        (HttpMethod::Get, None, None) => set(easy.long(ffi::OPT_HTTPGET, 1))?,
        (_, Some(b), _) => {
            set(easy.long(ffi::OPT_POST, 1))?;
            set(easy.off_t(ffi::OPT_POSTFIELDSIZE_LARGE, b.len() as OffT))?;
            // SAFETY: CURLOPT_POSTFIELDS takes a pointer to the body's bytes, which libcurl doesn't copy: `b` is the
            // caller's, borrowed for this whole call (the transfer ends before it returns).
            set(unsafe { easy.pointer(ffi::OPT_POSTFIELDS, b.as_ptr().cast()) })?;
            if *method != HttpMethod::Post {
                set(easy.string(ffi::OPT_CUSTOMREQUEST, &custom))?;
            }
        }
        (_, None, Some(length)) => {
            set(easy.long(ffi::OPT_UPLOAD, 1))?;
            set(easy.off_t(ffi::OPT_INFILESIZE_LARGE, length.map_or(-1, |l| l as OffT)))?;
            // SAFETY: the read callback is curl_read_callback's type, handed `t` (alive until the transfer is over).
            unsafe {
                set(easy.pointer(ffi::OPT_READFUNCTION, read as ReadFn as *const _))?;
                set(easy.pointer(ffi::OPT_READDATA, t_ptr))?;
            }
            if *method != HttpMethod::Put {
                set(easy.string(ffi::OPT_CUSTOMREQUEST, &custom))?;
            }
        }
        (HttpMethod::Post, None, None) => {
            // (a POST without a body: `Content-Length: 0`)
            set(easy.long(ffi::OPT_POST, 1))?;
            set(easy.off_t(ffi::OPT_POSTFIELDSIZE_LARGE, 0))?;
            // SAFETY: an empty body: a pointer to a static empty C string, never freed.
            set(unsafe { easy.pointer(ffi::OPT_POSTFIELDS, c"".as_ptr().cast()) })?;
        }
        (_, None, None) => set(easy.string(ffi::OPT_CUSTOMREQUEST, &custom))?,
    }
    // SAFETY: CURLOPT_HTTPHEADER takes the list, alive until the handle is cleaned up (`list` is dropped after
    // `easy`, declared after it); CURLOPT_ERRORBUFFER a buffer of CURL_ERROR_SIZE bytes, alive as long; the
    // callbacks are curl's types (header, write, xferinfo), each handed `t`, alive until the transfer is over and
    // touched by nothing else while it runs.
    unsafe {
        if !list.raw.is_null() {
            set(easy.pointer(ffi::OPT_HTTPHEADER, list.raw))?;
        }
        set(easy.pointer(ffi::OPT_ERRORBUFFER, error_text.as_mut_ptr().cast()))?;
        set(easy.pointer(ffi::OPT_HEADERFUNCTION, header as WriteFn as *const _))?;
        set(easy.pointer(ffi::OPT_HEADERDATA, t_ptr))?;
        set(easy.pointer(ffi::OPT_WRITEFUNCTION, write as WriteFn as *const _))?;
        set(easy.pointer(ffi::OPT_WRITEDATA, t_ptr))?;
        set(easy.long(ffi::OPT_NOPROGRESS, 0))?;
        set(easy.pointer(ffi::OPT_XFERINFOFUNCTION, progress as XferInfoFn as *const _))?;
        set(easy.pointer(ffi::OPT_XFERINFODATA, t_ptr))?;
    }
    // SAFETY: the handle is set up; everything its options point at is alive and untouched here until it returns.
    let code = unsafe { easy.perform() };
    let told = t.told;
    // (a body of none, its head never ended by a blank line: an HTTP/0.9 or cut answer)
    if code == ffi::OK && !told && t.status.is_some() {
        t.end_of_head();
    }
    if t.stopped || (code == ffi::OK && t.told) {
        return Ok(());
    }
    if t.cancelled {
        return Err(HttpError::Cancelled);
    }
    if t.timed_out {
        return Err(HttpError::RequestTimeout);
    }
    if t.stalled {
        return Err(HttpError::SocketTimeout);
    }
    if let Some(why) = t.read_failed.take() {
        return Err(HttpError::Body(format!("the request body couldn't be read ({why})")));
    }
    if code == ffi::OK {
        return Err(HttpError::Other("no HTTP answer".into()));
    }
    // SAFETY: libcurl wrote a NUL-terminated message into the buffer (or left it zeroed).
    let detail = unsafe { CStr::from_ptr(error_text.as_ptr()) }.to_string_lossy().into_owned();
    let why = if detail.is_empty() { lib.error(code) } else { detail };
    Err(match code {
        // (libcurl's own timeout is only the connect timeout's: the stall and the whole are the callback's)
        ffi::E_OPERATION_TIMEDOUT => HttpError::ConnectTimeout,
        ffi::E_COULDNT_RESOLVE_PROXY
        | ffi::E_COULDNT_RESOLVE_HOST
        | ffi::E_COULDNT_CONNECT
        | ffi::E_SSL_CONNECT_ERROR
        | ffi::E_PEER_FAILED_VERIFICATION
        | ffi::E_SSL_CACERT_BADFILE => HttpError::Connect(why),
        ffi::E_PARTIAL_FILE
        | ffi::E_SEND_ERROR
        | ffi::E_RECV_ERROR
        | ffi::E_BAD_CONTENT_ENCODING
        | ffi::E_HTTP2_STREAM
        | ffi::E_WRITE_ERROR
        | ffi::E_ABORTED_BY_CALLBACK => HttpError::Body(why),
        ffi::E_UNSUPPORTED_PROTOCOL | ffi::E_URL_MALFORMAT => HttpError::Other(why),
        _ if !told && easy.info_long(ffi::INFO_RESPONSE_CODE).unwrap_or(0) == 0 => HttpError::Connect(why),
        _ => HttpError::Other(why),
    })
}

/// A duration in whole milliseconds (at least 1: 0 is libcurl's "no limit").
fn millis(d: std::time::Duration) -> c_long {
    c_long::try_from(d.as_millis().max(1)).unwrap_or(c_long::MAX)
}
