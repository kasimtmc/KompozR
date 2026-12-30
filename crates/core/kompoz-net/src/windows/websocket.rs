//! [`ws_connect`](crate::websocket::ws_connect) on Windows: WinHTTP's WebSocket (Windows 8 on) in its asynchronous
//! mode. The upgrade is a GET with `WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET` (the system's proxies, no cookies, no
//! redirect followed), waited for a second at a time so that cancel and the connect's deadline are asked about;
//! `WinHttpWebSocketCompleteUpgrade` then gives the WebSocket's handle, whose receives, sends and close each tell their
//! completion to a channel of their own (one receive and one send may be pending at once, on different threads).
//! WinHTTP does the framing, the masks, the pongs and the UTF-8 of its own frames; KompozR puts messages together
//! from the fragments it hands over (the size limit and the text's UTF-8 checked as they come). WinHTTP has no ping
//! of the app's: a request's `ping_interval` sets its keep-alive (`WINHTTP_OPTION_WEB_SOCKET_KEEPALIVE_INTERVAL`, 15
//! seconds at the least), and no missing pong is told.
//!
//! An FFI module: its `unsafe` blocks say why they hold. WinHTTP may use an operation's buffer until it completes or
//! the handle's `HANDLE_CLOSING` came: a buffer is never let go before that (the connection's drop waits for it, and
//! leaks what WinHTTP may still have were it never to come).

#![allow(unsafe_code)]

use super::http::{Internet, head_of, ms};
use crate::http::url::Url;
use crate::websocket::frame::{self, Assembler, Frame, Opcode, Violation, codes};
use crate::websocket::{
    CLOSE_WAIT, ConnectClock, TICK, Transport, WsClientKind, WsClose, WsConnection, WsError, WsEvent, WsMessage,
    WsRequest, handshake,
};
use ::windows::Win32::Networking::WinHttp::{
    ERROR_WINHTTP_CANNOT_CONNECT, ERROR_WINHTTP_CONNECTION_ERROR, ERROR_WINHTTP_NAME_NOT_RESOLVED,
    ERROR_WINHTTP_OPERATION_CANCELLED, ERROR_WINHTTP_SECURE_FAILURE, ERROR_WINHTTP_TIMEOUT,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_ASYNC_RESULT, WINHTTP_CALLBACK_STATUS_CLOSE_COMPLETE, WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING,
    WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE, WINHTTP_CALLBACK_STATUS_READ_COMPLETE,
    WINHTTP_CALLBACK_STATUS_REQUEST_ERROR, WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE,
    WINHTTP_CALLBACK_STATUS_SHUTDOWN_COMPLETE, WINHTTP_CALLBACK_STATUS_WRITE_COMPLETE, WINHTTP_DISABLE_COOKIES,
    WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_ASYNC, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS,
    WINHTTP_OPTION_CONTEXT_VALUE, WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_OPTION_RECEIVE_TIMEOUT,
    WINHTTP_OPTION_SEND_TIMEOUT, WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET, WINHTTP_OPTION_WEB_SOCKET_CLOSE_TIMEOUT,
    WINHTTP_OPTION_WEB_SOCKET_KEEPALIVE_INTERVAL, WINHTTP_WEB_SOCKET_ASYNC_RESULT,
    WINHTTP_WEB_SOCKET_BINARY_FRAGMENT_BUFFER_TYPE, WINHTTP_WEB_SOCKET_BINARY_MESSAGE_BUFFER_TYPE,
    WINHTTP_WEB_SOCKET_BUFFER_TYPE, WINHTTP_WEB_SOCKET_CLOSE_BUFFER_TYPE, WINHTTP_WEB_SOCKET_CLOSE_OPERATION,
    WINHTTP_WEB_SOCKET_MIN_KEEPALIVE_VALUE, WINHTTP_WEB_SOCKET_RECEIVE_OPERATION, WINHTTP_WEB_SOCKET_SEND_OPERATION,
    WINHTTP_WEB_SOCKET_SHUTDOWN_OPERATION, WINHTTP_WEB_SOCKET_STATUS, WINHTTP_WEB_SOCKET_UTF8_FRAGMENT_BUFFER_TYPE,
    WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE, WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetStatusCallback, WinHttpSetTimeouts, WinHttpWebSocketClose, WinHttpWebSocketCompleteUpgrade,
    WinHttpWebSocketQueryCloseStatus, WinHttpWebSocketReceive, WinHttpWebSocketSend, WinHttpWebSocketShutdown,
};
use ::windows::core::PCWSTR;
use kompoz_platform_sys::windows::sys::wide;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// `WINHTTP_CALLBACK_FLAG_ALL_COMPLETIONS | WINHTTP_CALLBACK_FLAG_HANDLES` and the WebSocket's close and shutdown.
const NOTIFICATIONS: u32 = 0x007E_0000 | 0x0000_0C00 | 0x0200_0000 | 0x0400_0000;
/// The most received at once.
const PART: usize = 64 * 1024;
/// How long a handle's closing is waited for at most (as `windows::http`'s).
const CLOSING_WAIT: Duration = Duration::from_secs(2);
/// Winsock's `WSAECONNREFUSED`, which Wine's WinHTTP fails with.
const WSAECONNREFUSED: u32 = 10061;
/// `ERROR_IO_PENDING`: an asynchronous handle's call begun, its completion a callback's.
const ERROR_IO_PENDING: u32 = 997;
/// `ERROR_WINHTTP_INVALID_SERVER_RESPONSE`: Windows' WinHTTP checks the server's frames itself (a text's UTF-8
/// among them) and refuses the next receive with it where they broke the protocol. (A receive's completion failing
/// with it is a connection lost: Wine's WinHTTP tells a dropped connection so.)
const ERROR_WINHTTP_INVALID_SERVER_RESPONSE: u32 = 12152;

/// A receive refused with `code` as a broken protocol, if WinHTTP told it so.
fn broken_by_server(code: u32) -> Option<Violation> {
    (code == ERROR_WINHTTP_INVALID_SERVER_RESPONSE).then(|| Violation {
        code: codes::PROTOCOL_ERROR,
        why: format!("the server broke the WebSocket protocol (WinHTTP error {code})"),
    })
}

/// A close's reason as WinHTTP takes it: none (a null pointer, length 0) where it is empty, not a dangling pointer
/// of an empty buffer.
fn reason_pointer(reason: &[u8]) -> Option<*const c_void> {
    (!reason.is_empty()).then(|| reason.as_ptr().cast())
}

/// What a handle's callbacks tell.
#[derive(Debug)]
enum Event {
    SendComplete,
    HeadersAvailable,
    /// A receive's bytes and their kind.
    Read(u32, WINHTTP_WEB_SOCKET_BUFFER_TYPE),
    Written,
    /// A close or a shutdown completed.
    Closed,
    /// The error of what failed.
    Error(u32),
    Closing,
}

/// A handle's context (`WINHTTP_OPTION_CONTEXT_VALUE`, `WinHttpWebSocketCompleteUpgrade`'s): where its callbacks
/// send. One reference of its `Arc` is the handle's, given back as `HANDLE_CLOSING` comes.
enum Context {
    /// The upgrade's request: every event to one channel.
    Request(mpsc::Sender<Event>),
    /// The WebSocket: its receives', its sends' and its close's apart (the closing told to each).
    Socket { read: mpsc::Sender<Event>, write: mpsc::Sender<Event>, close: mpsc::Sender<Event> },
}

/// `WINHTTP_STATUS_CALLBACK`, on WinHTTP's threads: each notification of a handle sent where it is waited for.
unsafe extern "system" fn callback(_: *mut c_void, context: usize, status: u32, info: *mut c_void, length: u32) {
    if context == 0 {
        return; // (the session's and the connection's own: they have no context)
    }
    // SAFETY: a handle's context is a pointer from `Arc::into_raw` of its `Context`, whose reference is kept until
    // its HANDLE_CLOSING (below), the last notification of the handle.
    let ctx = unsafe { &*(context as *const Context) };
    match ctx {
        Context::Request(events) => {
            let event = match status {
                WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE => Some(Event::SendComplete),
                WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE => Some(Event::HeadersAvailable),
                WINHTTP_CALLBACK_STATUS_REQUEST_ERROR => {
                    // SAFETY: REQUEST_ERROR's information is a WINHTTP_ASYNC_RESULT on a request's handle.
                    let result = unsafe { *(info as *const WINHTTP_ASYNC_RESULT) };
                    Some(Event::Error(result.dwError))
                }
                WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING => Some(Event::Closing),
                _ => None,
            };
            if let Some(event) = event {
                let _ = events.send(event);
            }
        }
        Context::Socket { read, write, close } => match status {
            WINHTTP_CALLBACK_STATUS_READ_COMPLETE | WINHTTP_CALLBACK_STATUS_WRITE_COMPLETE
                if length as usize >= std::mem::size_of::<WINHTTP_WEB_SOCKET_STATUS>() =>
            {
                // SAFETY: a WebSocket's READ_COMPLETE and WRITE_COMPLETE information is a WINHTTP_WEB_SOCKET_STATUS
                // (its size given).
                let s = unsafe { *(info as *const WINHTTP_WEB_SOCKET_STATUS) };
                if status == WINHTTP_CALLBACK_STATUS_READ_COMPLETE {
                    let _ = read.send(Event::Read(s.dwBytesTransferred, s.eBufferType));
                } else {
                    let _ = write.send(Event::Written);
                }
            }
            WINHTTP_CALLBACK_STATUS_WRITE_COMPLETE => {
                let _ = write.send(Event::Written);
            }
            WINHTTP_CALLBACK_STATUS_CLOSE_COMPLETE | WINHTTP_CALLBACK_STATUS_SHUTDOWN_COMPLETE => {
                let _ = close.send(Event::Closed);
            }
            WINHTTP_CALLBACK_STATUS_REQUEST_ERROR => {
                // SAFETY: a WebSocket's REQUEST_ERROR information is a WINHTTP_WEB_SOCKET_ASYNC_RESULT.
                let r = unsafe { *(info as *const WINHTTP_WEB_SOCKET_ASYNC_RESULT) };
                let event = Event::Error(r.AsyncResult.dwError);
                let _ = match r.Operation {
                    WINHTTP_WEB_SOCKET_SEND_OPERATION => write.send(event),
                    WINHTTP_WEB_SOCKET_RECEIVE_OPERATION => read.send(event),
                    WINHTTP_WEB_SOCKET_CLOSE_OPERATION | WINHTTP_WEB_SOCKET_SHUTDOWN_OPERATION => close.send(event),
                    _ => read.send(event),
                };
            }
            WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING => {
                let _ = read.send(Event::Closing);
                let _ = write.send(Event::Closing);
                let _ = close.send(Event::Closing);
            }
            _ => {}
        },
    }
    if status == WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING {
        // SAFETY: the handle's own reference (from `Arc::into_raw` as it was given), given back once: no
        // notification of the handle comes after this one.
        drop(unsafe { Arc::from_raw(context as *const Context) });
    }
}

/// What WinHTTP's error `code` means for a connect (`sent`: the request went, so the connection was made).
fn connect_failure(code: u32, sent: bool) -> WsError {
    let what = match code {
        ERROR_WINHTTP_NAME_NOT_RESOLVED => "the server's name wasn't resolved",
        ERROR_WINHTTP_CANNOT_CONNECT | WSAECONNREFUSED => "the connection was refused or can't be made",
        ERROR_WINHTTP_SECURE_FAILURE => "the TLS connection failed (its certificate)",
        ERROR_WINHTTP_CONNECTION_ERROR => "the connection was reset or closed",
        _ => "the upgrade failed",
    };
    let text = format!("{what} (WinHTTP error {code})");
    match code {
        ERROR_WINHTTP_TIMEOUT => WsError::ConnectTimeout,
        ERROR_WINHTTP_OPERATION_CANCELLED => WsError::Cancelled,
        ERROR_WINHTTP_CONNECTION_ERROR if sent => WsError::Handshake { status: 0, why: text },
        ERROR_WINHTTP_NAME_NOT_RESOLVED
        | ERROR_WINHTTP_CANNOT_CONNECT
        | ERROR_WINHTTP_SECURE_FAILURE
        | ERROR_WINHTTP_CONNECTION_ERROR
        | WSAECONNREFUSED => WsError::Connect(text),
        _ => WsError::Other(text),
    }
}

/// The upgrade's request, closed when it goes (its closing waited for: nothing of it is let go before).
struct Upgrade {
    handle: *mut c_void,
    events: mpsc::Receiver<Event>,
}

impl Drop for Upgrade {
    fn drop(&mut self) {
        // SAFETY: the request's handle, closed once.
        let _ = unsafe { WinHttpCloseHandle(self.handle) };
        let deadline = Instant::now() + CLOSING_WAIT;
        while let Ok(event) = self.events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            if matches!(event, Event::Closing) {
                return;
            }
        }
    }
}

impl Upgrade {
    /// Waits for `want`'s notification, a second at a time with the connect's clock asked between.
    fn expect(
        &self,
        clock: &ConnectClock,
        cancelled: &dyn Fn() -> bool,
        sent: bool,
        want: fn(&Event) -> bool,
    ) -> Result<(), WsError> {
        loop {
            clock.check(cancelled)?;
            match self.events.recv_timeout(clock.tick()) {
                Ok(Event::Error(code)) => return Err(connect_failure(code, sent)),
                Ok(Event::Closing) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(WsError::Other("the request was closed".into()));
                }
                Ok(event) if want(&event) => return Ok(()),
                Ok(event) => return Err(WsError::Other(format!("WinHTTP told {event:?} out of turn"))),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

/// The receiving side's state.
struct Reader {
    events: mpsc::Receiver<Event>,
    buffer: Vec<u8>,
    assembler: Assembler,
    /// A receive is pending (its completion still to come: WinHTTP writes into the buffer until then).
    pending: bool,
}

/// The sending side's state.
struct Writer {
    events: mpsc::Receiver<Event>,
    /// What a send hands WinHTTP, kept until its completion.
    pending: Vec<u8>,
    busy: bool,
}

/// A WinHTTP WebSocket.
struct WinWs {
    socket: *mut c_void,
    reader: Mutex<Reader>,
    writer: Mutex<Writer>,
    closes: Mutex<mpsc::Receiver<Event>>,
    /// The reason a close frame went with (WinHTTP's until it completes).
    reason: Mutex<Vec<u8>>,
    close_sent: Mutex<Option<Instant>>,
    over: AtomicBool,
    aborted: AtomicBool,
    handle_closed: AtomicBool,
    max_message: usize,
    // (closed after the WebSocket's handle: the struct's own drop runs first)
    _connection: Internet,
    _session: Internet,
}

// SAFETY: WinHTTP's handles may be used from any thread; the WebSocket's state is behind its locks, its buffers
// WinHTTP's only while an operation of theirs is pending.
unsafe impl Send for WinWs {}
// SAFETY: as above.
unsafe impl Sync for WinWs {}

impl WinWs {
    fn close_sent(&self) -> Option<Instant> {
        *self.close_sent.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn stopped(&self) -> WsError {
        if self.aborted.load(Ordering::SeqCst) { WsError::Cancelled } else { WsError::Closed }
    }

    /// Closes the WebSocket's handle once (what is pending ends with an error, then HANDLE_CLOSING).
    fn end(&self) {
        self.over.store(true, Ordering::SeqCst);
        if !self.handle_closed.swap(true, Ordering::SeqCst) {
            // SAFETY: the WebSocket's handle, closed once.
            let _ = unsafe { WinHttpCloseHandle(self.socket) };
        }
    }

    /// The close frame sent once (`WinHttpWebSocketShutdown`: the server's comes to a receive).
    fn shutdown(&self, code: u16, reason: &str) -> Result<(), WsError> {
        {
            let mut sent = self.close_sent.lock().unwrap_or_else(|e| e.into_inner());
            if sent.is_some() || self.over.load(Ordering::SeqCst) {
                return Ok(());
            }
            *sent = Some(Instant::now());
        }
        let mut kept = self.reason.lock().unwrap_or_else(|e| e.into_inner());
        *kept = frame::close_payload(Some(code), reason).split_off(2);
        // SAFETY: the WebSocket is alive; the reason is kept by the connection (never changed again: one close) until
        // its handle's closing.
        let refused = unsafe { WinHttpWebSocketShutdown(self.socket, code, reason_pointer(&kept), kept.len() as u32) };
        if refused == 0 || refused == ERROR_IO_PENDING {
            return Ok(());
        }
        // (nothing went: no close to wait for)
        *self.close_sent.lock().unwrap_or_else(|e| e.into_inner()) = None;
        Err(WsError::Other(format!("WinHTTP refused the close frame ({refused})")))
    }

    /// Fails the connection for `v` (its close frame sent first).
    fn fail(&self, v: Violation) -> WsError {
        // (the close frame given a moment to go before the handle is closed; refused, as where WinHTTP failed the
        // connection itself, nothing is waited for: the handle is closed all the same)
        if self.shutdown(v.code, &v.why).is_ok() {
            let closes = self.closes.lock().unwrap_or_else(|e| e.into_inner());
            let _ = closes.recv_timeout(Duration::from_millis(500));
        }
        self.end();
        if v.code == codes::TOO_BIG { WsError::TooBig(self.max_message) } else { WsError::Protocol(v.why) }
    }

    /// The server's close: its code and reason read, answered (unless ours went first), the connection over.
    fn closed_by_server(&self) -> WsEvent {
        let mut status = 0u16;
        let mut reason = [0u8; 123];
        let mut length = 0u32;
        // SAFETY: the WebSocket is alive (its close came); the buffer has room for the longest reason.
        let read = unsafe {
            WinHttpWebSocketQueryCloseStatus(
                self.socket,
                &mut status,
                Some(reason.as_mut_ptr().cast()),
                reason.len() as u32,
                &mut length,
            )
        };
        let close = if read == 0 && status != codes::NO_STATUS {
            let reason = String::from_utf8_lossy(&reason[..(length as usize).min(reason.len())]).into_owned();
            WsClose { code: Some(status), reason }
        } else {
            WsClose::default()
        };
        let first = {
            let mut sent = self.close_sent.lock().unwrap_or_else(|e| e.into_inner());
            let first = sent.is_none();
            *sent = Some(Instant::now());
            first
        };
        if first {
            let mut kept = self.reason.lock().unwrap_or_else(|e| e.into_inner());
            *kept = close.reason.as_bytes().to_vec();
            let code = close.code.unwrap_or(codes::NO_STATUS);
            // SAFETY: as in `shutdown`: the reason kept by the connection until its handle's closing.
            let started = unsafe { WinHttpWebSocketClose(self.socket, code, reason_pointer(&kept), kept.len() as u32) };
            drop(kept);
            if started == 0 {
                let closes = self.closes.lock().unwrap_or_else(|e| e.into_inner());
                let _ = closes.recv_timeout(CLOSE_WAIT);
            }
        }
        self.end();
        WsEvent::Closed(close)
    }
}

impl Transport for WinWs {
    fn send(&self, message: &WsMessage) -> Result<(), WsError> {
        if self.over.load(Ordering::SeqCst) || self.close_sent().is_some() {
            return Err(self.stopped());
        }
        let mut w = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        if w.busy {
            // (a send whose completion never came: the connection is being given up)
            return Err(self.stopped());
        }
        let (kind, bytes) = match message {
            WsMessage::Text(text) => (WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE, text.as_bytes()),
            WsMessage::Binary(bytes) => (WINHTTP_WEB_SOCKET_BINARY_MESSAGE_BUFFER_TYPE, bytes.as_slice()),
        };
        w.pending = bytes.to_vec();
        let length = u32::try_from(w.pending.len()).map_err(|_| WsError::Other("a message of 4 GiB or more".into()))?;
        // SAFETY: the WebSocket is alive; the bytes are the connection's (`pending`), untouched until the send's
        // completion (waited for below) or the handle's closing (the drop waits for it).
        let code = unsafe {
            WinHttpWebSocketSend(
                self.socket,
                kind,
                (length > 0).then(|| std::slice::from_raw_parts(w.pending.as_ptr(), w.pending.len())),
            )
        };
        if code != 0 {
            return Err(if self.aborted.load(Ordering::SeqCst) {
                WsError::Cancelled
            } else {
                WsError::Lost(format!("WinHTTP refused the send (error {code})"))
            });
        }
        w.busy = true;
        let given_up = Instant::now();
        loop {
            match w.events.recv_timeout(TICK) {
                Ok(Event::Written) => {
                    w.busy = false;
                    return Ok(());
                }
                Ok(Event::Error(code)) => {
                    w.busy = false;
                    self.end();
                    return Err(if self.aborted.load(Ordering::SeqCst) {
                        WsError::Cancelled
                    } else {
                        WsError::Lost(format!("the send failed (WinHTTP error {code})"))
                    });
                }
                Ok(Event::Closing) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                    w.busy = false;
                    return Err(self.stopped());
                }
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if self.aborted.load(Ordering::SeqCst) && given_up.elapsed() >= CLOSING_WAIT {
                        // (WinHTTP may still read it: let go of, not freed)
                        std::mem::forget(std::mem::take(&mut w.pending));
                        return Err(WsError::Cancelled);
                    }
                }
            }
        }
    }

    fn receive(&self) -> Result<WsEvent, WsError> {
        let mut guard = self.reader.lock().unwrap_or_else(|e| e.into_inner());
        let r = &mut *guard;
        loop {
            if self.over.load(Ordering::SeqCst) && !r.pending {
                return Err(self.stopped());
            }
            if !r.pending {
                if r.buffer.len() < PART {
                    r.buffer.resize(PART, 0);
                }
                let (mut read, mut kind) = (0u32, WINHTTP_WEB_SOCKET_BUFFER_TYPE(0));
                // SAFETY: the WebSocket is alive; the buffer is the connection's, WinHTTP's until the receive's
                // completion (waited for below) or the handle's closing (the drop waits for it); the counts are
                // the completion's in asynchronous mode (pointers to locals that it doesn't keep).
                let code = unsafe {
                    WinHttpWebSocketReceive(
                        self.socket,
                        r.buffer.as_mut_ptr().cast(),
                        r.buffer.len() as u32,
                        &mut read,
                        &mut kind,
                    )
                };
                if code != 0 {
                    if let Some(v) = broken_by_server(code).filter(|_| !self.aborted.load(Ordering::SeqCst)) {
                        return Err(self.fail(v));
                    }
                    self.end();
                    return Err(if self.aborted.load(Ordering::SeqCst) {
                        WsError::Cancelled
                    } else {
                        WsError::Lost(format!("WinHTTP refused the receive (error {code})"))
                    });
                }
                r.pending = true;
            }
            let event = match r.events.recv_timeout(TICK) {
                Ok(event) => event,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if self.close_sent().is_some_and(|sent| sent.elapsed() >= CLOSE_WAIT) {
                        self.end();
                    }
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => Event::Closing,
            };
            match event {
                Event::Read(n, kind) => {
                    r.pending = false;
                    let part = r.buffer[..(n as usize).min(r.buffer.len())].to_vec();
                    let (opcode, fin) = match kind {
                        WINHTTP_WEB_SOCKET_CLOSE_BUFFER_TYPE => return Ok(self.closed_by_server()),
                        WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE => (Opcode::Text, true),
                        WINHTTP_WEB_SOCKET_UTF8_FRAGMENT_BUFFER_TYPE => (Opcode::Text, false),
                        WINHTTP_WEB_SOCKET_BINARY_FRAGMENT_BUFFER_TYPE => (Opcode::Binary, false),
                        _ => (Opcode::Binary, true),
                    };
                    let opcode = if r.assembler.in_message() { Opcode::Continuation } else { opcode };
                    match r.assembler.push(Frame { fin, opcode, payload: part }) {
                        Ok(Some(message)) => return Ok(WsEvent::Message(message)),
                        Ok(None) => {}
                        Err(v) => return Err(self.fail(v)),
                    }
                }
                Event::Error(code) => {
                    r.pending = false;
                    let answered = self.close_sent().is_some();
                    self.end();
                    return Err(if self.aborted.load(Ordering::SeqCst) {
                        WsError::Cancelled
                    } else if answered {
                        WsError::Lost("the server didn't answer the close frame".into())
                    } else {
                        WsError::Lost(format!("the connection ended without a close frame (WinHTTP error {code})"))
                    });
                }
                Event::Closing => {
                    r.pending = false;
                    return Err(self.stopped());
                }
                _ => {}
            }
        }
    }

    fn close(&self, code: u16, reason: &str) -> Result<(), WsError> {
        self.shutdown(code, reason)
    }

    fn abort(&self) {
        self.aborted.store(true, Ordering::SeqCst);
        self.end();
    }
}

impl Drop for WinWs {
    fn drop(&mut self) {
        self.end();
        // The buffers aren't let go until WinHTTP is done with them (HANDLE_CLOSING); were it never to come, they are
        // leaked rather than freed under it.
        let closes = self.closes.get_mut().unwrap_or_else(|e| e.into_inner());
        let deadline = Instant::now() + CLOSING_WAIT;
        loop {
            match closes.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(Event::Closing) => return,
                Ok(_) => {}
                Err(_) => {
                    let r = self.reader.get_mut().unwrap_or_else(|e| e.into_inner());
                    std::mem::forget(std::mem::take(&mut r.buffer));
                    let w = self.writer.get_mut().unwrap_or_else(|e| e.into_inner());
                    std::mem::forget(std::mem::take(&mut w.pending));
                    let reason = self.reason.get_mut().unwrap_or_else(|e| e.into_inner());
                    std::mem::forget(std::mem::take(reason));
                    return;
                }
            }
        }
    }
}

/// `request` through WinHTTP: a session of its own (the system's proxies), the upgrade, the WebSocket.
pub(crate) fn connect(
    request: &WsRequest<'_>,
    url: &Url,
    cancelled: &dyn Fn() -> bool,
) -> Result<WsConnection, WsError> {
    let clock = ConnectClock::of(request);
    let agent = request
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        .map_or_else(|| "KompozR".to_string(), |(_, v)| v.clone());
    let agent = wide(&agent);
    let open = |access| {
        // SAFETY: the agent's wide string lives through the call; no proxy names.
        Internet::made(
            unsafe { WinHttpOpen(PCWSTR(agent.as_ptr()), access, PCWSTR::null(), PCWSTR::null(), WINHTTP_FLAG_ASYNC) },
            "WinHttpOpen",
        )
    };
    let session = open(WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY)
        .or_else(|_| open(WINHTTP_ACCESS_TYPE_DEFAULT_PROXY))
        .map_err(WsError::from)?;
    // SAFETY: the session's handle; the callback is WINHTTP_STATUS_CALLBACK's type, inherited by the handles made
    // from it; the options' buffers DWORDs read during the calls.
    unsafe {
        WinHttpSetStatusCallback(session.0, Some(callback), NOTIFICATIONS, 0);
        if let Some(interval) = request.ping_interval {
            let ms =
                u32::try_from(interval.as_millis()).unwrap_or(u32::MAX).max(WINHTTP_WEB_SOCKET_MIN_KEEPALIVE_VALUE);
            let _ = WinHttpSetOption(
                Some(session.0),
                WINHTTP_OPTION_WEB_SOCKET_KEEPALIVE_INTERVAL,
                Some(&ms.to_ne_bytes()),
            );
        }
    }
    let host = wide(url.host.trim_start_matches('[').trim_end_matches(']'));
    // SAFETY: the session is alive; the host's wide string lives through the call.
    let connection = Internet::made(
        unsafe { WinHttpConnect(session.0, PCWSTR(host.as_ptr()), url.port_or_default(), 0) },
        "WinHttpConnect",
    )
    .map_err(WsError::from)?;
    let verb = wide("GET");
    let object = wide(&url.request_target());
    let flags = if url.scheme == "wss" { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
    // SAFETY: the connection is alive; the wide strings live through the call.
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
        return Err(WsError::Other(format!(
            "WinHttpOpenRequest failed ({})",
            kompoz_platform_sys::windows::sys::last_error()
        )));
    }
    let (sender, events) = mpsc::channel();
    let context = Arc::into_raw(Arc::new(Context::Request(sender))) as usize;
    // SAFETY: the request's handle; its context the `Arc`'s reference given to it (taken back at HANDLE_CLOSING);
    // refused, the reference is taken back here and the handle closed (no notification carries a context then).
    if unsafe { WinHttpSetOption(Some(handle), WINHTTP_OPTION_CONTEXT_VALUE, Some(&context.to_ne_bytes())) }.is_err() {
        // SAFETY: as above.
        unsafe {
            drop(Arc::from_raw(context as *const Context));
            let _ = WinHttpCloseHandle(handle);
        }
        return Err(WsError::Other("WinHTTP refused the request's context".into()));
    }
    let upgrade = Upgrade { handle, events };
    let refused = |what: &str, e: ::windows::core::Error| WsError::Other(format!("WinHTTP refused {what} ({e})"));
    // SAFETY: the request is alive; each option's buffer read during the call (the upgrade's none). The connect's
    // timeout is every one of the upgrade's (Wine's WinHTTP waits for the answer on this thread, so its receive
    // timeout is what ends that wait there); the WebSocket's receives have none (below).
    unsafe {
        let off = (WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS).to_ne_bytes();
        WinHttpSetOption(Some(handle), WINHTTP_OPTION_DISABLE_FEATURE, Some(&off))
            .map_err(|e| refused("its options", e))?;
        WinHttpSetOption(Some(handle), WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET, None)
            .map_err(|e| refused("the WebSocket upgrade", e))?;
        let close_timeout = u32::try_from(CLOSE_WAIT.as_millis()).unwrap_or(u32::MAX);
        let _ =
            WinHttpSetOption(Some(handle), WINHTTP_OPTION_WEB_SOCKET_CLOSE_TIMEOUT, Some(&close_timeout.to_ne_bytes()));
        let connect = ms(request.connect_timeout);
        let _ = WinHttpSetTimeouts(handle, connect, connect, connect, connect);
    }
    let lines: String = request.headers.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
    if !lines.is_empty() {
        let lines: Vec<u16> = lines.encode_utf16().collect();
        // SAFETY: the request is alive; the headers' text is read during the call.
        unsafe { WinHttpAddRequestHeaders(handle, &lines, WINHTTP_ADDREQ_FLAG_ADD) }
            .map_err(|e| refused("the headers", e))?;
    }
    let failed = |e: ::windows::core::Error| connect_failure(e.code().0 as u32 & 0xFFFF, false);
    // SAFETY: the request is alive; no headers or body here; its context the one set above.
    unsafe { WinHttpSendRequest(handle, None, None, 0, 0, context) }.map_err(failed)?;
    upgrade.expect(&clock, cancelled, false, |e| matches!(e, Event::SendComplete))?;
    // SAFETY: the request is alive, sent.
    unsafe { WinHttpReceiveResponse(handle, std::ptr::null_mut()) }
        .map_err(|e| connect_failure(e.code().0 as u32 & 0xFFFF, true))?;
    upgrade.expect(&clock, cancelled, true, |e| matches!(e, Event::HeadersAvailable))?;
    // SAFETY: the request is alive, its headers available.
    let mut head = unsafe { head_of(handle, &url.to_string(), false) };
    if head.status != 101 {
        return Err(WsError::Handshake { status: head.status, why: "the server didn't switch protocols".into() });
    }
    let protocol = handshake::check_protocol(&head, &handshake::offered_protocols(request.headers))?;
    head.reason = "Switching Protocols".into();
    let (read, reads) = mpsc::channel();
    let (write, writes) = mpsc::channel();
    let (close, closes) = mpsc::channel();
    let context = Arc::into_raw(Arc::new(Context::Socket { read, write, close })) as usize;
    // SAFETY: the request is alive, its answer a 101; the WebSocket's context the `Arc`'s reference given to it
    // (taken back at its HANDLE_CLOSING); none made, the reference is taken back here.
    let socket = unsafe { WinHttpWebSocketCompleteUpgrade(handle, Some(context)) };
    if socket.is_null() {
        // SAFETY: as above: no handle carries the context.
        drop(unsafe { Arc::from_raw(context as *const Context) });
        return Err(WsError::Handshake {
            status: 101,
            why: format!("WinHTTP refused the upgrade ({})", kompoz_platform_sys::windows::sys::last_error()),
        });
    }
    drop(upgrade);
    // SAFETY: the WebSocket's handle; a DWORD read during the call. (A WebSocket waits for its next message as long
    // as it is open: no receive or send timeout of the upgrade's carried over.)
    unsafe {
        for option in [WINHTTP_OPTION_RECEIVE_TIMEOUT, WINHTTP_OPTION_SEND_TIMEOUT] {
            let _ = WinHttpSetOption(Some(socket), option, Some(&0u32.to_ne_bytes()));
        }
    }
    let transport = WinWs {
        socket,
        reader: Mutex::new(Reader {
            events: reads,
            buffer: vec![0u8; PART],
            assembler: Assembler::new(request.max_message_size),
            pending: false,
        }),
        writer: Mutex::new(Writer { events: writes, pending: Vec::new(), busy: false }),
        closes: Mutex::new(closes),
        reason: Mutex::new(Vec::new()),
        close_sent: Mutex::new(None),
        over: AtomicBool::new(false),
        aborted: AtomicBool::new(false),
        handle_closed: AtomicBool::new(false),
        max_message: request.max_message_size,
        _connection: connection,
        _session: session,
    };
    Ok(WsConnection::new(Box::new(transport), head, protocol, WsClientKind::WinHttp))
}
