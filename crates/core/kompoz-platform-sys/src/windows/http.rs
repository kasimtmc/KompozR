//! The core HTTP layer on Windows: WinHTTP in its asynchronous mode, a session per exchange (the system's proxy
//! settings), each hop a request whose completions come to this thread through a channel, waited for a second at a
//! time so that cancel and the whole exchange's deadline are asked about once a second (closing the request ends what
//! is pending). Redirects are followed by the core's [`redirect`](crate::http::redirect) rules
//! (`WINHTTP_DISABLE_REDIRECTS`: never by WinHTTP), its cookie handling is off (`WINHTTP_DISABLE_COOKIES`: cookies
//! are kompoz-http's), a body is written in parts (`WinHttpWriteData`, chunked by hand where its length isn't
//! known), gzip and deflate decoded where the request didn't ask for an encoding itself, HTTP/2 where the system has
//! it. [`execute`] is `http_execute`'s; [`open`] gives the answer to read on as it is wanted (the media player's
//! source, read by ranges).
//!
//! An FFI module: its `unsafe` blocks say why they hold. WinHTTP may use a request's buffers until the request's
//! handle is closed and its `HANDLE_CLOSING` came: a request is never let go before that ([`Request`]'s drop waits
//! for it).

#![allow(unsafe_code)]

use super::sys::wide;
use crate::http::head::{HeaderLines, has_no_body, make_head, status_line, version_of};
use crate::http::{
    Deadlines, HttpClientKind, HttpError, HttpExchange, HttpFeatures, HttpHead, HttpRequest, HttpRequestBody,
    HttpVersion, redirect, url,
};
use ::windows::Win32::Networking::WinHttp::{
    ERROR_WINHTTP_CANNOT_CONNECT, ERROR_WINHTTP_CONNECTION_ERROR, ERROR_WINHTTP_NAME_NOT_RESOLVED,
    ERROR_WINHTTP_OPERATION_CANCELLED, ERROR_WINHTTP_SECURE_FAILURE, ERROR_WINHTTP_TIMEOUT,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_ASYNC_RESULT, WINHTTP_CALLBACK_STATUS_DATA_AVAILABLE, WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING,
    WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE, WINHTTP_CALLBACK_STATUS_READ_COMPLETE,
    WINHTTP_CALLBACK_STATUS_REQUEST_ERROR, WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE,
    WINHTTP_CALLBACK_STATUS_WRITE_COMPLETE, WINHTTP_DISABLE_COOKIES, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_ASYNC,
    WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_OPTION_CONTEXT_VALUE, WINHTTP_OPTION_DECOMPRESSION,
    WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, WINHTTP_OPTION_HTTP_PROTOCOL_USED,
    WINHTTP_PROTOCOL_FLAG_HTTP2, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_RAW_HEADERS_CRLF, WINHTTP_QUERY_STATUS_CODE,
    WINHTTP_QUERY_VERSION, WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
    WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpQueryOption, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetStatusCallback, WinHttpSetTimeouts,
    WinHttpWriteData,
};
use ::windows::core::PCWSTR;
use std::ffi::c_void;
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// `WINHTTP_CALLBACK_FLAG_ALL_COMPLETIONS | WINHTTP_CALLBACK_FLAG_HANDLES`: the notifications asked for.
const NOTIFICATIONS: u32 = 0x007E_0000 | 0x0000_0C00;
/// `WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE`.
const DECOMPRESSION_ALL: u32 = 3;
/// The most of a body read or written at once.
const PART: usize = 64 * 1024;
/// Winsock's `WSAETIMEDOUT` and `WSAECONNREFUSED`, which a request may fail with too (Wine's WinHTTP does).
const WSAETIMEDOUT: u32 = 10060;
const WSAECONNREFUSED: u32 = 10061;
/// How long a request's closing is waited for at most: Windows' WinHTTP ends what is pending as it closes, so it
/// comes at once; Wine's waits for a pending read to end (a stalled server's: never), and the request's buffers are
/// let go of (leaked) after this rather than freed under it.
const CLOSING_WAIT: Duration = Duration::from_secs(2);

/// What a request's callbacks tell the thread that drives it.
#[derive(Debug)]
enum Event {
    SendComplete,
    WriteComplete(u32),
    HeadersAvailable,
    DataAvailable(u32),
    ReadComplete(u32),
    /// The error of what failed (`WINHTTP_ASYNC_RESULT`'s `dwError`).
    Error(u32),
    Closing,
}

/// A request's context (`WINHTTP_OPTION_CONTEXT_VALUE`): where its callbacks send. One reference of its `Arc` is the
/// request's, given back as `HANDLE_CLOSING` comes.
struct Context {
    events: mpsc::Sender<Event>,
}

/// `WINHTTP_STATUS_CALLBACK`, on WinHTTP's threads: each notification of a request sent to its driver.
unsafe extern "system" fn callback(_: *mut c_void, context: usize, status: u32, info: *mut c_void, length: u32) {
    if context == 0 {
        return; // (the session's and the connection's own: they have no context)
    }
    // SAFETY: a request's context is a pointer from `Arc::into_raw` of its `Context`, whose reference is kept until
    // its HANDLE_CLOSING (below), the last notification of the handle.
    let ctx = unsafe { &*(context as *const Context) };
    // SAFETY: each notification's information is what WinHTTP documents for it: a DWORD for WRITE_COMPLETE and
    // DATA_AVAILABLE, a WINHTTP_ASYNC_RESULT for REQUEST_ERROR, the length read for READ_COMPLETE.
    let event = unsafe {
        match status {
            WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE => Event::SendComplete,
            WINHTTP_CALLBACK_STATUS_WRITE_COMPLETE => Event::WriteComplete(*(info as *const u32)),
            WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE => Event::HeadersAvailable,
            WINHTTP_CALLBACK_STATUS_DATA_AVAILABLE => Event::DataAvailable(*(info as *const u32)),
            WINHTTP_CALLBACK_STATUS_READ_COMPLETE => Event::ReadComplete(length),
            WINHTTP_CALLBACK_STATUS_REQUEST_ERROR => {
                let result = &*(info as *const WINHTTP_ASYNC_RESULT);
                Event::Error(result.dwError)
            }
            WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING => Event::Closing,
            _ => return,
        }
    };
    let closing = matches!(event, Event::Closing);
    let _ = ctx.events.send(event);
    if closing {
        // SAFETY: the request's own reference (from `Arc::into_raw` as it was opened), given back once: no
        // notification of the handle comes after this one.
        drop(unsafe { Arc::from_raw(context as *const Context) });
    }
}

/// A WinHTTP handle (session, connection), closed when it goes.
struct Internet(*mut c_void);

impl Internet {
    fn made(raw: *mut c_void, what: &str) -> Result<Internet, HttpError> {
        if raw.is_null() {
            Err(HttpError::Other(format!("{what} failed ({})", super::sys::last_error())))
        } else {
            Ok(Internet(raw))
        }
    }
}

impl Drop for Internet {
    fn drop(&mut self) {
        // SAFETY: a handle WinHTTP gave, closed once (the requests of a connection before it, a connection before its
        // session: they are dropped in that order).
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// A session of its own: the system's proxy settings (automatic where Windows has it, 8.1 on), asynchronous, HTTP/2
/// where the system has it, its callback set.
fn session(agent: &str) -> Result<Internet, HttpError> {
    let agent = wide(agent);
    let open = |access| {
        // SAFETY: the agent's wide string lives through the call; no proxy names.
        Internet::made(
            unsafe { WinHttpOpen(PCWSTR(agent.as_ptr()), access, PCWSTR::null(), PCWSTR::null(), WINHTTP_FLAG_ASYNC) },
            "WinHttpOpen",
        )
    };
    let session = open(WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY).or_else(|_| open(WINHTTP_ACCESS_TYPE_DEFAULT_PROXY))?;
    // SAFETY: the session's handle; the callback is WINHTTP_STATUS_CALLBACK's type, inherited by the handles made
    // from it. (HTTP/2 isn't there before Windows 10 1607: refused there, HTTP/1.1.)
    unsafe {
        WinHttpSetStatusCallback(session.0, Some(callback), NOTIFICATIONS, 0);
        let _ = WinHttpSetOption(
            Some(session.0),
            WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL,
            Some(&WINHTTP_PROTOCOL_FLAG_HTTP2.to_ne_bytes()),
        );
    }
    Ok(session)
}

/// A timeout in WinHTTP's milliseconds (0: none).
fn ms(timeout: Option<Duration>) -> i32 {
    timeout.map_or(0, |t| i32::try_from(t.as_millis().max(1)).unwrap_or(i32::MAX))
}

/// One request in flight: its handle and where its notifications come, the buffer WinHTTP reads into, the clock of
/// its timeouts; closed (and its closing waited for) when it goes.
struct Request {
    handle: *mut c_void,
    events: mpsc::Receiver<Event>,
    deadlines: Deadlines,
    buffer: Vec<u8>,
    /// Whether its request was sent (the connection made): a timeout after it is a stall's.
    sent: bool,
    // (dropped after the request's handle: the request's own `Drop` runs first)
    _connection: Internet,
}

impl Drop for Request {
    fn drop(&mut self) {
        // SAFETY: the request's handle, closed once: what is pending ends with it.
        let _ = unsafe { WinHttpCloseHandle(self.handle) };
        // Its buffers aren't let go until WinHTTP is done with them (HANDLE_CLOSING); were it never to come, they are
        // leaked rather than freed under it.
        let deadline = std::time::Instant::now() + CLOSING_WAIT;
        loop {
            match self.events.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
                Ok(Event::Closing) => return,
                Ok(_) => {}
                Err(_) => {
                    std::mem::forget(std::mem::take(&mut self.buffer));
                    return;
                }
            }
        }
    }
}

/// What a wait for a request's next notification came to.
enum Waited {
    Event(Event),
    Cancelled,
    TimedOut,
}

impl Request {
    /// The next notification, a second at a time with `cancelled` and the deadline asked between.
    fn wait(&mut self, cancelled: &dyn Fn() -> bool) -> Waited {
        loop {
            if cancelled() {
                return Waited::Cancelled;
            }
            if self.deadlines.expired() {
                return Waited::TimedOut;
            }
            match self.events.recv_timeout(self.deadlines.tick()) {
                Ok(event) => return Waited::Event(event),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Waited::Event(Event::Closing),
            }
        }
    }

    /// Waits for `want`'s notification (true) or why there is none.
    fn expect(&mut self, cancelled: &dyn Fn() -> bool, want: fn(&Event) -> Option<u32>) -> Result<u32, HttpError> {
        match self.wait(cancelled) {
            Waited::Cancelled => Err(HttpError::Cancelled),
            Waited::TimedOut => Err(HttpError::RequestTimeout),
            Waited::Event(Event::Error(code)) => Err(self.failure(code)),
            Waited::Event(Event::Closing) => Err(HttpError::Other("the request was closed".into())),
            Waited::Event(event) => {
                want(&event).ok_or_else(|| HttpError::Other(format!("WinHTTP told {event:?} out of turn")))
            }
        }
    }

    /// What WinHTTP's error `code` means for the exchange.
    fn failure(&self, code: u32) -> HttpError {
        let text = || {
            let what = match code {
                ERROR_WINHTTP_NAME_NOT_RESOLVED => "the server's name wasn't resolved",
                ERROR_WINHTTP_CANNOT_CONNECT => "the connection was refused or can't be made",
                ERROR_WINHTTP_SECURE_FAILURE => "the TLS connection failed (its certificate)",
                ERROR_WINHTTP_CONNECTION_ERROR => "the connection was reset or closed",
                _ => "the request failed",
            };
            format!("{what} (WinHTTP error {code})")
        };
        match code {
            ERROR_WINHTTP_TIMEOUT | WSAETIMEDOUT if !self.sent => HttpError::ConnectTimeout,
            ERROR_WINHTTP_TIMEOUT | WSAETIMEDOUT => HttpError::SocketTimeout,
            ERROR_WINHTTP_OPERATION_CANCELLED => HttpError::Cancelled,
            ERROR_WINHTTP_NAME_NOT_RESOLVED
            | ERROR_WINHTTP_CANNOT_CONNECT
            | ERROR_WINHTTP_SECURE_FAILURE
            | WSAECONNREFUSED => HttpError::Connect(text()),
            ERROR_WINHTTP_CONNECTION_ERROR if !self.sent => HttpError::Connect(text()),
            ERROR_WINHTTP_CONNECTION_ERROR => HttpError::Body(text()),
            _ => HttpError::Other(text()),
        }
    }

    /// A call's immediate failure (an asynchronous call that couldn't start).
    fn started(&self, result: ::windows::core::Result<()>) -> Result<(), HttpError> {
        result.map_err(|e| self.failure(e.code().0 as u32 & 0xFFFF))
    }

    /// Writes `data` (all of it), its progress told.
    fn write_all(&mut self, data: &[u8], cancelled: &dyn Fn() -> bool) -> Result<(), HttpError> {
        let mut done = 0;
        while done < data.len() {
            let part = &data[done..(done + PART).min(data.len())];
            // SAFETY: the request is alive; `part` stays alive and untouched until WRITE_COMPLETE (waited for below) or
            // the request's closing (its drop waits for that before the caller's data can go).
            self.started(unsafe {
                WinHttpWriteData(self.handle, Some(part.as_ptr().cast()), part.len() as u32, std::ptr::null_mut())
            })?;
            let n = self.expect(cancelled, |e| if let Event::WriteComplete(n) = e { Some(*n) } else { None })?;
            done += (n as usize).max(1).min(part.len());
        }
        Ok(())
    }

    /// The response's header `info` (a `WINHTTP_QUERY_*`), its text.
    fn query_text(&self, info: u32) -> Option<String> {
        let mut size = 0u32;
        let mut index = 0u32;
        // SAFETY: the request is alive and its headers available; no buffer: its size asked for.
        let _ = unsafe { WinHttpQueryHeaders(self.handle, info, PCWSTR::null(), None, &mut size, &mut index) };
        if size == 0 {
            return None;
        }
        let mut buffer = vec![0u16; size as usize / 2 + 1];
        let mut size = (buffer.len() * 2) as u32;
        let mut index = 0u32;
        // SAFETY: as above; `buffer` has room for `size` bytes, written as text.
        unsafe {
            WinHttpQueryHeaders(
                self.handle,
                info,
                PCWSTR::null(),
                Some(buffer.as_mut_ptr().cast()),
                &mut size,
                &mut index,
            )
        }
        .ok()?;
        buffer.truncate(size as usize / 2);
        Some(String::from_utf16_lossy(&buffer))
    }

    /// The response's head (`url` the request's).
    fn head(&self, url: &str, decoded: bool) -> HttpHead {
        let raw = self.query_text(WINHTTP_QUERY_RAW_HEADERS_CRLF).unwrap_or_default();
        let mut lines = raw.split("\r\n");
        let (mut version, mut status, reason) =
            lines.next().and_then(status_line).unwrap_or((HttpVersion::Http11, 0, String::new()));
        if status == 0 {
            let mut number = 0u32;
            let mut size = 4u32;
            let mut index = 0u32;
            // SAFETY: the request is alive; `number` (its size said) written as a number.
            let _ = unsafe {
                WinHttpQueryHeaders(
                    self.handle,
                    WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                    PCWSTR::null(),
                    Some((&raw mut number).cast()),
                    &mut size,
                    &mut index,
                )
            };
            status = u16::try_from(number).unwrap_or(0);
            if let Some(v) = self.query_text(WINHTTP_QUERY_VERSION).and_then(|v| version_of(&v)) {
                version = v;
            }
        }
        let mut used = 0u32;
        let mut size = 4u32;
        // SAFETY: the request is alive; a DWORD (its size said) written.
        if unsafe {
            WinHttpQueryOption(self.handle, WINHTTP_OPTION_HTTP_PROTOCOL_USED, Some((&raw mut used).cast()), &mut size)
        }
        .is_ok()
            && used & WINHTTP_PROTOCOL_FLAG_HTTP2 != 0
        {
            version = HttpVersion::Http2;
        }
        let mut headers = HeaderLines::default();
        for line in lines {
            headers.push(line);
        }
        make_head(version, status, reason, headers.headers, url.to_string(), decoded)
    }

    /// The body's next part into `buffer`: how much (0 at its end). What is there is asked for first
    /// (`WinHttpQueryDataAvailable`), then read: a read of more waits for more.
    fn read(&mut self, buffer: &mut [u8], cancelled: &dyn Fn() -> bool) -> Result<usize, HttpError> {
        // SAFETY: the request is alive; the count comes with DATA_AVAILABLE (no pointer handed over).
        let result = unsafe { WinHttpQueryDataAvailable(self.handle, std::ptr::null_mut()) };
        self.started(result)?;
        let available = self.expect(cancelled, |e| if let Event::DataAvailable(n) = e { Some(*n) } else { None })?;
        if available == 0 {
            return Ok(0);
        }
        let want = buffer.len().min(PART).min(available as usize);
        if self.buffer.len() < want {
            self.buffer.resize(want, 0);
        }
        let into = self.buffer.as_mut_ptr().cast();
        // SAFETY: the request is alive; its own buffer, `want` bytes of it, is WinHTTP's until READ_COMPLETE (waited
        // for below) or the request's closing (its drop waits for that before the buffer goes).
        let result = unsafe { WinHttpReadData(self.handle, into, want as u32, std::ptr::null_mut()) };
        self.started(result)?;
        let n = self.expect(cancelled, |e| if let Event::ReadComplete(n) = e { Some(*n) } else { None })? as usize;
        let n = n.min(want);
        buffer[..n].copy_from_slice(&self.buffer[..n]);
        Ok(n)
    }
}

// SAFETY: WinHTTP's handles may be used from any thread; a request is used by one thread at a time (its owner's).
unsafe impl Send for Request {}

/// One hop sent (no redirect followed) and its head received: the request to read the body from.
fn start(
    session: &Internet,
    request: HttpRequest<'_>,
    exchange: &mut dyn HttpExchange,
) -> Result<(Request, HttpHead, bool), HttpError> {
    let parsed = url::check(request.url, request.https_only)?;
    let host = wide(parsed.host.trim_start_matches('[').trim_end_matches(']'));
    // SAFETY: the session is alive; the host's wide string lives through the call.
    let connection = Internet::made(
        unsafe { WinHttpConnect(session.0, PCWSTR(host.as_ptr()), parsed.port_or_default(), 0) },
        "WinHttpConnect",
    )?;
    let verb = wide(request.method.as_str());
    let object = wide(&parsed.request_target());
    let flags = if parsed.scheme == "https" { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
    // SAFETY: the connection is alive; the wide strings live through the call (no version: HTTP/1.1, no referrer,
    // any type accepted).
    let handle = unsafe {
        WinHttpOpenRequest(
            connection.0,
            PCWSTR(verb.as_ptr()),
            PCWSTR(object.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        )
    };
    if handle.is_null() {
        return Err(HttpError::Other(format!("WinHttpOpenRequest failed ({})", super::sys::last_error())));
    }
    let (sender, events) = mpsc::channel();
    let context = Arc::into_raw(Arc::new(Context { events: sender })) as usize;
    // SAFETY: the request's handle; its context a pointer-sized value read back by the callback (the `Arc`'s
    // reference given to it, taken back at HANDLE_CLOSING). Were it refused, the reference is taken back here and
    // the handle closed (no notification carries a context then).
    if unsafe { WinHttpSetOption(Some(handle), WINHTTP_OPTION_CONTEXT_VALUE, Some(&context.to_ne_bytes())) }.is_err() {
        // SAFETY: as above: refused, the callback never sees the pointer.
        unsafe {
            drop(Arc::from_raw(context as *const Context));
            let _ = WinHttpCloseHandle(handle);
        }
        return Err(HttpError::Other("WinHTTP refused the request's context".into()));
    }
    let mut r = Request {
        handle,
        events,
        deadlines: Deadlines::of(&request),
        buffer: Vec::new(),
        sent: false,
        _connection: connection,
    };
    let has = |name: &str| request.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name));
    let decoded = !has("accept-encoding");
    // SAFETY: the request is alive; each option's buffer a DWORD, read during the call. (Decompression isn't there
    // before Windows 8.1: refused there, the body as it comes, not said to be decoded.)
    let decoded = unsafe {
        let off = (WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS).to_ne_bytes();
        r.started(WinHttpSetOption(Some(handle), WINHTTP_OPTION_DISABLE_FEATURE, Some(&off)))?;
        decoded
            && WinHttpSetOption(Some(handle), WINHTTP_OPTION_DECOMPRESSION, Some(&DECOMPRESSION_ALL.to_ne_bytes()))
                .is_ok()
    };
    let connect = ms(request.connect_timeout);
    let socket = ms(request.socket_timeout);
    // SAFETY: the request is alive.
    let _ = unsafe { WinHttpSetTimeouts(handle, connect, connect, socket, socket) };
    let (chunked, total) = match &request.body {
        HttpRequestBody::None => (false, 0),
        HttpRequestBody::Bytes(b) => (false, b.len() as u64),
        HttpRequestBody::Stream { length: Some(l), .. } => (false, *l),
        HttpRequestBody::Stream { length: None, .. } => (true, 0),
    };
    let mut lines: String = request.headers.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
    if chunked && !has("transfer-encoding") {
        lines.push_str("Transfer-Encoding: chunked\r\n");
    }
    if !lines.is_empty() {
        let lines: Vec<u16> = lines.encode_utf16().collect();
        // SAFETY: the request is alive; the headers' text is read during the call.
        unsafe { WinHttpAddRequestHeaders(handle, &lines, WINHTTP_ADDREQ_FLAG_ADD) }
            .map_err(|e| HttpError::Other(format!("the headers were refused ({e})")))?;
    }
    let total32 = u32::try_from(total).map_err(|_| HttpError::Body("a body of 4 GiB or more".into()))?;
    // SAFETY: the request is alive; no headers or body here (both added or written apart), its total length said
    // (0: none, or chunked); its context the one set above.
    r.started(unsafe { WinHttpSendRequest(handle, None, None, 0, total32, context) })?;
    r.expect(&|| exchange.cancelled(), |e| matches!(e, Event::SendComplete).then_some(0)).map_err(|e| match e {
        HttpError::SocketTimeout => HttpError::ConnectTimeout,
        e => e,
    })?;
    r.sent = true;
    let total = (!chunked).then_some(total);
    let mut sent = 0u64;
    match request.body {
        HttpRequestBody::None => {}
        HttpRequestBody::Bytes(bytes) => {
            for part in bytes.chunks(PART) {
                r.write_all(part, &|| exchange.cancelled())?;
                sent += part.len() as u64;
                exchange.on_upload(sent, total);
            }
        }
        HttpRequestBody::Stream { read, .. } => {
            let mut part = vec![0u8; PART];
            loop {
                let n =
                    read(&mut part).map_err(|e| HttpError::Body(format!("the request body couldn't be read ({e})")))?;
                if chunked {
                    let mut framed = format!("{n:x}\r\n").into_bytes();
                    framed.extend_from_slice(&part[..n]);
                    framed.extend_from_slice(b"\r\n");
                    r.write_all(&framed, &|| exchange.cancelled())?;
                } else if n > 0 {
                    r.write_all(&part[..n], &|| exchange.cancelled())?;
                }
                if n == 0 {
                    break;
                }
                sent += n as u64;
                exchange.on_upload(sent, total);
            }
        }
    }
    // SAFETY: the request is alive, its body written.
    r.started(unsafe { WinHttpReceiveResponse(handle, std::ptr::null_mut()) })?;
    r.expect(&|| exchange.cancelled(), |e| matches!(e, Event::HeadersAvailable).then_some(0))?;
    let head = r.head(request.url, decoded);
    let no_body = has_no_body(&request.method, head.status);
    Ok((r, head, no_body))
}

/// The body read to its end (or until the exchange wants no more): its length checked where it was told.
fn body(r: &mut Request, head: &HttpHead, exchange: &mut dyn HttpExchange) -> Result<(), HttpError> {
    let mut part = vec![0u8; PART];
    let mut got = 0u64;
    loop {
        let n = r.read(&mut part, &|| exchange.cancelled())?;
        if n == 0 {
            break;
        }
        got += n as u64;
        if !exchange.on_data(&part[..n]) {
            return Ok(());
        }
    }
    match head.content_length {
        Some(length) if got < length => {
            Err(HttpError::Body(format!("the body ended after {got} of its {length} bytes")))
        }
        _ => Ok(()),
    }
}

/// `http_execute` on Windows: its hops through a session of its own.
pub(crate) fn execute(request: HttpRequest<'_>, exchange: &mut dyn HttpExchange) -> Result<(), HttpError> {
    let agent = user_agent(request.headers);
    let session = session(&agent)?;
    redirect::follow(request, exchange, &mut |hop, exchange| {
        let (mut r, head, no_body) = start(&session, hop, exchange)?;
        if !exchange.on_head(&head) || no_body {
            return Ok(());
        }
        body(&mut r, &head, exchange)
    })
}

/// The `User-Agent` the request gives, else KompozR's (WinHTTP's session takes it).
fn user_agent(headers: &[(String, String)]) -> String {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        .map_or_else(|| "KompozR".into(), |(_, v)| v.clone())
}

/// An answer whose body is read as it is wanted ([`open`]): its head, then [`read`](Self::read) part by part.
pub struct Response {
    pub head: HttpHead,
    request: Request,
    no_body: bool,
    // (after the request: its drop waits for the request's closing first)
    _session: Internet,
}

// SAFETY: WinHTTP's handles may be used from any thread; an answer is used by one thread at a time (its owner's).
unsafe impl Send for Response {}

impl Response {
    /// The body's next part into `buffer` (some of it): how much was read, 0 at its end.
    pub fn read(&mut self, buffer: &mut [u8]) -> Result<usize, HttpError> {
        if self.no_body || buffer.is_empty() {
            return Ok(0);
        }
        self.request.read(buffer, &|| false)
    }
}

/// A request that sends nothing back: what [`open`]'s hops are told through.
struct Quiet;

impl HttpExchange for Quiet {
    fn on_head(&mut self, _: &HttpHead) -> bool {
        true
    }
    fn on_data(&mut self, _: &[u8]) -> bool {
        true
    }
    fn cancelled(&self) -> bool {
        false
    }
}

/// `request` sent (redirects followed as `http_execute` follows them; a body of bytes, not a stream) and its answer's
/// head received: the answer to read on as it is wanted (the media player's source, read by ranges).
pub fn open(request: HttpRequest<'_>) -> Result<Response, HttpError> {
    url::check(request.url, request.https_only)?;
    if matches!(request.body, HttpRequestBody::Stream { .. }) {
        return Err(HttpError::Other("open reads an answer as it is wanted: its request's body is bytes".into()));
    }
    let session = session(&user_agent(request.headers))?;
    let bytes = match request.body {
        HttpRequestBody::Bytes(b) => Some(b),
        _ => None,
    };
    let mut headers = request.headers.to_vec();
    let mut url = request.url.to_string();
    let mut method = request.method.clone();
    let mut has_body = bytes.is_some();
    let mut followed = 0;
    loop {
        let hop = HttpRequest {
            method: method.clone(),
            url: &url,
            headers: &headers,
            body: match (has_body, bytes) {
                (true, Some(b)) => HttpRequestBody::Bytes(b),
                _ => HttpRequestBody::None,
            },
            https_only: request.https_only,
            follow_redirects: false,
            max_redirects: 0,
            connect_timeout: request.connect_timeout,
            socket_timeout: request.socket_timeout,
            request_timeout: request.request_timeout,
        };
        let (r, head, no_body) = start(&session, hop, &mut Quiet)?;
        let next = if request.follow_redirects {
            redirect::next(
                &url,
                &method,
                head.status,
                head.header("location"),
                request.https_only,
                followed,
                request.max_redirects,
            )?
        } else {
            None
        };
        let Some(next) = next else {
            return Ok(Response { head, request: r, no_body, _session: session });
        };
        drop(r);
        headers = redirect::headers_after(&headers, &next);
        has_body &= !next.drop_body;
        followed += 1;
        url = next.url;
        method = next.method;
    }
}

/// What WinHTTP here can do.
pub fn features() -> HttpFeatures {
    HttpFeatures {
        client: HttpClientKind::WinHttp,
        version: None,
        patch: true,
        http2: true,
        http3: false,
        unavailable: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_opened_is_read_on_by_parts() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let body: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let sent = body.clone();
        std::thread::spawn(move || {
            for (status, extra, body) in [
                ("302 Found", "Location: /there\r\n", Vec::new()),
                ("206 Partial Content", "Content-Range: bytes 0-199999/200000\r\n", sent),
            ] {
                let Ok((mut s, _)) = listener.accept() else { return };
                let mut request = Vec::new();
                let mut b = [0u8; 1024];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut b) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => request.extend_from_slice(&b[..n]),
                    }
                }
                let head =
                    format!("HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(&body);
            }
        });
        let url = format!("http://127.0.0.1:{port}/here");
        let headers = vec![("Range".to_string(), "bytes=0-".to_string())];
        let mut request = HttpRequest::get(&url);
        request.https_only = false;
        request.headers = &headers;
        let mut response = open(request).unwrap();
        assert_eq!(response.head.status, 206);
        assert_eq!(response.head.final_url, format!("http://127.0.0.1:{port}/there"));
        assert_eq!(response.head.header("content-range"), Some("bytes 0-199999/200000"));
        let mut got = Vec::new();
        let mut part = vec![0u8; 10_000];
        loop {
            let n = response.read(&mut part).unwrap();
            if n == 0 {
                break;
            }
            got.extend_from_slice(&part[..n]);
        }
        assert!(got == body);
    }
}
