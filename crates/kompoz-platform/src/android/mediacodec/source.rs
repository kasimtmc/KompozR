//! Where the MediaCodec engine reads a media from, and its extractors made over it: a file (a path, a `file:` URI),
//! a descriptor another app passed (`fd:N`, or a `content://` URI opened by its provider: an "open with"), an asset
//! of the APK (`asset:///`: its descriptor where it is stored uncompressed, else its bytes), or an http(s) URL (read
//! range by range through Java's HttpURLConnection, the session's headers on every request). Every extractor of a session is made and used by
//! its player thread alone (a descriptor's reads are positioned: extractors over one file don't disturb each other).
//!
//! An FFI module: its `unsafe` is here, each block saying why it holds.

#![allow(unsafe_code)]

use super::ffi::*;
use kompoz_media_engine::SessionErrorKind;
use std::ffi::{CString, c_void};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The APK's asset manager (`AAssetManager *`), set as the app starts.
static ASSETS: AtomicUsize = AtomicUsize::new(0);

/// Sets the asset manager assets are read through (the application's: alive for good).
pub fn set_asset_manager(manager: *mut AAssetManager) {
    ASSETS.store(manager as usize, Ordering::Relaxed);
}

/// A media's bytes as the engine reads them.
pub enum Source {
    /// A descriptor (ours, closed when the source goes), the media from `offset`, `length` bytes.
    Fd { fd: i32, offset: i64, length: i64 },
    /// An http(s) URL, read range by range (Java's HttpURLConnection) with the session's headers, `length` bytes
    /// (none: unknown).
    Http(Arc<HttpMedia>),
    /// Bytes in memory (a compressed asset's).
    Memory(Arc<Vec<u8>>),
}

impl Drop for Source {
    fn drop(&mut self) {
        if let Source::Fd { fd, .. } = self {
            close_fd(*fd);
        }
    }
}

/// A failure opening a source: its kind and what to tell.
pub type SourceError = (SessionErrorKind, String);

/// `%XX` escapes decoded.
fn percent_decode(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(v) = text.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Source {
    /// The source `uri` names (opened now: on the player thread, attached to the VM).
    pub fn open(uri: &str, headers: &[u8]) -> Result<Source, SourceError> {
        let lower = uri.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            return match super::http_length(uri, headers) {
                -1 => Err((SessionErrorKind::Network, format!("{uri} can't be reached"))),
                -2 => Err((SessionErrorKind::Source, format!("{uri}: the server refused it"))),
                n => Ok(Source::Http(Arc::new(HttpMedia {
                    url: uri.to_string(),
                    headers: headers.to_vec(),
                    length: (n >= 0).then_some(n),
                    blocks: std::sync::Mutex::new(Vec::new()),
                }))),
            };
        }
        if let Some(n) = uri.strip_prefix("fd://").or_else(|| uri.strip_prefix("fd:")) {
            let fd: i32 =
                n.trim().parse().map_err(|_| (SessionErrorKind::Source, format!("not a descriptor: {uri}")))?;
            // (the app's descriptor: a duplicate of it is ours)
            let fd = dup_fd(fd);
            if fd < 0 {
                return Err((SessionErrorKind::Source, format!("descriptor {n} isn't open")));
            }
            return Ok(Source::Fd { fd, offset: 0, length: fd_size(fd) });
        }
        if lower.starts_with("content://") {
            let (fd, offset, length) = super::open_content(uri)
                .ok_or_else(|| (SessionErrorKind::Source, format!("{uri} can't be opened (its provider refused)")))?;
            let length = if length < 0 { fd_size(fd) - offset } else { length };
            return Ok(Source::Fd { fd, offset, length });
        }
        if let Some(name) = uri.strip_prefix("asset:///").or_else(|| uri.strip_prefix("asset://")) {
            return Source::asset(&percent_decode(name));
        }
        let path = match uri.strip_prefix("file://") {
            Some(p) => percent_decode(p),
            None => uri.to_string(),
        };
        let fd = open_read(&path).ok_or_else(|| (SessionErrorKind::Source, format!("{path} can't be opened")))?;
        Ok(Source::Fd { fd, offset: 0, length: fd_size(fd) })
    }

    fn asset(name: &str) -> Result<Source, SourceError> {
        let manager = ASSETS.load(Ordering::Relaxed) as *mut AAssetManager;
        let missing = || (SessionErrorKind::Source, format!("no asset {name} in the app"));
        let c = CString::new(name.trim_start_matches('/')).map_err(|_| missing())?;
        if manager.is_null() {
            return Err(missing());
        }
        // SAFETY: the application's asset manager; the asset opened, read or its descriptor taken, closed here.
        unsafe {
            let asset = AAssetManager_open(manager, c.as_ptr(), 0);
            if asset.is_null() {
                return Err(missing());
            }
            let (mut start, mut length) = (0i64, 0i64);
            let fd = AAsset_openFileDescriptor64(asset, &mut start, &mut length);
            if fd >= 0 {
                AAsset_close(asset);
                return Ok(Source::Fd { fd, offset: start, length });
            }
            // (stored compressed: its bytes)
            let size = AAsset_getLength64(asset).max(0) as usize;
            let mut bytes = vec![0u8; size];
            let mut read = 0usize;
            while read < size {
                let n = AAsset_read(asset, bytes[read..].as_mut_ptr().cast(), size - read);
                if n <= 0 {
                    break;
                }
                read += n as usize;
            }
            AAsset_close(asset);
            bytes.truncate(read);
            Ok(Source::Memory(Arc::new(bytes)))
        }
    }

    /// An extractor over it.
    pub fn extractor(&self) -> Result<Extractor, SourceError> {
        let mut e = Extractor::new().ok_or((SessionErrorKind::Unknown, "no MediaExtractor".to_string()))?;
        let status = match self {
            // SAFETY: a live extractor; the descriptor ours (the extractor duplicates it).
            Source::Fd { fd, offset, length } => unsafe { AMediaExtractor_setDataSourceFd(e.0, *fd, *offset, *length) },
            Source::Http(media) => custom_source(&mut e, Box::new(Reader::Http(media.clone()))),
            Source::Memory(bytes) => custom_source(&mut e, Box::new(Reader::Memory(bytes.clone()))),
        };
        if status != AMEDIA_OK {
            return Err((
                SessionErrorKind::Source,
                format!("the media can't be read (MediaExtractor status {status})"),
            ));
        }
        Ok(e)
    }

    /// Its first and last bytes (up to `n` each), where it is a file: what metadata a camera wrote is looked for in.
    pub fn head_and_tail(&self, n: usize) -> (Vec<u8>, Vec<u8>) {
        match self {
            Source::Fd { fd, offset, length } => {
                let head = read_at(*fd, *offset, n.min(*length as usize));
                let tail_at = (*offset + *length - n as i64).max(*offset + head.len() as i64);
                let tail = if *length as usize > n { read_at(*fd, tail_at, n) } else { Vec::new() };
                (head, tail)
            }
            Source::Memory(bytes) => {
                let head = bytes[..n.min(bytes.len())].to_vec();
                let tail = bytes[bytes.len().saturating_sub(n).max(head.len())..].to_vec();
                (head, tail)
            }
            Source::Http(_) => (Vec::new(), Vec::new()),
        }
    }
}

/// The size of the blocks an http(s) media is read in, and how many are kept.
const BLOCK: i64 = 512 * 1024;
const KEPT_BLOCKS: usize = 6;

/// An http(s) media read range by range (each block once while it is kept: the extractors' small reads served from
/// it).
pub struct HttpMedia {
    url: String,
    headers: Vec<u8>,
    length: Option<i64>,
    /// The blocks read last, by their offsets (the most recent last).
    blocks: std::sync::Mutex<Vec<(i64, Arc<Vec<u8>>)>>,
}

impl HttpMedia {
    fn block(&self, start: i64) -> Option<Arc<Vec<u8>>> {
        let mut blocks = self.blocks.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = blocks.iter().position(|(at, _)| *at == start) {
            let b = blocks.remove(i);
            let data = b.1.clone();
            blocks.push(b);
            return Some(data);
        }
        drop(blocks);
        let data = Arc::new(super::http_read(&self.url, &self.headers, start, BLOCK as i32)?);
        let mut blocks = self.blocks.lock().unwrap_or_else(|e| e.into_inner());
        blocks.push((start, data.clone()));
        if blocks.len() > KEPT_BLOCKS {
            blocks.remove(0);
        }
        Some(data)
    }

    /// Reads into `buffer` from `offset`: how many bytes (0 at the end, -1 on a failure).
    fn read_at(&self, offset: i64, buffer: &mut [u8]) -> isize {
        if self.length.is_some_and(|l| offset >= l) {
            return 0;
        }
        let mut done = 0usize;
        while done < buffer.len() {
            let at = offset + done as i64;
            let start = at - at % BLOCK;
            let Some(block) = self.block(start) else { return if done > 0 { done as isize } else { -1 } };
            let from = (at - start) as usize;
            if from >= block.len() {
                break;
            }
            let n = (block.len() - from).min(buffer.len() - done);
            buffer[done..done + n].copy_from_slice(&block[from..from + n]);
            done += n;
            if block.len() < BLOCK as usize {
                break;
            }
        }
        done as isize
    }
}

/// What a custom data source reads from.
enum Reader {
    Memory(Arc<Vec<u8>>),
    Http(Arc<HttpMedia>),
}

/// A reader of a source's bytes of its own (its descriptor duplicated, its bytes shared), for the container's own
/// subtitle tracks read beside the extractors (on another thread).
pub struct SourceReader {
    from: Owned,
    at: u64,
}

enum Owned {
    Fd { fd: i32, offset: i64, length: i64 },
    Memory(Arc<Vec<u8>>),
    Http(Arc<HttpMedia>),
}

impl Drop for SourceReader {
    fn drop(&mut self) {
        if let Owned::Fd { fd, .. } = self.from {
            close_fd(fd);
        }
    }
}

impl Source {
    /// A reader of its own over it.
    pub fn reader(&self) -> Option<SourceReader> {
        let from = match self {
            Source::Fd { fd, offset, length } => {
                let fd = dup_fd(*fd);
                if fd < 0 {
                    return None;
                }
                Owned::Fd { fd, offset: *offset, length: *length }
            }
            Source::Memory(bytes) => Owned::Memory(bytes.clone()),
            Source::Http(media) => Owned::Http(media.clone()),
        };
        Some(SourceReader { from, at: 0 })
    }
}

impl SourceReader {
    fn len(&self) -> Option<u64> {
        match &self.from {
            Owned::Fd { length, .. } => Some(*length as u64),
            Owned::Memory(b) => Some(b.len() as u64),
            Owned::Http(m) => m.length.map(|l| l as u64),
        }
    }
}

impl std::io::Read for SourceReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = match &self.from {
            Owned::Fd { fd, offset, length } => {
                let left = (*length as u64).saturating_sub(self.at) as usize;
                let got = read_at(*fd, offset + self.at as i64, buf.len().min(left));
                buf[..got.len()].copy_from_slice(&got);
                got.len()
            }
            Owned::Memory(bytes) => {
                let from = (self.at as usize).min(bytes.len());
                let n = buf.len().min(bytes.len() - from);
                buf[..n].copy_from_slice(&bytes[from..from + n]);
                n
            }
            Owned::Http(media) => match media.read_at(self.at as i64, buf) {
                n if n >= 0 => n as usize,
                _ => return Err(std::io::Error::other("the HTTP read failed")),
            },
        };
        self.at += n as u64;
        Ok(n)
    }
}

impl std::io::Seek for SourceReader {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        let at = match to {
            std::io::SeekFrom::Start(n) => n as i64,
            std::io::SeekFrom::Current(d) => self.at as i64 + d,
            std::io::SeekFrom::End(d) => self.len().ok_or_else(|| std::io::Error::other("no known end"))? as i64 + d,
        };
        if at < 0 {
            return Err(std::io::Error::other("before the start"));
        }
        self.at = at as u64;
        Ok(self.at)
    }
}

/// An AMediaDataSource over `reader`, set as `e`'s source (the reader freed when the extractor closes it; the source
/// deleted after the extractor).
fn custom_source(e: &mut Extractor, reader: Box<Reader>) -> media_status_t {
    unsafe extern "C" fn read_at(user: *mut c_void, offset: i64, buffer: *mut c_void, size: usize) -> isize {
        // SAFETY: `user` is the boxed reader set below, alive until `close`; `buffer` holds `size` bytes.
        let (reader, buffer) =
            unsafe { (&*(user as *const Reader), std::slice::from_raw_parts_mut(buffer.cast::<u8>(), size)) };
        if offset < 0 {
            return -1;
        }
        match reader {
            Reader::Memory(bytes) => {
                if offset as usize >= bytes.len() {
                    return 0;
                }
                let n = size.min(bytes.len() - offset as usize);
                buffer[..n].copy_from_slice(&bytes[offset as usize..offset as usize + n]);
                n as isize
            }
            Reader::Http(media) => media.read_at(offset, buffer),
        }
    }
    unsafe extern "C" fn get_size(user: *mut c_void) -> isize {
        // SAFETY: as above.
        match unsafe { &*(user as *const Reader) } {
            Reader::Memory(bytes) => bytes.len() as isize,
            Reader::Http(media) => media.length.map_or(-1, |l| l as isize),
        }
    }
    unsafe extern "C" fn close(user: *mut c_void) {
        // SAFETY: the box made below, freed once (the extractor closes its source once).
        drop(unsafe { Box::from_raw(user as *mut Reader) });
    }
    // SAFETY: a new data source given its callbacks and user data, then set as the extractor's (kept with it and
    // deleted after it: Extractor's drop).
    unsafe {
        let source = AMediaDataSource_new();
        if source.is_null() {
            return -1;
        }
        AMediaDataSource_setUserdata(source, Box::into_raw(reader).cast());
        AMediaDataSource_setReadAt(source, read_at);
        AMediaDataSource_setGetSize(source, get_size);
        AMediaDataSource_setClose(source, close);
        e.1 = source;
        AMediaExtractor_setDataSourceCustom(e.0, source)
    }
}
