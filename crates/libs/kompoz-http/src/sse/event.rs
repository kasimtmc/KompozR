//! Events: Ktor's `ServerSentEvent` (`io.ktor.sse`) — an event's data, type, id, the server's reconnection time and
//! its comments — and `TypedServerSentEvent`, one whose data was read as a type.

use std::fmt;

/// An event of a stream (Ktor's `ServerSentEvent`): its `data` (its `data:` lines joined by line feeds), its type
/// (`event:`; none for the default, the standard's `message`), the stream's last event ID as it was dispatched
/// (`id:`; none where it is empty), the reconnection time the server asked for in it (`retry:`, milliseconds) and
/// its comments (lines starting with `:`, joined by line feeds).
///
/// An event without data is a comment event or a retry event (data, type and id none): a stream gives them only
/// where its config shows them (`show_comment_events`, `show_retry_events`).
///
/// Its text ([`Display`](fmt::Display)) is the event as a server writes it (Ktor's `toString()`).
///
/// Kotlin: `ServerSentEvent`
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, kompoz_runtime::KotlinProperties)]
pub struct ServerSentEvent {
    pub data: Option<String>,
    pub event: Option<String>,
    pub id: Option<String>,
    pub retry: Option<u64>,
    pub comments: Option<String>,
}

impl ServerSentEvent {
    /// An event of these fields (Ktor's constructor).
    pub fn new(
        data: Option<String>,
        event: Option<String>,
        id: Option<String>,
        retry: Option<u64>,
        comments: Option<String>,
    ) -> ServerSentEvent {
        ServerSentEvent { data, event, id, retry, comments }
    }

    /// Whether it is a comment event: comments and nothing else.
    pub fn is_comments_event(&self) -> bool {
        self.data.is_none()
            && self.event.is_none()
            && self.id.is_none()
            && self.retry.is_none()
            && self.comments.is_some()
    }

    /// Whether it is a retry event: a reconnection time and nothing else.
    pub fn is_retry_event(&self) -> bool {
        self.data.is_none()
            && self.event.is_none()
            && self.id.is_none()
            && self.retry.is_some()
            && self.comments.is_none()
    }
}

/// `value`'s lines as `name: line` lines, each ended by CRLF (Ktor's `appendField`).
fn write_field(f: &mut fmt::Formatter<'_>, name: &str, value: Option<&str>) -> fmt::Result {
    let Some(value) = value else { return Ok(()) };
    let mut rest = value;
    loop {
        let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
        write!(f, "{name}: {}\r\n", &rest[..end])?;
        if end == rest.len() {
            return Ok(());
        }
        let skip = if rest[end..].starts_with("\r\n") { 2 } else { 1 };
        rest = &rest[end + skip..];
    }
}

impl fmt::Display for ServerSentEvent {
    /// The event as a server writes it (Ktor's `eventToString`): its data, type, id, reconnection time and comments,
    /// each line `name: value` ended by CRLF (a comment's name empty), the blank line after the event not written.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_field(f, "data", self.data.as_deref())?;
        write_field(f, "event", self.event.as_deref())?;
        write_field(f, "id", self.id.as_deref())?;
        write_field(f, "retry", self.retry.map(|r| r.to_string()).as_deref())?;
        write_field(f, "", self.comments.as_deref())
    }
}

/// An event whose data was read as a `T` (Ktor's `TypedServerSentEvent<T>`): what
/// [`ClientSSESession::typed`](super::ClientSSESession::typed) makes of a [`ServerSentEvent`].
///
/// Kotlin: `TypedServerSentEvent`
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TypedServerSentEvent<T> {
    pub data: Option<T>,
    pub event: Option<String>,
    pub id: Option<String>,
    pub retry: Option<u64>,
    pub comments: Option<String>,
}

impl<T> TypedServerSentEvent<T> {
    /// An event of these fields (Ktor's constructor).
    pub fn new(
        data: Option<T>,
        event: Option<String>,
        id: Option<String>,
        retry: Option<u64>,
        comments: Option<String>,
    ) -> TypedServerSentEvent<T> {
        TypedServerSentEvent { data, event, id, retry, comments }
    }
}
