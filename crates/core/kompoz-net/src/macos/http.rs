//! The core HTTP layer on macOS: `NSURLSession` (the system's client: its proxies, certificates, HTTP/2 and HTTP/3),
//! a session of its own per hop whose delegate tells this thread what comes (the upload's progress, the head, the
//! body's parts, the end) through a channel, waited for a second at a time so that cancel and the whole exchange's
//! deadline are asked about once a second (cancelling the task ends it). Redirects are followed by the core's
//! [`redirect`](crate::http::redirect) rules, never by the session (its delegate refuses each); its cookies and its
//! cache are off (`HTTPShouldSetCookies` NO, no cookie storage, no URL cache: cookies are kompoz-http's). A request
//! with a body is an upload task (the session's progress of a body, `didSendBodyData`, is told for those): its bytes
//! the task's data, a streamed body the input end of a bound pair of streams that the delegate hands over when the
//! session asks for it (`needNewBodyStream`, once: a body read as it goes can't be read again), written from this
//! thread as the session reads it. The upload's progress is the task's count of the body's bytes sent, read as the
//! exchange goes too (the delegate is told it only now and then: a small body sent fast may go without a word), and
//! ends at the whole body when the answer's head comes, as the other clients' progress does: a body handed over in
//! full whose answer isn't a refusal (a status under 400) was sent, whatever count the session told by then.
//!
//! What it can't say as the other clients do: the head's headers are the session's dictionary (a repeated header
//! comes once, its values joined with commas), its version is HTTP/1.1 whatever was spoken (the session tells the
//! protocol only after the exchange), and a connection not made within `connect_timeout` is told from no answer and
//! no upload progress in that time (the session has no timeout of the connection alone).
//!
//! An FFI module: its `unsafe` blocks say why they hold.

#![allow(unsafe_code)]

use crate::http::head::{has_no_body, make_head, split_set_cookie};
use crate::http::{
    Deadlines, HttpBodyReader, HttpClientKind, HttpError, HttpExchange, HttpFeatures, HttpHead, HttpRequest,
    HttpRequestBody, HttpVersion, redirect, url,
};
use block2::Block;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, Bool, NSObject};
use objc2::{AnyThread, DefinedClass, class, define_class, msg_send};
use objc2_foundation::NSString;
use std::ffi::{CStr, c_char, c_void};
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

/// The most of a streamed body read at once.
const PART: usize = 64 * 1024;
/// `NSURLSessionResponseAllow`.
const RESPONSE_ALLOW: isize = 1;
/// `NSURLErrorDomain`'s codes it tells apart.
const CANCELLED: isize = -999;
const TIMED_OUT: isize = -1001;
const CONNECTION_LOST: isize = -1005;
const INSECURE: isize = -1022;

/// What a task's delegate tells the thread that drives it.
enum Event {
    /// The body's bytes sent so far (`didSendBodyData`'s `totalBytesSent`).
    Upload(u64),
    Head(HttpHead),
    Data(Vec<u8>),
    /// The task ended: its error's `NSURLErrorDomain` code and what it says, if it failed.
    Done(Option<(isize, String)>),
}

/// An `NSString`'s text (none for nil).
///
/// # Safety
/// `s` is nil or an `NSString`.
pub(super) unsafe fn text(s: *mut AnyObject) -> Option<String> {
    if s.is_null() {
        return None;
    }
    // SAFETY: the caller says it is an NSString; UTF8String's C string lives as long as the autorelease pool.
    let c: *const c_char = unsafe { msg_send![s, UTF8String] };
    // SAFETY: a NUL-terminated string when not null.
    (!c.is_null()).then(|| unsafe { CStr::from_ptr(c) }.to_string_lossy().into_owned())
}

/// An `NSData`'s bytes (none for nil).
///
/// # Safety
/// `data` is nil or an `NSData`.
pub(super) unsafe fn bytes(data: *mut AnyObject) -> Vec<u8> {
    if data.is_null() {
        return Vec::new();
    }
    // SAFETY: the caller says it is an NSData: `length` bytes at `bytes`, alive while it is (copied here).
    unsafe {
        let bytes: *const c_void = msg_send![data, bytes];
        let length: usize = msg_send![data, length];
        if bytes.is_null() || length == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(bytes.cast::<u8>(), length).to_vec()
        }
    }
}

/// The head of an `NSHTTPURLResponse` (`url` the request's: the session follows no redirect).
///
/// # Safety
/// `response` is an `NSHTTPURLResponse`.
pub(super) unsafe fn head_of(response: &AnyObject, url: &str) -> HttpHead {
    // SAFETY: the caller says it is an NSHTTPURLResponse: its status and its headers' dictionary of NSStrings.
    unsafe {
        let status: isize = msg_send![response, statusCode];
        let fields: *mut AnyObject = msg_send![response, allHeaderFields];
        let mut headers = Vec::new();
        if !fields.is_null() {
            let keys: *mut AnyObject = msg_send![fields, allKeys];
            let count: usize = msg_send![keys, count];
            for i in 0..count {
                let key: *mut AnyObject = msg_send![keys, objectAtIndex: i];
                let value: *mut AnyObject = msg_send![fields, objectForKey: key];
                if let (Some(k), Some(v)) = (text(key), text(value)) {
                    // (its Set-Cookies joined with commas: each cookie its own header again, as they came)
                    if k.eq_ignore_ascii_case("set-cookie") {
                        headers.extend(split_set_cookie(&v).into_iter().map(|c| (k.clone(), c)));
                    } else {
                        headers.push((k, v));
                    }
                }
            }
        }
        let status = u16::try_from(status).unwrap_or(0);
        // (no reason: NSURLSession doesn't give the status line's — `localizedStringForStatusCode` is the system's
        // words in the user's language, "no error" for a 200 — so the code's standard one stands, as Ktor's Darwin
        // engine has it; the session decodes a body whose Content-Encoding it knows whatever the request asked for)
        make_head(HttpVersion::Http11, status, String::new(), headers, url.to_string(), true)
    }
}

/// What a task's delegate keeps: where it tells what comes, the request's URL (the head's), and a streamed body's
/// input stream until the session asks for it.
pub struct ExchangeIvars {
    events: mpsc::Sender<Event>,
    url: String,
    body_stream: Mutex<Option<Retained<AnyObject>>>,
}

define_class!(
    // SAFETY: NSObject's subclassing rules are kept: nothing of NSObject's is overridden; its methods are
    // NSURLSessionDataDelegate's, called one at a time on the session's own serial queue.
    #[unsafe(super(NSObject))]
    #[name = "KompozHttpExchange"]
    #[ivars = ExchangeIvars]
    struct Exchange;

    impl Exchange {
        #[unsafe(method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:))]
        fn redirected(
            &self,
            _session: &AnyObject,
            _task: &AnyObject,
            _response: &AnyObject,
            _request: &AnyObject,
            handler: &Block<dyn Fn(*mut AnyObject)>,
        ) {
            // Never followed here (the core's rules follow it: nil delivers the redirect as the answer).
            handler.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(URLSession:task:needNewBodyStream:))]
        fn body_stream(&self, _session: &AnyObject, _task: &AnyObject, handler: &Block<dyn Fn(*mut AnyObject)>) {
            // The bound pair's input end, the first time; nil after (what was read of the body is gone, so a task
            // that would send it again fails).
            let stream = self.ivars().body_stream.lock().unwrap_or_else(PoisonError::into_inner).take();
            // (the session retains the stream it is given)
            handler.call((stream.as_ref().map_or(std::ptr::null_mut(), |s| Retained::as_ptr(s).cast_mut()),));
        }

        #[unsafe(method(URLSession:task:didSendBodyData:totalBytesSent:totalBytesExpectedToSend:))]
        fn sent(&self, _session: &AnyObject, _task: &AnyObject, _part: i64, sent: i64, _expected: i64) {
            let _ = self.ivars().events.send(Event::Upload(u64::try_from(sent).unwrap_or(0)));
        }

        #[unsafe(method(URLSession:dataTask:didReceiveResponse:completionHandler:))]
        fn answered(
            &self,
            _session: &AnyObject,
            _task: &AnyObject,
            response: &AnyObject,
            handler: &Block<dyn Fn(isize)>,
        ) {
            // SAFETY: an http(s) task's response: an NSHTTPURLResponse.
            let head = unsafe { head_of(response, &self.ivars().url) };
            let _ = self.ivars().events.send(Event::Head(head));
            handler.call((RESPONSE_ALLOW,));
        }

        #[unsafe(method(URLSession:dataTask:didReceiveData:))]
        fn received(&self, _session: &AnyObject, _task: &AnyObject, data: &AnyObject) {
            // SAFETY: the delegate method's NSData.
            let data = unsafe { bytes(std::ptr::from_ref(data).cast_mut()) };
            let _ = self.ivars().events.send(Event::Data(data));
        }

        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn completed(&self, _session: &AnyObject, _task: &AnyObject, error: *mut AnyObject) {
            // SAFETY: the delegate method's NSError or nil: its code and its description (an NSString).
            let failed = (!error.is_null()).then(|| unsafe {
                let code: isize = msg_send![error, code];
                let description: *mut AnyObject = msg_send![error, localizedDescription];
                (code, text(description).unwrap_or_else(|| "the request failed".into()))
            });
            let _ = self.ivars().events.send(Event::Done(failed));
        }
    }
);

/// A streamed body's writing end: what the session reads from its bound input stream is written here, from the
/// thread that drives the task, as there is room.
struct Upload<'r> {
    output: Retained<AnyObject>,
    read: HttpBodyReader<'r>,
    /// What was read and isn't written yet, and from where.
    pending: Vec<u8>,
    at: usize,
    ended: bool,
    /// The bytes of the body written so far (all of it once `ended`).
    written: u64,
}

impl Upload<'_> {
    /// Writes what there is room for; false once all of it went (the stream closed).
    fn pump(&mut self) -> Result<bool, HttpError> {
        while !self.ended {
            if self.at == self.pending.len() {
                self.pending.resize(PART, 0);
                let n = (self.read)(&mut self.pending)
                    .map_err(|e| HttpError::Body(format!("the request body couldn't be read ({e})")))?;
                self.pending.truncate(n);
                self.at = 0;
                if n == 0 {
                    self.ended = true;
                    // SAFETY: the bound output stream, opened, closed once: the body's end for the session.
                    let _: () = unsafe { msg_send![&*self.output, close] };
                    return Ok(false);
                }
            }
            // SAFETY: the bound output stream, opened; `pending` is read during the call.
            let written: isize = unsafe {
                let room: Bool = msg_send![&*self.output, hasSpaceAvailable];
                if !room.as_bool() {
                    return Ok(true);
                }
                let rest = &self.pending[self.at..];
                msg_send![&*self.output, write: rest.as_ptr(), maxLength: rest.len()]
            };
            if written < 0 {
                return Err(HttpError::Body("the session stopped reading the request body".into()));
            }
            self.at += written as usize;
            self.written += written as u64;
            if written == 0 {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

impl Drop for Upload<'_> {
    fn drop(&mut self) {
        if !self.ended {
            // SAFETY: as above: closed once.
            let _: () = unsafe { msg_send![&*self.output, close] };
        }
    }
}

/// The upload's progress as told: the task's count of the body's bytes sent, from `didSendBodyData` and from the
/// task's `countOfBytesSent`, which the exchange loop reads too (the session calls its delegate about the body
/// only now and then: a small body sent fast may go without a word before its answer comes), each count told once;
/// the whole body told when the answer's head comes ([`Progress::answered`]).
struct Progress {
    /// The body's length where it is known (the request's; the session's own is the same or unknown).
    total: Option<u64>,
    told: u64,
    /// The whole body's length once all of it was handed to the session (a body of bytes from the start, a streamed
    /// one once its stream closed).
    handed: Option<u64>,
}

impl Progress {
    /// `sent` told if it is more than was (`started`: something was sent, so the connection is made).
    fn tell(&mut self, sent: u64, exchange: &mut dyn HttpExchange, started: &mut bool) {
        if sent > self.told {
            self.told = sent;
            *started = true;
            exchange.on_upload(sent, self.total);
        }
    }

    /// The task's own count told.
    fn read(&mut self, task: &AnyObject, exchange: &mut dyn HttpExchange, started: &mut bool) {
        // SAFETY: NSURLSessionTask's `countOfBytesSent` (an atomic int64_t property, readable from any thread).
        let sent: i64 = unsafe { msg_send![task, countOfBytesSent] };
        self.tell(u64::try_from(sent).unwrap_or(0), exchange, started);
    }

    /// The answer's head came: the task's count told, then the whole body if it was all handed over and the answer
    /// isn't a refusal. The session tells its count late or not at all for a body sent fast (a local upload may end
    /// with none told), while the other clients have told all of it by the head (WinHTTP writes it before asking for
    /// the answer; libcurl and Cronet count what they were handed); a server that answers before it read the body
    /// answers with a refusal (413, 401, 417…), whose count stays the session's.
    fn answered(&mut self, task: &AnyObject, status: u16, exchange: &mut dyn HttpExchange, started: &mut bool) {
        self.read(task, exchange, started);
        if let Some(whole) = self.handed.filter(|_| status < 400) {
            self.tell(whole, exchange, started);
        }
    }
}

/// A request's body as its task takes it.
enum Body<'r> {
    None,
    /// An `NSData`: an upload task's data.
    Data(Retained<AnyObject>),
    /// A streamed body: the bound pair's input end, for the delegate to hand over, and its writing end.
    Stream(Retained<AnyObject>, Upload<'r>),
}

/// An `NSMutableURLRequest` of the hop (its method and headers) and its body.
fn ns_request<'r>(request: &mut HttpRequest<'r>) -> Result<(Retained<AnyObject>, Body<'r>), HttpError> {
    // SAFETY: NSURL's, NSMutableURLRequest's, NSData's and NSStream's constructors and setters with their documented
    // argument types (NSStrings, NSData, a BOOL, out-pointers of the bound pair, which come autoreleased: retained).
    unsafe {
        let nsurl: Option<Retained<AnyObject>> =
            msg_send![class!(NSURL), URLWithString: &*NSString::from_str(request.url)];
        let nsurl = nsurl.ok_or_else(|| HttpError::Other(format!("{}: not a URL the system takes", request.url)))?;
        let r: Retained<AnyObject> = msg_send![class!(NSMutableURLRequest), requestWithURL: &*nsurl];
        let _: () = msg_send![&*r, setHTTPMethod: &*NSString::from_str(request.method.as_str())];
        let _: () = msg_send![&*r, setHTTPShouldHandleCookies: false];
        for (name, value) in request.headers {
            let _: () =
                msg_send![&*r, addValue: &*NSString::from_str(value), forHTTPHeaderField: &*NSString::from_str(name)];
        }
        let body = match std::mem::replace(&mut request.body, HttpRequestBody::None) {
            HttpRequestBody::None => Body::None,
            HttpRequestBody::Bytes(b) => {
                let data: Retained<AnyObject> =
                    msg_send![class!(NSData), dataWithBytes: b.as_ptr().cast::<c_void>(), length: b.len()];
                Body::Data(data)
            }
            HttpRequestBody::Stream { length, read } => {
                if let Some(length) = length {
                    let _: () = msg_send![
                        &*r,
                        setValue: &*NSString::from_str(&length.to_string()),
                        forHTTPHeaderField: &*NSString::from_str("Content-Length")
                    ];
                }
                let mut input: *mut AnyObject = std::ptr::null_mut();
                let mut output: *mut AnyObject = std::ptr::null_mut();
                let _: () = msg_send![
                    class!(NSStream),
                    getBoundStreamsWithBufferSize: PART,
                    inputStream: &mut input,
                    outputStream: &mut output
                ];
                let (Some(input), Some(output)) = (Retained::retain(input), Retained::retain(output)) else {
                    return Err(HttpError::Other("no bound pair of streams for the request body".into()));
                };
                // (the session opens the input end it is handed; this thread writes the output end)
                let _: () = msg_send![&*output, open];
                Body::Stream(input, Upload { output, read, pending: Vec::new(), at: 0, ended: false, written: 0 })
            }
        };
        Ok((r, body))
    }
}

/// A session of its own for one task: no cookies, no cache, the timeouts of the request (a socket's idle time; the
/// whole exchange's is this thread's, the session's a little later), the delegate.
fn session(request: &HttpRequest<'_>, delegate: &Exchange) -> Retained<AnyObject> {
    let idle = request.socket_timeout.map_or(7.0 * 86_400.0, |t| t.as_secs_f64().max(0.001));
    let whole = request.request_timeout.map_or(7.0 * 86_400.0, |t| t.as_secs_f64() + 5.0);
    // SAFETY: NSURLSessionConfiguration's constructor and setters with their documented types (a BOOL, nil storage
    // and cache, doubles); NSURLSession's constructor with the delegate (kept until the session is invalidated, after
    // its one task) and no queue (a serial one of its own).
    unsafe {
        let configuration: Retained<AnyObject> =
            msg_send![class!(NSURLSessionConfiguration), ephemeralSessionConfiguration];
        let _: () = msg_send![&*configuration, setHTTPShouldSetCookies: false];
        let _: () = msg_send![&*configuration, setHTTPCookieStorage: std::ptr::null_mut::<AnyObject>()];
        let _: () = msg_send![&*configuration, setURLCache: std::ptr::null_mut::<AnyObject>()];
        let _: () = msg_send![&*configuration, setTimeoutIntervalForRequest: idle];
        let _: () = msg_send![&*configuration, setTimeoutIntervalForResource: whole];
        msg_send![
            class!(NSURLSession),
            sessionWithConfiguration: &*configuration,
            delegate: delegate,
            delegateQueue: std::ptr::null_mut::<AnyObject>()
        ]
    }
}

/// What a task's error means for the exchange (`answered`: its head came).
///
/// The session's timeout is the socket's idle time (`timeoutIntervalForRequest`; its whole-exchange one is later
/// than this thread's deadline): the connect timeout is this thread's own (`one`), so a session that timed out was
/// idle too long — connected or not, as NSURLSession doesn't say; a server that answers nothing, or whose first
/// bytes it holds back, has no head yet then.
fn failure(code: isize, what: String, answered: bool) -> HttpError {
    match code {
        CANCELLED => HttpError::Cancelled,
        TIMED_OUT => HttpError::SocketTimeout,
        INSECURE => HttpError::Insecure(what),
        CONNECTION_LOST if answered => HttpError::Body(what),
        // (the host not found, no connection or lost before the answer, the TLS connection's failures)
        -1009..=-1003 | -1206..=-1200 => HttpError::Connect(format!("{what} ({code})")),
        _ if answered => HttpError::Body(format!("{what} ({code})")),
        _ => HttpError::Other(format!("{what} ({code})")),
    }
}

/// One hop (no redirect followed): sent, its answer handed over as it comes.
fn one(mut request: HttpRequest<'_>, exchange: &mut dyn HttpExchange) -> Result<(), HttpError> {
    url::check(request.url, request.https_only)?;
    let deadlines = Deadlines::of(&request);
    let connect_by = request.connect_timeout.map(|t| Instant::now() + t);
    let (events, received) = mpsc::channel();
    let has_body = request.body.is_some();
    let mut progress = Progress { total: request.body.length(), told: 0, handed: None };
    let (task, mut upload) = autoreleasepool(|_| -> Result<_, HttpError> {
        let (r, body) = ns_request(&mut request)?;
        let (body, stream, upload) = match body {
            Body::None => (None, None, None),
            Body::Data(data) => {
                // SAFETY: an NSData's `length`.
                let length: usize = unsafe { msg_send![&*data, length] };
                progress.handed = Some(length as u64);
                (Some(data), None, None)
            }
            Body::Stream(input, upload) => (None, Some(input), Some(upload)),
        };
        let streamed = stream.is_some();
        let delegate = Exchange::alloc().set_ivars(ExchangeIvars {
            events,
            url: request.url.to_string(),
            body_stream: Mutex::new(stream),
        });
        // SAFETY: NSObject's `init`; a data task of the request (an upload task where it has a body: of its NSData,
        // or streamed, its stream asked of the delegate), resumed; the session let go once its task ends.
        unsafe {
            let delegate: Retained<Exchange> = msg_send![super(delegate), init];
            let session = session(&request, &delegate);
            let task: Retained<AnyObject> = match &body {
                Some(data) => msg_send![&*session, uploadTaskWithRequest: &*r, fromData: &**data],
                None if streamed => msg_send![&*session, uploadTaskWithStreamedRequest: &*r],
                None => msg_send![&*session, dataTaskWithRequest: &*r],
            };
            let _: () = msg_send![&*task, resume];
            let _: () = msg_send![&*session, finishTasksAndInvalidate];
            Ok((task, upload))
        }
    })?;
    // SAFETY: NSURLSessionTask's `cancel` (callable from any thread, more than once).
    let cancel = || unsafe {
        let _: () = msg_send![&*task, cancel];
    };
    let mut head: Option<HttpHead> = None;
    let mut started = false;
    let mut got = 0u64;
    let mut wanted = true;
    let ended = loop {
        if exchange.cancelled() {
            cancel();
            break Err(HttpError::Cancelled);
        }
        if deadlines.expired() {
            cancel();
            break Err(HttpError::RequestTimeout);
        }
        if !started && connect_by.is_some_and(|t| Instant::now() >= t) {
            cancel();
            break Err(HttpError::ConnectTimeout);
        }
        if let Some(u) = upload.as_mut() {
            match u.pump() {
                Ok(true) => {}
                Ok(false) => {
                    progress.handed = Some(u.written);
                    upload = None;
                }
                Err(e) => {
                    cancel();
                    break Err(e);
                }
            }
        }
        if has_body {
            progress.read(&task, exchange, &mut started);
        }
        // (while a body is streamed, its writing is asked for often)
        let wait = if upload.is_some() { Duration::from_millis(5) } else { deadlines.tick() };
        let event = match received.recv_timeout(wait) {
            Ok(event) => event,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break Err(HttpError::Other("the task went".into())),
        };
        match event {
            Event::Upload(sent) => progress.tell(sent, exchange, &mut started),
            Event::Head(h) => {
                // (what was sent of the body before the answer came: told first)
                if has_body {
                    progress.answered(&task, h.status, exchange, &mut started);
                }
                started = true;
                wanted = exchange.on_head(&h) && !has_no_body(&request.method, h.status);
                head = Some(h);
                if !wanted {
                    cancel();
                    break Ok(());
                }
            }
            Event::Data(data) => {
                got += data.len() as u64;
                if !data.is_empty() && !exchange.on_data(&data) {
                    wanted = false;
                    cancel();
                    break Ok(());
                }
            }
            Event::Done(None) => {
                if has_body {
                    progress.read(&task, exchange, &mut started);
                }
                break Ok(());
            }
            Event::Done(Some((code, what))) => break Err(failure(code, what, head.is_some())),
        }
    };
    ended?;
    match head {
        None => Err(HttpError::Other("the task ended without an answer".into())),
        Some(h) if wanted => match h.content_length {
            Some(length) if got < length => {
                Err(HttpError::Body(format!("the body ended after {got} of its {length} bytes")))
            }
            _ => Ok(()),
        },
        Some(_) => Ok(()),
    }
}

/// `http_execute` on macOS: its hops, each a task of a session of its own.
pub(crate) fn execute(request: HttpRequest<'_>, exchange: &mut dyn HttpExchange) -> Result<(), HttpError> {
    redirect::follow(request, exchange, &mut |hop, exchange| one(hop, exchange))
}

/// What `NSURLSession` can do.
pub fn features() -> HttpFeatures {
    HttpFeatures {
        client: HttpClientKind::UrlSession,
        version: None,
        patch: true,
        http2: true,
        http3: true,
        unavailable: None,
    }
}
