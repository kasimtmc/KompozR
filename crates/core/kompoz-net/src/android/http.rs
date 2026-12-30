//! The core HTTP layer on Android: KompozHttp (a Kotlin class of this crate's Gradle module, `:kompoz-net`) runs each
//! hop on Cronet's `HttpEngine` where the system has it (Android 14, or an older Android whose system extensions are of
//! S's 7th version on: `SdkExtensions`), on HttpURLConnection where it doesn't. Its exchange is a handle: the request
//! crosses JNI as bytes ([`wire_request`]), its body is written in parts, and what comes back (upload progress, the
//! head, the body's parts, the end, a failure) is waited for an event at a time, a second at most, so that cancel and
//! the exchange's deadlines are asked about once a second (closing the handle ends the exchange at once). Redirects are
//! followed by the core's [`redirect`](crate::http::redirect) rules, never by the client; neither keeps cookies
//! (HttpURLConnection has no cookie handler unless the app sets one for the whole process: `CookieHandler.setDefault`
//! is the app's choice, and then it applies) and neither caches.
//!
//! HttpURLConnection has no PATCH (and no method of its own): such a request fails with
//! [`HttpError::UnsupportedMethod`] before anything is sent ([`features`] tells which client there is). `HttpEngine`
//! has no timeouts of its own: those of a request are this side's (no answer within `connect_timeout`, nothing within
//! `socket_timeout`).

use crate::http::{
    Deadlines, HttpClientKind, HttpError, HttpExchange, HttpFeatures, HttpHead, HttpMethod, HttpRequest,
    HttpRequestBody, HttpVersion, redirect, url,
};
use kompoz_platform_sys::android::jni::{Env, Global, MethodId, jvalue};
use kompoz_platform_sys::android::thread_env;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// KompozHttp's class and its static methods.
struct Http {
    class: Global,
    open: MethodId,
    write: MethodId,
    next: MethodId,
    close: MethodId,
    features: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads");
// this one is the process's for good (never dropped: a static), so no thread deletes it while another uses it.
#[allow(unsafe_code)]
unsafe impl Send for Http {}
// SAFETY: as above; its method ids are plain identifiers.
#[allow(unsafe_code)]
unsafe impl Sync for Http {}

static HTTP: OnceLock<Http> = OnceLock::new();

/// KompozHttp's methods found (this library's JNI hook in the platform's `JNI_OnLoad`, on the UI thread: a worker
/// thread's class loader can't see the app's classes): whether they are there (logged if not: no HTTP).
pub fn load(env: &Env<'_>) -> bool {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/net/KompozHttp")?;
        let m = |name: &std::ffi::CStr, signature: &std::ffi::CStr| env.static_method(&class, name, signature);
        Some(Http {
            open: m(c"open", c"([B)J")?,
            write: m(c"write", c"(J[BI)Z")?,
            next: m(c"next", c"(JI)[B")?,
            close: m(c"close", c"(J)V")?,
            features: m(c"features", c"()[I")?,
            class: env.new_global(class.object())?,
        })
    })();
    let Some(http) = found else {
        kompoz_platform_sys::android::log_error("kompoz: KompozHttp's methods aren't there: no HTTP");
        return false;
    };
    let _ = HTTP.set(http);
    true
}

/// What the request's body is, as it crosses: its length (-2 none, -1 not told).
fn body_length(body: &HttpRequestBody<'_>) -> i64 {
    match body {
        HttpRequestBody::None => -2,
        HttpRequestBody::Bytes(b) => b.len() as i64,
        HttpRequestBody::Stream { length: Some(l), .. } => i64::try_from(*l).unwrap_or(i64::MAX),
        HttpRequestBody::Stream { length: None, .. } => -1,
    }
}

/// A text as it crosses: its UTF-8 length (4 bytes, big-endian) and its bytes.
fn put_text(out: &mut Vec<u8>, text: &str) {
    out.extend_from_slice(&(text.len() as u32).to_be_bytes());
    out.extend_from_slice(text.as_bytes());
}

/// A timeout as it crosses: milliseconds (4 bytes; 0 none).
fn put_ms(out: &mut Vec<u8>, timeout: Option<Duration>) {
    let ms = timeout.map_or(0, |t| u32::try_from(t.as_millis().max(1)).unwrap_or(u32::MAX));
    out.extend_from_slice(&ms.to_be_bytes());
}

/// A hop as KompozHttp reads it: its method, URL, headers (a count, then names and values), its body's length
/// (8 bytes: -2 none, -1 not told), its connect and socket timeouts.
fn wire_request(request: &HttpRequest<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    put_text(&mut out, request.method.as_str());
    put_text(&mut out, request.url);
    out.extend_from_slice(&(request.headers.len() as u32).to_be_bytes());
    for (name, value) in request.headers {
        put_text(&mut out, name);
        put_text(&mut out, value);
    }
    out.extend_from_slice(&body_length(&request.body).to_be_bytes());
    put_ms(&mut out, request.connect_timeout);
    put_ms(&mut out, request.socket_timeout);
    out
}

/// What KompozHttp tells of an exchange.
#[derive(Debug)]
enum Event {
    Upload(u64, Option<u64>),
    Head(HttpHead),
    Data(Vec<u8>),
    End,
    Failed(HttpError),
}

/// Reads an event's fields in order.
struct Fields<'b>(&'b [u8]);

impl Fields<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let (head, rest) = (self.0.get(..n)?, self.0.get(n..)?);
        self.0 = rest;
        Some(head)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_be_bytes(b.try_into().unwrap_or_default()))
    }
    fn i64(&mut self) -> Option<i64> {
        self.take(8).map(|b| i64::from_be_bytes(b.try_into().unwrap_or_default()))
    }
    fn text(&mut self) -> Option<String> {
        let n = self.u32()? as usize;
        self.take(n).map(|b| String::from_utf8_lossy(b).into_owned())
    }
}

/// An event as KompozHttp gives it: its kind (a byte), then its fields —
/// 0 upload (sent, total: 8 bytes each, -1 not told); 1 head (status: 4 bytes, the reason, the version: a byte
/// 10/11/20/30, whether the client decoded the body: a byte, the final URL, a count of headers, names and values);
/// 2 data (the rest); 3 end; 4 failed (its kind: a byte, what it says).
fn parse_event(bytes: &[u8]) -> Option<Event> {
    let mut f = Fields(bytes.get(1..)?);
    Some(match bytes.first()? {
        0 => {
            let sent = f.i64()?;
            let total = f.i64()?;
            Event::Upload(u64::try_from(sent).unwrap_or(0), u64::try_from(total).ok())
        }
        1 => {
            let status = u16::try_from(f.u32()?).unwrap_or(0);
            let reason = f.text()?;
            let version = match f.u8()? {
                10 => HttpVersion::Http10,
                20 => HttpVersion::Http2,
                30 => HttpVersion::Http3,
                _ => HttpVersion::Http11,
            };
            let decoded = f.u8()? != 0;
            let final_url = f.text()?;
            let mut headers = Vec::new();
            for _ in 0..f.u32()? {
                headers.push((f.text()?, f.text()?));
            }
            Event::Head(crate::http::head::make_head(version, status, reason, headers, final_url, decoded))
        }
        2 => Event::Data(bytes[1..].to_vec()),
        3 => Event::End,
        4 => {
            let kind = f.u8()?;
            let what = f.text()?;
            Event::Failed(match kind {
                0 => HttpError::Connect(what),
                1 => HttpError::ConnectTimeout,
                2 => HttpError::SocketTimeout,
                3 => HttpError::Body(what),
                4 => HttpError::Insecure(what),
                6 => HttpError::UnsupportedMethod(what),
                _ => HttpError::Other(what),
            })
        }
        _ => return None,
    })
}

/// A closer of an exchange, usable from any thread: what ends a read waiting on it at once (the media's source, as
/// it goes, closes the exchange its reading thread waits on).
#[derive(Clone, Copy, Debug)]
pub struct HttpCloser(i64);

impl HttpCloser {
    /// Closes the exchange (again: nothing).
    pub fn close(self) {
        if let (Some(http), Some(env)) = (HTTP.get(), thread_env()) {
            env.call_static_void(http.class.object(), http.close, &[self.0.into()]);
        }
    }
}

/// One hop in flight: its handle (closed when it goes) and its clocks.
struct Hop {
    handle: i64,
    deadlines: Deadlines,
    connect_by: Option<Instant>,
    socket: Option<Duration>,
    /// When something last came (a stall is `socket` without anything).
    last: Instant,
    started: bool,
}

impl Drop for Hop {
    fn drop(&mut self) {
        HttpCloser(self.handle).close();
    }
}

/// What a wait for a hop's next event came to.
enum Waited {
    Event(Event),
    Nothing,
}

impl Hop {
    /// Sent (its body still to write): KompozHttp's exchange of it.
    fn open(request: &HttpRequest<'_>) -> Result<Hop, HttpError> {
        let none = || HttpError::NoClient("KompozHttp isn't there (kompoz-net's Gradle module, :kompoz-net)".into());
        let http = HTTP.get().ok_or_else(none)?;
        let env = thread_env().ok_or_else(none)?;
        let wire = env.new_bytes(&wire_request(request)).ok_or_else(none)?;
        let handle = env
            .call_static_long(http.class.object(), http.open, &[jvalue::from(wire.object())])
            .ok_or_else(|| HttpError::Other("KompozHttp.open threw".into()))?;
        let now = Instant::now();
        Ok(Hop {
            handle,
            deadlines: Deadlines::of(request),
            connect_by: request.connect_timeout.map(|t| now + t),
            socket: request.socket_timeout,
            last: now,
            started: false,
        })
    }

    /// Why the hop's time is up, if it is.
    fn timed_out(&self) -> Option<HttpError> {
        let now = Instant::now();
        if self.deadlines.expired() {
            Some(HttpError::RequestTimeout)
        } else if !self.started && self.connect_by.is_some_and(|t| now >= t) {
            Some(HttpError::ConnectTimeout)
        } else if self.started && self.socket.is_some_and(|s| now.duration_since(self.last) >= s) {
            Some(HttpError::SocketTimeout)
        } else {
            None
        }
    }

    /// The next event, waited for `wait` at most.
    fn wait(&mut self, wait: Duration) -> Result<Waited, HttpError> {
        let lost = || HttpError::Other("KompozHttp's exchange went".into());
        let http = HTTP.get().ok_or_else(lost)?;
        let env = thread_env().ok_or_else(lost)?;
        let ms = i32::try_from(wait.as_millis()).unwrap_or(i32::MAX);
        let Some(event) = env.call_static_object(http.class.object(), http.next, &[self.handle.into(), ms.into()])
        else {
            return Ok(Waited::Nothing);
        };
        let event = env.bytes(event.object()).and_then(|b| parse_event(&b)).ok_or_else(lost)?;
        self.last = Instant::now();
        if matches!(event, Event::Upload(..) | Event::Head(_)) {
            self.started = true;
        }
        Ok(Waited::Event(event))
    }

    /// The next event, a second at a time with `cancelled` and the clocks asked between.
    fn next(&mut self, cancelled: &dyn Fn() -> bool) -> Result<Event, HttpError> {
        loop {
            if cancelled() {
                return Err(HttpError::Cancelled);
            }
            if let Some(e) = self.timed_out() {
                return Err(e);
            }
            if let Waited::Event(event) = self.wait(self.deadlines.tick())? {
                return Ok(event);
            }
        }
    }

    /// A part of the body written (empty: its end), waiting while KompozHttp has no room: what came meanwhile kept
    /// in `came`.
    fn write(&mut self, part: &[u8], cancelled: &dyn Fn() -> bool, came: &mut Vec<Event>) -> Result<(), HttpError> {
        let lost = || HttpError::Other("KompozHttp's exchange went".into());
        let http = HTTP.get().ok_or_else(lost)?;
        let env = thread_env().ok_or_else(lost)?;
        let bytes = env.new_bytes(part).ok_or_else(lost)?;
        loop {
            if cancelled() {
                return Err(HttpError::Cancelled);
            }
            if let Some(e) = self.timed_out() {
                return Err(e);
            }
            let args = [self.handle.into(), jvalue::from(bytes.object()), 200i32.into()];
            if env.call_static_boolean(http.class.object(), http.write, &args) {
                return Ok(());
            }
            // (no room yet: what came meanwhile, a failure that ends the writing among it)
            while let Waited::Event(event) = self.wait(Duration::ZERO)? {
                let failed = matches!(event, Event::Failed(_));
                came.push(event);
                if failed {
                    return Ok(());
                }
            }
        }
    }

    /// A part of the body written, what came meanwhile told: upload progress to `exchange`, a failure as the
    /// result, anything else (the server answered before the body's end) kept in `pending` to be read after.
    fn send(
        &mut self,
        part: &[u8],
        exchange: &mut dyn HttpExchange,
        pending: &mut Vec<Event>,
    ) -> Result<(), HttpError> {
        let mut came = Vec::new();
        let written = self.write(part, &|| exchange.cancelled(), &mut came);
        for event in came {
            match event {
                Event::Upload(sent, total) => exchange.on_upload(sent, total),
                Event::Failed(e) => return Err(e),
                other => pending.push(other),
            }
        }
        written
    }

    /// The request's body written in parts, then its end.
    fn send_body(
        &mut self,
        body: HttpRequestBody<'_>,
        exchange: &mut dyn HttpExchange,
        pending: &mut Vec<Event>,
    ) -> Result<(), HttpError> {
        const PART: usize = 64 * 1024;
        match body {
            HttpRequestBody::None => return Ok(()),
            HttpRequestBody::Bytes(bytes) => {
                for part in bytes.chunks(PART) {
                    self.send(part, exchange, pending)?;
                }
            }
            HttpRequestBody::Stream { read, .. } => {
                let mut part = vec![0u8; PART];
                loop {
                    let n = read(&mut part)
                        .map_err(|e| HttpError::Body(format!("the request body couldn't be read ({e})")))?;
                    if n == 0 {
                        break;
                    }
                    self.send(&part[..n], exchange, pending)?;
                }
            }
        }
        self.send(&[], exchange, pending)
    }
}

/// One hop sent (no redirect followed) and its head received: the hop to read the body from, and what came after
/// the head while the body was written.
fn start(
    mut request: HttpRequest<'_>,
    exchange: &mut dyn HttpExchange,
) -> Result<(Hop, HttpHead, Vec<Event>), HttpError> {
    url::check(request.url, request.https_only)?;
    if !features().patch && request.method == HttpMethod::Patch {
        return Err(HttpError::UnsupportedMethod("PATCH (HttpURLConnection has none)".into()));
    }
    let mut hop = Hop::open(&request)?;
    let mut pending = Vec::new();
    let body = std::mem::replace(&mut request.body, HttpRequestBody::None);
    hop.send_body(body, exchange, &mut pending)?;
    let mut pending = pending.into_iter();
    loop {
        let event = match pending.next() {
            Some(event) => event,
            None => hop.next(&|| exchange.cancelled())?,
        };
        match event {
            Event::Upload(sent, total) => exchange.on_upload(sent, total),
            Event::Head(head) => return Ok((hop, head, pending.collect())),
            Event::Failed(e) => return Err(e),
            Event::Data(_) | Event::End => {
                return Err(HttpError::Other("KompozHttp told the body before the head".into()));
            }
        }
    }
}

/// One hop's answer handed over as it comes.
fn one(request: HttpRequest<'_>, exchange: &mut dyn HttpExchange) -> Result<(), HttpError> {
    let method = request.method.clone();
    let (mut hop, head, pending) = start(request, exchange)?;
    if !exchange.on_head(&head) || crate::http::head::has_no_body(&method, head.status) {
        return Ok(());
    }
    let mut pending = pending.into_iter();
    let mut got = 0u64;
    loop {
        let event = match pending.next() {
            Some(event) => event,
            None => hop.next(&|| exchange.cancelled())?,
        };
        match event {
            Event::Data(data) => {
                got += data.len() as u64;
                if !exchange.on_data(&data) {
                    return Ok(());
                }
            }
            Event::End => break,
            Event::Failed(e) => return Err(e),
            Event::Upload(..) | Event::Head(_) => {}
        }
    }
    match head.content_length {
        Some(length) if got < length => {
            Err(HttpError::Body(format!("the body ended after {got} of its {length} bytes")))
        }
        _ => Ok(()),
    }
}

/// `http_execute` on Android: its hops through KompozHttp.
pub(crate) fn execute(request: HttpRequest<'_>, exchange: &mut dyn HttpExchange) -> Result<(), HttpError> {
    redirect::follow(request, exchange, &mut |hop, exchange| one(hop, exchange))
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

/// An answer whose body is read as it is wanted ([`open`]): its head, then [`read`](Self::read) part by part.
pub struct Response {
    pub head: HttpHead,
    hop: Hop,
    no_body: bool,
    /// What came and isn't read yet, and from where.
    part: Vec<u8>,
    at: usize,
    ended: bool,
    pending: std::vec::IntoIter<Event>,
}

impl Response {
    /// The body's next part into `buffer` (some of it): how much was read, 0 at its end.
    pub fn read(&mut self, buffer: &mut [u8]) -> Result<usize, HttpError> {
        if self.no_body || buffer.is_empty() {
            return Ok(0);
        }
        while self.at == self.part.len() {
            if self.ended {
                return Ok(0);
            }
            let event = match self.pending.next() {
                Some(event) => event,
                None => self.hop.next(&|| false)?,
            };
            match event {
                Event::Data(data) => {
                    self.part = data;
                    self.at = 0;
                }
                Event::End => self.ended = true,
                Event::Failed(e) => return Err(e),
                Event::Upload(..) | Event::Head(_) => {}
            }
        }
        let n = buffer.len().min(self.part.len() - self.at);
        buffer[..n].copy_from_slice(&self.part[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }

    /// What closes the exchange from another thread (a read waiting on it fails at once).
    pub fn closer(&self) -> HttpCloser {
        HttpCloser(self.hop.handle)
    }
}

/// `request` sent (redirects followed as `http_execute` follows them; a body of bytes, not a stream) and its answer's
/// head received: the answer to read on as it is wanted (the media's source).
pub fn open(request: HttpRequest<'_>) -> Result<Response, HttpError> {
    url::check(request.url, request.https_only)?;
    let ((hop, method, pending), head) = redirect::open(request, &mut |hop| {
        let method = hop.method.clone();
        let (h, head, pending) = start(hop, &mut Quiet)?;
        Ok(((h, method, pending), head))
    })?;
    let no_body = crate::http::head::has_no_body(&method, head.status);
    Ok(Response { head, hop, no_body, part: Vec::new(), at: 0, ended: false, pending: pending.into_iter() })
}

/// Which client KompozHttp has here and what it can do: `[client (0 HttpEngine, 1 HttpURLConnection), HTTP/2,
/// HTTP/3, PATCH, the system extensions' version of S]` from Kotlin, asked once.
pub fn features() -> HttpFeatures {
    static FEATURES: OnceLock<HttpFeatures> = OnceLock::new();
    FEATURES
        .get_or_init(|| {
            let asked = (|| {
                let http = HTTP.get()?;
                let env = thread_env()?;
                let ints = env.call_static_object(http.class.object(), http.features, &[])?;
                Some(env.ints(ints.object()))
            })();
            match asked.as_deref() {
                Some([client, http2, http3, patch, extensions, ..]) => HttpFeatures {
                    client: if *client == 0 { HttpClientKind::HttpEngine } else { HttpClientKind::HttpUrlConnection },
                    version: Some(format!("S extensions {extensions}")),
                    patch: *patch != 0,
                    http2: *http2 != 0,
                    http3: *http3 != 0,
                    unavailable: None,
                },
                _ => HttpFeatures::none("KompozHttp isn't there (kompoz-net's Gradle module, :kompoz-net)"),
            }
        })
        .clone()
}
