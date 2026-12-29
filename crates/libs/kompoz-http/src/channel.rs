//! Bytes read as they come: Ktor's `ByteReadChannel` (`io.ktor.utils.io`). A response's body streamed from the
//! engine's worker through a bounded pipe (four parts of 64 KiB: the worker waits while the reader is behind), or
//! bytes held whole; read in a coroutine (`read_available`, `read_remaining`, `read_fully`, `copy_to`, `discard`),
//! or by a worker sending it as a request's body.
//!
//! Dropping the channel (or [`cancel`](ByteReadChannel::cancel)) tells the writer no more is wanted: the engine's
//! exchange stops.

use crate::exception::HttpException;
use std::collections::VecDeque;
use std::fmt;
use std::future::poll_fn;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

/// How many parts a pipe holds before its writer waits (Ktor's channel buffers a few parts too).
pub(crate) const PIPE_PARTS: usize = 4;
/// The size of a part an engine hands over at most (what `read_available` reads at a time by default).
pub const PART_SIZE: usize = 64 * 1024;

/// What a pipe between a writer and a channel holds.
#[derive(Default)]
struct PipeState {
    parts: VecDeque<Vec<u8>>,
    /// How much of the front part was read.
    front: usize,
    /// The writer is done: Ok at the end, or why it failed.
    end: Option<Result<(), HttpException>>,
    /// The reader waiting for a part.
    reader: Option<Waker>,
    /// A coroutine writing, waiting for room.
    writer: Option<Waker>,
    /// The reader is gone: no more is wanted.
    reader_gone: bool,
    /// What asks a pulling writer for more when the reader waits on an empty pipe (the web's fetch reader), and
    /// whether it was asked since its last part.
    demand: Option<Arc<dyn Fn() + Send + Sync>>,
    demanded: bool,
}

struct Pipe {
    state: Mutex<PipeState>,
    /// The writer waiting for room, a worker reading it blocking.
    changed: Condvar,
}

impl Pipe {
    fn lock(&self) -> MutexGuard<'_, PipeState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The pipe's guard let go, and whoever writes told there may be room (or no reader).
    fn release(&self, mut s: MutexGuard<'_, PipeState>) {
        let writer = s.writer.take();
        drop(s);
        self.changed.notify_all();
        if let Some(w) = writer {
            w.wake();
        }
    }
}

/// What a channel's reads are watched by (`onDownload`'s progress, `Logging`'s body): each part read, then the end.
pub(crate) enum Tap<'a> {
    Data(&'a [u8]),
    End,
}

pub(crate) type TapFn = Box<dyn FnMut(Tap<'_>) + Send>;

enum Source {
    Bytes { bytes: Arc<[u8]>, at: usize },
    Pipe(Arc<Pipe>),
}

/// Bytes read as they come (Ktor's `ByteReadChannel`): a streamed response's body, a request body sent from one.
///
/// Kotlin: `ByteReadChannel`
pub struct ByteReadChannel {
    source: Source,
    taps: Vec<TapFn>,
    ended: bool,
    total: u64,
}

impl ByteReadChannel {
    /// A channel of `bytes`, closed after them (Ktor's `ByteReadChannel(content: ByteArray)`).
    pub fn new(bytes: impl Into<Arc<[u8]>>) -> ByteReadChannel {
        ByteReadChannel {
            source: Source::Bytes { bytes: bytes.into(), at: 0 },
            taps: Vec::new(),
            ended: false,
            total: 0,
        }
    }

    /// An empty one, closed (Ktor's `ByteReadChannel.Empty`).
    pub fn empty() -> ByteReadChannel {
        ByteReadChannel::new(Vec::new())
    }

    /// A pipe: its writer, and the channel reading what it writes (Ktor's `ByteChannel()`). The writer waits while
    /// four parts aren't read yet.
    pub fn pipe() -> (ByteWriter, ByteReadChannel) {
        let pipe = Arc::new(Pipe { state: Mutex::new(PipeState::default()), changed: Condvar::new() });
        let reader = ByteReadChannel { source: Source::Pipe(pipe.clone()), taps: Vec::new(), ended: false, total: 0 };
        (ByteWriter { pipe, closed: false }, reader)
    }

    /// A pipe whose writer is asked for more by `demand` each time the reader waits on it empty (an engine that
    /// pulls its parts, the web's fetch reader): the writer never waits.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(crate) fn pulled(demand: Arc<dyn Fn() + Send + Sync>) -> (ByteWriter, ByteReadChannel) {
        let (w, r) = ByteReadChannel::pipe();
        w.pipe.lock().demand = Some(demand);
        (w, r)
    }

    /// `tap` told each part read and the end.
    pub(crate) fn tap(&mut self, tap: TapFn) {
        self.taps.push(tap);
    }

    /// How many bytes can be read now without waiting (Ktor's `availableForRead`).
    pub fn available_for_read(&self) -> usize {
        match &self.source {
            Source::Bytes { bytes, at } => bytes.len() - at,
            Source::Pipe(p) => {
                let s = p.lock();
                s.parts.iter().map(Vec::len).sum::<usize>() - s.front
            }
        }
    }

    /// Whether everything was read and the writer is done (Ktor's `isClosedForRead`).
    pub fn is_closed_for_read(&self) -> bool {
        match &self.source {
            Source::Bytes { bytes, at } => *at >= bytes.len(),
            Source::Pipe(p) => {
                let s = p.lock();
                s.parts.is_empty() && s.end.is_some()
            }
        }
    }

    /// How many bytes were read so far (Ktor's `totalBytesRead`).
    pub fn total_bytes_read(&self) -> u64 {
        self.total
    }

    /// No more is wanted (Ktor's `cancel()`): the writer is told, what is left dropped.
    pub fn cancel(&mut self) {
        if let Source::Pipe(p) = &self.source {
            let mut s = p.lock();
            s.reader_gone = true;
            s.parts.clear();
            p.release(s);
        }
    }

    /// Up to `max` bytes, waiting until there is one (Ktor's `readAvailable`); none at the end. An error where the
    /// writer failed (the connection dropped).
    pub async fn read_available(&mut self, max: usize) -> Result<Option<Vec<u8>>, HttpException> {
        poll_fn(|cx| self.poll_part(cx, max.max(1))).await
    }

    /// Everything left, up to `limit` bytes (Ktor's `readRemaining(limit)`).
    pub async fn read_remaining(&mut self, limit: usize) -> Result<Vec<u8>, HttpException> {
        let mut out = Vec::new();
        while out.len() < limit {
            match self.read_available((limit - out.len()).min(PART_SIZE)).await? {
                Some(part) => out.extend_from_slice(&part),
                None => break,
            }
        }
        Ok(out)
    }

    /// `buffer` filled (Ktor's `readFully`); an error where the channel ends first (Ktor's `EOFException`).
    pub async fn read_fully(&mut self, buffer: &mut [u8]) -> Result<(), HttpException> {
        let mut at = 0;
        while at < buffer.len() {
            match self.read_available(buffer.len() - at).await? {
                Some(part) => {
                    buffer[at..at + part.len()].copy_from_slice(&part);
                    at += part.len();
                }
                None => {
                    return Err(HttpException::Io(format!(
                        "Unexpected EOF: expected {} more bytes",
                        buffer.len() - at
                    )));
                }
            }
        }
        Ok(())
    }

    /// Everything left written to `out` (Ktor's `copyTo(OutputStream)`): how many bytes.
    pub async fn copy_to(&mut self, out: &mut dyn std::io::Write) -> Result<u64, HttpException> {
        let mut n = 0;
        while let Some(part) = self.read_available(PART_SIZE).await? {
            out.write_all(&part).map_err(|e| HttpException::Io(e.to_string()))?;
            n += part.len() as u64;
        }
        out.flush().map_err(|e| HttpException::Io(e.to_string()))?;
        Ok(n)
    }

    /// Up to `max` bytes read and dropped (Ktor's `discard(max)`): how many.
    pub async fn discard(&mut self, max: u64) -> Result<u64, HttpException> {
        let mut n = 0;
        while n < max {
            match self.read_available((max - n).min(PART_SIZE as u64) as usize).await? {
                Some(part) => n += part.len() as u64,
                None => break,
            }
        }
        Ok(n)
    }

    fn told(&mut self, part: &[u8]) {
        self.total += part.len() as u64;
        for t in &mut self.taps {
            t(Tap::Data(part));
        }
    }

    fn end(&mut self) {
        if !self.ended {
            self.ended = true;
            for t in &mut self.taps {
                t(Tap::End);
            }
        }
    }

    fn poll_part(&mut self, cx: &mut Context<'_>, max: usize) -> Poll<Result<Option<Vec<u8>>, HttpException>> {
        let pipe = match &mut self.source {
            Source::Bytes { bytes, at } => {
                if *at >= bytes.len() {
                    self.end();
                    return Poll::Ready(Ok(None));
                }
                let n = (bytes.len() - *at).min(max);
                let part = bytes[*at..*at + n].to_vec();
                *at += n;
                self.told(&part);
                return Poll::Ready(Ok(Some(part)));
            }
            Source::Pipe(p) => p.clone(),
        };
        let mut s = pipe.lock();
        if let Some(front) = s.parts.front() {
            let from = s.front;
            let length = front.len();
            let n = (length - from).min(max);
            let part = front[from..from + n].to_vec();
            s.front += n;
            if s.front >= length {
                s.parts.pop_front();
                s.front = 0;
            }
            pipe.release(s);
            self.told(&part);
            return Poll::Ready(Ok(Some(part)));
        }
        match &s.end {
            Some(Ok(())) => {
                drop(s);
                self.end();
                Poll::Ready(Ok(None))
            }
            Some(Err(e)) => Poll::Ready(Err(e.clone())),
            None => {
                s.reader = Some(cx.waker().clone());
                let ask = if s.demanded { None } else { s.demand.clone() };
                s.demanded = true;
                drop(s);
                if let Some(ask) = ask {
                    ask();
                }
                Poll::Pending
            }
        }
    }

    /// Reads into `buffer` on a worker, waiting there for a part (a request body sent from the channel); 0 at the
    /// end.
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    pub(crate) fn read_blocking(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let pipe = match &mut self.source {
            Source::Bytes { bytes, at } => {
                let n = (bytes.len() - *at).min(buffer.len());
                buffer[..n].copy_from_slice(&bytes[*at..*at + n]);
                *at += n;
                let part = buffer[..n].to_vec();
                if n > 0 {
                    self.told(&part);
                } else {
                    self.end();
                }
                return Ok(n);
            }
            Source::Pipe(p) => p.clone(),
        };
        let mut s = pipe.lock();
        loop {
            if let Some(front) = s.parts.front() {
                let from = s.front;
                let length = front.len();
                let n = (length - from).min(buffer.len());
                buffer[..n].copy_from_slice(&front[from..from + n]);
                s.front += n;
                if s.front >= length {
                    s.parts.pop_front();
                    s.front = 0;
                }
                pipe.release(s);
                let part = buffer[..n].to_vec();
                self.told(&part);
                return Ok(n);
            }
            match &s.end {
                Some(Ok(())) => {
                    drop(s);
                    self.end();
                    return Ok(0);
                }
                Some(Err(e)) => return Err(std::io::Error::other(e.to_string())),
                None => {
                    if !s.demanded
                        && let Some(ask) = s.demand.clone()
                    {
                        s.demanded = true;
                        drop(s);
                        ask();
                        s = pipe.lock();
                        continue;
                    }
                    s = pipe.changed.wait(s).unwrap_or_else(|e| e.into_inner());
                }
            }
        }
    }

    /// Whether it holds its bytes whole (none come later): what can be sent again as a retry's body.
    pub(crate) fn whole(&self) -> Option<Arc<[u8]>> {
        match &self.source {
            Source::Bytes { bytes, at: 0 } => Some(bytes.clone()),
            _ => None,
        }
    }
}

impl Drop for ByteReadChannel {
    fn drop(&mut self) {
        if let Source::Pipe(p) = &self.source {
            let mut s = p.lock();
            if s.end.is_none() {
                s.reader_gone = true;
            }
            p.release(s);
        }
    }
}

impl fmt::Debug for ByteReadChannel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ByteReadChannel(read {} bytes)", self.total)
    }
}

impl From<Vec<u8>> for ByteReadChannel {
    fn from(bytes: Vec<u8>) -> ByteReadChannel {
        ByteReadChannel::new(bytes)
    }
}

impl From<&str> for ByteReadChannel {
    /// A channel of the text's UTF-8 (Ktor's `ByteReadChannel(text)`).
    fn from(text: &str) -> ByteReadChannel {
        ByteReadChannel::new(text.as_bytes().to_vec())
    }
}

/// The writing end of a [`ByteReadChannel::pipe`] (Ktor's `ByteWriteChannel`): what an engine hands a body's parts
/// over by.
pub struct ByteWriter {
    pipe: Arc<Pipe>,
    closed: bool,
}

impl ByteWriter {
    /// `bytes` handed over, waiting on this thread while the reader is four parts behind (a worker's); false where
    /// the reader is gone (no more is wanted).
    pub fn write_blocking(&self, bytes: &[u8]) -> bool {
        if bytes.is_empty() {
            return !self.is_reader_gone();
        }
        let mut s = self.pipe.lock();
        while s.parts.len() >= PIPE_PARTS && !s.reader_gone {
            s = self.pipe.changed.wait(s).unwrap_or_else(|e| e.into_inner());
        }
        self.push(s, bytes)
    }

    /// `bytes` handed over without waiting (a pulling engine's, which writes only what was asked for); false where
    /// the reader is gone.
    pub fn write_now(&self, bytes: &[u8]) -> bool {
        let s = self.pipe.lock();
        self.push(s, bytes)
    }

    /// `bytes` handed over, waiting in the coroutine while the reader is four parts behind; false where the reader is
    /// gone.
    pub async fn write(&self, bytes: &[u8]) -> bool {
        poll_fn(|cx| {
            let mut s = self.pipe.lock();
            if s.reader_gone || s.parts.len() < PIPE_PARTS {
                return Poll::Ready(self.push(s, bytes));
            }
            s.writer = Some(cx.waker().clone());
            Poll::Pending
        })
        .await
    }

    fn push(&self, mut s: MutexGuard<'_, PipeState>, bytes: &[u8]) -> bool {
        if s.reader_gone {
            return false;
        }
        if !bytes.is_empty() {
            s.parts.push_back(bytes.to_vec());
            s.demanded = false;
        }
        let waker = s.reader.take();
        drop(s);
        self.pipe.changed.notify_all();
        if let Some(w) = waker {
            w.wake();
        }
        true
    }

    /// What stops the pipe from outside (the call cancelled): the writer told no more is wanted, the reader the
    /// cancel after what it holds.
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    pub(crate) fn stopper(&self) -> impl Fn() + Send + Sync + 'static {
        let pipe = self.pipe.clone();
        move || {
            let mut s = pipe.lock();
            s.reader_gone = true;
            if s.end.is_none() {
                s.end = Some(Err(HttpException::Cancelled));
            }
            let reader = s.reader.take();
            pipe.release(s);
            if let Some(r) = reader {
                r.wake();
            }
        }
    }

    /// Whether the reader is gone (dropped or cancelled): the writer stops.
    pub fn is_reader_gone(&self) -> bool {
        self.pipe.lock().reader_gone
    }

    /// The end: the reader reads what is left, then none.
    pub fn close(mut self) {
        self.finish(Ok(()));
    }

    /// Failed with `e`: the reader reads what is left, then the error.
    pub fn fail(mut self, e: HttpException) {
        self.finish(Err(e));
    }

    fn finish(&mut self, end: Result<(), HttpException>) {
        if self.closed {
            return;
        }
        self.closed = true;
        let mut s = self.pipe.lock();
        if s.end.is_none() {
            s.end = Some(end);
        }
        let waker = s.reader.take();
        drop(s);
        self.pipe.changed.notify_all();
        if let Some(w) = waker {
            w.wake();
        }
    }
}

impl Drop for ByteWriter {
    /// A writer dropped without its end: the body broke off.
    fn drop(&mut self) {
        self.finish(Err(HttpException::Io("the body ended before its end (the connection dropped)".into())));
    }
}

impl fmt::Debug for ByteWriter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ByteWriter")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::block_on;

    #[test]
    fn a_pipe_carries_parts_and_its_end() {
        let (w, mut r) = ByteReadChannel::pipe();
        let worker = std::thread::spawn(move || {
            for i in 0..10u8 {
                assert!(w.write_blocking(&[i; 3]));
            }
            w.close();
        });
        let all = block_on(r.read_remaining(usize::MAX)).unwrap();
        worker.join().unwrap();
        assert_eq!(all.len(), 30);
        assert_eq!(&all[27..], [9, 9, 9]);
        assert!(r.is_closed_for_read());
        assert_eq!(block_on(r.read_available(10)).unwrap(), None);
    }

    #[test]
    fn the_writer_waits_for_the_reader_and_stops_when_it_is_gone() {
        let (w, mut r) = ByteReadChannel::pipe();
        for _ in 0..PIPE_PARTS {
            assert!(w.write_now(&[1]));
        }
        let written = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = written.clone();
        let worker = std::thread::spawn(move || {
            let more = w.write_blocking(&[2]);
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            (more, w)
        });
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(!written.load(std::sync::atomic::Ordering::SeqCst), "the writer waits while four parts are unread");
        assert_eq!(block_on(r.read_available(1)).unwrap(), Some(vec![1]));
        let (more, w) = worker.join().unwrap();
        assert!(more);
        drop(r);
        assert!(w.is_reader_gone() && !w.write_blocking(&[3]));
    }

    #[test]
    fn a_broken_body_is_an_error_after_what_came() {
        let (w, mut r) = ByteReadChannel::pipe();
        w.write_now(b"ab");
        drop(w);
        assert_eq!(block_on(r.read_available(10)).unwrap(), Some(b"ab".to_vec()));
        assert!(matches!(block_on(r.read_available(10)), Err(HttpException::Io(_))));
        let mut short = ByteReadChannel::new(b"abc".to_vec());
        let mut buf = [0u8; 5];
        assert!(block_on(short.read_fully(&mut buf)).is_err());
    }
}
