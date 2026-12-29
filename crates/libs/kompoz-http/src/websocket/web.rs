//! The platform engine's WebSocket on the web: the browser's `WebSocket` (http.js), its events as the page's `ws`
//! records — `open` (the subprotocol chosen), `message` (its kind; the message held by the glue, taken in order),
//! `close` (the code, the reason, whether it was clean), `failed` (the constructor's error) — and its frames sent
//! as the session queues them (a pump woken by the outgoing channel, on the page's one thread).
//!
//! The browser takes no request headers but the subprotocols (`Sec-WebSocket-Protocol`: the others are left out),
//! pings by itself, can't be made to wait (what it receives is buffered whole), and closes only with 1000 or a code
//! of 3000–4999 (another is sent as 1000, its reason kept).

use super::engine::{EngineWebSocket, WebSocketOptions};
use super::frame::{CloseReason, CloseReasonCodes, Frame};
use crate::channel::ByteReadChannel;
use crate::exception::HttpException;
use crate::headers::{HeadersBuilder, HttpHeaders};
use crate::request::{HttpRequestData, LocalBoxFuture};
use crate::response::{HttpProtocolVersion, HttpResponseData};
use crate::status::HttpStatusCode;
use kompoz_coroutines::ReceiveFuture;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::time::SystemTime;

mod imports {
    #[link(wasm_import_module = "kompoz")]
    unsafe extern "C" {
        pub(super) fn web_ws_open(
            id: u32,
            url: *const u8,
            url_length: usize,
            protocols: *const u8,
            protocols_length: usize,
        );
        pub(super) fn web_ws_send(id: u32, binary: u32, data: *const u8, data_length: usize);
        pub(super) fn web_ws_close(id: u32, code: u32, reason: *const u8, reason_length: usize);
        pub(super) fn web_ws_take(id: u32) -> i32;
        pub(super) fn web_ws_abort(id: u32);
    }
}

/// A socket as it goes: its open answer for the call's future, its channels, the pending receive of what it sends.
struct Socket {
    answer: Option<Result<(HttpResponseData, EngineWebSocket), HttpException>>,
    waker: Option<Waker>,
    socket: EngineWebSocket,
    opened: bool,
    max_frame_size: u64,
    /// The outgoing channel's receive waiting for the next frame (kept, so its wake comes).
    pending: Option<ReceiveFuture<Frame>>,
    pumping: bool,
    /// Woken while it pumped: it looks again.
    again: bool,
}

kompoz_runtime::tls::thread_local! {
    static SOCKETS: RefCell<HashMap<u32, Rc<RefCell<Socket>>>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u32> = const { Cell::new(1) };
}

fn socket(id: u32) -> Option<Rc<RefCell<Socket>>> {
    SOCKETS.with(|s| s.borrow().get(&id).cloned())
}

fn forget(id: u32) {
    SOCKETS.with(|s| s.borrow_mut().remove(&id));
}

/// The engine's records listened to (the library's start on the web).
pub(crate) fn start() {
    kompoz_platform::backend::web::on_record("ws", record);
}

fn answer(s: &Rc<RefCell<Socket>>, a: Result<(HttpResponseData, EngineWebSocket), HttpException>) {
    let waker = {
        let mut b = s.borrow_mut();
        b.answer = Some(a);
        b.waker.take()
    };
    if let Some(w) = waker {
        w.wake();
    }
}

/// The socket `id` over: its end told, its pump stopped, forgotten.
fn finish(id: u32, s: &Rc<RefCell<Socket>>, reason: Option<CloseReason>) {
    let socket = {
        let mut b = s.borrow_mut();
        b.pending = None;
        b.socket.clone()
    };
    forget(id);
    socket.finish(reason);
}

/// The page's `ws` records.
fn record(fields: &[String]) {
    use kompoz_platform::backend::web::decoded;
    let Some(id) = fields.first().and_then(|i| i.parse::<u32>().ok()) else { return };
    let Some(what) = fields.get(1) else { return };
    let Some(s) = socket(id) else { return };
    match what.as_str() {
        "open" => {
            let protocol = fields.get(2).map(|p| decoded(p)).unwrap_or_default();
            let mut headers = HeadersBuilder::new();
            if !protocol.is_empty() {
                headers.append(HttpHeaders::SecWebSocketProtocol, protocol);
            }
            let head = HttpResponseData {
                status: HttpStatusCode::SwitchingProtocols,
                headers: headers.build(),
                version: HttpProtocolVersion::HTTP_1_1,
                body: ByteReadChannel::empty(),
                final_url: None,
                request_time: SystemTime::now(),
            };
            let socket = {
                let mut b = s.borrow_mut();
                b.opened = true;
                b.socket.clone()
            };
            answer(&s, Ok((head, socket)));
            pump(id);
        }
        "message" => {
            // SAFETY: a number; the length is the glue's held result's.
            let Some(bytes) = kompoz_web::take_result(unsafe { imports::web_ws_take(id) }) else { return };
            let (socket, max) = {
                let b = s.borrow();
                (b.socket.clone(), b.max_frame_size)
            };
            if bytes.len() as u64 > max {
                let reason =
                    CloseReason::new(CloseReasonCodes::TOO_BIG, format!("Frame is too big. Max size is {max}"));
                close_socket(id, &reason);
                finish(id, &s, Some(reason));
                return;
            }
            let frame = if fields.get(2).map(String::as_str) == Some("text") {
                match String::from_utf8(bytes) {
                    Ok(t) => Frame::Text(t),
                    Err(e) => Frame::Binary(e.into_bytes()),
                }
            } else {
                Frame::Binary(bytes)
            };
            // (unbounded: the browser can't be made to wait; a session gone takes nothing)
            let _ = socket.incoming.try_send(frame);
        }
        "close" => {
            let code: u16 = fields.get(2).and_then(|c| c.parse().ok()).unwrap_or(1006);
            let reason = fields.get(3).map(|r| decoded(r)).unwrap_or_default();
            if !s.borrow().opened {
                forget(id);
                let why = if reason.is_empty() { format!("the connection closed ({code})") } else { reason };
                answer(&s, Err(HttpException::WebSocket(format!("Handshake exception: {why}"))));
                return;
            }
            let reason = match code {
                1005 => None,
                1006 if reason.is_empty() => {
                    Some(CloseReason::new(CloseReasonCodes::CLOSED_ABNORMALLY, "the connection was lost"))
                }
                code => Some(CloseReason::new(code, reason)),
            };
            finish(id, &s, reason);
        }
        "failed" => {
            let why = fields.get(2).map(|r| decoded(r)).unwrap_or_default();
            forget(id);
            answer(&s, Err(HttpException::WebSocket(why)));
        }
        _ => {}
    }
}

/// What wakes a socket's pump: the outgoing channel's receive.
struct PumpWaker(u32);

impl Wake for PumpWaker {
    fn wake(self: Arc<Self>) {
        pump(self.0);
    }
}

/// The socket's outgoing frames sent as they are queued, until its receive waits again.
fn pump(id: u32) {
    let Some(s) = socket(id) else { return };
    {
        let mut b = s.borrow_mut();
        if b.pumping {
            b.again = true;
            return;
        }
        b.pumping = true;
    }
    let waker: Waker = Arc::new(PumpWaker(id)).into();
    let mut cx = Context::from_waker(&waker);
    loop {
        let mut receive = {
            let mut b = s.borrow_mut();
            match b.pending.take() {
                Some(r) => r,
                None => b.socket.outgoing.receive(),
            }
        };
        match std::pin::Pin::new(&mut receive).poll(&mut cx) {
            Poll::Pending => {
                let mut b = s.borrow_mut();
                b.pending = Some(receive);
                if std::mem::take(&mut b.again) {
                    continue;
                }
                break;
            }
            Poll::Ready(None) => break,
            Poll::Ready(Some(frame)) => {
                if !send(id, &s, frame) {
                    break;
                }
            }
        }
    }
    s.borrow_mut().pumping = false;
}

/// `frame` given to the browser's socket; false once nothing more goes.
fn send(id: u32, s: &Rc<RefCell<Socket>>, frame: Frame) -> bool {
    match frame {
        // SAFETY: the import copies the bytes before it returns; the rest are numbers.
        Frame::Text(t) => unsafe { imports::web_ws_send(id, 0, t.as_ptr(), t.len()) },
        // SAFETY: as above.
        Frame::Binary(b) => unsafe { imports::web_ws_send(id, 1, b.as_ptr(), b.len()) },
        Frame::Close(reason) => {
            close_socket(id, &reason.unwrap_or_default());
            s.borrow().socket.outgoing.close();
            return false;
        }
        // (the browser's own)
        Frame::Ping(_) | Frame::Pong(_) => {}
    }
    true
}

fn close_socket(id: u32, reason: &CloseReason) {
    // SAFETY: the import copies the reason's bytes before it returns; the rest are numbers.
    unsafe { imports::web_ws_close(id, u32::from(reason.code), reason.message.as_ptr(), reason.message.len()) }
}

/// `request` connected by the browser's `WebSocket`, as `options` say (its subprotocols offered; its pings the
/// browser's).
pub(crate) fn connect(
    request: HttpRequestData,
    options: WebSocketOptions,
) -> LocalBoxFuture<'static, Result<(HttpResponseData, EngineWebSocket), HttpException>> {
    let id = NEXT.with(|n| {
        let id = n.get();
        n.set(id.wrapping_add(1).max(1));
        id
    });
    let socket = EngineWebSocket::unbounded(move || {
        // SAFETY: a number.
        unsafe { imports::web_ws_abort(id) };
        forget(id);
    });
    let s = Rc::new(RefCell::new(Socket {
        answer: None,
        waker: None,
        socket: socket.clone(),
        opened: false,
        max_frame_size: options.max_frame_size,
        pending: None,
        pumping: false,
        again: false,
    }));
    SOCKETS.with(|all| all.borrow_mut().insert(id, s.clone()));
    {
        // (the call cancelled, its client closed: given up)
        let socket = socket.clone();
        request.cancel.on_cancel(move || {
            if let Some(s) = self::socket(id) {
                let opened = s.borrow().opened;
                if !opened {
                    answer(&s, Err(HttpException::Cancelled));
                }
            }
            socket.abort();
        });
    }
    let protocols: Vec<String> = request
        .headers
        .get_all(HttpHeaders::SecWebSocketProtocol)
        .into_iter()
        .flatten()
        .flat_map(|v| v.split(',').map(|p| p.trim().to_string()).collect::<Vec<_>>())
        .filter(|p| !p.is_empty())
        .collect();
    let protocols = protocols.join("\n");
    let url = request.url.to_string();
    // SAFETY: the import copies the strings' bytes before it returns; the rest are numbers.
    unsafe { imports::web_ws_open(id, url.as_ptr(), url.len(), protocols.as_ptr(), protocols.len()) };
    Box::pin(std::future::poll_fn(move |cx| {
        let mut b = s.borrow_mut();
        match b.answer.take() {
            Some(a) => Poll::Ready(a),
            None => {
                b.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }))
}
