//! The platform's engine on the web: the browser's `fetch` (http.js), with an `AbortController` each call. The
//! answer's head comes as a record of the page's (`http`, the call's id, `head`), its bytes held by the glue; the
//! body is read part by part as the channel's reader asks for it (`data` records, `end` or `error` at the end), so a
//! body nobody reads is not fetched. `fetch` sends a request's body whole: its upload is told once, after it went.
//! The browser keeps the connection's own limits; the client keeps the request timeout (connecting and the
//! socket's have no counterpart in `fetch`). The browser keeps the cookies: a request's `credentials`
//! (`HttpCookies`' `RequestCredentials`) says whether they go with it.

mod sys;

use crate::channel::{ByteReadChannel, ByteWriter};
use crate::engine::{EngineCapabilities, HttpClientEngine};
use crate::exception::HttpException;
use crate::headers::HeadersBuilder;
use crate::request::{HttpRequestData, LocalBoxFuture};
use crate::response::{HttpProtocolVersion, HttpResponseData};
use crate::status::HttpStatusCode;
use crate::url::Url;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Poll, Waker};
use std::time::SystemTime;

/// A call as it goes: its head (or why there is none) for its future, its body's writer.
#[derive(Default)]
struct Call {
    head: Option<Result<HttpResponseData, HttpException>>,
    waker: Option<Waker>,
    /// The body's reader until the head hands it over, its writer until the end.
    reader: Option<ByteReadChannel>,
    writer: Option<ByteWriter>,
    url: Option<Url>,
    https_only: bool,
    request_time: Option<SystemTime>,
}

kompoz_runtime::tls::thread_local! {
    static CALLS: RefCell<HashMap<u32, Rc<RefCell<Call>>>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u32> = const { Cell::new(1) };
}

/// `buf` filled with the page's cryptographic randomness (Auth's digest's client nonce): whether it was.
pub(crate) fn random(buf: &mut [u8]) -> bool {
    sys::random(buf)
}

/// The engine's records listened to (the library's start on the web).
pub(crate) fn start() {
    kompoz_platform::backend::web::on_record("http", record);
}

fn call(id: u32) -> Option<Rc<RefCell<Call>>> {
    CALLS.with(|c| c.borrow().get(&id).cloned())
}

fn forget(id: u32) {
    CALLS.with(|c| c.borrow_mut().remove(&id));
}

fn wake(call: &Rc<RefCell<Call>>) {
    let waker = call.borrow_mut().waker.take();
    if let Some(w) = waker {
        w.wake();
    }
}

/// The page's `http` records: a call's head, a part of its body, its end, its failure.
fn record(fields: &[String]) {
    let Some(id) = fields.first().and_then(|i| i.parse::<u32>().ok()) else { return };
    let Some(what) = fields.get(1) else { return };
    let Some(c) = call(id) else { return };
    match what.as_str() {
        "head" => {
            let Some(bytes) = sys::take(id) else { return };
            let head = parse_head(&c, &bytes);
            c.borrow_mut().head = Some(head);
            wake(&c);
        }
        "data" => {
            let Some(bytes) = sys::take(id) else { return };
            let wanted = c.borrow().writer.as_ref().is_some_and(|w| w.write_now(&bytes));
            if !wanted {
                sys::cancel(id);
                forget(id);
            }
        }
        "end" => {
            let writer = c.borrow_mut().writer.take();
            if let Some(w) = writer {
                w.close();
            }
            forget(id);
        }
        "error" => {
            let why = fields[2..].join("\t");
            let e = match fields.get(2).map(String::as_str) {
                Some("insecure") => HttpException::InsecureUrl(fields.get(3).cloned().unwrap_or_default()),
                Some("aborted") => HttpException::Cancelled,
                _ => HttpException::Io(why),
            };
            let mut b = c.borrow_mut();
            if b.head.is_none() && b.reader.is_some() {
                b.head = Some(Err(e));
                drop(b);
                wake(&c);
            } else if let Some(w) = b.writer.take() {
                w.fail(e);
            }
            forget(id);
        }
        _ => {}
    }
}

/// The head as http.js holds it: the status, the reason, the URL that answered, then a header a line
/// (`name\tvalue`).
fn parse_head(c: &Rc<RefCell<Call>>, bytes: &[u8]) -> Result<HttpResponseData, HttpException> {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.split('\n');
    let status: u16 = lines.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let reason = lines.next().unwrap_or("");
    let answered = lines.next().unwrap_or("");
    let mut headers = HeadersBuilder::new();
    for line in lines {
        if let Some((name, value)) = line.split_once('\t') {
            headers.append(name, value);
        }
    }
    let mut b = c.borrow_mut();
    let final_url = Url::parse(answered).ok().filter(|u| Some(u) != b.url.as_ref());
    if b.https_only && final_url.as_ref().is_some_and(|u| !u.protocol.is_secure()) {
        return Err(HttpException::InsecureUrl(answered.to_string()));
    }
    Ok(HttpResponseData {
        status: HttpStatusCode::of_response(status, reason),
        headers: headers.build(),
        version: HttpProtocolVersion::HTTP_1_1,
        body: b.reader.take().unwrap_or_else(ByteReadChannel::empty),
        final_url,
        request_time: b.request_time.unwrap_or_else(SystemTime::now),
    })
}

/// The web's engine: `fetch`.
pub(crate) struct FetchEngine;

impl HttpClientEngine for FetchEngine {
    fn name(&self) -> String {
        "platform (fetch)".into()
    }

    fn capabilities(&self) -> EngineCapabilities {
        EngineCapabilities { follows_redirects: true, keeps_timeouts: false }
    }

    fn web_socket(
        &self,
        request: HttpRequestData,
        options: crate::websocket::WebSocketOptions,
    ) -> LocalBoxFuture<'static, Result<(HttpResponseData, crate::websocket::EngineWebSocket), HttpException>> {
        crate::websocket::web::connect(request, options)
    }

    fn execute(&self, request: HttpRequestData) -> LocalBoxFuture<'static, Result<HttpResponseData, HttpException>> {
        Box::pin(async move {
            let body = request.body.to_byte_array().await?;
            let has_body = !request.body.is_empty();
            let id = NEXT.with(|n| {
                let id = n.get();
                n.set(id.wrapping_add(1).max(1));
                id
            });
            let (writer, reader) = ByteReadChannel::pulled(Arc::new(move || sys::read(id)));
            let c = Rc::new(RefCell::new(Call {
                reader: Some(reader),
                writer: Some(writer),
                url: Some(request.url.clone()),
                https_only: request.https_only,
                request_time: Some(SystemTime::now()),
                ..Call::default()
            }));
            CALLS.with(|calls| calls.borrow_mut().insert(id, c.clone()));
            request.cancel.on_cancel(move || {
                sys::cancel(id);
                if let Some(c) = call(id) {
                    let mut b = c.borrow_mut();
                    if b.head.is_none() && b.reader.is_some() {
                        b.head = Some(Err(HttpException::Cancelled));
                        drop(b);
                        wake(&c);
                    } else if let Some(w) = b.writer.take() {
                        w.fail(HttpException::Cancelled);
                    }
                }
                forget(id);
            });
            let mut headers = String::new();
            for (name, value) in request.wire_headers() {
                headers.push_str(&name);
                headers.push('\t');
                headers.push_str(&value);
                headers.push('\n');
            }
            use crate::plugins::cookies::{FETCH_CREDENTIALS, RequestCredentials};
            let credentials = match request.attributes.get(FETCH_CREDENTIALS) {
                None | Some(RequestCredentials::SAME_ORIGIN) => 0,
                Some(RequestCredentials::OMIT) => 1,
                Some(RequestCredentials::INCLUDE) => 2,
            };
            sys::start(
                id,
                request.method.value(),
                &request.url.to_string(),
                &headers,
                has_body.then_some(&body[..]),
                request.follow_redirects,
                credentials,
            );
            let head = std::future::poll_fn(|cx| {
                let mut b = c.borrow_mut();
                match b.head.take() {
                    Some(h) => Poll::Ready(h),
                    None => {
                        b.waker = Some(cx.waker().clone());
                        Poll::Pending
                    }
                }
            })
            .await;
            if head.is_ok()
                && let Some(l) = request.upload_listener()
                && has_body
            {
                l(body.len() as u64, Some(body.len() as u64));
            }
            if head.is_err() {
                sys::cancel(id);
                forget(id);
            }
            head
        })
    }
}
