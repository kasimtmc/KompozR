//! KompozR's recent files, a KompozR library (stage 21; Raf's request): a file the user opened or saved noted in the
//! system's list of recently used files — what the desktop's "Recent" places, other apps' "Open Recent" menus and
//! file dialogs show —, that list read (the latest first), a file taken out of it and the list cleared, the same API
//! on every platform with a query of what this platform can do ([`is_recent_files_available`]).
//!
//! ```text
//! scope.launch {
//!     addRecentFile(savedPath)                          // after a save, as GTK's and KDE's apps do
//!     val recent = recentFiles().getOrDefault(emptyList()).filter { File(it.path).exists() }
//! }
//! ```
//!
//! What a platform's list is ([`RecentFilesBackend`], the process's: [`set_recent_files_backend`]), this library's
//! own backends, set by its installer as the platform starts:
//! - **Linux**: the freedesktop.org list GTK's and KDE's apps share, `recently-used.xbel` in the user's data folder
//!   (`$XDG_DATA_HOME`, else `~/.local/share`): an XBEL bookmark per file with its MIME type (the shared MIME
//!   database's), when it was added, changed and visited, the apps that used it (this app's name and command, how
//!   many times), its groups, whether it is private ([`XbelFile`]). Each change is made under an exclusive lock of
//!   the file and written whole to a new file renamed over it, what other apps wrote kept as it was; at most 1000
//!   files are kept, the least lately used dropped.
//! - **Windows**: the shell's list (`SHAddToRecentDocs`: the Recent folder and the app's jump list), read from the
//!   Recent folder's shortcuts (`FOLDERID_Recent`, each `.lnk`'s target); a file taken out is its shortcuts removed,
//!   and the list cleared is the user's whole list (`SHAddToRecentDocs` with none), as Explorer's "Clear recent
//!   files" does. The jump lists' own copies are the shell's to keep.
//! - **macOS**: the app's own "Open Recent" list (`NSDocumentController`'s `noteNewRecentDocumentURL`,
//!   `recentDocumentURLs`, `clearRecentDocuments`): macOS has no list shared by every app, and lets no file be
//!   taken out of it alone ([`RecentFilesFeature::Remove`] isn't available). Its times and apps aren't said.
//! - **Android**: Android keeps no list of recent files for apps: the app's own list, an XBEL file in its files
//!   folder (`filesDir/recently-used.xbel`), through the same API (the user's decision, stage 21).
//! - The web and the headless platform have none (the headless platform's tests never touch the user's list). A
//!   test sets a backend of its own, an [`XbelFile`] in a folder of its own.
//!
//! The functions suspend: each asks the backend on a worker thread (the UI thread never waits for a lock or the
//! disk). See docs/limits.md.
//!
//! (stage 21) A KompozR library: the umbrella `kompoz` links it (`kompoz::recent_files`, feature `recent-files`); an
//! app on the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_recent_files);`.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;
// (the XBEL list: Linux's and Android's, read on every host by its tests)
mod xbel;
mod xml;

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

pub use xbel::XbelFile;

use kompoz_runtime::KotlinProperties;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

// (stage 21) The library's installer: the platform's list set as a platform starts (Android's in the app's files);
// none on the web and the headless platform.
fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg(any(target_os = "linux", windows, target_os = "macos", target_os = "android"))]
    use kompoz_platform_sys::library::PlatformKind;
    match start.platform {
        #[cfg(target_os = "linux")]
        PlatformKind::Wayland | PlatformKind::X11 => {
            if let Some(path) = recently_used_xbel_path() {
                set_recent_files_backend(Some(Arc::new(XbelFile::at(path))));
            }
        }
        #[cfg(windows)]
        PlatformKind::Windows => set_recent_files_backend(Some(Arc::new(windows::ShellRecent))),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => set_recent_files_backend(Some(Arc::new(macos::DocumentController))),
        #[cfg(target_os = "android")]
        PlatformKind::Android => android::start(start),
        _ => {}
    }
}

kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-recent-files").on_start(start));

/// What [`is_recent_files_available`] is asked about.
///
/// Kotlin: `RecentFilesFeature`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RecentFilesFeature {
    /// A file noted in the list: [`add_recent_file`].
    Add,
    /// The list read: [`recent_files`].
    List,
    /// A file taken out of the list: [`remove_recent_file`].
    Remove,
    /// The list cleared: [`clear_recent_files`].
    Clear,
}

/// An app that used a recent file, as the list says (Linux's and Android's).
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct RecentApplication {
    /// Its name (GTK's: the program's name).
    pub name: String,
    /// The command it is started with (`okular %u`: the file's URI in place of `%u`).
    pub exec: String,
    /// How many times it noted the file.
    pub count: u32,
    /// When it last did (milliseconds since the epoch), if the list says.
    pub modified: Option<i64>,
}

/// A file of the list ([`recent_files`]). It may be gone since it was noted: check before showing it.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct RecentFile {
    pub path: PathBuf,
    /// Its MIME type as noted, empty where the list doesn't say.
    pub mime_type: String,
    /// When it was first noted, last changed and last visited (milliseconds since the epoch), as far as the list says.
    pub added: Option<i64>,
    pub modified: Option<i64>,
    pub visited: Option<i64>,
    /// The apps that used it (Linux and Android; empty elsewhere).
    pub applications: Vec<RecentApplication>,
    /// The groups it is in (`graphics`, an app's own).
    pub groups: Vec<String>,
    /// Whether it is private: only the apps that noted it should show it.
    pub is_private: bool,
}

impl RecentFile {
    /// When it was last used: changed or visited, the latest (or added), none where the list doesn't say.
    pub fn last_used(&self) -> Option<i64> {
        self.modified.max(self.visited).or(self.added)
    }
}

/// How [`add_recent_file_with`] notes a file: its type, the app that used it, its groups, whether it is private.
///
/// Kotlin: `RecentFileOptions()`, changed as `RecentFileOptions().withGroups(listOf("raf"))`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default, KotlinProperties)]
pub struct RecentFileOptions {
    /// Its MIME type (none: the file's, as kompoz-mime tells: on Linux the shared MIME database's).
    pub mime_type: Option<String>,
    /// The app's name (none: the program's, as GTK's `g_get_prgname`).
    pub app_name: Option<String>,
    /// The command that starts the app on a file (none: the program's name and `%u`).
    pub app_exec: Option<String>,
    /// The groups it is put in.
    pub groups: Vec<String>,
    /// Whether only the apps that noted it should show it.
    pub is_private: bool,
}

/// [`RecentFileOptions::default`] as Kotlin writes it: `RecentFileOptions()`.
#[allow(non_snake_case)]
pub fn RecentFileOptions() -> RecentFileOptions {
    RecentFileOptions::default()
}

impl RecentFileOptions {
    /// These options with [`RecentFileOptions::mime_type`] set.
    pub fn with_mime_type(self, mime_type: impl Into<String>) -> RecentFileOptions {
        RecentFileOptions { mime_type: Some(mime_type.into()), ..self }
    }

    /// These options with [`RecentFileOptions::app_name`] set.
    pub fn with_app_name(self, app_name: impl Into<String>) -> RecentFileOptions {
        RecentFileOptions { app_name: Some(app_name.into()), ..self }
    }

    /// These options with [`RecentFileOptions::app_exec`] set.
    pub fn with_app_exec(self, app_exec: impl Into<String>) -> RecentFileOptions {
        RecentFileOptions { app_exec: Some(app_exec.into()), ..self }
    }

    /// These options with [`RecentFileOptions::groups`] set.
    pub fn with_groups(self, groups: Vec<String>) -> RecentFileOptions {
        RecentFileOptions { groups, ..self }
    }

    /// These options with [`RecentFileOptions::is_private`] set.
    pub fn with_private(self, is_private: bool) -> RecentFileOptions {
        RecentFileOptions { is_private, ..self }
    }
}

/// A file to note, all said ([`RecentFilesBackend::add`]): its absolute path, its type, the app's name and command.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RecentEntry {
    pub path: PathBuf,
    pub mime_type: String,
    pub app_name: String,
    pub app_exec: String,
    pub groups: Vec<String>,
    pub is_private: bool,
}

/// Why it couldn't be done.
///
/// Kotlin: `RecentFilesError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum RecentFilesError {
    /// This platform can't do it ([`is_recent_files_available`] says so), or no backend was set.
    Unsupported,
    /// The file to note isn't there.
    NotFound(PathBuf),
    /// What went wrong otherwise (the list's file couldn't be read or written, isn't a list), in its words.
    Failed(String),
}

impl fmt::Display for RecentFilesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RecentFilesError::Unsupported => f.write_str("not possible on this platform"),
            RecentFilesError::NotFound(p) => write!(f, "{} isn't there", p.display()),
            RecentFilesError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for RecentFilesError {}

/// A platform's recent files list ([`set_recent_files_backend`]): each call made on a worker thread (blocking as
/// long as it takes: a lock, the disk), never on the UI thread.
pub trait RecentFilesBackend: Send + Sync {
    /// Whether it can do `feature` (asked on any thread, quickly).
    fn is_available(&self, feature: RecentFilesFeature) -> bool;

    /// `entry` noted: its file added, or made the latest used where it is in the list already.
    fn add(&self, entry: &RecentEntry) -> Result<(), RecentFilesError>;

    /// The list's files, the latest used first, each once.
    fn list(&self) -> Result<Vec<RecentFile>, RecentFilesError>;

    /// `path` (absolute) taken out of the list; nothing where it isn't in it.
    fn remove(&self, path: &Path) -> Result<(), RecentFilesError>;

    /// Every file taken out of the list.
    fn clear(&self) -> Result<(), RecentFilesError>;
}

static BACKEND: RwLock<Option<Arc<dyn RecentFilesBackend>>> = RwLock::new(None);

/// The platform's recent files list from now on (set as it starts; a test's; none: there is none).
pub fn set_recent_files_backend(backend: Option<Arc<dyn RecentFilesBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's recent files list, if it has one.
pub fn recent_files_backend() -> Option<Arc<dyn RecentFilesBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether this platform can do `feature` (module docs): what an app shows its "Recent" items by.
///
/// Kotlin: `isRecentFilesAvailable(feature: RecentFilesFeature): Boolean`
pub fn is_recent_files_available(feature: RecentFilesFeature) -> bool {
    recent_files_backend().is_some_and(|b| b.is_available(feature))
}

/// Where Linux's desktops keep the user's recent files list: `$XDG_DATA_HOME/recently-used.xbel` (an absolute
/// `XDG_DATA_HOME`), else `~/.local/share/recently-used.xbel`; none without a home.
///
/// Kotlin: `recentlyUsedXbelPath(): String?`
pub fn recently_used_xbel_path() -> Option<PathBuf> {
    xbel::user_list_path(kompoz_runtime::environment::var_os)
}

/// `work` done with the backend on a worker thread; [`RecentFilesError::Unsupported`] without one or where it can't
/// do `feature`.
async fn on_worker<T: Send + 'static>(
    feature: RecentFilesFeature,
    work: impl FnOnce(&dyn RecentFilesBackend) -> Result<T, RecentFilesError> + Send + 'static,
) -> Result<T, RecentFilesError> {
    let Some(backend) = recent_files_backend().filter(|b| b.is_available(feature)) else {
        return Err(RecentFilesError::Unsupported);
    };
    kompoz_coroutines::with_background(move || work(&*backend)).await
}

/// `path` made absolute.
fn absolute(path: impl Into<PathBuf>) -> PathBuf {
    let path: PathBuf = path.into();
    std::path::absolute(&path).unwrap_or(path)
}

/// Notes the file (or folder) at `path` in the system's recent files list (module docs), its type, this app and
/// now said; suspends until it is. A file that isn't there is [`RecentFilesError::NotFound`].
///
/// ```text
/// addRecentFile("/home/me/Documents/report.odt")
/// ```
///
/// Kotlin: `addRecentFile(path: String): Result<Unit>`
pub async fn add_recent_file(path: impl Into<PathBuf>) -> Result<(), RecentFilesError> {
    add_recent_file_with(path, RecentFileOptions::default()).await
}

/// [`add_recent_file`] as `options` say: its type, the app's name and command, its groups, whether it is private
/// (where the platform's list keeps them: Linux's and Android's).
///
/// Kotlin: `addRecentFile(path: String, options: RecentFileOptions): Result<Unit>`
pub async fn add_recent_file_with(
    path: impl Into<PathBuf>,
    options: RecentFileOptions,
) -> Result<(), RecentFilesError> {
    let path = absolute(path);
    let Ok(meta) = std::fs::metadata(&path) else { return Err(RecentFilesError::NotFound(path)) };
    let program = kompoz_platform_sys::system::program_name().unwrap_or_else(kompoz_platform_sys::system::app_name);
    let entry = RecentEntry {
        mime_type: options.mime_type.unwrap_or_else(|| {
            if meta.is_dir() {
                "inode/directory".to_string()
            } else {
                kompoz_mime::guess_content_type_from_file(&path).unwrap_or(kompoz_mime::OCTET_STREAM).to_string()
            }
        }),
        app_name: options.app_name.unwrap_or_else(|| program.clone()),
        app_exec: options.app_exec.unwrap_or_else(|| format!("{program} %u")),
        groups: options.groups,
        is_private: options.is_private,
        path,
    };
    on_worker(RecentFilesFeature::Add, move |b| b.add(&entry)).await
}

/// The system's recent files list (module docs): its files, the latest used first, each once. A file may be gone
/// since it was noted.
///
/// Kotlin: `recentFiles(): Result<List<RecentFile>>`
pub async fn recent_files() -> Result<Vec<RecentFile>, RecentFilesError> {
    on_worker(RecentFilesFeature::List, |b| b.list()).await
}

/// Takes the file at `path` out of the recent files list (nothing where it isn't in it).
///
/// Kotlin: `removeRecentFile(path: String): Result<Unit>`
pub async fn remove_recent_file(path: impl Into<PathBuf>) -> Result<(), RecentFilesError> {
    let path = absolute(path);
    on_worker(RecentFilesFeature::Remove, move |b| b.remove(&path)).await
}

/// Clears the recent files list: on Linux the user's list for every app, on Windows the user's whole list, on macOS
/// and Android the app's own.
///
/// Kotlin: `clearRecentFiles(): Result<Unit>`
pub async fn clear_recent_files() -> Result<(), RecentFilesError> {
    on_worker(RecentFilesFeature::Clear, |b| b.clear()).await
}
