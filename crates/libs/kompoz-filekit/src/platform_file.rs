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
    /// (stage 21) It opened by its file descriptor, read or written as a file without all of it in memory: mode `r`
    /// (read), `wt` (written from empty) or `wa` (written after what it holds); none where the platform can't (the
    /// web's: read and written whole, through `read` and `write`).
    pub open: Arc<dyn Fn(&str, &str) -> Option<fs::File> + Send + Sync>,
    /// (stage 21) It renamed by its provider (Android's `DocumentsContract.renameDocument`): its URI now; none where
    /// the provider can't (it is copied under the new name then, and deleted).
    pub rename: Arc<dyn Fn(&str, &str) -> Option<String> + Send + Sync>,
    /// (stage 21) It copied by its provider into the folder of the second URI, under its own name
    /// (`DocumentsContract.copyDocument`): the copy's URI; none where the provider can't (it is copied as a stream
    /// then).
    pub copy: Arc<dyn Fn(&str, &str) -> Option<String> + Send + Sync>,
    /// (stage 21) It moved by its provider into the folder of the second URI (`DocumentsContract.moveDocument`): its
    /// URI now; none where the provider can't (it is copied as a stream then, and deleted).
    pub move_to: Arc<dyn Fn(&str, &str) -> Option<String> + Send + Sync>,
    /// (stage 21) The folder it is in, as its provider says (`DocumentsContract.findDocumentPath`); none where that
    /// isn't known.
    pub parent: Arc<dyn Fn(&str) -> Option<String> + Send + Sync>,
}

/// (stage 21) None of it: no file there, nothing done — what a platform's or a test's own leaves out
/// (`..ContentFiles::default()`).
impl Default for ContentFiles {
    fn default() -> ContentFiles {
        ContentFiles {
            read: Arc::new(|_| None),
            write: Arc::new(|_, _| false),
            query: Arc::new(|_| None),
            children: Arc::new(|_| Vec::new()),
            create: Arc::new(|_, _, _| None),
            remove: Arc::new(|_| false),
            persist: Arc::new(|_| Err("its access can't be kept here".into())),
            open: Arc::new(|_, _| None),
            rename: Arc::new(|_, _| None),
            copy: Arc::new(|_, _| None),
            move_to: Arc::new(|_, _| None),
            parent: Arc::new(|_| None),
        }
    }
}

static CONTENT_FILES: Mutex<Option<ContentFiles>> = Mutex::new(None);

/// The platform's way to files that aren't paths (Android's, as it starts); none: there are none.
pub fn set_content_files(files: Option<ContentFiles>) {
    *CONTENT_FILES.lock().unwrap_or_else(|e| e.into_inner()) = files;
}

fn content() -> Option<ContentFiles> {
    CONTENT_FILES.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

// ---- the media scanner ------------------------------------------------------------------------------------------

/// (stage 21) The platform's media scanner (Android's `MediaScannerConnection.scanFile`): the files (paths) told to
/// the system's media index, each one's `content://` URI there given back in their order (none: not media, or gone
/// from the index — a deleted file's entry is removed). Called on a worker thread, as long as the scan takes.
pub type MediaScanner = Arc<dyn Fn(&[String]) -> Vec<Option<String>> + Send + Sync>;

static MEDIA_SCANNER: Mutex<Option<MediaScanner>> = Mutex::new(None);

/// (stage 21) The platform's media scanner (Android's, as the library loads; a test's); none: there is none (the
/// desktops' galleries read the folders themselves).
pub fn set_media_scanner(scanner: Option<MediaScanner>) {
    *MEDIA_SCANNER.lock().unwrap_or_else(|e| e.into_inner()) = scanner;
}

pub(crate) fn media_scanner() -> Option<MediaScanner> {
    MEDIA_SCANNER.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Paths changed (written, made, copied, moved, renamed, deleted) told to the media scanner where there is one, on a
/// worker thread, not waited for: a gallery sees a picture copied into `Pictures/` at once.
fn scan_changed(paths: Vec<String>) {
    let paths: Vec<String> = paths.into_iter().filter(|p| !p.is_empty() && !is_content_uri(p)).collect();
    if paths.is_empty() {
        return;
    }
    if let Some(scanner) = media_scanner() {
        kompoz_coroutines::run_in_background(move || {
            let _ = scanner(&paths);
        });
    }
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

    /// Its MIME type (`text/plain`): a content URI's as its provider says, a path's by its name (kompoz-mime's
    /// table: `Makefile`, `notes.txt`, `backup.tar.gz`); none when not known (and for a folder).
    pub fn mime_type(&self) -> Option<String> {
        if is_content_uri(&self.path) {
            return query(&self.path).filter(|i| !i.mime_type.is_empty() && !i.directory).map(|i| i.mime_type);
        }
        if self.is_directory() {
            return None;
        }
        // (kompoz-mime's table: by its whole name where it is one of those known so, else by its extension)
        kompoz_mime::guess_content_type_from_name(&self.name()).map(str::to_string)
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
        let written = with_background(move || match source {
            Source::Bytes(b) => file.write_now(&b),
            // (another file's: as a stream, not all of it in memory)
            Source::File(f) => f.copy_file_now(&file, &mut Progress::none()).map(|_| file.changed()),
        });
        written.await.unwrap_or_else(|e| io_error(&e))
    }

    /// It written with `text` (UTF-8).
    pub async fn write_string(&self, text: impl Into<String>) {
        self.write(text.into().into_bytes()).await
    }

    /// (stage 21) It copied into a folder (under its own name) or as `target` (a file there replaced), as
    /// [`copy_to`](PlatformFile::copy_to) does, on a worker thread; `on_progress` told, on the coroutine's thread, the
    /// bytes copied so far and of all (-1 when not known) as they go. A folder is copied with all it holds. The
    /// copy is given back (on Android its URI is the provider's).
    ///
    /// Kotlin: `copyTo(destination: PlatformFile, onProgress: (Long, Long) -> Unit): PlatformFile`
    pub async fn copy_to_with_progress(
        &self,
        target: &PlatformFile,
        on_progress: impl FnMut(i64, i64),
    ) -> PlatformFile {
        let (from, target) = (self.clone(), target.clone());
        with_progress(on_progress, move |progress| from.copy_into(&target, progress))
            .await
            .unwrap_or_else(|e| io_error(&e))
    }

    /// (stage 21) It moved into a folder (under its own name) or as `target` (a file there replaced), on a worker
    /// thread: renamed where it stays on the same disk (one provider's, on Android: `DocumentsContract.moveDocument`
    /// where the provider moves), else copied and deleted. Where it is now is given back.
    ///
    /// Kotlin: `moveTo(destination: PlatformFile): PlatformFile`
    pub async fn move_to(&self, target: &PlatformFile) -> PlatformFile {
        self.move_to_with_progress(target, |_, _| {}).await
    }

    /// (stage 21) [`move_to`](PlatformFile::move_to), `on_progress` told the bytes copied so far and of all as
    /// they go where it is copied (once, all of it, where it is only renamed).
    ///
    /// Kotlin: `moveTo(destination: PlatformFile, onProgress: (Long, Long) -> Unit): PlatformFile`
    pub async fn move_to_with_progress(
        &self,
        target: &PlatformFile,
        on_progress: impl FnMut(i64, i64),
    ) -> PlatformFile {
        let (from, target) = (self.clone(), target.clone());
        with_progress(on_progress, move |progress| from.move_into(&target, progress))
            .await
            .unwrap_or_else(|e| io_error(&e))
    }

    /// (stage 21) It renamed to `new_name` in its folder, on a worker thread (on Android by its provider,
    /// `DocumentsContract.renameDocument`, else copied under the new name and deleted). A name with a `/`, or one
    /// taken in the folder already, throws. It under its new name is given back (on Android a new URI).
    ///
    /// Kotlin: `rename(newName: String): PlatformFile`
    pub async fn rename(&self, new_name: impl Into<String>) -> PlatformFile {
        let (file, name) = (self.clone(), new_name.into());
        with_background(move || file.rename_now(&name)).await.unwrap_or_else(|e| io_error(&e))
    }

    // ---- done at once, where they're called ----

    /// It copied into a folder (under its own name) or as the file `target`: as a stream, not all of it in memory
    /// (on Android by its provider where both are one provider's and it copies: `DocumentsContract.copyDocument`);
    /// a folder with all it holds.
    pub fn copy_to(&self, target: &PlatformFile) {
        self.copy_into(target, &mut Progress::none()).unwrap_or_else(|e| io_error(&e));
    }

    /// (stage 21) It read as a stream (Kotlin's `RawSource`), not all of it in memory: a path's file, or on Android
    /// a document opened by its file descriptor (the web's picked files: their bytes). Blocks as it reads: read it on
    /// a worker (`with_context(Dispatchers.IO)`) where it is large.
    ///
    /// Kotlin: `source(): RawSource`
    pub fn source(&self) -> PlatformFileSource {
        self.open_source().unwrap_or_else(|e| io_error(&e))
    }

    /// (stage 21) It written as a stream (Kotlin's `RawSink`): from empty, or after what it holds where `append`;
    /// made (with its folder, or in a picked folder) where it isn't there. A path's file, or on Android a document
    /// opened by its file descriptor; elsewhere (the web's) written whole as it is flushed or dropped. The media
    /// scanner is told of it as it is dropped (Android).
    ///
    /// Kotlin: `sink(append: Boolean = false): RawSink`
    pub fn sink(&self, append: bool) -> PlatformFileSink {
        self.open_sink(append).unwrap_or_else(|e| io_error(&e))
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
        self.delete_now().unwrap_or_else(|e| io_error(&e));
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
        fs::write(p, bytes).map_err(|e| format!("kompoz: can't write {}: {e}", self.path))?;
        self.changed();
        Ok(())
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

    // ---- (stage 21) streams, copies, moves and renames ----

    /// The media scanner told it changed (a path's: Android's galleries see it; nothing elsewhere).
    fn changed(&self) {
        scan_changed(vec![self.path.clone()]);
    }

    /// Its bytes, a folder's all it holds; -1 when not known.
    fn total_size(&self) -> i64 {
        if self.is_directory() { self.list().iter().map(|c| c.total_size().max(0)).sum() } else { self.size() }
    }

    /// Where it goes copied or moved to `target`: into it under its own name where it is a folder, else as it.
    fn destination(&self, target: &PlatformFile) -> PlatformFile {
        if target.is_directory() { target.resolve(&self.name()) } else { target.clone() }
    }

    /// A child of a folder just made (none in it yet): made where it is written, without its folder listed.
    fn fresh_child(&self, name: &str) -> PlatformFile {
        if !is_content_uri(&self.path) {
            return self.resolve(name);
        }
        PlatformFile {
            path: format!("{}/{name}", self.path),
            known_name: None,
            pending: Some(Pending { parent: Arc::new(self.clone()), name: name.to_string() }),
        }
    }

    fn open_source(&self) -> Result<PlatformFileSource, String> {
        if is_content_uri(&self.path) {
            let c = content().ok_or_else(|| format!("kompoz: can't read {}", self.path))?;
            let uri = self.resolved_uri();
            if let Some(file) = (c.open)(&uri, "r") {
                return Ok(PlatformFileSource(SourceKind::File(file)));
            }
            let bytes = (c.read)(&uri).ok_or_else(|| format!("kompoz: can't read {}", self.path))?;
            return Ok(PlatformFileSource(SourceKind::Bytes(std::io::Cursor::new(bytes))));
        }
        if path_of(&self.path).is_dir() {
            return Err(format!("kompoz: {} is a folder", self.path));
        }
        let file = fs::File::open(&self.path).map_err(|e| format!("kompoz: can't open {}: {e}", self.path))?;
        Ok(PlatformFileSource(SourceKind::File(file)))
    }

    fn open_sink(&self, append: bool) -> Result<PlatformFileSink, String> {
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
            let made = PlatformFile::new(uri.clone());
            let kind = match (c.open)(&uri, if append { "wa" } else { "wt" }) {
                Some(file) => SinkKind::File(file),
                None => SinkKind::Whole {
                    bytes: if append { (c.read)(&uri).unwrap_or_default() } else { Vec::new() },
                    dirty: true,
                    write: c.write.clone(),
                },
            };
            return Ok(PlatformFileSink { kind, file: made, scan: true });
        }
        let p = path_of(&self.path);
        if let Some(dir) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
            let _ = fs::create_dir_all(dir);
        }
        let file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .append(append)
            .truncate(!append)
            .open(p)
            .map_err(|e| format!("kompoz: can't write {}: {e}", self.path))?;
        Ok(PlatformFileSink { kind: SinkKind::File(file), file: self.clone(), scan: true })
    }

    /// It copied to `target` (into it where it is a folder), the media scanner told: the copy.
    fn copy_into(&self, target: &PlatformFile, progress: &mut Progress) -> Result<PlatformFile, String> {
        let to = self.destination(target);
        progress.set_total(self.total_size());
        let copy = self.copy_now(&to, progress)?;
        copy.changed();
        Ok(copy)
    }

    /// It copied as `to` (a folder with all it holds; by its provider where both are one provider's and it copies):
    /// the copy.
    fn copy_now(&self, to: &PlatformFile, progress: &mut Progress) -> Result<PlatformFile, String> {
        if let Some(copied) = self.by_provider(to, |c| &c.copy)? {
            progress.add(self.total_size().max(0) as u64);
            return Ok(copied);
        }
        if !self.is_directory() {
            return self.copy_file_now(to, progress);
        }
        if let (Some(from), Some(into)) = (canonical(self), to.parent().as_ref().and_then(canonical))
            && into.starts_with(&from)
        {
            return Err(format!("kompoz: can't copy {} into itself", self.path));
        }
        let fresh = to.pending.is_some() || !to.exists();
        to.make_directories()?;
        let made = if is_content_uri(&to.path) { PlatformFile::new(to.made_uri()?) } else { to.clone() };
        for child in self.list() {
            let name = child.name();
            let into = if fresh { made.fresh_child(&name) } else { made.resolve(&name) };
            child.copy_now(&into, progress)?;
        }
        Ok(made)
    }

    /// A file's bytes copied into `to` as a stream (made, or replaced): the copy.
    fn copy_file_now(&self, to: &PlatformFile, progress: &mut Progress) -> Result<PlatformFile, String> {
        if let (Some(a), Some(b)) = (canonical(self), canonical(to))
            && a == b
        {
            // (copied onto itself: there already, and nothing to truncate)
            progress.add(self.size().max(0) as u64);
            return Ok(to.clone());
        }
        let mut from = self.open_source()?;
        let mut sink = to.open_sink(false)?;
        sink.scan = false;
        let mut buffer = vec![0u8; 256 * 1024];
        loop {
            use std::io::{Read, Write};
            let n = match from.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(format!("kompoz: can't read {}: {e}", self.path)),
            };
            sink.write_all(&buffer[..n]).map_err(|e| format!("kompoz: can't write {}: {e}", to.path))?;
            progress.add(n as u64);
        }
        sink.finish().map_err(|e| format!("kompoz: can't write {}: {e}", to.path))?;
        Ok(sink.file.clone())
    }

    /// Done by its provider (`op`: copy, move) where both are content URIs of one provider, `to` not there yet under
    /// its own name in a folder there is: where it is then (none: the provider doesn't, or it isn't such a case).
    fn by_provider(
        &self,
        to: &PlatformFile,
        op: impl Fn(&ContentFiles) -> &Arc<dyn Fn(&str, &str) -> Option<String> + Send + Sync>,
    ) -> Result<Option<PlatformFile>, String> {
        let Some(p) = &to.pending else { return Ok(None) };
        if !is_content_uri(&self.path) || authority(&self.path) != authority(&to.path) || p.name != self.name() {
            return Ok(None);
        }
        let Some(c) = content() else { return Ok(None) };
        p.parent.make_directories()?;
        let folder = p.parent.made_uri()?;
        Ok(op(&c)(&self.resolved_uri(), &folder).map(PlatformFile::new))
    }

    /// It moved to `target` (into it where it is a folder): renamed, moved by its provider, or copied and deleted;
    /// the media scanner told of both places.
    fn move_into(&self, target: &PlatformFile, progress: &mut Progress) -> Result<PlatformFile, String> {
        let to = self.destination(target);
        if !is_content_uri(&self.path) && !is_content_uri(&to.path) {
            if let (Some(a), Some(b)) = (canonical(self), canonical(&to))
                && a == b
            {
                return Ok(to);
            }
            if let Some(dir) = path_of(&to.path).parent().filter(|d| !d.as_os_str().is_empty()) {
                let _ = fs::create_dir_all(dir);
            }
            match fs::rename(&self.path, &to.path) {
                Ok(()) => {
                    progress.set_total(to.total_size());
                    progress.add(progress.total.max(0) as u64);
                    self.changed();
                    to.changed();
                    return Ok(to);
                }
                // (another disk: copied and deleted)
                Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {}
                Err(e) => return Err(format!("kompoz: can't move {} to {}: {e}", self.path, to.path)),
            }
        } else if let Some(moved) = self.by_provider(&to, |c| &c.move_to)? {
            progress.set_total(moved.total_size());
            progress.add(progress.total.max(0) as u64);
            return Ok(moved);
        }
        progress.set_total(self.total_size());
        let moved = self.copy_now(&to, progress)?;
        self.delete_now()?;
        moved.changed();
        Ok(moved)
    }

    fn rename_now(&self, name: &str) -> Result<PlatformFile, String> {
        if name.is_empty()
            || name == "."
            || name == ".."
            || name.contains('/')
            || (cfg!(windows) && name.contains('\\'))
        {
            return Err(format!("kompoz: {name:?} isn't a file's name"));
        }
        if is_content_uri(&self.path) {
            let c = content().ok_or_else(|| format!("kompoz: can't rename {}", self.path))?;
            let uri = self.resolved_uri();
            let folder = (c.parent)(&uri).map(PlatformFile::new);
            if let Some(f) = &folder
                && f.list().iter().any(|other| other.name() == name && other.path != uri)
            {
                return Err(format!("kompoz: there is a {name} in its folder already"));
            }
            if let Some(renamed) = (c.rename)(&uri, name) {
                return Ok(PlatformFile { path: renamed, known_name: Some(name.to_string()), pending: None });
            }
            // (a provider that renames nothing: copied under the new name, then deleted)
            let folder = folder.ok_or_else(|| {
                format!("kompoz: can't rename {}: its provider renames nothing and its folder isn't known", self.path)
            })?;
            let renamed = self.copy_now(&folder.fresh_child(name), &mut Progress::none())?;
            self.delete_now()?;
            return Ok(renamed);
        }
        let to = path_of(&self.path).with_file_name(name);
        // (only its case changed, on a disk that ignores case: it is itself)
        let itself = self.name().to_lowercase() == name.to_lowercase();
        if fs::symlink_metadata(&to).is_ok() && !itself {
            return Err(format!("kompoz: there is a {} already", string_of(&to)));
        }
        fs::rename(&self.path, &to).map_err(|e| format!("kompoz: can't rename {}: {e}", self.path))?;
        let renamed = PlatformFile::new(string_of(&to));
        self.changed();
        renamed.changed();
        Ok(renamed)
    }

    fn delete_now(&self) -> Result<(), String> {
        if is_content_uri(&self.path) {
            return if content().is_some_and(|c| (c.remove)(&self.resolved_uri())) {
                Ok(())
            } else {
                Err(format!("kompoz: can't delete {}", self.path))
            };
        }
        let p = path_of(&self.path);
        let done = if p.is_dir() { fs::remove_dir_all(p) } else { fs::remove_file(p) };
        done.map_err(|e| format!("kompoz: can't delete {}: {e}", self.path))?;
        self.changed();
        Ok(())
    }
}

/// A content URI's provider (`content://<authority>/…`).
fn authority(uri: &str) -> &str {
    let rest = uri.strip_prefix("content://").unwrap_or("");
    rest.split('/').next().unwrap_or("")
}

/// A path's file as the disk has it (links followed); none for a content URI or a file that isn't there.
fn canonical(file: &PlatformFile) -> Option<PathBuf> {
    if is_content_uri(&file.path) { None } else { fs::canonicalize(&file.path).ok() }
}

// ---- (stage 21) streams ---------------------------------------------------------------------------------------

enum SourceKind {
    File(fs::File),
    Bytes(std::io::Cursor<Vec<u8>>),
}

/// A file read as a stream ([`PlatformFile::source`]): `std::io::Read`.
pub struct PlatformFileSource(SourceKind);

impl std::io::Read for PlatformFileSource {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match &mut self.0 {
            SourceKind::File(f) => f.read(buf),
            SourceKind::Bytes(b) => b.read(buf),
        }
    }
}

impl std::fmt::Debug for PlatformFileSource {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("PlatformFileSource")
    }
}

enum SinkKind {
    File(fs::File),
    /// (a platform without file descriptors: written whole as it is flushed)
    Whole {
        bytes: Vec<u8>,
        dirty: bool,
        write: Arc<dyn Fn(&str, &[u8]) -> bool + Send + Sync>,
    },
}

/// A file written as a stream ([`PlatformFile::sink`]): `std::io::Write`; flushed and the media scanner told as it is
/// dropped.
pub struct PlatformFileSink {
    kind: SinkKind,
    /// What is written (a content URI made for it: its own).
    file: PlatformFile,
    scan: bool,
}

impl PlatformFileSink {
    /// The file written (on Android a document made for it: its URI).
    pub fn file(&self) -> &PlatformFile {
        &self.file
    }

    fn finish(&mut self) -> std::io::Result<()> {
        use std::io::Write;
        self.flush()
    }
}

impl std::io::Write for PlatformFileSink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match &mut self.kind {
            SinkKind::File(f) => f.write(buf),
            SinkKind::Whole { bytes, dirty, .. } => {
                bytes.extend_from_slice(buf);
                *dirty = true;
                Ok(buf.len())
            }
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match &mut self.kind {
            SinkKind::File(f) => f.flush(),
            SinkKind::Whole { bytes, dirty, write } => {
                if *dirty {
                    if !write(&self.file.path, bytes) {
                        return Err(std::io::Error::other(format!("kompoz: can't write {}", self.file.path)));
                    }
                    *dirty = false;
                }
                Ok(())
            }
        }
    }
}

impl Drop for PlatformFileSink {
    fn drop(&mut self) {
        use std::io::Write;
        let _ = self.flush();
        if self.scan {
            self.file.changed();
        }
    }
}

impl std::fmt::Debug for PlatformFileSink {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "PlatformFileSink({})", self.file.path)
    }
}

// ---- (stage 21) progress told on the coroutine's thread ---------------------------------------------------------

#[derive(Default)]
struct ProgressSlot {
    /// The bytes copied and of all, not told yet.
    latest: Option<(i64, i64)>,
    waker: Option<std::task::Waker>,
}

/// What a worker copying counts, told to the coroutine waiting for it (none: not told).
struct Progress {
    slot: Option<Arc<Mutex<ProgressSlot>>>,
    copied: i64,
    total: i64,
}

impl Progress {
    fn none() -> Progress {
        Progress { slot: None, copied: 0, total: -1 }
    }

    fn set_total(&mut self, total: i64) {
        self.total = total;
        self.publish();
    }

    fn add(&mut self, bytes: u64) {
        self.copied += bytes as i64;
        self.publish();
    }

    fn publish(&self) {
        let Some(slot) = &self.slot else { return };
        let waker = {
            let mut s = slot.lock().unwrap_or_else(|e| e.into_inner());
            s.latest = Some((self.copied, self.total));
            s.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }
}

/// `work` done on a worker thread, what it counts told to `on_progress` here (the coroutine's thread) as it goes —
/// the latest each time the coroutine runs, the last one before it ends.
async fn with_progress<T: Send + 'static>(
    mut on_progress: impl FnMut(i64, i64),
    work: impl FnOnce(&mut Progress) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let slot = Arc::new(Mutex::new(ProgressSlot::default()));
    let theirs = slot.clone();
    let mut job = with_background(move || work(&mut Progress { slot: Some(theirs), copied: 0, total: -1 }));
    let mut tell = |slot: &Mutex<ProgressSlot>, cx: Option<&std::task::Context<'_>>| {
        let latest = {
            let mut s = slot.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(cx) = cx {
                s.waker = Some(cx.waker().clone());
            }
            s.latest.take()
        };
        if let Some((copied, total)) = latest {
            on_progress(copied, total);
        }
    };
    std::future::poll_fn(|cx| {
        tell(&slot, Some(cx));
        match std::future::Future::poll(std::pin::Pin::new(&mut job), cx) {
            std::task::Poll::Ready(done) => {
                tell(&slot, None);
                std::task::Poll::Ready(done)
            }
            std::task::Poll::Pending => std::task::Poll::Pending,
        }
    })
    .await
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

    /// The progress a worker counts is told here while it still works, not only at its end: the work below waits
    /// (10 s at most) until a part of it has been told before it goes on.
    #[test]
    fn progress_is_told_as_the_work_goes() {
        use std::cell::RefCell;
        use std::future::Future;
        use std::rc::Rc;
        use std::sync::mpsc;
        use std::task::{Context, Poll, Wake, Waker};
        struct Unpark(std::thread::Thread);
        impl Wake for Unpark {
            fn wake(self: Arc<Self>) {
                self.0.unpark();
            }
        }
        let (seen, wait) = mpsc::channel::<()>();
        let told: Rc<RefCell<Vec<(i64, i64)>>> = Rc::default();
        let t = told.clone();
        let mut job = std::pin::pin!(with_progress(
            move |copied, total| {
                t.borrow_mut().push((copied, total));
                if copied > 0 && copied < total {
                    let _ = seen.send(());
                }
            },
            move |p| {
                p.set_total(10);
                p.add(4);
                let waited = wait.recv_timeout(Duration::from_secs(10)).is_ok();
                p.add(6);
                Ok(waited)
            },
        ));
        let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        let waited = loop {
            match job.as_mut().poll(&mut cx) {
                Poll::Ready(done) => break done.unwrap(),
                Poll::Pending => std::thread::park_timeout(Duration::from_millis(50)),
            }
        };
        assert!(waited, "nothing was told before the work's end: {:?}", told.borrow());
        let told = told.borrow();
        assert!(told.contains(&(4, 10)) && told.last() == Some(&(10, 10)), "{told:?}");
    }
}
