//! KompozR's content picker, a KompozR library (stage 21): the app offered to other apps as a place to pick files
//! from — a mail app's "attach", a chat's "send a file" list it beside the system's Files —, the request read, the
//! files the user chose given back, or the request cancelled: the same API on every platform, with a query of whether
//! this platform can ([`is_content_picker_available`]). A file manager answers with its own folders' view.
//!
//! ```text
//! val request = contentRequest()                       // null: the app was opened as itself
//! if (request != null) {
//!     FilePicker(accept = { request.accepts(it.mimeType) }, multiple = request.allowMultiple,
//!         onPicked = { finishContentRequest(it) }, onDismiss = { cancelContentRequest() })
//! }
//! ```
//!
//! - **Android** (`KompozContentPickerActivity`, an activity of the library's `android/` module): its manifest
//!   declares the activity, exported, with intent filters for `ACTION_GET_CONTENT` and `ACTION_OPEN_DOCUMENT`
//!   (`CATEGORY_OPENABLE`, any MIME type), in a process of its own (`:kompozr_picker`). It is a KompozActivity: the
//!   app's own UI runs in it, [`content_request`] saying what is asked (the intent's type and `EXTRA_MIME_TYPES`,
//!   `EXTRA_ALLOW_MULTIPLE`, `EXTRA_LOCAL_ONLY`). [`finish_content_request`] gives the files back as content URIs of
//!   KompozR's file provider (the data, and every one in its ClipData), readable by the asking app
//!   (`FLAG_GRANT_READ_URI_PERMISSION`), and closes the activity; [`cancel_content_request`] closes it with
//!   `RESULT_CANCELED`. Why an activity in a process of its own rather than an alias of the app's own: KompozR runs
//!   one app per process, and the app's activity is a single task; a request answered there would take over the
//!   app the user already had open (and its back stack) and come back to the asking app's task wrongly. In its own
//!   process the picker is a fresh copy of the app in the asking app's task, and the app the user had open is left
//!   as it was. `OPEN_DOCUMENT` is the system's Files (DocumentsUI) for the apps that ask it of the system: the
//!   filter only answers a request that names the app; GET_CONTENT lists the app in the system's chooser.
//! - Linux, Windows, macOS, the web and the headless platform have no such request: [`content_request`] is none,
//!   the others [`ContentPickerError::Unsupported`]. (The desktop's file dialogs are the system's own.)
//!
//! How the request and the answer cross JNI is plain Rust, tested on every host.
//!
//! (stage 21) A KompozR library: the umbrella `kompoz` links it (`kompoz::content_picker`, feature
//! `content-picker`); an app on the crates directly names it once:
//! `kompoz_platform::link_libraries!(kompoz_content_picker);`.

#![deny(unsafe_code)]

#[cfg(target_os = "android")]
mod android;
// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

use kompoz_runtime::KotlinProperties;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

// (stage 21) The library's installer: on Android KompozContentPicker found as the natives load, the backend set then.
fn start(_: &kompoz_platform_sys::library::Start) {}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-content-picker").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-content-picker").on_start(start));

/// What the asking app asked for.
///
/// Kotlin: `ContentRequestKind`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ContentRequestKind {
    /// `ACTION_GET_CONTENT`: a copy of the content to read now.
    GetContent,
    /// `ACTION_OPEN_DOCUMENT`: a document to open (the system's Files is its usual answer).
    OpenDocument,
}

/// Another app's request for files.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct ContentRequest {
    pub kind: ContentRequestKind,
    /// The MIME types it takes (`image/*`, `application/pdf`; `*/*` any), in its order.
    pub mime_types: Vec<String>,
    /// Whether it takes several files (`EXTRA_ALLOW_MULTIPLE`).
    pub allow_multiple: bool,
    /// Whether it takes only files on the device (`EXTRA_LOCAL_ONLY`).
    pub local_only: bool,
}

impl ContentRequest {
    /// Whether it takes a file of the MIME type `mime` (`image/png` taken by `image/*` and `*/*`; case ignored).
    ///
    /// Kotlin: `accepts(mimeType: String): Boolean`
    pub fn accepts(&self, mime: &str) -> bool {
        let mime = mime.to_ascii_lowercase();
        let (kind, _) = mime.split_once('/').unwrap_or((&mime, ""));
        self.mime_types.iter().map(|m| m.to_ascii_lowercase()).any(|m| match m.split_once('/') {
            Some(("*", "*")) => true,
            Some((k, "*")) => k == kind,
            _ => m == mime,
        })
    }
}

/// Why it couldn't be done.
///
/// Kotlin: `ContentPickerError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ContentPickerError {
    /// This platform has no such request ([`is_content_picker_available`]).
    Unsupported,
    /// The app wasn't opened by another app's request (or it was answered already).
    NoRequest,
    /// A file given back isn't there.
    NotFound(PathBuf),
    /// What the system said went wrong otherwise, in its words.
    Failed(String),
}

impl fmt::Display for ContentPickerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ContentPickerError::Unsupported => f.write_str("no app asks for files on this platform"),
            ContentPickerError::NoRequest => f.write_str("no app asked for files"),
            ContentPickerError::NotFound(p) => write!(f, "{} isn't there", p.display()),
            ContentPickerError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for ContentPickerError {}

/// The platform's requests ([`set_content_picker_backend`]; KompozContentPicker on Android, a test's).
pub trait ContentPickerBackend: Send + Sync {
    /// The request the app was opened with, if it was.
    fn request(&self) -> Option<ContentRequest>;
    /// `files` given back to the asking app, the request ended.
    fn finish(&self, files: &[PathBuf]) -> Result<(), ContentPickerError>;
    /// The request ended without files.
    fn cancel(&self) -> Result<(), ContentPickerError>;
}

static BACKEND: RwLock<Option<Arc<dyn ContentPickerBackend>>> = RwLock::new(None);

/// The platform's requests from now on (set as the app's library loads on Android; a test's).
pub fn set_content_picker_backend(backend: Option<Arc<dyn ContentPickerBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's requests, if it has them.
pub fn content_picker_backend() -> Option<Arc<dyn ContentPickerBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether other apps can ask this app for files on this platform (Android, with the library's module in the app).
///
/// Kotlin: `isContentPickerAvailable(): Boolean`
pub fn is_content_picker_available() -> bool {
    content_picker_backend().is_some()
}

/// The request of the app that opened this one to pick files; none where the app was opened as itself.
///
/// Kotlin: `contentRequest(): ContentRequest?`
pub fn content_request() -> Option<ContentRequest> {
    content_picker_backend()?.request()
}

/// `files` given back to the app that asked (each readable by it), the request ended (on Android its activity
/// closes).
///
/// Kotlin: `finishContentRequest(files: List<String>): Result<Unit>`
pub fn finish_content_request<P: AsRef<Path>>(files: &[P]) -> Result<(), ContentPickerError> {
    let backend = content_picker_backend().ok_or(ContentPickerError::Unsupported)?;
    let files: Vec<PathBuf> = files.iter().map(|f| f.as_ref().to_path_buf()).collect();
    if let Some(missing) = files.iter().find(|f| !f.is_file()) {
        return Err(ContentPickerError::NotFound(missing.clone()));
    }
    backend.finish(&files)
}

/// The request ended without files (the user dismissed the picker).
///
/// Kotlin: `cancelContentRequest(): Result<Unit>`
pub fn cancel_content_request() -> Result<(), ContentPickerError> {
    content_picker_backend().ok_or(ContentPickerError::Unsupported)?.cancel()
}

/// KompozContentPicker's request, as it crosses JNI: texts each ended by a NUL — `get` or `open`, whether it takes
/// several (`1`), whether only local ones (`1`), then each MIME type (none: `*/*`) —; empty: no request.
pub fn decode_request(bytes: &[u8]) -> Option<ContentRequest> {
    let text = String::from_utf8_lossy(bytes);
    let mut fields = text.split('\0');
    let kind = match fields.next()? {
        "get" => ContentRequestKind::GetContent,
        "open" => ContentRequestKind::OpenDocument,
        _ => return None,
    };
    let allow_multiple = fields.next() == Some("1");
    let local_only = fields.next() == Some("1");
    let mut mime_types: Vec<String> = fields.filter(|m| !m.is_empty()).map(String::from).collect();
    if mime_types.is_empty() {
        mime_types.push("*/*".into());
    }
    Some(ContentRequest { kind, mime_types, allow_multiple, local_only })
}
