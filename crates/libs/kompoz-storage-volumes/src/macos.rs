//! (stage 19) The storage volumes on macOS.
//!
//! The volumes: NSFileManager's mounted volumes that the Finder shows (hidden ones skipped), each one's resource values
//! (its name, UUID, whether it is the root file system, internal, removable or ejectable, local, read-only, its
//! format's name, its sizes); the startup volume is the primary one. Changes: NSWorkspace's mount, unmount and rename
//! notifications (on the main thread), told to the watches.
//!
//! (Full Disk Access, macOS's all files access, is the core's run-time permissions': kompoz-platform's.)
//!
//! (stage 21) The actions. Unmount and eject: NSFileManager's `unmountVolumeAtURL` (the Finder's own; eject with
//! `AllPartitionsAndEjectDisk`), which names the process that keeps a volume busy. The disks that aren't mounted
//! (a volume the user unmounted, a drive's other partitions) are DiskArbitration's (its disks as they appear, read
//! until it is idle), mounted with `DADiskMount`, ejected with `DADiskUnmount` and `DADiskEject` of their whole
//! disk. An encrypted APFS volume isn't unlocked (DiskArbitration has no call for it; the Finder asks itself).
//! What macOS's answers mean is plain Rust (macos_rules.rs, tested on every host).

#![allow(unsafe_code)]

use crate::macos_rules::{self, Disk};
use crate::{
    PlatformStorageVolumes, StorageVolume, StorageVolumeAction, StorageVolumeError, StorageVolumeKind,
    StorageVolumeState, VolumeWatch, VolumesChanged,
};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_app_kit::{
    NSWorkspace, NSWorkspaceDidMountNotification, NSWorkspaceDidRenameVolumeNotification,
    NSWorkspaceDidUnmountNotification,
};
use objc2_foundation::{
    NSArray, NSError, NSFileManager, NSFileManagerUnmountDissentingProcessIdentifierErrorKey,
    NSFileManagerUnmountOptions, NSNotification, NSNumber, NSObjectProtocol, NSString, NSURL, NSURLResourceKey,
    NSURLVolumeAvailableCapacityForImportantUsageKey, NSURLVolumeAvailableCapacityKey, NSURLVolumeIsEjectableKey,
    NSURLVolumeIsInternalKey, NSURLVolumeIsLocalKey, NSURLVolumeIsReadOnlyKey, NSURLVolumeIsRemovableKey,
    NSURLVolumeIsRootFileSystemKey, NSURLVolumeLocalizedFormatDescriptionKey, NSURLVolumeLocalizedNameKey,
    NSURLVolumeTotalCapacityKey, NSURLVolumeUUIDStringKey, NSVolumeEnumerationOptions,
};
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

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
                actions: macos_rules::actions_of(root, local, removable, internal),
            }
        })
        .collect();
    volumes.sort_by(|a, b| (!a.is_primary, &a.directory).cmp(&(!b.is_primary, &b.directory)));
    // (the disks that aren't mounted, after them)
    let mut offered: Vec<StorageVolume> = disks().iter().filter(|d| macos_rules::offered(d)).map(volume_of).collect();
    offered.retain(|o| !volumes.iter().any(|v| v.id == o.id));
    offered.sort_by(|a, b| a.description.cmp(&b.description));
    volumes.extend(offered);
    volumes
}

// ---- (stage 21) DiskArbitration ----

/// DiskArbitration's, CoreFoundation's and libSystem's C functions (no bindings of them in the offline crates).
mod ffi {
    use std::ffi::{c_char, c_void};

    /// A CoreFoundation object (a session, a disk, a dissenter, a dictionary, a string, a URL, a number).
    pub type Ref = *const c_void;
    pub type Done = extern "C" fn(disk: Ref, dissenter: Ref, context: *mut c_void);
    pub type Appeared = extern "C" fn(disk: Ref, context: *mut c_void);
    pub type Idle = extern "C" fn(context: *mut c_void);
    pub type Work = extern "C" fn(context: *mut c_void);

    #[link(name = "DiskArbitration", kind = "framework")]
    unsafe extern "C" {
        pub fn DASessionCreate(allocator: Ref) -> Ref;
        pub fn DASessionSetDispatchQueue(session: Ref, queue: *mut c_void);
        pub fn DADiskCreateFromBSDName(allocator: Ref, session: Ref, name: *const c_char) -> Ref;
        pub fn DADiskCopyDescription(disk: Ref) -> Ref;
        pub fn DADiskCopyWholeDisk(disk: Ref) -> Ref;
        pub fn DADiskGetBSDName(disk: Ref) -> *const c_char;
        pub fn DADiskMount(disk: Ref, path: Ref, options: u32, callback: Option<Done>, context: *mut c_void);
        pub fn DADiskUnmount(disk: Ref, options: u32, callback: Option<Done>, context: *mut c_void);
        pub fn DADiskEject(disk: Ref, options: u32, callback: Option<Done>, context: *mut c_void);
        pub fn DADissenterGetStatus(dissenter: Ref) -> i32;
        pub fn DADissenterGetStatusString(dissenter: Ref) -> Ref;
        pub fn DARegisterDiskAppearedCallback(session: Ref, matching: Ref, callback: Appeared, context: *mut c_void);
        pub fn DARegisterIdleCallback(session: Ref, callback: Idle, context: *mut c_void);
        pub static kDADiskDescriptionVolumePathKey: Ref;
        pub static kDADiskDescriptionVolumeNameKey: Ref;
        pub static kDADiskDescriptionVolumeKindKey: Ref;
        pub static kDADiskDescriptionVolumeMountableKey: Ref;
        pub static kDADiskDescriptionVolumeNetworkKey: Ref;
        pub static kDADiskDescriptionVolumeUUIDKey: Ref;
        pub static kDADiskDescriptionMediaRemovableKey: Ref;
        pub static kDADiskDescriptionMediaEjectableKey: Ref;
        pub static kDADiskDescriptionMediaSizeKey: Ref;
        pub static kDADiskDescriptionDeviceInternalKey: Ref;
        pub static kDADiskDescriptionDeviceProtocolKey: Ref;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        pub fn CFRelease(object: Ref);
        pub fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
        pub fn CFStringGetCString(string: Ref, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
        pub fn CFBooleanGetValue(boolean: Ref) -> u8;
        pub fn CFNumberGetValue(number: Ref, kind: isize, value: *mut c_void) -> u8;
        pub fn CFURLGetFileSystemRepresentation(url: Ref, resolve: u8, buffer: *mut u8, size: isize) -> u8;
        pub fn CFUUIDCreateString(allocator: Ref, uuid: Ref) -> Ref;
    }

    unsafe extern "C" {
        pub fn dispatch_queue_create(label: *const c_char, attributes: *const c_void) -> *mut c_void;
        pub fn dispatch_sync_f(queue: *mut c_void, context: *mut c_void, work: Work);
        pub fn dispatch_release(object: *mut c_void);
        pub fn proc_name(pid: i32, buffer: *mut c_void, size: u32) -> i32;
    }

    /// `kCFStringEncodingUTF8`, `kCFNumberSInt64Type`.
    pub(crate) const UTF8: u32 = 0x0800_0100;
    pub(crate) const SINT64: isize = 4;
    /// `kDADiskUnmountOptionWhole`.
    pub(crate) const UNMOUNT_WHOLE: u32 = 0x1;
}

/// How long an action is waited for (the user may be asked meanwhile), and the disks' listing.
const ACTION_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const LIST_TIMEOUT: Duration = Duration::from_secs(5);

/// A session with DiskArbitration, its callbacks on a queue of its own; dropped, unscheduled (what runs on its queue
/// finished first) and released.
struct Session {
    session: ffi::Ref,
    queue: *mut c_void,
}

extern "C" fn nothing(_: *mut c_void) {}

impl Session {
    fn new() -> Option<Session> {
        // SAFETY: the default allocator; a session, released by drop.
        let session = unsafe { ffi::DASessionCreate(ptr::null()) };
        if session.is_null() {
            return None;
        }
        // SAFETY: a serial queue (no attributes), released by drop; the session scheduled on it.
        let queue = unsafe { ffi::dispatch_queue_create(c"dev.kompozr.storage-volumes".as_ptr(), ptr::null()) };
        // SAFETY: both made above.
        unsafe { ffi::DASessionSetDispatchQueue(session, queue) };
        Some(Session { session, queue })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: unscheduled; what its queue was running waited for (an empty work after it); both released once.
        unsafe {
            ffi::DASessionSetDispatchQueue(self.session, ptr::null_mut());
            ffi::dispatch_sync_f(self.queue, ptr::null_mut(), nothing);
            ffi::CFRelease(self.session);
            ffi::dispatch_release(self.queue);
        }
    }
}

/// A CoreFoundation object this owns (a Create or Copy function's), released as it is dropped.
struct Owned(ffi::Ref);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: owned (created or copied), released once.
            unsafe { ffi::CFRelease(self.0) };
        }
    }
}

/// A CFString's text.
fn cf_string(s: ffi::Ref) -> Option<String> {
    if s.is_null() {
        return None;
    }
    let mut buffer = [0 as c_char; 1024];
    // SAFETY: a string, a buffer of its size.
    let ok = unsafe { ffi::CFStringGetCString(s, buffer.as_mut_ptr(), buffer.len() as isize, ffi::UTF8) } != 0;
    // SAFETY: 0-terminated by CFStringGetCString.
    ok.then(|| unsafe { CStr::from_ptr(buffer.as_ptr()) }.to_string_lossy().into_owned())
}

/// A description's value of `key` (none: it has none).
fn get(description: ffi::Ref, key: ffi::Ref) -> ffi::Ref {
    // SAFETY: a dictionary and one of DiskArbitration's keys; the value is the dictionary's (not retained).
    unsafe { ffi::CFDictionaryGetValue(description, key) }
}

fn cf_bool(b: ffi::Ref) -> bool {
    // SAFETY: a CFBoolean (DiskArbitration's flags are).
    !b.is_null() && unsafe { ffi::CFBooleanGetValue(b) } != 0
}

/// What DiskArbitration says of a disk.
fn describe(disk: ffi::Ref) -> Option<Disk> {
    // SAFETY: a disk; its BSD name is the disk's (valid while it is).
    let bsd = unsafe { ffi::DADiskGetBSDName(disk) };
    // SAFETY: copied, released by Owned.
    let d = Owned(unsafe { ffi::DADiskCopyDescription(disk) });
    if d.0.is_null() {
        return None;
    }
    // SAFETY: the keys are the framework's statics.
    let k = unsafe {
        [
            ffi::kDADiskDescriptionVolumePathKey,
            ffi::kDADiskDescriptionVolumeNameKey,
            ffi::kDADiskDescriptionVolumeKindKey,
            ffi::kDADiskDescriptionVolumeMountableKey,
            ffi::kDADiskDescriptionVolumeNetworkKey,
            ffi::kDADiskDescriptionVolumeUUIDKey,
            ffi::kDADiskDescriptionMediaRemovableKey,
            ffi::kDADiskDescriptionMediaEjectableKey,
            ffi::kDADiskDescriptionMediaSizeKey,
            ffi::kDADiskDescriptionDeviceInternalKey,
            ffi::kDADiskDescriptionDeviceProtocolKey,
        ]
    };
    let path = get(d.0, k[0]);
    let path = (!path.is_null()).then(|| {
        let mut buffer = [0u8; 1024];
        // SAFETY: a URL, a buffer of its size.
        let ok =
            unsafe { ffi::CFURLGetFileSystemRepresentation(path, 1, buffer.as_mut_ptr(), buffer.len() as isize) } != 0;
        // SAFETY: 0-terminated where it was written.
        ok.then(|| unsafe { CStr::from_ptr(buffer.as_ptr() as *const c_char) }.to_string_lossy().into_owned())
    });
    let uuid = get(d.0, k[5]);
    let uuid = (!uuid.is_null()).then(|| {
        // SAFETY: a CFUUID; its string created, released by Owned.
        let s = Owned(unsafe { ffi::CFUUIDCreateString(ptr::null(), uuid) });
        cf_string(s.0)
    });
    let mut size = 0i64;
    let number = get(d.0, k[8]);
    if !number.is_null() {
        // SAFETY: a CFNumber read as a 64-bit integer into `size`.
        unsafe { ffi::CFNumberGetValue(number, ffi::SINT64, &mut size as *mut i64 as *mut c_void) };
    }
    Some(Disk {
        // SAFETY: the disk's 0-terminated name (or none).
        bsd_name: if bsd.is_null() { String::new() } else { unsafe { CStr::from_ptr(bsd) }.to_string_lossy().into() },
        path: path.flatten(),
        name: cf_string(get(d.0, k[1])).unwrap_or_default(),
        kind: cf_string(get(d.0, k[2])).unwrap_or_default(),
        uuid: uuid.flatten(),
        mountable: cf_bool(get(d.0, k[3])),
        network: cf_bool(get(d.0, k[4])),
        removable: cf_bool(get(d.0, k[6])),
        ejectable: cf_bool(get(d.0, k[7])),
        internal: cf_bool(get(d.0, k[9])),
        protocol: cf_string(get(d.0, k[10])).unwrap_or_default(),
        size: size.max(0) as u64,
    })
}

/// The disks DiskArbitration has, as it tells them (until it is idle).
struct Appearing {
    disks: Mutex<Vec<Disk>>,
    idle: Mutex<Option<mpsc::Sender<()>>>,
}

extern "C" fn appeared(disk: ffi::Ref, context: *mut c_void) {
    // SAFETY: the context is the Appearing `disks` keeps alive until the session is dropped.
    let appearing = unsafe { &*(context as *const Appearing) };
    if let Some(d) = describe(disk) {
        appearing.disks.lock().unwrap_or_else(|e| e.into_inner()).push(d);
    }
}

extern "C" fn idle(context: *mut c_void) {
    // SAFETY: as `appeared`'s.
    let appearing = unsafe { &*(context as *const Appearing) };
    if let Some(told) = appearing.idle.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = told.send(());
    }
}

/// Every disk DiskArbitration has now.
fn disks() -> Vec<Disk> {
    let Some(session) = Session::new() else { return Vec::new() };
    let (told, idled) = mpsc::channel();
    let appearing = Box::new(Appearing { disks: Mutex::new(Vec::new()), idle: Mutex::new(Some(told)) });
    let context = &*appearing as *const Appearing as *mut c_void;
    // SAFETY: the session is scheduled; the callbacks have the right signatures; the context outlives the session
    // (dropped before `appearing`, its queue's work finished first).
    unsafe {
        ffi::DARegisterDiskAppearedCallback(session.session, ptr::null(), appeared, context);
        ffi::DARegisterIdleCallback(session.session, idle, context);
    }
    let _ = idled.recv_timeout(LIST_TIMEOUT);
    drop(session);
    appearing.disks.into_inner().unwrap_or_else(|e| e.into_inner())
}

/// The volume of a disk that isn't mounted.
fn volume_of(disk: &Disk) -> StorageVolume {
    let (kind, is_removable) = macos_rules::kind_of(disk);
    let mut actions = vec![StorageVolumeAction::Mount];
    if is_removable {
        actions.push(StorageVolumeAction::Eject);
    }
    StorageVolume {
        id: disk.uuid.clone().unwrap_or_else(|| disk.bsd_name.clone()),
        uuid: disk.uuid.clone(),
        description: if disk.name.is_empty() {
            format!("{} Volume", crate::size_text(disk.size))
        } else {
            disk.name.clone()
        },
        directory: None,
        is_primary: false,
        is_removable,
        is_emulated: false,
        state: StorageVolumeState::Unmounted,
        kind,
        file_system: disk.kind.clone(),
        total_bytes: disk.size.min(i64::MAX as u64) as i64,
        free_bytes: 0,
        actions,
    }
}

/// What a DiskArbitration action's callback gives: done, or its dissenter's status and text.
type Answer = Result<(), (u32, String)>;

extern "C" fn done(_: ffi::Ref, dissenter: ffi::Ref, context: *mut c_void) {
    // SAFETY: the context is the boxed sender `act` gave away, taken back once (each action calls back once).
    let told = unsafe { Box::from_raw(context as *mut mpsc::Sender<Answer>) };
    let answer = if dissenter.is_null() {
        Ok(())
    } else {
        // SAFETY: a dissenter; its string is its own (not retained).
        let (status, text) =
            unsafe { (ffi::DADissenterGetStatus(dissenter), ffi::DADissenterGetStatusString(dissenter)) };
        Err((status as u32, cf_string(text).unwrap_or_default()))
    };
    let _ = told.send(answer);
}

/// `start` (an action given `done` and its context) waited for: what its callback answered.
fn act_answer(start: impl FnOnce(Option<ffi::Done>, *mut c_void)) -> Result<Answer, StorageVolumeError> {
    let (told, answer) = mpsc::channel::<Answer>();
    start(Some(done), Box::into_raw(Box::new(told)) as *mut c_void);
    answer.recv_timeout(ACTION_TIMEOUT).map_err(|_| StorageVolumeError::Failed("DiskArbitration didn't answer".into()))
}

/// `start` waited for, its dissenter told as an error.
fn act(start: impl FnOnce(Option<ffi::Done>, *mut c_void)) -> Result<(), StorageVolumeError> {
    act_answer(start)?.map_err(|(status, text)| macos_rules::dissenter_error(status, &text))
}

/// The disk DiskArbitration has for an unmounted volume (by its UUID, else its BSD name: its id).
fn disk_for(session: &Session, volume: &StorageVolume) -> Result<Owned, StorageVolumeError> {
    let found = disks().into_iter().find(|d| {
        d.uuid.is_some() && (d.uuid == volume.uuid || d.uuid.as_deref() == Some(&volume.id)) || d.bsd_name == volume.id
    });
    let disk = found.ok_or(StorageVolumeError::NotFound)?;
    let name = CString::new(disk.bsd_name).map_err(|_| StorageVolumeError::NotFound)?;
    // SAFETY: the session's disk of that name, released by Owned.
    let d = Owned(unsafe { ffi::DADiskCreateFromBSDName(ptr::null(), session.session, name.as_ptr()) });
    if d.0.is_null() { Err(StorageVolumeError::NotFound) } else { Ok(d) }
}

fn mount(volume: &StorageVolume) -> Result<String, StorageVolumeError> {
    if let Some(dir) = volume.directory.as_ref().filter(|_| volume.is_mounted()) {
        return Ok(dir.clone());
    }
    let session = Session::new().ok_or_else(|| StorageVolumeError::Failed("no DiskArbitration session".into()))?;
    let disk = disk_for(&session, volume)?;
    // SAFETY: the disk, where DiskArbitration chooses (no path), default options; `done` takes its context back.
    act(|callback, context| unsafe { ffi::DADiskMount(disk.0, ptr::null(), 0, callback, context) })?;
    describe(disk.0).and_then(|d| d.path).ok_or(StorageVolumeError::NotFound)
}

/// A mounted volume unmounted by NSFileManager (and its disk ejected, every volume on it unmounted first).
fn unmount_url(directory: &str, eject: bool) -> Result<(), StorageVolumeError> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(directory));
    let (told, answer) = mpsc::channel::<Result<(), StorageVolumeError>>();
    let told = Mutex::new(Some(told));
    let block = block2::RcBlock::new(move |error: *mut NSError| {
        // SAFETY: the error NSFileManager gives (none: done), valid for the block's call.
        let result = match unsafe { error.as_ref() } {
            None => Ok(()),
            Some(error) => Err(unmount_error(error)),
        };
        if let Some(told) = told.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = told.send(result);
        }
    });
    let mut options = NSFileManagerUnmountOptions::WithoutUI;
    if eject {
        options |= NSFileManagerUnmountOptions::AllPartitionsAndEjectDisk;
    }
    // SAFETY: a file URL; the block is sendable (it holds a mutex's sender) and copied by the call.
    unsafe { NSFileManager::defaultManager().unmountVolumeAtURL_options_completionHandler(&url, options, &block) };
    answer.recv_timeout(ACTION_TIMEOUT).unwrap_or_else(|_| Err(StorageVolumeError::Failed("no answer".into())))
}

/// What NSFileManager's error says: the process it names as dissenting (its pid, its name), else its code's.
fn unmount_error(error: &NSError) -> StorageVolumeError {
    let info = error.userInfo();
    // SAFETY: the framework's static key.
    let key = unsafe { NSFileManagerUnmountDissentingProcessIdentifierErrorKey };
    let dissenter = info.objectForKey(key).and_then(|v| v.downcast_ref::<NSNumber>().map(|n| n.as_i32())).map(|pid| {
        let mut name = [0u8; 256];
        // SAFETY: a buffer of its size, the name's length returned.
        let n = unsafe { ffi::proc_name(pid, name.as_mut_ptr() as *mut c_void, name.len() as u32) };
        (pid.max(0) as u32, String::from_utf8_lossy(&name[..n.clamp(0, 256) as usize]).into_owned())
    });
    let (mut domain, mut code) = (error.domain().to_string(), error.code());
    // SAFETY: the framework's static key.
    let underlying = info.objectForKey(unsafe { objc2_foundation::NSUnderlyingErrorKey });
    if let Some(u) = underlying.as_ref().and_then(|u| u.downcast_ref::<NSError>())
        && u.domain().to_string() == macos_rules::POSIX_DOMAIN
    {
        (domain, code) = (macos_rules::POSIX_DOMAIN.to_string(), u.code());
    }
    macos_rules::unmount_error(dissenter, &domain, code, &error.localizedDescription().to_string())
}

/// An unmounted volume's whole disk unmounted (its other volumes) and ejected.
fn eject_disk(volume: &StorageVolume) -> Result<(), StorageVolumeError> {
    let session = Session::new().ok_or_else(|| StorageVolumeError::Failed("no DiskArbitration session".into()))?;
    let disk = disk_for(&session, volume)?;
    // SAFETY: the disk's whole disk, released by Owned.
    let whole = Owned(unsafe { ffi::DADiskCopyWholeDisk(disk.0) });
    if whole.0.is_null() {
        return Err(StorageVolumeError::NotFound);
    }
    // SAFETY: the whole disk, its volumes all unmounted (none mounted: nothing to do); `done` takes its context back.
    match act_answer(|callback, context| unsafe { ffi::DADiskUnmount(whole.0, ffi::UNMOUNT_WHOLE, callback, context) })?
    {
        Ok(()) => {}
        Err((macos_rules::DA_NOT_MOUNTED, _)) => {}
        Err((status, text)) => return Err(macos_rules::dissenter_error(status, &text)),
    }
    // SAFETY: as above, ejected.
    act(|callback, context| unsafe { ffi::DADiskEject(whole.0, 0, callback, context) })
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

    fn supports(&self, action: StorageVolumeAction) -> bool {
        action != StorageVolumeAction::Unlock
    }

    fn mount(&self, volume: &StorageVolume) -> Result<String, StorageVolumeError> {
        mount(volume)
    }

    fn unmount(&self, volume: &StorageVolume) -> Result<(), StorageVolumeError> {
        match &volume.directory {
            Some(dir) if volume.is_mounted() => unmount_url(dir, false),
            _ => Ok(()),
        }
    }

    fn eject(&self, volume: &StorageVolume) -> Result<(), StorageVolumeError> {
        if !volume.can(StorageVolumeAction::Eject) {
            return Err(StorageVolumeError::NotSupported("this volume's disk isn't ejected".into()));
        }
        match &volume.directory {
            Some(dir) if volume.is_mounted() => unmount_url(dir, true),
            _ => eject_disk(volume),
        }
    }
}

/// The mounted volumes as the process's storage volumes (set as the platform starts).
pub fn install() {
    crate::set_storage_volumes_backend(Some(Arc::new(MacVolumes)));
}
