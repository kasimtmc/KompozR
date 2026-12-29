//! `MockEngine`'s WebSocket (KompozR's: Ktor's mock engine has none): a test's server end, a handler given the
//! upgrade request and a [`MockWebSocketServer`] — the frames the client sent, what it sends back, its close — run on
//! a thread of its own while the client's session lives. No network: the frames go between the two ends' channels,
//! and the close handshake is kept as a server keeps it (a close answered with the same reason).

use super::engine::{CloseReasonCell, EngineWebSocket};
#[cfg(not(target_family = "wasm"))]
use super::frame::CloseReasonCodes;
use super::frame::{CloseReason, Frame};
use crate::exception::HttpException;
use crate::request::{HttpRequestData, LocalBoxFuture};
use kompoz_coroutines::Channel;
use std::fmt;
#[cfg(not(target_family = "wasm"))]
use std::future::Future;
use std::sync::Arc;

/// A `MockEngine`'s WebSocket handler: the upgrade request and the server's end; its future runs on a thread of its
/// own, and as it ends the server closes (normally, or with `INTERNAL_ERROR` and the error's text).
pub type MockWebSocketHandler = Arc<
    dyn Fn(HttpRequestData, MockWebSocketServer) -> LocalBoxFuture<'static, Result<(), HttpException>> + Send + Sync,
>;

/// The server's end of a `MockEngine` WebSocket: what the client sent (`incoming`: texts and binaries, `None` once
/// the client closed), what is sent to it ([`send`](Self::send), `outgoing`), the close.
///
/// Kotlin: `MockWebSocketServer`
#[derive(Clone)]
pub struct MockWebSocketServer {
    /// The client's frames.
    pub incoming: Channel<Frame>,
    /// The frames to the client (a close starts the close handshake).
    pub outgoing: Channel<Frame>,
    close_reason: CloseReasonCell,
}

impl MockWebSocketServer {
    /// `frame` sent to the client; once the session closed, Kotlin's `ClosedSendChannelException`.
    pub async fn send(&self, frame: impl Into<Frame>) -> Result<(), HttpException> {
        if self.outgoing.send(frame.into()).await { Ok(()) } else { Err(HttpException::ClosedSendChannel) }
    }

    /// The close handshake started by the server with `reason`.
    pub async fn close(&self, reason: CloseReason) -> Result<(), HttpException> {
        super::session::check_close(&reason)?;
        self.outgoing.send(Frame::Close(Some(reason))).await;
        Ok(())
    }

    /// Why it closed, once it did: the client's close (or the server's own, answered), none where the client gave
    /// the session up.
    pub async fn close_reason(&self) -> Option<CloseReason> {
        self.close_reason.wait().await
    }
}

impl fmt::Debug for MockWebSocketServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MockWebSocketServer").field("close_reason", &self.close_reason).finish()
    }
}

/// The two ends' channels and close reasons, and the close handshake between them.
#[cfg(not(target_family = "wasm"))]
#[derive(Clone)]
struct Link {
    client: EngineWebSocket,
    server: EngineWebSocket,
}

#[cfg(not(target_family = "wasm"))]
impl Link {
    /// The handshake over: both ends closed with `reason` (each end's reason is the other's close, the same here).
    fn closed(&self, reason: Option<CloseReason>) {
        self.client.finish(reason.clone());
        self.server.finish(reason);
    }

    /// The client gave its session up: the server sees the connection lost.
    fn lost(&self) {
        self.client.finish(None);
        self.server.finish(Some(CloseReason::new(CloseReasonCodes::CLOSED_ABNORMALLY, "the client went away")));
    }
}

/// The frames of `from` (an end's outgoing) given to `to` (the other's incoming), until a close goes either way.
#[cfg(not(target_family = "wasm"))]
async fn relay(link: Link, from_client: bool, max_frame_size: u64) {
    let (from, to) = if from_client { (&link.client, &link.server) } else { (&link.server, &link.client) };
    let mut reading = true;
    loop {
        match from.outgoing.receive().await {
            Some(Frame::Close(reason)) => {
                link.closed(Some(reason.unwrap_or_default()));
                return;
            }
            Some(Frame::Ping(_) | Frame::Pong(_)) => {}
            Some(frame) if !from_client && frame.data().len() as u64 > max_frame_size => {
                // (the client's limit, as a connection keeps it)
                link.closed(Some(CloseReason::new(
                    CloseReasonCodes::TOO_BIG,
                    format!("Frame is too big. Max size is {max_frame_size}"),
                )));
                return;
            }
            Some(frame) => {
                if reading && !to.incoming.send(frame).await {
                    reading = false;
                }
            }
            None => {
                // (an end's outgoing cancelled: the handshake is over, or the client gave it up)
                if !link.server.close_reason.is_completed() {
                    link.lost();
                }
                return;
            }
        }
    }
}

/// A WebSocket of `handler`'s: the client's end, the server run on a thread of its own (none on the web, which has
/// no threads: a failure there).
#[cfg(target_family = "wasm")]
pub(crate) fn connect(_: MockWebSocketHandler, _: HttpRequestData, _: u64) -> Result<EngineWebSocket, HttpException> {
    Err(HttpException::Io("MockEngine's WebSocket server runs on a thread: none on the web".into()))
}

/// A WebSocket of `handler`'s: the client's end, the server run on a thread of its own.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn connect(
    handler: MockWebSocketHandler,
    request: HttpRequestData,
    max_frame_size: u64,
) -> Result<EngineWebSocket, HttpException> {
    let link = Link { client: EngineWebSocket::new(|| {}), server: EngineWebSocket::new(|| {}) };
    let client = link.client.clone();
    let server = MockWebSocketServer {
        incoming: link.server.incoming.clone(),
        outgoing: link.server.outgoing.clone(),
        close_reason: link.server.close_reason.clone(),
    };
    {
        // (the client's abort: its outgoing cancelled, which the relay sees)
        let link = link.clone();
        request.cancel.on_cancel(move || link.client.abort());
    }
    let started = std::thread::Builder::new().name("kompoz-http-mock-ws".into()).spawn(move || {
        let ending = link.clone();
        let serve = async move {
            let ended = handler(request, server).await;
            // (the handler done: the server closes, the client answers)
            let reason = match ended {
                Ok(()) => CloseReason::default(),
                Err(e) => CloseReason::new(CloseReasonCodes::INTERNAL_ERROR, e.to_string()),
            };
            if !ending.server.outgoing.is_closed_for_send() {
                ending.server.outgoing.send(Frame::Close(Some(reason))).await;
            }
        };
        let to_server: std::pin::Pin<Box<dyn Future<Output = ()>>> =
            Box::pin(relay(link.clone(), true, max_frame_size));
        let to_client: std::pin::Pin<Box<dyn Future<Output = ()>>> = Box::pin(relay(link, false, max_frame_size));
        super::engine::block_on_all(vec![Box::pin(serve), to_server, to_client]);
    });
    match started {
        Ok(_) => Ok(client),
        Err(e) => Err(HttpException::Io(format!("no thread for MockEngine's WebSocket server: {e}"))),
    }
}
