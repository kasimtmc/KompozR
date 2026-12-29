//! What an engine's WebSocket is to its session (Ktor's engine-side `WebSocketSession`): the frames it received
//! ([`EngineWebSocket::incoming`]), the frames to send ([`EngineWebSocket::outgoing`]), why it closed
//! ([`CloseReasonCell`]) and how it is given up. The engine moves the frames between these and its connection —
//! the platform's (`ws_connect` of the core, on threads of its own), the browser's `WebSocket`, `MockEngine`'s
//! test server — and keeps the pings and the close handshake.

use super::frame::{CloseReason, Frame};
use kompoz_coroutines::Channel;
use std::fmt;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};
use std::time::Duration;

/// How many frames wait in a session's channels (Ktor's `DefaultWebSocketSession`'s, 8): a connection's receiving
/// waits while the app is behind.
pub const FRAME_CHANNEL_CAPACITY: usize = 8;

/// What the client asks of an engine's WebSocket (the `WebSockets` plugin's config).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebSocketOptions {
    /// The largest message taken: a larger one closes the connection with 1009 (Ktor's `maxFrameSize`).
    pub max_frame_size: u64,
    /// A ping this often (none: none; Ktor's `pingIntervalMillis`).
    pub ping_interval: Option<Duration>,
    /// How long a ping's pong is waited for before the connection fails (Ktor's `timeoutMillis`, 15 seconds).
    pub pong_timeout: Duration,
}

impl Default for WebSocketOptions {
    fn default() -> WebSocketOptions {
        WebSocketOptions {
            max_frame_size: i32::MAX as u64,
            ping_interval: None,
            pong_timeout: Duration::from_millis(super::TIMEOUT_MILLIS),
        }
    }
}

/// Why a WebSocket closed, once it did (Ktor's `closeReason: Deferred<CloseReason?>`): completed once, by the
/// first who knows (the peer's close, a failure, being given up); awaited from any thread.
#[derive(Clone, Default)]
pub struct CloseReasonCell {
    inner: Arc<Mutex<CellState>>,
}

#[derive(Default)]
struct CellState {
    value: Option<Option<CloseReason>>,
    wakers: Vec<Waker>,
}

impl CloseReasonCell {
    pub fn new() -> CloseReasonCell {
        CloseReasonCell::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, CellState> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Completed with `reason` (none: the connection was given up, or the peer's close had no code); whether this
    /// was the first.
    pub fn complete(&self, reason: Option<CloseReason>) -> bool {
        let wakers = {
            let mut s = self.lock();
            if s.value.is_some() {
                return false;
            }
            s.value = Some(reason);
            std::mem::take(&mut s.wakers)
        };
        for w in wakers {
            w.wake();
        }
        true
    }

    /// Whether it was completed.
    pub fn is_completed(&self) -> bool {
        self.lock().value.is_some()
    }

    /// The reason if it was completed (Ktor's `getCompleted()`).
    pub fn get(&self) -> Option<Option<CloseReason>> {
        self.lock().value.clone()
    }

    /// The reason, once it is completed (Ktor's `closeReason.await()`).
    pub fn wait(&self) -> impl Future<Output = Option<CloseReason>> + Send + 'static {
        let cell = self.clone();
        std::future::poll_fn(move |cx| {
            let mut s = cell.lock();
            match &s.value {
                Some(v) => Poll::Ready(v.clone()),
                None => {
                    if !s.wakers.iter().any(|w| w.will_wake(cx.waker())) {
                        s.wakers.push(cx.waker().clone());
                    }
                    Poll::Pending
                }
            }
        })
    }
}

impl fmt::Debug for CloseReasonCell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.get() {
            Some(r) => write!(f, "CloseReasonCell({r:?})"),
            None => f.write_str("CloseReasonCell(open)"),
        }
    }
}

/// An engine's open WebSocket, as its session is given it: the received frames (texts and binaries; closed after
/// the last), the frames to send (a close starts the close handshake; pings and pongs are the connection's own),
/// why it closed, and how it is given up at once.
///
/// An engine of the app's own makes one with [`EngineWebSocket::new`], moves the frames, and calls
/// [`finish`](Self::finish) as the connection ends.
#[derive(Clone)]
pub struct EngineWebSocket {
    /// What the connection received (the engine sends into it, waiting while it is full).
    pub incoming: Channel<Frame>,
    /// What the session sends (the engine receives from it).
    pub outgoing: Channel<Frame>,
    /// Why it closed.
    pub close_reason: CloseReasonCell,
    abort: Arc<dyn Fn() + Send + Sync>,
}

impl EngineWebSocket {
    /// A WebSocket whose connection `abort` gives up at once (no close frame).
    pub fn new(abort: impl Fn() + Send + Sync + 'static) -> EngineWebSocket {
        EngineWebSocket {
            incoming: Channel::new(FRAME_CHANNEL_CAPACITY, kompoz_coroutines::BufferOverflow::Suspend),
            outgoing: Channel::new(FRAME_CHANNEL_CAPACITY, kompoz_coroutines::BufferOverflow::Suspend),
            close_reason: CloseReasonCell::new(),
            abort: Arc::new(abort),
        }
    }

    /// The same, its incoming channel unbounded (the browser's `WebSocket`, which can't be made to wait).
    pub fn unbounded(abort: impl Fn() + Send + Sync + 'static) -> EngineWebSocket {
        EngineWebSocket { incoming: Channel::unlimited(), ..EngineWebSocket::new(abort) }
    }

    /// The connection ended for `reason`: the reason completed (where it wasn't), what was received still read and
    /// then the end, nothing more sent.
    pub fn finish(&self, reason: Option<CloseReason>) {
        self.close_reason.complete(reason);
        self.incoming.close();
        self.outgoing.cancel();
    }

    /// Given up at once: the connection's own abort, then [`finish`](Self::finish) without a reason.
    pub fn abort(&self) {
        (self.abort)();
        self.finish(None);
    }
}

impl fmt::Debug for EngineWebSocket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EngineWebSocket").field("close_reason", &self.close_reason).finish()
    }
}

/// `future` run to its end on this thread, parked while it waits (a connection's worker: a channel's send or
/// receive).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn block_on<T>(future: impl Future<Output = T>) -> T {
    use std::task::{Context, Wake};

    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut cx = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park();
    }
}

/// `futures` run on this thread until each has ended (`MockEngine`'s server and its relays).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn block_on_all(mut futures: Vec<std::pin::Pin<Box<dyn Future<Output = ()>>>>) {
    block_on(std::future::poll_fn(move |cx| {
        futures.retain_mut(|f| f.as_mut().poll(cx).is_pending());
        if futures.is_empty() { Poll::Ready(()) } else { Poll::Pending }
    }))
}
