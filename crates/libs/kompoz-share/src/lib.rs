//! KompozR's "share", a KompozR library (stage 21; Sergi's and Raf's requests): one or several files and texts handed
//! to the system's share sheet, which sends them to the app, contact or device the user picks there — the same API
//! on every platform, with a query of whether this platform has a share sheet at all ([`is_share_available`]), so
//! that an app shows or hides its "Share" menu item.
//!
//! ```text
//! val scope = rememberCoroutineScope()
//! if (isShareAvailable()) {
//!     IconButton(onClick = { scope.launch { shareFiles(listOf(photo)) } }) { Icon(Icons.Default.Share, "Share") }
//! }
//! ```
//!
//! What a platform does is its [`ShareBackend`] (the process's: [`set_share_backend`]), this library's own backends,
//! set by its installer as the platform starts:
//! - **Android** (`android`, its Kotlin half in this crate's `android/` Gradle module, `:kompoz-share`):
//!   `Intent.ACTION_SEND` (one file, or texts alone) or `ACTION_SEND_MULTIPLE` (several files), each local file a
//!   `content://` URI of KompozR's own file provider (kompoz-platform's `KompozFileProvider`, which every app has:
//!   no provider and no paths configuration of this library's), the read permission granted to the app chosen (the
//!   URIs as the intent's `ClipData` too, as Android's chooser wants them), the system's chooser
//!   (`Intent.createChooser`, its title the one given). A `content://` URI (a document the system's picker gave)
//!   is shared as it is.
//! - **Windows**: the share sheet of the window (`IDataTransferManagerInterop::GetForWindow` and
//!   `ShowShareUIForWindow`; Windows 10 and later, `DataTransferManager.IsSupported`): its `DataRequested` filled
//!   with the texts (`DataPackage.SetText`) and the files (`SetStorageItems`, each a `StorageFile` opened on a
//!   thread of its own while the sheet waits, `DataRequest.GetDeferral`), the title the one given (else the first
//!   file's name; Windows shows none without one).
//! - **macOS**: an `NSSharingServicePicker` of the files (`NSURL`s) and texts (`NSString`s), shown over the window
//!   where the pointer is (the button just clicked).
//! - **Linux** has no share sheet common to its desktops (the desktop portal has none): not available; nor the web
//!   nor the headless platform. A test sets a backend of its own.
//!
//! The functions suspend until the system's sheet shows what was given (what the user then does with it — which app,
//! or none — the system doesn't tell every platform, so neither does this). They are called in a coroutine of a
//! composition's (`rememberCoroutineScope`, `LaunchedEffect`), whose window the sheet is shown over. See
//! docs/limits.md.
//!
//! (stage 21) A KompozR library: the umbrella `kompoz` links it (`kompoz::share`, feature `share`); an app on the
//! crates directly names it once: `kompoz_platform::link_libraries!(kompoz_share);`.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

// The platforms' backends; Android's wire is read on every host (its tests).
#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod android;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

use kompoz_ui::platform::NativeWindow;
use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, RwLock};
use std::task::{Context, Poll, Waker};

// (stage 21) The library's installer: the platform's backend set as a platform starts (Android's as its natives load,
// where the app's classes are found); none on Linux, the web and the headless platform.
fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg(any(windows, target_os = "macos"))]
    use kompoz_platform_sys::library::PlatformKind;
    match start.platform {
        #[cfg(windows)]
        PlatformKind::Windows => set_share_backend(Some(Arc::new(windows::ShareSheet))),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => set_share_backend(Some(Arc::new(macos::SharingServicePicker))),
        _ => {}
    }
}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-share").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-share").on_start(start));

/// What is shared: a file, or a text.
///
/// Kotlin: `ShareItem`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ShareItem {
    /// A file at a path (or, on Android, a `content://` URI the system's picker gave): its bytes, under its name, of
    /// its type (kompoz-mime's, by its name and its first bytes).
    File(std::path::PathBuf),
    /// A text (a link is one: the app chosen may show its page).
    Text(String),
}

/// Why it couldn't be shared.
///
/// Kotlin: `ShareError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ShareError {
    /// This platform has no share sheet ([`is_share_available`] says so), or no backend was set.
    Unsupported,
    /// The file isn't there (or is a folder: files only are shared).
    NotFound(PathBuf),
    /// What the system said went wrong otherwise, in its words.
    Failed(String),
}

impl fmt::Display for ShareError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShareError::Unsupported => f.write_str("there is no share sheet on this platform"),
            ShareError::NotFound(p) => write!(f, "{} isn't a file that is there", p.display()),
            ShareError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for ShareError {}

/// A file of a [`ShareRequest`]: its absolute path (on Android maybe a `content://` URI) and its MIME type (empty
/// for a `content://` URI: its provider's).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SharedFile {
    pub path: PathBuf,
    pub mime_type: String,
}

/// What a backend is asked to share: the files (there), the texts, in the order given; at least one of either.
#[derive(Clone, PartialEq, Debug)]
pub struct ShareRequest {
    pub files: Vec<SharedFile>,
    pub texts: Vec<String>,
    /// The sheet's title (Android's chooser's, Windows' sheet's), where one was given.
    pub title: Option<String>,
    /// The window the sheet is shown over: the coroutine's composition's, where it has one.
    pub window: Option<NativeWindow>,
}

/// What a backend calls once the sheet shows (on any thread): done, or why not.
pub type ShareDone = Box<dyn FnOnce(Result<(), ShareError>) + Send>;

/// A platform's share sheet ([`set_share_backend`]).
pub trait ShareBackend: Send + Sync {
    /// Whether this platform has a share sheet (asked on any thread, quickly).
    fn is_available(&self) -> bool;

    /// Shows the sheet of `request` (called on the UI thread, the coroutine's); `done` called once it shows, or with
    /// why it can't.
    fn share(&self, request: ShareRequest, done: ShareDone);
}

static BACKEND: RwLock<Option<Arc<dyn ShareBackend>>> = RwLock::new(None);

/// The platform's share sheet from now on (set as it starts; a test's; none: there is none).
pub fn set_share_backend(backend: Option<Arc<dyn ShareBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's share sheet, if it has one.
pub fn share_backend() -> Option<Arc<dyn ShareBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether this platform has a share sheet (module docs): what an app shows its "Share" item by. Android, Windows 10
/// and later, and macOS have one; Linux, the web and the headless platform don't.
///
/// Kotlin: `isShareAvailable(): Boolean`
pub fn is_share_available() -> bool {
    share_backend().is_some_and(|b| b.is_available())
}

// ---- The answer, once the sheet shows -----------------------------------------------------------------------------

struct Slot {
    value: Option<Result<(), ShareError>>,
    waker: Option<Waker>,
}

/// The backend's answer: a future of it.
struct Answer(Arc<Mutex<Slot>>);

impl Future for Answer {
    type Output = Result<(), ShareError>;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), ShareError>> {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match s.value.take() {
            Some(v) => Poll::Ready(v),
            None => {
                s.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// The window of the running coroutine's composition, where it has one.
fn coroutine_window() -> Option<NativeWindow> {
    let platform = kompoz_coroutines::current_coroutine_context().get::<kompoz_ui::platform::PlatformHandle>()?;
    platform.get().native_window()
}

/// A file as shared: made absolute, its type found; [`ShareError::NotFound`] where it isn't a file that is there. A
/// `content://` URI as it is (its type its provider's).
fn shared_file(path: PathBuf) -> Result<SharedFile, ShareError> {
    if path.to_str().is_some_and(|p| p.starts_with("content://")) {
        return Ok(SharedFile { path, mime_type: String::new() });
    }
    let full = std::path::absolute(&path).unwrap_or(path);
    if !full.is_file() {
        return Err(ShareError::NotFound(full));
    }
    let mime_type = mime_type_of(&full);
    Ok(SharedFile { path: full, mime_type })
}

/// The type a file is shared as (kompoz-mime's, by its name and its first bytes): bytes of no known type where
/// nothing tells.
fn mime_type_of(path: &Path) -> String {
    kompoz_mime::guess_content_type_from_file(path).unwrap_or(kompoz_mime::OCTET_STREAM).to_string()
}

/// The one type several items are shared as (Android's intent's): theirs where they all have it (`image/png`), their
/// family's where they share one (`image/*`), any (`*/*`) otherwise; `text/plain` for texts alone. An item of no
/// known type (empty) is any.
pub fn common_mime_type<S: AsRef<str>>(types: &[S]) -> String {
    let mut types = types.iter().map(|t| t.as_ref());
    let Some(first) = types.next() else { return "text/plain".to_string() };
    let family = |t: &str| t.split('/').next().unwrap_or("").to_string();
    let mut common = first.to_string();
    for t in types {
        if t != common {
            common = if !t.is_empty() && !common.is_empty() && family(t) == family(&common) {
                format!("{}/*", family(t))
            } else {
                "*/*".to_string()
            };
        }
    }
    if common.is_empty() || !common.contains('/') { "*/*".to_string() } else { common }
}

/// Shares `items` (files and texts, in their order) through the system's share sheet, `title` its title where the
/// platform shows one; suspends until the sheet shows them. A file that isn't there is [`ShareError::NotFound`]; no
/// item at all does nothing; a platform without a sheet is [`ShareError::Unsupported`].
///
/// ```text
/// share(listOf(ShareItem.File(report), ShareItem.Text("This week's numbers")), title = "Send the report")
/// ```
///
/// Kotlin: `share(items: List<ShareItem>, title: String? = null): Result<Unit>`
pub async fn share(items: Vec<ShareItem>, title: Option<String>) -> Result<(), ShareError> {
    let mut files = Vec::new();
    let mut texts = Vec::new();
    for item in items {
        match item {
            ShareItem::File(path) => files.push(shared_file(path)?),
            ShareItem::Text(text) => texts.push(text),
        }
    }
    if files.is_empty() && texts.is_empty() {
        return Ok(());
    }
    let Some(backend) = share_backend() else { return Err(ShareError::Unsupported) };
    if !backend.is_available() {
        return Err(ShareError::Unsupported);
    }
    let request = ShareRequest { files, texts, title: title.filter(|t| !t.is_empty()), window: coroutine_window() };
    let slot = Arc::new(Mutex::new(Slot { value: None, waker: None }));
    let theirs = slot.clone();
    backend.share(
        request,
        Box::new(move |value| {
            let waker = {
                let mut s = theirs.lock().unwrap_or_else(|e| e.into_inner());
                if s.value.is_none() {
                    s.value = Some(value);
                }
                s.waker.take()
            };
            if let Some(w) = waker {
                w.wake();
            }
        }),
    );
    Answer(slot).await
}

/// Shares one or several files (`paths`) through the system's share sheet: [`share`] of them.
///
/// ```text
/// shareFiles(listOf("/home/me/Pictures/cat.png", "/home/me/Pictures/dog.png"))
/// ```
///
/// Kotlin: `shareFiles(paths: List<String>): Result<Unit>`
pub async fn share_files<P: Into<PathBuf>>(paths: impl IntoIterator<Item = P>) -> Result<(), ShareError> {
    share(paths.into_iter().map(|p| ShareItem::File(p.into())).collect(), None).await
}

/// Shares a text (a link, a note) through the system's share sheet: [`share`] of it.
///
/// Kotlin: `shareText(text: String): Result<Unit>`
pub async fn share_text(text: impl Into<String>) -> Result<(), ShareError> {
    share(vec![ShareItem::Text(text.into())], None).await
}

/// The title a sheet that needs one (Windows') is given: the one asked for, else the first file's name, else the
/// first text's first line (60 characters at most).
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn title_of(request: &ShareRequest) -> String {
    if let Some(t) = &request.title {
        return t.clone();
    }
    if let Some(name) = request.files.first().and_then(|f| f.path.file_name()) {
        return name.to_string_lossy().into_owned();
    }
    let line = request.texts.first().and_then(|t| t.lines().next()).unwrap_or("");
    line.chars().take(60).collect()
}

#[cfg(test)]
mod tests;
