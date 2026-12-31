//! KompozR's trash, a KompozR library (stage 21; Raf's request): files and folders moved to the system's trash (the
//! Recycle Bin on Windows) instead of deleted, what the trash holds listed — each item's name, where it was, when it
//! was put there, its size ([`TrashItem`]) —, an item put back where it was (or, where its place is taken, under
//! another name the app asks the user for), items deleted for good and the trash emptied: the same API on every
//! platform, with a query of what this platform can do ([`is_trash_available`]) so that an app shows or hides its
//! menu items ("Move to Trash" or "Delete", a "Trash" place, "Restore").
//!
//! ```text
//! scope.launch {
//!     moveToTrash(listOf(path)).onFailure { error -> if (error is TrashError.NoTrash) askToDeleteForGood(path) }
//!     val items = trashedItems().getOrDefault(emptyList())
//!     restoreFromTrash(items.first()).onFailure { error ->
//!         if (error is TrashError.AlreadyExists) restoreFromTrashTo(items.first(), askForAnotherName(error.path))
//!     }
//! }
//! ```
//!
//! What a platform does is its [`TrashBackend`] (the process's: [`set_trash_backend`]), this library's own
//! backends, set by its installer as the platform starts:
//! - **Linux**: the freedesktop.org Trash specification ([`freedesktop`], as Raf's file manager had it) — the home
//!   trash (`$XDG_DATA_HOME/Trash`) for what is on its file system, `$topdir/.Trash/$uid` (where `.Trash` is the
//!   administrator's: a folder, not a link, sticky) or `$topdir/.Trash-$uid` for what is on another (a USB stick, a
//!   second disk), so that a move is always a rename; each item's `.trashinfo` (its place percent-encoded, the local
//!   time), the folders' sizes in the trash's `directorysizes`. What GNOME's, KDE's and the other file managers show
//!   and restore, and the other way round. A file system with no trash the user can make (read-only, another user's)
//!   is [`TrashError::NoTrash`]: the app offers to delete it instead.
//! - **Windows**: the Recycle Bin — `IFileOperation` with `FOFX_RECYCLEONDELETE` (what the Explorer's Delete does; a
//!   file too big for the Recycle Bin, or on a drive without one, is asked about by the system's own dialog before it
//!   is deleted for good), the items listed through the shell's Recycle Bin folder (each one's original folder and
//!   deletion date: its `System.Recycle` properties), restored and deleted for good through it, `SHEmptyRecycleBin`.
//! - **macOS**: `NSFileManager`'s `trashItemAtURL` (the Finder's Move to Trash, each volume's own trash); what
//!   `~/.Trash` holds listed (the date each was put there; the app needs Full Disk Access to read it). macOS keeps no
//!   item's original place where an app can read it (the Finder's own "Put Back" is the Finder's): an item is
//!   restored only to a place the app gives ([`restore_from_trash_to`]; [`TrashFeature::Restore`] isn't available).
//! - **Android** (`android`, its Kotlin half in this crate's `android/` Gradle module, `:kompoz-trash`): MediaStore's
//!   trash on Android 11 (API 30) and later, for media files (pictures, videos, sound; what the gallery's "Recently
//!   deleted" shows) — `IS_TRASHED`, `createTrashRequest` and `createDeleteRequest` (the system asks the user about
//!   another app's files; an app's own go without asking). Another kind of file has no trash there
//!   ([`TrashError::NoTrash`]); Android 10 has none at all.
//! - The web and the headless platform have none of it. A test sets a backend of its own (or
//!   [`freedesktop::FreedesktopTrash`] over folders of its own).
//!
//! The functions suspend: each asks the backend on a thread of its own (the UI thread never waits for a big folder's
//! move or size, nor for the system's dialog). See docs/limits.md.
//!
//! (stage 21) A KompozR library: the umbrella `kompoz` links it (`kompoz::trash`, feature `trash`); an app on the
//! crates directly names it once: `kompoz_platform::link_libraries!(kompoz_trash);`.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

// The platforms' backends; Android's wire is read on every host (its tests).
#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod android;
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
pub mod freedesktop;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod recycle_info;
#[cfg(windows)]
mod windows;

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

use kompoz_runtime::KotlinProperties;
use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, RwLock};
use std::task::{Context, Poll, Waker};

// (stage 21) The library's installer: the platform's backend set as a platform starts (Android's as its natives load,
// where the app's classes are found); none on the web and the headless platform.
fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
    use kompoz_platform_sys::library::PlatformKind;
    match start.platform {
        #[cfg(target_os = "linux")]
        PlatformKind::Wayland | PlatformKind::X11 => {
            if let Some(trash) = freedesktop::FreedesktopTrash::session() {
                set_trash_backend(Some(Arc::new(trash)));
            }
        }
        #[cfg(windows)]
        PlatformKind::Windows => set_trash_backend(Some(Arc::new(windows::RecycleBin))),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => set_trash_backend(Some(Arc::new(macos::FinderTrash))),
        _ => {}
    }
}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-trash").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-trash").on_start(start));

/// What [`is_trash_available`] is asked about.
///
/// Kotlin: `TrashFeature`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TrashFeature {
    /// Files and folders moved to the trash: [`move_to_trash`].
    MoveToTrash,
    /// What the trash holds: [`trashed_items`].
    List,
    /// An item put back where it was: [`restore_from_trash`] (not on macOS, which keeps no item's place for apps).
    Restore,
    /// An item put back at a place the app gives: [`restore_from_trash_to`].
    RestoreTo,
    /// Items deleted for good: [`delete_permanently`].
    DeletePermanently,
    /// Everything in the trash deleted for good: [`empty_trash`].
    Empty,
}

/// What the trash holds: an item put there, as the platform lists it.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct TrashItem {
    /// What tells it from the others, for [`restore_from_trash`] and [`delete_permanently`]: its place in the
    /// trash (Linux: its file under a trash's `files/`, percent-encoded; Windows: its Recycle Bin item's parsing
    /// name; macOS: its path in the trash; Android: its MediaStore `content://` URI).
    pub id: String,
    /// Its name as it was (what a list shows; Windows' and Android's own name it otherwise in the trash).
    pub name: String,
    /// Where it was (its whole path, its own name last); none where the platform keeps no such thing (macOS).
    pub original_path: Option<PathBuf>,
    /// When it was put there, milliseconds since 1970 (UTC); none where it isn't known. (Linux keeps the local
    /// time to the second; Android only when the system will empty it: thirty days after, as it says.)
    pub deleted_at: Option<i64>,
    /// Its size in bytes, a folder's of all it holds; none where it isn't known.
    pub size: Option<u64>,
    pub is_directory: bool,
}

/// Why it couldn't be done.
///
/// Kotlin: `TrashError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum TrashError {
    /// This platform can't do it ([`is_trash_available`] says so), or no backend was set.
    Unsupported,
    /// The file isn't there.
    NotFound(PathBuf),
    /// The file can't go to a trash: its file system has none the user can make (read-only, a trash folder of
    /// another user's), it is too big for the Recycle Bin and the user didn't want it deleted, it isn't media on
    /// Android. The app may offer to delete it instead.
    NoTrash(PathBuf),
    /// Something is at the place an item is restored to: nothing was moved (the app asks the user for another name:
    /// [`restore_from_trash_to`], or to remove what is there).
    AlreadyExists(PathBuf),
    /// No such item in the trash (restored or deleted meanwhile, by this app or another), by its id.
    NoSuchItem(String),
    /// The user said no to the system's question (Android's, Windows').
    Cancelled,
    /// What the system said went wrong otherwise, in its words.
    Failed(String),
}

impl fmt::Display for TrashError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TrashError::Unsupported => f.write_str("there is no trash on this platform"),
            TrashError::NotFound(p) => write!(f, "{} isn't there", p.display()),
            TrashError::NoTrash(p) => write!(f, "{} can't go to a trash", p.display()),
            TrashError::AlreadyExists(p) => write!(f, "{} is already there", p.display()),
            TrashError::NoSuchItem(id) => write!(f, "{id} isn't in the trash"),
            TrashError::Cancelled => f.write_str("the user said no"),
            TrashError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for TrashError {}

impl TrashError {
    /// The path it is about, as text (Kotlin's `error.path`): the file of [`TrashError::NotFound`] and
    /// [`TrashError::NoTrash`], the place taken of [`TrashError::AlreadyExists`]; empty for the others.
    ///
    /// Kotlin: `path`
    pub fn path(&self) -> String {
        match self {
            TrashError::NotFound(p) | TrashError::NoTrash(p) | TrashError::AlreadyExists(p) => {
                p.to_string_lossy().into_owned()
            }
            _ => String::new(),
        }
    }
}

/// A platform's trash ([`set_trash_backend`]): each call made on a thread of [`kompoz_trash`]'s own (blocking it as
/// long as it takes: a folder moved across, its size counted, a dialog until it closes), never on the UI thread.
///
/// [`kompoz_trash`]: crate
pub trait TrashBackend: Send + Sync {
    /// Whether it can do `feature` (asked on any thread, quickly).
    fn is_available(&self, feature: TrashFeature) -> bool;

    /// `paths` (there, absolute; one at least) moved to the trash, in their order: the first that can't stops it
    /// (those before it are in the trash).
    fn move_to_trash(&self, paths: &[PathBuf]) -> Result<(), TrashError>;

    /// What the trash holds, the latest first.
    fn items(&self) -> Result<Vec<TrashItem>, TrashError>;

    /// `item` put back where it was (`to` none) or at `to` (absolute): [`TrashError::AlreadyExists`] where
    /// something is there. Where it is now.
    fn restore(&self, item: &TrashItem, to: Option<&Path>) -> Result<PathBuf, TrashError>;

    /// `items` (one at least) deleted for good.
    fn delete_permanently(&self, items: &[TrashItem]) -> Result<(), TrashError>;

    /// Everything in the trash deleted for good.
    fn empty(&self) -> Result<(), TrashError>;
}

static BACKEND: RwLock<Option<Arc<dyn TrashBackend>>> = RwLock::new(None);

/// The platform's trash from now on (set as it starts; a test's; none: there is none).
pub fn set_trash_backend(backend: Option<Arc<dyn TrashBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's trash, if it has one.
pub fn trash_backend() -> Option<Arc<dyn TrashBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether this platform can do `feature` (module docs): what an app shows its trash's menu items by.
///
/// Kotlin: `isTrashAvailable(feature: TrashFeature): Boolean`
pub fn is_trash_available(feature: TrashFeature) -> bool {
    trash_backend().is_some_and(|b| b.is_available(feature))
}

// ---- The calls, each on a thread of its own ----------------------------------------------------------------------

struct Slot<T> {
    value: Option<T>,
    waker: Option<Waker>,
}

/// The answer of a call made on a thread of its own: a future of it.
struct Answer<T>(Arc<Mutex<Slot<T>>>);

impl<T> Future for Answer<T> {
    type Output = T;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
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

/// `work` done with the backend on a thread of its own; [`TrashError::Unsupported`] without one.
async fn on_thread<T: Send + 'static>(
    work: impl FnOnce(&dyn TrashBackend) -> Result<T, TrashError> + Send + 'static,
) -> Result<T, TrashError> {
    let Some(backend) = trash_backend() else { return Err(TrashError::Unsupported) };
    let slot = Arc::new(Mutex::new(Slot { value: None, waker: None }));
    let theirs = slot.clone();
    let spawned = std::thread::Builder::new().name("kompoz-trash".into()).spawn(move || {
        let value = work(&*backend);
        let waker = {
            let mut s = theirs.lock().unwrap_or_else(|e| e.into_inner());
            s.value = Some(value);
            s.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    });
    if let Err(e) = spawned {
        return Err(TrashError::Failed(format!("no thread to work on: {e}")));
    }
    Answer(slot).await
}

/// `path` made absolute; [`TrashError::NotFound`] if it isn't there (a link that leads nowhere is there).
fn existing(path: impl Into<PathBuf>) -> Result<PathBuf, TrashError> {
    let path: PathBuf = path.into();
    let full = std::path::absolute(&path).unwrap_or(path);
    if std::fs::symlink_metadata(&full).is_ok() { Ok(full) } else { Err(TrashError::NotFound(full)) }
}

/// Moves `paths` (files or folders, one or several) to the trash, in their order; suspends until they are there. A
/// path that isn't there is [`TrashError::NotFound`] (nothing moved); one that can't go to a trash stops the others
/// after it ([`TrashError::NoTrash`]: the app may offer to delete it instead). None at all does nothing.
///
/// ```text
/// scope.launch { moveToTrash(listOf("/home/me/old.txt")).onFailure { status = "$it" } }
/// ```
///
/// Kotlin: `moveToTrash(paths: List<String>): Result<Unit>`
pub async fn move_to_trash<P: Into<PathBuf>>(paths: impl IntoIterator<Item = P>) -> Result<(), TrashError> {
    let paths = paths.into_iter().map(existing).collect::<Result<Vec<_>, _>>()?;
    if paths.is_empty() {
        return Ok(());
    }
    on_thread(move |b| b.move_to_trash(&paths)).await
}

/// What the trash holds (every trash of the user's: on Linux each file system's), the latest first; suspends until
/// it is listed (a folder's size may be counted then).
///
/// Kotlin: `trashedItems(): Result<List<TrashItem>>`
pub async fn trashed_items() -> Result<Vec<TrashItem>, TrashError> {
    on_thread(|b| b.items()).await
}

/// Puts `item` back where it was (its folders made again if they are gone); suspends until it is there. Where its
/// place is taken now, nothing is moved: [`TrashError::AlreadyExists`] with the place, the app asking the user for
/// another name ([`restore_from_trash_to`]) or to remove what is there. Where it is.
///
/// Kotlin: `restoreFromTrash(item: TrashItem): Result<String>`
pub async fn restore_from_trash(item: TrashItem) -> Result<PathBuf, TrashError> {
    on_thread(move |b| b.restore(&item, None)).await
}

/// Puts `item` back at `path` instead (another name, another folder), as [`restore_from_trash`] does:
/// [`TrashError::AlreadyExists`] where something is at `path`. Where it is.
///
/// Kotlin: `restoreFromTrashTo(item: TrashItem, path: String): Result<String>`
pub async fn restore_from_trash_to(item: TrashItem, path: impl Into<PathBuf>) -> Result<PathBuf, TrashError> {
    let path: PathBuf = path.into();
    let path = std::path::absolute(&path).unwrap_or(path);
    on_thread(move |b| b.restore(&item, Some(&path))).await
}

/// Deletes `items` (of the trash's) for good; suspends until they are gone. None at all does nothing.
///
/// Kotlin: `deletePermanently(items: List<TrashItem>): Result<Unit>`
pub async fn delete_permanently(items: impl IntoIterator<Item = TrashItem>) -> Result<(), TrashError> {
    let items: Vec<TrashItem> = items.into_iter().collect();
    if items.is_empty() {
        return Ok(());
    }
    on_thread(move |b| b.delete_permanently(&items)).await
}

/// Deletes everything in the trash for good ("Empty Trash"); suspends until it is empty.
///
/// Kotlin: `emptyTrash(): Result<Unit>`
pub async fn empty_trash() -> Result<(), TrashError> {
    on_thread(|b| b.empty()).await
}

/// The latest first (by when each was put there; those of no known time last), each id once.
#[cfg_attr(not(any(windows, target_os = "macos", target_os = "android", test)), allow(dead_code))]
pub(crate) fn latest_first(mut items: Vec<TrashItem>) -> Vec<TrashItem> {
    let mut seen = std::collections::HashSet::new();
    items.retain(|i| seen.insert(i.id.clone()));
    items.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at).then_with(|| a.name.cmp(&b.name)));
    items
}

#[cfg(test)]
mod tests;
