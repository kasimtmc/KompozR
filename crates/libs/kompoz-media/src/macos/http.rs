//! (stage 17 V6a) macOS's HTTP client for the media modules (kompoz-media-engine's `MediaHttp`: the downloads, the
//! bridge's segments, a manifest read, a probe's ranges): `NSURLSession`'s shared session, a data task per request
//! with its headers and byte range, waited for on the calling thread (a worker's: the downloads', the loopback
//! server's) — the system's own client, its proxies, certificates and HTTP/2 included. A request for a part of a body
//! has a session of its own, whose delegate ends it once that much came (a server without ranges sends it all);
//! (stage 20) so has a body read as it arrives (a live stream's), its delegate handing each part over.
//!
//! The only `unsafe` code of it is here, each block saying why it holds.

#![allow(unsafe_code)]

use block2::RcBlock;
use kompoz_media_engine::http::{HttpResponse, MediaHttp};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, NSObject};
use objc2::{AnyThread, DefinedClass, class, define_class, msg_send};
use objc2_foundation::NSString;
use std::ffi::{CStr, c_char, c_void};
use std::sync::{Mutex, mpsc};
use std::time::Duration;

/// macOS's client.
pub struct NsHttp;

type Answer = Result<HttpResponse, String>;

/// An `NSString`'s text (none for nil).
///
/// # Safety
/// `s` is nil or an `NSString`.
unsafe fn text(s: *mut AnyObject) -> Option<String> {
    if s.is_null() {
        return None;
    }
    // SAFETY: the caller says it is an NSString; UTF8String's C string lives as long as the autorelease pool.
    let c: *const c_char = unsafe { msg_send![s, UTF8String] };
    // SAFETY: a NUL-terminated string when not null.
    (!c.is_null()).then(|| unsafe { CStr::from_ptr(c) }.to_string_lossy().into_owned())
}

/// What an `NSError` says.
///
/// # Safety
/// `error` is an `NSError`.
unsafe fn failure(error: *mut AnyObject) -> String {
    // SAFETY: the caller says it is an NSError; its description is an NSString.
    unsafe {
        let description: *mut AnyObject = msg_send![error, localizedDescription];
        text(description).unwrap_or_else(|| "the request failed".into())
    }
}

/// An `NSData`'s bytes (none for nil).
///
/// # Safety
/// `data` is nil or an `NSData`.
unsafe fn bytes(data: *mut AnyObject) -> Vec<u8> {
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

/// An answer with its `body`.
///
/// # Safety
/// `response` is nil or an `NSHTTPURLResponse`.
unsafe fn answered(response: *mut AnyObject, body: Vec<u8>) -> Answer {
    if response.is_null() {
        return Err("no response".into());
    }
    // SAFETY: the caller says it is an NSHTTPURLResponse: its status, headers and URL, with their documented types.
    unsafe {
        let status: isize = msg_send![response, statusCode];
        let header = |name: &str| -> Option<String> {
            let v: *mut AnyObject = msg_send![response, valueForHTTPHeaderField: &*NSString::from_str(name)];
            text(v)
        };
        let final_url: *mut AnyObject = msg_send![response, URL];
        let final_url = if final_url.is_null() {
            None
        } else {
            let s: *mut AnyObject = msg_send![final_url, absoluteString];
            text(s)
        };
        let mut found = Vec::new();
        for name in ["content-range", "content-length", "content-type"] {
            if let Some(v) = header(name) {
                found.push((name.to_string(), v));
            }
        }
        Ok(crate::downloads::response(status as i64, body, &found, final_url))
    }
}

/// An `NSMutableURLRequest` of `url` with `headers` and the byte `range`.
fn request(
    url: &str,
    headers: &[(String, String)],
    range: Option<(u64, Option<u64>)>,
) -> Result<Retained<AnyObject>, String> {
    let mut all: Vec<(String, String)> = headers.to_vec();
    if let Some((first, last)) = range {
        all.push(("Range".into(), format!("bytes={first}-{}", last.map(|l| l.to_string()).unwrap_or_default())));
    }
    // SAFETY: NSURL's and NSMutableURLRequest's constructors and setters with their documented argument types
    // (NSStrings, a double).
    unsafe {
        let nsurl: Option<Retained<AnyObject>> = msg_send![class!(NSURL), URLWithString: &*NSString::from_str(url)];
        let nsurl = nsurl.ok_or_else(|| format!("{url}: not a URL"))?;
        let request: Retained<AnyObject> = msg_send![class!(NSMutableURLRequest), requestWithURL: &*nsurl];
        let _: () = msg_send![&*request, setTimeoutInterval: 60.0f64];
        for (name, value) in &all {
            let _: () = msg_send![
                &*request,
                setValue: &*NSString::from_str(value),
                forHTTPHeaderField: &*NSString::from_str(name)
            ];
        }
        Ok(request)
    }
}

/// What a partial request's delegate gathers.
pub struct PartIvars {
    limit: usize,
    /// The body so far, and whether more came than was asked for.
    body: Mutex<(Vec<u8>, bool)>,
    sender: mpsc::Sender<Answer>,
}

define_class!(
    // SAFETY: NSObject's subclassing rules are kept: nothing of NSObject's is overridden; its methods are
    // NSURLSessionDataDelegate's, called one at a time on the session's own serial queue.
    #[unsafe(super(NSObject))]
    #[name = "KompozMediaHttpPart"]
    #[ivars = PartIvars]
    struct Part;

    impl Part {
        #[unsafe(method(URLSession:dataTask:didReceiveData:))]
        fn received(&self, _session: &AnyObject, task: &AnyObject, data: &AnyObject) {
            let ivars = self.ivars();
            // SAFETY: the delegate method's NSData.
            let data = unsafe { bytes(std::ptr::from_ref(data).cast_mut()) };
            let mut body = ivars.body.lock().unwrap_or_else(|e| e.into_inner());
            let kept = data.len().min(ivars.limit.saturating_sub(body.0.len()));
            body.0.extend_from_slice(&data[..kept]);
            if kept < data.len() {
                body.1 = true;
                // SAFETY: NSURLSessionTask's `cancel`.
                let _: () = unsafe { msg_send![task, cancel] };
            }
        }

        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn completed(&self, _session: &AnyObject, task: &AnyObject, error: *mut AnyObject) {
            let (body, cut) = std::mem::take(&mut *self.ivars().body.lock().unwrap_or_else(|e| e.into_inner()));
            // SAFETY: the delegate method's NSError or nil (the one of the cancelling above is not a failure); the
            // task's response: an NSHTTPURLResponse (an http(s) request) or nil.
            let answer = unsafe {
                if !error.is_null() && !cut {
                    Err(failure(error))
                } else {
                    let response: *mut AnyObject = msg_send![task, response];
                    answered(response, body)
                }
            };
            let _ = self.ivars().sender.send(answer);
        }
    }
);

/// (stage 20) What a streamed request's delegate tells the thread that made it, in order: the head, the body's
/// parts, the end (why it failed, if it did).
enum Streamed {
    Head(kompoz_media_engine::http::HttpHead),
    Data(Vec<u8>),
    Done(Result<(), String>),
}

/// The head of an `NSHTTPURLResponse`.
///
/// # Safety
/// `response` is nil or an `NSHTTPURLResponse`.
unsafe fn head_of(response: *mut AnyObject) -> kompoz_media_engine::http::HttpHead {
    if response.is_null() {
        return kompoz_media_engine::http::HttpHead::default();
    }
    // SAFETY: the caller says it is an NSHTTPURLResponse: its status, headers and URL, with their documented types.
    unsafe {
        let status: isize = msg_send![response, statusCode];
        let mut found = Vec::new();
        for name in ["content-length", "content-type", "accept-ranges", "transfer-encoding"] {
            let v: *mut AnyObject = msg_send![response, valueForHTTPHeaderField: &*NSString::from_str(name)];
            if let Some(v) = text(v) {
                found.push((name.to_string(), v));
            }
        }
        let url: *mut AnyObject = msg_send![response, URL];
        let final_url = if url.is_null() {
            None
        } else {
            let s: *mut AnyObject = msg_send![url, absoluteString];
            text(s)
        };
        let status = u16::try_from(status).unwrap_or(0);
        kompoz_media_engine::http::HttpHead::of_headers(status, &found, final_url)
    }
}

/// What a streamed request's delegate keeps: whether it told the head, and where it tells what comes.
pub struct StreamIvars {
    told: Mutex<bool>,
    sender: mpsc::Sender<Streamed>,
}

define_class!(
    // SAFETY: NSObject's subclassing rules are kept: nothing of NSObject's is overridden; its methods are
    // NSURLSessionDataDelegate's, called one at a time on the session's own serial queue.
    #[unsafe(super(NSObject))]
    #[name = "KompozMediaHttpStream"]
    #[ivars = StreamIvars]
    struct Stream;

    impl Stream {
        #[unsafe(method(URLSession:dataTask:didReceiveData:))]
        fn received(&self, _session: &AnyObject, task: &AnyObject, data: &AnyObject) {
            let ivars = self.ivars();
            let mut told = ivars.told.lock().unwrap_or_else(|e| e.into_inner());
            if !*told {
                *told = true;
                // SAFETY: the task's response: an NSHTTPURLResponse (an http(s) request) or nil.
                let head = unsafe { head_of(msg_send![task, response]) };
                let _ = ivars.sender.send(Streamed::Head(head));
            }
            // SAFETY: the delegate method's NSData.
            let data = unsafe { bytes(std::ptr::from_ref(data).cast_mut()) };
            let _ = ivars.sender.send(Streamed::Data(data));
        }

        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn completed(&self, _session: &AnyObject, task: &AnyObject, error: *mut AnyObject) {
            let ivars = self.ivars();
            let mut told = ivars.told.lock().unwrap_or_else(|e| e.into_inner());
            if !*told && error.is_null() {
                *told = true;
                // SAFETY: as above.
                let head = unsafe { head_of(msg_send![task, response]) };
                let _ = ivars.sender.send(Streamed::Head(head));
            }
            // SAFETY: the delegate method's NSError or nil.
            let done = if error.is_null() { Ok(()) } else { Err(unsafe { failure(error) }) };
            let _ = ivars.sender.send(Streamed::Done(done));
        }
    }
);

impl NsHttp {
    /// (stage 20) [`MediaHttp::stream`]: a session of its own whose delegate hands the body's parts over as they
    /// come, given to `sink` on this thread; the task cancelled once `sink` wants no more or gives up.
    fn stream_body(
        url: &str,
        headers: &[(String, String)],
        sink: &mut dyn kompoz_media_engine::http::HttpBodySink,
    ) -> Result<(), String> {
        let (sender, streamed) = mpsc::channel::<Streamed>();
        let task = autoreleasepool(|_| -> Result<Retained<AnyObject>, String> {
            // (a compressed body's bytes and length wouldn't be the media's)
            let mut all = headers.to_vec();
            all.push(("Accept-Encoding".into(), "identity".into()));
            let request = request(url, &all, None)?;
            // (no time limit on the whole: a live stream's lasts as long as it plays; 20 s without a byte fails it)
            // SAFETY: NSMutableURLRequest's setter of a double.
            let _: () = unsafe { msg_send![&*request, setTimeoutInterval: 20.0f64] };
            let delegate = Stream::alloc().set_ivars(StreamIvars { told: Mutex::new(false), sender });
            // SAFETY: NSObject's `init`; NSURLSession's constructor with the default configuration, the delegate
            // (kept until the session is invalidated, after its one task) and no queue (a serial one of its own); a
            // data task of the request, resumed.
            unsafe {
                let delegate: Retained<Stream> = msg_send![super(delegate), init];
                let configuration: Retained<AnyObject> =
                    msg_send![class!(NSURLSessionConfiguration), defaultSessionConfiguration];
                let session: Retained<AnyObject> = msg_send![
                    class!(NSURLSession),
                    sessionWithConfiguration: &*configuration,
                    delegate: &*delegate,
                    delegateQueue: std::ptr::null_mut::<AnyObject>()
                ];
                let task: Retained<AnyObject> = msg_send![&*session, dataTaskWithRequest: &*request];
                let _: () = msg_send![&*task, resume];
                let _: () = msg_send![&*session, finishTasksAndInvalidate];
                Ok(task)
            }
        })?;
        // SAFETY: NSURLSessionTask's `cancel` (callable from any thread).
        let cancel = || unsafe {
            let _: () = msg_send![&*task, cancel];
        };
        loop {
            match streamed.recv_timeout(Duration::from_secs(1)) {
                Ok(Streamed::Head(head)) => {
                    if !sink.head(&head) {
                        cancel();
                        return Ok(());
                    }
                }
                Ok(Streamed::Data(data)) => {
                    if !sink.data(&data) {
                        cancel();
                        return Ok(());
                    }
                }
                Ok(Streamed::Done(done)) => return done,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(format!("{url}: the request went")),
            }
            if sink.cancelled() {
                cancel();
                return Ok(());
            }
        }
    }
}

impl MediaHttp for NsHttp {
    fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        range: Option<(u64, Option<u64>)>,
    ) -> Result<HttpResponse, String> {
        let (sender, answer) = mpsc::channel::<Answer>();
        autoreleasepool(|_| -> Result<(), String> {
            let done = RcBlock::new(move |data: *mut AnyObject, response: *mut AnyObject, error: *mut AnyObject| {
                // SAFETY: Foundation's completion arguments: an NSError or nil, an NSHTTPURLResponse (an
                // NSURLResponse) or nil, NSData or nil; read here, on the session's queue, before it returns.
                let result =
                    unsafe { if error.is_null() { answered(response, bytes(data)) } else { Err(failure(error)) } };
                let _ = sender.send(result);
            });
            let request = request(url, headers, range)?;
            // SAFETY: NSURLSession's shared session and a data task of the request with a completion block of
            // (NSData *, NSURLResponse *, NSError *), copied by Foundation; the task resumed.
            unsafe {
                let session: Retained<AnyObject> = msg_send![class!(NSURLSession), sharedSession];
                let task: Retained<AnyObject> =
                    msg_send![&*session, dataTaskWithRequest: &*request, completionHandler: &*done];
                let _: () = msg_send![&*task, resume];
            }
            Ok(())
        })?;
        answer.recv_timeout(Duration::from_secs(90)).map_err(|_| format!("{url}: no answer in 90 s"))?
    }

    fn get_part(
        &self,
        url: &str,
        headers: &[(String, String)],
        first: u64,
        length: u64,
    ) -> Result<HttpResponse, String> {
        let (sender, answer) = mpsc::channel::<Answer>();
        autoreleasepool(|_| -> Result<(), String> {
            let request = request(url, headers, Some(crate::downloads::part(first, length)))?;
            let limit = usize::try_from(length).unwrap_or(usize::MAX);
            let delegate = Part::alloc().set_ivars(PartIvars { limit, body: Mutex::default(), sender });
            // SAFETY: NSObject's `init`; NSURLSession's constructor with the default configuration, the delegate
            // (which it keeps until it is invalidated, after its one task) and no queue (a serial one of its own);
            // a data task of the request, resumed.
            unsafe {
                let delegate: Retained<Part> = msg_send![super(delegate), init];
                let configuration: Retained<AnyObject> =
                    msg_send![class!(NSURLSessionConfiguration), defaultSessionConfiguration];
                let session: Retained<AnyObject> = msg_send![
                    class!(NSURLSession),
                    sessionWithConfiguration: &*configuration,
                    delegate: &*delegate,
                    delegateQueue: std::ptr::null_mut::<AnyObject>()
                ];
                let task: Retained<AnyObject> = msg_send![&*session, dataTaskWithRequest: &*request];
                let _: () = msg_send![&*task, resume];
                let _: () = msg_send![&*session, finishTasksAndInvalidate];
            }
            Ok(())
        })?;
        answer.recv_timeout(Duration::from_secs(90)).map_err(|_| format!("{url}: no answer in 90 s"))?
    }

    fn stream(
        &self,
        url: &str,
        headers: &[(String, String)],
        sink: &mut dyn kompoz_media_engine::http::HttpBodySink,
    ) -> Result<(), String> {
        NsHttp::stream_body(url, headers, sink)
    }
}
