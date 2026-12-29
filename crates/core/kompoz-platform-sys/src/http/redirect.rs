//! KompozR's own redirect rules, the same on every platform: the clients that follow by hand (libcurl, WinHTTP,
//! HttpURLConnection) take each hop from [`next`]; those that ask hop by hop (`NSURLSession`'s delegate, Cronet's
//! `onRedirectReceived`) check each with it.
//!
//! - 301, 302, 303, 307 and 308 with a `Location` are redirects (another status, or none, is the answer).
//! - The `Location` is resolved against the URL that answered; its scheme must be http or https, and https where the
//!   request is `https_only` ([`HttpError::Insecure`]).
//! - One more than `max_redirects` fails ([`HttpError::TooManyRedirects`]).
//! - A 303 (unless it answered a HEAD), and a 301 or 302 of a POST, is followed with a GET without the body (and
//!   without the headers describing it), as browsers and every client do; a 307 or 308 keeps the method and body.
//! - Where the origin changes, `Authorization`, `Proxy-Authorization` and `Cookie` aren't sent on (as browsers,
//!   OkHttp and libcurl do: credentials go only where they were meant to).

use super::url::Url;
use super::{HttpError, HttpExchange, HttpHead, HttpMethod, HttpRequest, HttpRequestBody};
use std::time::Instant;

/// The next request of a redirect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hop {
    pub url: String,
    pub method: HttpMethod,
    /// The body isn't sent again (a GET now).
    pub drop_body: bool,
    /// The origin changed: credentials and cookies are dropped.
    pub cross_origin: bool,
}

/// The hop a response asks for: `status` and `location` the answer of `method` to `from`, `followed` the redirects
/// followed before it. None: it is the answer (not a redirect, or a `Location` that isn't a URL).
pub fn next(
    from: &str,
    method: &HttpMethod,
    status: u16,
    location: Option<&str>,
    https_only: bool,
    followed: u32,
    max_redirects: u32,
) -> Result<Option<Hop>, HttpError> {
    if !matches!(status, 301 | 302 | 303 | 307 | 308) {
        return Ok(None);
    }
    let Some(location) = location.filter(|l| !l.trim().is_empty()) else { return Ok(None) };
    let Some(base) = Url::parse(from) else { return Ok(None) };
    let Some(mut target) = base.join(location) else { return Ok(None) };
    target.fragment = None;
    match target.scheme.as_str() {
        "https" => {}
        "http" if !https_only => {}
        "http" => return Err(HttpError::Insecure(target.to_string())),
        other => return Err(HttpError::Other(format!("a redirect to a URL of another scheme ({other}): {target}"))),
    }
    if followed >= max_redirects {
        return Err(HttpError::TooManyRedirects);
    }
    let to_get =
        (status == 303 && *method != HttpMethod::Head) || (matches!(status, 301 | 302) && *method == HttpMethod::Post);
    Ok(Some(Hop {
        cross_origin: !base.same_origin(&target),
        url: target.to_string(),
        method: if to_get { HttpMethod::Get } else { method.clone() },
        drop_body: to_get,
    }))
}

/// The headers sent on after `hop`: those describing a body dropped with it, and credentials and cookies where the
/// origin changed.
pub fn headers_after(headers: &[(String, String)], hop: &Hop) -> Vec<(String, String)> {
    const BODY: [&str; 4] = ["content-type", "content-length", "content-encoding", "transfer-encoding"];
    const CREDENTIALS: [&str; 3] = ["authorization", "proxy-authorization", "cookie"];
    headers
        .iter()
        .filter(|(name, _)| {
            let name = name.to_ascii_lowercase();
            !(hop.drop_body && BODY.contains(&name.as_str()))
                && !(hop.cross_origin && CREDENTIALS.contains(&name.as_str()))
        })
        .cloned()
        .collect()
}

/// What a hand-following client's hops report through: the head checked for a redirect before the caller's
/// exchange is told (a redirect's head and body are never told), the rest passed through.
struct Hops<'e> {
    exchange: &'e mut dyn HttpExchange,
    url: String,
    method: HttpMethod,
    https_only: bool,
    follow: bool,
    followed: u32,
    max_redirects: u32,
    /// The hop a head asked for, or why it can't be followed.
    next: Option<Result<Hop, HttpError>>,
}

impl HttpExchange for Hops<'_> {
    fn on_upload(&mut self, sent: u64, total: Option<u64>) {
        self.exchange.on_upload(sent, total);
    }

    fn on_head(&mut self, head: &HttpHead) -> bool {
        if self.follow {
            let location = head.header("location");
            match next(
                &self.url,
                &self.method,
                head.status,
                location,
                self.https_only,
                self.followed,
                self.max_redirects,
            ) {
                Ok(None) => {}
                found => {
                    self.next = found.transpose();
                    return false;
                }
            }
        }
        self.exchange.on_head(head)
    }

    fn on_data(&mut self, bytes: &[u8]) -> bool {
        self.exchange.on_data(bytes)
    }

    fn cancelled(&self) -> bool {
        self.exchange.cancelled()
    }
}

/// `request` sent hop by hop through `send` (one exchange, no redirects followed by the client itself: its head
/// told as it came, its final URL the hop's), each redirect followed by [`next`]'s rules while `follow_redirects`
/// says so. The whole exchange's time is shared by the hops (each hop's `request_timeout` what is left of it).
pub fn follow(
    request: HttpRequest<'_>,
    exchange: &mut dyn HttpExchange,
    send: &mut dyn FnMut(HttpRequest<'_>, &mut dyn HttpExchange) -> Result<(), HttpError>,
) -> Result<(), HttpError> {
    let HttpRequest {
        method,
        url,
        headers,
        body,
        https_only,
        follow_redirects,
        max_redirects,
        connect_timeout,
        socket_timeout,
        request_timeout,
    } = request;
    let deadline = request_timeout.map(|t| Instant::now() + t);
    // (the body: its bytes sent again by a 307 or 308, a stream only once)
    let (bytes, mut stream) = match body {
        HttpRequestBody::None => (None, None),
        HttpRequestBody::Bytes(b) => (Some(b), None),
        HttpRequestBody::Stream { length, read } => (None, Some((length, read))),
    };
    let mut has_body = bytes.is_some() || stream.is_some();
    let mut stream_sent = false;
    let mut hops = Hops {
        exchange,
        url: url.to_string(),
        method,
        https_only,
        follow: follow_redirects,
        followed: 0,
        max_redirects,
        next: None,
    };
    let mut headers: Vec<(String, String)> = headers.to_vec();
    loop {
        let left = match deadline {
            Some(d) => {
                let left = d.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(HttpError::RequestTimeout);
                }
                Some(left)
            }
            None => None,
        };
        let body = match (has_body, bytes, stream.as_mut()) {
            (true, Some(b), _) => HttpRequestBody::Bytes(b),
            (true, None, Some((length, read))) => {
                if stream_sent {
                    return Err(HttpError::Body("a streamed body can't be sent again for a redirect".into()));
                }
                stream_sent = true;
                HttpRequestBody::Stream { length: *length, read: &mut **read }
            }
            _ => HttpRequestBody::None,
        };
        let url = hops.url.clone();
        let hop = HttpRequest {
            method: hops.method.clone(),
            url: &url,
            headers: &headers,
            body,
            https_only,
            follow_redirects: false,
            max_redirects: 0,
            connect_timeout,
            socket_timeout,
            request_timeout: left,
        };
        send(hop, &mut hops)?;
        match hops.next.take() {
            None => return Ok(()),
            Some(Err(why)) => return Err(why),
            Some(Ok(hop)) => {
                headers = headers_after(&headers, &hop);
                if hop.drop_body {
                    has_body = false;
                }
                hops.followed += 1;
                hops.url = hop.url;
                hops.method = hop.method;
            }
        }
    }
}

/// What the clients whose answer is read on as it is wanted share (WinHTTP's and Android's `open`: the media
/// player's ranged source): `request` sent hop by hop through `start` (its head received, its body left to read),
/// each redirect followed by [`next`]'s rules while `follow_redirects` says so, the whole exchange's time shared by
/// the hops. A body of bytes only: a stream can't be sent again.
#[cfg_attr(not(any(windows, target_os = "android")), allow(dead_code))]
pub fn open<R>(
    request: HttpRequest<'_>,
    start: &mut dyn FnMut(HttpRequest<'_>) -> Result<(R, HttpHead), HttpError>,
) -> Result<(R, HttpHead), HttpError> {
    let bytes = match request.body {
        HttpRequestBody::None => None,
        HttpRequestBody::Bytes(b) => Some(b),
        HttpRequestBody::Stream { .. } => {
            return Err(HttpError::Other("an answer read as it is wanted is asked for with a body of bytes".into()));
        }
    };
    let deadline = request.request_timeout.map(|t| Instant::now() + t);
    let mut headers = request.headers.to_vec();
    let mut url = request.url.to_string();
    let mut method = request.method.clone();
    let mut has_body = bytes.is_some();
    let mut followed = 0;
    loop {
        let left = match deadline {
            Some(d) => match d.saturating_duration_since(Instant::now()) {
                left if left.is_zero() => return Err(HttpError::RequestTimeout),
                left => Some(left),
            },
            None => None,
        };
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
            request_timeout: left,
        };
        let (answer, head) = start(hop)?;
        let hop = if request.follow_redirects {
            next(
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
        let Some(hop) = hop else { return Ok((answer, head)) };
        drop(answer);
        headers = headers_after(&headers, &hop);
        has_body &= !hop.drop_body;
        followed += 1;
        url = hop.url;
        method = hop.method;
    }
}
