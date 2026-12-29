//! The event stream's parser, by the WHATWG HTML standard's rules ("Interpreting an event stream", section 9.2.6),
//! fed the body as it arrives in parts of any size:
//!
//! - the stream is UTF-8 (whatever its `Content-Type` says), a leading BOM dropped, bytes that aren't UTF-8
//!   replaced; lines end with CRLF, LF or CR (a CRLF split between two parts is one line end);
//! - a blank line dispatches the event; a line starting with `:` is a comment; else the field's name is what is
//!   before the first `:` (the whole line without one) and its value what is after, one leading space dropped;
//! - `data` adds its value and a line feed to the data buffer, `event` sets the type, `id` sets the last event ID
//!   buffer (not where the value has a NUL), `retry` sets the reconnection time where its value is only ASCII
//!   digits; other fields are ignored;
//! - dispatching sets the stream's last event ID (what a reconnection sends as `Last-Event-ID`), and makes an event
//!   where the data buffer isn't empty (its last line feed dropped); the buffers are then emptied but the last event
//!   ID's;
//! - at the end of the stream an event not ended by a blank line is dropped.
//!
//! What Ktor adds: a block without data still makes an event where it had comments or a `retry` (a comment event,
//! a retry event: shown where the config asks), and each event carries its comments and its `retry`.

use super::event::ServerSentEvent;

/// The byte order mark a stream may start with, in UTF-8.
const BOM: &[u8] = b"\xEF\xBB\xBF";

/// The parser of one stream and its reconnections (the last event ID and the reconnection time are kept across
/// them; [`restart`](Self::restart) starts a new stream).
#[derive(Debug, Default)]
pub(crate) struct EventParser {
    /// The line being read, its bytes.
    line: Vec<u8>,
    /// The last byte was a CR: an LF right after it ends no other line.
    after_cr: bool,
    /// A line was read since the stream started (a BOM only at its very start).
    started: bool,
    /// The data buffer, and whether it is empty in the standard's terms (a `data:` line of an empty value makes it
    /// a line feed).
    data: String,
    has_data: bool,
    /// The event type buffer.
    event_type: String,
    /// The last event ID buffer, and the stream's last event ID (what dispatching set).
    id_buffer: String,
    last_event_id: String,
    /// The event's `retry` and comments (Ktor's).
    retry: Option<u64>,
    comments: Option<String>,
    /// The reconnection time the server asked for last (milliseconds).
    reconnection_time: Option<u64>,
    /// Events dispatched since the stream (re)started.
    dispatched: u64,
}

impl EventParser {
    pub(crate) fn new() -> EventParser {
        EventParser::default()
    }

    /// The stream's last event ID: what a reconnection sends as `Last-Event-ID` (none where it is empty).
    pub(crate) fn last_event_id(&self) -> &str {
        &self.last_event_id
    }

    /// The reconnection time the server asked for last, in milliseconds.
    pub(crate) fn reconnection_time(&self) -> Option<u64> {
        self.reconnection_time
    }

    /// How many events were dispatched (shown or not) since the stream (re)started.
    pub(crate) fn dispatched(&self) -> u64 {
        self.dispatched
    }

    /// A new stream (a reconnection): what was pending dropped, the last event ID and the reconnection time kept.
    pub(crate) fn restart(&mut self) {
        let last_event_id = std::mem::take(&mut self.last_event_id);
        let reconnection_time = self.reconnection_time;
        *self =
            EventParser { id_buffer: last_event_id.clone(), last_event_id, reconnection_time, ..EventParser::new() };
    }

    /// The stream ended: an event not ended by a blank line, and a line not ended, dropped.
    pub(crate) fn end(&mut self) {
        self.restart();
    }

    /// `bytes`, the stream's next part, read: the events it ended added to `out`.
    pub(crate) fn push(&mut self, bytes: &[u8], out: &mut Vec<ServerSentEvent>) {
        let mut rest = bytes;
        if self.after_cr && !rest.is_empty() {
            self.after_cr = false;
            if rest[0] == b'\n' {
                rest = &rest[1..];
            }
        }
        while let Some(at) = rest.iter().position(|&b| b == b'\r' || b == b'\n') {
            self.line.extend_from_slice(&rest[..at]);
            let line = std::mem::take(&mut self.line);
            self.line_ended(&line, out);
            self.line = line;
            self.line.clear();
            if rest[at] == b'\r' {
                match rest.get(at + 1) {
                    Some(b'\n') => rest = &rest[at + 2..],
                    Some(_) => rest = &rest[at + 1..],
                    None => {
                        self.after_cr = true;
                        rest = &[];
                    }
                }
            } else {
                rest = &rest[at + 1..];
            }
        }
        self.line.extend_from_slice(rest);
    }

    /// A whole line, its end not in it.
    fn line_ended(&mut self, line: &[u8], out: &mut Vec<ServerSentEvent>) {
        let line = if self.started { line } else { line.strip_prefix(BOM).unwrap_or(line) };
        self.started = true;
        if line.is_empty() {
            self.dispatch(out);
            return;
        }
        let line = String::from_utf8_lossy(line);
        if let Some(comment) = line.strip_prefix(':') {
            let comment = comment.strip_prefix(' ').unwrap_or(comment);
            match &mut self.comments {
                Some(c) => {
                    c.push('\n');
                    c.push_str(comment);
                }
                None => self.comments = Some(comment.to_string()),
            }
            return;
        }
        let (field, value) = match line.split_once(':') {
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (&*line, ""),
        };
        match field {
            "event" => self.event_type = value.to_string(),
            "data" => {
                self.data.push_str(value);
                self.data.push('\n');
                self.has_data = true;
            }
            "id" => {
                if !value.contains('\0') {
                    self.id_buffer = value.to_string();
                }
            }
            "retry" => {
                if !value.is_empty()
                    && value.bytes().all(|b| b.is_ascii_digit())
                    && let Ok(millis) = value.parse::<u64>()
                {
                    self.reconnection_time = Some(millis);
                    self.retry = Some(millis);
                }
            }
            _ => {}
        }
    }

    /// A blank line: the event dispatched.
    fn dispatch(&mut self, out: &mut Vec<ServerSentEvent>) {
        self.last_event_id = self.id_buffer.clone();
        let event_type = std::mem::take(&mut self.event_type);
        let retry = self.retry.take();
        let comments = self.comments.take();
        let has_data = std::mem::replace(&mut self.has_data, false);
        let mut data = std::mem::take(&mut self.data);
        if has_data {
            data.pop();
            out.push(ServerSentEvent {
                data: Some(data),
                event: Some(event_type).filter(|t| !t.is_empty()),
                id: Some(self.last_event_id.clone()).filter(|i| !i.is_empty()),
                retry,
                comments,
            });
        } else if retry.is_some() || comments.is_some() {
            out.push(ServerSentEvent { data: None, event: None, id: None, retry, comments });
        } else {
            return;
        }
        self.dispatched += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(data: &str) -> ServerSentEvent {
        ServerSentEvent { data: Some(data.into()), ..ServerSentEvent::default() }
    }

    /// `stream`'s events, fed whole.
    fn parse(stream: &[u8]) -> Vec<ServerSentEvent> {
        let mut p = EventParser::new();
        let mut out = Vec::new();
        p.push(stream, &mut out);
        out
    }

    /// `stream`'s events fed in every split of two parts, and byte by byte: each the same as fed whole.
    fn parse_split(stream: &[u8]) -> Vec<ServerSentEvent> {
        let whole = parse(stream);
        for at in 0..=stream.len() {
            let mut p = EventParser::new();
            let mut out = Vec::new();
            p.push(&stream[..at], &mut out);
            p.push(&stream[at..], &mut out);
            assert_eq!(out, whole, "split at {at}");
        }
        let mut p = EventParser::new();
        let mut out = Vec::new();
        for b in stream {
            p.push(std::slice::from_ref(b), &mut out);
        }
        assert_eq!(out, whole, "byte by byte");
        whole
    }

    #[test]
    fn the_standards_examples() {
        // (the WHATWG's: a stock ticker's lines; then three events, the second's id reset)
        assert_eq!(parse_split(b"data: YHOO\ndata: +2\ndata: 10\n\n"), vec![event("YHOO\n+2\n10")]);
        let mut p = EventParser::new();
        let mut out = Vec::new();
        p.push(
            b": test stream\n\ndata: first event\nid: 1\n\ndata:second event\nid\n\ndata:  third event\n\n",
            &mut out,
        );
        assert_eq!(
            out,
            vec![
                ServerSentEvent { comments: Some("test stream".into()), ..Default::default() },
                ServerSentEvent { data: Some("first event".into()), id: Some("1".into()), ..Default::default() },
                event("second event"),
                event(" third event"),
            ]
        );
        assert_eq!(p.last_event_id(), "");
        // (two events, the first's data an empty line; the last block not ended is dropped)
        assert_eq!(parse_split(b"data\n\ndata\ndata\n\ndata:"), vec![event(""), event("\n")]);
        // (a space after the colon is dropped once: the two events are the same)
        assert_eq!(parse_split(b"data:test\n\ndata: test\n\n"), vec![event("test"), event("test")]);
    }

    #[test]
    fn line_ends_cr_lf_and_crlf() {
        let expected = vec![
            ServerSentEvent { data: Some("a\nb".into()), event: Some("x".into()), ..Default::default() },
            event("c"),
        ];
        assert_eq!(parse_split(b"event: x\r\ndata: a\r\ndata: b\r\n\r\ndata: c\r\n\r\n"), expected);
        assert_eq!(parse_split(b"event: x\rdata: a\rdata: b\r\rdata: c\r\r"), expected);
        assert_eq!(parse_split(b"event: x\ndata: a\rdata: b\r\n\ndata: c\n\r"), expected);
        // (CR LF is one end, LF CR two)
        assert_eq!(parse_split(b"data: a\r\n\r\n"), vec![event("a")]);
        assert_eq!(parse_split(b"data: a\n\r"), vec![event("a")]);
    }

    #[test]
    fn a_bom_only_at_the_start() {
        assert_eq!(parse_split(b"\xEF\xBB\xBFdata: a\n\n"), vec![event("a")]);
        // (a second BOM is part of the field's name: no data field)
        assert_eq!(parse_split(b"\xEF\xBB\xBF\xEF\xBB\xBFdata: a\n\n"), vec![]);
        assert_eq!(parse_split(b"data: a\n\n\xEF\xBB\xBFdata: b\n\n"), vec![event("a")]);
    }

    #[test]
    fn utf8_split_across_parts_and_bad_bytes_replaced() {
        assert_eq!(parse_split("data: çağrı ✓\n\n".as_bytes()), vec![event("çağrı ✓")]);
        assert_eq!(parse_split(b"data: a\xFFb\n\n"), vec![event("a\u{FFFD}b")]);
    }

    #[test]
    fn fields_ids_and_retry() {
        let mut p = EventParser::new();
        let mut out = Vec::new();
        p.push(b"id: 7\nevent: tick\nretry: 1500\nunknown: x\ndata: 1\n\ndata: 2\n\n", &mut out);
        assert_eq!(
            out,
            vec![
                ServerSentEvent {
                    data: Some("1".into()),
                    event: Some("tick".into()),
                    id: Some("7".into()),
                    retry: Some(1500),
                    comments: None
                },
                // (the type is the event's own; the last event ID stays)
                ServerSentEvent { data: Some("2".into()), id: Some("7".into()), ..Default::default() },
            ]
        );
        assert_eq!((p.last_event_id(), p.reconnection_time()), ("7", Some(1500)));
        // (retry only of ASCII digits; an id with a NUL ignored; `id` alone empties it)
        out.clear();
        p.push(b"retry: 12a\nretry: -5\nretry: +5\nretry:\nretry: 1 \nid: a\0b\ndata: x\n\n", &mut out);
        assert_eq!(out[0].retry, None);
        assert_eq!(out[0].id.as_deref(), Some("7"));
        assert_eq!(p.reconnection_time(), Some(1500));
        out.clear();
        p.push(b"id\ndata: y\n\n", &mut out);
        assert_eq!((out[0].id.clone(), p.last_event_id()), (None, ""));
        // (a field's name is case-sensitive; a colon in the value kept)
        assert_eq!(parse(b"Data: no\ndata: a:b: c\n\n"), vec![event("a:b: c")]);
    }

    #[test]
    fn comment_and_retry_events() {
        assert_eq!(
            parse_split(b": one\n:two\n:\n\nretry: 10\n\nretry: 20\n: both\n\nid: 3\nevent: only\n\n"),
            vec![
                ServerSentEvent { comments: Some("one\ntwo\n".into()), ..Default::default() },
                ServerSentEvent { retry: Some(10), ..Default::default() },
                ServerSentEvent { retry: Some(20), comments: Some("both".into()), ..Default::default() },
            ]
        );
        // (a data event keeps its comments)
        assert_eq!(
            parse(b": c\ndata: d\n\n"),
            vec![ServerSentEvent { data: Some("d".into()), comments: Some("c".into()), ..Default::default() }]
        );
    }

    #[test]
    fn an_id_counts_once_its_event_is_dispatched() {
        let mut p = EventParser::new();
        let mut out = Vec::new();
        p.push(b"id: 1\ndata: a\n\nid: 2\ndata: b", &mut out);
        assert_eq!(p.last_event_id(), "1");
        // (the stream ended in the event: it and its id dropped; the reconnection's stream starts afresh)
        p.end();
        p.push(b"data: c\n\n", &mut out);
        assert_eq!(out.iter().map(|e| e.id.as_deref()).collect::<Vec<_>>(), vec![Some("1"), Some("1")]);
        assert_eq!(p.last_event_id(), "1");
        // (an id dispatched with no data still counts)
        p.push(b"id: 9\n\n", &mut out);
        assert_eq!((out.len(), p.last_event_id()), (2, "9"));
    }

    #[test]
    fn a_restart_drops_what_was_pending() {
        let mut p = EventParser::new();
        let mut out = Vec::new();
        p.push(b"data: lost\r", &mut out);
        p.restart();
        // (the new stream starts afresh: no CR before it, its BOM dropped)
        p.push(b"\xEF\xBB\xBFdata: kept\n\n", &mut out);
        assert_eq!(out, vec![event("kept")]);
        assert_eq!(p.dispatched(), 1);
    }

    #[test]
    fn the_wire_text_of_an_event() {
        let e = ServerSentEvent::new(
            Some("a\nb".into()),
            Some("tick".into()),
            Some("4".into()),
            Some(100),
            Some("note".into()),
        );
        assert_eq!(e.to_string(), "data: a\r\ndata: b\r\nevent: tick\r\nid: 4\r\nretry: 100\r\n: note\r\n");
        assert_eq!(parse(format!("{e}\r\n").as_bytes()), vec![e]);
    }
}
