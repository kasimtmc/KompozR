//! KompozR's "set as wallpaper", a KompozR library (stage 21; Raf's request): a picture made the desktop's wallpaper,
//! the lock screen's, or both ([`set_wallpaper`] with a [`WallpaperTarget`]), and which of those this system lets an
//! app set ([`is_wallpaper_target_supported`]), so that an image viewer shows only the menu items that work.
//!
//! ```text
//! if (isWallpaperTargetSupported(WallpaperTarget.Both)) {
//!     DropdownMenuItem({ Text("Set as wallpaper") }, onClick = {
//!         scope.launch { setWallpaper(photo, WallpaperTarget.Both).onFailure { status = "$it" } }
//!     })
//! }
//! ```
//!
//! What a platform does is its [`WallpaperBackend`] (the process's: [`set_wallpaper_backend`]), this library's own
//! backends, set by its installer as the platform starts:
//! - **Linux** ([`linux`]), by the desktop (`XDG_CURRENT_DESKTOP`):
//!   - **KDE Plasma**: every desktop's wallpaper through Plasma's shell (`org.kde.PlasmaShell.evaluateScript`:
//!     `org.kde.image`'s `Image`), the lock screen's in `kscreenlockerrc` (`kwriteconfig6`, else `kwriteconfig5`:
//!     `[Greeter][Wallpaper][org.kde.image][General] Image`);
//!   - **GNOME** (and Unity, Budgie): GSettings' `org.gnome.desktop.background` `picture-uri` and
//!     `picture-uri-dark`; **Cinnamon**: `org.cinnamon.desktop.background` `picture-uri`; **MATE**:
//!     `org.mate.background` `picture-filename`; **COSMIC**: its background's configuration
//!     (`cosmic/com.system76.CosmicBackground/v1/all`, the same on every display), which cosmic-bg follows. Their
//!     lock screens show the desktop's wallpaper: [`WallpaperTarget::Both`] is the desktop's, the lock screen alone
//!     can't be set;
//!   - any other desktop, and inside a sandbox (Flatpak, Snap): the desktop portal's
//!     (`org.freedesktop.portal.Wallpaper.SetWallpaperFile`, `set-on` `background`, `lockscreen` or `both`, the
//!     picture passed as a file descriptor); the portal may ask the user first ([`WallpaperError::Cancelled`] if
//!     they say no).
//! - **Windows**: `IDesktopWallpaper::SetWallpaper` (every monitor's); the lock screen's through
//!   `UserProfilePersonalizationSettings.TrySetLockScreenImageAsync`, where Windows lets an app set it
//!   (`UserProfilePersonalizationSettings.IsSupported`: not every edition does), else `LockScreen.SetImageFileAsync`
//!   (which Windows may refuse an unpackaged app: the error says so).
//! - **macOS**: `NSWorkspace.setDesktopImageURL` on every screen (each screen's scaling options kept); macOS lets
//!   no app set the lock screen's own picture (it shows the desktop's): [`WallpaperTarget::LockScreen`] isn't
//!   supported.
//! - **Android** (`android`, its Kotlin half in this crate's `android/` Gradle module, `:kompoz-wallpaper`, which asks
//!   for `SET_WALLPAPER` in its manifest): `WallpaperManager.setStream` with `FLAG_SYSTEM`, `FLAG_LOCK` or both, where
//!   `isWallpaperSupported` and `isSetWallpaperAllowed` (a device policy may forbid it).
//! - The web and the headless platform have none. A test sets a backend of its own.
//!
//! [`set_wallpaper`] suspends: the backend is asked on a thread of its own (a portal's question, Android's decoding of
//! a large picture never block the UI thread). See docs/limits.md.
//!
//! (stage 21) A KompozR library: the umbrella `kompoz` links it (`kompoz::wallpaper`, feature `wallpaper`); an app
//! on the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_wallpaper);`.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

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
            set_wallpaper_backend(Some(Arc::new(linux::DesktopWallpaper::session())))
        }
        #[cfg(windows)]
        PlatformKind::Windows => set_wallpaper_backend(Some(Arc::new(windows::Personalization))),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => set_wallpaper_backend(Some(Arc::new(macos::DesktopPicture))),
        _ => {}
    }
}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-wallpaper").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-wallpaper").on_start(start));

/// Where a picture is set ([`set_wallpaper`]): Android's `WallpaperManager.FLAG_SYSTEM`, `FLAG_LOCK`, both.
///
/// Kotlin: `WallpaperTarget`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WallpaperTarget {
    /// The desktop's (the home screen's) wallpaper.
    Desktop,
    /// The lock screen's.
    LockScreen,
    /// Both.
    Both,
}

/// Why the wallpaper wasn't set.
///
/// Kotlin: `WallpaperError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum WallpaperError {
    /// This platform can't set it there ([`is_wallpaper_target_supported`] says so), or no backend was set.
    Unsupported,
    /// The picture isn't there.
    NotFound(PathBuf),
    /// The user said no (the desktop portal's question).
    Cancelled,
    /// What the system said went wrong otherwise, in its words.
    Failed(String),
}

impl fmt::Display for WallpaperError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WallpaperError::Unsupported => f.write_str("the wallpaper can't be set there on this platform"),
            WallpaperError::NotFound(p) => write!(f, "{} isn't there", p.display()),
            WallpaperError::Cancelled => f.write_str("the wallpaper wasn't changed"),
            WallpaperError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for WallpaperError {}

/// A platform's wallpaper ([`set_wallpaper_backend`]): [`set`](Self::set) called on a thread of
/// [`kompoz_wallpaper`]'s own (blocking it as long as it takes), never on the UI thread.
///
/// [`kompoz_wallpaper`]: crate
pub trait WallpaperBackend: Send + Sync {
    /// Whether it can set the wallpaper of `target` (asked on any thread, quickly).
    fn supports(&self, target: WallpaperTarget) -> bool;

    /// The picture at `path` (there, absolute) made `target`'s wallpaper.
    fn set(&self, path: &Path, target: WallpaperTarget) -> Result<(), WallpaperError>;
}

static BACKEND: RwLock<Option<Arc<dyn WallpaperBackend>>> = RwLock::new(None);

/// The platform's wallpaper from now on (set as it starts; a test's; none: there is none).
pub fn set_wallpaper_backend(backend: Option<Arc<dyn WallpaperBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's wallpaper, if it has one.
pub fn wallpaper_backend() -> Option<Arc<dyn WallpaperBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether this platform lets an app set `target`'s wallpaper (module docs): what an app shows its "Set as
/// wallpaper" items by.
///
/// Kotlin: `isWallpaperTargetSupported(target: WallpaperTarget): Boolean`
pub fn is_wallpaper_target_supported(target: WallpaperTarget) -> bool {
    wallpaper_backend().is_some_and(|b| b.supports(target))
}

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

/// Makes the picture at `path` (a PNG or JPEG: what every system takes) the wallpaper of `target`; suspends until it
/// is set (or the user said no to the portal's question). A picture that isn't there is
/// [`WallpaperError::NotFound`]; a target this platform can't set, [`WallpaperError::Unsupported`].
///
/// ```text
/// setWallpaper("/home/me/Pictures/dunes.jpg", WallpaperTarget.Desktop)
/// ```
///
/// Kotlin: `setWallpaper(path: String, target: WallpaperTarget): Result<Unit>`
pub async fn set_wallpaper(path: impl Into<PathBuf>, target: WallpaperTarget) -> Result<(), WallpaperError> {
    let path: PathBuf = path.into();
    let path = std::path::absolute(&path).unwrap_or(path);
    if !path.is_file() {
        return Err(WallpaperError::NotFound(path));
    }
    let Some(backend) = wallpaper_backend().filter(|b| b.supports(target)) else {
        return Err(WallpaperError::Unsupported);
    };
    let slot = Arc::new(Mutex::new(Slot { value: None, waker: None }));
    let theirs = slot.clone();
    let spawned = std::thread::Builder::new().name("kompoz-wallpaper".into()).spawn(move || {
        let value = backend.set(&path, target);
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
        return Err(WallpaperError::Failed(format!("no thread to set it on: {e}")));
    }
    Answer(slot).await
}

/// A `file://` URI of an absolute path, its bytes percent-encoded where a URI's path can't hold them.
pub fn file_uri(path: &Path) -> String {
    let mut out = String::from("file://");
    for b in path.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~!$&'()*+,;=:@".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    static LOCK: Mutex<()> = Mutex::new(());

    #[derive(Default)]
    struct Fake {
        set: Mutex<Vec<(PathBuf, WallpaperTarget)>>,
    }

    impl WallpaperBackend for Fake {
        fn supports(&self, target: WallpaperTarget) -> bool {
            target != WallpaperTarget::LockScreen
        }
        fn set(&self, path: &Path, target: WallpaperTarget) -> Result<(), WallpaperError> {
            self.set.lock().unwrap().push((path.to_path_buf(), target));
            Ok(())
        }
    }

    /// The future of a call, polled until it is ready (the call's thread wakes it).
    fn block_on<F: Future>(f: F) -> F::Output {
        struct Wake(std::thread::Thread);
        impl std::task::Wake for Wake {
            fn wake(self: Arc<Self>) {
                self.0.unpark();
            }
        }
        let waker = Waker::from(Arc::new(Wake(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        let mut f = std::pin::pin!(f);
        loop {
            if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
            std::thread::park();
        }
    }

    /// A picture set where the backend can, made absolute; one that isn't there, or a target it can't, refused
    /// before it is asked; none: unsupported.
    #[test]
    fn a_picture_is_set_where_it_can_be() {
        let _serial = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("kompoz-wallpaper-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let picture = dir.join("dunes.png");
        std::fs::write(&picture, b"\x89PNG\r\n\x1a\n").unwrap();
        set_wallpaper_backend(None);
        assert!(!is_wallpaper_target_supported(WallpaperTarget::Desktop));
        assert_eq!(block_on(set_wallpaper(&picture, WallpaperTarget::Desktop)), Err(WallpaperError::Unsupported));
        let fake = Arc::new(Fake::default());
        set_wallpaper_backend(Some(fake.clone()));
        assert!(is_wallpaper_target_supported(WallpaperTarget::Both));
        assert!(!is_wallpaper_target_supported(WallpaperTarget::LockScreen));
        block_on(set_wallpaper(&picture, WallpaperTarget::Both)).unwrap();
        assert_eq!(block_on(set_wallpaper(&picture, WallpaperTarget::LockScreen)), Err(WallpaperError::Unsupported));
        let missing = dir.join("none.png");
        assert_eq!(
            block_on(set_wallpaper(&missing, WallpaperTarget::Desktop)),
            Err(WallpaperError::NotFound(missing.clone()))
        );
        assert_eq!(*fake.set.lock().unwrap(), [(picture.clone(), WallpaperTarget::Both)]);
        set_wallpaper_backend(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn paths_become_file_uris() {
        assert_eq!(
            file_uri(Path::new("/home/me/My Photos/dune #1.jpg")),
            "file:///home/me/My%20Photos/dune%20%231.jpg"
        );
        assert_eq!(file_uri(Path::new("/tmp/ü.png")), "file:///tmp/%C3%BC.png");
    }
}
