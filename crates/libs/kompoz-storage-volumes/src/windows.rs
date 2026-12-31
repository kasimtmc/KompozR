//! (stage 19) The storage volumes on Windows: the logical drives (`GetLogicalDriveStringsW`), each one's label, serial,
//! file system and flags (`GetVolumeInformationW`), its volume GUID path (`GetVolumeNameForVolumeMountPointW`), its
//! kind (`GetDriveTypeW`; a fixed drive on a USB or SD bus, as `IOCTL_STORAGE_QUERY_PROPERTY` says, is removable), its
//! sizes (`GetDiskFreeSpaceExW`); the system drive is the primary one. Changes come as `WM_DEVICECHANGE` broadcasts to
//! the platform's hidden window (a volume arriving or removed: `DBT_DEVICEARRIVAL`, `DBT_DEVICEREMOVECOMPLETE`), heard
//! through the core's hook on its messages (`kompoz_platform::backend::windows::on_message`) and told to the watches.
//! An empty card reader or disc drive is listed unmounted (its medium is missing).
//!
//! (stage 21) The actions: Windows mounts every volume itself, so there is no mount (nor BitLocker's unlock). A
//! removable drive's volume is unmounted as Explorer's "Eject" does it: locked (`FSCTL_LOCK_VOLUME`: busy if a
//! program has files open on it), dismounted (`FSCTL_DISMOUNT_VOLUME`), its medium let go and ejected
//! (`IOCTL_STORAGE_EJECT_MEDIA`: a stick, a card, a disc's tray; a USB hard disk is mounted again as it is next
//! used). Its drive is ejected as "Safely Remove Hardware" does: the disk's device found (`IOCTL_STORAGE_GET_DEVICE_NUMBER`
//! against the disks' interfaces, SetupAPI), the nearest removable device above it asked to be ejected
//! (`CM_Request_Device_EjectW`), what vetoed it told (a program's open files: busy, the program's name where Windows
//! gives it). A disc's eject is its tray's.
//!
//! What a drive's type means is plain Rust (tested on every host where this module is built); the rest is Win32's.

#![allow(unsafe_code)]

use crate::{StorageVolumeAction, StorageVolumeError, StorageVolumeKind, StorageVolumeProcess};

// GetDriveTypeW's answers.
pub const DRIVE_REMOVABLE: u32 = 2;
pub const DRIVE_FIXED: u32 = 3;
pub const DRIVE_REMOTE: u32 = 4;
pub const DRIVE_CDROM: u32 = 5;
pub const DRIVE_RAMDISK: u32 = 6;

/// `STORAGE_BUS_TYPE`'s USB, SD and MMC.
pub const BUS_USB: u32 = 7;
pub const BUS_SD: u32 = 0x0C;
pub const BUS_MMC: u32 = 0x0D;

/// What a drive is: its kind and whether it can be taken out, from its type and the bus its disk is on (none: not
/// asked).
pub fn kind_of(drive_type: u32, bus: Option<u32>) -> (StorageVolumeKind, bool) {
    match (drive_type, bus) {
        (DRIVE_REMOTE, _) => (StorageVolumeKind::Network, false),
        (DRIVE_CDROM, _) => (StorageVolumeKind::Optical, true),
        (DRIVE_RAMDISK, _) => (StorageVolumeKind::Other, false),
        (_, Some(BUS_SD | BUS_MMC)) => (StorageVolumeKind::SdCard, true),
        (_, Some(BUS_USB)) => (StorageVolumeKind::Usb, true),
        (DRIVE_REMOVABLE, _) => (StorageVolumeKind::Usb, true),
        (DRIVE_FIXED, _) => (StorageVolumeKind::Internal, false),
        _ => (StorageVolumeKind::Other, false),
    }
}

/// (stage 21) What can be done to a drive of `kind`: a removable one's volume unmounted (its medium ejected) and
/// its drive ejected; a disc's tray ejected; nothing to the others (the system's disks, a network drive, a RAM disk).
pub(crate) fn actions_of(
    kind: StorageVolumeKind,
    removable: bool,
    mounted: bool,
    primary: bool,
) -> Vec<StorageVolumeAction> {
    match kind {
        _ if primary => Vec::new(),
        StorageVolumeKind::Optical => vec![StorageVolumeAction::Eject],
        StorageVolumeKind::Usb | StorageVolumeKind::SdCard | StorageVolumeKind::Other if removable && mounted => {
            vec![StorageVolumeAction::Unmount, StorageVolumeAction::Eject]
        }
        StorageVolumeKind::Usb | StorageVolumeKind::SdCard if removable => vec![StorageVolumeAction::Eject],
        _ => Vec::new(),
    }
}

/// `PNP_VETO_TYPE`s.
pub(crate) const VETO_NONE: i32 = 0;
pub(crate) const VETO_PENDING_CLOSE: i32 = 2;
pub(crate) const VETO_WINDOWS_APP: i32 = 3;
pub(crate) const VETO_WINDOWS_SERVICE: i32 = 4;
pub(crate) const VETO_OUTSTANDING_OPEN: i32 = 5;
pub(crate) const VETO_NON_DISABLEABLE: i32 = 10;
pub(crate) const VETO_INSUFFICIENT_RIGHTS: i32 = 12;
pub(crate) const VETO_ALREADY_REMOVED: i32 = 13;

/// (stage 21) What a veto of an eject means (`name` what Windows named with it: a program's, a device's).
pub(crate) fn veto_error(veto: i32, name: &str) -> StorageVolumeError {
    match veto {
        VETO_WINDOWS_APP | VETO_WINDOWS_SERVICE if !name.is_empty() => {
            // (a program's module: its name, no pid told)
            let file = name.rsplit(['\\', '/']).next().unwrap_or(name);
            let process = StorageVolumeProcess { pid: 0, name: file.to_string(), command_line: name.to_string() };
            StorageVolumeError::Busy(vec![process])
        }
        VETO_PENDING_CLOSE | VETO_WINDOWS_APP | VETO_WINDOWS_SERVICE | VETO_OUTSTANDING_OPEN => {
            StorageVolumeError::Busy(Vec::new())
        }
        VETO_INSUFFICIENT_RIGHTS => StorageVolumeError::NotAuthorized(format!("Windows vetoed it ({name})")),
        VETO_NON_DISABLEABLE => StorageVolumeError::NotSupported(format!("{name} can't be removed")),
        VETO_ALREADY_REMOVED => StorageVolumeError::NotFound,
        _ => StorageVolumeError::Failed(format!("Windows vetoed the eject (veto {veto}: {name})")),
    }
}

/// A drive's name as Explorer shows it without its letter: its label, else its kind's.
pub fn description_of(label: &str, kind: StorageVolumeKind) -> String {
    if !label.is_empty() {
        return label.to_string();
    }
    match kind {
        StorageVolumeKind::Internal => "Local Disk",
        StorageVolumeKind::Usb | StorageVolumeKind::SdCard => "Removable Disk",
        StorageVolumeKind::Network => "Network Drive",
        StorageVolumeKind::Optical => "CD Drive",
        StorageVolumeKind::Other => "Drive",
    }
    .to_string()
}

#[cfg(windows)]
pub use win32::install;

#[cfg(windows)]
mod win32 {
    use super::{actions_of, description_of, kind_of, veto_error};
    use crate::{
        PlatformStorageVolumes, StorageVolume, StorageVolumeAction, StorageVolumeError, StorageVolumeState,
        VolumeWatch, VolumesChanged,
    };
    use ::windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_DEVNODE_STATUS_FLAGS, CM_Get_DevNode_Status, CM_Get_Parent, CM_PROB, CM_Request_Device_EjectW, CR_SUCCESS,
        DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, DN_REMOVABLE, PNP_VETO_TYPE, SP_DEVICE_INTERFACE_DATA,
        SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces,
        SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
    };
    use ::windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
    use ::windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDiskFreeSpaceExW, GetDriveTypeW,
        GetLogicalDriveStringsW, GetVolumeInformationW, GetVolumeNameForVolumeMountPointW, OPEN_EXISTING,
    };
    use ::windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode, THREAD_ERROR_MODE};
    use ::windows::Win32::System::IO::DeviceIoControl;
    use ::windows::core::{GUID, PCWSTR};
    use kompoz_platform_sys::windows::sys::{narrow, wide};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};

    /// `FILE_READ_ONLY_VOLUME` of a volume's flags.
    const READ_ONLY_VOLUME: u32 = 0x0008_0000;
    /// `IOCTL_STORAGE_QUERY_PROPERTY`.
    const QUERY_PROPERTY: u32 = 0x002D_1400;

    /// `STORAGE_PROPERTY_QUERY` for `StorageDeviceProperty`, `PropertyStandardQuery`.
    #[repr(C)]
    struct PropertyQuery {
        property_id: u32,
        query_type: u32,
        additional: [u8; 4],
    }

    /// The head of `STORAGE_DEVICE_DESCRIPTOR`, up to its bus type.
    #[repr(C)]
    #[derive(Default)]
    struct DeviceDescriptor {
        version: u32,
        size: u32,
        device_type: u8,
        device_type_modifier: u8,
        removable_media: u8,
        command_queueing: u8,
        vendor_id_offset: u32,
        product_id_offset: u32,
        product_revision_offset: u32,
        serial_number_offset: u32,
        bus_type: u32,
    }

    /// The bus the disk of drive `letter` (`C`) is on (none where the drive can't be opened to ask).
    fn bus_of(letter: char) -> Option<u32> {
        let path = wide(&format!("\\\\.\\{letter}:"));
        // SAFETY: a 0-terminated path; no access asked (a query only), shared every way; the handle closed below.
        let device = unsafe {
            CreateFileW(
                PCWSTR(path.as_ptr()),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        }
        .ok()?;
        let query = PropertyQuery { property_id: 0, query_type: 0, additional: [0; 4] };
        let mut descriptor = DeviceDescriptor::default();
        let mut returned = 0u32;
        // SAFETY: the query and the descriptor are what the control code reads and writes, their sizes given; the
        // handle is open.
        let asked = unsafe {
            DeviceIoControl(
                device,
                QUERY_PROPERTY,
                Some(&query as *const PropertyQuery as *const _),
                size_of::<PropertyQuery>() as u32,
                Some(&mut descriptor as *mut DeviceDescriptor as *mut _),
                size_of::<DeviceDescriptor>() as u32,
                Some(&mut returned),
                None,
            )
        };
        // SAFETY: opened above, closed once.
        let _ = unsafe { CloseHandle(device) };
        let whole = returned as usize >= size_of::<DeviceDescriptor>();
        (asked.is_ok() && whole).then_some(descriptor.bus_type)
    }

    fn drive(root: &str, system: Option<char>) -> StorageVolume {
        let root_w = wide(root);
        let letter = root.chars().next().unwrap_or('?');
        // SAFETY: a 0-terminated path.
        let drive_type = unsafe { GetDriveTypeW(PCWSTR(root_w.as_ptr())) };
        let mut label = [0u16; 261];
        let mut fs = [0u16; 261];
        let (mut serial, mut flags) = (0u32, 0u32);
        // SAFETY: a 0-terminated path, buffers of their given sizes, plain numbers written.
        let info = unsafe {
            GetVolumeInformationW(
                PCWSTR(root_w.as_ptr()),
                Some(&mut label),
                Some(&mut serial),
                None,
                Some(&mut flags),
                Some(&mut fs),
            )
        };
        let mounted = info.is_ok();
        let mut guid = [0u16; 64];
        // SAFETY: a 0-terminated path with its trailing backslash, a buffer of its size.
        let uuid = unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(root_w.as_ptr()), &mut guid) }
            .is_ok()
            .then(|| narrow(&guid));
        let bus = if drive_type == super::DRIVE_FIXED || drive_type == super::DRIVE_REMOVABLE {
            bus_of(letter)
        } else {
            None
        };
        let (kind, removable) = kind_of(drive_type, bus);
        let (mut free, mut total) = (0u64, 0u64);
        if mounted {
            // SAFETY: a 0-terminated path, plain numbers written.
            let _ = unsafe { GetDiskFreeSpaceExW(PCWSTR(root_w.as_ptr()), Some(&mut free), Some(&mut total), None) };
        }
        let state = if !mounted {
            StorageVolumeState::Unmounted
        } else if flags & READ_ONLY_VOLUME != 0 {
            StorageVolumeState::MountedReadOnly
        } else {
            StorageVolumeState::Mounted
        };
        let description = format!("{} ({letter}:)", description_of(&narrow(&label), kind));
        let is_primary = system.is_some_and(|s| s.eq_ignore_ascii_case(&letter));
        StorageVolume {
            id: uuid.clone().unwrap_or_else(|| root.to_string()),
            uuid: uuid.or_else(|| mounted.then(|| format!("{:04X}-{:04X}", serial >> 16, serial & 0xFFFF))),
            description,
            directory: Some(root.to_string()),
            is_primary,
            is_removable: removable,
            is_emulated: false,
            state,
            kind,
            file_system: narrow(&fs),
            total_bytes: total.min(i64::MAX as u64) as i64,
            free_bytes: free.min(i64::MAX as u64) as i64,
            actions: actions_of(kind, removable, mounted, is_primary),
        }
    }

    // ---- (stage 21) The actions ----

    const FSCTL_LOCK_VOLUME: u32 = 0x0009_0018;
    const FSCTL_DISMOUNT_VOLUME: u32 = 0x0009_0020;
    const IOCTL_STORAGE_MEDIA_REMOVAL: u32 = 0x002D_4804;
    const IOCTL_STORAGE_EJECT_MEDIA: u32 = 0x002D_4808;
    const IOCTL_STORAGE_GET_DEVICE_NUMBER: u32 = 0x002D_1080;
    /// The disks' device interfaces.
    const DISKS: GUID = GUID::from_u128(0x53f56307_b6bf_11d0_94f2_00a0c91efb8b);
    /// Win32's errors.
    const ACCESS_DENIED: u32 = 5;
    const SHARING_VIOLATION: u32 = 32;
    const LOCK_VIOLATION: u32 = 33;
    const FILE_NOT_FOUND: u32 = 2;
    const PATH_NOT_FOUND: u32 = 3;
    const NOT_READY: u32 = 21;

    /// An open device, closed as it is dropped.
    struct Device(HANDLE);

    impl Drop for Device {
        fn drop(&mut self) {
            // SAFETY: opened by `open`, closed once.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    /// The Win32 error of a failed call (its HRESULT's code).
    fn win32_error(e: &::windows::core::Error) -> u32 {
        (e.code().0 as u32) & 0xFFFF
    }

    /// The device at `path` (`\\.\E:`, an interface's path) opened, with `access`, shared every way.
    fn open(path: &[u16], access: u32) -> ::windows::core::Result<Device> {
        // SAFETY: a 0-terminated path; the handle is closed by Device's drop.
        let handle = unsafe {
            CreateFileW(
                PCWSTR(path.as_ptr()),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        }?;
        Ok(Device(handle))
    }

    /// `code` sent to `device` with `input`, into `output`: how much it wrote.
    fn control(device: &Device, code: u32, input: &[u8], output: &mut [u8]) -> ::windows::core::Result<u32> {
        let mut returned = 0u32;
        // SAFETY: the buffers are what the control code reads and writes, their sizes given; the handle is open.
        unsafe {
            DeviceIoControl(
                device.0,
                code,
                (!input.is_empty()).then_some(input.as_ptr() as *const _),
                input.len() as u32,
                (!output.is_empty()).then_some(output.as_mut_ptr() as *mut _),
                output.len() as u32,
                Some(&mut returned),
                None,
            )
        }?;
        Ok(returned)
    }

    /// The drive letter of a volume (its directory's).
    fn letter_of(volume: &StorageVolume) -> Result<char, StorageVolumeError> {
        let dir = volume.directory.as_deref().unwrap_or(&volume.id);
        let mut chars = dir.chars();
        match (chars.next(), chars.next()) {
            (Some(l), Some(':')) if l.is_ascii_alphabetic() => Ok(l.to_ascii_uppercase()),
            _ => Err(StorageVolumeError::NotFound),
        }
    }

    fn open_error(e: &::windows::core::Error) -> StorageVolumeError {
        match win32_error(e) {
            ACCESS_DENIED => StorageVolumeError::NotAuthorized(e.message()),
            FILE_NOT_FOUND | PATH_NOT_FOUND | NOT_READY => StorageVolumeError::NotFound,
            _ => StorageVolumeError::Failed(e.message()),
        }
    }

    /// Drive `letter`'s volume locked, dismounted and its medium ejected (a fixed disk's eject fails: it is left
    /// dismounted).
    fn unmount_drive(letter: char) -> Result<(), StorageVolumeError> {
        let device =
            open(&wide(&format!("\\\\.\\{letter}:")), GENERIC_READ.0 | GENERIC_WRITE.0).map_err(|e| open_error(&e))?;
        control(&device, FSCTL_LOCK_VOLUME, &[], &mut []).map_err(|e| match win32_error(&e) {
            ACCESS_DENIED | SHARING_VIOLATION | LOCK_VIOLATION => StorageVolumeError::Busy(Vec::new()),
            _ => StorageVolumeError::Failed(e.message()),
        })?;
        control(&device, FSCTL_DISMOUNT_VOLUME, &[], &mut []).map_err(|e| StorageVolumeError::Failed(e.message()))?;
        // (PREVENT_MEDIA_REMOVAL's false: the medium may go)
        let _ = control(&device, IOCTL_STORAGE_MEDIA_REMOVAL, &[0], &mut []);
        let _ = control(&device, IOCTL_STORAGE_EJECT_MEDIA, &[], &mut []);
        Ok(())
    }

    /// A device's type and number (`STORAGE_DEVICE_NUMBER`'s first two).
    fn device_number(device: &Device) -> Option<(u32, u32)> {
        let mut out = [0u8; 12];
        let n = control(device, IOCTL_STORAGE_GET_DEVICE_NUMBER, &[], &mut out).ok()?;
        let word = |i: usize| u32::from_le_bytes([out[i], out[i + 1], out[i + 2], out[i + 3]]);
        (n >= 8).then(|| (word(0), word(4)))
    }

    /// The device instance of the disk of drive `letter`: the disk interface whose device
    /// number is the volume's.
    fn disk_of(letter: char) -> Option<u32> {
        let class = &DISKS;
        let volume = open(&wide(&format!("\\\\.\\{letter}:")), 0).ok()?;
        let number = device_number(&volume)?;
        // SAFETY: the class's present interfaces; the list is destroyed below.
        let set =
            unsafe { SetupDiGetClassDevsW(Some(class), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) }
                .ok()?;
        let mut found = None;
        for i in 0.. {
            let mut interface =
                SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
            // SAFETY: the list is open, the data's size set.
            if unsafe { SetupDiEnumDeviceInterfaces(set, None, class, i, &mut interface) }.is_err() {
                break;
            }
            let mut required = 0u32;
            // SAFETY: asks the detail's size only.
            let _ = unsafe { SetupDiGetDeviceInterfaceDetailW(set, &interface, None, 0, Some(&mut required), None) };
            if (required as usize) < size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() {
                continue;
            }
            // (u32s: the detail's alignment)
            let mut buffer = vec![0u32; (required as usize).div_ceil(4)];
            let detail = buffer.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            // SAFETY: the buffer holds the detail (at least its head, its size asked above).
            unsafe { (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32 };
            let mut info = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
            // SAFETY: the buffer is `required` bytes, its head's size set; the device's data written to `info`.
            let got = unsafe {
                SetupDiGetDeviceInterfaceDetailW(set, &interface, Some(detail), required, None, Some(&mut info))
            };
            if got.is_err() {
                continue;
            }
            // SAFETY: the detail's path, 0-terminated, inside the buffer.
            let path = unsafe { std::ptr::addr_of!((*detail).DevicePath) } as *const u16;
            let len = (0..).take_while(|&j| {
                // SAFETY: read up to its terminating 0, inside the buffer (SetupAPI wrote it so).
                unsafe { *path.add(j) != 0 }
            });
            let len = len.count();
            // SAFETY: `len` units read above, then the 0.
            let mut path: Vec<u16> = unsafe { std::slice::from_raw_parts(path, len) }.to_vec();
            path.push(0);
            if open(&path, 0).ok().and_then(|d| device_number(&d)) == Some(number) {
                found = Some(info.DevInst);
                break;
            }
        }
        // SAFETY: made above, destroyed once.
        let _ = unsafe { SetupDiDestroyDeviceInfoList(set) };
        found
    }

    /// The nearest device from `device` up that can be removed (a USB stick's, a card reader's).
    fn removable_ancestor(mut device: u32) -> Option<u32> {
        loop {
            let (mut status, mut problem) = (CM_DEVNODE_STATUS_FLAGS(0), CM_PROB(0));
            // SAFETY: plain numbers written.
            let asked = unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, device, 0) };
            if asked == CR_SUCCESS && status.0 & DN_REMOVABLE.0 != 0 {
                return Some(device);
            }
            let mut parent = 0u32;
            // SAFETY: a plain number written.
            if unsafe { CM_Get_Parent(&mut parent, device, 0) } != CR_SUCCESS {
                return None;
            }
            device = parent;
        }
    }

    /// Drive `letter`'s device ejected ("Safely Remove Hardware").
    fn eject_drive(letter: char) -> Result<(), StorageVolumeError> {
        let disk = disk_of(letter).ok_or(StorageVolumeError::NotFound)?;
        let device = removable_ancestor(disk)
            .ok_or_else(|| StorageVolumeError::NotSupported(format!("{letter}: isn't on a removable device")))?;
        let mut veto = PNP_VETO_TYPE(0);
        let mut name = [0u16; 260];
        // SAFETY: the veto's type and a buffer for its name, of their sizes.
        let asked = unsafe { CM_Request_Device_EjectW(device, Some(&mut veto), Some(&mut name), 0) };
        if veto.0 != super::VETO_NONE {
            return Err(veto_error(veto.0, &narrow(&name)));
        }
        if asked != CR_SUCCESS {
            return Err(StorageVolumeError::Failed(format!("CM_Request_Device_EjectW: {}", asked.0)));
        }
        Ok(())
    }

    fn read_volumes() -> Vec<StorageVolume> {
        // (an empty card reader or disc drive asked: no "insert a disk" dialog)
        let mut old = THREAD_ERROR_MODE(0);
        // SAFETY: this thread's error mode, put back below.
        let _ = unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, Some(&mut old)) };
        let mut buffer = vec![0u16; 512];
        // SAFETY: a buffer of its size.
        let n = unsafe { GetLogicalDriveStringsW(Some(&mut buffer)) } as usize;
        if n > buffer.len() {
            buffer = vec![0u16; n + 1];
            // SAFETY: as above, now big enough.
            unsafe { GetLogicalDriveStringsW(Some(&mut buffer)) };
        }
        let system = std::env::var("SystemDrive").ok().and_then(|d| d.chars().next());
        let mut volumes: Vec<StorageVolume> = buffer
            .split(|&c| c == 0)
            .filter(|r| !r.is_empty())
            .map(|r| drive(&String::from_utf16_lossy(r), system))
            .collect();
        // SAFETY: as it was.
        let _ = unsafe { SetThreadErrorMode(old, None) };
        volumes.sort_by(|a, b| (!a.is_primary, &a.directory).cmp(&(!b.is_primary, &b.directory)));
        volumes
    }

    static WATCHES: Mutex<Vec<(u64, VolumesChanged)>> = Mutex::new(Vec::new());
    static NEXT: AtomicU64 = AtomicU64::new(1);

    /// A volume arrived or was removed (the platform's hidden window's `WM_DEVICECHANGE`): the watches told.
    fn device_changed() {
        let watches: Vec<VolumesChanged> =
            WATCHES.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(_, w)| w.clone()).collect();
        for w in watches {
            w();
        }
    }

    struct Watch(u64);

    impl VolumeWatch for Watch {}

    impl Drop for Watch {
        fn drop(&mut self) {
            WATCHES.lock().unwrap_or_else(|e| e.into_inner()).retain(|(id, _)| *id != self.0);
        }
    }

    struct WindowsVolumes;

    impl PlatformStorageVolumes for WindowsVolumes {
        fn volumes(&self) -> Vec<StorageVolume> {
            read_volumes()
        }

        fn watch(&self, changed: VolumesChanged) -> Option<Box<dyn VolumeWatch>> {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            WATCHES.lock().unwrap_or_else(|e| e.into_inner()).push((id, changed));
            Some(Box::new(Watch(id)))
        }

        fn supports(&self, action: StorageVolumeAction) -> bool {
            matches!(action, StorageVolumeAction::Unmount | StorageVolumeAction::Eject)
        }

        fn unmount(&self, volume: &StorageVolume) -> Result<(), StorageVolumeError> {
            if !volume.is_mounted() {
                return Ok(());
            }
            if !volume.can(StorageVolumeAction::Unmount) {
                return Err(StorageVolumeError::NotSupported("Windows unmounts only removable drives".into()));
            }
            unmount_drive(letter_of(volume)?)
        }

        fn eject(&self, volume: &StorageVolume) -> Result<(), StorageVolumeError> {
            let letter = letter_of(volume)?;
            match volume.kind {
                // (a disc's tray)
                crate::StorageVolumeKind::Optical => unmount_drive(letter),
                _ if volume.can(StorageVolumeAction::Eject) => eject_drive(letter),
                _ => Err(StorageVolumeError::NotSupported("Windows ejects only removable drives".into())),
            }
        }
    }

    /// The platform's hidden window's `WM_DEVICECHANGE`: a volume arrived or went — a USB drive, a disc, a mapped
    /// share (other hooks and the platform hear it too).
    fn message(_: isize, message: u32, wparam: usize, _: isize) -> Option<isize> {
        const WM_DEVICECHANGE: u32 = 0x0219;
        const DBT_DEVICEARRIVAL: usize = 0x8000;
        const DBT_DEVICEREMOVECOMPLETE: usize = 0x8004;
        if message == WM_DEVICECHANGE && (wparam == DBT_DEVICEARRIVAL || wparam == DBT_DEVICEREMOVECOMPLETE) {
            device_changed();
        }
        None
    }

    /// The logical drives as the process's storage volumes, their changes heard on the platform's hidden window (set
    /// as the platform starts).
    pub fn install() {
        kompoz_platform_sys::windows::helper::on_message(message);
        crate::set_storage_volumes_backend(Some(Arc::new(WindowsVolumes)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drive_s_type_and_bus_say_what_it_is() {
        assert_eq!(kind_of(DRIVE_FIXED, Some(0x11)), (StorageVolumeKind::Internal, false));
        assert_eq!(kind_of(DRIVE_FIXED, Some(BUS_USB)), (StorageVolumeKind::Usb, true));
        assert_eq!(kind_of(DRIVE_REMOVABLE, Some(BUS_SD)), (StorageVolumeKind::SdCard, true));
        assert_eq!(kind_of(DRIVE_REMOVABLE, None), (StorageVolumeKind::Usb, true));
        assert_eq!(kind_of(DRIVE_REMOTE, None), (StorageVolumeKind::Network, false));
        assert_eq!(kind_of(DRIVE_CDROM, None), (StorageVolumeKind::Optical, true));
        assert_eq!(description_of("", StorageVolumeKind::Internal), "Local Disk");
        assert_eq!(description_of("Yedek", StorageVolumeKind::Usb), "Yedek");
    }

    #[test]
    fn what_can_be_done_to_a_drive() {
        use StorageVolumeAction::*;
        assert_eq!(actions_of(StorageVolumeKind::Usb, true, true, false), [Unmount, Eject]);
        assert_eq!(actions_of(StorageVolumeKind::SdCard, true, false, false), [Eject]);
        assert_eq!(actions_of(StorageVolumeKind::Optical, true, false, false), [Eject]);
        assert!(actions_of(StorageVolumeKind::Internal, false, true, false).is_empty());
        assert!(actions_of(StorageVolumeKind::Network, false, true, false).is_empty());
        assert!(actions_of(StorageVolumeKind::Usb, true, true, true).is_empty());
        assert_eq!(veto_error(VETO_OUTSTANDING_OPEN, ""), StorageVolumeError::Busy(vec![]));
        let app = veto_error(VETO_WINDOWS_APP, "C:\\Program Files\\Player\\player.exe");
        assert!(matches!(&app, StorageVolumeError::Busy(p) if p[0].name == "player.exe"), "{app:?}");
        assert!(matches!(veto_error(VETO_INSUFFICIENT_RIGHTS, "x"), StorageVolumeError::NotAuthorized(_)));
        assert_eq!(veto_error(VETO_ALREADY_REMOVED, ""), StorageVolumeError::NotFound);
    }
}
