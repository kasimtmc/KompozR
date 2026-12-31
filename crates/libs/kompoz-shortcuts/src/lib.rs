//! KompozR's pinned shortcuts, a KompozR library (stage 21): a shortcut to one of the app's places — a folder of a
//! file manager, a chat, a note — put on the home screen or the desktop, opening the app at that place (its deep
//! link) when it is clicked, and taken away again: the same API on every platform (Android's `ShortcutManager`
//! names), with a query of whether this platform can ([`is_request_pin_shortcut_supported`]).
//!
//! ```text
//! val shortcut = ShortcutInfo(id = "downloads", shortLabel = "Downloads", link = "raf://folder/Downloads")
//! if (isRequestPinShortcutSupported()) requestPinShortcut(shortcut)
//! ```
//!
//! - **Android** (`KompozShortcuts`, a Kotlin object of the library's `android/` module):
//!   `ShortcutManager.requestPinShortcut` — the launcher asks the user and places it — of an `ACTION_VIEW` intent of
//!   the link to the app's own launcher activity (KompozActivity takes it as a deep link), the icon the PNG given
//!   (else the app's own); [`remove_shortcut`] disables it (`disableShortcuts`: a launcher keeps a pinned shortcut
//!   until the user removes it, greyed out).
//! - **Linux**: a desktop entry on the user's Desktop (`XDG_DESKTOP_DIR`, `<app id>.<id>.desktop`, executable), its
//!   `Exec` the app's program (its AppImage's, or `flatpak run <id>` in a Flatpak) with the link, its `Icon` the PNG
//!   given (else the app's icon name). KDE's desktop shows it at once; GNOME's (with its Desktop Icons extension)
//!   asks once whether to allow launching it.
//! - **Windows**: a `.lnk` on the user's Desktop (`<label>.lnk`), the app's program with the link as its argument,
//!   the icon an `.ico` given (else the program's).
//! - macOS (its Dock and Finder have no shortcut an app may place), the web and the headless platform: none
//!   ([`ShortcutError::Unsupported`]).
//!
//! On the desktops the app is started with the link among its arguments, which KompozR's platform takes as a deep
//! link (as the single instance passes it on to the running copy). How the shortcut crosses JNI and how the desktop
//! entry is written is plain Rust, tested on every host.
//!
//! (stage 21) A KompozR library: the umbrella `kompoz` links it (`kompoz::shortcuts`, feature `shortcuts`); an app on
//! the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_shortcuts);`.

#![deny(unsafe_code)]

#[cfg(target_os = "android")]
mod android;
pub mod desktop_entry;
#[cfg(windows)]
mod windows;

use kompoz_runtime::KotlinProperties;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

// (stage 21) The library's installer: the platform's backend set as a platform starts (Android's as its natives
// load); none on macOS, the web and the headless platform.
fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg(any(target_os = "linux", windows))]
    use kompoz_platform_sys::library::PlatformKind;
    match start.platform {
        #[cfg(target_os = "linux")]
        PlatformKind::Wayland | PlatformKind::X11 => {
            if let Some(desktop) = desktop_entry::DesktopShortcuts::session() {
                set_shortcuts_backend(Some(Arc::new(desktop)));
            }
        }
        #[cfg(windows)]
        PlatformKind::Windows => set_shortcuts_backend(Some(Arc::new(windows::DesktopLinks))),
        _ => {}
    }
}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-shortcuts").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-shortcuts").on_start(start));

/// A shortcut to one of the app's places (Android's `ShortcutInfo`, in its names).
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct ShortcutInfo {
    /// Its id, the app's own (`downloads`): the same id replaces the shortcut, [`remove_shortcut`] takes it away.
    pub id: String,
    /// What it is labelled with (the launcher's, the desktop's).
    pub short_label: String,
    /// A longer label where there is room (a tooltip, the desktop entry's `Comment`).
    pub long_label: Option<String>,
    /// Its icon: a PNG (Android, Linux) or an `.ico` (Windows) file; none: the app's own.
    pub icon: Option<PathBuf>,
    /// The deep link the app is opened with (`raf://folder/Downloads`).
    pub link: String,
}

/// A shortcut with its id, label and link (no long label, the app's icon).
///
/// Kotlin: `ShortcutInfo(id: String, shortLabel: String, link: String, longLabel: String? = null, icon: String? = null)`
#[allow(non_snake_case)]
pub fn ShortcutInfo(id: impl Into<String>, short_label: impl Into<String>, link: impl Into<String>) -> ShortcutInfo {
    ShortcutInfo { id: id.into(), short_label: short_label.into(), long_label: None, icon: None, link: link.into() }
}

/// Why it couldn't be done.
///
/// Kotlin: `ShortcutError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ShortcutError {
    /// This platform places no shortcut ([`is_request_pin_shortcut_supported`]), or the launcher doesn't take any.
    Unsupported,
    /// The shortcut can't be one: an empty id, label or link, or an id that isn't a file name's part.
    Invalid(String),
    /// No shortcut of that id is there.
    NotFound(String),
    /// What the system said went wrong otherwise, in its words.
    Failed(String),
}

impl fmt::Display for ShortcutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShortcutError::Unsupported => f.write_str("no shortcut is placed on this platform"),
            ShortcutError::Invalid(why) => write!(f, "not a shortcut: {why}"),
            ShortcutError::NotFound(id) => write!(f, "no shortcut {id:?}"),
            ShortcutError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for ShortcutError {}

impl ShortcutInfo {
    /// Whether it can be one: an id of letters, digits, `-`, `_` and `.` (a file's name's part), a label and a link.
    pub fn check(&self) -> Result<(), ShortcutError> {
        let id_ok = !self.id.is_empty()
            && !self.id.starts_with('.')
            && self.id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
        if !id_ok {
            return Err(ShortcutError::Invalid(format!("the id {:?} (letters, digits, -, _ and .)", self.id)));
        }
        if self.short_label.trim().is_empty() {
            return Err(ShortcutError::Invalid("no label".into()));
        }
        if self.link.trim().is_empty() {
            return Err(ShortcutError::Invalid("no link".into()));
        }
        Ok(())
    }
}

/// The platform's shortcuts ([`set_shortcuts_backend`]; a test's).
pub trait ShortcutsBackend: Send + Sync {
    /// Whether it places shortcuts now (Android: the launcher takes them).
    fn is_supported(&self) -> bool;
    /// `shortcut` placed (asked of the launcher on Android); one of the same id replaced.
    fn request_pin(&self, shortcut: &ShortcutInfo) -> Result<(), ShortcutError>;
    /// The shortcut `id` taken away.
    fn remove(&self, id: &str) -> Result<(), ShortcutError>;
}

static BACKEND: RwLock<Option<Arc<dyn ShortcutsBackend>>> = RwLock::new(None);

/// The platform's shortcuts from now on (set as the platform starts; a test's; none: there are none).
pub fn set_shortcuts_backend(backend: Option<Arc<dyn ShortcutsBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's shortcuts, if it has them.
pub fn shortcuts_backend() -> Option<Arc<dyn ShortcutsBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether this platform places shortcuts now (module docs): what an app shows its "add to home screen" item by.
///
/// Kotlin: `isRequestPinShortcutSupported(): Boolean`
pub fn is_request_pin_shortcut_supported() -> bool {
    shortcuts_backend().is_some_and(|b| b.is_supported())
}

/// `shortcut` placed on the home screen (Android: the launcher asks the user) or the desktop; one of the same id
/// replaced.
///
/// Kotlin: `requestPinShortcut(shortcut: ShortcutInfo): Result<Unit>`
pub fn request_pin_shortcut(shortcut: &ShortcutInfo) -> Result<(), ShortcutError> {
    shortcut.check()?;
    shortcuts_backend().ok_or(ShortcutError::Unsupported)?.request_pin(shortcut)
}

/// The app's shortcut `id` taken away (Android: disabled, greyed out until the user removes it).
///
/// Kotlin: `removeShortcut(id: String): Result<Unit>`
pub fn remove_shortcut(id: &str) -> Result<(), ShortcutError> {
    shortcuts_backend().ok_or(ShortcutError::Unsupported)?.remove(id)
}

/// The shortcut's fields as they cross JNI to KompozShortcuts: texts each ended by a NUL — its id, short label,
/// long label (empty: none), icon's path (empty: none), link.
pub fn encode_shortcut(shortcut: &ShortcutInfo) -> Vec<u8> {
    let icon = shortcut.icon.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let fields = [
        shortcut.id.as_str(),
        shortcut.short_label.as_str(),
        shortcut.long_label.as_deref().unwrap_or_default(),
        icon.as_str(),
        shortcut.link.as_str(),
    ];
    let mut out = Vec::new();
    for f in fields {
        out.extend_from_slice(f.as_bytes());
        out.push(0);
    }
    out
}

/// KompozShortcuts' answer: `ok`, `unsupported`, `not found`, or what failed.
pub fn answer_of(text: &str, id: &str) -> Result<(), ShortcutError> {
    match text {
        "ok" => Ok(()),
        "unsupported" => Err(ShortcutError::Unsupported),
        "not found" => Err(ShortcutError::NotFound(id.to_string())),
        why => Err(ShortcutError::Failed(why.to_string())),
    }
}
