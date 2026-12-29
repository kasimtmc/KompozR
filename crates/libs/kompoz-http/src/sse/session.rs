//! A stream's session (Ktor's `ClientSSESession`): its events as they come, read by the parser from the response's
//! streamed body, and its reconnections — after the reconnection time (the server's `retry`, else the config's),
//! with `Last-Event-ID`, at most `max_reconnection_attempts` in a row without an event between.

use super::event::{ServerSentEvent, TypedServerSentEvent};
use super::parser::EventParser;
use super::{SseDeserializer, connect};
use crate::channel::{ByteReadChannel, PART_SIZE};
use crate::client::HttpClient;
use crate::exception::HttpException;
use crate::headers::HttpHeaders;
use crate::request::HttpRequestBuilder;
use crate::response::{HttpResponse, TypeTarget};
use kompoz_json::Serializable;
use std::collections::VecDeque;
use std::fmt;
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Poll, Waker};
use std::time::Duration;

/// What a session's stream reads with: its client and request (sent again on a reconnection), the body, the
/// parser and the events it ended, and how it reconnects.
pub(crate) struct SseStream {
    pub client: HttpClient,
    pub request: HttpRequestBuilder,
    /// The body being read; none while disconnected.
    pub body: Option<ByteReadChannel>,
    pub parser: EventParser,
    pub ready: VecDeque<ServerSentEvent>,
    pub reconnection_time: Duration,
    pub max_reconnection_attempts: u32,
    /// Reconnections in a row without an event between.
    pub attempts: u32,
    pub show_comment_events: bool,
    pub show_retry_events: bool,
    /// Why the last connection ended or the last reconnection failed (what the stream ends with when it may
    /// reconnect no more).
    pub failure: Option<HttpException>,
    /// No more events: the stream ended, or failed in a way no reconnection mends.
    pub ended: bool,
}

impl SseStream {
    /// The reconnection time: the server's last `retry`, else the config's.
    fn wait(&self) -> Duration {
        self.parser.reconnection_time().map_or(self.reconnection_time, Duration::from_millis)
    }

    /// The next event shown, none at the stream's end (or as the session closes), or why it failed.
    async fn next(&mut self, session: &Session) -> Result<Option<ServerSentEvent>, HttpException> {
        loop {
            if let Some(event) = self.ready.pop_front() {
                return Ok(Some(event));
            }
            if self.ended {
                return Ok(None);
            }
            if let Some(body) = &mut self.body {
                let Some(part) = session.until_closed(body.read_available(PART_SIZE)).await else {
                    self.end();
                    return Ok(None);
                };
                match part {
                    Ok(Some(bytes)) => self.read(&bytes),
                    Ok(None) => self.disconnected(None),
                    Err(HttpException::Cancelled) => {
                        self.end();
                        return Err(HttpException::Cancelled);
                    }
                    Err(e) => self.disconnected(Some(e)),
                }
                continue;
            }
            if self.attempts >= self.max_reconnection_attempts {
                self.end();
                return match self.failure.take() {
                    Some(e) => Err(e),
                    None => Ok(None),
                };
            }
            if session.until_closed(crate::timer::sleep(self.wait())).await.is_none() {
                self.end();
                return Ok(None);
            }
            self.attempts += 1;
            let mut request = self.request.clone();
            let id = self.parser.last_event_id();
            if id.is_empty() {
                request.headers.remove(HttpHeaders::LastEventID);
            } else {
                request.headers.set(HttpHeaders::LastEventID, id);
            }
            let Some(connected) = session.until_closed(connect(&self.client, request)).await else {
                self.end();
                return Ok(None);
            };
            match connected {
                Ok(response) => {
                    self.body = Some(response.body_as_channel());
                    self.parser.restart();
                    self.failure = None;
                    session.lock().response = response;
                }
                Err(e) if reconnectable(&e) => self.failure = Some(e),
                Err(e) => {
                    self.end();
                    return Err(e);
                }
            }
        }
    }

    /// A part of the body read: its events, those shown kept to give.
    fn read(&mut self, bytes: &[u8]) {
        let before = self.parser.dispatched();
        let mut events = Vec::new();
        self.parser.push(bytes, &mut events);
        if self.parser.dispatched() != before {
            self.attempts = 0;
        }
        let (comments, retries) = (self.show_comment_events, self.show_retry_events);
        self.ready.extend(
            events
                .into_iter()
                .filter(|e| e.data.is_some() || (comments && e.comments.is_some()) || (retries && e.retry.is_some())),
        );
    }

    /// The connection ended (`failure` why, none at the body's end): reconnected after the wait where it may be.
    fn disconnected(&mut self, failure: Option<HttpException>) {
        self.body = None;
        self.parser.end();
        self.failure = failure;
    }

    fn end(&mut self) {
        self.ended = true;
        if let Some(mut body) = self.body.take() {
            body.cancel();
        }
    }
}

/// Whether a reconnection that failed so may be tried again: the connection's failures (the standard's network
/// errors), not an answer that isn't an event stream, a cancel or a request that can't be sent.
fn reconnectable(e: &HttpException) -> bool {
    let cause = match e {
        HttpException::SseClient { response: None, cause: Some(cause), .. } => cause,
        _ => return false,
    };
    matches!(
        **cause,
        HttpException::Io(_)
            | HttpException::ConnectTimeout
            | HttpException::SocketTimeout
            | HttpException::RequestTimeout
    )
}

/// What a session's clones share.
pub(crate) struct SessionState {
    /// The stream, out while a read of it runs.
    stream: Option<SseStream>,
    /// The connection's response (the last reconnection's).
    response: HttpResponse,
    /// A failure `next` ended a stream with that no caller saw: what `sse` fails with after its block.
    unseen: Option<HttpException>,
    closed: bool,
    /// The read running, woken as the session closes.
    reader: Option<Waker>,
    deserializer: SseDeserializer,
}

#[derive(Clone)]
pub(crate) struct Session(Arc<Mutex<SessionState>>);

impl Session {
    fn lock(&self) -> MutexGuard<'_, SessionState> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `work`'s value, none where the session closes first (`work` dropped then: a read, a wait, a reconnection).
    async fn until_closed<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        let mut work = pin!(work);
        poll_fn(|cx| {
            {
                let mut s = self.lock();
                if s.closed {
                    return Poll::Ready(None);
                }
                s.reader = Some(cx.waker().clone());
            }
            work.as_mut().poll(cx).map(Some)
        })
        .await
    }
}

/// A stream of server-sent events (Ktor's `ClientSSESession`, `ClientSSESessionWithDeserialization`): the
/// [`incoming`](Self::incoming) events, the response of its connection, and its events' data read as a type
/// ([`deserialize`](Self::deserialize)). Clones share it; [`close`](Self::close) (or the end of `client.sse`'s
/// block) stops it.
///
/// Kotlin: `ClientSSESession`
#[derive(Clone)]
pub struct ClientSSESession {
    session: Session,
}

impl ClientSSESession {
    pub(crate) fn new(stream: SseStream, response: HttpResponse, deserializer: SseDeserializer) -> ClientSSESession {
        ClientSSESession {
            session: Session(Arc::new(Mutex::new(SessionState {
                stream: Some(stream),
                response,
                unseen: None,
                closed: false,
                reader: None,
                deserializer,
            }))),
        }
    }

    /// Its events as they come (Ktor's `incoming`): read once, by one reader at a time.
    pub fn incoming(&self) -> SseIncoming {
        SseIncoming { session: self.session.clone() }
    }

    /// The response of its connection, the last reconnection's (Ktor's `call.response`); its body is the stream's.
    pub fn response(&self) -> HttpResponse {
        self.session.lock().response.clone()
    }

    /// `data` read as a `T` by the session's deserializer (Ktor's `deserialize<T>(data)`): none where there is no
    /// data; an error where it isn't a `T`. By default kompoz-json's: the JSON format the client's
    /// `ContentNegotiation` has for `application/json`, else `Json::Default`.
    pub fn deserialize<T: Serializable + 'static>(&self, data: Option<&str>) -> Result<Option<T>, HttpException> {
        let Some(data) = data else { return Ok(None) };
        let deserializer = self.session.lock().deserializer.clone();
        let value = deserializer(&TypeTarget::of::<T>(), data)?;
        match value.downcast::<T>() {
            Ok(v) => Ok(Some(*v)),
            Err(_) => Err(HttpException::IllegalArgument(format!(
                "the SSE deserializer gave another type than {}",
                std::any::type_name::<T>()
            ))),
        }
    }

    /// `event` with its data read as a `T` ([`deserialize`](Self::deserialize)).
    pub fn typed<T: Serializable + 'static>(
        &self,
        event: &ServerSentEvent,
    ) -> Result<TypedServerSentEvent<T>, HttpException> {
        Ok(TypedServerSentEvent {
            data: self.deserialize::<T>(event.data.as_deref())?,
            event: event.event.clone(),
            id: event.id.clone(),
            retry: event.retry,
            comments: event.comments.clone(),
        })
    }

    /// Whether it was closed.
    pub fn is_closed(&self) -> bool {
        self.session.lock().closed
    }

    /// Closed (Ktor's `cancel()`): the connection stopped, no more events, no reconnection; a read running ends
    /// with none.
    pub fn close(&self) {
        let (stream, response, reader) = {
            let mut s = self.session.lock();
            s.closed = true;
            (s.stream.take(), s.response.clone(), s.reader.take())
        };
        if let Some(mut stream) = stream {
            stream.end();
        }
        response.cancel_body();
        if let Some(reader) = reader {
            reader.wake();
        }
    }

    /// The failure the stream ended with that no reader was given (`SseIncoming::next` gives none), taken.
    pub(crate) fn take_unseen_failure(&self) -> Option<HttpException> {
        self.session.lock().unseen.take()
    }
}

impl fmt::Debug for ClientSSESession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = self.session.lock();
        write!(f, "ClientSSESession[{}, closed: {}]", s.response.request.url, s.closed)
    }
}

/// The stream taken out of its session while a read runs: put back as the read ends or is dropped.
struct Lease {
    session: Session,
    stream: Option<SseStream>,
}

impl Drop for Lease {
    fn drop(&mut self) {
        let mut s = self.session.lock();
        match self.stream.take() {
            Some(stream) if !s.closed => s.stream = Some(stream),
            Some(mut stream) => stream.end(),
            None => {}
        }
    }
}

/// A session's events as they come (Ktor's `incoming`, a `Flow<ServerSentEvent>`): [`next`](Self::next) in a
/// loop, or [`collect`](Self::collect). A clone is the same stream (one reader at a time).
#[derive(Clone)]
pub struct SseIncoming {
    session: Session,
}

impl SseIncoming {
    /// The next event, none at the stream's end (Kotlin's `for (event in incoming)`). A failure it ends with is
    /// kept for `client.sse` to fail with after its block; [`try_next`](Self::try_next) gives it.
    pub async fn next(&mut self) -> Option<ServerSentEvent> {
        match self.try_next().await {
            Ok(event) => event,
            Err(e) => {
                self.session.lock().unseen = Some(e);
                None
            }
        }
    }

    /// The next event, none at the stream's end, or why the stream failed: a connection dropped with no
    /// reconnection left (the last failure), an answer to a reconnection that isn't an event stream (Ktor's
    /// `SSEClientException`), a cancel.
    pub async fn try_next(&mut self) -> Result<Option<ServerSentEvent>, HttpException> {
        let stream = {
            let mut s = self.session.lock();
            if s.closed {
                return Ok(None);
            }
            s.stream.take()
        };
        let Some(stream) = stream else {
            return Err(HttpException::IllegalArgument("the SSE session's events are being read elsewhere".into()));
        };
        let mut lease = Lease { session: self.session.clone(), stream: Some(stream) };
        let stream = lease.stream.as_mut().expect("the leased stream");
        stream.next(&self.session).await
    }

    /// Each event given to `action` until the stream's end (Kotlin's `incoming.collect { event -> … }`); why it
    /// failed where it did.
    pub async fn collect(mut self, mut action: impl FnMut(ServerSentEvent)) -> Result<(), HttpException> {
        while let Some(event) = self.try_next().await? {
            action(event);
        }
        Ok(())
    }
}

impl fmt::Debug for SseIncoming {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SseIncoming")
    }
}
