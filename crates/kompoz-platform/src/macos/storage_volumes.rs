//! (stage 19) The storage volumes on macOS, and its Full Disk Access as the app's all files access.
//!
//! The volumes: NSFileManager's mounted volumes that the Finder shows (hidden ones skipped), each one's resource values
//! (its name, UUID, whether it is the root file system, internal, removable or ejectable, local, read-only, its
//! format's name, its sizes); the startup volume is the primary one. Changes: NSWorkspace's mount, unmount and rename
//! notifications (on the main thread), told to the watches.
//!
//! Full Disk Access (the privacy setting a file manager needs to see every folder): granted where a file only it lets
//! the app read can be read (the system's privacy database); asked for by opening its pane of the System Settings, the
//! answer read again as the app is resumed (the user comes back to it).

#![allow(unsafe_code)]

use kompoz_ui::permissions::{ManifestPermission, PermissionAnswer, PermissionStatus, PlatformPermissions};
use kompoz_ui::storage_volumes::{
    PlatformStorageVolumes, StorageVolume, StorageVolumeKind, StorageVolumeState, VolumeWatch, VolumesChanged,
};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_app_kit::{
    NSWorkspace, NSWorkspaceDidMountNotification, NSWorkspaceDidRenameVolumeNotification,
    NSWorkspaceDidUnmountNotification,
};
use objc2_foundation::{
    NSArray, NSFileManager, NSNotification, NSNumber, NSObjectProtocol, NSString, NSURL, NSURLResourceKey,
    NSURLVolumeAvailableCapacityForImportantUsageKey, NSURLVolumeAvailableCapacityKey, NSURLVolumeIsEjectableKey,
    NSURLVolumeIsInternalKey, NSURLVolumeIsLocalKey, NSURLVolumeIsReadOnlyKey, NSURLVolumeIsRemovableKey,
    NSURLVolumeIsRootFileSystemKey, NSURLVolumeLocalizedFormatDescriptionKey, NSURLVolumeLocalizedNameKey,
    NSURLVolumeTotalCapacityKey, NSURLVolumeUUIDStringKey, NSVolumeEnumerationOptions,
};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// A resource value of `url` (none where it has none).
fn value(url: &NSURL, key: &NSURLResourceKey) -> Option<Retained<AnyObject>> {
    let mut value: Option<Retained<AnyObject>> = None;
    // SAFETY: `value` is written with the key's value (an object or nil).
    unsafe { url.getResourceValue_forKey_error(&mut value, key) }.ok()?;
    value
}

fn flag(url: &NSURL, key: &NSURLResourceKey) -> bool {
    value(url, key).and_then(|v| v.downcast_ref::<NSNumber>().map(|n| n.as_bool())).unwrap_or(false)
}

fn number(url: &NSURL, key: &NSURLResourceKey) -> i64 {
    value(url, key).and_then(|v| v.downcast_ref::<NSNumber>().map(|n| n.as_i64())).unwrap_or(0)
}

fn text(url: &NSURL, key: &NSURLResourceKey) -> Option<String> {
    value(url, key).and_then(|v| v.downcast_ref::<NSString>().map(|s| s.to_string())).filter(|s| !s.is_empty())
}

fn read_volumes() -> Vec<StorageVolume> {
    // SAFETY: the frameworks' statics, valid for the process.
    let keys: Vec<&NSURLResourceKey> = unsafe {
        vec![
            NSURLVolumeLocalizedNameKey,
            NSURLVolumeUUIDStringKey,
            NSURLVolumeIsRootFileSystemKey,
            NSURLVolumeIsInternalKey,
            NSURLVolumeIsRemovableKey,
            NSURLVolumeIsEjectableKey,
            NSURLVolumeIsLocalKey,
            NSURLVolumeIsReadOnlyKey,
            NSURLVolumeLocalizedFormatDescriptionKey,
            NSURLVolumeTotalCapacityKey,
            NSURLVolumeAvailableCapacityKey,
        ]
    };
    let keys = NSArray::from_slice(&keys);
    let manager = NSFileManager::defaultManager();
    let Some(urls) = manager.mountedVolumeURLsIncludingResourceValuesForKeys_options(
        Some(&keys),
        NSVolumeEnumerationOptions::SkipHiddenVolumes,
    ) else {
        return Vec::new();
    };
    let mut volumes: Vec<StorageVolume> = urls
        .iter()
        .map(|url| {
            // SAFETY: (each) the frameworks' statics.
            let (
                name_key,
                uuid_key,
                root_key,
                internal_key,
                removable_key,
                ejectable_key,
                local_key,
                ro_key,
                format_key,
                total_key,
                free_key,
                important_key,
            ) = unsafe {
                (
                    NSURLVolumeLocalizedNameKey,
                    NSURLVolumeUUIDStringKey,
                    NSURLVolumeIsRootFileSystemKey,
                    NSURLVolumeIsInternalKey,
                    NSURLVolumeIsRemovableKey,
                    NSURLVolumeIsEjectableKey,
                    NSURLVolumeIsLocalKey,
                    NSURLVolumeIsReadOnlyKey,
                    NSURLVolumeLocalizedFormatDescriptionKey,
                    NSURLVolumeTotalCapacityKey,
                    NSURLVolumeAvailableCapacityKey,
                    NSURLVolumeAvailableCapacityForImportantUsageKey,
                )
            };
            let path = url.path().map(|p| p.to_string());
            let root = flag(&url, root_key);
            let local = flag(&url, local_key);
            let removable = flag(&url, removable_key) || flag(&url, ejectable_key);
            let internal = flag(&url, internal_key);
            let format = text(&url, format_key).unwrap_or_default();
            let kind = if !local {
                StorageVolumeKind::Network
            } else if format.contains("ISO") || format.contains("UDF") || format.contains("CD") {
                StorageVolumeKind::Optical
            } else if removable && !internal {
                // (a card in the built-in reader is internal and removable)
                StorageVolumeKind::Usb
            } else if removable {
                StorageVolumeKind::SdCard
            } else {
                StorageVolumeKind::Internal
            };
            let uuid = text(&url, uuid_key);
            // (what the system lets the app fill: its purgeable space counted, as the Finder does)
            let important = if root { number(&url, important_key) } else { 0 };
            let free = important.max(number(&url, free_key));
            StorageVolume {
                id: uuid.clone().or_else(|| path.clone()).unwrap_or_default(),
                uuid,
                description: text(&url, name_key).unwrap_or_else(|| path.clone().unwrap_or_default()),
                directory: path,
                is_primary: root,
                is_removable: removable,
                is_emulated: false,
                state: if flag(&url, ro_key) {
                    StorageVolumeState::MountedReadOnly
                } else {
                    StorageVolumeState::Mounted
                },
                kind,
                file_system: format,
                total_bytes: number(&url, total_key),
                free_bytes: free,
            }
        })
        .collect();
    volumes.sort_by(|a, b| (!a.is_primary, &a.directory).cmp(&(!b.is_primary, &b.directory)));
    volumes
}

static WATCHES: Mutex<Vec<(u64, VolumesChanged)>> = Mutex::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(1);
/// The workspace's observers (main thread's; kept for the process's life once made).
static OBSERVING: std::sync::Once = std::sync::Once::new();

fn changed() {
    let watches: Vec<VolumesChanged> =
        WATCHES.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(_, w)| w.clone()).collect();
    for w in watches {
        w();
    }
}

/// NSWorkspace's mount, unmount and rename notifications heard (once, for the process's life).
fn observe() {
    OBSERVING.call_once(|| {
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        let block = block2::RcBlock::new(|_: NonNull<NSNotification>| changed());
        // SAFETY: the frameworks' notification names (statics); the block lives as long as the center keeps it; the
        // observers are kept for the process's life (leaked on purpose: never removed).
        for name in unsafe {
            [NSWorkspaceDidMountNotification, NSWorkspaceDidUnmountNotification, NSWorkspaceDidRenameVolumeNotification]
        } {
            // SAFETY: a name of the frameworks', no object or queue (the posting thread: the main one), a block of the
            // right signature the center copies.
            let observer: Retained<ProtocolObject<dyn NSObjectProtocol>> =
                unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) };
            std::mem::forget(observer);
        }
    });
}

struct Watch(u64);

impl VolumeWatch for Watch {}

impl Drop for Watch {
    fn drop(&mut self) {
        WATCHES.lock().unwrap_or_else(|e| e.into_inner()).retain(|(id, _)| *id != self.0);
    }
}

struct MacVolumes;

impl PlatformStorageVolumes for MacVolumes {
    fn volumes(&self) -> Vec<StorageVolume> {
        read_volumes()
    }

    fn watch(&self, changed: VolumesChanged) -> Option<Box<dyn VolumeWatch>> {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        WATCHES.lock().unwrap_or_else(|e| e.into_inner()).push((id, changed));
        observe();
        Some(Box::new(Watch(id)))
    }
}

// ---- Full Disk Access ----

/// The pane of the System Settings where Full Disk Access is given.
const FULL_DISK_ACCESS_PANE: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";

/// Whether the app has Full Disk Access: the system's privacy database, which only it lets an app read, is readable.
fn full_disk_access() -> PermissionStatus {
    let Some(home) = std::env::var_os("HOME") else { return PermissionStatus::Unavailable };
    let database = std::path::Path::new(&home).join("Library/Application Support/com.apple.TCC/TCC.db");
    match std::fs::File::open(database) {
        Ok(_) => PermissionStatus::Granted,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => PermissionStatus::Unavailable,
        Err(_) => PermissionStatus::Denied,
    }
}

/// macOS's all files access (Full Disk Access); the other permissions are a desktop's.
struct MacPermissions;

impl PlatformPermissions for MacPermissions {
    fn handles(&self, permission: &str) -> bool {
        permission == ManifestPermission::MANAGE_EXTERNAL_STORAGE
    }

    fn status(&self, _: &str) -> PermissionStatus {
        full_disk_access()
    }

    fn request(&self, permissions: &[String], answer: PermissionAnswer) {
        let n = permissions.len();
        if full_disk_access().is_granted() || !super::services::open_uri(FULL_DISK_ACCESS_PANE) {
            return answer.give(vec![full_disk_access(); n]);
        }
        kompoz_ui::permissions::when_app_resumes(move || answer.give(vec![full_disk_access(); n]));
    }

    fn open_app_settings(&self, closed: Box<dyn FnOnce() + Send>) -> bool {
        let opened = super::services::open_uri(FULL_DISK_ACCESS_PANE);
        if opened {
            kompoz_ui::permissions::when_app_resumes(closed);
        }
        opened
    }
}

/// The mounted volumes as the process's storage volumes, Full Disk Access as its all files access (set as the platform
/// starts).
pub fn install() {
    kompoz_ui::storage_volumes::set_storage_volumes_backend(Some(Arc::new(MacVolumes)));
    kompoz_ui::permissions::set_permissions_backend(Some(Arc::new(MacPermissions)));
}
