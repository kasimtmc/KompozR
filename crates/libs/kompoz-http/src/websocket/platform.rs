//! The platform engine's WebSocket natively: the core's `ws_connect` (libcurl's WebSocket API or KompozR's framing
//! over its raw connection on Linux, WinHTTP's WebSocket, `NSURLSessionWebSocketTask`, KompozR's framing over an
//! `SSLSocket` on Android). It connects on a thread of its own, which then receives — each message sent into the
//! session's `incoming`, waiting while it is full —; another sends what the session queues in `outgoing`. The
//! connection keeps the pings and the close handshake; the call's cancel (its client closed) gives it up.

use super::engine::{EngineWebSocket, WebSocketOptions, block_on};
use super::frame::{CloseReason, CloseReasonCodes, Frame};
use crate::channel::ByteReadChannel;
use crate::exception::HttpException;
use crate::headers::{HeadersBuilder, HttpHeaders};
use crate::request::{HttpRequestData, LocalBoxFuture};
use crate::response::{HttpProtocolVersion, HttpResponseData};
use crate::status::HttpStatusCode;
use kompoz_platform_sys::websocket::{self as core, WsConnection, WsError, WsEvent, WsMessage};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};
use std::time::SystemTime;

type Answer = Result<(HttpResponseData, EngineWebSocket), HttpException>;

/// Where the connecting thread leaves its answer for the call's future.
#[derive(Default)]
struct Slot {
    answer: Option<Answer>,
    given: bool,
    waker: Option<Waker>,
}

/// `answer` given, where none was (the first counts); whether it was.
fn give(slot: &Mutex<Slot>, answer: Answer) -> bool {
    let waker = {
        let mut s = slot.lock().unwrap_or_else(|e| e.into_inner());
        if s.given {
            return false;
        }
        s.given = true;
        s.answer = Some(answer);
        s.waker.take()
    };
    if let Some(w) = waker {
        w.wake();
    }
    true
}

/// `request` connected as a WebSocket by the core, as `options` say.
pub(crate) fn connect(
    request: HttpRequestData,
    options: WebSocketOptions,
) -> LocalBoxFuture<'static, Result<(HttpResponseData, EngineWebSocket), HttpException>> {
    if let Err(e) = core::handshake::check_headers(&request.wire_headers()) {
        return Box::pin(std::future::ready(Err(HttpException::IllegalArgument(e.to_string()))));
    }
    let slot = Arc::new(Mutex::new(Slot::default()));
    {
        let slot = slot.clone();
        request.cancel.on_cancel(move || {
            give(&slot, Err(HttpException::Cancelled));
        });
    }
    let worker = slot.clone();
    let started =
        std::thread::Builder::new().name("kompoz-http-ws".into()).spawn(move || run(request, options, worker));
    if let Err(e) = started {
        return Box::pin(std::future::ready(Err(HttpException::Io(format!("no thread for the WebSocket: {e}")))));
    }
    Box::pin(std::future::poll_fn(move |cx| {
        let mut s = slot.lock().unwrap_or_else(|e| e.into_inner());
        match s.answer.take() {
            Some(a) => Poll::Ready(a),
            None => {
                s.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }))
}

/// The connection on its thread: connected, its answer given, then received until it ends.
fn run(request: HttpRequestData, options: WebSocketOptions, slot: Arc<Mutex<Slot>>) {
    let headers = request.wire_headers();
    let url = request.url.to_string();
    let mut ws = core::WsRequest::new(&url);
    ws.headers = &headers;
    ws.https_only = request.https_only;
    ws.connect_timeout = request.connect_timeout;
    ws.max_message_size = usize::try_from(options.max_frame_size).unwrap_or(usize::MAX);
    ws.ping_interval = options.ping_interval;
    ws.pong_timeout = options.pong_timeout;
    let cancel = request.cancel.clone();
    // (what the request carries isn't kept while the connection lives: its call's slot among it)
    drop(request);
    let connection = match core::ws_connect(ws, &|| cancel.is_cancelled()) {
        Ok(c) => Arc::new(c),
        Err(e) => {
            give(&slot, Err(connect_error(e)));
            return;
        }
    };
    let aborting = connection.clone();
    let socket = EngineWebSocket::new(move || aborting.abort());
    if !give(&slot, Ok((head_of(&connection), socket.clone()))) {
        // (cancelled while it connected)
        connection.abort();
        return;
    }
    {
        // (the client closed: given up)
        let socket = socket.clone();
        cancel.on_cancel(move || socket.abort());
    }
    let sending = (connection.clone(), socket.clone());
    let sender =
        std::thread::Builder::new().name("kompoz-http-ws-send".into()).spawn(move || send(sending.0, sending.1));
    if sender.is_err() {
        socket.abort();
        return;
    }
    receive(&connection, &socket);
    drop(cancel);
}

/// The 101 answer as an engine gives it: its headers (the subprotocol chosen among them), no body.
fn head_of(connection: &WsConnection) -> HttpResponseData {
    let head = connection.head();
    let mut headers = HeadersBuilder::new();
    for (name, value) in &head.headers {
        headers.append(name, value);
    }
    if let Some(p) = connection.protocol()
        && !headers.contains(HttpHeaders::SecWebSocketProtocol)
    {
        headers.append(HttpHeaders::SecWebSocketProtocol, p);
    }
    HttpResponseData {
        status: HttpStatusCode::of_response(if head.status == 0 { 101 } else { head.status }, &head.reason),
        headers: headers.build(),
        version: HttpProtocolVersion::of_core(head.version),
        body: ByteReadChannel::empty(),
        final_url: None,
        request_time: SystemTime::now(),
    }
}

/// The messages received into `incoming` until the connection ends (its close, a failure, being given up). Once
/// nobody reads them (the session gone, its close queued), they are dropped until the close's answer.
fn receive(connection: &WsConnection, socket: &EngineWebSocket) {
    let mut reading = true;
    loop {
        match connection.receive() {
            Ok(WsEvent::Message(m)) => {
                let frame = match m {
                    WsMessage::Text(t) => Frame::Text(t),
                    WsMessage::Binary(b) => Frame::Binary(b),
                };
                if reading && !block_on(socket.incoming.send(frame)) {
                    reading = false;
                }
            }
            Ok(WsEvent::Closed(close)) => {
                socket.finish(close.code.map(|code| CloseReason::new(code, close.reason)));
                return;
            }
            Err(e) => {
                socket.finish(ended_by(e));
                return;
            }
        }
    }
}

/// What the session queues, sent until the close goes or the connection ends.
fn send(connection: Arc<WsConnection>, socket: EngineWebSocket) {
    while let Some(frame) = block_on(socket.outgoing.receive()) {
        let sent = match frame {
            Frame::Text(t) => connection.send(&WsMessage::Text(t)),
            Frame::Binary(b) => connection.send(&WsMessage::Binary(b)),
            Frame::Close(reason) => {
                let reason = reason.unwrap_or_default();
                // (nothing more goes after a close; the server's answer comes to the receiving thread)
                socket.outgoing.close();
                if connection.close(reason.code, &reason.message).is_err() {
                    socket.abort();
                }
                return;
            }
            // (the connection's own: it pings as asked and answers the server's)
            Frame::Ping(_) | Frame::Pong(_) => Ok(()),
        };
        if sent.is_err() {
            // (the connection is over: the receiving thread tells why)
            return;
        }
    }
}

/// A connection's failure before it opened, as Ktor's exception.
pub(crate) fn connect_error(e: WsError) -> HttpException {
    match e {
        WsError::NoClient(why) => HttpException::NoEngine(why),
        WsError::Insecure(url) => HttpException::InsecureUrl(url),
        WsError::Connect(why) | WsError::Lost(why) => HttpException::Io(why),
        WsError::ConnectTimeout => HttpException::ConnectTimeout,
        WsError::Cancelled => HttpException::Cancelled,
        WsError::Handshake { status: 0, why } => HttpException::WebSocket(format!("Handshake exception: {why}")),
        WsError::Handshake { status, .. } => {
            HttpException::WebSocket(format!("Handshake exception, expected status code 101 but was {status}"))
        }
        other => HttpException::WebSocket(other.to_string()),
    }
}

/// Why an open connection ended, as its close reason (Ktor's: the session closes itself with it).
fn ended_by(e: WsError) -> Option<CloseReason> {
    match e {
        WsError::Cancelled | WsError::Closed => None,
        WsError::Protocol(why) => Some(CloseReason::new(CloseReasonCodes::PROTOCOL_ERROR, why)),
        WsError::TooBig(limit) => {
            Some(CloseReason::new(CloseReasonCodes::TOO_BIG, format!("Frame is too big. Max size is {limit}")))
        }
        WsError::PongTimeout => Some(CloseReason::new(CloseReasonCodes::INTERNAL_ERROR, "Ping timeout")),
        WsError::Lost(why) => Some(CloseReason::new(CloseReasonCodes::CLOSED_ABNORMALLY, why)),
        other => Some(CloseReason::new(CloseReasonCodes::INTERNAL_ERROR, other.to_string())),
    }
}
