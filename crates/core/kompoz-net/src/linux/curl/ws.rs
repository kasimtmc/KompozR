//! [`ws_connect`](crate::websocket::ws_connect) on Linux: libcurl's WebSocket API where it has it (`curl_ws_recv`,
//! `curl_ws_send`, `CURLOPT_CONNECT_ONLY = 2`: libcurl does the handshake, the framing, the masks and the pongs),
//! else KompozR's framing ([`framed`](crate::websocket::framed)) over libcurl's raw connection
//! (`CURLOPT_CONNECT_ONLY = 1`, `curl_easy_send`/`curl_easy_recv`: the TCP and TLS connection, the proxy's tunnel and
//! the certificates stay libcurl's, the handshake is KompozR's). Either way the connection's socket is waited on
//! with `poll` between libcurl's non-blocking calls, the easy handle used by one thread at a time (a lock held for
//! each call only, so a send goes on while a receive waits), and a connection given up is shut down
//! (`shutdown(2)`: a wait on it ends at once; libcurl closes the socket as the handle goes).

#![allow(unsafe_code)]

use super::ffi::{self, Easy, HeaderList, OffT, Ptr, WriteFn, WsFrame, WsFunctions, XferInfoFn};
use crate::http::head::{HeaderLines, make_head, status_line};
use crate::http::url::Url;
use crate::websocket::frame::{self, Assembler, Frame, Opcode, Violation, codes};
use crate::websocket::framed::{self, Framed, Stream};
use crate::websocket::{
    CLOSE_WAIT, ConnectClock, PingDue, Pings, TICK, Transport, WsClientKind, WsConnection, WsError, WsEvent, WsMessage,
    WsRequest, handshake,
};
use kompoz_platform_sys::unix::sys::{PollFd, poll};
use std::ffi::{CStr, CString, c_char, c_int, c_long, c_uint, c_void};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Whether libcurl's own WebSocket API is used where it is there.
static API: AtomicBool = AtomicBool::new(true);

/// Whether libcurl's own WebSocket API is used where libcurl has it (true until said otherwise): false makes every
/// connection from now on KompozR's framing over libcurl's raw connection, as a libcurl without the API has it —
/// what the tests check that path with.
pub fn set_websocket_api(on: bool) {
    API.store(on, Ordering::SeqCst);
}

/// Whether this libcurl has the WebSocket API (loaded first; false without libcurl).
pub fn has_websocket_api() -> bool {
    ffi::lib().is_ok_and(|lib| lib.ws.is_some())
}

/// The most read at once.
const PART: usize = 64 * 1024;

/// An easy handle kept for a connection's life, and the header list it was set up with (dropped after it).
struct Handle {
    easy: Easy<'static>,
    _list: HeaderList<'static>,
}

// SAFETY: a libcurl easy handle may be used from any thread, one at a time: it is only reached through its
// connection's lock.
unsafe impl Send for Handle {}

/// What the connect's callbacks share (on the thread running curl_easy_perform).
struct Setup<'c> {
    cancelled: &'c dyn Fn() -> bool,
    clock: ConnectClock,
    was_cancelled: bool,
    timed_out: bool,
    /// The upgrade's answer, as its lines come (the WebSocket API's handshake).
    status: Option<(crate::http::HttpVersion, u16, String)>,
    lines: HeaderLines,
}

/// `CURLOPT_HEADERFUNCTION`: the upgrade's answer's lines.
extern "C" fn header(data: *const c_char, size: usize, count: usize, s: Ptr) -> usize {
    let n = size.saturating_mul(count);
    if n == 0 || data.is_null() {
        return n;
    }
    // SAFETY: `s` is the `Setup` given as CURLOPT_HEADERDATA, alive while curl_easy_perform runs on this thread (the
    // callback is taken off the handle before it goes).
    let s = unsafe { &mut *s.cast::<Setup<'_>>() };
    // SAFETY: libcurl hands `size * count` readable bytes at `data` for the call.
    let line = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(data.cast::<u8>(), n) }).into_owned();
    if let Some(status) = status_line(&line) {
        s.status = Some(status);
        s.lines = HeaderLines::default();
    } else {
        s.lines.push(&line);
    }
    n
}

/// `CURLOPT_XFERINFOFUNCTION`: the connect given up (cancelled, or its time is up).
extern "C" fn progress(s: Ptr, _: OffT, _: OffT, _: OffT, _: OffT) -> c_int {
    // SAFETY: `s` is the `Setup` given as CURLOPT_XFERINFODATA, as in `header`.
    let s = unsafe { &mut *s.cast::<Setup<'_>>() };
    match s.clock.check(s.cancelled) {
        Ok(()) => 0,
        Err(WsError::Cancelled) => {
            s.was_cancelled = true;
            1
        }
        Err(_) => {
            s.timed_out = true;
            1
        }
    }
}

/// A duration in whole milliseconds (at least 1: 0 is libcurl's "no limit").
fn millis(d: Duration) -> c_long {
    c_long::try_from(d.as_millis().max(1)).unwrap_or(c_long::MAX)
}

/// The connection made by libcurl (`connect_only`: 2 the WebSocket API's, its handshake done; 1 the raw
/// connection), with `lines` as its request headers: the handle and its socket, and the upgrade's answer's head
/// (the WebSocket API's).
fn open(
    lib: &'static ffi::Lib,
    target: &str,
    connect_only: c_long,
    lines: &[String],
    clock: ConnectClock,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Handle, c_int, Option<crate::http::HttpHead>), WsError> {
    let other = |why: String| WsError::Other(why);
    let url = CString::new(target).map_err(|_| other("a NUL in the URL".into()))?;
    let list = HeaderList::new(lib, lines).map_err(other)?;
    let easy = Easy::new(lib).map_err(other)?;
    let mut setup =
        Setup { cancelled, clock, was_cancelled: false, timed_out: false, status: None, lines: HeaderLines::default() };
    let s_ptr: Ptr = (&raw mut setup).cast();
    let mut error_text = [0 as c_char; ffi::ERROR_SIZE];
    let set = |r: Result<(), String>| r.map_err(other);
    set(easy.string(ffi::OPT_URL, &url))?;
    set(easy.long(ffi::OPT_NOSIGNAL, 1))?;
    set(easy.long(ffi::OPT_FOLLOWLOCATION, 0))?;
    set(easy.long(ffi::OPT_CONNECT_ONLY, connect_only))?;
    let secure = target.starts_with("wss:") || target.starts_with("https:");
    let protocols = match (connect_only, secure) {
        (2, true) => c"wss",
        (2, false) => c"ws",
        (_, true) => c"https",
        (_, false) => c"http",
    };
    // (CURLOPT_PROTOCOLS_STR is libcurl 7.85's: a raw connection on an older one goes without it, its URL checked)
    let restricted = easy.string(ffi::OPT_PROTOCOLS_STR, protocols);
    if connect_only == 2 {
        set(restricted)?;
    }
    if connect_only == 1 {
        // (the proxy's tunnel always, and HTTP/1.1 only — TLS's ALPN too: the upgrade is HTTP/1.1's)
        set(easy.long(ffi::OPT_HTTPPROXYTUNNEL, 1))?;
        set(easy.long(ffi::OPT_HTTP_VERSION, ffi::HTTP_VERSION_1_1))?;
    }
    if let Some(t) = clock.deadline.map(|d| d.saturating_duration_since(Instant::now())) {
        set(easy.long(ffi::OPT_CONNECTTIMEOUT_MS, millis(t)))?;
        set(easy.long(ffi::OPT_TIMEOUT_MS, millis(t)))?;
    }
    // SAFETY: CURLOPT_HTTPHEADER takes the list, alive as long as the handle (kept together in `Handle`, the list
    // dropped after); CURLOPT_ERRORBUFFER a buffer of CURL_ERROR_SIZE bytes and the callbacks' data `setup`, both
    // alive until perform returns, after which they are taken off the handle again (below).
    unsafe {
        if !list.raw.is_null() {
            set(easy.pointer(ffi::OPT_HTTPHEADER, list.raw))?;
        }
        set(easy.pointer(ffi::OPT_ERRORBUFFER, error_text.as_mut_ptr().cast()))?;
        set(easy.pointer(ffi::OPT_HEADERFUNCTION, header as WriteFn as *const _))?;
        set(easy.pointer(ffi::OPT_HEADERDATA, s_ptr))?;
        set(easy.long(ffi::OPT_NOPROGRESS, 0))?;
        set(easy.pointer(ffi::OPT_XFERINFOFUNCTION, progress as XferInfoFn as *const _))?;
        set(easy.pointer(ffi::OPT_XFERINFODATA, s_ptr))?;
    }
    // SAFETY: the handle is set up; everything its options point at is alive until it returns.
    let code = unsafe { easy.perform() };
    // SAFETY: the callbacks, their data and the error buffer taken off the handle: nothing of this call's is
    // pointed at once it returns.
    unsafe {
        let _ = easy.long(ffi::OPT_NOPROGRESS, 1);
        let _ = easy.pointer(ffi::OPT_XFERINFOFUNCTION, std::ptr::null());
        let _ = easy.pointer(ffi::OPT_XFERINFODATA, std::ptr::null());
        let _ = easy.pointer(ffi::OPT_HEADERFUNCTION, std::ptr::null());
        let _ = easy.pointer(ffi::OPT_HEADERDATA, std::ptr::null());
        let _ = easy.pointer(ffi::OPT_ERRORBUFFER, std::ptr::null());
    }
    let head = setup.status.take().map(|(version, status, reason)| {
        make_head(version, status, reason, std::mem::take(&mut setup.lines.headers), target.to_string(), false)
    });
    if code != ffi::OK {
        if setup.was_cancelled {
            return Err(WsError::Cancelled);
        }
        if setup.timed_out || code == ffi::E_OPERATION_TIMEDOUT {
            return Err(WsError::ConnectTimeout);
        }
        // SAFETY: libcurl wrote a NUL-terminated message into the buffer (or left it zeroed).
        let detail = unsafe { CStr::from_ptr(error_text.as_ptr()) }.to_string_lossy().into_owned();
        let why = if detail.is_empty() { lib.error(code) } else { detail };
        if let Some(head) = head.as_ref().filter(|h| h.status != 101) {
            return Err(WsError::Handshake { status: head.status, why });
        }
        return Err(match code {
            ffi::E_COULDNT_RESOLVE_PROXY
            | ffi::E_COULDNT_RESOLVE_HOST
            | ffi::E_COULDNT_CONNECT
            | ffi::E_SSL_CONNECT_ERROR
            | ffi::E_PEER_FAILED_VERIFICATION
            | ffi::E_SSL_CACERT_BADFILE => WsError::Connect(why),
            ffi::E_UNSUPPORTED_PROTOCOL | ffi::E_URL_MALFORMAT => WsError::Other(why),
            _ if head.is_some() => WsError::Handshake { status: 101, why },
            _ => WsError::Connect(why),
        });
    }
    let socket = easy.info_socket().ok_or_else(|| other("libcurl gave no socket for the connection".into()))?;
    Ok((Handle { easy, _list: list }, socket, head))
}

/// Waits until `socket` can be read (or written), `wait` at most: whether it can.
fn ready(socket: c_int, readable: bool, wait: Duration) -> io::Result<bool> {
    let mut fds = [if readable { PollFd::readable(socket) } else { PollFd::writable(socket) }];
    Ok(poll(&mut fds, Some(wait))? > 0 && fds[0].ready)
}

/// Ends the connection on `socket` (a wait on it ends; the socket stays libcurl's to close).
fn shut(socket: c_int) {
    // SAFETY: shutdown(2) of the connection's socket, which libcurl keeps open until the handle goes (after this).
    unsafe { libc::shutdown(socket, libc::SHUT_RDWR) };
}

/// `request` through libcurl: its WebSocket API where it has it (and the tests haven't turned it off), else the
/// raw connection with KompozR's framing; no libcurl: [`WsError::NoClient`].
pub(crate) fn connect(
    request: &WsRequest<'_>,
    url: &Url,
    cancelled: &dyn Fn() -> bool,
) -> Result<WsConnection, WsError> {
    let lib = ffi::lib().map_err(|why| WsError::NoClient(format!("libcurl can't be loaded ({why})")))?;
    match (&lib.ws, &lib.raw) {
        (Some(ws), _) if API.load(Ordering::SeqCst) => api_connect(lib, ws, request, url, cancelled),
        (_, Some(_)) => raw_connect(lib, request, url, cancelled),
        _ => Err(WsError::NoClient("libcurl has neither the WebSocket API nor curl_easy_send".into())),
    }
}

// ---- libcurl's WebSocket API -------------------------------------------------------------------------------------

/// What the receiving side keeps.
struct ApiReader {
    pings: Pings,
    assembler: Assembler,
    /// A control frame's payload so far (a close's, a pong's: libcurl may hand a frame over in parts).
    control: Vec<u8>,
    buffer: Vec<u8>,
}

/// A connection over libcurl's WebSocket API.
struct CurlWs {
    handle: Mutex<Handle>,
    socket: c_int,
    ws: &'static WsFunctions,
    lib: &'static ffi::Lib,
    reader: Mutex<ApiReader>,
    /// Held while a frame is sent (its parts never interleave with another's).
    writer: Mutex<()>,
    close_sent: Mutex<Option<Instant>>,
    over: AtomicBool,
    aborted: AtomicBool,
    max_message: usize,
}

fn api_connect(
    lib: &'static ffi::Lib,
    ws: &'static WsFunctions,
    request: &WsRequest<'_>,
    url: &Url,
    cancelled: &dyn Fn() -> bool,
) -> Result<WsConnection, WsError> {
    let mut lines: Vec<String> = request.headers.iter().map(|(k, v)| format!("{k}: {v}")).collect();
    // (no extension offered)
    lines.push("Sec-WebSocket-Extensions:".into());
    let (handle, socket, head) = open(lib, &url.to_string(), 2, &lines, ConnectClock::of(request), cancelled)?;
    let head = head.ok_or_else(|| WsError::Handshake { status: 0, why: "no answer to the upgrade".into() })?;
    if head.status != 101 {
        return Err(WsError::Handshake { status: head.status, why: "the server didn't switch protocols".into() });
    }
    let protocol = handshake::check_protocol(&head, &handshake::offered_protocols(request.headers))?;
    let transport = CurlWs {
        handle: Mutex::new(handle),
        socket,
        ws,
        lib,
        reader: Mutex::new(ApiReader {
            pings: Pings::of(request),
            assembler: Assembler::new(request.max_message_size),
            control: Vec::new(),
            buffer: vec![0u8; PART],
        }),
        writer: Mutex::new(()),
        close_sent: Mutex::new(None),
        over: AtomicBool::new(false),
        aborted: AtomicBool::new(false),
        max_message: request.max_message_size,
    };
    Ok(WsConnection::new(Box::new(transport), head, protocol, WsClientKind::Curl))
}

impl CurlWs {
    fn handle(&self) -> MutexGuard<'_, Handle> {
        self.handle.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn stopped(&self) -> WsError {
        if self.aborted.load(Ordering::SeqCst) { WsError::Cancelled } else { WsError::Closed }
    }

    fn failed(&self, code: c_int) -> WsError {
        if self.aborted.load(Ordering::SeqCst) {
            WsError::Cancelled
        } else if code == ffi::E_GOT_NOTHING {
            WsError::Lost("the connection ended without a close frame".into())
        } else {
            WsError::Lost(self.lib.error(code))
        }
    }

    /// One frame of `flags` sent whole: libcurl's calls made until all of it went, the socket waited on between.
    fn send_frame(&self, payload: &[u8], flags: c_int) -> Result<(), WsError> {
        let _held = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let mut at = 0;
        loop {
            if self.aborted.load(Ordering::SeqCst) {
                return Err(WsError::Cancelled);
            }
            let rest = &payload[at..];
            let mut sent = 0usize;
            let code = {
                let h = self.handle();
                // SAFETY: the connected handle (CONNECT_ONLY 2, its handshake done), used by this thread alone under
                // its lock; `rest` readable for its length; `sent` written.
                unsafe {
                    (self.ws.send)(
                        h.easy.raw,
                        rest.as_ptr().cast::<c_void>(),
                        rest.len(),
                        &mut sent,
                        0,
                        flags as c_uint,
                    )
                }
            };
            at += sent.min(rest.len());
            match code {
                ffi::OK if at >= payload.len() => return Ok(()),
                ffi::OK | ffi::E_AGAIN => {
                    let _ = ready(self.socket, false, TICK);
                }
                code => {
                    self.end();
                    return Err(self.failed(code));
                }
            }
        }
    }

    fn close_sent(&self) -> Option<Instant> {
        *self.close_sent.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The close frame sent once.
    fn send_close(&self, code: Option<u16>, reason: &str) {
        {
            let mut sent = self.close_sent.lock().unwrap_or_else(|e| e.into_inner());
            if sent.is_some() {
                return;
            }
            *sent = Some(Instant::now());
        }
        let _ = self.send_frame(&frame::close_payload(code, reason), ffi::WS_CLOSE);
    }

    fn end(&self) {
        self.over.store(true, Ordering::SeqCst);
        shut(self.socket);
    }

    /// Fails the connection for `v` (its close frame sent first).
    fn fail(&self, v: Violation) -> WsError {
        self.send_close(Some(v.code), &v.why);
        self.end();
        if v.code == codes::TOO_BIG { WsError::TooBig(self.max_message) } else { WsError::Protocol(v.why) }
    }

    /// One part of a frame received: the event it ends in, if it does.
    fn handle_part(
        &self,
        r: &mut ApiReader,
        flags: c_int,
        part: &[u8],
        last: bool,
    ) -> Result<Option<WsEvent>, WsError> {
        if flags & ffi::WS_CLOSE != 0 {
            r.control.extend_from_slice(part);
            if !last {
                return Ok(None);
            }
            let close = frame::parse_close(&std::mem::take(&mut r.control)).map_err(|v| self.fail(v))?;
            self.send_close(close.code, &close.reason);
            self.end();
            return Ok(Some(WsEvent::Closed(close)));
        }
        if flags & (ffi::WS_PING | ffi::WS_PONG) != 0 {
            // (a ping is answered by libcurl itself)
            if last && flags & ffi::WS_PONG != 0 {
                r.pings.pong();
            }
            return Ok(None);
        }
        let opcode = match (r.assembler.in_message(), flags & ffi::WS_BINARY != 0) {
            (true, _) => Opcode::Continuation,
            (false, true) => Opcode::Binary,
            (false, false) => Opcode::Text,
        };
        // (a frame handed over in parts is put together as fragments are: it ends with its last part, the message
        // with its final frame's)
        let fin = last && flags & ffi::WS_CONT == 0;
        match r.assembler.push(Frame { fin, opcode, payload: part.to_vec() }) {
            Ok(Some(message)) => Ok(Some(WsEvent::Message(message))),
            Ok(None) => Ok(None),
            Err(v) => Err(self.fail(v)),
        }
    }
}

impl Transport for CurlWs {
    fn send(&self, message: &WsMessage) -> Result<(), WsError> {
        if self.over.load(Ordering::SeqCst) || self.close_sent().is_some() {
            return Err(self.stopped());
        }
        match message {
            WsMessage::Text(text) => self.send_frame(text.as_bytes(), ffi::WS_TEXT),
            WsMessage::Binary(bytes) => self.send_frame(bytes, ffi::WS_BINARY),
        }
    }

    fn receive(&self) -> Result<WsEvent, WsError> {
        let mut guard = self.reader.lock().unwrap_or_else(|e| e.into_inner());
        let r = &mut *guard;
        loop {
            if self.over.load(Ordering::SeqCst) {
                return Err(self.stopped());
            }
            let mut got = 0usize;
            let mut meta: *const WsFrame = std::ptr::null();
            let received = {
                let h = self.handle();
                // SAFETY: the connected handle under its lock; the buffer writable for its length; `got` and `meta`
                // written (`meta` pointing at libcurl's frame, read before the lock goes).
                let code = unsafe {
                    (self.ws.recv)(h.easy.raw, r.buffer.as_mut_ptr().cast(), r.buffer.len(), &mut got, &mut meta)
                };
                // SAFETY: as above: libcurl's frame of this call, valid until the next call on the handle.
                let frame = (code == ffi::OK && !meta.is_null()).then(|| unsafe { ((*meta).flags, (*meta).bytesleft) });
                (code, frame)
            };
            match received {
                (ffi::OK, Some((flags, left))) => {
                    let part = r.buffer[..got.min(r.buffer.len())].to_vec();
                    if let Some(event) = self.handle_part(r, flags, &part, left == 0)? {
                        return Ok(event);
                    }
                    continue;
                }
                (ffi::OK, None) => continue,
                (ffi::E_AGAIN, _) => {}
                (code, _) => {
                    self.end();
                    return Err(self.failed(code));
                }
            }
            let now = Instant::now();
            let closing = self.close_sent();
            if let Some(sent) = closing
                && now.duration_since(sent) >= CLOSE_WAIT
            {
                self.end();
                return Err(WsError::Lost("the server didn't answer the close frame".into()));
            }
            if closing.is_none() {
                match r.pings.due(now) {
                    PingDue::Send(payload) => self.send_frame(&payload, ffi::WS_PING)?,
                    PingDue::TimedOut => {
                        self.send_close(Some(codes::INTERNAL_ERROR), "Ping timeout");
                        self.end();
                        return Err(WsError::PongTimeout);
                    }
                    PingDue::Nothing => {}
                }
            }
            let wait = if closing.is_some() { TICK } else { r.pings.wait(Instant::now()) };
            if let Err(e) = ready(self.socket, true, wait) {
                self.end();
                return Err(WsError::Lost(e.to_string()));
            }
        }
    }

    fn close(&self, code: u16, reason: &str) -> Result<(), WsError> {
        if !self.over.load(Ordering::SeqCst) {
            self.send_close(Some(code), reason);
        }
        Ok(())
    }

    fn abort(&self) {
        self.aborted.store(true, Ordering::SeqCst);
        self.end();
    }
}

// ---- the raw connection ------------------------------------------------------------------------------------------

/// libcurl's raw connection as a byte stream for KompozR's framing.
struct CurlRaw {
    handle: Mutex<Handle>,
    socket: c_int,
    lib: &'static ffi::Lib,
    raw: &'static ffi::RawFunctions,
    aborted: AtomicBool,
}

impl CurlRaw {
    fn failed(&self, code: c_int) -> io::Error {
        if self.aborted.load(Ordering::SeqCst) {
            io::Error::new(io::ErrorKind::ConnectionAborted, "given up")
        } else {
            io::Error::other(self.lib.error(code))
        }
    }

    /// One `curl_easy_recv` into `buffer`: how much (0: the connection ended), none for nothing yet.
    fn try_read(&self, buffer: &mut [u8]) -> io::Result<Option<usize>> {
        let mut got = 0usize;
        let code = {
            let h = self.handle.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: the connected handle (CONNECT_ONLY 1) under its lock; `buffer` writable for its length.
            unsafe { (self.raw.recv)(h.easy.raw, buffer.as_mut_ptr().cast(), buffer.len(), &mut got) }
        };
        match code {
            ffi::OK => Ok(Some(got.min(buffer.len()))),
            ffi::E_AGAIN => Ok(None),
            code => Err(self.failed(code)),
        }
    }
}

impl Stream for CurlRaw {
    fn read(&self, buffer: &mut [u8], wait: Duration) -> io::Result<Option<usize>> {
        if self.aborted.load(Ordering::SeqCst) {
            return Ok(Some(0));
        }
        if let Some(n) = self.try_read(buffer)? {
            return Ok(Some(n));
        }
        if !ready(self.socket, true, wait)? {
            return Ok(None);
        }
        self.try_read(buffer)
    }

    fn write_all(&self, bytes: &[u8]) -> io::Result<()> {
        let mut at = 0;
        while at < bytes.len() {
            if self.aborted.load(Ordering::SeqCst) {
                return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "given up"));
            }
            let rest = &bytes[at..];
            let mut sent = 0usize;
            let code = {
                let h = self.handle.lock().unwrap_or_else(|e| e.into_inner());
                // SAFETY: the connected handle under its lock; `rest` readable for its length.
                unsafe { (self.raw.send)(h.easy.raw, rest.as_ptr().cast(), rest.len(), &mut sent) }
            };
            match code {
                ffi::OK => at += sent.min(rest.len()),
                ffi::E_AGAIN => {
                    ready(self.socket, false, TICK)?;
                }
                code => return Err(self.failed(code)),
            }
        }
        Ok(())
    }

    fn shutdown(&self) {
        self.aborted.store(true, Ordering::SeqCst);
        shut(self.socket);
    }
}

fn raw_connect(
    lib: &'static ffi::Lib,
    request: &WsRequest<'_>,
    url: &Url,
    cancelled: &dyn Fn() -> bool,
) -> Result<WsConnection, WsError> {
    let raw = lib.raw.as_ref().ok_or_else(|| WsError::NoClient("libcurl has no curl_easy_send".into()))?;
    let mut target = url.clone();
    target.scheme = if url.scheme == "wss" { "https".into() } else { "http".into() };
    target.path = String::new();
    target.query = None;
    let clock = ConnectClock::of(request);
    let (handle, socket, _) = open(lib, &target.to_string(), 1, &[], clock, cancelled)?;
    let stream = CurlRaw { handle: Mutex::new(handle), socket, lib, raw, aborted: AtomicBool::new(false) };
    let (head, protocol, first) = framed::upgrade(&stream, url, request.headers, clock, cancelled)?;
    let transport = Framed::new(stream, request, &first);
    Ok(WsConnection::new(Box::new(transport), head, protocol, WsClientKind::CurlRaw))
}
