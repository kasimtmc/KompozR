//! KompozR's wake lock, a KompozR library (stage 21; Raf's request): the device kept awake while a long job runs —
//! a copy of many files, an archive packed, a download — as Android's `PowerManager.PARTIAL_WAKE_LOCK` does: the
//! system doesn't go to sleep (suspend) on its own, the screen is still free to dim and turn off. The lock is a
//! guard ([`WakeLock`]): released by [`WakeLock::release`] or as it is dropped, whichever comes first; several may
//! be held at once (each its own).
//!
//! ```text
//! val lock = acquireWakeLock("Copying 1 200 files").getOrNull()
//! try { copyAll() } finally { lock?.release() }
//! ```
//!
//! What a platform does is its [`WakeLockBackend`] (the process's: [`set_wake_lock_backend`]), this library's own
//! backends, set by its installer as the platform starts:
//! - **Linux**: logind's sleep inhibitor (`org.freedesktop.login1.Manager.Inhibit("sleep", app, reason, "block")`
//!   on the system bus; the lock is the file descriptor it gives, closed to release it), as `systemd-inhibit` takes
//!   one; inside a sandbox (Flatpak, Snap), or where logind isn't there, the desktop portal's
//!   (`org.freedesktop.portal.Inhibit`, its suspend flag; released by closing its request). The desktops' power
//!   managers (KDE's PowerDevil, GNOME's) keep to both.
//! - **Windows**: a power request (`PowerCreateRequest` with the reason, `PowerSetRequest` of
//!   `PowerRequestSystemRequired`; `PowerClearRequest` and the handle closed to release it) — what
//!   `SetThreadExecutionState(ES_SYSTEM_REQUIRED)` does, held by a handle rather than by a thread, its reason shown
//!   by `powercfg /requests`.
//! - **macOS**: an IOKit power assertion (`IOPMAssertionCreateWithName` of `PreventUserIdleSystemSleep`, named by the
//!   reason; `IOPMAssertionRelease`), shown by `pmset -g assertions`.
//! - **Android** (`android`, its Kotlin half in this crate's `android/` Gradle module, `:kompoz-wake-lock`, which
//!   asks for `WAKE_LOCK` in its manifest): `PowerManager.newWakeLock(PARTIAL_WAKE_LOCK, "<app>:<reason>")`,
//!   acquired and released. Android stops an app's work in the background anyway unless it runs in a foreground
//!   service: a wake lock keeps the CPU on, not the app alive.
//! - The web and the headless platform have none ([`is_wake_lock_available`] false). A test sets a backend of its
//!   own.
//!
//! See docs/limits.md.
//!
//! (stage 21) A KompozR library: the umbrella `kompoz` links it (`kompoz::wake_lock`, feature `wake-lock`); an app
//! on the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_wake_lock);`.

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
use std::sync::{Arc, Mutex, RwLock};

// (stage 21) The library's installer: the platform's backend set as a platform starts (Android's as its natives load,
// where the app's classes are found); none on the web and the headless platform.
fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
    use kompoz_platform_sys::library::PlatformKind;
    match start.platform {
        #[cfg(target_os = "linux")]
        PlatformKind::Wayland | PlatformKind::X11 => {
            set_wake_lock_backend(Some(Arc::new(linux::SleepInhibitor::session())))
        }
        #[cfg(windows)]
        PlatformKind::Windows => set_wake_lock_backend(Some(Arc::new(windows::PowerRequests))),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => set_wake_lock_backend(Some(Arc::new(macos::PowerAssertions))),
        _ => {}
    }
}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-wake-lock").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-wake-lock").on_start(start));

/// Why a wake lock couldn't be taken.
///
/// Kotlin: `WakeLockError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum WakeLockError {
    /// This platform has none ([`is_wake_lock_available`] says so), or no backend was set.
    Unsupported,
    /// What the system said went wrong, in its words (no logind and no portal, a permission missing …).
    Failed(String),
}

impl fmt::Display for WakeLockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WakeLockError::Unsupported => f.write_str("no wake lock on this platform"),
            WakeLockError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for WakeLockError {}

/// What a backend holds for one lock: dropped, it is released.
pub trait HeldWakeLock: Send {}

/// A platform's wake lock ([`set_wake_lock_backend`]): asked on the caller's thread.
pub trait WakeLockBackend: Send + Sync {
    /// Whether it has one (asked on any thread, quickly).
    fn is_available(&self) -> bool;

    /// The device kept awake for `reason` (never empty) until what this gives is dropped.
    fn acquire(&self, reason: &str) -> Result<Box<dyn HeldWakeLock>, WakeLockError>;
}

static BACKEND: RwLock<Option<Arc<dyn WakeLockBackend>>> = RwLock::new(None);

/// The platform's wake lock from now on (set as it starts; a test's; none: there is none). Locks held stay held.
pub fn set_wake_lock_backend(backend: Option<Arc<dyn WakeLockBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's wake lock, if it has one.
pub fn wake_lock_backend() -> Option<Arc<dyn WakeLockBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether this platform can keep the device awake (module docs): not the web, not the headless platform.
///
/// Kotlin: `isWakeLockAvailable(): Boolean`
pub fn is_wake_lock_available() -> bool {
    wake_lock_backend().is_some_and(|b| b.is_available())
}

/// The device kept awake (not suspended; its screen may still turn off) for `reason` — what the job is, as the
/// system shows it to the user (`powercfg /requests`, `pmset -g assertions`, `systemd-inhibit --list`) — until the
/// lock is released or dropped. An empty reason is the app's name.
///
/// ```text
/// val lock = acquireWakeLock("Packing photos.zip").getOrThrow()
/// lock.release()
/// ```
///
/// Kotlin: `acquireWakeLock(reason: String): Result<WakeLock>`
pub fn acquire_wake_lock(reason: impl AsRef<str>) -> Result<WakeLock, WakeLockError> {
    let reason = reason.as_ref().trim();
    let reason = if reason.is_empty() { kompoz_platform_sys::system::app_name() } else { reason.to_string() };
    let backend = wake_lock_backend().ok_or(WakeLockError::Unsupported)?;
    let held = backend.acquire(&reason)?;
    Ok(WakeLock { reason: reason.into(), held: Arc::new(Mutex::new(Some(held))) })
}

/// A wake lock held ([`acquire_wake_lock`]): the device kept awake until [`release`](WakeLock::release) or until
/// it is dropped (Android's `PowerManager.WakeLock`, acquired once). A clone is the same lock (as a Kotlin
/// reference is): released by any of them, or as the last is dropped.
///
/// Kotlin: `WakeLock`
#[derive(Clone)]
pub struct WakeLock {
    reason: Arc<str>,
    held: Arc<Mutex<Option<Box<dyn HeldWakeLock>>>>,
}

impl WakeLock {
    /// What it was taken for.
    pub fn reason(&self) -> &str {
        &self.reason
    }

    /// Whether it is still held (not released).
    ///
    /// Kotlin: `isHeld: Boolean`
    pub fn is_held(&self) -> bool {
        self.held.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// Releases it (the device may sleep again, if nothing else keeps it awake); again, it does nothing.
    pub fn release(&self) {
        let held = self.held.lock().unwrap_or_else(|e| e.into_inner()).take();
        drop(held);
    }
}

/// The same lock (a clone of it), as Kotlin's references are equal.
impl PartialEq for WakeLock {
    fn eq(&self, other: &WakeLock) -> bool {
        Arc::ptr_eq(&self.held, &other.held)
    }
}

impl Eq for WakeLock {}

impl fmt::Debug for WakeLock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WakeLock").field("reason", &self.reason).field("held", &self.is_held()).finish()
    }
}

/// A backend of a test's: the locks it holds, by their reasons.
#[derive(Default)]
pub struct FakeWakeLocks {
    held: Arc<Mutex<Vec<(u64, String)>>>,
    next: std::sync::atomic::AtomicU64,
}

impl FakeWakeLocks {
    pub fn new() -> FakeWakeLocks {
        FakeWakeLocks::default()
    }

    /// The reasons of the locks held now, in the order they were taken.
    pub fn held(&self) -> Vec<String> {
        self.held.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(_, r)| r.clone()).collect()
    }
}

struct FakeHeld {
    id: u64,
    held: Arc<Mutex<Vec<(u64, String)>>>,
}

impl HeldWakeLock for FakeHeld {}

impl Drop for FakeHeld {
    fn drop(&mut self) {
        self.held.lock().unwrap_or_else(|e| e.into_inner()).retain(|(id, _)| *id != self.id);
    }
}

impl WakeLockBackend for FakeWakeLocks {
    fn is_available(&self) -> bool {
        true
    }

    fn acquire(&self, reason: &str) -> Result<Box<dyn HeldWakeLock>, WakeLockError> {
        let id = self.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.held.lock().unwrap_or_else(|e| e.into_inner()).push((id, reason.to_string()));
        Ok(Box::new(FakeHeld { id, held: self.held.clone() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static LOCK: Mutex<()> = Mutex::new(());

    /// A lock is held until it is released or dropped, each its own; released twice, nothing more happens.
    #[test]
    fn a_lock_is_held_until_released_or_dropped() {
        let _serial = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let fake = Arc::new(FakeWakeLocks::new());
        set_wake_lock_backend(Some(fake.clone()));
        assert!(is_wake_lock_available());
        let copy = acquire_wake_lock("Copying files").unwrap();
        let pack = acquire_wake_lock("  Packing  ").unwrap();
        assert_eq!(fake.held(), ["Copying files", "Packing"]);
        assert!(copy.is_held());
        assert_eq!(pack.reason(), "Packing");
        copy.release();
        assert!(!copy.is_held());
        copy.release();
        assert_eq!(fake.held(), ["Packing"]);
        drop(pack);
        assert!(fake.held().is_empty());
        drop(copy);
        // (a clone is the same lock: held while any is, released by any)
        let job = acquire_wake_lock("Job").unwrap();
        let shown = job.clone();
        assert_eq!(job, shown);
        assert_ne!(job, acquire_wake_lock("Other").unwrap());
        drop(job);
        assert_eq!(fake.held(), ["Job"]);
        shown.clone().release();
        assert!(!shown.is_held() && fake.held().is_empty());
        set_wake_lock_backend(None);
    }

    /// No backend: none available, none taken; an empty reason is the app's name.
    #[test]
    fn without_a_backend_there_is_none() {
        let _serial = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_wake_lock_backend(None);
        assert!(!is_wake_lock_available());
        assert_eq!(acquire_wake_lock("x").unwrap_err(), WakeLockError::Unsupported);
        let fake = Arc::new(FakeWakeLocks::new());
        set_wake_lock_backend(Some(fake.clone()));
        let lock = acquire_wake_lock("").unwrap();
        assert_eq!(lock.reason(), kompoz_platform_sys::system::app_name());
        assert_eq!(format!("{lock:?}"), format!("WakeLock {{ reason: {:?}, held: true }}", lock.reason()));
        set_wake_lock_backend(None);
    }
}
