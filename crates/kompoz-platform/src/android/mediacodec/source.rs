//! Where the MediaCodec engine reads a media from, and its extractors made over it: a file (a path, a `file:` URI),
//! a descriptor another app passed (`fd:N`, or a `content://` URI opened by its provider: an "open with"), an asset
//! of the APK (`asset:///`: its descriptor where it is stored uncompressed, else its bytes), or an http(s) URL (the
//! platform's own HTTP stack, through MediaExtractor's URL source). Every extractor of a session is made and used by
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
    /// A URL MediaExtractor fetches itself.
    Url(String),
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
    pub fn open(uri: &str) -> Result<Source, SourceError> {
        let lower = uri.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            return Ok(Source::Url(uri.to_string()));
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
            Source::Url(url) => {
                let c = CString::new(url.as_str()).map_err(|_| (SessionErrorKind::Source, url.clone()))?;
                // SAFETY: as above; the thread attached to the VM (the URL source's HTTP is Java's).
                let status = unsafe { AMediaExtractor_setDataSource(e.0, c.as_ptr()) };
                if status != AMEDIA_OK {
                    return Err((SessionErrorKind::Network, format!("{url} can't be fetched (status {status})")));
                }
                status
            }
            Source::Memory(bytes) => memory_source(&mut e, bytes.clone()),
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
            Source::Url(_) => (Vec::new(), Vec::new()),
        }
    }
}

/// An AMediaDataSource over bytes in memory, set as `e`'s source (its user data freed when the extractor closes it).
fn memory_source(e: &mut Extractor, bytes: Arc<Vec<u8>>) -> media_status_t {
    unsafe extern "C" fn read_at(user: *mut c_void, offset: i64, buffer: *mut c_void, size: usize) -> isize {
        // SAFETY: `user` is the boxed Arc set below, alive until `close`; `buffer` holds `size` bytes.
        let bytes = unsafe { &*(user as *const Arc<Vec<u8>>) };
        if offset < 0 || offset as usize >= bytes.len() {
            return -1;
        }
        let n = size.min(bytes.len() - offset as usize);
        // SAFETY: as above.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr().add(offset as usize), buffer.cast::<u8>(), n) };
        n as isize
    }
    unsafe extern "C" fn get_size(user: *mut c_void) -> isize {
        // SAFETY: as above.
        unsafe { (*(user as *const Arc<Vec<u8>>)).len() as isize }
    }
    unsafe extern "C" fn close(user: *mut c_void) {
        // SAFETY: the box made below, freed once (the extractor calls close once).
        drop(unsafe { Box::from_raw(user as *mut Arc<Vec<u8>>) });
    }
    // SAFETY: a new data source given its callbacks and user data, then set as the extractor's (kept with it and
    // deleted after it: Extractor's drop).
    unsafe {
        let source = AMediaDataSource_new();
        if source.is_null() {
            return -1;
        }
        AMediaDataSource_setUserdata(source, Box::into_raw(Box::new(bytes)).cast());
        AMediaDataSource_setReadAt(source, read_at);
        AMediaDataSource_setGetSize(source, get_size);
        AMediaDataSource_setClose(source, close);
        e.1 = source;
        AMediaExtractor_setDataSourceCustom(e.0, source)
    }
}
