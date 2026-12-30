//! [`ws_connect`](crate::websocket::ws_connect) on Android: KompozWebSocket (a Kotlin class of this crate's Gradle
//! module, `:kompoz-net`) opens the connection — the system's proxy for the URL (`ProxySelector`: an HTTP proxy's
//! `CONNECT` tunnel, or SOCKS), TLS by the system's `SSLSocket` (the app's network security config's trust, the host's
//! name checked, SNI, ALPN's `http/1.1`), a cleartext `ws://` only where that config permits it — and KompozR's own
//! framing ([`framed`](crate::websocket::framed)) runs over it: the upgrade, the frames, the pings and the close are
//! this side's, as on libcurl's raw connection. Neither `HttpEngine` nor HttpURLConnection has a WebSocket.
//!
//! The connection is a handle: its open is waited for a second at a time (cancel and the connect's deadline asked
//! between), its bytes read by a thread of its own on the Kotlin side and taken here with a wait, written whole;
//! closing the handle ends a read or write waiting on it at once.

use crate::http::url::Url;
use crate::websocket::framed::{self, Framed, Stream};
use crate::websocket::{ConnectClock, WsClientKind, WsConnection, WsError, WsRequest};
use kompoz_platform_sys::android::jni::{Env, Global, MethodId, jvalue};
use kompoz_platform_sys::android::thread_env;
use std::io;
use std::sync::OnceLock;
use std::time::Duration;

/// KompozWebSocket's class and its static methods.
struct Socket {
    class: Global,
    open: MethodId,
    opened: MethodId,
    read: MethodId,
    write: MethodId,
    close: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads");
// this one is the process's for good (never dropped: a static), so no thread deletes it while another uses it.
#[allow(unsafe_code)]
unsafe impl Send for Socket {}
// SAFETY: as above; its method ids are plain identifiers.
#[allow(unsafe_code)]
unsafe impl Sync for Socket {}

static SOCKET: OnceLock<Socket> = OnceLock::new();

/// KompozWebSocket's methods found (this library's JNI hook in the platform's `JNI_OnLoad`, on the UI thread: a worker
/// thread's class loader can't see the app's classes): whether they are there (logged if not: no WebSockets).
pub fn load(env: &Env<'_>) -> bool {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/net/websocket/KompozWebSocket")?;
        let m = |name: &std::ffi::CStr, signature: &std::ffi::CStr| env.static_method(&class, name, signature);
        Some(Socket {
            open: m(c"open", c"(Ljava/lang/String;IZI)J")?,
            opened: m(c"opened", c"(JI)[B")?,
            read: m(c"read", c"(JII)[B")?,
            write: m(c"write", c"(J[B)Z")?,
            close: m(c"close", c"(J)V")?,
            class: env.new_global(class.object())?,
        })
    })();
    let Some(socket) = found else {
        kompoz_platform_sys::android::log_error("kompoz: KompozWebSocket's methods aren't there: no WebSockets");
        return false;
    };
    let _ = SOCKET.set(socket);
    true
}

/// What KompozWebSocket's `opened` and `read` tell: a status byte, then data or what failed (UTF-8).
fn status_of(bytes: &[u8]) -> (u8, &[u8]) {
    match bytes.split_first() {
        Some((status, rest)) => (*status, rest),
        None => (u8::MAX, &[]),
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// What an open's failure means: 1 connect, 2 its timeout, 3 cleartext not permitted (by the app's network security
/// config: `url`), 4 TLS, else other.
fn open_failure(status: u8, what: String, url: &Url) -> WsError {
    match status {
        1 => WsError::Connect(what),
        2 => WsError::ConnectTimeout,
        3 => WsError::Insecure(url.to_string()),
        4 => WsError::Connect(format!("TLS: {what}")),
        _ => WsError::Other(what),
    }
}

/// A KompozWebSocket connection (closed when it goes).
struct AndroidStream(i64);

impl AndroidStream {
    fn close(&self) {
        if let (Some(socket), Some(env)) = (SOCKET.get(), thread_env()) {
            env.call_static_void(socket.class.object(), socket.close, &[self.0.into()]);
        }
    }
}

impl Drop for AndroidStream {
    fn drop(&mut self) {
        self.close();
    }
}

fn gone() -> io::Error {
    io::Error::new(io::ErrorKind::NotConnected, "KompozWebSocket's connection went")
}

impl Stream for AndroidStream {
    fn read(&self, buffer: &mut [u8], wait: Duration) -> io::Result<Option<usize>> {
        let socket = SOCKET.get().ok_or_else(gone)?;
        let env = thread_env().ok_or_else(gone)?;
        let max = i32::try_from(buffer.len()).unwrap_or(i32::MAX);
        let ms = i32::try_from(wait.as_millis()).unwrap_or(i32::MAX);
        let args = [self.0.into(), max.into(), ms.into()];
        let got = env.call_static_object(socket.class.object(), socket.read, &args).ok_or_else(gone)?;
        let bytes = env.bytes(got.object()).ok_or_else(gone)?;
        match status_of(&bytes) {
            (0, data) => {
                let n = data.len().min(buffer.len());
                buffer[..n].copy_from_slice(&data[..n]);
                Ok(Some(n))
            }
            (1, _) => Ok(Some(0)),
            (2, _) => Ok(None),
            (_, what) => Err(io::Error::other(text(what))),
        }
    }

    fn write_all(&self, bytes: &[u8]) -> io::Result<()> {
        let socket = SOCKET.get().ok_or_else(gone)?;
        let env = thread_env().ok_or_else(gone)?;
        let array = env.new_bytes(bytes).ok_or_else(gone)?;
        let args = [self.0.into(), jvalue::from(array.object())];
        if env.call_static_boolean(socket.class.object(), socket.write, &args) {
            Ok(())
        } else {
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "the connection failed while writing"))
        }
    }

    fn shutdown(&self) {
        self.close();
    }
}

/// `request` over a KompozWebSocket connection and KompozR's framing.
pub(crate) fn connect(
    request: &WsRequest<'_>,
    url: &Url,
    cancelled: &dyn Fn() -> bool,
) -> Result<WsConnection, WsError> {
    let none = || {
        WsError::NoClient(
            "KompozWebSocket isn't there (kompoz-net-websocket's Gradle module, :kompoz-net-websocket)".into(),
        )
    };
    let socket = SOCKET.get().ok_or_else(none)?;
    let env = thread_env().ok_or_else(none)?;
    let clock = ConnectClock::of(request);
    let tls = url.scheme == "wss";
    let host = url.host.trim_start_matches('[').trim_end_matches(']');
    let connect_ms = request.connect_timeout.map_or(0, |t| i32::try_from(t.as_millis().max(1)).unwrap_or(i32::MAX));
    let jhost = env.new_string(host).ok_or_else(none)?;
    let args = [jvalue::from(jhost.object()), i32::from(url.port_or_default()).into(), tls.into(), connect_ms.into()];
    let handle = env
        .call_static_long(socket.class.object(), socket.open, &args)
        .ok_or_else(|| WsError::Other("KompozWebSocket.open threw".into()))?;
    let stream = AndroidStream(handle);
    loop {
        clock.check(cancelled)?;
        let ms = i32::try_from(clock.tick().as_millis()).unwrap_or(i32::MAX);
        let Some(told) = env.call_static_object(socket.class.object(), socket.opened, &[handle.into(), ms.into()])
        else {
            continue;
        };
        let bytes = env.bytes(told.object()).ok_or_else(|| WsError::Other("KompozWebSocket's open went".into()))?;
        match status_of(&bytes) {
            (0, _) => break,
            (status, what) => return Err(open_failure(status, text(what), url)),
        }
    }
    let (head, protocol, first) = framed::upgrade(&stream, url, request.headers, clock, cancelled)?;
    let transport = Framed::new(stream, request, &first);
    Ok(WsConnection::new(Box::new(transport), head, protocol, WsClientKind::AndroidSocket))
}
