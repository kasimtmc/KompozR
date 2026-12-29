//! The client's WebSockets: against `MockEngine`'s WebSocket server (no network) — messages both ways, the close
//! handshake from either side, a session dropped or cancelled, the converter of kompoz-json, the limits and the
//! exceptions as Ktor says them — and the platform's engine (the core's `ws_connect`) against a WebSocket server of
//! the test's own on 127.0.0.1: an echo with a subprotocol chosen, pings, the close handshake both ways, a refused
//! upgrade, a message over the limit, the client closed under a session; on Linux through libcurl's WebSocket API
//! (where it has one) and KompozR's framing over libcurl's raw connection.

use kompoz_http::prelude::*;
use kompoz_http::websocket::{MockWebSocketServer, WebSocketOptions};
use kompoz_http::{EngineCapabilities, HttpClientEngine, HttpRequestData, HttpResponseData, LocalBoxFuture};
use kompoz_json::Serializable;
use std::future::{Future, IntoFuture};
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake};
use std::time::{Duration, Instant};

fn main() {
    kompoz_test_runner::run(&[
        ("messages_both_ways_and_the_clients_close", messages_both_ways_and_the_clients_close),
        ("the_servers_close_ends_incoming", the_servers_close_ends_incoming),
        ("a_session_dropped_or_cancelled", a_session_dropped_or_cancelled),
        ("values_through_the_converter", values_through_the_converter),
        ("limits_and_exceptions_as_ktor_says_them", limits_and_exceptions_as_ktor_says_them),
        ("the_platform_engine_against_a_local_server", the_platform_engine_against_a_local_server),
    ]);
}

// ---- helpers ----------------------------------------------------------------------------------------------------

struct Unpark(std::thread::Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// `future` run to its end on this thread, outside any coroutine (an executor of the app's own).
fn block_on<T>(future: impl IntoFuture<Output = T>) -> T {
    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut cx = Context::from_waker(&waker);
    let mut future = pin!(future.into_future());
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return v;
        }
        assert!(Instant::now() < deadline, "a future that never ends");
        std::thread::park_timeout(Duration::from_millis(100));
    }
}

/// A client of `engine` with WebSockets.
fn client_of(engine: MockEngine) -> HttpClient {
    HttpClient::with_engine(engine, |c| c.install(WebSockets, |_| {}))
}

/// A server echoing each frame until the client closes; what it saw kept.
fn echo_server(seen: Arc<Mutex<Vec<Frame>>>) -> MockEngine {
    MockEngine::web_socket(move |_, server: MockWebSocketServer| {
        let seen = seen.clone();
        async move {
            while let Some(frame) = server.incoming.receive().await {
                seen.lock().unwrap().push(frame.clone());
                server.send(frame).await?;
            }
            let reason = server.close_reason().await;
            seen.lock().unwrap().push(Frame::Close(reason));
            Ok(())
        }
    })
}

// ---- MockEngine -------------------------------------------------------------------------------------------------

fn messages_both_ways_and_the_clients_close() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let engine = echo_server(seen.clone());
    let client = client_of(engine.clone());
    let (texts, reason) = block_on(client.web_socket_with(
        "wss://echo.example.com/chat?room=1",
        |r| {
            r.header(HttpHeaders::SecWebSocketProtocol, "chat");
        },
        |session| async move {
            session.send("hello").await?;
            session.send(Frame::Binary(vec![1, 2, 3])).await?;
            // (a ping is the connection's own: dropped)
            session.send(Frame::Ping(b"p".to_vec())).await?;
            let mut got = Vec::new();
            got.push(session.incoming.receive().await.unwrap());
            got.push(session.incoming.receive().await.unwrap());
            session.close(CloseReason::new(CloseReasonCodes::NORMAL, "bye")).await?;
            assert_eq!(session.incoming.receive().await, None);
            Ok((got, session.close_reason().await))
        },
    ))
    .unwrap();
    assert_eq!(texts, vec![Frame::Text("hello".into()), Frame::Binary(vec![1, 2, 3])]);
    assert_eq!(texts[0].read_text(), "hello");
    assert_eq!(reason, Some(CloseReason::new(CloseReasonCodes::NORMAL, "bye")));
    // (the server's end saw the same, and the client's close)
    let deadline = Instant::now() + Duration::from_secs(10);
    while seen.lock().unwrap().len() < 3 {
        assert!(Instant::now() < deadline, "the server never saw the close");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        *seen.lock().unwrap(),
        vec![
            Frame::Text("hello".into()),
            Frame::Binary(vec![1, 2, 3]),
            Frame::Close(Some(CloseReason::new(1000u16, "bye")))
        ]
    );
    // The upgrade went through the pipeline: a GET of the wss URL with the app's headers.
    let request = &engine.request_history()[0];
    assert_eq!(request.method, HttpMethod::Get);
    assert_eq!(request.url.to_string(), "wss://echo.example.com/chat?room=1");
    assert_eq!(request.header(HttpHeaders::SecWebSocketProtocol).as_deref(), Some("chat"));
    assert_eq!(engine.response_history()[0].status, HttpStatusCode::SwitchingProtocols);
    // `https://` is taken as `wss://`; `wss` forces it.
    block_on(client.web_socket("https://echo.example.com/a", |_| async { Ok(()) })).unwrap();
    assert_eq!(engine.request_history()[1].url.to_string(), "wss://echo.example.com/a");
    block_on(client.wss("ws://echo.example.com/b", |_| async { Ok(()) })).unwrap();
    assert_eq!(engine.request_history()[2].url.to_string(), "wss://echo.example.com/b");
    // `web_socket_session`: the session itself, closed by the app.
    let session = block_on(client.web_socket_session("wss://echo.example.com/feed").bearer_auth("t")).unwrap();
    assert_eq!(engine.request_history()[3].header(HttpHeaders::Authorization).as_deref(), Some("Bearer t"));
    block_on(async {
        session.send("x").await.unwrap();
        assert_eq!(session.incoming.receive().await, Some(Frame::Text("x".into())));
        session.close(CloseReason::new(CloseReasonCodes::GOING_AWAY, "")).await.unwrap();
        assert_eq!(session.close_reason().await, Some(CloseReason::new(CloseReasonCodes::GOING_AWAY, "")));
        // (sent once it closed: Kotlin's ClosedSendChannelException)
        let e = session.send("late").await.unwrap_err();
        assert!(matches!(e, HttpException::ClosedSendChannel), "{e:?}");
        assert_eq!(e.kotlin_class(), "ClosedSendChannelException");
    });
}

fn the_servers_close_ends_incoming() {
    let engine = MockEngine::web_socket(|request, server: MockWebSocketServer| async move {
        assert_eq!(request.url.encoded_path, "/feed");
        server.send("one").await?;
        server.send(vec![9u8, 9]).await?;
        server.close(CloseReason::new(CloseReasonCodes::TRY_AGAIN_LATER, "busy")).await?;
        assert_eq!(server.close_reason().await, Some(CloseReason::new(1013u16, "busy")));
        Ok(())
    });
    let client = client_of(engine);
    let (frames, reason) = block_on(client.ws("wss://h/feed", |session| async move {
        let mut frames = Vec::new();
        while let Some(f) = session.incoming.receive().await {
            frames.push(f);
        }
        Ok((frames, session.close_reason().await))
    }))
    .unwrap();
    assert_eq!(frames, vec![Frame::Text("one".into()), Frame::Binary(vec![9, 9])]);
    assert_eq!(reason, Some(CloseReason::new(CloseReasonCodes::TRY_AGAIN_LATER, "busy")));
    assert_eq!(format!("{:?}", reason.unwrap()), "CloseReason(reason=TRY_AGAIN_LATER, message=busy)");

    // A handler that ends closes normally; one that fails, with INTERNAL_ERROR and its text.
    let client = client_of(MockEngine::web_socket(|_, _| async { Ok(()) }));
    let reason = block_on(client.web_socket("wss://h/", |s| async move { Ok(s.close_reason().await) })).unwrap();
    assert_eq!(reason, Some(CloseReason::default()));
    let client = client_of(MockEngine::web_socket(|_, _| async { Err(HttpException::Io("broke".into())) }));
    let reason = block_on(client.web_socket("wss://h/", |s| async move { Ok(s.close_reason().await) })).unwrap();
    assert_eq!(reason, Some(CloseReason::new(CloseReasonCodes::INTERNAL_ERROR, "broke")));
}

fn a_session_dropped_or_cancelled() {
    let reasons = Arc::new(Mutex::new(Vec::new()));
    let r = reasons.clone();
    let engine = MockEngine::web_socket(move |_, server: MockWebSocketServer| {
        let r = r.clone();
        async move {
            while server.incoming.receive().await.is_some() {}
            let reason = server.close_reason().await;
            r.lock().unwrap().push(reason);
            Ok(())
        }
    });
    let client = client_of(engine);
    let wait_for = |n: usize| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while reasons.lock().unwrap().len() < n {
            assert!(Instant::now() < deadline, "the server never saw the end");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    // Dropped without a close: closed normally.
    let session = block_on(client.web_socket_session("wss://h/")).unwrap();
    let clone = session.clone();
    drop(session);
    assert!(!clone.is_closed(), "a clone keeps it open");
    drop(clone);
    wait_for(1);
    assert_eq!(reasons.lock().unwrap()[0], Some(CloseReason::default()));
    // Cancelled: given up at once, the server sees the connection lost.
    let session = block_on(client.web_socket_session("wss://h/")).unwrap();
    session.cancel();
    assert_eq!(block_on(session.close_reason()), None);
    assert_eq!(block_on(session.incoming.receive()), None);
    assert!(matches!(block_on(session.send("x")), Err(HttpException::ClosedSendChannel)));
    wait_for(2);
    assert_eq!(
        reasons.lock().unwrap()[1].as_ref().map(|r| r.known_reason()),
        Some(Some(CloseReasonCodes::CLOSED_ABNORMALLY))
    );
    // The client closed under a session: given up too.
    let session = block_on(client.web_socket_session("wss://h/")).unwrap();
    client.close();
    assert_eq!(block_on(session.close_reason()), None);
    wait_for(3);
}

#[derive(Serializable, Debug, Clone, PartialEq)]
struct Message {
    text: String,
    count: i32,
}

fn values_through_the_converter() {
    let engine = MockEngine::web_socket(|_, server: MockWebSocketServer| async move {
        let frame = server.incoming.receive().await.expect("a frame");
        assert_eq!(frame, Frame::Text(r#"{"text":"hi","count":2}"#.into()));
        server.send(r#"{"text":"back","count":3,"extra":true}"#).await?;
        server.send(vec![1u8]).await?;
        server.send("not json").await?;
        while server.incoming.receive().await.is_some() {}
        Ok(())
    });
    let client = HttpClient::with_engine(engine, |c| {
        c.install(WebSockets, |w| {
            w.content_converter = Some(Arc::new(KotlinxWebsocketSerializationConverter::new(Json::new(|j| {
                j.ignore_unknown_keys = true
            }))));
        })
    });
    block_on(client.web_socket("wss://h/", |session| async move {
        session.send_serialized(Message { text: "hi".into(), count: 2 }).await?;
        let back: Message = session.receive_deserialized().await?;
        assert_eq!(back, Message { text: "back".into(), count: 3 });
        // (a binary frame isn't JSON's)
        let e = session.receive_deserialized::<Message>().await.unwrap_err();
        assert!(matches!(&e, HttpException::WebsocketDeserialize(m, f) if m == "Unsupported format Json for BINARY" && **f == Frame::Binary(vec![1])), "{e:?}");
        assert_eq!(e.kotlin_class(), "WebsocketDeserializeException");
        let e = session.receive_deserialized::<Message>().await.unwrap_err();
        assert!(matches!(e, HttpException::Serialization(_)), "{e:?}");
        Ok(())
    }))
    .unwrap();
    // No converter: WebsocketConverterNotFoundException.
    let client = client_of(MockEngine::web_socket(|_, _| async { Ok(()) }));
    block_on(client.web_socket("wss://h/", |session| async move {
        let e = session.send_serialized(Message { text: "x".into(), count: 0 }).await.unwrap_err();
        assert_eq!(e.to_string(), "No converter was found for websocket");
        assert_eq!(e.kotlin_class(), "WebsocketConverterNotFoundException");
        // (closed and read to its end: Kotlin's ClosedReceiveChannelException)
        let _ = session.close_reason().await;
        Ok(())
    }))
    .unwrap();
}

/// An engine of the app's own, without WebSockets.
struct Plain;

impl HttpClientEngine for Plain {
    fn name(&self) -> String {
        "Plain".into()
    }
    fn capabilities(&self) -> EngineCapabilities {
        EngineCapabilities::default()
    }
    fn execute(&self, _: HttpRequestData) -> LocalBoxFuture<'static, Result<HttpResponseData, HttpException>> {
        Box::pin(async { Ok(respond_ok("")) })
    }
}

fn limits_and_exceptions_as_ktor_says_them() {
    // Without the plugin.
    let client = HttpClient::with_engine(MockEngine::web_socket(|_, _| async { Ok(()) }), |_| {});
    let e = block_on(client.web_socket("wss://h/", |_| async { Ok(()) })).unwrap_err();
    assert_eq!(e.kotlin_class(), "IllegalStateException");
    assert!(e.to_string().contains("install(WebSockets)"), "{e}");
    // HTTPS only unless asked: ws:// refused before the engine.
    let engine = MockEngine::web_socket(|_, _| async { Ok(()) });
    let client = client_of(engine.clone());
    let e = block_on(client.web_socket("ws://lan.local/", |_| async { Ok(()) })).unwrap_err();
    assert!(matches!(e, HttpException::InsecureUrl(_)), "{e:?}");
    assert!(engine.request_history().is_empty());
    let lan = HttpClient::with_engine(engine.clone(), |c| {
        c.allow_insecure_http = true;
        c.install(WebSockets, |_| {});
    });
    block_on(lan.web_socket("http://lan.local/", |_| async { Ok(()) })).unwrap();
    assert_eq!(engine.request_history()[0].url.to_string(), "ws://lan.local/");
    // A refused upgrade: Ktor's WebSocketException.
    let client = client_of(MockEngine::new(|_| async { Ok(respond_error(HttpStatusCode::Unauthorized, "")) }));
    let e = block_on(client.web_socket("wss://h/", |_| async { Ok(()) })).unwrap_err();
    assert_eq!(e.to_string(), "Handshake exception, expected status code 101 but was 401");
    assert_eq!(e.kotlin_class(), "WebSocketException");
    // An engine without WebSockets.
    let client = HttpClient::with_engine(Plain, |c| c.install(WebSockets, |_| {}));
    let e = block_on(client.web_socket("wss://h/", |_| async { Ok(()) })).unwrap_err();
    assert_eq!(e.to_string(), "Engine doesn't support WebSocketCapability");
    // A close code that can't be sent.
    let client = client_of(MockEngine::web_socket(|_, _| async { Ok(()) }));
    block_on(client.web_socket("wss://h/", |s| async move {
        let e = s.close(CloseReason::new(CloseReasonCodes::CLOSED_ABNORMALLY, "")).await.unwrap_err();
        assert_eq!(e.kotlin_class(), "IllegalArgumentException");
        Ok(())
    }))
    .unwrap();
    // A message over max_frame_size closes the session with TOO_BIG.
    let engine = MockEngine::web_socket(|_, server: MockWebSocketServer| async move {
        server.send(vec![0u8; 11]).await?;
        while server.incoming.receive().await.is_some() {}
        Ok(())
    });
    let client = HttpClient::with_engine(engine, |c| {
        c.install(WebSockets, |w| {
            w.max_frame_size = 10;
            w.ping_interval_millis = Some(5_000);
        })
    });
    block_on(client.web_socket("wss://h/", |s| async move {
        assert_eq!(s.max_frame_size(), 10);
        assert_eq!(s.ping_interval_millis(), Some(5_000));
        assert_eq!(s.timeout_millis(), 15_000);
        assert_eq!(s.incoming.receive().await, None);
        assert_eq!(s.close_reason().await.and_then(|r| r.known_reason()), Some(CloseReasonCodes::TOO_BIG));
        Ok(())
    }))
    .unwrap();
    assert_eq!(WebSocketOptions::default().pong_timeout, Duration::from_secs(15));
}

// ---- the platform's engine ----------------------------------------------------------------------------------------

/// The test's WebSocket server on 127.0.0.1, a thread per connection, what each does chosen by its path; the
/// client's frames of each connection kept (opcode, payload).
#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
mod server {
    use kompoz_platform_sys::websocket::frame::{self, Decoder, Opcode, Role};
    use kompoz_platform_sys::websocket::handshake;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::Duration;

    /// A connection's request head and the client's frames (opcode, payload); `ended` once its thread is done.
    #[derive(Clone)]
    pub struct Connection {
        pub head: String,
        pub frames: Vec<(Opcode, Vec<u8>)>,
        ended: bool,
    }

    /// Every connection's record, and when one changed.
    #[derive(Default)]
    pub struct Recorded {
        connections: Mutex<Vec<Connection>>,
        changed: Condvar,
    }

    pub type Seen = Arc<Recorded>;

    impl Recorded {
        /// The connection whose request line starts `request`, once the server is done with it (a client's session
        /// may end before the server has read its close: macOS's ends at its close frame, without the answer).
        pub fn ended(&self, request: &str) -> Connection {
            let connections = self.connections.lock().unwrap();
            let (connections, _) = self
                .changed
                .wait_timeout_while(connections, Duration::from_secs(10), |c| {
                    !c.iter().any(|c| c.head.starts_with(request) && c.ended)
                })
                .unwrap();
            let found = connections.iter().find(|c| c.head.starts_with(request) && c.ended).cloned();
            found.unwrap_or_else(|| panic!("the server never ended `{request}`"))
        }

        fn change(&self, index: usize, change: impl FnOnce(&mut Connection)) {
            change(&mut self.connections.lock().unwrap()[index]);
            self.changed.notify_all();
        }
    }

    /// Marks its connection ended however `serve` returns.
    struct Ends(Seen, usize);

    impl Drop for Ends {
        fn drop(&mut self) {
            self.0.change(self.1, |c| c.ended = true);
        }
    }

    pub fn start() -> (u16, Seen) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen: Seen = Arc::default();
        let s = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let s = s.clone();
                std::thread::spawn(move || serve(stream, s));
            }
        });
        (port, seen)
    }

    fn serve(mut stream: TcpStream, seen: Seen) {
        let mut head = Vec::new();
        let mut b = [0u8; 1];
        while handshake::head_end(&head).is_none() {
            if stream.read(&mut b).unwrap_or(0) == 0 {
                return;
            }
            head.push(b[0]);
        }
        let head = String::from_utf8_lossy(&head).into_owned();
        let path = head.split(' ').nth(1).unwrap_or("/").to_string();
        if path == "/refused" {
            let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return;
        }
        let index = {
            let mut c = seen.connections.lock().unwrap();
            c.push(Connection { head: head.clone(), frames: Vec::new(), ended: false });
            c.len() - 1
        };
        let _ends = Ends(seen.clone(), index);
        let answer = handshake::server_answer(&head, &["chat"]).expect("an upgrade request");
        stream.write_all(answer.as_bytes()).unwrap();
        let mut decoder = Decoder::new(Role::Server, usize::MAX);
        let send = |stream: &mut TcpStream, opcode: Opcode, payload: &[u8]| {
            let _ = stream.write_all(&frame::encode(true, opcode, payload, None));
        };
        if path == "/goodbye" {
            send(&mut stream, Opcode::Text, b"bye now");
            send(&mut stream, Opcode::Close, &frame::close_payload(Some(4001), "done"));
        }
        if path == "/big" {
            send(&mut stream, Opcode::Binary, &[7u8; 100]);
        }
        let mut part = [0u8; 16384];
        loop {
            let f = loop {
                match decoder.next_frame() {
                    Ok(Some(f)) => break Some(f),
                    Ok(None) => {}
                    Err(e) => panic!("the client sent a broken frame: {e}"),
                }
                match stream.read(&mut part) {
                    Ok(0) | Err(_) => break None,
                    Ok(n) => decoder.push(&part[..n]),
                }
            };
            let Some(f) = f else { return };
            seen.change(index, |c| c.frames.push((f.opcode, f.payload.clone())));
            match f.opcode {
                Opcode::Close => {
                    if path != "/goodbye" {
                        send(&mut stream, Opcode::Close, &f.payload);
                    }
                    return;
                }
                Opcode::Ping => send(&mut stream, Opcode::Pong, &f.payload),
                Opcode::Text | Opcode::Binary if path == "/echo" => send(&mut stream, f.opcode, &f.payload),
                _ => {}
            }
        }
    }
}

#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
fn the_platform_engine_against_a_local_server() {
    #[cfg(target_os = "linux")]
    {
        use kompoz_platform_sys::linux::curl;
        if let Err(why) = curl::load() {
            assert!(
                std::env::var("KOMPOZ_CURL_REQUIRED").as_deref() != Ok("1"),
                "KOMPOZ_CURL_REQUIRED=1 but libcurl can't be loaded: {why}"
            );
            println!("skipped: libcurl can't be loaded ({why})");
            return;
        }
        if curl::has_websocket_api() {
            platform_cases("libcurl's WebSocket API");
        } else {
            println!("this libcurl has no WebSocket API: only its raw connection is tried");
        }
        curl::set_websocket_api(false);
        platform_cases("KompozR's framing over libcurl's connection");
        curl::set_websocket_api(true);
    }
    #[cfg(not(target_os = "linux"))]
    platform_cases("the platform's WebSocket");
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn the_platform_engine_against_a_local_server() {}

#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
fn platform_cases(through: &str) {
    use kompoz_http::plugins::timeout::HttpTimeout;
    use kompoz_platform_sys::websocket::frame::Opcode;
    println!("through {through}");
    let (port, seen) = server::start();
    let url = |path: &str| format!("ws://127.0.0.1:{port}{path}");
    let client = HttpClient::new(|c| {
        c.allow_insecure_http = true;
        c.install(HttpTimeout, |t| t.connect_timeout_millis = Some(10_000));
        c.install(WebSockets, |w| {
            w.ping_interval_millis = Some(200);
            w.max_frame_size = 50;
        });
    });
    // An echo with a subprotocol chosen, pings sent and answered while it waits, the client's close answered.
    let reason = block_on(client.web_socket_with(
        url("/echo"),
        |r| {
            r.header(HttpHeaders::SecWebSocketProtocol, "chat, superchat");
        },
        |session| async move {
            assert_eq!(session.protocol().as_deref(), Some("chat"));
            assert_eq!(session.call().status, HttpStatusCode::SwitchingProtocols);
            session.send("merhaba").await?;
            assert_eq!(session.incoming.receive().await, Some(Frame::Text("merhaba".into())));
            session.send(vec![0u8, 255]).await?;
            assert_eq!(session.incoming.receive().await, Some(Frame::Binary(vec![0, 255])));
            // (a ping of the connection's goes while nothing comes)
            std::thread::sleep(Duration::from_millis(500));
            session.send("again").await?;
            assert_eq!(session.incoming.receive().await, Some(Frame::Text("again".into())));
            session.close(CloseReason::new(CloseReasonCodes::NORMAL, "bye")).await?;
            assert_eq!(session.incoming.receive().await, None);
            Ok(session.close_reason().await)
        },
    ))
    .unwrap();
    assert_eq!(reason, Some(CloseReason::new(CloseReasonCodes::NORMAL, "bye")));
    let echo = seen.ended("GET /echo ");
    assert!(echo.head.contains("Sec-WebSocket-Protocol: chat, superchat\r\n"), "{}", echo.head);
    // (WinHTTP has no ping of the app's: its own keep-alive comes every 15 s at the most often)
    if !cfg!(windows) {
        assert!(echo.frames.iter().any(|(o, _)| *o == Opcode::Ping), "no ping was sent: {:?}", echo.frames);
    }
    assert_eq!(
        echo.frames.last().map(|(o, p)| (*o, p.clone())),
        Some((Opcode::Close, vec![0x03, 0xE8, b'b', b'y', b'e']))
    );
    // The server's close: incoming ends, its reason given, the close answered.
    let (frames, reason) = block_on(client.web_socket(url("/goodbye"), |session| async move {
        let mut frames = Vec::new();
        while let Some(f) = session.incoming.receive().await {
            frames.push(f);
        }
        Ok((frames, session.close_reason().await))
    }))
    .unwrap();
    assert_eq!(frames, vec![Frame::Text("bye now".into())]);
    assert_eq!(reason, Some(CloseReason::new(4001u16, "done")));
    // A message over max_frame_size: TOO_BIG.
    let reason = block_on(client.web_socket(url("/big"), |s| async move { Ok(s.close_reason().await) })).unwrap();
    assert_eq!(reason.and_then(|r| r.known_reason()), Some(CloseReasonCodes::TOO_BIG));
    // A refused upgrade.
    let e = block_on(client.web_socket(url("/refused"), |_| async { Ok(()) })).unwrap_err();
    assert!(matches!(&e, HttpException::WebSocket(m) if m.contains("101") && m.contains("403")), "{e:?}");
    // HTTPS only unless asked.
    let strict = HttpClient::new(|c| c.install(WebSockets, |_| {}));
    let e = block_on(strict.web_socket(url("/echo"), |_| async { Ok(()) })).unwrap_err();
    assert!(matches!(e, HttpException::InsecureUrl(_)), "{e:?}");
    // The client closed under an open session: given up.
    let session = block_on(client.web_socket_session(url("/echo"))).unwrap();
    client.close();
    assert_eq!(block_on(session.close_reason()), None);
    assert_eq!(block_on(session.incoming.receive()), None);
}
