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
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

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
}

impl StorageVolume {
    /// Whether its files can be read now.
    pub fn is_mounted(&self) -> bool {
        self.state.is_mounted()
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

/// Volumes a test sets ([`set`](FakeStorageVolumes::set)), each change told to the watch.
#[derive(Default)]
pub struct FakeStorageVolumes {
    volumes: Mutex<Vec<StorageVolume>>,
    watchers: Arc<Mutex<Vec<(u64, VolumesChanged)>>>,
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
        FakeStorageVolumes { volumes: Mutex::new(volumes), watchers: Arc::default() }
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
}
