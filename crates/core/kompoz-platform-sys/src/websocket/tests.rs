//! KompozR's own WebSocket client end ([`framed`](super::framed): what libcurl's raw connection and Android's socket
//! run) over a plain TCP stream against a server of the test's own in this process, on every host; the URL rules and
//! the pings' clock.

use super::frame::{self, Decoder, Opcode, Role, codes};
use super::framed::{self, Framed, Stream};
use super::*;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

/// A TCP stream as the framing's stream.
struct Tcp(TcpStream);

impl Stream for Tcp {
    fn read(&self, buffer: &mut [u8], wait: Duration) -> io::Result<Option<usize>> {
        self.0.set_read_timeout(Some(wait.max(Duration::from_millis(1))))?;
        match (&self.0).read(buffer) {
            Ok(n) => Ok(Some(n)),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => Ok(None),
            Err(e) => Err(e),
        }
    }
    fn write_all(&self, bytes: &[u8]) -> io::Result<()> {
        (&self.0).write_all(bytes)
    }
    fn shutdown(&self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

/// What the test's server does once the connection is upgraded.
type Script = Box<dyn FnOnce(&mut Peer) + Send>;

/// The server's end of a connection: frames read (masked, as a client's must be) and written.
struct Peer {
    stream: TcpStream,
    decoder: Decoder,
}

impl Peer {
    fn frame(&mut self) -> Option<frame::Frame> {
        let mut part = [0u8; 4096];
        loop {
            if let Some(f) = self.decoder.next_frame().expect("a client's frame") {
                return Some(f);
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
    fn raw(&mut self, bytes: &[u8]) {
        let _ = self.stream.write_all(bytes);
    }
}

/// A server for one connection: the upgrade answered (choosing `chat` where it is offered), then `script`. What
/// its script records comes back through the `Arc`.
fn serve(script: Script) -> (u16, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let thread = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut head = Vec::new();
        let mut b = [0u8; 1];
        while handshake::head_end(&head).is_none() {
            if stream.read(&mut b).unwrap_or(0) == 0 {
                return;
            }
            head.push(b[0]);
        }
        let answer = handshake::server_answer(&String::from_utf8_lossy(&head), &["chat"]).expect("an upgrade request");
        stream.write_all(answer.as_bytes()).unwrap();
        let mut peer = Peer { stream, decoder: Decoder::new(Role::Server, usize::MAX) };
        script(&mut peer);
    });
    (port, thread)
}

fn connect(port: u16, request: &mut WsRequest<'_>) -> Result<WsConnection, WsError> {
    let url = check_url(request.url, request.https_only)?;
    let stream = Tcp(TcpStream::connect(("127.0.0.1", port)).unwrap());
    let (head, protocol, first) =
        framed::upgrade(&stream, &url, request.headers, ConnectClock::of(request), &|| false)?;
    Ok(WsConnection::new(Box::new(Framed::new(stream, request, &first)), head, protocol, WsClientKind::CurlRaw))
}

fn plain(url: &str) -> WsRequest<'_> {
    let mut r = WsRequest::new(url);
    r.https_only = false;
    r
}

#[test]
fn urls_are_checked_and_taken_as_ws_or_wss() {
    assert_eq!(check_url("wss://h/a#f", true).unwrap().to_string(), "wss://h/a");
    assert_eq!(check_url("https://u:p@h:8443/a?b", true).unwrap().to_string(), "wss://h:8443/a?b");
    assert!(matches!(check_url("ws://h/", true), Err(WsError::Insecure(_))));
    assert!(matches!(check_url("http://h/", true), Err(WsError::Insecure(_))));
    assert_eq!(check_url("http://h/", false).unwrap().scheme, "ws");
    assert!(matches!(check_url("ftp://h/", false), Err(WsError::Other(_))));
    assert!(matches!(check_url("not a url", false), Err(WsError::Other(_))));
    // Refused before anything is sent: an insecure URL, a header of the handshake's.
    assert!(matches!(ws_connect(WsRequest::new("ws://127.0.0.1:9/"), &|| false), Err(WsError::Insecure(_))));
    let own = vec![("Sec-WebSocket-Key".to_string(), "x".to_string())];
    let mut r = WsRequest::new("wss://127.0.0.1:9/");
    r.headers = &own;
    assert!(matches!(ws_connect(r, &|| false), Err(WsError::Other(_))));
}

#[test]
fn pings_are_due_on_their_interval_and_time_out_without_a_pong() {
    let mut r = WsRequest::new("wss://h/");
    r.ping_interval = Some(Duration::from_millis(100));
    r.pong_timeout = Duration::from_millis(50);
    let mut p = Pings::of(&r);
    let start = Instant::now();
    assert_eq!(p.due(start), PingDue::Nothing);
    assert!(p.wait(start) <= Duration::from_millis(100));
    let at = start + Duration::from_millis(100);
    assert_eq!(p.due(at), PingDue::Send(b"kompoz 1".to_vec()));
    // (no second ping while the first's pong is waited for)
    assert_eq!(p.due(at + Duration::from_millis(10)), PingDue::Nothing);
    assert!(p.wait(at + Duration::from_millis(10)) <= Duration::from_millis(40));
    assert_eq!(p.due(at + Duration::from_millis(50)), PingDue::TimedOut);
    p.pong();
    assert_eq!(p.due(at + Duration::from_millis(200)), PingDue::Send(b"kompoz 2".to_vec()));
    let none = Pings::of(&WsRequest::new("wss://h/"));
    assert_eq!(none.wait(start), TICK);
}

#[test]
fn messages_both_ways_masked_and_whole() {
    let got = Arc::new(Mutex::new(Vec::new()));
    let g = got.clone();
    let (port, server) = serve(Box::new(move |peer| {
        // Echo everything but control frames until the client's close, which is answered.
        while let Some(f) = peer.frame() {
            g.lock().unwrap().push((f.opcode, f.payload.len()));
            match f.opcode {
                Opcode::Close => {
                    peer.send(true, Opcode::Close, &f.payload);
                    return;
                }
                Opcode::Text | Opcode::Binary => peer.send(true, f.opcode, &f.payload),
                _ => {}
            }
        }
    }));
    let headers = vec![("Sec-WebSocket-Protocol".to_string(), "other, chat".to_string())];
    let mut r = plain("ws://127.0.0.1/echo");
    r.headers = &headers;
    let ws = connect(port, &mut r).unwrap();
    assert_eq!(ws.protocol(), Some("chat"));
    assert_eq!(ws.head().status, 101);
    let big: Vec<u8> = (0..300_000u32).map(|i| (i % 253) as u8).collect();
    for m in [
        WsMessage::Text("hello".into()),
        WsMessage::Binary(Vec::new()),
        WsMessage::Binary(big.clone()),
        WsMessage::Text("é€😀".into()),
    ] {
        ws.send(&m).unwrap();
        assert_eq!(ws.receive().unwrap(), WsEvent::Message(m));
    }
    ws.close(1000, "done").unwrap();
    // (nothing is sent after the close frame)
    assert_eq!(ws.send(&WsMessage::Text("late".into())), Err(WsError::Closed));
    assert_eq!(ws.receive().unwrap(), WsEvent::Closed(WsClose { code: Some(1000), reason: "done".into() }));
    assert_eq!(ws.receive(), Err(WsError::Closed));
    server.join().unwrap();
    let got = got.lock().unwrap();
    assert_eq!(got.iter().filter(|(o, _)| *o == Opcode::Close).count(), 1);
    assert_eq!(got[2], (Opcode::Binary, 300_000));
}

#[test]
fn the_servers_close_pings_and_fragments() {
    let pongs = Arc::new(Mutex::new(Vec::new()));
    let p = pongs.clone();
    let (port, server) = serve(Box::new(move |peer| {
        // A fragmented text with a ping between its fragments (§5.4), an empty ping, then the server's close.
        peer.send(false, Opcode::Text, "frag".as_bytes());
        peer.send(true, Opcode::Ping, b"between");
        peer.send(false, Opcode::Continuation, "men".as_bytes());
        peer.send(true, Opcode::Continuation, "ted".as_bytes());
        peer.send(true, Opcode::Ping, b"");
        peer.send(true, Opcode::Close, &frame::close_payload(Some(4001), "bye"));
        while let Some(f) = peer.frame() {
            p.lock().unwrap().push((f.opcode, f.payload));
        }
    }));
    let mut r = plain("ws://127.0.0.1/");
    let ws = connect(port, &mut r).unwrap();
    assert_eq!(ws.protocol(), None);
    assert_eq!(ws.receive().unwrap(), WsEvent::Message(WsMessage::Text("fragmented".into())));
    assert_eq!(ws.receive().unwrap(), WsEvent::Closed(WsClose { code: Some(4001), reason: "bye".into() }));
    assert_eq!(ws.send(&WsMessage::Text("late".into())), Err(WsError::Closed));
    drop(ws);
    server.join().unwrap();
    let pongs = pongs.lock().unwrap();
    // Each ping's pong, then the close answered with its code.
    assert_eq!(
        *pongs,
        vec![
            (Opcode::Pong, b"between".to_vec()),
            (Opcode::Pong, Vec::new()),
            (Opcode::Close, frame::close_payload(Some(4001), "bye"))
        ]
    );
}

/// A server that sends `bytes` once upgraded and records the client's close: the client's error and that close's
/// code.
fn broken_by(bytes: Vec<u8>, max: usize) -> (WsError, Option<u16>) {
    let close = Arc::new(Mutex::new(None));
    let c = close.clone();
    let (port, server) = serve(Box::new(move |peer| {
        peer.raw(&bytes);
        while let Some(f) = peer.frame() {
            if f.opcode == Opcode::Close {
                *c.lock().unwrap() = frame::parse_close(&f.payload).unwrap().code;
            }
        }
    }));
    let mut r = plain("ws://127.0.0.1/");
    r.max_message_size = max;
    let ws = connect(port, &mut r).unwrap();
    let e = ws.receive().unwrap_err();
    drop(ws);
    server.join().unwrap();
    let code = *close.lock().unwrap();
    (e, code)
}

#[test]
fn a_server_breaking_the_protocol_fails_the_connection_with_its_code() {
    let (e, code) = broken_by(frame::encode(true, Opcode::Text, b"x", Some([1, 2, 3, 4])), usize::MAX);
    assert!(matches!(e, WsError::Protocol(_)), "{e}");
    assert_eq!(code, Some(codes::PROTOCOL_ERROR));
    let (e, code) = broken_by(frame::encode(true, Opcode::Text, &[0xff, 0xfe], None), usize::MAX);
    assert!(matches!(e, WsError::Protocol(_)), "{e}");
    assert_eq!(code, Some(codes::NOT_CONSISTENT));
    let (e, code) = broken_by(frame::encode(true, Opcode::Binary, &[0; 2000], None), 1000);
    assert_eq!(e, WsError::TooBig(1000));
    assert_eq!(code, Some(codes::TOO_BIG));
    let (e, code) = broken_by(
        [
            frame::encode(false, Opcode::Binary, &[0; 600], None),
            frame::encode(true, Opcode::Continuation, &[0; 600], None),
        ]
        .concat(),
        1000,
    );
    assert_eq!(e, WsError::TooBig(1000));
    assert_eq!(code, Some(codes::TOO_BIG));
    let (e, code) = broken_by(vec![0x83, 0x00], usize::MAX);
    assert!(matches!(e, WsError::Protocol(_)), "{e}");
    assert_eq!(code, Some(codes::PROTOCOL_ERROR));
}

#[test]
fn a_connection_dropped_lost_and_one_given_up_cancelled() {
    let (port, server) = serve(Box::new(|peer| {
        peer.send(true, Opcode::Text, b"one");
        let _ = peer.stream.shutdown(Shutdown::Both);
    }));
    let mut r = plain("ws://127.0.0.1/");
    let ws = connect(port, &mut r).unwrap();
    assert_eq!(ws.receive().unwrap(), WsEvent::Message(WsMessage::Text("one".into())));
    assert!(matches!(ws.receive(), Err(WsError::Lost(_))));
    server.join().unwrap();

    let (port, server) = serve(Box::new(|peer| while peer.frame().is_some() {}));
    let mut r = plain("ws://127.0.0.1/");
    let ws = Arc::new(connect(port, &mut r).unwrap());
    let w = ws.clone();
    let start = Instant::now();
    let waiting = std::thread::spawn(move || w.receive());
    std::thread::sleep(Duration::from_millis(200));
    ws.abort();
    assert_eq!(waiting.join().unwrap(), Err(WsError::Cancelled));
    assert!(start.elapsed() < Duration::from_secs(3));
    assert_eq!(ws.send(&WsMessage::Text("x".into())), Err(WsError::Cancelled));
    drop(ws);
    server.join().unwrap();
}

#[test]
fn pings_are_sent_and_a_missing_pong_fails_the_connection() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s = seen.clone();
    let (port, server) = serve(Box::new(move |peer| {
        // The first ping answered, the second not.
        let mut answered = false;
        while let Some(f) = peer.frame() {
            s.lock().unwrap().push(f.opcode);
            if f.opcode == Opcode::Ping && !answered {
                answered = true;
                peer.send(true, Opcode::Pong, &f.payload);
            }
        }
    }));
    let mut r = plain("ws://127.0.0.1/");
    r.ping_interval = Some(Duration::from_millis(100));
    r.pong_timeout = Duration::from_millis(300);
    let ws = connect(port, &mut r).unwrap();
    let start = Instant::now();
    assert_eq!(ws.receive(), Err(WsError::PongTimeout));
    assert!(start.elapsed() >= Duration::from_millis(400), "{:?}", start.elapsed());
    drop(ws);
    server.join().unwrap();
    assert_eq!(*seen.lock().unwrap(), vec![Opcode::Ping, Opcode::Ping, Opcode::Close]);
}

#[test]
fn a_bad_answer_fails_the_handshake() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut b = [0u8; 4096];
        let _ = stream.read(&mut b);
        let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
    });
    let mut r = plain("ws://127.0.0.1/");
    assert!(matches!(connect(port, &mut r), Err(WsError::Handshake { status: 403, .. })));
    server.join().unwrap();
}
