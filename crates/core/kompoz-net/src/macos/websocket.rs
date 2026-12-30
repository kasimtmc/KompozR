//! [`ws_connect`](crate::websocket::ws_connect) on macOS: `NSURLSessionWebSocketTask` (macOS 10.15 on: the system's
//! proxies, certificates and framing; its pongs and its answer to the server's close are its own). A session of its
//! own per connection (no cookies, no cache, no redirect followed: its delegate refuses each) whose delegate tells
//! the open, the server's close and the end through a channel; each receive, send and ping is the task's call with
//! a completion block that tells its own through one too. Waits are a second at a time so that cancel, the
//! connect's deadline and the pings are looked at between. The task's `maximumMessageSize` is the request's limit.
//!
//! What it can't say as the other clients do: the 101's headers are the session's dictionary (as `macos::http`'s
//! heads), and a message over the limit or a server breaking the protocol is the session's failure, told as
//! [`WsError::Lost`] unless it says which.
//!
//! An FFI module: its `unsafe` blocks say why they hold.

#![allow(unsafe_code)]

use super::http::{bytes, head_of, text};
use crate::http::url::Url;
use crate::websocket::frame::codes;
use crate::websocket::{
    CLOSE_WAIT, ConnectClock, PingDue, Pings, TICK, Transport, WsClientKind, WsClose, WsConnection, WsError, WsEvent,
    WsMessage, WsRequest, handshake,
};
use block2::{Block, RcBlock};
use objc2::rc::{Allocated, Retained, autoreleasepool};
use objc2::runtime::{AnyObject, NSObject};
use objc2::{AnyThread, DefinedClass, class, define_class, msg_send};
use objc2_foundation::NSString;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::Instant;

/// `NSURLErrorDomain`'s codes and `NSPOSIXErrorDomain`'s `EMSGSIZE` it tells apart.
const CANCELLED: isize = -999;
const TIMED_OUT: isize = -1001;
const BAD_SERVER_RESPONSE: isize = -1011;
const EMSGSIZE: isize = 40;

/// What the task's delegate and its completion blocks tell.
enum Event {
    /// Opened, with the subprotocol the server chose.
    Open(Option<String>),
    /// A receive's message, or its error's code, domain's being POSIX's, and what it says.
    Message(Result<WsMessage, (isize, bool, String)>),
    /// A ping's pong came (or its error).
    Pong,
    /// The server's close: its code and reason.
    Closed(isize, Vec<u8>),
    /// The task ended: its error's code and what it says, if it failed.
    Done(Option<(isize, String)>),
}

/// An `NSError`'s code, whether its domain is POSIX's, and its description (none for nil).
///
/// # Safety
/// `error` is nil or an `NSError`.
unsafe fn error_of(error: *mut AnyObject) -> Option<(isize, bool, String)> {
    if error.is_null() {
        return None;
    }
    // SAFETY: (the caller's) an NSError: its code, its domain and its description (NSStrings).
    unsafe {
        let code: isize = msg_send![error, code];
        let domain: *mut AnyObject = msg_send![error, domain];
        let description: *mut AnyObject = msg_send![error, localizedDescription];
        let posix = text(domain).is_some_and(|d| d == "NSPOSIXErrorDomain");
        Some((code, posix, text(description).unwrap_or_else(|| "the WebSocket failed".into())))
    }
}

/// What the task's delegate keeps: where it tells what comes.
pub struct DelegateIvars {
    events: mpsc::Sender<Event>,
}

define_class!(
    // SAFETY: NSObject's subclassing rules are kept: nothing of NSObject's is overridden; its methods are
    // NSURLSessionWebSocketDelegate's (and NSURLSessionTaskDelegate's), called one at a time on the session's own
    // serial queue.
    #[unsafe(super(NSObject))]
    #[name = "KompozWebSocketDelegate"]
    #[ivars = DelegateIvars]
    struct Delegate;

    impl Delegate {
        #[unsafe(method(URLSession:webSocketTask:didOpenWithProtocol:))]
        fn opened(&self, _session: &AnyObject, _task: &AnyObject, protocol: *mut AnyObject) {
            // SAFETY: the delegate method's NSString or nil.
            let protocol = unsafe { text(protocol) }.filter(|p| !p.is_empty());
            let _ = self.ivars().events.send(Event::Open(protocol));
        }

        #[unsafe(method(URLSession:webSocketTask:didCloseWithCode:reason:))]
        fn closed(&self, _session: &AnyObject, _task: &AnyObject, code: isize, reason: *mut AnyObject) {
            // SAFETY: the delegate method's NSData or nil.
            let reason = unsafe { bytes(reason) };
            let _ = self.ivars().events.send(Event::Closed(code, reason));
        }

        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn completed(&self, _session: &AnyObject, _task: &AnyObject, error: *mut AnyObject) {
            // SAFETY: the delegate method's NSError or nil.
            let failed = unsafe { error_of(error) }.map(|(code, _, what)| (code, what));
            let _ = self.ivars().events.send(Event::Done(failed));
        }

        #[unsafe(method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:))]
        fn redirected(
            &self,
            _session: &AnyObject,
            _task: &AnyObject,
            _response: &AnyObject,
            _request: &AnyObject,
            handler: &Block<dyn Fn(*mut AnyObject)>,
        ) {
            // Never followed (a WebSocket's upgrade isn't redirected: the answer fails it).
            handler.call((std::ptr::null_mut(),));
        }
    }
);

/// A received `NSURLSessionWebSocketMessage`: its text or its data.
///
/// # Safety
/// `message` is an `NSURLSessionWebSocketMessage`.
unsafe fn message_of(message: *mut AnyObject) -> WsMessage {
    // SAFETY: (the caller's) its type (0 data, 1 string), then the one it has.
    unsafe {
        let kind: isize = msg_send![message, type];
        if kind == 1 {
            let s: *mut AnyObject = msg_send![message, string];
            WsMessage::Text(text(s).unwrap_or_default())
        } else {
            let d: *mut AnyObject = msg_send![message, data];
            WsMessage::Binary(bytes(d))
        }
    }
}

/// The receiving side's state.
struct Reader {
    events: mpsc::Receiver<Event>,
    /// A receive is pending (its block still to tell).
    pending: bool,
    pings: Pings,
}

/// A WebSocket task.
struct UrlSessionWs {
    task: Retained<AnyObject>,
    reader: Mutex<Reader>,
    /// Where receives, pongs and the delegate tell (the blocks are given clones).
    events: mpsc::Sender<Event>,
    /// Sends' completions, waited for one send at a time.
    writer: Mutex<(mpsc::Sender<Option<String>>, mpsc::Receiver<Option<String>>)>,
    close_sent: Mutex<Option<Instant>>,
    over: AtomicBool,
    aborted: AtomicBool,
    max_message: usize,
}

// SAFETY: NSURLSessionTask's methods may be called from any thread; the rest is behind locks or atomic.
unsafe impl Send for UrlSessionWs {}
// SAFETY: as above.
unsafe impl Sync for UrlSessionWs {}

impl UrlSessionWs {
    fn stopped(&self) -> WsError {
        if self.aborted.load(Ordering::SeqCst) { WsError::Cancelled } else { WsError::Closed }
    }

    fn close_sent(&self) -> Option<Instant> {
        *self.close_sent.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The close frame sent once (`cancelWithCloseCode:reason:`).
    fn cancel_with(&self, code: u16, reason: &str) {
        {
            let mut sent = self.close_sent.lock().unwrap_or_else(|e| e.into_inner());
            if sent.is_some() || self.over.load(Ordering::SeqCst) {
                return;
            }
            *sent = Some(Instant::now());
        }
        autoreleasepool(|_| {
            // SAFETY: NSData's constructor of the reason's bytes (copied); the task's close with the code (an
            // NSInteger) and that data.
            unsafe {
                let data: Retained<AnyObject> =
                    msg_send![class!(NSData), dataWithBytes: reason.as_ptr().cast::<c_void>(), length: reason.len()];
                let _: () = msg_send![&*self.task, cancelWithCloseCode: code as isize, reason: &*data];
            }
        });
    }

    /// Ends the task (what is pending fails).
    fn end(&self) {
        self.over.store(true, Ordering::SeqCst);
        // SAFETY: NSURLSessionTask's `cancel` (callable from any thread, more than once).
        let _: () = unsafe { msg_send![&*self.task, cancel] };
    }

    /// The task's close code and reason as it tells them (0: none came).
    fn task_close(&self) -> Option<WsClose> {
        // SAFETY: NSURLSessionWebSocketTask's `closeCode` (an NSInteger) and `closeReason` (an NSData or nil).
        let (code, reason) = unsafe {
            let code: isize = msg_send![&*self.task, closeCode];
            let reason: *mut AnyObject = msg_send![&*self.task, closeReason];
            (code, bytes(reason))
        };
        (code != 0).then(|| close_of(code, &reason))
    }

    /// The connection ended by the server's close (or ours answered): the close told.
    fn closed(&self, close: WsClose) -> WsEvent {
        self.over.store(true, Ordering::SeqCst);
        WsEvent::Closed(close)
    }

    fn receive_one(&self, r: &mut Reader) {
        let events = self.events.clone();
        let block = RcBlock::new(move |message: *mut AnyObject, error: *mut AnyObject| {
            // SAFETY: the completion's NSURLSessionWebSocketMessage (when there is no error) or nil, and its NSError
            // or nil.
            let result = unsafe {
                match error_of(error) {
                    Some(e) => Err(e),
                    None if message.is_null() => Err((0, false, "no message".into())),
                    None => Ok(message_of(message)),
                }
            };
            let _ = events.send(Event::Message(result));
        });
        // SAFETY: the task's receive with its completion block (copied by the call).
        let _: () = unsafe { msg_send![&*self.task, receiveMessageWithCompletionHandler: &*block] };
        r.pending = true;
    }

    fn ping(&self) {
        let events = self.events.clone();
        let block = RcBlock::new(move |_error: *mut AnyObject| {
            let _ = events.send(Event::Pong);
        });
        // SAFETY: the task's ping with its pong's block (copied by the call).
        let _: () = unsafe { msg_send![&*self.task, sendPingWithPongReceiveHandler: &*block] };
    }

    /// After a receive failed: the server's close if it comes now (the delegate tells it after the receive's
    /// failure), else what the failure was.
    fn after_failure(&self, r: &mut Reader, code: isize, posix: bool, what: String) -> Result<WsEvent, WsError> {
        if self.aborted.load(Ordering::SeqCst) || code == CANCELLED && self.close_sent().is_none() {
            self.end();
            return Err(self.stopped());
        }
        let wait = if self.close_sent().is_some() { CLOSE_WAIT } else { TICK };
        let until = Instant::now() + wait;
        while let Ok(event) = r.events.recv_timeout(until.saturating_duration_since(Instant::now())) {
            match event {
                Event::Closed(code, reason) => return Ok(self.closed(close_of(code, &reason))),
                Event::Done(_) => break,
                _ => {}
            }
        }
        if let Some(close) = self.task_close() {
            return Ok(self.closed(close));
        }
        self.end();
        Err(if posix && code == EMSGSIZE {
            WsError::TooBig(self.max_message)
        } else if self.close_sent().is_some() {
            WsError::Lost("the server didn't answer the close frame".into())
        } else {
            WsError::Lost(format!("{what} ({code})"))
        })
    }
}

/// A close as `NSURLSession` tells it (1005: none given).
fn close_of(code: isize, reason: &[u8]) -> WsClose {
    let code = u16::try_from(code).ok().filter(|&c| c != codes::NO_STATUS && c != 0);
    WsClose { code, reason: String::from_utf8_lossy(reason).into_owned() }
}

impl Transport for UrlSessionWs {
    fn send(&self, message: &WsMessage) -> Result<(), WsError> {
        if self.over.load(Ordering::SeqCst) || self.close_sent().is_some() {
            return Err(self.stopped());
        }
        let writer = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let done = writer.0.clone();
        autoreleasepool(|_| {
            let block = RcBlock::new(move |error: *mut AnyObject| {
                // SAFETY: the completion's NSError or nil.
                let failed = unsafe { error_of(error) }.map(|(code, _, what)| format!("{what} ({code})"));
                let _ = done.send(failed);
            });
            // SAFETY: NSURLSessionWebSocketMessage's initializers with an NSString or NSData (both copied); the
            // task's send with its completion block (copied by the call).
            unsafe {
                let allocated: Allocated<AnyObject> = msg_send![class!(NSURLSessionWebSocketMessage), alloc];
                let m: Retained<AnyObject> = match message {
                    WsMessage::Text(t) => msg_send![allocated, initWithString: &*NSString::from_str(t)],
                    WsMessage::Binary(b) => {
                        let data: Retained<AnyObject> =
                            msg_send![class!(NSData), dataWithBytes: b.as_ptr().cast::<c_void>(), length: b.len()];
                        msg_send![allocated, initWithData: &*data]
                    }
                };
                let _: () = msg_send![&*self.task, sendMessage: &*m, completionHandler: &*block];
            }
        });
        loop {
            match writer.1.recv_timeout(TICK) {
                Ok(None) => return Ok(()),
                Ok(Some(why)) => {
                    return Err(if self.aborted.load(Ordering::SeqCst) {
                        WsError::Cancelled
                    } else if self.over.load(Ordering::SeqCst) || self.close_sent().is_some() {
                        WsError::Closed
                    } else {
                        WsError::Lost(why)
                    });
                }
                Err(mpsc::RecvTimeoutError::Timeout) if self.aborted.load(Ordering::SeqCst) => {
                    return Err(WsError::Cancelled);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(self.stopped()),
            }
        }
    }

    fn receive(&self) -> Result<WsEvent, WsError> {
        let mut guard = self.reader.lock().unwrap_or_else(|e| e.into_inner());
        let r = &mut *guard;
        loop {
            if self.over.load(Ordering::SeqCst) {
                return Err(self.stopped());
            }
            if !r.pending {
                autoreleasepool(|_| self.receive_one(r));
            }
            let now = Instant::now();
            if self.close_sent().is_none() {
                match r.pings.due(now) {
                    PingDue::Send(_) => autoreleasepool(|_| self.ping()),
                    PingDue::TimedOut => {
                        self.cancel_with(codes::INTERNAL_ERROR, "Ping timeout");
                        self.end();
                        return Err(WsError::PongTimeout);
                    }
                    PingDue::Nothing => {}
                }
            }
            let event = match r.events.recv_timeout(r.pings.wait(Instant::now())) {
                Ok(event) => event,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if self.close_sent().is_some_and(|sent| sent.elapsed() >= CLOSE_WAIT) {
                        self.end();
                        return Err(WsError::Lost("the server didn't answer the close frame".into()));
                    }
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(self.stopped()),
            };
            match event {
                Event::Message(Ok(message)) => {
                    r.pending = false;
                    let size = match &message {
                        WsMessage::Text(t) => t.len(),
                        WsMessage::Binary(b) => b.len(),
                    };
                    if size > self.max_message {
                        self.cancel_with(codes::TOO_BIG, "message too big");
                        self.end();
                        return Err(WsError::TooBig(self.max_message));
                    }
                    return Ok(WsEvent::Message(message));
                }
                Event::Message(Err((code, posix, what))) => {
                    r.pending = false;
                    return self.after_failure(r, code, posix, what);
                }
                Event::Pong => r.pings.pong(),
                Event::Closed(code, reason) => {
                    // (its receive's failure still to come: not waited for)
                    return Ok(self.closed(close_of(code, &reason)));
                }
                Event::Done(failed) => {
                    self.over.store(true, Ordering::SeqCst);
                    if let Some(close) = self.task_close() {
                        return Ok(WsEvent::Closed(close));
                    }
                    return Err(match failed {
                        _ if self.aborted.load(Ordering::SeqCst) => WsError::Cancelled,
                        Some((code, what)) => WsError::Lost(format!("{what} ({code})")),
                        None => WsError::Lost("the connection ended without a close frame".into()),
                    });
                }
                Event::Open(_) => {}
            }
        }
    }

    fn close(&self, code: u16, reason: &str) -> Result<(), WsError> {
        self.cancel_with(code, reason);
        Ok(())
    }

    fn abort(&self) {
        self.aborted.store(true, Ordering::SeqCst);
        self.end();
    }
}

impl Drop for UrlSessionWs {
    fn drop(&mut self) {
        self.end();
    }
}

/// A session of its own for one task: no cookies, no cache, no timeout of its own (the connect's is this side's),
/// the delegate.
fn session(delegate: &Delegate) -> Retained<AnyObject> {
    let week = 7.0 * 86_400.0;
    // SAFETY: NSURLSessionConfiguration's constructor and setters with their documented types (a BOOL, nil storage
    // and cache, doubles); NSURLSession's constructor with the delegate (kept until the session is invalidated, after
    // its one task) and no queue (a serial one of its own).
    unsafe {
        let configuration: Retained<AnyObject> =
            msg_send![class!(NSURLSessionConfiguration), ephemeralSessionConfiguration];
        let _: () = msg_send![&*configuration, setHTTPShouldSetCookies: false];
        let _: () = msg_send![&*configuration, setHTTPCookieStorage: std::ptr::null_mut::<AnyObject>()];
        let _: () = msg_send![&*configuration, setURLCache: std::ptr::null_mut::<AnyObject>()];
        let _: () = msg_send![&*configuration, setTimeoutIntervalForRequest: week];
        let _: () = msg_send![&*configuration, setTimeoutIntervalForResource: week];
        msg_send![
            class!(NSURLSession),
            sessionWithConfiguration: &*configuration,
            delegate: delegate,
            delegateQueue: std::ptr::null_mut::<AnyObject>()
        ]
    }
}

/// What a task's failure before it opened means (its response's status, if one came).
fn connect_failure(code: isize, what: String, status: Option<u16>) -> WsError {
    match (code, status) {
        (_, Some(status)) if status != 101 => WsError::Handshake { status, why: what },
        (CANCELLED, _) => WsError::Cancelled,
        (TIMED_OUT, _) => WsError::ConnectTimeout,
        (BAD_SERVER_RESPONSE, _) => WsError::Handshake { status: status.unwrap_or(0), why: format!("{what} ({code})") },
        (-1009..=-1003 | -1206..=-1200, _) => WsError::Connect(format!("{what} ({code})")),
        _ => WsError::Other(format!("{what} ({code})")),
    }
}

/// `request` through a WebSocket task of a session of its own.
pub(crate) fn connect(
    request: &WsRequest<'_>,
    url: &Url,
    cancelled: &dyn Fn() -> bool,
) -> Result<WsConnection, WsError> {
    let clock = ConnectClock::of(request);
    let target = url.to_string();
    let (sender, events) = mpsc::channel();
    let task = autoreleasepool(|_| -> Result<Retained<AnyObject>, WsError> {
        let delegate = Delegate::alloc().set_ivars(DelegateIvars { events: sender.clone() });
        // SAFETY: NSURL's and NSMutableURLRequest's constructors and setters with their documented argument types
        // (NSStrings, a BOOL); NSObject's `init`; a WebSocket task of the request, its limit set, resumed; the
        // session let go once its task ends.
        unsafe {
            let nsurl: Option<Retained<AnyObject>> =
                msg_send![class!(NSURL), URLWithString: &*NSString::from_str(&target)];
            let nsurl = nsurl.ok_or_else(|| WsError::Other(format!("{target}: not a URL the system takes")))?;
            let r: Retained<AnyObject> = msg_send![class!(NSMutableURLRequest), requestWithURL: &*nsurl];
            let _: () = msg_send![&*r, setHTTPShouldHandleCookies: false];
            for (name, value) in request.headers {
                let _: () = msg_send![&*r, addValue: &*NSString::from_str(value), forHTTPHeaderField: &*NSString::from_str(name)];
            }
            let delegate: Retained<Delegate> = msg_send![super(delegate), init];
            let session = session(&delegate);
            let task: Retained<AnyObject> = msg_send![&*session, webSocketTaskWithRequest: &*r];
            let limit = isize::try_from(request.max_message_size).unwrap_or(isize::MAX);
            let _: () = msg_send![&*task, setMaximumMessageSize: limit];
            let _: () = msg_send![&*task, resume];
            let _: () = msg_send![&*session, finishTasksAndInvalidate];
            Ok(task)
        }
    })?;
    // SAFETY: NSURLSessionTask's `cancel` (callable from any thread, more than once).
    let cancel = || unsafe {
        let _: () = msg_send![&*task, cancel];
    };
    let status = || -> Option<u16> {
        // SAFETY: the task's response: nil, or an NSHTTPURLResponse (its status an NSInteger).
        unsafe {
            let response: *mut AnyObject = msg_send![&*task, response];
            if response.is_null() {
                return None;
            }
            let code: isize = msg_send![response, statusCode];
            u16::try_from(code).ok()
        }
    };
    let opened = loop {
        if let Err(e) = clock.check(cancelled) {
            cancel();
            return Err(e);
        }
        match events.recv_timeout(clock.tick()) {
            Ok(Event::Open(protocol)) => break protocol,
            Ok(Event::Done(failed)) => {
                let (code, what) = failed.unwrap_or((0, "the task ended before it opened".into()));
                return Err(connect_failure(code, what, status()));
            }
            Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(WsError::Other("the task went".into())),
        }
    };
    // SAFETY: an opened WebSocket task's response: an NSHTTPURLResponse.
    let head = autoreleasepool(|_| unsafe {
        let response: *mut AnyObject = msg_send![&*task, response];
        response.as_ref().map(|r| head_of(r, &target))
    })
    .unwrap_or_else(|| crate::http::HttpHead { status: 101, final_url: target.clone(), ..Default::default() });
    let offered = handshake::offered_protocols(request.headers);
    let protocol = match handshake::check_protocol(&head, &offered) {
        Ok(p) => p.or(opened).filter(|p| offered.contains(p)),
        Err(e) => {
            cancel();
            return Err(e);
        }
    };
    let transport = UrlSessionWs {
        task,
        reader: Mutex::new(Reader { events, pending: false, pings: Pings::of(request) }),
        events: sender,
        writer: Mutex::new(mpsc::channel()),
        close_sent: Mutex::new(None),
        over: AtomicBool::new(false),
        aborted: AtomicBool::new(false),
        max_message: request.max_message_size,
    };
    Ok(WsConnection::new(Box::new(transport), head, protocol, WsClientKind::UrlSession))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closes_as_the_session_tells_them() {
        assert_eq!(close_of(1000, b"done"), WsClose { code: Some(1000), reason: "done".into() });
        assert_eq!(close_of(1005, b""), WsClose { code: None, reason: String::new() });
        assert!(matches!(connect_failure(-1011, "bad".into(), Some(403)), WsError::Handshake { status: 403, .. }));
        assert_eq!(connect_failure(-999, "x".into(), None), WsError::Cancelled);
        assert_eq!(connect_failure(-1001, "x".into(), None), WsError::ConnectTimeout);
        assert!(matches!(connect_failure(-1004, "x".into(), None), WsError::Connect(_)));
    }
}
