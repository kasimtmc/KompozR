//! An exchange's answer gathered whole (what the image loader and a manifest's read want): [`http_collect`].

use super::{HttpError, HttpExchange, HttpHead, HttpRequest, http_execute};

/// An answer gathered: its head and (the first `limit` bytes of) its body.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct HttpCollected {
    pub head: HttpHead,
    pub body: Vec<u8>,
    /// More came than `limit` (the exchange ended there).
    pub truncated: bool,
}

struct Collect<'c> {
    answer: HttpCollected,
    limit: usize,
    cancelled: &'c dyn Fn() -> bool,
}

impl HttpExchange for Collect<'_> {
    fn on_head(&mut self, head: &HttpHead) -> bool {
        self.answer.head = head.clone();
        self.limit > 0
    }

    fn on_data(&mut self, bytes: &[u8]) -> bool {
        let room = self.limit - self.answer.body.len();
        let kept = bytes.len().min(room);
        self.answer.body.extend_from_slice(&bytes[..kept]);
        if kept < bytes.len() || self.answer.body.len() == self.limit {
            self.answer.truncated = kept < bytes.len();
            return false;
        }
        true
    }

    fn cancelled(&self) -> bool {
        (self.cancelled)()
    }
}

/// `request` through [`http_execute`], its answer gathered: the head and the body's first `limit` bytes (the
/// exchange ends once that much came), whatever the status; given up when `cancelled` says so.
pub fn http_collect(
    request: HttpRequest<'_>,
    limit: usize,
    cancelled: &dyn Fn() -> bool,
) -> Result<HttpCollected, HttpError> {
    let mut collect = Collect { answer: HttpCollected::default(), limit, cancelled };
    http_execute(request, &mut collect)?;
    Ok(collect.answer)
}
