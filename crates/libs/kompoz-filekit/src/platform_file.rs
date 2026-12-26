//! A file or a folder (FileKit's `PlatformFile`): a path, or on Android a `content://` URI the
//! system's picker gave, reached through the platform ([`ContentFiles`]). What tells about it answers at once;
//! reading and writing suspend, done on a worker thread (Kotlin's suspend functions on `Dispatchers.IO`).
//!
//! Errors are Kotlin's exceptions, as FileKit's are (KompozR's `kt::throw`: a panic a Kotlin `try` catches):
//! an `IOException` where a file can't be read, written, made or deleted.

use kompoz_coroutines::with_background;
use kompoz_runtime::kt::panic_kt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

// ---- files that aren't paths ----------------------------------------------------------------------------------

/// What the platform tells of a file that isn't a path.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ContentFileInfo {
    pub name: String,
    /// Bytes; -1 when not known.
    pub size: i64,
    /// Empty when not known.
    pub mime_type: String,
    /// Milliseconds since the epoch; 0 when not known.
    pub last_modified: i64,
    pub directory: bool,
}

/// Files that aren't paths (Android's `content://` URIs; the web's picked files, kept by the page), reached through the platform, which sets them as it
/// starts ([`set_content_files`]); any thread calls them (a file is read on a worker).
#[derive(Clone)]
pub struct ContentFiles {
    /// Its bytes; none if it can't be read.
    pub read: Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>,
    /// It written with these bytes (replaced, truncated); whether it was.
    pub write: Arc<dyn Fn(&str, &[u8]) -> bool + Send + Sync>,
    /// What it is; none: it isn't there.
    pub query: Arc<dyn Fn(&str) -> Option<ContentFileInfo> + Send + Sync>,
    /// A folder's children: each one's URI and name.
    pub children: Arc<dyn Fn(&str) -> Vec<(String, String)> + Send + Sync>,
    /// A new file (or folder: `true`) of that name in a folder: its URI, none if it couldn't be made.
    pub create: Arc<dyn Fn(&str, &str, bool) -> Option<String> + Send + Sync>,
    /// It deleted; whether it was.
    pub remove: Arc<dyn Fn(&str) -> bool + Send + Sync>,
    /// Its access kept after the app restarts (a folder's: its tree's, which the picker's grant is on); why not if
    /// it can't be.
    pub persist: Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>,
}

static CONTENT_FILES: Mutex<Option<ContentFiles>> = Mutex::new(None);

/// The platform's way to files that aren't paths (Android's, as it starts); none: there are none.
pub fn set_content_files(files: Option<ContentFiles>) {
    *CONTENT_FILES.lock().unwrap_or_else(|e| e.into_inner()) = files;
}

fn content() -> Option<ContentFiles> {
    CONTENT_FILES.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether `path` is a `content://` URI (Android's: reached through [`ContentFiles`]).
pub fn is_content_uri(path: &str) -> bool {
    path.starts_with("content://")
}

fn query(uri: &str) -> Option<ContentFileInfo> {
    content().and_then(|c| (c.query)(uri))
}

fn hex(c: u8) -> Option<u8> {
    (c as char).to_digit(16).map(|d| d as u8)
}

/// `file:///home/a%20b.txt` is `/home/a b.txt` (`file:///C:/x` on Windows: `C:/x`): what a portal gives back.
fn path_of_file_uri(uri: &str) -> String {
    let mut rest = &uri["file://".len()..];
    if rest.starts_with("localhost/") {
        rest = &rest["localhost".len()..];
    }
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push(hi * 16 + lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let mut out = String::from_utf8_lossy(&out).into_owned();
    if cfg!(windows) && out.len() > 2 && out.as_bytes()[0] == b'/' && out.as_bytes()[2] == b':' {
        out.remove(0);
    }
    out
}

/// The common types by extension, where the system doesn't say (a path's).
fn mime_of_extension(extension: &str) -> Option<&'static str> {
    const TYPES: &[(&str, &str)] = &[
        ("txt", "text/plain"),
        ("md", "text/markdown"),
        ("csv", "text/csv"),
        ("html", "text/html"),
        ("htm", "text/html"),
        ("css", "text/css"),
        ("js", "text/javascript"),
        ("json", "application/json"),
        ("xml", "application/xml"),
        ("pdf", "application/pdf"),
        ("zip", "application/zip"),
        ("gz", "application/gzip"),
        ("png", "image/png"),
        ("jpg", "image/jpeg"),
        ("jpeg", "image/jpeg"),
        ("gif", "image/gif"),
        ("webp", "image/webp"),
        ("bmp", "image/bmp"),
        ("svg", "image/svg+xml"),
        ("heic", "image/heic"),
        ("avif", "image/avif"),
        ("mp4", "video/mp4"),
        ("webm", "video/webm"),
        ("mov", "video/quicktime"),
        ("mkv", "video/x-matroska"),
        ("mp3", "audio/mpeg"),
        ("wav", "audio/wav"),
        ("ogg", "audio/ogg"),
        ("flac", "audio/flac"),
        ("m4a", "audio/mp4"),
        ("ttf", "font/ttf"),
        ("otf", "font/otf"),
        ("woff2", "font/woff2"),
    ];
    let e = extension.to_ascii_lowercase();
    TYPES.iter().find(|(x, _)| *x == e).map(|(_, t)| *t)
}

/// An `IOException` (Kotlin's, as FileKit's operations throw).
#[track_caller]
fn io_error(what: &str) -> ! {
    panic_kt("IOException", what)
}

// ---- PlatformFile -----------------------------------------------------------------------------------------------

/// A child of a picked folder that isn't there yet (`resolve` on Android): made where it is written.
#[derive(Clone, Debug)]
struct Pending {
    parent: Arc<PlatformFile>,
    name: String,
}

/// A file or a folder (FileKit's `PlatformFile`): a path, or on Android a `content://` URI the system's picker gave
/// (a `file://` one is taken as its path). Equal to another of the same path.
///
/// Kotlin: `PlatformFile`
#[derive(Clone, Debug, Default)]
pub struct PlatformFile {
    path: String,
    /// A content URI's name as its folder's `list()` gave it (none asked again).
    known_name: Option<String>,
    pending: Option<Pending>,
}

impl PartialEq for PlatformFile {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}
impl Eq for PlatformFile {}
impl std::hash::Hash for PlatformFile {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.path.hash(state);
    }
}

impl std::fmt::Display for PlatformFile {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.path)
    }
}

/// Kotlin's `toString()`: its path (FileKit's).
impl kompoz_runtime::kt::KtToString for PlatformFile {
    fn kt_write(&self, out: &mut String) {
        out.push_str(&self.path);
    }
}

/// FileKit's `PlatformFile(…)`, its overloads by their arguments: `PlatformFile(path)` (a `String`, a `file://` URI
/// taken as its path), `PlatformFile((parent, child))` (a child of a folder, by its name or a relative path).
pub fn PlatformFile(args: impl PlatformFileArgs) -> PlatformFile {
    args.platform_file()
}

/// What [`PlatformFile()`](fn@PlatformFile) is given: Kotlin's arguments, one as itself, several as a tuple.
pub trait PlatformFileArgs {
    fn platform_file(self) -> PlatformFile;
}
/// Kotlin: `PlatformFile(path: String)`
impl PlatformFileArgs for String {
    fn platform_file(self) -> PlatformFile {
        PlatformFile::new(self)
    }
}
impl PlatformFileArgs for &str {
    fn platform_file(self) -> PlatformFile {
        PlatformFile::new(self)
    }
}
impl PlatformFileArgs for &String {
    fn platform_file(self) -> PlatformFile {
        PlatformFile::new(self.as_str())
    }
}
impl PlatformFileArgs for PathBuf {
    fn platform_file(self) -> PlatformFile {
        PlatformFile::new(self.to_string_lossy().into_owned())
    }
}
impl PlatformFileArgs for &Path {
    fn platform_file(self) -> PlatformFile {
        PlatformFile::new(self.to_string_lossy().into_owned())
    }
}
/// Kotlin: `PlatformFile(parent: PlatformFile, child: String)`
impl<S: AsRef<str>> PlatformFileArgs for (PlatformFile, S) {
    fn platform_file(self) -> PlatformFile {
        self.0.resolve(self.1.as_ref())
    }
}
impl<S: AsRef<str>> PlatformFileArgs for (&PlatformFile, S) {
    fn platform_file(self) -> PlatformFile {
        self.0.resolve(self.1.as_ref())
    }
}

/// A path as a `Path` (and back): Rust's paths are the OS's strings already.
fn path_of(s: &str) -> &Path {
    Path::new(s)
}
fn string_of(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

impl PlatformFile {
    /// The file at `path` (a `file://` URI is taken as its path).
    pub fn new(path: impl Into<String>) -> PlatformFile {
        let path = path.into();
        let path = if path.starts_with("file://") { path_of_file_uri(&path) } else { path };
        PlatformFile { path, known_name: None, pending: None }
    }

    /// Its path, or its URI (Android's content files).
    pub fn path(&self) -> String {
        self.path.clone()
    }

    /// Its path, borrowed.
    pub fn path_str(&self) -> &str {
        &self.path
    }

    /// Its name: `notes.txt` (a content URI's display name).
    pub fn name(&self) -> String {
        if let Some(p) = &self.pending {
            return p.name.clone();
        }
        if let Some(n) = &self.known_name {
            return n.clone();
        }
        if is_content_uri(&self.path) {
            if let Some(info) = query(&self.path) {
                return info.name;
            }
            // (…/document/primary%3ADownload%2Fa.txt: what follows the last `/` or escaped separator)
            let at = self.path.rfind(['/', '%']);
            let mut tail = &self.path[at.map_or(0, |i| i + 1)..];
            if at.is_some_and(|i| self.path.as_bytes()[i] == b'%') && tail.len() >= 2 {
                tail = &tail[2..];
            }
            return tail.to_string();
        }
        path_of(&self.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// Its extension: `txt`; empty if it has none.
    pub fn extension(&self) -> String {
        let n = self.name();
        n.rfind('.').map(|dot| n[dot + 1..].to_string()).unwrap_or_default()
    }

    /// Its name without its extension: `notes`.
    pub fn name_without_extension(&self) -> String {
        let n = self.name();
        match n.rfind('.') {
            Some(dot) => n[..dot].to_string(),
            None => n,
        }
    }

    /// Its size in bytes; -1 when not known.
    pub fn size(&self) -> i64 {
        if is_content_uri(&self.path) {
            return query(&self.path).map_or(-1, |i| i.size);
        }
        fs::metadata(&self.path).map_or(-1, |m| m.len() as i64)
    }

    pub fn exists(&self) -> bool {
        if is_content_uri(&self.path) {
            return query(&self.path).is_some();
        }
        fs::exists(&self.path).unwrap_or(false)
    }

    pub fn is_directory(&self) -> bool {
        if is_content_uri(&self.path) {
            return query(&self.path).is_some_and(|i| i.directory);
        }
        path_of(&self.path).is_dir()
    }

    pub fn is_regular_file(&self) -> bool {
        if is_content_uri(&self.path) {
            return query(&self.path).is_some_and(|i| !i.directory);
        }
        path_of(&self.path).is_file()
    }

    /// Whether its path is absolute (a content URI is).
    pub fn is_absolute(&self) -> bool {
        is_content_uri(&self.path) || path_of(&self.path).is_absolute()
    }

    /// The folder it is in; none for a root, a lone name or a content URI.
    pub fn parent(&self) -> Option<PlatformFile> {
        if is_content_uri(&self.path) || self.path.is_empty() {
            return None;
        }
        let up = path_of(&self.path).parent()?;
        (!up.as_os_str().is_empty()).then(|| PlatformFile::new(string_of(up)))
    }

    /// Its path made absolute (from the working directory); a content URI as it is.
    pub fn absolute_path(&self) -> String {
        if is_content_uri(&self.path) {
            return self.path.clone();
        }
        std::path::absolute(&self.path).map(|p| string_of(&p)).unwrap_or_else(|_| self.path.clone())
    }

    /// It at its absolute path.
    pub fn absolute_file(&self) -> PlatformFile {
        PlatformFile::new(self.absolute_path())
    }

    /// A path under this folder (`"a/b.txt"`; Kotlin's `file / "a"` too). Under a picked folder on Android each part
    /// is found among its children's names; one that isn't there yet is made where it is written (or
    /// `create_directories`).
    pub fn resolve(&self, relative: &str) -> PlatformFile {
        if !is_content_uri(&self.path) {
            return PlatformFile::new(string_of(&path_of(&self.path).join(relative)));
        }
        let mut at = self.clone();
        for part in relative.split('/') {
            if part.is_empty() || part == "." {
                continue;
            }
            let found = if at.pending.is_none() { at.list().into_iter().find(|c| c.name() == part) } else { None };
            at = found.unwrap_or_else(|| PlatformFile {
                path: format!("{}/{part}", at.path),
                known_name: None,
                pending: Some(Pending { parent: Arc::new(at.clone()), name: part.to_string() }),
            });
        }
        at
    }

    /// A folder's files and folders (a picked folder's on Android too), by their paths; none for a file.
    pub fn list(&self) -> Vec<PlatformFile> {
        if is_content_uri(&self.path) {
            if self.pending.is_some() {
                return Vec::new();
            }
            let Some(c) = content() else { return Vec::new() };
            return (c.children)(&self.path)
                .into_iter()
                .map(|(uri, name)| PlatformFile { path: uri, known_name: Some(name), pending: None })
                .collect();
        }
        let mut out: Vec<PlatformFile> = fs::read_dir(&self.path)
            .map(|dir| dir.flatten().map(|e| PlatformFile::new(string_of(&e.path()))).collect())
            .unwrap_or_default();
        out.sort_by(|a, b| a.path.cmp(&b.path));
        out
    }

    /// Its MIME type (`text/plain`), by its extension for a path; none when not known (and for a folder).
    pub fn mime_type(&self) -> Option<String> {
        if is_content_uri(&self.path) {
            return query(&self.path).filter(|i| !i.mime_type.is_empty() && !i.directory).map(|i| i.mime_type);
        }
        if self.is_directory() {
            return None;
        }
        mime_of_extension(&self.extension()).map(str::to_string)
    }

    /// When it was last changed; the epoch when not known.
    pub fn last_modified(&self) -> SystemTime {
        if is_content_uri(&self.path) {
            let ms = query(&self.path).map_or(0, |i| i.last_modified);
            return SystemTime::UNIX_EPOCH + Duration::from_millis(ms.max(0) as u64);
        }
        fs::metadata(&self.path).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
    }

    /// What keeps it to be opened again in a later run (FileKit's bookmark): on Android the picked URI's access is
    /// kept by the system too (`takePersistableUriPermission`; a picked folder's on its tree, where the folder
    /// picker's grant is); elsewhere its path. Where the access can't be kept (a photo picker's file, a page's), the
    /// bookmark is still its URI and why is logged (FileKit's would throw).
    pub fn bookmark_data(&self) -> Vec<u8> {
        if is_content_uri(&self.path)
            && let Some(c) = content()
            && let Err(why) = (c.persist)(&self.path)
        {
            kompoz_platform_sys::system::log(&format!(
                "kompoz: filekit: the access to {} isn't kept for later runs: {why}",
                self.path
            ));
        }
        self.path.as_bytes().to_vec()
    }

    /// The file a bookmark was taken of.
    ///
    /// Kotlin: `PlatformFile.fromBookmarkData(data: ByteArray): PlatformFile`
    pub fn from_bookmark_data(data: &[u8]) -> PlatformFile {
        PlatformFile::new(String::from_utf8_lossy(data).into_owned())
    }

    // ---- suspending: done on a worker thread (they throw an IOException where they can't: here, on the thread
    // that waits, the worker handing back why) ----

    /// Its bytes.
    pub async fn read_bytes(&self) -> Vec<u8> {
        let file = self.clone();
        with_background(move || file.read_now()).await.unwrap_or_else(|e| io_error(&e))
    }

    /// Its text (UTF-8).
    pub async fn read_string(&self) -> String {
        let bytes = self.read_bytes().await;
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// It written with `source`'s bytes (bytes, or another file's), made (with its folder) or replaced.
    ///
    /// Kotlin: `write(bytes: ByteArray)`
    pub async fn write(&self, source: impl WriteSource) {
        let file = self.clone();
        let source = source.into_source();
        let written = with_background(move || {
            let bytes = match source {
                Source::Bytes(b) => b,
                Source::File(f) => f.read_now()?,
            };
            file.write_now(&bytes)
        });
        written.await.unwrap_or_else(|e| io_error(&e))
    }

    /// It written with `text` (UTF-8).
    pub async fn write_string(&self, text: impl Into<String>) {
        self.write(text.into().into_bytes()).await
    }

    // ---- done at once, where they're called ----

    /// It copied into a folder (under its own name) or as the file `target`.
    pub fn copy_to(&self, target: &PlatformFile) {
        let to = if target.is_directory() { target.resolve(&self.name()) } else { target.clone() };
        self.read_now().and_then(|bytes| to.write_now(&bytes)).unwrap_or_else(|e| io_error(&e));
    }

    /// It made as a folder, with those it is in.
    pub fn create_directories(&self) {
        self.make_directories().unwrap_or_else(|e| io_error(&e));
    }

    /// It deleted: a file, or a folder with all it holds (Kotlin's `delete()`); one that isn't there throws when
    /// `must_exist`.
    ///
    /// Kotlin: `delete(mustExist: Boolean = true)`
    pub fn delete(&self, must_exist: bool) {
        if !self.exists() {
            if must_exist {
                io_error(&format!("kompoz: there is no {}", self.path));
            }
            return;
        }
        if is_content_uri(&self.path) {
            if !content().is_some_and(|c| (c.remove)(&self.resolved_uri())) {
                io_error(&format!("kompoz: can't delete {}", self.path));
            }
            return;
        }
        let p = path_of(&self.path);
        let done = if p.is_dir() { fs::remove_dir_all(p) } else { fs::remove_file(p) };
        if let Err(e) = done {
            io_error(&format!("kompoz: can't delete {}: {e}", self.path));
        }
    }

    // ---- the work itself (on whatever thread: why it failed handed back, thrown where it is waited for) ----

    fn make_directories(&self) -> Result<(), String> {
        if is_content_uri(&self.path) {
            let Some(p) = &self.pending else { return Ok(()) }; // (there already)
            p.parent.make_directories()?;
            let parent = p.parent.made_uri()?;
            return content()
                .and_then(|c| (c.create)(&parent, &p.name, true))
                .map(|_| ())
                .ok_or_else(|| format!("kompoz: can't make {}", p.name));
        }
        fs::create_dir_all(&self.path).map_err(|e| format!("kompoz: can't make {}: {e}", self.path))
    }

    fn read_now(&self) -> Result<Vec<u8>, String> {
        if is_content_uri(&self.path) {
            return content()
                .and_then(|c| (c.read)(&self.resolved_uri()))
                .ok_or_else(|| format!("kompoz: can't read {}", self.path));
        }
        fs::read(&self.path).map_err(|e| format!("kompoz: can't open {}: {e}", self.path))
    }

    fn write_now(&self, bytes: &[u8]) -> Result<(), String> {
        if is_content_uri(&self.path) {
            let c = content().ok_or_else(|| format!("kompoz: can't write {}", self.path))?;
            let uri = match &self.pending {
                // (a child of a picked folder not made yet)
                Some(p) => {
                    p.parent.make_directories()?;
                    (c.create)(&p.parent.made_uri()?, &p.name, false)
                        .ok_or_else(|| format!("kompoz: can't make {}", p.name))?
                }
                None => self.path.clone(),
            };
            return if (c.write)(&uri, bytes) { Ok(()) } else { Err(format!("kompoz: can't write {uri}")) };
        }
        let p = path_of(&self.path);
        if let Some(dir) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
            let _ = fs::create_dir_all(dir);
        }
        fs::write(p, bytes).map_err(|e| format!("kompoz: can't write {}: {e}", self.path))
    }

    /// A folder just made (or there already): its URI, to make things in. Not found among its parent's children, it
    /// is an error — the path it was resolved as isn't a document's URI (a provider takes such a URI for the
    /// document whose URI it starts with: what is made there would land in that folder instead).
    fn made_uri(&self) -> Result<String, String> {
        self.found_uri().ok_or_else(|| format!("kompoz: {} was made but isn't found in its folder", self.path))
    }

    /// A child made since it was resolved: its URI now (the path it was resolved as where it isn't found).
    fn resolved_uri(&self) -> String {
        self.found_uri().unwrap_or_else(|| self.path.clone())
    }

    /// Its URI: its own, or — a child made since it was resolved — found among its parent's children (none where
    /// it isn't there).
    fn found_uri(&self) -> Option<String> {
        let Some(p) = &self.pending else { return Some(self.path.clone()) };
        PlatformFile::new(p.parent.found_uri()?).list().into_iter().find(|c| c.name() == p.name).map(|c| c.path)
    }
}

/// Kotlin's `file / "name"`: [`PlatformFile::resolve`].
impl std::ops::Div<&str> for &PlatformFile {
    type Output = PlatformFile;
    fn div(self, child: &str) -> PlatformFile {
        self.resolve(child)
    }
}
impl std::ops::Div<&str> for PlatformFile {
    type Output = PlatformFile;
    fn div(self, child: &str) -> PlatformFile {
        self.resolve(child)
    }
}

/// What [`PlatformFile::write`] writes: bytes, or another file's.
pub enum Source {
    Bytes(Vec<u8>),
    File(PlatformFile),
}

/// What [`PlatformFile::write`] takes (Kotlin's overloads: `write(bytes: ByteArray)`, `write(source: PlatformFile)`).
pub trait WriteSource {
    fn into_source(self) -> Source;
}
impl WriteSource for Vec<u8> {
    fn into_source(self) -> Source {
        Source::Bytes(self)
    }
}
impl WriteSource for &[u8] {
    fn into_source(self) -> Source {
        Source::Bytes(self.to_vec())
    }
}
impl<const N: usize> WriteSource for [u8; N] {
    fn into_source(self) -> Source {
        Source::Bytes(self.to_vec())
    }
}
impl WriteSource for &Vec<u8> {
    fn into_source(self) -> Source {
        Source::Bytes(self.clone())
    }
}
impl WriteSource for PlatformFile {
    fn into_source(self) -> Source {
        Source::File(self)
    }
}
impl WriteSource for &PlatformFile {
    fn into_source(self) -> Source {
        Source::File(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uris_are_their_paths() {
        assert_eq!(path_of_file_uri("file:///tmp/a%C3%A7%20b.txt"), "/tmp/aç b.txt");
        assert_eq!(path_of_file_uri("file://localhost/etc/x"), "/etc/x");
        assert_eq!(path_of_file_uri("file:///a%2"), "/a%2");
    }

    #[test]
    fn content_uris_name_their_last_part() {
        let f = PlatformFile::new("content://p/document/primary%3ADownload%2Fa.txt");
        assert_eq!(f.name(), "a.txt");
        assert!(f.is_absolute() && f.parent().is_none());
    }
}
