//! (stage 20) A media read as it arrives: an http(s) response of no known length (a live stream served as one
//! progressive file — a fragmented MP4 sent in chunks for as long as it plays, its end unknown, no byte ranges), read
//! forward on its one connection, as Media3's `ProgressiveMediaPeriod` reads it with `DefaultHttpDataSource` (one
//! request, no `Range` header from the start, the extractor fed in order). Its bytes are kept as they come, for the
//! readers that read them (the engine's demuxers: a picture's and a sound's, each forward) — the first ones for good
//! (the container's header, read again by each reader made), the rest from a little behind the slowest reader on —,
//! and the connection is read no further than a few megabytes ahead of the furthest reader (what Media3's
//! `DefaultLoadControl` buffers ahead before it stops loading). A read waits for its bytes; the stream ends where the
//! connection closes. Nothing of it seeks: a reader made later starts from the start, whose header is kept, and finds
//! gone what was dropped behind the others.
//!
//! [`open_http`] makes one of an http(s) URL — or, for a server that tells the length and serves byte ranges, says
//! so: a file the engine then reads by ranges, as before.

use crate::engine::SessionErrorKind;
use crate::http::{HttpBodySink, HttpHead, MediaHttp};
use kompoz_video::container::ByteSource;
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// The stream's first bytes, kept for good (a container's header: what each reader made reads first).
pub const HEAD_KEPT: usize = 2 << 20;
/// How far ahead of the furthest reader the connection is read.
pub const AHEAD: u64 = 8 << 20;
/// How far behind the furthest reader bytes are kept (a slower reader's beyond it are gone).
pub const BEHIND: u64 = 8 << 20;
/// How far behind the slowest reader's last read bytes are kept (a demuxer reads a fragment's header, then its
/// samples, a little back and forth).
pub const MARGIN: u64 = 2 << 20;

/// How a read of a reader came out where it didn't get every byte it asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Ended {
    /// The connection closed: the stream's end.
    Done,
    /// The connection failed (why).
    Failed(String),
}

/// A reader's slot: its id and where its last read ended (none before it read).
#[derive(Clone, Copy, Debug)]
struct Slot {
    id: u64,
    at: Option<u64>,
}

#[derive(Default)]
struct State {
    /// The first [`HEAD_KEPT`] bytes.
    head: Vec<u8>,
    /// The bytes kept from `kept_from` on.
    kept: VecDeque<u8>,
    kept_from: u64,
    /// How many bytes came in all.
    received: u64,
    end: Option<Ended>,
    /// Closed by its owner or its last reader gone: reads find nothing, the connection is closed.
    closed: bool,
    readers: Vec<Slot>,
    next_id: u64,
    /// How many readers wait for bytes now.
    waiting: usize,
}

/// A hook told when the stream's readers start waiting for bytes (`true`) and when none waits any more (`false`).
pub type WaitingHook = Arc<dyn Fn(bool) + Send + Sync>;

/// A media read as it arrives (module docs): filled by what reads its connection ([`push`](Self::push), then
/// [`finish`](Self::finish) or [`fail`](Self::fail)), read by its [`ProgressiveReader`]s.
#[derive(Default)]
pub struct ProgressiveStream {
    state: Mutex<State>,
    changed: Condvar,
    hook: Mutex<Option<WaitingHook>>,
}

impl std::fmt::Debug for ProgressiveStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self.lock();
        write!(f, "ProgressiveStream({} bytes, {} readers, {:?})", s.received, s.readers.len(), s.end)
    }
}

impl ProgressiveStream {
    /// An empty stream, its connection not yet read.
    pub fn new() -> Arc<ProgressiveStream> {
        Arc::new(ProgressiveStream::default())
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A reader of it (from its start).
    pub fn reader(self: &Arc<Self>) -> ProgressiveReader {
        let mut s = self.lock();
        let id = s.next_id;
        s.next_id += 1;
        s.readers.push(Slot { id, at: None });
        ProgressiveReader { stream: Arc::clone(self), id }
    }

    /// Sets the hook told as readers start and stop waiting for bytes (an engine's buffering), none: no hook.
    pub fn set_waiting_hook(&self, hook: Option<WaitingHook>) {
        *self.hook.lock().unwrap_or_else(|e| e.into_inner()) = hook;
    }

    fn tell_waiting(&self, waiting: bool) {
        let hook = self.hook.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(hook) = hook {
            hook(waiting);
        }
    }

    /// The connection's next bytes, kept for the readers; waits while the furthest reader is [`AHEAD`] behind
    /// (Media3's loading stopped with a full buffer). False once the stream is closed: read no more of the
    /// connection.
    pub fn push(&self, bytes: &[u8]) -> bool {
        let mut s = self.lock();
        loop {
            if s.closed {
                return false;
            }
            let furthest = s.readers.iter().filter_map(|r| r.at).max().unwrap_or(0);
            if s.received < furthest.saturating_add(AHEAD) {
                break;
            }
            // (a second at a time: a closing is told, but the wait is bounded whatever happens)
            s = self.changed.wait_timeout(s, Duration::from_secs(1)).unwrap_or_else(|e| e.into_inner()).0;
        }
        let room = HEAD_KEPT.saturating_sub(s.head.len()).min(bytes.len());
        if room > 0 {
            s.head.extend_from_slice(&bytes[..room]);
        }
        s.kept.extend(bytes);
        s.received += bytes.len() as u64;
        trim(&mut s);
        self.changed.notify_all();
        true
    }

    /// The connection closed: the stream ends where its bytes do.
    pub fn finish(&self) {
        self.end_with(Ended::Done);
    }

    /// The connection failed: the stream ends where its bytes do, the readers' last read short.
    pub fn fail(&self, why: impl Into<String>) {
        self.end_with(Ended::Failed(why.into()));
    }

    fn end_with(&self, end: Ended) {
        let mut s = self.lock();
        if s.end.is_none() {
            s.end = Some(end);
        }
        self.changed.notify_all();
    }

    /// Closes it (its owner's done with it): reads find nothing from now on, waiting ones too, and the connection is
    /// closed ([`push`](Self::push) says so).
    pub fn close(&self) {
        let mut s = self.lock();
        s.closed = true;
        self.changed.notify_all();
    }

    /// Whether it was closed (read no more of the connection).
    pub fn is_closed(&self) -> bool {
        self.lock().closed
    }

    /// How many bytes came.
    pub fn received(&self) -> u64 {
        self.lock().received
    }

    /// Whether the connection closed or failed (none came after).
    pub fn ended(&self) -> bool {
        self.lock().end.is_some()
    }

    /// Why the connection failed, if it did.
    pub fn failure(&self) -> Option<String> {
        match &self.lock().end {
            Some(Ended::Failed(why)) => Some(why.clone()),
            _ => None,
        }
    }

    /// Reads at `at` into `buf` for reader `id`, waiting until its bytes came — all of them, or (`all` false) some
    /// — (fewer where the stream ended; none where they are gone, behind the others, or the stream was closed).
    fn read(&self, id: u64, at: u64, buf: &mut [u8], all: bool) -> usize {
        let want = at.saturating_add(buf.len() as u64);
        let enough = if all { want } else { want.min(at.saturating_add(1)) };
        let mut s = self.lock();
        if let Some(slot) = s.readers.iter_mut().find(|r| r.id == id) {
            slot.at = Some(want);
        }
        // (the connection read on for it)
        self.changed.notify_all();
        let mut waited = false;
        let n = loop {
            if s.closed {
                break 0;
            }
            if s.received >= enough || s.end.is_some() {
                break copy(&s, at, buf);
            }
            if !waited {
                waited = true;
                s.waiting += 1;
                if s.waiting == 1 {
                    self.tell_waiting(true);
                }
            }
            s = self.changed.wait_timeout(s, Duration::from_secs(1)).unwrap_or_else(|e| e.into_inner()).0;
        };
        if waited {
            s.waiting -= 1;
            if s.waiting == 0 {
                self.tell_waiting(false);
            }
        }
        trim(&mut s);
        n
    }

    /// Whether reader `id`'s read of `len` bytes at `at` would get them without waiting (they came, the stream
    /// ended or was closed); the connection read on for it.
    fn has_arrived(&self, id: u64, at: u64, len: u64) -> bool {
        let want = at.saturating_add(len);
        let mut s = self.lock();
        if let Some(slot) = s.readers.iter_mut().find(|r| r.id == id) {
            slot.at = Some(want);
        }
        self.changed.notify_all();
        s.closed || s.end.is_some() || s.received >= want
    }

    fn drop_reader(&self, id: u64) {
        let mut s = self.lock();
        s.readers.retain(|r| r.id != id);
        if s.readers.is_empty() {
            // (its last reader gone: nothing reads it any more)
            s.closed = true;
        } else {
            trim(&mut s);
        }
        self.changed.notify_all();
    }
}

/// The bytes at `at` there are for `buf` (from the header kept, then from what is kept).
fn copy(s: &State, at: u64, buf: &mut [u8]) -> usize {
    let mut done = 0usize;
    while done < buf.len() {
        let pos = at + done as u64;
        if pos >= s.received {
            break;
        }
        let left = buf.len() - done;
        if let Some(rest) = usize::try_from(pos).ok().and_then(|p| s.head.get(p..)).filter(|r| !r.is_empty()) {
            let n = rest.len().min(left);
            buf[done..done + n].copy_from_slice(&rest[..n]);
            done += n;
            continue;
        }
        if pos < s.kept_from {
            // (gone)
            break;
        }
        let from = (pos - s.kept_from) as usize;
        let (a, b) = s.kept.as_slices();
        let part = if from < a.len() { &a[from..] } else { &b[from - a.len()..] };
        let n = part.len().min(left);
        if n == 0 {
            break;
        }
        buf[done..done + n].copy_from_slice(&part[..n]);
        done += n;
    }
    done
}

/// Drops what no reader will read: what is behind both the slowest reader's last read (by [`MARGIN`]) and the
/// furthest reader (by [`BEHIND`]), the header aside.
fn trim(s: &mut State) {
    let reads: Vec<u64> = s.readers.iter().filter_map(|r| r.at).collect();
    let (Some(&slowest), Some(&furthest)) = (reads.iter().min(), reads.iter().max()) else { return };
    let to = slowest.saturating_sub(MARGIN).max(furthest.saturating_sub(BEHIND)).min(s.received);
    if to > s.kept_from {
        let n = ((to - s.kept_from) as usize).min(s.kept.len());
        s.kept.drain(..n);
        s.kept_from += n as u64;
    }
}

/// A reader of a [`ProgressiveStream`], as a [`ByteSource`] (a progressive one: its length unknown, reads waiting
/// for their bytes). The stream is closed when its last reader goes.
pub struct ProgressiveReader {
    stream: Arc<ProgressiveStream>,
    id: u64,
}

impl std::fmt::Debug for ProgressiveReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ProgressiveReader({}, {:?})", self.id, self.stream)
    }
}

impl ProgressiveReader {
    /// The stream it reads.
    pub fn stream(&self) -> &Arc<ProgressiveStream> {
        &self.stream
    }

    /// Reads at `at` into `buf`, waiting for the bytes: how many (fewer where the stream ended, none where they are
    /// gone or the stream was closed).
    pub fn read_at(&self, at: u64, buf: &mut [u8]) -> usize {
        self.stream.read(self.id, at, buf, true)
    }

    /// Reads at `at` into `buf` what there is once some came (as `std::io::Read` does): how many bytes (none where
    /// they are gone, the stream ended there or was closed).
    pub fn read_available(&self, at: u64, buf: &mut [u8]) -> usize {
        self.stream.read(self.id, at, buf, false)
    }
}

impl Clone for ProgressiveReader {
    fn clone(&self) -> ProgressiveReader {
        self.stream.reader()
    }
}

impl Drop for ProgressiveReader {
    fn drop(&mut self) {
        self.stream.drop_reader(self.id);
    }
}

impl ByteSource for ProgressiveReader {
    fn len(&self) -> u64 {
        u64::MAX
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
        self.stream.read(self.id, at, buf, true)
    }

    fn is_progressive(&self) -> bool {
        true
    }

    fn another_reader(&self) -> Option<Box<dyn ByteSource + Send>> {
        Some(Box::new(self.stream.reader()))
    }

    fn close(&self) {
        self.stream.close();
    }

    fn has_arrived(&mut self, at: u64, len: u64) -> bool {
        self.stream.has_arrived(self.id, at, len)
    }
}

/// How an http(s) media is read, by its server's answer to a request without a range ([`open_http`]).
#[derive(Debug)]
pub enum HttpOpened {
    /// A file of `total_length` bytes whose server serves byte ranges (`Accept-Ranges: bytes`, or a length told and
    /// nothing said of ranges: read by ranges as before), `first` its first bytes as they came on this request.
    Ranged { total_length: u64, first: Vec<u8> },
    /// A body of no known length (sent in chunks or until the connection closes: a live stream), or one whose server
    /// says it serves no ranges (`Accept-Ranges: none`): read as it arrives on this connection, which a thread of its
    /// own reads.
    Progressive(ProgressiveReader),
}

/// Whether a response of `head` is read as it arrives (module docs): its length unknown, or no ranges served.
pub fn is_progressive(head: &HttpHead) -> bool {
    head.total_length.is_none() || head.accepts_ranges == Some(false)
}

/// What the request's thread tells as the head came (and, for a ranged file, its first bytes).
type Opening = Result<HttpOpened, (SessionErrorKind, String)>;

/// The sink of [`open_http`]'s request.
struct Feeder {
    url: String,
    first_block: usize,
    tell: Option<std::sync::mpsc::Sender<Opening>>,
    /// A ranged file's length and first bytes, gathered.
    ranged: Option<(u64, Vec<u8>)>,
    stream: Option<Arc<ProgressiveStream>>,
}

impl Feeder {
    fn send(&mut self, opening: Opening) {
        if let Some(tell) = self.tell.take() {
            let _ = tell.send(opening);
        }
    }
}

impl HttpBodySink for Feeder {
    fn head(&mut self, head: &HttpHead) -> bool {
        if !head.ok() {
            let why = format!("{}: HTTP {}", self.url, head.status);
            self.send(Err((SessionErrorKind::Source, why)));
            return false;
        }
        if is_progressive(head) {
            let stream = ProgressiveStream::new();
            let reader = stream.reader();
            self.stream = Some(stream);
            self.send(Ok(HttpOpened::Progressive(reader)));
            return true;
        }
        self.ranged = Some((head.total_length.unwrap_or(0), Vec::new()));
        self.first_block > 0 || {
            let (total_length, first) = self.ranged.take().unwrap_or_default();
            self.send(Ok(HttpOpened::Ranged { total_length, first }));
            false
        }
    }

    fn data(&mut self, bytes: &[u8]) -> bool {
        if let Some(stream) = &self.stream {
            return stream.push(bytes);
        }
        let Some((_, first)) = self.ranged.as_mut() else { return false };
        let room = self.first_block.saturating_sub(first.len()).min(bytes.len());
        first.extend_from_slice(&bytes[..room]);
        if first.len() < self.first_block {
            return true;
        }
        let (total_length, first) = self.ranged.take().unwrap_or_default();
        self.send(Ok(HttpOpened::Ranged { total_length, first }));
        false
    }

    fn cancelled(&self) -> bool {
        self.stream.as_ref().is_some_and(|s| s.is_closed()) || (self.stream.is_none() && self.tell.is_none())
    }
}

/// Opens the http(s) URL `url` for an engine through the platform's client ([`media_http`](crate::http::media_http)),
/// with `headers` and no range (Media3's first request): read as it arrives where its server tells no length or
/// serves no ranges ([`HttpOpened::Progressive`], a thread of its own reading the connection until the stream is
/// closed or ends), else by ranges ([`HttpOpened::Ranged`], its first `first_block` bytes as they came, the request
/// closed). Why not, as ExoPlayer's `HttpDataSource` says it ([`get_media`](crate::http::get_media)'s kinds): no
/// answer (no client, no connection) the network's, a status that isn't 2xx the source's.
pub fn open_http(url: &str, headers: &[(String, String)], first_block: usize) -> Opening {
    let client = crate::http::media_http().ok_or_else(|| crate::http::no_network(url))?;
    open_http_by(client, url, headers, first_block)
}

/// [`open_http`] through `client`.
pub fn open_http_by(
    client: Arc<dyn MediaHttp>,
    url: &str,
    headers: &[(String, String)],
    first_block: usize,
) -> Opening {
    let (tell, told) = std::sync::mpsc::channel();
    let (url, headers) = (url.to_string(), headers.to_vec());
    let thread_url = url.clone();
    let spawned = std::thread::Builder::new().name("kompoz-media-http".into()).spawn(move || {
        let mut feeder = Feeder { url: thread_url.clone(), first_block, tell: Some(tell), ranged: None, stream: None };
        let result = client.stream(&thread_url, &headers, &mut feeder);
        match (&feeder.stream, result) {
            (Some(stream), Ok(())) => stream.finish(),
            (Some(stream), Err(why)) => stream.fail(why),
            (None, result) => {
                if let Some((total_length, first)) = feeder.ranged.take() {
                    feeder.send(Ok(HttpOpened::Ranged { total_length, first }));
                }
                let why = result.err().unwrap_or_else(|| "no answer".into());
                feeder.send(Err((SessionErrorKind::Network, format!("{thread_url}: {why}"))));
            }
        }
    });
    if spawned.is_err() {
        return Err((SessionErrorKind::Unknown, format!("{url}: no thread to read it on")));
    }
    told.recv().unwrap_or_else(|_| Err((SessionErrorKind::Network, format!("{url}: no answer"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_wait_for_their_bytes_and_end_where_the_stream_does() {
        let stream = ProgressiveStream::new();
        let mut reader = stream.reader();
        let feeder = Arc::clone(&stream);
        let t = std::thread::spawn(move || {
            for part in [b"abc".as_slice(), b"defg", b"h"] {
                std::thread::sleep(Duration::from_millis(30));
                assert!(feeder.push(part));
            }
            feeder.finish();
        });
        let mut buf = [0u8; 6];
        // (waits for the second part: every byte asked for, though they came in two)
        assert_eq!(ByteSource::read_at(&mut reader, 0, &mut buf), 6);
        assert_eq!(&buf, b"abcdef");
        let mut rest = [0u8; 8];
        // (fewer at the end: where the connection closed)
        assert_eq!(ByteSource::read_at(&mut reader, 6, &mut rest), 2);
        assert_eq!(&rest[..2], b"gh");
        assert_eq!(ByteSource::read_at(&mut reader, 8, &mut rest), 0);
        t.join().unwrap();
        // (what there is, as `std::io::Read` reads)
        assert_eq!(reader.read_available(5, &mut rest), 3);
        assert!(reader.has_arrived(0, 8) && reader.has_arrived(8, 100), "ended: nothing more to wait for");
        let fresh = ProgressiveStream::new();
        let mut early = fresh.reader();
        assert!(fresh.push(b"abc"));
        assert!(early.has_arrived(0, 3) && !early.has_arrived(0, 4));
        assert!(reader.is_progressive());
        assert_eq!(reader.len(), u64::MAX);
    }

    #[test]
    fn the_header_is_kept_and_what_is_far_behind_every_reader_goes() {
        let stream = ProgressiveStream::new();
        let mut a = stream.reader();
        let block = vec![7u8; 1 << 20];
        let mut buf = [0u8; 4];
        for i in 0..24u64 {
            assert!(stream.push(&block));
            // (the reader follows: the connection isn't held back)
            assert_eq!(ByteSource::read_at(&mut a, i << 20, &mut buf), 4);
        }
        // (its first bytes for good: a reader made now reads the container's header)
        let mut late = a.another_reader().unwrap();
        assert_eq!(late.read_at(0, &mut buf), 4);
        // (what is far behind is gone: read as none)
        assert_eq!(late.read_at(10 << 20, &mut buf), 0);
        // (what is near the reader is there)
        assert_eq!(late.read_at(22 << 20, &mut buf), 4);
        let kept = stream.lock().kept.len() as u64;
        assert!(kept <= BEHIND + (2 << 20), "{kept}");
    }

    #[test]
    fn the_connection_is_read_no_further_than_ahead_of_the_readers() {
        let stream = ProgressiveStream::new();
        let _reader = stream.reader();
        let feeder = Arc::clone(&stream);
        let t = std::thread::spawn(move || {
            let block = vec![1u8; 1 << 20];
            let mut pushed = 0u64;
            while feeder.push(&block) {
                pushed += 1 << 20;
            }
            pushed
        });
        std::thread::sleep(Duration::from_millis(200));
        // (held back at AHEAD past where nothing was read)
        assert_eq!(stream.received(), AHEAD);
        // (closed: the connection's reading stops)
        stream.close();
        assert_eq!(t.join().unwrap(), AHEAD);
    }

    #[test]
    fn the_last_reader_gone_closes_it_and_a_close_ends_a_waiting_read() {
        let stream = ProgressiveStream::new();
        let reader = stream.reader();
        let waiting = Arc::new(Mutex::new(Vec::new()));
        let told = Arc::clone(&waiting);
        stream.set_waiting_hook(Some(Arc::new(move |w| told.lock().unwrap().push(w))));
        let closer = Arc::clone(&stream);
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            closer.close();
        });
        let mut buf = [0u8; 4];
        assert_eq!(reader.read_at(0, &mut buf), 0);
        t.join().unwrap();
        assert_eq!(*waiting.lock().unwrap(), vec![true, false]);
        let second = ProgressiveStream::new();
        let (r1, r2) = (second.reader(), second.reader());
        drop(r1);
        assert!(!second.is_closed());
        drop(r2);
        assert!(second.is_closed());
        assert!(!second.push(b"x"));
    }

    /// A client answering with a fixed head and body, recording the requests' headers.
    struct Answer(HttpHead, Vec<u8>, Mutex<Vec<Vec<(String, String)>>>);

    impl MediaHttp for Answer {
        fn get(
            &self,
            _: &str,
            _: &[(String, String)],
            _: Option<(u64, Option<u64>)>,
        ) -> Result<crate::http::HttpResponse, String> {
            Err("not asked".into())
        }

        fn stream(&self, _: &str, headers: &[(String, String)], sink: &mut dyn HttpBodySink) -> Result<(), String> {
            self.2.lock().unwrap().push(headers.to_vec());
            if sink.head(&self.0) {
                for part in self.1.chunks(3) {
                    if !sink.data(part) {
                        break;
                    }
                }
            }
            Ok(())
        }
    }

    #[test]
    fn a_body_of_no_length_is_read_as_it_arrives_and_a_ranged_file_by_ranges() {
        let head = |total_length, accepts_ranges| HttpHead {
            status: 200,
            total_length,
            accepts_ranges,
            ..HttpHead::default()
        };
        let live = Arc::new(Answer(head(None, None), b"0123456789".to_vec(), Mutex::default()));
        let Ok(HttpOpened::Progressive(mut reader)) = open_http_by(live.clone(), "http://x/live", &[], 4) else {
            panic!("progressive")
        };
        let mut buf = [0u8; 16];
        assert_eq!(ByteSource::read_at(&mut reader, 0, &mut buf), 10);
        assert!(live.2.lock().unwrap()[0].iter().all(|(k, _)| !k.eq_ignore_ascii_case("range")));
        // (a server serving no ranges: as it arrives too)
        let none = Arc::new(Answer(head(Some(10), Some(false)), b"0123456789".to_vec(), Mutex::default()));
        assert!(matches!(open_http_by(none, "http://x/a", &[], 4), Ok(HttpOpened::Progressive(_))));
        // (a length told, ranges served or nothing said of them: by ranges, its first bytes from this request)
        let file = Arc::new(Answer(head(Some(10), Some(true)), b"0123456789".to_vec(), Mutex::default()));
        match open_http_by(file, "http://x/f", &[], 4) {
            Ok(HttpOpened::Ranged { total_length: 10, first }) => assert_eq!(first, b"0123"),
            other => panic!("{other:?}"),
        }
        let small = Arc::new(Answer(head(Some(2), None), b"01".to_vec(), Mutex::default()));
        match open_http_by(small, "http://x/s", &[], 4) {
            Ok(HttpOpened::Ranged { total_length: 2, first }) => assert_eq!(first, b"01"),
            other => panic!("{other:?}"),
        }
        let missing = Arc::new(Answer(HttpHead { status: 404, ..HttpHead::default() }, Vec::new(), Mutex::default()));
        let (kind, why) = open_http_by(missing, "http://x/m", &[], 4).unwrap_err();
        assert_eq!((kind, why.as_str()), (SessionErrorKind::Source, "http://x/m: HTTP 404"));
    }

    #[test]
    fn a_head_of_headers_tells_length_and_ranges() {
        let h = |pairs: &[(&str, &str)]| {
            let v: Vec<(String, String)> = pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
            HttpHead::of_headers(200, &v, None)
        };
        let live = h(&[("Transfer-Encoding", "chunked"), ("Content-Type", "video/mp4")]);
        assert_eq!(
            (live.total_length, live.accepts_ranges, live.content_type.as_deref()),
            (None, None, Some("video/mp4"))
        );
        assert!(is_progressive(&live));
        let file = h(&[("content-length", "900"), ("accept-ranges", "bytes")]);
        assert_eq!((file.total_length, file.accepts_ranges), (Some(900), Some(true)));
        assert!(!is_progressive(&file));
        assert!(is_progressive(&h(&[("Content-Length", "900"), ("Accept-Ranges", "none")])));
    }
}
