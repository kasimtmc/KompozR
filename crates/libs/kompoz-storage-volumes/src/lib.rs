//! KompozR's storage volumes, a KompozR library (stage 19; its own crate from stage 20): the device's storage
//! volumes, as Android's `StorageManager` has them, on every platform: the internal
//! storage, SD cards, USB drives, a desktop's other disks and network shares — each one's name, where its files are
//! (where the app can reach them), whether it is the primary one, removable, its state, its id, its size and free
//! space ([`StorageVolume`]) — and their changes as they are mounted and unmounted ([`StorageVolumeChange`]).
//!
//! ```text
//! val volumes by rememberStorageVolumes()
//! StorageVolumeChangeHandler { change -> if (change.isMounted()) snackbar("${change.volume.description} is in") }
//! LazyColumn { items(volumes) { v -> Text("${v.description}: ${v.freeBytes} of ${v.totalBytes}") } }
//! ```
//!
//! What a platform does is its [`PlatformStorageVolumes`] (the process's: [`set_storage_volumes_backend`]), this
//! library's own backends, set by its installer as the platform starts. Android (`android`, with the Kotlin half in
//! this crate's `android/` Gradle module, :kompoz-storage-volumes): `StorageManager.getStorageVolumes()` (a volume's directory from
//! Android 11; its sizes from `StatFs` where the app can read it), changes from the `StorageVolumeCallback` (Android
//! 11) or the media broadcasts. Linux: the mounts of `/proc/self/mountinfo` a file manager shows (the root, what is
//! under `/media`, `/run/media`, `/mnt` and the home folder, removable drives and network shares; the system's own
//! and the virtual file systems left out), their labels and UUIDs from `/dev/disk`, changes as the kernel tells the
//! file (`poll`). Windows: the logical drives (`GetLogicalDriveStrings`, `GetVolumeInformation`, the drive type),
//! changes from `WM_DEVICECHANGE` (heard on the platform's hidden window: `kompoz_platform::backend::windows`).
//! macOS: the mounted volumes (`NSFileManager`'s, their resource values), changes from NSWorkspace's mount
//! notifications. The web and the headless platform have none. A test sets a [`FakeStorageVolumes`]. See
//! docs/limits.md.
//!
//! (stage 21) And what a file manager does to them: [`StorageManager::mount`], `unmount`, `eject` ("safely remove")
//! and `unlock` (an encrypted volume's passphrase), each suspending until it is done, their failures told apart
//! ([`StorageVolumeError`]: busy with the processes using it, not authorized, dismissed, not supported…); what can
//! be done to a volume now is its [`actions`](StorageVolume::actions), what the platform can do
//! [`StorageManager::supports`]. Linux: UDisks2 on the system bus (the volumes it knows that aren't mounted listed
//! too, polkit asking the user where the system's policy wants it). Windows: a removable drive unmounted and ejected
//! (no mount: Windows mounts every volume itself). macOS: NSFileManager's unmount and eject, DiskArbitration's mount.
//! Android: none (the system mounts).
//!
//! ```text
//! val result = LocalStorageManager.current.eject(volume)   // in a coroutine
//! if (result.isFailure) status = "Not ejected: ${result.exceptionOrNull()}"   // "the volume is in use by vlc (4242)"
//! ```
//!
//! The all files access a file manager asks for (`MANAGE_EXTERNAL_STORAGE`, macOS's Full Disk Access) is the core's
//! run-time permissions' (`LocalPermissions`), not this library's.
//!
//! (stage 20 U2) A KompozR library: the umbrella `kompoz` links it (`kompoz::storage_volumes`, its names in the
//! prelude); an app on the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_storage_volumes);`.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]
// (Compose's names: `LocalStorageManager`, `StorageVolumeChangeHandler`)
#![allow(non_upper_case_globals, non_snake_case)]

// The platforms' backends (stage 20 WP4: kompoz-platform's until then); Android's list and Windows' drive types are
// read on every host.
#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod android;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(target_os = "macos", test))]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod macos_rules;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod windows;

// (stage 20) The library's installer: the platform's volumes set as a platform starts (Android's as its natives load,
// where the app's classes are found); none on the web and the headless platform.
fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
    use kompoz_platform_sys::library::PlatformKind;
    match start.platform {
        #[cfg(target_os = "linux")]
        PlatformKind::Wayland | PlatformKind::X11 => linux::install(),
        #[cfg(windows)]
        PlatformKind::Windows => windows::install(),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => macos::install(),
        _ => {}
    }
}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-storage-volumes").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-storage-volumes").on_start(start));

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

use kompoz_runtime::{
    KompozitionLocal, KotlinProperties, MutableState, RememberObserver, SideEffect, State, kompozable,
    mutable_state_of, remember, remember_observer,
};
use std::cell::RefCell;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::task::{Context, Poll, Waker};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where a volume is (Android's `Environment.MEDIA_*`, what `StorageVolume.getState()` says).
///
/// Kotlin: `StorageVolumeState`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum StorageVolumeState {
    /// Its files can be read and written.
    #[default]
    Mounted,
    /// Its files can be read only.
    MountedReadOnly,
    /// It is there, not mounted.
    Unmounted,
    /// Being checked before it is mounted.
    Checking,
    /// Being taken out (unmounted for it).
    Ejecting,
    /// It was taken out.
    Removed,
    /// It was taken out without being unmounted first.
    BadRemoval,
    /// Its file system can't be mounted (blank, or damaged).
    Unmountable,
    /// (stage 21) It is encrypted and its key wasn't given: [`StorageManager::unlock`] it with its passphrase, then
    /// mount what that gives (a LUKS volume on Linux).
    Locked,
    Unknown,
}

impl StorageVolumeState {
    /// Whether its files can be read.
    pub fn is_mounted(&self) -> bool {
        matches!(self, StorageVolumeState::Mounted | StorageVolumeState::MountedReadOnly)
    }
}

/// What kind of storage a volume is.
///
/// Kotlin: `StorageVolumeKind`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum StorageVolumeKind {
    /// The device's own (a phone's shared storage, a desktop's system disk and its other fixed disks).
    #[default]
    Internal,
    /// An SD card.
    SdCard,
    /// A USB drive (Android's USB OTG, a desktop's USB stick or disk).
    Usb,
    /// A share on the network (NFS, SMB, SSHFS, WebDAV).
    Network,
    /// A CD, DVD or Blu-ray disc.
    Optical,
    /// Anything else (a RAM disk, a disk image).
    Other,
}

/// A storage volume (Android's `StorageVolume`, with its size and free space).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default, KotlinProperties)]
pub struct StorageVolume {
    /// What tells it from the others for as long as it is there (its UUID where it has one, else where it is): what
    /// a change names it by.
    pub id: String,
    /// Its file system's UUID (Android's `getUuid()`: none for the primary storage; a desktop's volume serial, its
    /// GUID path on Windows).
    pub uuid: Option<String>,
    /// Its name as the user knows it (its label; Android's `getDescription()`: "Internal shared storage", "SanDisk SD
    /// card").
    pub description: String,
    /// Where its files are (Android's `getDirectory()`, from Android 11; a desktop's mount point, a drive's root);
    /// none where the app can't reach them by a path.
    pub directory: Option<String>,
    /// Whether it is the primary one (a phone's shared storage; a desktop's system disk).
    pub is_primary: bool,
    /// Whether it can be taken out (an SD card, a USB drive; a disc).
    pub is_removable: bool,
    /// Whether it is emulated on the internal storage (Android's shared storage).
    pub is_emulated: bool,
    pub state: StorageVolumeState,
    pub kind: StorageVolumeKind,
    /// Its file system (`ext4`, `vfat`, `ntfs`, `apfs`; empty where the platform doesn't say).
    pub file_system: String,
    /// How big it is, bytes (0: not known, where it can't be read).
    pub total_bytes: i64,
    /// How much of it is free for the app, bytes.
    pub free_bytes: i64,
    /// (stage 21) What the platform can do to it now ([`StorageManager::mount`], `unmount`, `eject`, `unlock`):
    /// none for the system's own volumes, a network share, a platform that can't ([`StorageManager::supports`]).
    pub actions: Vec<StorageVolumeAction>,
}

impl StorageVolume {
    /// Whether its files can be read now.
    pub fn is_mounted(&self) -> bool {
        self.state.is_mounted()
    }

    /// (stage 21) Whether the platform can do `action` to it now (it is in its [`actions`](StorageVolume::actions)).
    pub fn can(&self, action: StorageVolumeAction) -> bool {
        self.actions.contains(&action)
    }

    /// How much of it is used, bytes.
    pub fn used_bytes(&self) -> i64 {
        (self.total_bytes - self.free_bytes).max(0)
    }
}

/// A volume came, went or changed.
///
/// Kotlin: `StorageVolumeChange`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum StorageVolumeChange {
    /// It was mounted (a drive plugged in, a share connected): as it is now.
    Mounted(StorageVolume),
    /// It was unmounted or taken out: as it was last (its state now unmounted, removed or bad removal).
    Unmounted(StorageVolume),
    /// Its state or name changed otherwise (mounted read-only, checked).
    Changed(StorageVolume),
}

impl StorageVolumeChange {
    /// The volume it is about.
    pub fn volume(&self) -> &StorageVolume {
        match self {
            StorageVolumeChange::Mounted(v) | StorageVolumeChange::Unmounted(v) | StorageVolumeChange::Changed(v) => v,
        }
    }

    pub fn is_mounted(&self) -> bool {
        matches!(self, StorageVolumeChange::Mounted(_))
    }

    pub fn is_unmounted(&self) -> bool {
        matches!(self, StorageVolumeChange::Unmounted(_))
    }
}

/// (stage 21) What can be done to a volume: what [`StorageVolume::can`] and [`StorageManager::supports`] are asked of.
///
/// Kotlin: `StorageVolumeAction`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum StorageVolumeAction {
    /// Its file system mounted, where the platform chooses ([`StorageManager::mount`]).
    Mount,
    /// Its file system unmounted, the drive left in ([`StorageManager::unmount`]).
    Unmount,
    /// Its drive made safe to take out: every volume on it unmounted (and locked), then the medium ejected or the
    /// drive powered off ([`StorageManager::eject`]; "safely remove").
    Eject,
    /// Its encryption opened with a passphrase ([`StorageManager::unlock`]).
    Unlock,
}

/// (stage 21) A process that has files open on a volume (what keeps it busy), as the platform tells it.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default, KotlinProperties)]
pub struct StorageVolumeProcess {
    pub pid: u32,
    /// Its name (Linux's `comm`, a program's file name).
    pub name: String,
    /// Its command line, its arguments separated by spaces (empty where it can't be read).
    pub command_line: String,
}

/// (stage 21) Why a volume's action failed.
///
/// Kotlin: `StorageVolumeError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum StorageVolumeError {
    /// Its files are in use: the processes using them where they can be told (Linux: the user's own, read from
    /// `/proc`; macOS: the one the system names; none on Windows and where the platform doesn't say).
    Busy(Vec<StorageVolumeProcess>),
    /// The user or the system's policy didn't allow it (polkit's answer, an administrator's right asked for), with
    /// the platform's text.
    NotAuthorized(String),
    /// The user dismissed the system's authentication prompt.
    Cancelled,
    /// The platform can't do this (to this volume: a network share, the system's own; or at all: Android's, a
    /// mount on Windows), with why.
    NotSupported(String),
    /// It is encrypted and locked: [`StorageManager::unlock`] it first.
    Locked,
    /// The passphrase didn't open it.
    WrongPassphrase,
    /// It isn't there any more.
    NotFound,
    /// Anything else, with the platform's text.
    Failed(String),
}

impl fmt::Display for StorageVolumeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StorageVolumeError::Busy(processes) if processes.is_empty() => f.write_str("the volume is in use"),
            StorageVolumeError::Busy(processes) => {
                f.write_str("the volume is in use by ")?;
                for (i, p) in processes.iter().enumerate() {
                    write!(f, "{}{} ({})", if i > 0 { ", " } else { "" }, p.name, p.pid)?;
                }
                Ok(())
            }
            StorageVolumeError::NotAuthorized(why) => write!(f, "not authorized: {why}"),
            StorageVolumeError::Cancelled => f.write_str("the authentication was dismissed"),
            StorageVolumeError::NotSupported(why) => write!(f, "not supported: {why}"),
            StorageVolumeError::Locked => f.write_str("the volume is locked"),
            StorageVolumeError::WrongPassphrase => f.write_str("the passphrase is wrong"),
            StorageVolumeError::NotFound => f.write_str("the volume isn't there"),
            StorageVolumeError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for StorageVolumeError {}

/// A size as the file managers write it for a volume without a name ("15.9 GB": GIO's, the Finder's units).
#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
pub(crate) fn size_text(bytes: u64) -> String {
    if bytes < 1000 {
        return format!("{bytes} bytes");
    }
    let mut size = bytes as f64 / 1000.0;
    for unit in ["kB", "MB", "GB", "TB"] {
        if size < 1000.0 {
            return format!("{size:.1} {unit}");
        }
        size /= 1000.0;
    }
    format!("{size:.1} PB")
}

/// What changed from `before` to `after` (by id; their sizes aside).
pub fn volume_changes(before: &[StorageVolume], after: &[StorageVolume]) -> Vec<StorageVolumeChange> {
    let mut changes = Vec::new();
    for old in before {
        match after.iter().find(|v| v.id == old.id) {
            None if old.is_mounted() => {
                let mut gone = old.clone();
                gone.state = StorageVolumeState::Removed;
                changes.push(StorageVolumeChange::Unmounted(gone));
            }
            None => {}
            Some(new) if old.is_mounted() && !new.is_mounted() => {
                changes.push(StorageVolumeChange::Unmounted(new.clone()))
            }
            Some(new) if !old.is_mounted() && new.is_mounted() => {
                changes.push(StorageVolumeChange::Mounted(new.clone()))
            }
            Some(new)
                if (old.state, &old.description, &old.directory) != (new.state, &new.description, &new.directory) =>
            {
                changes.push(StorageVolumeChange::Changed(new.clone()))
            }
            Some(_) => {}
        }
    }
    for new in after {
        if !before.iter().any(|v| v.id == new.id) {
            changes.push(if new.is_mounted() {
                StorageVolumeChange::Mounted(new.clone())
            } else {
                StorageVolumeChange::Changed(new.clone())
            });
        }
    }
    changes
}

/// Where a platform tells that its volumes changed (from any thread; the volumes are read again).
pub type VolumesChanged = Arc<dyn Fn() + Send + Sync>;

/// A platform's watch on its volumes: dropped, it stops.
pub trait VolumeWatch: Send {}

/// A platform's storage volumes: the process's, from any thread.
pub trait PlatformStorageVolumes: Send + Sync {
    /// The volumes now, the primary first.
    fn volumes(&self) -> Vec<StorageVolume>;
    /// `changed` called as volumes are mounted, unmounted or change, until what it returns is dropped; none where
    /// the platform can't tell (its volumes are read as they are asked for).
    fn watch(&self, changed: VolumesChanged) -> Option<Box<dyn VolumeWatch>>;

    /// (stage 21) Whether the platform can do `action` at all (to some volume; [`StorageVolume::can`] says for one).
    fn supports(&self, action: StorageVolumeAction) -> bool {
        let _ = action;
        false
    }

    /// (stage 21) `volume` mounted, waited for (the system may ask the user to authenticate meanwhile): where its
    /// files are now. Already mounted, where it is.
    fn mount(&self, volume: &StorageVolume) -> Result<String, StorageVolumeError> {
        let _ = volume;
        Err(StorageVolumeError::NotSupported("this platform doesn't mount volumes".into()))
    }

    /// (stage 21) `volume` unmounted, waited for. Not mounted, nothing done.
    fn unmount(&self, volume: &StorageVolume) -> Result<(), StorageVolumeError> {
        let _ = volume;
        Err(StorageVolumeError::NotSupported("this platform doesn't unmount volumes".into()))
    }

    /// (stage 21) `volume`'s drive made safe to take out, waited for.
    fn eject(&self, volume: &StorageVolume) -> Result<(), StorageVolumeError> {
        let _ = volume;
        Err(StorageVolumeError::NotSupported("this platform doesn't eject drives".into()))
    }

    /// (stage 21) `volume`'s encryption opened with `passphrase`, waited for: the volume it opens (unmounted). Not
    /// locked, that volume.
    fn unlock(&self, volume: &StorageVolume, passphrase: &str) -> Result<StorageVolume, StorageVolumeError> {
        let _ = (volume, passphrase);
        Err(StorageVolumeError::NotSupported("this platform doesn't unlock volumes".into()))
    }
}

static BACKEND: RwLock<Option<Arc<dyn PlatformStorageVolumes>>> = RwLock::new(None);

/// The platform's storage volumes (set as it starts; a test's).
pub fn set_storage_volumes_backend(backend: Option<Arc<dyn PlatformStorageVolumes>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's storage volumes, if it has them.
pub fn storage_volumes_backend() -> Option<Arc<dyn PlatformStorageVolumes>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

// ---- The process's watch: one platform watch, its changes to every listener ----

type Listener = Arc<dyn Fn(&[StorageVolumeChange]) + Send + Sync>;

#[derive(Default)]
struct Watching {
    listeners: Vec<(u64, Listener)>,
    platform: Option<Box<dyn VolumeWatch>>,
    /// The volumes as last read (what a change is told against).
    last: Vec<StorageVolume>,
}

static WATCHING: Mutex<Option<Watching>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

/// The platform told a change: the volumes read again, what changed told to each listener.
fn platform_changed() {
    let Some(backend) = storage_volumes_backend() else { return };
    let now = backend.volumes();
    let (changes, listeners) = {
        let mut w = lock(&WATCHING);
        let Some(w) = w.as_mut() else { return };
        let changes = volume_changes(&w.last, &now);
        w.last = now;
        (changes, w.listeners.iter().map(|(_, l)| l.clone()).collect::<Vec<_>>())
    };
    if changes.is_empty() {
        return;
    }
    for l in listeners {
        l(&changes);
    }
}

/// A listener of the volumes' changes; dropped, it stops listening (the platform's watch stops with the last).
pub struct StorageVolumesListener(u64);

impl Drop for StorageVolumesListener {
    fn drop(&mut self) {
        let platform = {
            let mut w = lock(&WATCHING);
            let Some(watching) = w.as_mut() else { return };
            watching.listeners.retain(|(id, _)| *id != self.0);
            if watching.listeners.is_empty() { w.take().and_then(|w| w.platform) } else { None }
        };
        drop(platform); // (outside the lock: a platform's watch may wait for its thread)
    }
}

impl fmt::Debug for StorageVolumesListener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "StorageVolumesListener({})", self.0)
    }
}

/// `listener` told the volumes' changes, from the platform's thread, until what this returns is dropped.
pub fn listen_storage_volumes(
    listener: impl Fn(&[StorageVolumeChange]) + Send + Sync + 'static,
) -> StorageVolumesListener {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let start = {
        let mut w = lock(&WATCHING);
        let watching = w.get_or_insert_with(Watching::default);
        watching.listeners.push((id, Arc::new(listener)));
        watching.listeners.len() == 1 && watching.platform.is_none()
    };
    if start && let Some(backend) = storage_volumes_backend() {
        let last = backend.volumes();
        let platform = backend.watch(Arc::new(platform_changed));
        let mut w = lock(&WATCHING);
        if let Some(watching) = w.as_mut() {
            watching.last = last;
            watching.platform = platform;
        }
    }
    StorageVolumesListener(id)
}

// ---- The handle ----

/// The device's storage volumes ([`LocalStorageManager`]'s; Android's `StorageManager`).
#[derive(Clone, Default)]
pub struct StorageManager {
    backend: Option<Arc<dyn PlatformStorageVolumes>>,
}

impl PartialEq for StorageManager {
    fn eq(&self, other: &Self) -> bool {
        match (&self.backend, &other.backend) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

impl fmt::Debug for StorageManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StorageManager").field("available", &self.is_available()).finish()
    }
}

impl StorageManager {
    /// These volumes read from `backend` (a test's), not the platform's.
    pub fn with_backend(backend: Arc<dyn PlatformStorageVolumes>) -> StorageManager {
        StorageManager { backend: Some(backend) }
    }

    fn backend(&self) -> Option<Arc<dyn PlatformStorageVolumes>> {
        self.backend.clone().or_else(storage_volumes_backend)
    }

    /// Whether the platform has volumes to tell (not the web's).
    pub fn is_available(&self) -> bool {
        self.backend().is_some()
    }

    /// The volumes now, the primary first (Android's `getStorageVolumes()`): their sizes read as they are now.
    pub fn storage_volumes(&self) -> Vec<StorageVolume> {
        self.backend().map(|b| b.volumes()).unwrap_or_default()
    }

    /// The primary volume (Android's `getPrimaryStorageVolume()`).
    pub fn primary_storage_volume(&self) -> Option<StorageVolume> {
        let volumes = self.storage_volumes();
        volumes.iter().find(|v| v.is_primary).or(volumes.first()).cloned()
    }

    /// (stage 21) Whether the platform can do `action` to its volumes (Linux: all four, through UDisks2; Windows:
    /// unmount and eject; macOS: all but unlock; Android and the web: none, the system mounts).
    pub fn supports(&self, action: StorageVolumeAction) -> bool {
        self.backend().is_some_and(|b| b.supports(action))
    }

    /// (stage 21) `volume` mounted (its [`can`](StorageVolume::can) `Mount`), the system asking the user to
    /// authenticate where its policy wants it: where its files are now.
    pub async fn mount(&self, volume: &StorageVolume) -> Result<String, StorageVolumeError> {
        let v = volume.clone();
        self.act(move |b| b.mount(&v)).await
    }

    /// (stage 21) `volume` unmounted, its drive left in; [`StorageVolumeError::Busy`] with the processes using it
    /// where it is in use.
    pub async fn unmount(&self, volume: &StorageVolume) -> Result<(), StorageVolumeError> {
        let v = volume.clone();
        self.act(move |b| b.unmount(&v)).await
    }

    /// (stage 21) `volume`'s drive made safe to take out ("safely remove"): every volume on it unmounted (and
    /// locked), then its medium ejected (a disc, a card) or the drive powered off (a USB drive).
    pub async fn eject(&self, volume: &StorageVolume) -> Result<(), StorageVolumeError> {
        let v = volume.clone();
        self.act(move |b| b.eject(&v)).await
    }

    /// (stage 21) A [`Locked`](StorageVolumeState::Locked) volume opened with the `passphrase` the app asked the
    /// user for: the volume it opens, unmounted ([`mount`](StorageManager::mount) it next).
    pub async fn unlock(&self, volume: &StorageVolume, passphrase: &str) -> Result<StorageVolume, StorageVolumeError> {
        let (v, p) = (volume.clone(), passphrase.to_string());
        self.act(move |b| b.unlock(&v, &p)).await
    }

    /// `work` done on a thread of its own (it may wait for the user's authentication as long as they take: not on
    /// the background's few workers), what it gives awaited.
    fn act<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn PlatformStorageVolumes) -> Result<T, StorageVolumeError> + Send + 'static,
    ) -> Acted<T> {
        let shared = Arc::new(Mutex::new(ActedState { result: None, waker: None }));
        let Some(backend) = self.backend() else {
            lock(&shared).result = Some(Err(StorageVolumeError::NotSupported("no storage volumes here".into())));
            return Acted(shared);
        };
        let done = ActedDone(shared.clone());
        let spawned = std::thread::Builder::new().name("kompoz-volume".into()).spawn(move || {
            let result = work(&*backend);
            done.give(result);
        });
        if let Err(e) = spawned {
            lock(&shared).result = Some(Err(StorageVolumeError::Failed(format!("no thread for it: {e}"))));
        }
        Acted(shared)
    }

    /// The volume that holds `path` (Android's `getStorageVolume(File)`): the one whose directory is the longest that
    /// contains it.
    pub fn storage_volume_of(&self, path: &str) -> Option<StorageVolume> {
        let inside = |dir: &str| {
            let dir = dir.trim_end_matches(['/', '\\']);
            dir.is_empty() || path == dir || path.starts_with(dir) && path[dir.len()..].starts_with(['/', '\\'])
        };
        self.storage_volumes()
            .into_iter()
            .filter(|v| v.directory.as_deref().is_some_and(inside))
            .max_by_key(|v| v.directory.as_ref().map_or(0, String::len))
    }
}

struct ActedState<T> {
    result: Option<Result<T, StorageVolumeError>>,
    waker: Option<Waker>,
}

/// An action's result, awaited.
struct Acted<T>(Arc<Mutex<ActedState<T>>>);

impl<T> Future for Acted<T> {
    type Output = Result<T, StorageVolumeError>;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut state = lock(&self.0);
        match state.result.take() {
            Some(r) => Poll::Ready(r),
            None => {
                state.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// The action's thread's end of it: what it gives, or (dropped without it: its work panicked) a failure; the
/// awaiting coroutine woken either way.
struct ActedDone<T>(Arc<Mutex<ActedState<T>>>);

impl<T> ActedDone<T> {
    fn give(self, result: Result<T, StorageVolumeError>) {
        lock(&self.0).result = Some(result);
    }
}

impl<T> Drop for ActedDone<T> {
    fn drop(&mut self) {
        let waker = {
            let mut state = lock(&self.0);
            if state.result.is_none() {
                state.result = Some(Err(StorageVolumeError::Failed("the platform's action panicked".into())));
            }
            state.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }
}

/// The device's storage volumes.
pub static LocalStorageManager: KompozitionLocal<StorageManager> =
    KompozitionLocal::new_static(StorageManager::default);

/// What carries a listener's changes to the UI thread, and the listener (dropped as the composable leaves).
struct ComposedListener {
    listener: RefCell<Option<StorageVolumesListener>>,
}

impl RememberObserver for ComposedListener {
    fn on_forgotten(&self) {
        self.listener.borrow_mut().take();
    }
    fn on_abandoned(&self) {
        self.on_forgotten();
    }
}

/// `on_change` given each change on the UI thread while the caller is composed.
#[kompozable]
fn remember_listener(on_change: Rc<dyn Fn(Vec<StorageVolumeChange>)>) {
    let current: Rc<RefCell<Rc<dyn Fn(Vec<StorageVolumeChange>)>>> =
        remember(|| Rc::new(RefCell::new(Rc::new(|_| {}) as Rc<dyn Fn(Vec<StorageVolumeChange>)>)));
    let c = current.clone();
    SideEffect(move || *c.borrow_mut() = on_change.clone());
    let channel = remember(kompoz_coroutines::Channel::<Vec<StorageVolumeChange>>::unlimited);
    let to = channel.clone();
    remember_observer(move || {
        let listener = listen_storage_volumes(move |changes| {
            let _ = to.try_send(changes.to_vec());
        });
        ComposedListener { listener: RefCell::new(Some(listener)) }
    });
    kompoz_coroutines::LaunchedEffect((), async move {
        while let Some(changes) = channel.receive().await {
            let f = current.borrow().clone();
            f(changes);
        }
    });
}

/// The volumes as a state, read again as they are mounted and unmounted (and their sizes with them), while the caller
/// is composed.
#[kompozable]
pub fn remember_storage_volumes() -> State<Vec<StorageVolume>> {
    let manager = LocalStorageManager.current();
    let m = manager.clone();
    let volumes: MutableState<Vec<StorageVolume>> = remember(move || mutable_state_of(m.storage_volumes()));
    let v = volumes.clone();
    remember_listener(Rc::new(move |_| v.set(manager.storage_volumes())));
    volumes.into()
}

/// The volumes' changes as they come (a drive mounted, unmounted: what Sergi's "mount notifications" tell), given to
/// `on_change` on the UI thread while this is composed.
#[kompozable]
pub fn StorageVolumeChangeHandler(on_change: impl Fn(StorageVolumeChange) + 'static) {
    let f = Rc::new(on_change);
    remember_listener(Rc::new(move |changes: Vec<StorageVolumeChange>| {
        for c in changes {
            f(c);
        }
    }));
}

// ---- A test's volumes ----

/// Volumes a test sets ([`set`](FakeStorageVolumes::set)), each change told to the watch; their actions done as a
/// platform would (stage 21: a volume that [`can`](StorageVolume::can) it mounted at its directory, else
/// `/media/<id>`; unmounted; ejected, gone; unlocked with the [passphrase](FakeStorageVolumes::set_passphrase)), or
/// failing as the test says ([`fail_next`](FakeStorageVolumes::fail_next)).
#[derive(Default)]
pub struct FakeStorageVolumes {
    volumes: Mutex<Vec<StorageVolume>>,
    watchers: Arc<Mutex<Vec<(u64, VolumesChanged)>>>,
    passphrase: Mutex<String>,
    failure: Mutex<Option<StorageVolumeError>>,
    done: Mutex<Vec<(StorageVolumeAction, String)>>,
}

struct FakeWatch(u64, Arc<Mutex<Vec<(u64, VolumesChanged)>>>);

impl VolumeWatch for FakeWatch {}

impl Drop for FakeWatch {
    fn drop(&mut self) {
        lock(&self.1).retain(|(id, _)| *id != self.0);
    }
}

impl FakeStorageVolumes {
    pub fn new(volumes: Vec<StorageVolume>) -> FakeStorageVolumes {
        FakeStorageVolumes { volumes: Mutex::new(volumes), ..FakeStorageVolumes::default() }
    }

    /// The volumes now: the watch told.
    pub fn set(&self, volumes: Vec<StorageVolume>) {
        *lock(&self.volumes) = volumes;
        let watchers: Vec<VolumesChanged> = lock(&self.watchers).iter().map(|(_, w)| w.clone()).collect();
        for w in watchers {
            w();
        }
    }

    /// How many watches are on.
    pub fn watching(&self) -> usize {
        lock(&self.watchers).len()
    }

    /// (stage 21) What opens its locked volumes.
    pub fn set_passphrase(&self, passphrase: &str) {
        *lock(&self.passphrase) = passphrase.to_string();
    }

    /// (stage 21) The next action fails with `error` (what a test of a busy drive, a dismissed prompt sets).
    pub fn fail_next(&self, error: StorageVolumeError) {
        *lock(&self.failure) = Some(error);
    }

    /// (stage 21) The actions done (those that didn't fail), in order, each with its volume's id.
    pub fn actions_done(&self) -> Vec<(StorageVolumeAction, String)> {
        lock(&self.done).clone()
    }

    /// `action` done to the volume `id` by `change` (its result, or the failure set).
    fn act<T>(
        &self,
        action: StorageVolumeAction,
        id: &str,
        change: impl FnOnce(&mut Vec<StorageVolume>, usize) -> Result<T, StorageVolumeError>,
    ) -> Result<T, StorageVolumeError> {
        if let Some(e) = lock(&self.failure).take() {
            return Err(e);
        }
        let mut volumes = lock(&self.volumes).clone();
        let i = volumes.iter().position(|v| v.id == id).ok_or(StorageVolumeError::NotFound)?;
        let result = change(&mut volumes, i)?;
        lock(&self.done).push((action, id.to_string()));
        self.set(volumes);
        Ok(result)
    }
}

impl PlatformStorageVolumes for FakeStorageVolumes {
    fn volumes(&self) -> Vec<StorageVolume> {
        lock(&self.volumes).clone()
    }

    fn watch(&self, changed: VolumesChanged) -> Option<Box<dyn VolumeWatch>> {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        lock(&self.watchers).push((id, changed));
        Some(Box::new(FakeWatch(id, self.watchers.clone())))
    }

    fn supports(&self, _: StorageVolumeAction) -> bool {
        true
    }

    fn mount(&self, volume: &StorageVolume) -> Result<String, StorageVolumeError> {
        use StorageVolumeAction::*;
        self.act(Mount, &volume.id, |volumes, i| {
            let v = &mut volumes[i];
            match v.state {
                StorageVolumeState::Locked => return Err(StorageVolumeError::Locked),
                s if s.is_mounted() => return Ok(v.directory.clone().unwrap_or_default()),
                _ if !v.can(Mount) => return Err(StorageVolumeError::NotSupported("it can't be mounted".into())),
                _ => {}
            }
            let directory = v.directory.clone().unwrap_or_else(|| format!("/media/{}", v.id));
            v.directory = Some(directory.clone());
            v.state = StorageVolumeState::Mounted;
            v.actions.retain(|a| *a != Mount);
            v.actions.insert(0, Unmount);
            Ok(directory)
        })
    }

    fn unmount(&self, volume: &StorageVolume) -> Result<(), StorageVolumeError> {
        use StorageVolumeAction::*;
        self.act(Unmount, &volume.id, |volumes, i| {
            let v = &mut volumes[i];
            if !v.is_mounted() {
                return Ok(());
            }
            if !v.can(Unmount) {
                return Err(StorageVolumeError::NotSupported("it can't be unmounted".into()));
            }
            v.state = StorageVolumeState::Unmounted;
            v.directory = None;
            v.actions.retain(|a| *a != Unmount);
            v.actions.insert(0, Mount);
            Ok(())
        })
    }

    fn eject(&self, volume: &StorageVolume) -> Result<(), StorageVolumeError> {
        self.act(StorageVolumeAction::Eject, &volume.id, |volumes, i| {
            if !volumes[i].can(StorageVolumeAction::Eject) {
                return Err(StorageVolumeError::NotSupported("its drive can't be ejected".into()));
            }
            volumes.remove(i);
            Ok(())
        })
    }

    fn unlock(&self, volume: &StorageVolume, passphrase: &str) -> Result<StorageVolume, StorageVolumeError> {
        use StorageVolumeAction::*;
        let right = *lock(&self.passphrase) == passphrase;
        self.act(Unlock, &volume.id, |volumes, i| {
            let v = &mut volumes[i];
            if v.state != StorageVolumeState::Locked {
                return Ok(v.clone());
            }
            if !right {
                return Err(StorageVolumeError::WrongPassphrase);
            }
            v.state = StorageVolumeState::Unmounted;
            v.actions.retain(|a| *a != Unlock);
            v.actions.insert(0, Mount);
            Ok(v.clone())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(id: &str, state: StorageVolumeState) -> StorageVolume {
        StorageVolume {
            id: id.into(),
            description: id.into(),
            directory: Some(format!("/media/{id}")),
            state,
            ..Default::default()
        }
    }

    #[test]
    fn changes_are_told_by_id() {
        use StorageVolumeState::*;
        let a = volume("a", Mounted);
        let b = volume("b", Mounted);
        assert!(volume_changes(std::slice::from_ref(&a), std::slice::from_ref(&a)).is_empty());
        let c = volume_changes(std::slice::from_ref(&a), &[a.clone(), b.clone()]);
        assert_eq!(c, vec![StorageVolumeChange::Mounted(b.clone())]);
        let c = volume_changes(&[a.clone(), b.clone()], std::slice::from_ref(&a));
        assert!(matches!(&c[..], [StorageVolumeChange::Unmounted(v)] if v.id == "b" && v.state == Removed));
        let c = volume_changes(std::slice::from_ref(&a), &[volume("a", Unmounted)]);
        assert!(matches!(&c[..], [StorageVolumeChange::Unmounted(v)] if v.state == Unmounted));
        let c = volume_changes(&[volume("a", Unmounted)], std::slice::from_ref(&a));
        assert!(c[0].is_mounted());
        let c = volume_changes(std::slice::from_ref(&a), &[volume("a", MountedReadOnly)]);
        assert!(matches!(&c[..], [StorageVolumeChange::Changed(_)]));
        // (sizes aren't changes)
        let mut fuller = a.clone();
        fuller.free_bytes = 5;
        assert!(volume_changes(&[a], &[fuller]).is_empty());
    }

    #[test]
    fn sizes_are_written_as_file_managers_do() {
        assert_eq!(size_text(999), "999 bytes");
        assert_eq!(size_text(1_500_000), "1.5 MB");
        assert_eq!(size_text(16_000_000_000), "16.0 GB");
        assert_eq!(size_text(2_000_000_000_000_000), "2.0 PB");
    }

    #[test]
    fn the_volume_of_a_path_is_the_deepest() {
        let mut root = volume("root", StorageVolumeState::Mounted);
        root.directory = Some("/".into());
        root.is_primary = true;
        let usb = volume("usb", StorageVolumeState::Mounted);
        let m = StorageManager::with_backend(Arc::new(FakeStorageVolumes::new(vec![root, usb])));
        assert_eq!(m.storage_volume_of("/media/usb/a.txt").map(|v| v.id), Some("usb".into()));
        assert_eq!(m.storage_volume_of("/media/usbx").map(|v| v.id), Some("root".into()));
        assert_eq!(m.primary_storage_volume().map(|v| v.id), Some("root".into()));
    }

    /// `f` run to its end on this thread (what waits on the action's thread wakes it).
    fn block_on<T>(f: impl Future<Output = T>) -> T {
        struct Unpark(std::thread::Thread);
        impl std::task::Wake for Unpark {
            fn wake(self: Arc<Self>) {
                self.0.unpark();
            }
        }
        let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        let mut f = std::pin::pin!(f);
        loop {
            if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
            std::thread::park_timeout(std::time::Duration::from_millis(100));
        }
    }

    #[test]
    fn volumes_are_mounted_unmounted_unlocked_and_ejected() {
        use StorageVolumeAction::*;
        let stick = StorageVolume {
            directory: None,
            actions: vec![Mount, Eject],
            ..volume("stick", StorageVolumeState::Unmounted)
        };
        let vault = StorageVolume {
            directory: None,
            actions: vec![Unlock, Eject],
            ..volume("vault", StorageVolumeState::Locked)
        };
        let fake = Arc::new(FakeStorageVolumes::new(vec![stick.clone(), vault.clone()]));
        fake.set_passphrase("açıl");
        let m = StorageManager::with_backend(fake.clone());
        assert!(m.supports(Mount));
        assert_eq!(block_on(m.mount(&stick)).as_deref(), Ok("/media/stick"));
        let now = &m.storage_volumes()[0];
        assert_eq!((now.state, now.can(Unmount), now.can(Mount)), (StorageVolumeState::Mounted, true, false));
        fake.fail_next(StorageVolumeError::Busy(vec![StorageVolumeProcess {
            pid: 7,
            name: "player".into(),
            command_line: "player song.ogg".into(),
        }]));
        let busy = block_on(m.unmount(&stick)).unwrap_err();
        assert_eq!(busy.to_string(), "the volume is in use by player (7)");
        assert_eq!(block_on(m.unmount(&stick)), Ok(()));
        assert_eq!(m.storage_volumes()[0].state, StorageVolumeState::Unmounted);
        assert_eq!(block_on(m.mount(&vault)), Err(StorageVolumeError::Locked));
        assert_eq!(block_on(m.unlock(&vault, "yanlış")), Err(StorageVolumeError::WrongPassphrase));
        let open = block_on(m.unlock(&vault, "açıl")).unwrap();
        assert_eq!((open.state, open.actions.clone()), (StorageVolumeState::Unmounted, vec![Mount, Eject]));
        assert_eq!(block_on(m.eject(&stick)), Ok(()));
        assert_eq!(block_on(m.eject(&stick)), Err(StorageVolumeError::NotFound));
        let done: Vec<(StorageVolumeAction, &str)> =
            fake.actions_done().iter().map(|(a, id)| (*a, if id == "stick" { "stick" } else { "vault" })).collect();
        assert_eq!(done, [(Mount, "stick"), (Unmount, "stick"), (Unlock, "vault"), (Eject, "stick")]);
        // (no platform's volumes: not supported)
        let none = StorageManager { backend: None };
        if storage_volumes_backend().is_none() {
            assert!(!none.supports(Eject));
            assert!(matches!(block_on(none.eject(&stick)), Err(StorageVolumeError::NotSupported(_))));
        }
    }
}
