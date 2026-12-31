//! KompozR's "open with", a KompozR library (stage 21; Sergi's and Raf's requests): the apps that open a file or a
//! MIME type — each one's name, icon, id and whether it is the default ([`AppInfo`]) —, files opened with the app
//! chosen, the system's own "choose another app" dialog, and "make default", the same API on every platform, with a
//! query of what this platform can do ([`is_open_with_available`]) so that an app shows or hides its menu items.
//!
//! ```text
//! scope.launch {
//!     val apps = appsFor(file).getOrDefault(emptyList())
//!     apps.forEach { app -> DropdownMenuItem({ Text(app.name) }, onClick = { scope.launch { openWith(app.id, listOf(file)) } }) }
//!     if (isOpenWithAvailable(OpenWithFeature.ChooseApp)) DropdownMenuItem({ Text("Other app…") }, { scope.launch { chooseAppFor(file) } })
//! }
//! ```
//!
//! What a platform does is its [`OpenWithBackend`] (the process's: [`set_open_with_backend`]), this library's own
//! backends, set by its installer as the platform starts:
//! - **Linux**: the freedesktop specifications — the applications' `.desktop` files of the XDG data directories (each
//!   one's id, localized `Name`, `Icon`, `Exec`, `TryExec`, `Hidden`, `OnlyShowIn`/`NotShowIn` against
//!   `XDG_CURRENT_DESKTOP`, `MimeType`), the `mimeapps.list` files of every XDG location (the desktop's own
//!   `<desktop>-mimeapps.list` first; `[Default Applications]`, `[Added Associations]`, `[Removed Associations]`),
//!   a type's parents in the shared MIME database (kompoz-mime's: a C source opens in a text editor too). An app is
//!   started by its `Exec` line's field codes (`%f %F %u %U %i %c %k`), once per file where it takes one, in a
//!   terminal where it says `Terminal=true`, over D-Bus where it is `DBusActivatable` (`org.freedesktop.Application`);
//!   "make default" writes the user's `mimeapps.list` as GLib does. The dialog is the desktop portal's (`OpenURI`'s
//!   `OpenFile` with `ask`: the desktop's own app chooser). Inside a sandbox (Flatpak, Snap) the host's apps can't be
//!   seen: there is the portal's dialog only.
//! - **Windows**: the shell's association handlers (`SHAssocEnumHandlers`, recommended ones; `IAssocHandler`'s name,
//!   icon, `Invoke` with the files), the default (`AssocQueryString`), the "Open with" dialog (`SHOpenWithDialog`).
//!   Windows lets no app make itself or another the default (the user does it, in Settings or the dialog's "Always
//!   use this app"): [`OpenWithFeature::SetDefault`] isn't available.
//! - **macOS**: `NSWorkspace` (`URLsForApplicationsToOpenURL`, by a type's `UTType`; the default; `openURLs` with the
//!   app; `setDefaultApplicationAtURL`); the dialog is an open panel of the apps, as the Finder's "Other…" is.
//! - **Android** (`android`, its Kotlin half in this crate's `android/` Gradle module, `:kompoz-open-with`):
//!   `ACTION_VIEW` and `PackageManager.queryIntentActivities`, the default the one `resolveActivity` names, a file
//!   given as a `content://` URI of KompozR's file provider with read permission (several files: as the intent's
//!   `ClipData`), the chooser `Intent.createChooser`. Android lets no app set another's default:
//!   [`OpenWithFeature::SetDefault`] isn't available.
//! - The web and the headless platform have none of it. A test sets a backend of its own.
//!
//! The functions suspend: each asks the backend on a thread of its own (the UI thread never waits for the system's
//! lists or another app). See docs/limits.md.
//!
//! (stage 21) A KompozR library: the umbrella `kompoz` links it (`kompoz::open_with`, feature `open-with`); an app on
//! the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_open_with);`.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

// The platforms' backends; the Linux files' readers and Android's wire are read on every host (their tests).
#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod android;
#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod desktop_entry;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod mimeapps;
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
            set_open_with_backend(Some(Arc::new(linux::DesktopApps::session())))
        }
        #[cfg(windows)]
        PlatformKind::Windows => set_open_with_backend(Some(Arc::new(windows::ShellHandlers))),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => set_open_with_backend(Some(Arc::new(macos::Workspace))),
        _ => {}
    }
}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-open-with").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-open-with").on_start(start));

/// What [`is_open_with_available`] is asked about.
///
/// Kotlin: `OpenWithFeature`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OpenWithFeature {
    /// The apps that open a file or a type: [`apps_for`], [`apps_for_mime_type`].
    AppsFor,
    /// Files opened with an app of those: [`open_with`].
    OpenWith,
    /// The system's "choose another app" dialog: [`choose_app_for`].
    ChooseApp,
    /// An app made the default of a type: [`set_default_app`].
    SetDefault,
}

/// An app's icon, as the platform gives it.
///
/// Kotlin: `AppIcon`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum AppIcon {
    /// A name in the desktop's icon theme (a Linux `.desktop` file's `Icon=org.kde.okular`), to look up in the theme
    /// at the size wanted ([`AppIcon::resolved`] with the feature `icon-theme`).
    Named(String),
    /// An image file (a Linux `.desktop` file's `Icon=/opt/app/icon.png`: PNG, SVG or XPM).
    File(PathBuf),
    /// Its pixels (Windows', macOS's and Android's): `width` × `height`, 4 bytes each — red, green, blue and alpha,
    /// not premultiplied —, row by row from the top.
    Pixels { width: u32, height: u32, rgba: Vec<u8> },
}

#[cfg(feature = "icon-theme")]
impl AppIcon {
    /// (stage 21, feature `icon-theme`) The icon as an app draws it at `size` points and `scale` pixels a point: a
    /// [`Named`](AppIcon::Named) one looked up in the desktop's icon theme (kompoz-icon-theme's `lookup_icon`: the
    /// theme's file of the size nearest, a theme's it inherits, hicolor's) as a [`File`](AppIcon::File), none where
    /// the theme has none; a file's and pixels as they are.
    ///
    /// Kotlin: `resolved(size: Int, scale: Int): AppIcon?`
    pub fn resolved(&self, size: u32, scale: u32) -> Option<AppIcon> {
        match self {
            AppIcon::Named(name) => kompoz_icon_theme::lookup_icon(name, size, scale).map(AppIcon::File),
            other => Some(other.clone()),
        }
    }
}

/// An app that opens a file or a type.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct AppInfo {
    /// What tells it from the others, for [`open_with`] and [`set_default_app`]: its desktop file id on Linux
    /// (`org.kde.okular.desktop`), its handler's name on Windows (its program's path, or the id of a Store app),
    /// its bundle identifier on macOS (`com.apple.Preview`), its activity's component on Android
    /// (`com.example.viewer/.ViewerActivity`).
    pub id: String,
    /// Its name as the user knows it, in the user's language where the app has it.
    pub name: String,
    pub icon: Option<AppIcon>,
    /// Whether it is the one the system opens such files with (at most one app of a list).
    pub is_default: bool,
}

/// Why it couldn't be done.
///
/// Kotlin: `OpenWithError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum OpenWithError {
    /// This platform can't do it ([`is_open_with_available`] says so), or no backend was set.
    Unsupported,
    /// The file isn't there.
    NotFound(PathBuf),
    /// No such app (not installed, or not one that opens such files), by its id.
    NoSuchApp(String),
    /// The user closed the dialog without choosing.
    Cancelled,
    /// What the system said went wrong otherwise, in its words.
    Failed(String),
}

impl fmt::Display for OpenWithError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenWithError::Unsupported => f.write_str("not possible on this platform"),
            OpenWithError::NotFound(p) => write!(f, "{} isn't there", p.display()),
            OpenWithError::NoSuchApp(id) => write!(f, "no app {id} opens it"),
            OpenWithError::Cancelled => f.write_str("no app was chosen"),
            OpenWithError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for OpenWithError {}

/// A platform's "open with" ([`set_open_with_backend`]): each call made on a thread of [`kompoz_open_with`]'s own
/// (blocking it as long as it takes: the system's lists, a dialog until it closes), never on the UI thread.
///
/// [`kompoz_open_with`]: crate
pub trait OpenWithBackend: Send + Sync {
    /// Whether it can do `feature` (asked on any thread, quickly).
    fn is_available(&self, feature: OpenWithFeature) -> bool;

    /// The apps that open files of `mime_type` (normalized, never empty) — `path`'s, where one is asked about —, the
    /// default first.
    fn apps_for(&self, path: Option<&Path>, mime_type: &str) -> Result<Vec<AppInfo>, OpenWithError>;

    /// `paths` (there, absolute; one at least) opened with the app `app_id`; `mime_types` theirs, in their order.
    fn open_with(&self, app_id: &str, paths: &[PathBuf], mime_types: &[String]) -> Result<(), OpenWithError>;

    /// The system's dialog of the apps for `path` (there, absolute; of `mime_type`), which opens it with the one the
    /// user chooses: done once it was opened, [`OpenWithError::Cancelled`] if none was chosen.
    fn choose_app_for(&self, path: &Path, mime_type: &str) -> Result<(), OpenWithError>;

    /// The app `app_id` made the one files of `mime_type` open with.
    fn set_default_app(&self, app_id: &str, mime_type: &str) -> Result<(), OpenWithError>;
}

static BACKEND: RwLock<Option<Arc<dyn OpenWithBackend>>> = RwLock::new(None);

/// The platform's "open with" from now on (set as it starts; a test's; none: there is none).
pub fn set_open_with_backend(backend: Option<Arc<dyn OpenWithBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's "open with", if it has one.
pub fn open_with_backend() -> Option<Arc<dyn OpenWithBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether this platform can do `feature` (module docs): what an app shows its "Open with" menu's items by.
///
/// Kotlin: `isOpenWithAvailable(feature: OpenWithFeature): Boolean`
pub fn is_open_with_available(feature: OpenWithFeature) -> bool {
    open_with_backend().is_some_and(|b| b.is_available(feature))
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

/// `work` done with the backend on a thread of its own; [`OpenWithError::Unsupported`] without one.
async fn on_thread<T: Send + 'static>(
    work: impl FnOnce(&dyn OpenWithBackend) -> Result<T, OpenWithError> + Send + 'static,
) -> Result<T, OpenWithError> {
    let Some(backend) = open_with_backend() else { return Err(OpenWithError::Unsupported) };
    let slot = Arc::new(Mutex::new(Slot { value: None, waker: None }));
    let theirs = slot.clone();
    let spawned = std::thread::Builder::new().name("kompoz-open-with".into()).spawn(move || {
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
        return Err(OpenWithError::Failed(format!("no thread to ask on: {e}")));
    }
    Answer(slot).await
}

/// `path` made absolute; [`OpenWithError::NotFound`] if it isn't there.
fn existing(path: impl Into<PathBuf>) -> Result<PathBuf, OpenWithError> {
    let path: PathBuf = path.into();
    let full = std::path::absolute(&path).unwrap_or(path);
    if full.exists() { Ok(full) } else { Err(OpenWithError::NotFound(full)) }
}

/// The type of the file at `path` as the apps are looked for by (kompoz-mime's: on Linux the desktop's shared MIME
/// database's), bytes of no known type where nothing tells.
pub fn mime_type_of(path: impl AsRef<Path>) -> String {
    kompoz_mime::guess_content_type_from_file(path.as_ref()).unwrap_or(kompoz_mime::OCTET_STREAM).to_string()
}

/// The apps that open the file at `path` (by its type: [`mime_type_of`]), the default first; suspends until the
/// system answered. A file that isn't there is [`OpenWithError::NotFound`].
///
/// ```text
/// val apps = appsFor("/home/me/report.pdf").getOrNull() ?: listOf()
/// ```
///
/// Kotlin: `appsFor(path: String): Result<List<AppInfo>>`
pub async fn apps_for(path: impl Into<PathBuf>) -> Result<Vec<AppInfo>, OpenWithError> {
    let path = existing(path)?;
    let mime = mime_type_of(&path);
    on_thread(move |b| b.apps_for(Some(&path), &mime)).await
}

/// The apps that open files of `mime_type` (`image/png`; its case and parameters aside), the default first.
///
/// Kotlin: `appsForMimeType(mimeType: String): Result<List<AppInfo>>`
pub async fn apps_for_mime_type(mime_type: impl AsRef<str>) -> Result<Vec<AppInfo>, OpenWithError> {
    let mime = kompoz_mime::canonical_mime_type(mime_type.as_ref());
    if !mime.contains('/') {
        return Err(OpenWithError::Failed(format!("{mime:?} isn't a MIME type (type/subtype)")));
    }
    on_thread(move |b| b.apps_for(None, &mime)).await
}

/// Opens `paths` (one or several files) with the app `app_id` (an [`AppInfo::id`]); suspends until the app was
/// started (or asked to open them). A file that isn't there is [`OpenWithError::NotFound`]; none at all does
/// nothing.
///
/// Kotlin: `openWith(appId: String, paths: List<String>): Result<Unit>`
pub async fn open_with<P: Into<PathBuf>>(
    app_id: impl Into<String>,
    paths: impl IntoIterator<Item = P>,
) -> Result<(), OpenWithError> {
    let app_id = app_id.into();
    let paths = paths.into_iter().map(existing).collect::<Result<Vec<_>, _>>()?;
    if paths.is_empty() {
        return Ok(());
    }
    let types = paths.iter().map(mime_type_of).collect::<Vec<_>>();
    on_thread(move |b| b.open_with(&app_id, &paths, &types)).await
}

/// Shows the system's "choose another app" dialog for the file at `path`, which opens it with the app the user
/// chooses; suspends until it closed: done when an app was chosen, [`OpenWithError::Cancelled`] when none was.
///
/// Kotlin: `chooseAppFor(path: String): Result<Unit>`
pub async fn choose_app_for(path: impl Into<PathBuf>) -> Result<(), OpenWithError> {
    let path = existing(path)?;
    let mime = mime_type_of(&path);
    on_thread(move |b| b.choose_app_for(&path, &mime)).await
}

/// Makes the app `app_id` (an [`AppInfo::id`]) the one files of `mime_type` open with ("make default"); not
/// available on Windows and Android, which leave that to the user ([`is_open_with_available`]).
///
/// Kotlin: `setDefaultApp(appId: String, mimeType: String): Result<Unit>`
pub async fn set_default_app(app_id: impl Into<String>, mime_type: impl AsRef<str>) -> Result<(), OpenWithError> {
    let app_id = app_id.into();
    let mime = kompoz_mime::canonical_mime_type(mime_type.as_ref());
    if !mime.contains('/') {
        return Err(OpenWithError::Failed(format!("{mime:?} isn't a MIME type (type/subtype)")));
    }
    on_thread(move |b| b.set_default_app(&app_id, &mime)).await
}

/// The default first, the others in their order, each app once (the first of its id kept), at most one default.
#[cfg_attr(not(any(target_os = "linux", windows, target_os = "macos", target_os = "android", test)), allow(dead_code))]
pub(crate) fn default_first(mut apps: Vec<AppInfo>) -> Vec<AppInfo> {
    let mut seen = std::collections::HashSet::new();
    apps.retain(|a| seen.insert(a.id.clone()));
    if let Some(i) = apps.iter().position(|a| a.is_default) {
        let d = apps.remove(i);
        apps.insert(0, d);
    }
    for a in apps.iter_mut().skip(1) {
        a.is_default = false;
    }
    apps
}

#[cfg(test)]
mod tests;
