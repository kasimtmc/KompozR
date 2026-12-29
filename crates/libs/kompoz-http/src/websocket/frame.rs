//! A WebSocket's frames (Ktor's `io.ktor.websocket`): [`Frame`] and its [`FrameType`], a close's [`CloseReason`] and
//! its [`CloseReasonCodes`].
//!
//! The connections deliver whole messages (a message's fragments put together: every frame is final), and keep their
//! pings and pongs and the close handshake themselves, so a session's `incoming` has only texts and binaries.

use std::fmt;

/// A frame's kind (Ktor's `FrameType`).
///
/// Kotlin: `FrameType`
#[allow(clippy::upper_case_acronyms)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FrameType {
    /// A text, UTF-8.
    TEXT,
    /// Bytes.
    BINARY,
    /// The close handshake's: a code and a reason.
    CLOSE,
    /// A ping (its pong answered by the connection).
    PING,
    /// A ping's answer.
    PONG,
}

impl FrameType {
    /// Whether it is a control frame (Ktor's `controlFrame`): a close, a ping, a pong.
    pub fn control_frame(self) -> bool {
        matches!(self, FrameType::CLOSE | FrameType::PING | FrameType::PONG)
    }

    /// Its opcode (RFC 6455 §5.2; Ktor's `opcode`).
    pub fn opcode(self) -> u8 {
        match self {
            FrameType::TEXT => 1,
            FrameType::BINARY => 2,
            FrameType::CLOSE => 8,
            FrameType::PING => 9,
            FrameType::PONG => 10,
        }
    }

    /// The kind of `opcode`, if it is one (Ktor's `FrameType.get(opcode)`).
    pub fn get(opcode: u8) -> Option<FrameType> {
        match opcode {
            1 => Some(FrameType::TEXT),
            2 => Some(FrameType::BINARY),
            8 => Some(FrameType::CLOSE),
            9 => Some(FrameType::PING),
            10 => Some(FrameType::PONG),
            _ => None,
        }
    }
}

/// A WebSocket frame (Ktor's `Frame`): a text, bytes, a close with its reason, a ping or a pong. Made of a text or
/// bytes (`Frame::from("hello")`, `Frame::from(bytes)`), read as text or bytes ([`read_text`](Self::read_text),
/// [`read_bytes`](Self::read_bytes)), a close's reason read ([`read_reason`](Self::read_reason)).
///
/// Sent by a session: a text and bytes go as a message, a close starts the close handshake; pings and pongs are the
/// connection's own (it pings as `ping_interval_millis` says and answers the server's), so one sent is dropped.
///
/// Kotlin: `Frame`
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Frame {
    /// A text (Ktor's `Frame.Text(text)`).
    Text(String),
    /// Bytes (Ktor's `Frame.Binary(fin, data)`).
    Binary(Vec<u8>),
    /// A close, with its reason where it has one (Ktor's `Frame.Close(reason)`, `Frame.Close()`).
    Close(Option<CloseReason>),
    /// A ping's payload (Ktor's `Frame.Ping(data)`).
    Ping(Vec<u8>),
    /// A pong's payload (Ktor's `Frame.Pong(data)`).
    Pong(Vec<u8>),
}

impl Frame {
    /// Its kind (Ktor's `frameType`).
    pub fn frame_type(&self) -> FrameType {
        match self {
            Frame::Text(_) => FrameType::TEXT,
            Frame::Binary(_) => FrameType::BINARY,
            Frame::Close(_) => FrameType::CLOSE,
            Frame::Ping(_) => FrameType::PING,
            Frame::Pong(_) => FrameType::PONG,
        }
    }

    /// Whether it is a message's last frame (Ktor's `fin`): always, the connections give whole messages.
    pub fn fin(&self) -> bool {
        true
    }

    /// Its payload's bytes (Ktor's `data`): a text's UTF-8, a close's code (big-endian) and reason.
    pub fn data(&self) -> Vec<u8> {
        match self {
            Frame::Text(t) => t.as_bytes().to_vec(),
            Frame::Binary(b) | Frame::Ping(b) | Frame::Pong(b) => b.clone(),
            Frame::Close(None) => Vec::new(),
            Frame::Close(Some(r)) => {
                let mut out = r.code.to_be_bytes().to_vec();
                out.extend_from_slice(r.message.as_bytes());
                out
            }
        }
    }

    /// Its payload as text (Ktor's `Frame.Text.readText()`; another kind's bytes read as UTF-8, a bad sequence
    /// replaced).
    pub fn read_text(&self) -> String {
        match self {
            Frame::Text(t) => t.clone(),
            other => String::from_utf8_lossy(&other.data()).into_owned(),
        }
    }

    /// Its payload's bytes (Ktor's `readBytes()`).
    pub fn read_bytes(&self) -> Vec<u8> {
        self.data()
    }

    /// A close's reason, none for a close without one or another kind (Ktor's `Frame.Close.readReason()`).
    pub fn read_reason(&self) -> Option<CloseReason> {
        match self {
            Frame::Close(r) => r.clone(),
            _ => None,
        }
    }
}

impl fmt::Debug for Frame {
    /// As Ktor writes it: `Frame TEXT (fin=true, buffer len = 5)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Frame {:?} (fin=true, buffer len = {})", self.frame_type(), self.data().len())
    }
}

impl fmt::Display for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl From<&str> for Frame {
    /// A text frame.
    fn from(text: &str) -> Frame {
        Frame::Text(text.to_string())
    }
}

impl From<String> for Frame {
    /// A text frame.
    fn from(text: String) -> Frame {
        Frame::Text(text)
    }
}

impl From<&String> for Frame {
    /// A text frame.
    fn from(text: &String) -> Frame {
        Frame::Text(text.clone())
    }
}

impl From<Vec<u8>> for Frame {
    /// A binary frame.
    fn from(bytes: Vec<u8>) -> Frame {
        Frame::Binary(bytes)
    }
}

impl From<&[u8]> for Frame {
    /// A binary frame.
    fn from(bytes: &[u8]) -> Frame {
        Frame::Binary(bytes.to_vec())
    }
}

impl From<CloseReason> for Frame {
    /// A close frame of `reason`.
    fn from(reason: CloseReason) -> Frame {
        Frame::Close(Some(reason))
    }
}

/// A close's standard codes (Ktor's `CloseReason.Codes`, RFC 6455 §7.4.1 and IANA's registry).
///
/// Kotlin: `CloseReason.Codes`
#[allow(clippy::upper_case_acronyms, non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CloseReasonCodes {
    /// 1000: done.
    NORMAL,
    /// 1001: the end going away (a page left, a server going down).
    GOING_AWAY,
    /// 1002: the protocol broken.
    PROTOCOL_ERROR,
    /// 1003: a kind of data the end can't take.
    CANNOT_ACCEPT,
    /// 1006: the connection ended without a close (never sent; Ktor's `CLOSED_ABNORMALLY`).
    CLOSED_ABNORMALLY,
    /// 1007: a message's data not of its kind (a text that isn't UTF-8).
    NOT_CONSISTENT,
    /// 1008: a message against the end's policy.
    VIOLATED_POLICY,
    /// 1009: a message too big.
    TOO_BIG,
    /// 1010: an extension the client needs, not given.
    NO_EXTENSION,
    /// 1011: the server failed.
    INTERNAL_ERROR,
    /// 1012: the server restarting.
    SERVICE_RESTART,
    /// 1013: the server overloaded: try again later.
    TRY_AGAIN_LATER,
}

impl CloseReasonCodes {
    /// Every code (Ktor's `entries`).
    pub const ENTRIES: [CloseReasonCodes; 12] = [
        CloseReasonCodes::NORMAL,
        CloseReasonCodes::GOING_AWAY,
        CloseReasonCodes::PROTOCOL_ERROR,
        CloseReasonCodes::CANNOT_ACCEPT,
        CloseReasonCodes::CLOSED_ABNORMALLY,
        CloseReasonCodes::NOT_CONSISTENT,
        CloseReasonCodes::VIOLATED_POLICY,
        CloseReasonCodes::TOO_BIG,
        CloseReasonCodes::NO_EXTENSION,
        CloseReasonCodes::INTERNAL_ERROR,
        CloseReasonCodes::SERVICE_RESTART,
        CloseReasonCodes::TRY_AGAIN_LATER,
    ];

    /// Its number (Ktor's `code`).
    pub fn code(self) -> u16 {
        match self {
            CloseReasonCodes::NORMAL => 1000,
            CloseReasonCodes::GOING_AWAY => 1001,
            CloseReasonCodes::PROTOCOL_ERROR => 1002,
            CloseReasonCodes::CANNOT_ACCEPT => 1003,
            CloseReasonCodes::CLOSED_ABNORMALLY => 1006,
            CloseReasonCodes::NOT_CONSISTENT => 1007,
            CloseReasonCodes::VIOLATED_POLICY => 1008,
            CloseReasonCodes::TOO_BIG => 1009,
            CloseReasonCodes::NO_EXTENSION => 1010,
            CloseReasonCodes::INTERNAL_ERROR => 1011,
            CloseReasonCodes::SERVICE_RESTART => 1012,
            CloseReasonCodes::TRY_AGAIN_LATER => 1013,
        }
    }

    /// The code of number `code`, if it is one of these (Ktor's `Codes.byCode(code)`).
    pub fn by_code(code: u16) -> Option<CloseReasonCodes> {
        CloseReasonCodes::ENTRIES.into_iter().find(|c| c.code() == code)
    }
}

impl From<CloseReasonCodes> for u16 {
    fn from(code: CloseReasonCodes) -> u16 {
        code.code()
    }
}

/// Why a WebSocket closed (Ktor's `CloseReason`): its code and its message.
///
/// Kotlin: `CloseReason(code: Short, message: String)`
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct CloseReason {
    /// Its number (1000 …; Ktor's `code`).
    pub code: u16,
    /// What was said (Ktor's `message`).
    pub message: String,
}

impl CloseReason {
    /// A reason of `code` (one of [`CloseReasonCodes`] or a number) and `message` (Ktor's `CloseReason(code,
    /// message)`).
    pub fn new(code: impl Into<u16>, message: impl Into<String>) -> CloseReason {
        CloseReason { code: code.into(), message: message.into() }
    }

    /// Its code, if it is a standard one (Ktor's `knownReason`).
    pub fn known_reason(&self) -> Option<CloseReasonCodes> {
        CloseReasonCodes::by_code(self.code)
    }
}

impl Default for CloseReason {
    /// A normal close with nothing said (what Ktor's `close()` sends).
    fn default() -> CloseReason {
        CloseReason::new(CloseReasonCodes::NORMAL, "")
    }
}

impl fmt::Debug for CloseReason {
    /// As Ktor writes it: `CloseReason(reason=NORMAL, message=bye)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.known_reason() {
            Some(known) => write!(f, "CloseReason(reason={known:?}, message={})", self.message),
            None => write!(f, "CloseReason(reason={}, message={})", self.code, self.message),
        }
    }
}

impl fmt::Display for CloseReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_as_ktor_reads_and_writes_them() {
        let text = Frame::from("héllo");
        assert_eq!(text.frame_type(), FrameType::TEXT);
        assert_eq!(text.read_text(), "héllo");
        assert_eq!(text.read_bytes(), "héllo".as_bytes());
        assert_eq!(format!("{text:?}"), "Frame TEXT (fin=true, buffer len = 6)");
        let close = Frame::from(CloseReason::new(CloseReasonCodes::GOING_AWAY, "bye"));
        assert_eq!(close.data(), [0x03, 0xE9, b'b', b'y', b'e']);
        assert_eq!(close.read_reason(), Some(CloseReason::new(1001u16, "bye")));
        assert!(close.frame_type().control_frame() && !FrameType::BINARY.control_frame());
        assert_eq!(Frame::Close(None).read_reason(), None);
        assert_eq!(FrameType::get(9), Some(FrameType::PING));
        assert_eq!(FrameType::PONG.opcode(), 10);
    }

    #[test]
    fn close_reasons_as_ktor_writes_them() {
        assert_eq!(
            format!("{:?}", CloseReason::new(CloseReasonCodes::NORMAL, "bye")),
            "CloseReason(reason=NORMAL, message=bye)"
        );
        assert_eq!(format!("{}", CloseReason::new(4000u16, "app")), "CloseReason(reason=4000, message=app)");
        assert_eq!(CloseReason::default().known_reason(), Some(CloseReasonCodes::NORMAL));
        assert_eq!(CloseReasonCodes::by_code(1013), Some(CloseReasonCodes::TRY_AGAIN_LATER));
        assert_eq!(CloseReasonCodes::by_code(1005), None);
    }
}
