//! The core's WebSockets (`ws_connect`) through the platform's own client against a WebSocket server of the test's
//! own on 127.0.0.1 (KompozR's framing in the server's role; no TLS: the requests opt in to `ws://`): messages both
//! ways (a subprotocol chosen, large and empty ones, fragments with a ping between), the close handshake from either
//! side, pings sent and a missing pong, a server breaking the protocol, a message over the limit, a refused upgrade,
//! a connection dropped, cancel while connecting and abort while receiving. On Linux every case runs twice: through
//! libcurl's WebSocket API (where this libcurl has it) and through KompozR's framing over libcurl's raw connection
//! (forced). Skipped on Linux where libcurl can't be loaded, unless `KOMPOZ_CURL_REQUIRED=1`.

#![cfg(any(target_os = "linux", windows, target_os = "macos"))]

use kompoz_platform_sys::websocket::frame::{self, Decoder, Opcode, Role, codes};
use kompoz_platform_sys::websocket::{
    WsClientKind, WsClose, WsConnection, WsError, WsEvent, WsMessage, WsRequest, handshake, ws_connect,
};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// What a connection's server saw: its request's head, the client's frames (opcode and payload).
#[derive(Clone, Debug, Default)]
struct Seen {
    head: String,
    frames: Vec<(Opcode, Vec<u8>)>,
    /// The server done with the connection.
    ended: bool,
}

impl Seen {
    fn closes(&self) -> Vec<Vec<u8>> {
        self.frames.iter().filter(|(o, _)| *o == Opcode::Close).map(|(_, p)| p.clone()).collect()
    }
}

/// Every connection's record, and when one changed.
#[derive(Default)]
struct Recorded {
    seen: Mutex<Vec<Seen>>,
    changed: Condvar,
}

type Records = Arc<Recorded>;

impl Recorded {
    fn change(&self, index: usize, change: impl FnOnce(&mut Seen)) {
        change(&mut self.seen.lock().unwrap()[index]);
        self.changed.notify_all();
    }
}

/// Marks its connection ended however `serve` returns.
struct Ends(Records, usize);

impl Drop for Ends {
    fn drop(&mut self) {
        self.0.change(self.1, |s| s.ended = true);
    }
}

/// The server's end of a connection.
struct Peer {
    stream: TcpStream,
    decoder: Decoder,
    seen: Records,
    index: usize,
}

impl Peer {
    /// The client's next frame (recorded), none once the connection ends.
    fn frame(&mut self) -> Option<frame::Frame> {
        let mut part = [0u8; 16384];
        loop {
            match self.decoder.next_frame() {
                Ok(Some(f)) => {
                    self.seen.change(self.index, |s| s.frames.push((f.opcode, f.payload.clone())));
                    return Some(f);
                }
                Ok(None) => {}
                Err(e) => panic!("the client sent a broken frame: {e}"),
            }
            match self.stream.read(&mut part) {
                Ok(0) | Err(_) => return None,
                Ok(n) => self.decoder.push(&part[..n]),
            }
        }
    }

    fn send(&mut self, fin: bool, opcode: Opcode, payload: &[u8]) {
        let _ = self.stream.write_all(&frame::encode(fin, opcode, payload, None));
    }

    /// Frames until the client's close, which is answered with its payload.
    fn until_close(&mut self, echo: bool) {
        while let Some(f) = self.frame() {
            match f.opcode {
                Opcode::Close => {
                    self.send(true, Opcode::Close, &f.payload);
                    return;
                }
                Opcode::Ping => self.send(true, Opcode::Pong, &f.payload),
                Opcode::Text | Opcode::Binary if echo => self.send(true, f.opcode, &f.payload),
                _ => {}
            }
        }
    }
}

/// The test's server: a thread per connection, what each does chosen by its path.
struct Server {
    port: u16,
    seen: Records,
    stop: Arc<AtomicBool>,
}

impl Server {
    fn start() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen: Records = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (s, st) = (seen.clone(), stop.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if st.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                let (s, st) = (s.clone(), st.clone());
                std::thread::spawn(move || serve(stream, s, &st));
            }
        });
        Server { port, seen, stop }
    }

    fn url(&self, path: &str) -> String {
        format!("ws://127.0.0.1:{}{path}", self.port)
    }

    /// What the last connection to `path` saw, once the server is done with it (the client's end of a connection
    /// may come before the server has read all it sent: macOS's close ends the task at its close frame).
    fn ended(&self, path: &str) -> Seen {
        let target = format!("GET {path} ");
        let last = |s: &Vec<Seen>| s.iter().rev().find(|s| s.head.starts_with(&target)).cloned();
        let seen = self.seen.seen.lock().unwrap();
        let (seen, _) = self
            .seen
            .changed
            .wait_timeout_while(seen, Duration::from_secs(10), |s| !last(s).is_some_and(|s| s.ended))
            .unwrap();
        last(&seen).filter(|s| s.ended).unwrap_or_else(|| panic!("the server never ended {path}"))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

fn serve(mut stream: TcpStream, seen: Records, stop: &AtomicBool) {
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
    let index = {
        let mut s = seen.seen.lock().unwrap();
        s.push(Seen { head: head.clone(), ..Seen::default() });
        s.len() - 1
    };
    let _ends = Ends(seen.clone(), index);
    match path.as_str() {
        "/reject" => {
            let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return;
        }
        "/silent" => {
            // (never answers: the client gives up)
            while !stop.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(50));
                if stream.read(&mut b).unwrap_or(0) == 0 {
                    return;
                }
            }
            return;
        }
        _ => {}
    }
    let Some(answer) = handshake::server_answer(&head, &["chat"]) else { return };
    if stream.write_all(answer.as_bytes()).is_err() {
        return;
    }
    let mut peer = Peer { stream, decoder: Decoder::new(Role::Server, usize::MAX), seen, index };
    match path.as_str() {
        "/echo" => peer.until_close(true),
        "/server-closes" | "/server-closes-ping-first" => {
            // A fragmented text with a ping between its fragments (or an empty one before them: Wine's WinHTTP
            // fails a ping among fragments, or one with a payload), then the server's close.
            let between = path == "/server-closes";
            if !between {
                peer.send(true, Opcode::Ping, b"");
            }
            peer.send(false, Opcode::Text, b"frag");
            if between {
                peer.send(true, Opcode::Ping, b"between");
            }
            peer.send(false, Opcode::Continuation, b"men");
            peer.send(true, Opcode::Continuation, b"ted");
            peer.send(true, Opcode::Close, &frame::close_payload(Some(4001), "bye"));
            // (the client's answer, and the end)
            while peer.frame().is_some() {}
        }
        "/bad-utf8" => {
            peer.send(true, Opcode::Text, &[0xce, 0xba, 0xff]);
            while peer.frame().is_some() {}
        }
        "/big" => {
            peer.send(true, Opcode::Binary, &[7; 2000]);
            while peer.frame().is_some() {}
        }
        "/one-pong" => {
            let mut answered = false;
            while let Some(f) = peer.frame() {
                if f.opcode == Opcode::Ping && !answered {
                    answered = true;
                    peer.send(true, Opcode::Pong, &f.payload);
                }
            }
        }
        "/drop" => {
            peer.send(true, Opcode::Text, b"one");
            std::thread::sleep(Duration::from_millis(100));
            let _ = peer.stream.shutdown(Shutdown::Both);
        }
        "/quiet" => peer.until_close(false),
        _ => {}
    }
}

/// (Proxies of the environment aren't the test's.)
fn no_proxy() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        for name in ["http_proxy", "HTTP_PROXY", "https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"] {
            // SAFETY: no other thread reads the environment yet (the one test calls this first).
            unsafe { std::env::remove_var(name) };
        }
    });
}

fn plain(url: &str) -> WsRequest<'_> {
    let mut r = WsRequest::new(url);
    r.https_only = false;
    r.connect_timeout = Some(Duration::from_secs(10));
    r
}

fn open(request: WsRequest<'_>) -> WsConnection {
    ws_connect(request, &|| false).unwrap_or_else(|e| panic!("connect: {e}"))
}

fn messages_both_ways_and_the_clients_close(server: &Server, client: WsClientKind) {
    let headers = vec![
        ("Sec-WebSocket-Protocol".to_string(), "other, chat".to_string()),
        ("Authorization".to_string(), "Bearer t".to_string()),
    ];
    let url = server.url("/echo");
    let mut r = plain(&url);
    r.headers = &headers;
    let ws = open(r);
    assert_eq!(ws.client(), client);
    assert_eq!(ws.protocol(), Some("chat"));
    assert_eq!(ws.head().status, 101);
    let big: Vec<u8> = (0..1_048_576u32).map(|i| (i % 251) as u8).collect();
    for m in [
        WsMessage::Text("hello".into()),
        WsMessage::Binary(Vec::new()),
        WsMessage::Binary(big),
        WsMessage::Text("é€😀".repeat(1000)),
        WsMessage::Text(String::new()),
    ] {
        ws.send(&m).unwrap();
        assert_eq!(ws.receive().unwrap(), WsEvent::Message(m));
    }
    ws.close(1000, "done").unwrap();
    assert_eq!(ws.send(&WsMessage::Text("late".into())), Err(WsError::Closed));
    assert_eq!(ws.receive().unwrap(), WsEvent::Closed(WsClose { code: Some(1000), reason: "done".into() }));
    assert_eq!(ws.receive(), Err(WsError::Closed));
    drop(ws);
    let seen = server.ended("/echo");
    assert!(seen.head.contains("Authorization: Bearer t\r\n"), "{}", seen.head);
    // (no extension offered — but NSURLSessionWebSocketTask offers its own permessage-deflate, which it runs itself
    // where a server takes it; this one doesn't)
    if !cfg!(target_os = "macos") {
        assert!(!seen.head.to_ascii_lowercase().contains("permessage-deflate"), "{}", seen.head);
    }
    assert_eq!(seen.closes(), vec![frame::close_payload(Some(1000), "done")]);
    // (a close code that can't be sent is refused)
    let url = server.url("/quiet");
    let ws = open(plain(&url));
    assert!(matches!(ws.close(1005, ""), Err(WsError::Other(_))));
    assert!(matches!(ws.close(1000, &"x".repeat(124)), Err(WsError::Other(_))));
    ws.close(4000, "").unwrap();
    assert_eq!(ws.receive().unwrap(), WsEvent::Closed(WsClose { code: Some(4000), reason: String::new() }));
}

/// Whether this runs under Wine.
fn wine() -> bool {
    #[cfg(windows)]
    return kompoz_platform_sys::windows::sys::under_wine();
    #[cfg(not(windows))]
    false
}

fn an_idle_connection_outlives_the_connect_timeout(server: &Server) {
    let url = server.url("/echo");
    let mut r = plain(&url);
    r.connect_timeout = Some(Duration::from_millis(300));
    let ws = Arc::new(open(r));
    let w = ws.clone();
    let waiting = std::thread::spawn(move || w.receive());
    std::thread::sleep(Duration::from_millis(1500));
    ws.send(&WsMessage::Text("later".into())).unwrap();
    assert_eq!(waiting.join().unwrap(), Ok(WsEvent::Message(WsMessage::Text("later".into()))));
    ws.close(1000, "").unwrap();
    assert!(matches!(ws.receive(), Ok(WsEvent::Closed(_))));
}

fn the_servers_close_after_fragments_and_a_ping(server: &Server) {
    // (Wine's WinHTTP fails a ping among a message's fragments, or one with a payload, and its pong has none)
    let wine = wine();
    let path = if wine { "/server-closes-ping-first" } else { "/server-closes" };
    let url = server.url(path);
    let ws = open(plain(&url));
    assert_eq!(ws.protocol(), None);
    assert_eq!(ws.receive().unwrap(), WsEvent::Message(WsMessage::Text("fragmented".into())));
    assert_eq!(ws.receive().unwrap(), WsEvent::Closed(WsClose { code: Some(4001), reason: "bye".into() }));
    assert_eq!(ws.send(&WsMessage::Text("late".into())), Err(WsError::Closed));
    drop(ws);
    let seen = server.ended(path);
    let pong = if wine { Vec::new() } else { b"between".to_vec() };
    assert!(seen.frames.contains(&(Opcode::Pong, pong)), "{:?}", seen.frames);
    // The close answered once, with its code.
    assert_eq!(seen.closes(), vec![frame::close_payload(Some(4001), "bye")], "{:?}", seen.frames);
}

fn a_broken_server_and_the_size_limit(server: &Server, ours: bool) {
    let url = server.url("/bad-utf8");
    let ws = open(plain(&url));
    let e = ws.receive().unwrap_err();
    drop(ws);
    let closes = server.ended("/bad-utf8").closes();
    if ours && cfg!(windows) && !wine() {
        // (Windows' WinHTTP checks a text's UTF-8 itself and fails the connection: a broken protocol all the same,
        // its close frame, if one goes, ours (a protocol error) or WinHTTP's (an inconsistent text))
        assert!(matches!(e, WsError::Protocol(_)), "{e}");
        assert!(closes.len() <= 1, "{closes:?}");
        for close in &closes {
            let code = frame::parse_close(close).unwrap().code;
            assert!(matches!(code, Some(codes::PROTOCOL_ERROR | codes::NOT_CONSISTENT)), "{code:?}");
        }
    } else if ours {
        assert!(matches!(e, WsError::Protocol(_)), "{e}");
        assert_eq!(closes.len(), 1);
        assert_eq!(frame::parse_close(&closes[0]).unwrap().code, Some(codes::NOT_CONSISTENT));
    }

    let url = server.url("/big");
    let mut r = plain(&url);
    r.max_message_size = 1000;
    let ws = open(r);
    let e = ws.receive().unwrap_err();
    drop(ws);
    assert_eq!(e, WsError::TooBig(1000));
    let closes = server.ended("/big").closes();
    if ours {
        assert_eq!(frame::parse_close(&closes[0]).unwrap().code, Some(codes::TOO_BIG));
    }
}

fn pings_and_a_missing_pong(server: &Server) {
    let url = server.url("/one-pong");
    let mut r = plain(&url);
    r.ping_interval = Some(Duration::from_millis(150));
    r.pong_timeout = Duration::from_millis(400);
    let ws = open(r);
    let start = Instant::now();
    assert_eq!(ws.receive(), Err(WsError::PongTimeout));
    let took = start.elapsed();
    assert!(took >= Duration::from_millis(500) && took < Duration::from_secs(5), "{took:?}");
    drop(ws);
    let pings = server.ended("/one-pong").frames.iter().filter(|(o, _)| *o == Opcode::Ping).count();
    assert_eq!(pings, 2);
}

fn refused_dropped_cancelled_and_given_up(server: &Server) {
    let url = server.url("/reject");
    match ws_connect(plain(&url), &|| false) {
        Err(WsError::Handshake { status: 403, .. }) => {}
        other => panic!("{other:?}"),
    }

    let url = server.url("/drop");
    let ws = open(plain(&url));
    assert_eq!(ws.receive().unwrap(), WsEvent::Message(WsMessage::Text("one".into())));
    assert!(matches!(ws.receive(), Err(WsError::Lost(_))));

    // Cancel while the upgrade's answer is waited for, and its timeout (not under Wine, whose WinHTTP waits for the
    // upgrade's answer on the calling thread, for its socket's own 21 seconds).
    if !wine() {
        let url = server.url("/silent");
        let start = Instant::now();
        let cancel_at = start + Duration::from_millis(300);
        assert_eq!(ws_connect(plain(&url), &|| Instant::now() >= cancel_at).unwrap_err(), WsError::Cancelled);
        assert!(start.elapsed() < Duration::from_secs(3), "{:?}", start.elapsed());
        let mut r = plain(&url);
        r.connect_timeout = Some(Duration::from_millis(500));
        let start = Instant::now();
        assert_eq!(ws_connect(r, &|| false).unwrap_err(), WsError::ConnectTimeout);
        assert!(start.elapsed() < Duration::from_secs(4), "{:?}", start.elapsed());
    }

    // Abort from another thread while a receive waits.
    let url = server.url("/quiet");
    let ws = Arc::new(open(plain(&url)));
    let w = ws.clone();
    let waiting = std::thread::spawn(move || w.receive());
    std::thread::sleep(Duration::from_millis(300));
    let start = Instant::now();
    ws.abort();
    assert_eq!(waiting.join().unwrap(), Err(WsError::Cancelled));
    assert!(start.elapsed() < Duration::from_secs(3), "{:?}", start.elapsed());
    assert_eq!(ws.send(&WsMessage::Text("x".into())), Err(WsError::Cancelled));

    // Plain ws:// refused before anything is sent.
    assert!(matches!(ws_connect(WsRequest::new(&server.url("/echo")), &|| false), Err(WsError::Insecure(_))));
}

/// Every case through one client.
fn every_case(server: &Server, client: WsClientKind) {
    let ours = matches!(client, WsClientKind::Curl | WsClientKind::CurlRaw | WsClientKind::WinHttp);
    messages_both_ways_and_the_clients_close(server, client);
    an_idle_connection_outlives_the_connect_timeout(server);
    the_servers_close_after_fragments_and_a_ping(server);
    a_broken_server_and_the_size_limit(server, ours);
    if client != WsClientKind::WinHttp {
        // (WinHTTP sends its own keep-alive, no ping of the app's)
        pings_and_a_missing_pong(server);
    }
    refused_dropped_cancelled_and_given_up(server);
}

#[test]
fn websockets_through_the_platforms_client() {
    no_proxy();
    let server = Server::start();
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
            every_case(&server, WsClientKind::Curl);
        } else {
            println!("this libcurl has no WebSocket API: only its raw connection is tried");
        }
        curl::set_websocket_api(false);
        every_case(&server, WsClientKind::CurlRaw);
        curl::set_websocket_api(true);
    }
    #[cfg(windows)]
    every_case(&server, WsClientKind::WinHttp);
    #[cfg(target_os = "macos")]
    every_case(&server, WsClientKind::UrlSession);
}
