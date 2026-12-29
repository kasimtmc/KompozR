//! A WebSocket connection of KompozR's own framing over a byte stream — the clients with no WebSocket of their own
//! (libcurl's raw connection, Android's `SSLSocket`): the upgrade written and its answer checked ([`upgrade`]),
//! then frames read and written ([`Framed`]): the client's frames masked with the system's randomness, a ping
//! answered with its pong as it comes, the server's close answered with its code, the connection failed with the
//! close code RFC 6455 says where the server breaks it (§7.1.7).
//!
//! Reading and writing go on apart: one thread waits in [`receive`](Transport::receive) (which also answers pings
//! and sends those due) while others send; each frame is written whole under the writer's lock.

use super::frame::{self, Assembler, Decoder, Opcode, Role, Violation, codes};
use super::handshake;
use super::{CLOSE_WAIT, ConnectClock, PingDue, Pings, TICK, Transport, WsError, WsEvent, WsMessage};
use crate::http::HttpHead;
use crate::http::url::Url;
use std::io;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The most read at once.
const PART: usize = 64 * 1024;
/// The longest head of an answer read.
const MAX_HEAD: usize = 64 * 1024;

/// A connection's bytes both ways (a socket, libcurl's raw connection): read and written from different threads
/// at once.
pub(crate) trait Stream: Send + Sync {
    /// Some bytes into `buffer`, waiting `wait` at most: how many (0: the connection ended), none if nothing came.
    fn read(&self, buffer: &mut [u8], wait: Duration) -> io::Result<Option<usize>>;
    /// All of `bytes` written.
    fn write_all(&self, bytes: &[u8]) -> io::Result<()>;
    /// Ends the connection (a read or write waiting on it ends).
    fn shutdown(&self);
}

/// The upgrade request of `url` written to `stream` and the server's answer read and checked, by `clock`'s
/// deadline: the 101's head, the subprotocol chosen, and what came after the head (the first frames).
pub(crate) fn upgrade(
    stream: &dyn Stream,
    url: &Url,
    headers: &[(String, String)],
    clock: ConnectClock,
    cancelled: &dyn Fn() -> bool,
) -> Result<(HttpHead, Option<String>, Vec<u8>), WsError> {
    let key = handshake::new_key()?;
    let lost = |e: io::Error| WsError::Handshake { status: 0, why: format!("the connection failed ({e})") };
    stream.write_all(handshake::request(url, &key, headers).as_bytes()).map_err(lost)?;
    let mut answer = Vec::new();
    let mut part = vec![0u8; 4096];
    let end = loop {
        if let Some(end) = handshake::head_end(&answer) {
            break end;
        }
        if answer.len() > MAX_HEAD {
            return Err(WsError::Handshake { status: 0, why: "the answer's head is too long".into() });
        }
        clock.check(cancelled)?;
        match stream.read(&mut part, clock.tick()).map_err(lost)? {
            None => {}
            Some(0) => return Err(WsError::Handshake { status: 0, why: "the server closed the connection".into() }),
            Some(n) => answer.extend_from_slice(&part[..n]),
        }
    };
    let text = String::from_utf8_lossy(&answer[..end]);
    let head = handshake::parse_head(&text, &url.to_string())
        .ok_or_else(|| WsError::Handshake { status: 0, why: "the answer isn't HTTP".into() })?;
    let protocol = handshake::check_answer(&head, &key, &handshake::offered_protocols(headers))?;
    Ok((head, protocol, answer[end..].to_vec()))
}

/// What the receiving side keeps.
struct Reader {
    decoder: Decoder,
    assembler: Assembler,
    pings: Pings,
    buffer: Vec<u8>,
}

/// A connection of KompozR's framing over `S`.
pub(crate) struct Framed<S: Stream> {
    stream: S,
    reader: Mutex<Reader>,
    /// Held while a frame is written (whole: frames never interleave).
    writer: Mutex<()>,
    /// When the close frame went (none: not yet).
    close_sent: Mutex<Option<Instant>>,
    /// Over: the close came or was answered, it failed, or it was given up.
    over: AtomicBool,
    aborted: AtomicBool,
    max_message: usize,
}

impl<S: Stream> Framed<S> {
    /// The connection over `stream`, upgraded ([`upgrade`]), `first` what came after the answer's head.
    pub fn new(stream: S, request: &super::WsRequest<'_>, first: &[u8]) -> Framed<S> {
        let mut decoder = Decoder::new(Role::Client, request.max_message_size);
        decoder.push(first);
        Framed {
            stream,
            reader: Mutex::new(Reader {
                decoder,
                assembler: Assembler::new(request.max_message_size),
                pings: Pings::of(request),
                buffer: vec![0u8; PART],
            }),
            writer: Mutex::new(()),
            close_sent: Mutex::new(None),
            over: AtomicBool::new(false),
            aborted: AtomicBool::new(false),
            max_message: request.max_message_size,
        }
    }

    /// A frame written whole (masked).
    fn write(&self, opcode: Opcode, payload: &[u8]) -> Result<(), WsError> {
        let mut mask = [0u8; 4];
        kompoz_crypto::random::fill(&mut mask)
            .map_err(|e| WsError::Other(format!("no randomness for a mask ({e})")))?;
        let bytes = frame::encode(true, opcode, payload, Some(mask));
        let _held = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        self.stream.write_all(&bytes).map_err(|e| self.lost(e))
    }

    fn lost(&self, e: io::Error) -> WsError {
        if self.aborted.load(Ordering::SeqCst) { WsError::Cancelled } else { WsError::Lost(e.to_string()) }
    }

    fn close_sent(&self) -> Option<Instant> {
        *self.close_sent.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The connection ends here.
    fn end(&self) {
        self.over.store(true, Ordering::SeqCst);
        self.stream.shutdown();
    }

    /// Fails the connection for `violation`: its close frame sent (unless one went), the connection ended.
    fn fail(&self, violation: Violation) -> WsError {
        self.send_close(violation.code, &violation.why);
        self.end();
        match violation.code {
            codes::TOO_BIG => WsError::TooBig(self.max_message),
            _ => WsError::Protocol(violation.why),
        }
    }

    /// The close frame sent once (true: it went now).
    fn send_close(&self, code: u16, reason: &str) -> bool {
        {
            let mut sent = self.close_sent.lock().unwrap_or_else(|e| e.into_inner());
            if sent.is_some() {
                return false;
            }
            *sent = Some(Instant::now());
        }
        let _ = self.write(Opcode::Close, &frame::close_payload(Some(code), reason));
        true
    }

    /// One frame read handled: the event it ends in, if it does.
    fn handle(&self, r: &mut Reader, f: frame::Frame) -> Result<Option<WsEvent>, WsError> {
        match f.opcode {
            Opcode::Ping => {
                if self.close_sent().is_none() {
                    self.write(Opcode::Pong, &f.payload)?;
                }
                Ok(None)
            }
            Opcode::Pong => {
                r.pings.pong();
                Ok(None)
            }
            Opcode::Close => {
                let close = frame::parse_close(&f.payload).map_err(|v| self.fail(v))?;
                // (answered with its code, or none for none: §5.5.1)
                if self.close_sent().is_none() {
                    *self.close_sent.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
                    let _ = self.write(Opcode::Close, &frame::close_payload(close.code, &close.reason));
                }
                self.end();
                Ok(Some(WsEvent::Closed(close)))
            }
            _ => match r.assembler.push(f) {
                Ok(Some(message)) => Ok(Some(WsEvent::Message(message))),
                Ok(None) => Ok(None),
                Err(v) => Err(self.fail(v)),
            },
        }
    }
}

impl<S: Stream> Transport for Framed<S> {
    fn send(&self, message: &WsMessage) -> Result<(), WsError> {
        if self.over.load(Ordering::SeqCst) || self.close_sent().is_some() {
            return Err(if self.aborted.load(Ordering::SeqCst) { WsError::Cancelled } else { WsError::Closed });
        }
        match message {
            WsMessage::Text(text) => self.write(Opcode::Text, text.as_bytes()),
            WsMessage::Binary(bytes) => self.write(Opcode::Binary, bytes),
        }
    }

    fn receive(&self) -> Result<WsEvent, WsError> {
        let mut guard = self.reader.lock().unwrap_or_else(|e| e.into_inner());
        let r = &mut *guard;
        loop {
            if self.aborted.load(Ordering::SeqCst) {
                return Err(WsError::Cancelled);
            }
            if self.over.load(Ordering::SeqCst) {
                return Err(WsError::Closed);
            }
            // What came already, frame by frame.
            match r.decoder.next_frame() {
                Ok(Some(f)) => {
                    if let Some(event) = self.handle(r, f)? {
                        return Ok(event);
                    }
                    continue;
                }
                Ok(None) => {}
                Err(v) => return Err(self.fail(v)),
            }
            let now = Instant::now();
            let closing = self.close_sent();
            if let Some(sent) = closing
                && now.duration_since(sent) >= CLOSE_WAIT
            {
                self.end();
                return Err(WsError::Lost("the server didn't answer the close frame".into()));
            }
            if closing.is_none() {
                match r.pings.due(now) {
                    PingDue::Send(payload) => self.write(Opcode::Ping, &payload)?,
                    PingDue::TimedOut => {
                        self.send_close(codes::INTERNAL_ERROR, "Ping timeout");
                        self.end();
                        return Err(WsError::PongTimeout);
                    }
                    PingDue::Nothing => {}
                }
            }
            let wait = if closing.is_some() { TICK } else { r.pings.wait(Instant::now()) };
            match self.stream.read(&mut r.buffer, wait) {
                Ok(None) => {}
                Ok(Some(0)) => {
                    self.end();
                    return Err(if self.aborted.load(Ordering::SeqCst) {
                        WsError::Cancelled
                    } else {
                        WsError::Lost("the connection ended without a close frame".into())
                    });
                }
                Ok(Some(n)) => {
                    let Reader { decoder, buffer, .. } = r;
                    decoder.push(&buffer[..n]);
                }
                Err(e) => {
                    self.end();
                    return Err(self.lost(e));
                }
            }
        }
    }

    fn close(&self, code: u16, reason: &str) -> Result<(), WsError> {
        if self.over.load(Ordering::SeqCst) {
            return Ok(());
        }
        self.send_close(code, reason);
        Ok(())
    }

    fn abort(&self) {
        self.aborted.store(true, Ordering::SeqCst);
        self.end();
    }
}
