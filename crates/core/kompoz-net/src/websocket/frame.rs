//! RFC 6455's framing (§5), KompozR's own: what the clients with no WebSocket of their own speak (libcurl's raw
//! connection where it has no WebSocket API, Android's `SSLSocket`) and what a test's server answers with. Frames
//! written ([`encode`], masked by a client) and read ([`Decoder`]: each frame's header checked as it comes — no
//! reserved bit without an extension, no unknown opcode, control frames whole and short, the mask as the role
//! wants it, the length under the limit before a byte of the payload is kept), messages put together from their
//! fragments ([`Assembler`]: a text's UTF-8 checked as its parts come, so a bad one fails at once), close frames'
//! code and reason ([`close_payload`], [`parse_close`]). Every failure says the close code to fail the connection
//! with ([`Violation`]: 1002, 1007, 1009).

use super::{WsClose, WsMessage};

/// A frame's opcode (§5.2; the others are reserved: a frame with one fails the connection).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Opcode {
    Continuation,
    Text,
    Binary,
    Close,
    Ping,
    Pong,
}

impl Opcode {
    /// Its four bits.
    pub fn bits(self) -> u8 {
        match self {
            Opcode::Continuation => 0x0,
            Opcode::Text => 0x1,
            Opcode::Binary => 0x2,
            Opcode::Close => 0x8,
            Opcode::Ping => 0x9,
            Opcode::Pong => 0xA,
        }
    }

    /// The opcode of four bits (none: a reserved one).
    pub fn of(bits: u8) -> Option<Opcode> {
        Some(match bits {
            0x0 => Opcode::Continuation,
            0x1 => Opcode::Text,
            0x2 => Opcode::Binary,
            0x8 => Opcode::Close,
            0x9 => Opcode::Ping,
            0xA => Opcode::Pong,
            _ => return None,
        })
    }

    /// A control frame's (close, ping, pong: §5.5).
    pub fn is_control(self) -> bool {
        matches!(self, Opcode::Close | Opcode::Ping | Opcode::Pong)
    }
}

/// One frame read: its FIN bit, opcode and payload (unmasked).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub fin: bool,
    pub opcode: Opcode,
    pub payload: Vec<u8>,
}

/// Which end a codec is: a client masks what it sends and takes only unmasked frames, a server the other way round
/// (§5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Client,
    Server,
}

/// The longest payload of a control frame (§5.5).
pub const MAX_CONTROL_PAYLOAD: usize = 125;
/// The longest reason of a close frame (125 bytes less its code's 2).
pub const MAX_CLOSE_REASON: usize = 123;

/// The close codes (§7.4.1, IANA's registry) KompozR's framing uses itself.
pub mod codes {
    pub const NORMAL: u16 = 1000;
    pub const GOING_AWAY: u16 = 1001;
    pub const PROTOCOL_ERROR: u16 = 1002;
    pub const CANNOT_ACCEPT: u16 = 1003;
    /// None was given (never sent: a close frame without a payload says it).
    pub const NO_STATUS: u16 = 1005;
    /// The connection ended without a close frame (never sent).
    pub const CLOSED_ABNORMALLY: u16 = 1006;
    pub const NOT_CONSISTENT: u16 = 1007;
    pub const VIOLATED_POLICY: u16 = 1008;
    pub const TOO_BIG: u16 = 1009;
    pub const NO_EXTENSION: u16 = 1010;
    pub const INTERNAL_ERROR: u16 = 1011;
}

/// Why a connection fails, and the close code it is failed with (§7.1.7): 1002 a broken frame or order of frames,
/// 1007 a text that isn't UTF-8, 1009 a frame or a message over the limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    pub code: u16,
    pub why: String,
}

impl Violation {
    fn protocol(why: impl Into<String>) -> Violation {
        Violation { code: codes::PROTOCOL_ERROR, why: why.into() }
    }

    fn not_utf8(what: &str) -> Violation {
        Violation { code: codes::NOT_CONSISTENT, why: format!("{what} isn't UTF-8") }
    }

    fn too_big(limit: usize) -> Violation {
        Violation { code: codes::TOO_BIG, why: format!("a message over {limit} bytes") }
    }
}

impl std::fmt::Display for Violation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (close code {})", self.why, self.code)
    }
}

/// A frame as it goes on the wire: its header (FIN, no reserved bit, the opcode; the length in the fewest bytes,
/// §5.2) and its payload, masked with `mask` where there is one (a client's frames: §5.3).
pub fn encode(fin: bool, opcode: Opcode, payload: &[u8], mask: Option<[u8; 4]>) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(if fin { 0x80 } else { 0 } | opcode.bits());
    let masked = if mask.is_some() { 0x80 } else { 0 };
    match payload.len() {
        n if n < 126 => out.push(masked | n as u8),
        n if n <= 0xFFFF => {
            out.push(masked | 126);
            out.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            out.push(masked | 127);
            out.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    match mask {
        Some(key) => {
            out.extend_from_slice(&key);
            let start = out.len();
            out.extend_from_slice(payload);
            apply_mask(&mut out[start..], key, 0);
        }
        None => out.extend_from_slice(payload),
    }
    out
}

/// Masks (or unmasks: the same) `data` with `key`, `data` starting at byte `offset` of the payload (§5.3).
pub fn apply_mask(data: &mut [u8], key: [u8; 4], offset: usize) {
    for (i, b) in data.iter_mut().enumerate() {
        *b ^= key[(offset + i) % 4];
    }
}

/// Whether a close frame may carry `code` (§7.4: the defined codes but those never sent — 1004, 1005, 1006, 1015 —
/// IANA's 1012 to 1014, and 3000–4999 for libraries, frameworks and apps).
pub fn is_valid_close_code(code: u16) -> bool {
    matches!(code, 1000..=1003 | 1007..=1014 | 3000..=4999)
}

/// A close frame's payload: none for no code, else the code (2 bytes) and the reason (cut to 123 bytes on a
/// character's boundary).
pub fn close_payload(code: Option<u16>, reason: &str) -> Vec<u8> {
    let Some(code) = code else { return Vec::new() };
    let mut end = reason.len().min(MAX_CLOSE_REASON);
    while !reason.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = code.to_be_bytes().to_vec();
    out.extend_from_slice(&reason.as_bytes()[..end]);
    out
}

/// A close frame's code and reason (§5.5.1): none, or a valid code and a UTF-8 reason.
pub fn parse_close(payload: &[u8]) -> Result<WsClose, Violation> {
    match payload {
        [] => Ok(WsClose { code: None, reason: String::new() }),
        [_] => Err(Violation::protocol("a close frame of one byte")),
        [a, b, reason @ ..] => {
            let code = u16::from_be_bytes([*a, *b]);
            if !is_valid_close_code(code) {
                return Err(Violation::protocol(format!("a close frame with the code {code}")));
            }
            let reason = std::str::from_utf8(reason).map_err(|_| Violation::not_utf8("a close frame's reason"))?;
            Ok(WsClose { code: Some(code), reason: reason.to_string() })
        }
    }
}

/// Reads frames from the bytes as they come ([`push`](Self::push), then [`next_frame`](Self::next_frame) until none): each
/// header checked before its payload is waited for.
#[derive(Debug)]
pub struct Decoder {
    role: Role,
    max_payload: usize,
    buffer: Vec<u8>,
    /// Where the unread bytes start in `buffer`.
    at: usize,
}

impl Decoder {
    /// A decoder for `role`'s end, taking frames of `max_payload` bytes at most (a larger one fails with 1009).
    pub fn new(role: Role, max_payload: usize) -> Decoder {
        Decoder { role, max_payload, buffer: Vec::new(), at: 0 }
    }

    /// Bytes that came.
    pub fn push(&mut self, bytes: &[u8]) {
        if self.at > 0 && self.at == self.buffer.len() {
            self.buffer.clear();
            self.at = 0;
        } else if self.at > 64 * 1024 && self.at * 2 > self.buffer.len() {
            self.buffer.drain(..self.at);
            self.at = 0;
        }
        self.buffer.extend_from_slice(bytes);
    }

    /// The next whole frame among the bytes pushed (none: more are needed), or why the connection fails.
    pub fn next_frame(&mut self) -> Result<Option<Frame>, Violation> {
        let data = &self.buffer[self.at..];
        let [first, second, ..] = *data else { return Ok(None) };
        if first & 0x70 != 0 {
            return Err(Violation::protocol("a frame with a reserved bit set (no extension was agreed)"));
        }
        let fin = first & 0x80 != 0;
        let opcode =
            Opcode::of(first & 0x0F).ok_or_else(|| Violation::protocol(format!("the opcode {:#x}", first & 0x0F)))?;
        let masked = second & 0x80 != 0;
        match (self.role, masked) {
            (Role::Client, true) => return Err(Violation::protocol("a masked frame from the server")),
            (Role::Server, false) => return Err(Violation::protocol("an unmasked frame from the client")),
            _ => {}
        }
        let (length, mut at) = match second & 0x7F {
            126 => match data.get(2..4) {
                Some(b) => (u64::from(u16::from_be_bytes([b[0], b[1]])), 4),
                None => return Ok(None),
            },
            127 => match data.get(2..10) {
                Some(b) => {
                    let n = u64::from_be_bytes(b.try_into().unwrap_or_default());
                    if n >> 63 != 0 {
                        return Err(Violation::protocol("a frame's length with its top bit set"));
                    }
                    (n, 10)
                }
                None => return Ok(None),
            },
            n => (u64::from(n), 2),
        };
        if opcode.is_control() {
            if !fin {
                return Err(Violation::protocol("a fragmented control frame"));
            }
            if length > MAX_CONTROL_PAYLOAD as u64 {
                return Err(Violation::protocol("a control frame over 125 bytes"));
            }
        }
        if length > self.max_payload as u64 {
            return Err(Violation::too_big(self.max_payload));
        }
        let key = if masked {
            let Some(k) = data.get(at..at + 4) else { return Ok(None) };
            at += 4;
            Some([k[0], k[1], k[2], k[3]])
        } else {
            None
        };
        let length = length as usize;
        let Some(payload) = data.get(at..at + length) else { return Ok(None) };
        let mut payload = payload.to_vec();
        if let Some(key) = key {
            apply_mask(&mut payload, key, 0);
        }
        self.at += at + length;
        Ok(Some(Frame { fin, opcode, payload }))
    }

    /// The bytes pushed that aren't a frame yet (what a connection that ends leaves).
    pub fn pending(&self) -> usize {
        self.buffer.len() - self.at
    }
}

/// Puts messages together from their data frames (§5.4: a text or binary frame, then continuations to the one with
/// FIN; control frames may come between, not here): their size under the limit, a text's UTF-8 checked as its parts
/// come.
#[derive(Debug)]
pub struct Assembler {
    max_message: usize,
    /// The message being put together (its first frame's opcode) and its bytes so far.
    kind: Option<Opcode>,
    parts: Vec<u8>,
    /// How much of a text's bytes are known to be UTF-8 (the rest may be a character cut between frames).
    checked: usize,
}

impl Assembler {
    /// Messages of `max_message` bytes at most (a larger one fails with 1009).
    pub fn new(max_message: usize) -> Assembler {
        Assembler { max_message, kind: None, parts: Vec::new(), checked: 0 }
    }

    /// Whether a message's fragments are being put together.
    pub fn in_message(&self) -> bool {
        self.kind.is_some()
    }

    /// A data frame (text, binary, continuation): the message it ends, if it ends one.
    pub fn push(&mut self, frame: Frame) -> Result<Option<WsMessage>, Violation> {
        match (frame.opcode, self.kind) {
            (Opcode::Continuation, None) => return Err(Violation::protocol("a continuation frame with no message")),
            (Opcode::Text | Opcode::Binary, Some(_)) => {
                return Err(Violation::protocol("a new message before the last one's final frame"));
            }
            (Opcode::Text | Opcode::Binary, None) => self.kind = Some(frame.opcode),
            (Opcode::Continuation, Some(_)) => {}
            (control, _) => return Err(Violation::protocol(format!("a {control:?} frame among the data frames"))),
        }
        if self.parts.len().saturating_add(frame.payload.len()) > self.max_message {
            return Err(Violation::too_big(self.max_message));
        }
        self.parts.extend_from_slice(&frame.payload);
        if self.kind == Some(Opcode::Text) {
            self.check_utf8(frame.fin)?;
        }
        if !frame.fin {
            return Ok(None);
        }
        let kind = self.kind.take();
        let bytes = std::mem::take(&mut self.parts);
        self.checked = 0;
        Ok(Some(match kind {
            Some(Opcode::Text) => {
                WsMessage::Text(String::from_utf8(bytes).map_err(|_| Violation::not_utf8("a text message"))?)
            }
            _ => WsMessage::Binary(bytes),
        }))
    }

    /// The text's bytes past those checked: valid so far (a character cut at the end allowed unless it is the
    /// last frame).
    fn check_utf8(&mut self, last: bool) -> Result<(), Violation> {
        match std::str::from_utf8(&self.parts[self.checked..]) {
            Ok(_) => {
                self.checked = self.parts.len();
                Ok(())
            }
            Err(e) if e.error_len().is_none() && !last => {
                self.checked += e.valid_up_to();
                Ok(())
            }
            Err(_) => Err(Violation::not_utf8("a text message")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_all(role: Role, bytes: &[u8]) -> Result<Vec<Frame>, Violation> {
        let mut d = Decoder::new(role, usize::MAX);
        d.push(bytes);
        let mut frames = Vec::new();
        while let Some(f) = d.next_frame()? {
            frames.push(f);
        }
        assert_eq!(d.pending(), 0);
        Ok(frames)
    }

    fn text(fin: bool, payload: &[u8]) -> Frame {
        Frame { fin, opcode: Opcode::Text, payload: payload.to_vec() }
    }

    #[test]
    fn rfc_6455s_examples() {
        // §5.7: a single-frame unmasked text message ("Hello")...
        let unmasked = [0x81, 0x05, 0x48, 0x65, 0x6c, 0x6c, 0x6f];
        assert_eq!(decode_all(Role::Client, &unmasked).unwrap(), vec![text(true, b"Hello")]);
        assert_eq!(encode(true, Opcode::Text, b"Hello", None), unmasked);
        // ...a single-frame masked text message...
        let masked = [0x81, 0x85, 0x37, 0xfa, 0x21, 0x3d, 0x7f, 0x9f, 0x4d, 0x51, 0x58];
        assert_eq!(decode_all(Role::Server, &masked).unwrap(), vec![text(true, b"Hello")]);
        assert_eq!(encode(true, Opcode::Text, b"Hello", Some([0x37, 0xfa, 0x21, 0x3d])), masked);
        // ...a fragmented unmasked text message...
        let fragmented = [0x01, 0x03, 0x48, 0x65, 0x6c, 0x80, 0x02, 0x6c, 0x6f];
        let frames = decode_all(Role::Client, &fragmented).unwrap();
        assert_eq!(
            frames,
            vec![text(false, b"Hel"), Frame { fin: true, opcode: Opcode::Continuation, payload: b"lo".to_vec() }]
        );
        let mut a = Assembler::new(usize::MAX);
        assert_eq!(a.push(frames[0].clone()).unwrap(), None);
        assert!(a.in_message());
        assert_eq!(a.push(frames[1].clone()).unwrap(), Some(WsMessage::Text("Hello".into())));
        // ...an unmasked ping and its masked pong, both with "Hello"...
        let ping = [0x89, 0x05, 0x48, 0x65, 0x6c, 0x6c, 0x6f];
        assert_eq!(decode_all(Role::Client, &ping).unwrap()[0].opcode, Opcode::Ping);
        let pong = [0x8a, 0x85, 0x37, 0xfa, 0x21, 0x3d, 0x7f, 0x9f, 0x4d, 0x51, 0x58];
        assert_eq!(
            decode_all(Role::Server, &pong).unwrap(),
            vec![Frame { fin: true, opcode: Opcode::Pong, payload: b"Hello".to_vec() }]
        );
        // ...256 bytes and 64 KiB of binary in a single unmasked frame.
        let b256 = encode(true, Opcode::Binary, &[7; 256], None);
        assert_eq!(&b256[..4], &[0x82, 0x7E, 0x01, 0x00]);
        let b64k = encode(true, Opcode::Binary, &vec![7; 65536], None);
        assert_eq!(&b64k[..10], &[0x82, 0x7F, 0, 0, 0, 0, 0, 1, 0, 0]);
        let frames = decode_all(Role::Client, &[b256, b64k].concat()).unwrap();
        assert_eq!((frames[0].payload.len(), frames[1].payload.len()), (256, 65536));
    }

    #[test]
    fn frames_come_whole_whatever_the_parts_they_arrive_in() {
        let mut wire = Vec::new();
        for (i, n) in [0usize, 1, 125, 126, 127, 65535, 65536, 70000].into_iter().enumerate() {
            let payload: Vec<u8> = (0..n).map(|j| (i + j) as u8).collect();
            wire.extend(encode(true, Opcode::Binary, &payload, Some([1, 2, 3, (i * 40) as u8])));
        }
        for step in [1usize, 3, 7, 1000, 100_000] {
            let mut d = Decoder::new(Role::Server, usize::MAX);
            let mut got = Vec::new();
            for part in wire.chunks(step) {
                d.push(part);
                while let Some(f) = d.next_frame().unwrap() {
                    got.push(f.payload);
                }
            }
            let lengths: Vec<usize> = got.iter().map(Vec::len).collect();
            assert_eq!(lengths, [0, 1, 125, 126, 127, 65535, 65536, 70000], "parts of {step}");
            assert!(got[6].iter().enumerate().all(|(j, &b)| b == (6 + j) as u8));
        }
    }

    #[test]
    fn broken_frames_fail_with_1002() {
        let protocol = |bytes: &[u8], role: Role| {
            let e = decode_all(role, bytes).unwrap_err();
            assert_eq!(e.code, codes::PROTOCOL_ERROR, "{bytes:x?}: {e}");
        };
        // A reserved bit (Autobahn 3.x), reserved opcodes (4.x), a masked frame to a client, an unmasked one to a
        // server.
        for rsv in [0x40, 0x20, 0x10] {
            protocol(&[0x81 | rsv, 0x00], Role::Client);
        }
        for opcode in [3u8, 4, 5, 6, 7, 0xB, 0xC, 0xD, 0xE, 0xF] {
            protocol(&[0x80 | opcode, 0x00], Role::Client);
        }
        protocol(&[0x81, 0x80, 1, 2, 3, 4], Role::Client);
        protocol(&[0x81, 0x00], Role::Server);
        // Control frames fragmented or over 125 bytes (2.5, 5.1).
        protocol(&[0x09, 0x00], Role::Client);
        protocol(&encode(true, Opcode::Ping, &[0; 126], None), Role::Client);
        // A 64-bit length with its top bit set.
        protocol(&[0x82, 0x7F, 0x80, 0, 0, 0, 0, 0, 0, 0], Role::Client);
        // (a ping of 125 bytes is fine)
        assert_eq!(
            decode_all(Role::Client, &encode(true, Opcode::Ping, &[1; 125], None)).unwrap()[0].payload.len(),
            125
        );
    }

    #[test]
    fn oversized_frames_and_messages_fail_with_1009_before_their_payload_comes() {
        let mut d = Decoder::new(Role::Client, 1000);
        d.push(&[0x82, 0x7E, 0x03, 0xE9]); // 1001 bytes announced, none of them here yet
        assert_eq!(d.next_frame().unwrap_err().code, codes::TOO_BIG);
        let mut a = Assembler::new(10);
        assert_eq!(a.push(Frame { fin: false, opcode: Opcode::Binary, payload: vec![0; 6] }).unwrap(), None);
        let e = a.push(Frame { fin: true, opcode: Opcode::Continuation, payload: vec![0; 5] }).unwrap_err();
        assert_eq!(e.code, codes::TOO_BIG);
        let mut a = Assembler::new(10);
        assert!(a.push(Frame { fin: true, opcode: Opcode::Binary, payload: vec![0; 10] }).unwrap().is_some());
    }

    #[test]
    fn fragments_out_of_order_fail_with_1002() {
        let mut a = Assembler::new(usize::MAX);
        let cont = |fin| Frame { fin, opcode: Opcode::Continuation, payload: b"x".to_vec() };
        assert_eq!(a.push(cont(true)).unwrap_err().code, codes::PROTOCOL_ERROR);
        let mut a = Assembler::new(usize::MAX);
        a.push(text(false, b"a")).unwrap();
        assert_eq!(a.push(text(true, b"b")).unwrap_err().code, codes::PROTOCOL_ERROR);
        // (a binary message of many fragments, empty ones among them)
        let mut a = Assembler::new(usize::MAX);
        let b = |fin, opcode, p: &[u8]| Frame { fin, opcode, payload: p.to_vec() };
        assert_eq!(a.push(b(false, Opcode::Binary, b"")).unwrap(), None);
        assert_eq!(a.push(b(false, Opcode::Continuation, b"ab")).unwrap(), None);
        assert_eq!(a.push(b(false, Opcode::Continuation, b"")).unwrap(), None);
        assert_eq!(a.push(b(true, Opcode::Continuation, b"c")).unwrap(), Some(WsMessage::Binary(b"abc".to_vec())));
        assert!(!a.in_message());
    }

    #[test]
    fn texts_are_utf8_checked_as_their_fragments_come() {
        // Autobahn 6.2: valid UTF-8 split at every byte ("Hello-µ@ßöäüàá-UTF-8!!").
        let hello = "Hello-\u{b5}@\u{df}\u{f6}\u{e4}\u{fc}\u{e0}\u{e1}-UTF-8!!".as_bytes();
        for cut in 0..hello.len() {
            let mut a = Assembler::new(usize::MAX);
            assert_eq!(a.push(text(false, &hello[..cut])).unwrap(), None, "cut at {cut}");
            let m = a.push(Frame { fin: true, opcode: Opcode::Continuation, payload: hello[cut..].to_vec() });
            assert_eq!(m.unwrap(), Some(WsMessage::Text(String::from_utf8(hello.to_vec()).unwrap())));
        }
        // Autobahn 6.3/6.4: an invalid sequence fails as soon as it is seen, before the message ends (the
        // fragment "κόσμε" then an invalid code point, then more).
        let bad = [0xce, 0xba, 0xe1, 0xbd, 0xb9, 0xcf, 0x83, 0xce, 0xbc, 0xce, 0xb5, 0xf4, 0x90, 0x80, 0x80];
        let mut a = Assembler::new(usize::MAX);
        assert_eq!(a.push(text(false, &bad)).unwrap_err().code, codes::NOT_CONSISTENT);
        // A character cut at the message's end, surrogates, overlong forms, a stray continuation byte.
        for bytes in [
            &[0xce][..],
            &[0xed, 0xa0, 0x80],
            &[0xc0, 0xaf],
            &[0xe0, 0x80, 0xaf],
            &[0x80],
            &[0xf8, 0x88, 0x80, 0x80, 0x80],
        ] {
            let mut a = Assembler::new(usize::MAX);
            assert_eq!(a.push(text(true, bytes)).unwrap_err().code, codes::NOT_CONSISTENT, "{bytes:x?}");
        }
        // (a cut character that the next fragment completes is fine; one that it doesn't fails there)
        let mut a = Assembler::new(usize::MAX);
        a.push(text(false, &[0xe2, 0x82])).unwrap();
        assert_eq!(
            a.push(Frame { fin: true, opcode: Opcode::Continuation, payload: vec![0xac] }).unwrap(),
            Some(WsMessage::Text("\u{20ac}".into()))
        );
        let mut a = Assembler::new(usize::MAX);
        a.push(text(false, &[0xe2, 0x82])).unwrap();
        assert!(a.push(Frame { fin: false, opcode: Opcode::Continuation, payload: vec![0x41] }).is_err());
    }

    #[test]
    fn close_frames_codes_and_reasons() {
        assert_eq!(parse_close(&[]).unwrap(), WsClose { code: None, reason: String::new() });
        assert_eq!(parse_close(&[0x03, 0xE8]).unwrap(), WsClose { code: Some(1000), reason: String::new() });
        assert_eq!(
            parse_close(&close_payload(Some(4000), "bye")).unwrap(),
            WsClose { code: Some(4000), reason: "bye".into() }
        );
        assert_eq!(parse_close(&[0x03]).unwrap_err().code, codes::PROTOCOL_ERROR);
        // Autobahn 7.7 (valid) and 7.9 (invalid) codes.
        for code in [1000u16, 1001, 1002, 1003, 1007, 1008, 1009, 1010, 1011, 1012, 1013, 1014, 3000, 3999, 4000, 4999]
        {
            assert!(parse_close(&code.to_be_bytes()).is_ok(), "{code}");
        }
        for code in [0u16, 999, 1004, 1005, 1006, 1015, 1016, 1100, 2000, 2999, 5000, 65535] {
            assert_eq!(parse_close(&code.to_be_bytes()).unwrap_err().code, codes::PROTOCOL_ERROR, "{code}");
        }
        // A reason that isn't UTF-8 (7.5.1).
        assert_eq!(parse_close(&[0x03, 0xE8, 0xce, 0xba, 0xe1, 0xbd]).unwrap_err().code, codes::NOT_CONSISTENT);
        // A reason cut to 123 bytes on a character's boundary.
        let long = "é".repeat(100);
        let p = close_payload(Some(1000), &long);
        assert_eq!(p.len(), 2 + 122);
        assert!(parse_close(&p).is_ok());
        assert_eq!(close_payload(None, "ignored"), Vec::<u8>::new());
    }
}
