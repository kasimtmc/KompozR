//! (stage 18) A media file read by ranges as the demuxer asks for its bytes, not fetched whole: what the web's
//! decoding worker reads a URL (HTTP `Range` requests), a blob (a stored download, a file the app holds) or a cached
//! download through. Plain Rust over a fetch of a range (the worker's synchronous one: a worker may block), host
//! tested.
//!
//! - **Blocks**: the file is read in blocks of [`BLOCK`] bytes, kept once read; a read that misses fetches the blocks
//!   it needs and those after them up to [`READ_AHEAD`] in one request (a demuxer reads on through the file: one
//!   request a few frames, not one a frame), stopping at the first block already held.
//! - **Memory**: at most [`KEPT`] bytes of blocks, the least recently read let go of first (a seek far into a large
//!   file reads only what is around it and the container's index).
//! - **A server without ranges** answers the whole file (`200`): kept whole then, never asked again.
//! - **Shared**: the readers of one file (the decoding worker's picture and sound of one media) share its blocks
//!   ([`RangeSource::file`], [`RangeSource::of`]): what one has read the other doesn't ask for again.

use kompoz_graphics::video::container::ByteSource;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

/// The size of a block, bytes.
pub(crate) const BLOCK: u64 = 256 << 10;
/// How much one request reads at least (where nothing of it is held).
pub(crate) const READ_AHEAD: u64 = 1 << 20;
/// How much of the file is kept at most.
pub(crate) const KEPT: u64 = 48 << 20;

/// What a fetch of a range brought.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Got {
    /// The range asked for (or its part before the file's end).
    Range(Vec<u8>),
    /// The whole file (a server that gives no ranges).
    Whole(Vec<u8>),
    /// Nothing (the network, an HTTP error).
    Failed,
}

/// A fetch of `length` bytes at `at`.
pub(crate) type Fetch = Box<dyn FnMut(u64, u64) -> Got + Send>;

/// A file read by ranges (module docs): a reader of it, sharing its blocks with the others of it.
pub(crate) struct RangeSource(Arc<Mutex<RangeFile>>);

impl RangeSource {
    /// A file of `len` bytes read through `fetch`.
    pub(crate) fn new(len: u64, fetch: Fetch) -> RangeSource {
        RangeSource(Arc::new(Mutex::new(RangeFile::new(len, fetch))))
    }

    /// The file, kept only while it has readers (what finds a reader of a file already read).
    pub(crate) fn file(&self) -> Weak<Mutex<RangeFile>> {
        Arc::downgrade(&self.0)
    }

    /// A reader of a file kept by [`RangeSource::file`], while it has others.
    pub(crate) fn of(file: &Weak<Mutex<RangeFile>>) -> Option<RangeSource> {
        file.upgrade().map(RangeSource)
    }

    fn with<T>(&self, f: impl FnOnce(&mut RangeFile) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// How many requests were made and how many bytes they brought (a check's).
    #[cfg(test)]
    pub(crate) fn fetched(&self) -> (u64, u64) {
        self.with(|f| (f.requests, f.fetched))
    }

    /// Whether a fetch failed (what was read since ends there).
    #[cfg(test)]
    pub(crate) fn failed(&self) -> bool {
        self.with(|f| f.failed)
    }

    /// How many bytes of blocks are held.
    #[cfg(test)]
    pub(crate) fn kept(&self) -> u64 {
        self.with(|f| f.kept + f.whole.as_ref().map_or(0, |w| w.len() as u64))
    }
}

impl ByteSource for RangeSource {
    fn len(&self) -> u64 {
        self.with(|f| f.len)
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
        self.with(|f| f.read_at(at, buf))
    }
}

/// A file read by ranges: its blocks, what its readers share.
pub(crate) struct RangeFile {
    fetch: Fetch,
    len: u64,
    blocks: HashMap<u64, (Vec<u8>, u64)>,
    whole: Option<Vec<u8>>,
    kept: u64,
    /// A counter of reads, for the least recently read block.
    tick: u64,
    /// How many requests were made and how many bytes they brought (a check's).
    requests: u64,
    fetched: u64,
    failed: bool,
}

impl RangeFile {
    fn new(len: u64, fetch: Fetch) -> RangeFile {
        RangeFile {
            fetch,
            len,
            blocks: HashMap::new(),
            whole: None,
            kept: 0,
            tick: 0,
            requests: 0,
            fetched: 0,
            failed: false,
        }
    }

    /// Block `index`'s bytes, fetched with those after it where they aren't held.
    fn block(&mut self, index: u64) -> Option<&[u8]> {
        self.tick += 1;
        if !self.blocks.contains_key(&index) {
            let start = index * BLOCK;
            if start >= self.len {
                return None;
            }
            // (the blocks after it up to the read-ahead, to the first one held or the file's end)
            let mut count = 1;
            while count * BLOCK < READ_AHEAD
                && start + count * BLOCK < self.len
                && !self.blocks.contains_key(&(index + count))
            {
                count += 1;
            }
            let length = (count * BLOCK).min(self.len - start);
            self.requests += 1;
            match (self.fetch)(start, length) {
                Got::Range(bytes) => {
                    self.fetched += bytes.len() as u64;
                    for (i, chunk) in bytes.chunks(BLOCK as usize).enumerate() {
                        self.keep(index + i as u64, chunk.to_vec());
                    }
                }
                Got::Whole(bytes) => {
                    self.fetched += bytes.len() as u64;
                    self.len = bytes.len() as u64;
                    self.whole = Some(bytes);
                    return None;
                }
                Got::Failed => {
                    self.failed = true;
                    return None;
                }
            }
        }
        let tick = self.tick;
        let entry = self.blocks.get_mut(&index)?;
        entry.1 = tick;
        Some(&entry.0)
    }

    fn keep(&mut self, index: u64, bytes: Vec<u8>) {
        self.kept += bytes.len() as u64;
        if let Some((old, _)) = self.blocks.insert(index, (bytes, self.tick)) {
            self.kept -= old.len() as u64;
        }
        // (the least recently read let go of, never the one just read)
        while self.kept > KEPT && self.blocks.len() > 1 {
            let Some((&oldest, _)) = self.blocks.iter().filter(|(i, _)| **i != index).min_by_key(|(_, (_, t))| *t)
            else {
                break;
            };
            if let Some((b, _)) = self.blocks.remove(&oldest) {
                self.kept -= b.len() as u64;
            }
        }
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
        let mut done = 0usize;
        while done < buf.len() {
            let pos = at + done as u64;
            if pos >= self.len {
                break;
            }
            if let Some(whole) = &self.whole {
                let Some(rest) = usize::try_from(pos).ok().and_then(|p| whole.get(p..)) else { break };
                let n = rest.len().min(buf.len() - done);
                buf[done..done + n].copy_from_slice(&rest[..n]);
                done += n;
                continue;
            }
            let (index, offset) = (pos / BLOCK, (pos % BLOCK) as usize);
            let Some(block) = self.block(index) else {
                // (a server without ranges: its whole file now, read from it)
                if self.whole.is_some() {
                    continue;
                }
                break;
            };
            let Some(rest) = block.get(offset..) else { break };
            if rest.is_empty() {
                break;
            }
            let n = rest.len().min(buf.len() - done);
            buf[done..done + n].copy_from_slice(&rest[..n]);
            done += n;
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of `len` bytes (each its offset's low byte), its fetches logged.
    fn file(len: u64, ranges: bool) -> (RangeSource, Arc<Mutex<Vec<(u64, u64)>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let seen = log.clone();
        let bytes: Vec<u8> = (0..len).map(|i| i as u8).collect();
        let source = RangeSource::new(
            len,
            Box::new(move |at, n| {
                seen.lock().unwrap().push((at, n));
                if !ranges {
                    return Got::Whole(bytes.clone());
                }
                let end = (at + n).min(bytes.len() as u64);
                Got::Range(bytes[at as usize..end as usize].to_vec())
            }),
        );
        (source, log)
    }

    #[test]
    fn reads_fetch_blocks_ahead_once() {
        let (mut s, log) = file(10 * BLOCK + 17, true);
        let mut buf = [0u8; 8];
        assert_eq!(s.read_at(5, &mut buf), 8);
        assert_eq!(buf, [5, 6, 7, 8, 9, 10, 11, 12]);
        // (one request of the read-ahead; the next reads within it ask nothing)
        assert_eq!(*log.lock().unwrap(), [(0, READ_AHEAD)]);
        assert_eq!(s.read_at(READ_AHEAD - 4, &mut buf[..4]), 4);
        assert_eq!(log.lock().unwrap().len(), 1);
        // (across the end of what was read: the next blocks fetched)
        assert_eq!(s.read_at(READ_AHEAD - 2, &mut buf[..4]), 4);
        assert_eq!(buf[..4], [(READ_AHEAD - 2) as u8, (READ_AHEAD - 1) as u8, 0, 1]);
        assert_eq!(log.lock().unwrap()[1], (READ_AHEAD, READ_AHEAD));
        // (the file's end: what there is)
        let mut tail = [0u8; 64];
        assert_eq!(s.read_at(10 * BLOCK + 10, &mut tail), 7);
        assert_eq!(s.read_at(10 * BLOCK + 17, &mut tail), 0);
    }

    #[test]
    fn a_seek_far_reads_only_around_it() {
        let len = 400 << 20;
        let (mut s, log) = file(len, true);
        let mut buf = [0u8; 16];
        s.read_at(0, &mut buf);
        s.read_at(len - 100, &mut buf);
        s.read_at(300 << 20, &mut buf);
        assert_eq!(buf[0], 0);
        assert_eq!(log.lock().unwrap().len(), 3);
        let fetched = s.fetched().1;
        assert!(fetched <= 3 * READ_AHEAD, "{fetched} bytes fetched");
    }

    #[test]
    fn what_is_kept_is_bounded() {
        let (mut s, _) = file(200 << 20, true);
        let mut buf = [0u8; 4];
        for at in (0..(200u64 << 20)).step_by(BLOCK as usize * 3) {
            s.read_at(at, &mut buf);
        }
        assert!(s.kept() <= KEPT, "{} kept", s.kept());
        // (what was let go of is read again)
        assert_eq!(s.read_at(1, &mut buf), 4);
        assert_eq!(buf, [1, 2, 3, 4]);
    }

    #[test]
    fn a_server_without_ranges_is_read_once_whole() {
        let (mut s, log) = file(3 * BLOCK, false);
        let mut buf = [0u8; 4];
        assert_eq!(s.read_at(2 * BLOCK + 1, &mut buf), 4);
        assert_eq!(buf[0], 1);
        assert_eq!(s.read_at(7, &mut buf), 4);
        assert_eq!(log.lock().unwrap().len(), 1);
    }

    #[test]
    fn readers_of_one_file_share_its_blocks() {
        let (mut s, log) = file(10 * BLOCK, true);
        let mut other = RangeSource::of(&s.file()).expect("a reader");
        let mut buf = [0u8; 4];
        s.read_at(3, &mut buf);
        assert_eq!(other.read_at(5, &mut buf), 4);
        assert_eq!(buf, [5, 6, 7, 8]);
        assert_eq!(log.lock().unwrap().len(), 1);
        // (kept while it has readers: found again from what was kept of it)
        let kept = s.file();
        drop(s);
        let mut again = RangeSource::of(&kept).expect("another reader");
        assert_eq!(again.read_at(9, &mut buf), 4);
        assert_eq!(log.lock().unwrap().len(), 1);
        drop((other, again));
        assert!(RangeSource::of(&kept).is_none());
    }

    #[test]
    fn a_failure_ends_the_reading() {
        let mut s = RangeSource::new(1000, Box::new(|_, _| Got::Failed));
        let mut buf = [0u8; 4];
        assert_eq!(s.read_at(0, &mut buf), 0);
        assert!(s.failed());
    }
}
