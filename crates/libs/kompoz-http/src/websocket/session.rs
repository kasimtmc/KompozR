//! A client's WebSocket session (Ktor's `DefaultClientWebSocketSession`): the frames received (`incoming`), the
//! frames to send (`outgoing`, or [`send`](DefaultClientWebSocketSession::send)), the close and why it closed, and
//! values sent and received through the plugin's converter.

use super::converter::WebsocketContentConverter;
use super::engine::EngineWebSocket;
use super::frame::{CloseReason, Frame};
use crate::content::TypedBody;
use crate::exception::HttpException;
use crate::response::{HttpResponse, TypeTarget};
use kompoz_coroutines::Channel;
use kompoz_json::Serializable;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// What a session's clones share; as the last goes, a session not closed is closed normally.
struct Shared {
    socket: EngineWebSocket,
    call: HttpResponse,
    converter: Option<Arc<dyn WebsocketContentConverter>>,
    ping_interval_millis: Option<u64>,
    max_frame_size: u64,
    /// Its close was queued (`close`): the handshake ends the connection.
    closing: AtomicBool,
}

impl Drop for Shared {
    fn drop(&mut self) {
        let s = &self.socket;
        if self.closing.load(Ordering::Acquire) || s.close_reason.is_completed() || s.outgoing.is_closed_for_send() {
            return;
        }
        // (nobody reads what comes from now on; the close handshake ends the connection, or it is given up where
        // the close can't be queued)
        s.incoming.cancel();
        if !s.outgoing.try_send(Frame::Close(Some(CloseReason::default()))).is_success() {
            s.abort();
        }
    }
}

/// A client's WebSocket session (Ktor's `DefaultClientWebSocketSession`, what `web_socket`'s block is given and
/// `web_socket_session` gives): `incoming`, the texts and binaries received, closed after the last; `outgoing`, what
/// is sent (a close starts the close handshake); [`close_reason`](Self::close_reason), why it closed. The
/// connection pings and answers pings itself, and answers the server's close. Clones are the same session; as the
/// last is dropped, a session not closed is closed normally. Its futures are awaited on any thread.
///
/// Kotlin: `DefaultClientWebSocketSession`
#[derive(Clone)]
pub struct DefaultClientWebSocketSession {
    /// The frames received (Ktor's `incoming`): texts and binaries; `None` once it closed and they were read.
    pub incoming: Channel<Frame>,
    /// The frames to send (Ktor's `outgoing`): a text or binary sent as a message, a close starting the close
    /// handshake (pings and pongs are the connection's own: dropped).
    pub outgoing: Channel<Frame>,
    shared: Arc<Shared>,
}

impl DefaultClientWebSocketSession {
    pub(crate) fn new(
        socket: EngineWebSocket,
        call: HttpResponse,
        converter: Option<Arc<dyn WebsocketContentConverter>>,
        ping_interval_millis: Option<u64>,
        max_frame_size: u64,
    ) -> DefaultClientWebSocketSession {
        DefaultClientWebSocketSession {
            incoming: socket.incoming.clone(),
            outgoing: socket.outgoing.clone(),
            shared: Arc::new(Shared {
                socket,
                call,
                converter,
                ping_interval_millis,
                max_frame_size,
                closing: AtomicBool::new(false),
            }),
        }
    }

    /// The upgrade's answer (Ktor's `call.response`): its status (101), its headers (the subprotocol chosen,
    /// `Sec-WebSocket-Protocol`), its request.
    pub fn call(&self) -> &HttpResponse {
        &self.shared.call
    }

    /// The subprotocol the server chose, if it chose one (its answer's `Sec-WebSocket-Protocol`).
    pub fn protocol(&self) -> Option<String> {
        self.shared.call.headers.get(crate::headers::HttpHeaders::SecWebSocketProtocol).map(str::to_string)
    }

    /// How often a ping is sent, none for no pings (Ktor's `pingIntervalMillis`).
    pub fn ping_interval_millis(&self) -> Option<u64> {
        self.shared.ping_interval_millis
    }

    /// How long a ping's pong is waited for (Ktor's `timeoutMillis`: 15 seconds).
    pub fn timeout_millis(&self) -> u64 {
        super::TIMEOUT_MILLIS
    }

    /// The largest message taken (Ktor's `maxFrameSize`).
    pub fn max_frame_size(&self) -> u64 {
        self.shared.max_frame_size
    }

    /// The plugin's converter (Ktor's `converter`).
    pub fn converter(&self) -> Option<&Arc<dyn WebsocketContentConverter>> {
        self.shared.converter.as_ref()
    }

    /// `frame` sent (Ktor's `send(frame)`, `send(text)`, `send(bytes)`): queued to go, waiting while the queue is
    /// full; once the session closed, Kotlin's `ClosedSendChannelException`.
    pub async fn send(&self, frame: impl Into<Frame>) -> Result<(), HttpException> {
        if self.outgoing.send(frame.into()).await { Ok(()) } else { Err(HttpException::ClosedSendChannel) }
    }

    /// The close handshake started with `reason` (Ktor's `close(reason)`; `CloseReason::default()` is its default,
    /// a normal close): the close frame queued, the server's answer ending `incoming` and giving
    /// [`close_reason`](Self::close_reason). Of a session that closed already: nothing. A code that can't be sent
    /// (1005, 1006, 1015, under 1000, 1016–2999 or over 4999) or a reason over 123 bytes: `IllegalArgumentException`.
    pub async fn close(&self, reason: CloseReason) -> Result<(), HttpException> {
        check_close(&reason)?;
        self.shared.closing.store(true, Ordering::Release);
        self.outgoing.send(Frame::Close(Some(reason))).await;
        Ok(())
    }

    /// Why it closed, once it did (Ktor's `closeReason.await()`): the server's close (its answer to ours, or its
    /// own), or what ended it — `TOO_BIG` for a message over `max_frame_size`, `PROTOCOL_ERROR`, `INTERNAL_ERROR`
    /// "Ping timeout", `CLOSED_ABNORMALLY` for a connection lost —; none where it was given up or the server's close
    /// had no code.
    pub async fn close_reason(&self) -> Option<CloseReason> {
        self.shared.socket.close_reason.wait().await
    }

    /// The reason it closed with, if it closed yet.
    pub fn close_reason_now(&self) -> Option<Option<CloseReason>> {
        self.shared.socket.close_reason.get()
    }

    /// Whether it closed (its close reason given).
    pub fn is_closed(&self) -> bool {
        self.shared.socket.close_reason.is_completed()
    }

    /// Given up at once, no close sent (Ktor's `cancel()`): `incoming` ends, sends fail.
    pub fn cancel(&self) {
        self.shared.socket.abort();
    }

    /// `data` sent through the plugin's converter (Ktor's `sendSerialized(data)`): kotlinx.serialization's writes
    /// a text frame of its JSON. No converter: `WebsocketConverterNotFoundException`.
    pub async fn send_serialized<T: Serializable + Send + Sync + 'static>(&self, data: T) -> Result<(), HttpException> {
        let converter = self.converter_or_fail()?;
        let frame = converter.serialize(&TypedBody::new(data))?;
        self.send(frame).await
    }

    /// The next frame read through the plugin's converter as a `T` (Ktor's `receiveDeserialized<T>()`). No
    /// converter, or a frame it doesn't read: `WebsocketConverterNotFoundException`; the session closed: Kotlin's
    /// `ClosedReceiveChannelException`; not a `T`: `WebsocketDeserializeException` (or kotlinx's
    /// `SerializationException`).
    pub async fn receive_deserialized<T: Serializable + 'static>(&self) -> Result<T, HttpException> {
        let converter = self.converter_or_fail()?;
        let Some(frame) = self.incoming.receive().await else {
            return Err(HttpException::ClosedReceiveChannel);
        };
        let target = TypeTarget::of::<T>();
        if !converter.is_applicable(&frame) {
            return Err(HttpException::WebsocketConverterNotFound(format!(
                "Unsupported frame {:?}",
                frame.frame_type()
            )));
        }
        let value = converter.deserialize(&target, &frame)?;
        value.downcast::<T>().map(|v| *v).map_err(|_| {
            HttpException::WebsocketDeserialize(
                format!("Can't deserialize value: expected value of type {}", target.type_name),
                Box::new(frame),
            )
        })
    }

    fn converter_or_fail(&self) -> Result<&Arc<dyn WebsocketContentConverter>, HttpException> {
        self.shared
            .converter
            .as_ref()
            .ok_or_else(|| HttpException::WebsocketConverterNotFound("No converter was found for websocket".into()))
    }
}

impl fmt::Debug for DefaultClientWebSocketSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DefaultClientWebSocketSession")
            .field("url", &self.shared.call.request.url)
            .field("close_reason", &self.shared.socket.close_reason)
            .finish()
    }
}

/// Whether `reason` can be sent in a close frame (RFC 6455 §7.4).
pub(crate) fn check_close(reason: &CloseReason) -> Result<(), HttpException> {
    if !kompoz_platform_sys::websocket::frame::is_valid_close_code(reason.code) {
        return Err(HttpException::IllegalArgument(format!("{} isn't a close code that can be sent", reason.code)));
    }
    if reason.message.len() > kompoz_platform_sys::websocket::frame::MAX_CLOSE_REASON {
        return Err(HttpException::IllegalArgument(format!(
            "a close reason over {} bytes",
            kompoz_platform_sys::websocket::frame::MAX_CLOSE_REASON
        )));
    }
    Ok(())
}
