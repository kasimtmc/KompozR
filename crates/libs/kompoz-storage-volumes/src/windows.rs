//! (stage 19) The storage volumes on Windows: the logical drives (`GetLogicalDriveStringsW`), each one's label, serial,
//! file system and flags (`GetVolumeInformationW`), its volume GUID path (`GetVolumeNameForVolumeMountPointW`), its
//! kind (`GetDriveTypeW`; a fixed drive on a USB or SD bus, as `IOCTL_STORAGE_QUERY_PROPERTY` says, is removable), its
//! sizes (`GetDiskFreeSpaceExW`); the system drive is the primary one. Changes come as `WM_DEVICECHANGE` broadcasts to
//! the platform's hidden window (a volume arriving or removed: `DBT_DEVICEARRIVAL`, `DBT_DEVICEREMOVECOMPLETE`), heard
//! through the core's hook on its messages (`kompoz_platform::backend::windows::on_message`) and told to the watches.
//! An empty card reader or disc drive is listed unmounted (its medium is missing).
//!
//! What a drive's type means is plain Rust (tested on every host where this module is built); the rest is Win32's.

#![allow(unsafe_code)]

use crate::StorageVolumeKind;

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
    use super::{description_of, kind_of};
    use crate::{PlatformStorageVolumes, StorageVolume, StorageVolumeState, VolumeWatch, VolumesChanged};
    use ::windows::Win32::Foundation::CloseHandle;
    use ::windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDiskFreeSpaceExW, GetDriveTypeW,
        GetLogicalDriveStringsW, GetVolumeInformationW, GetVolumeNameForVolumeMountPointW, OPEN_EXISTING,
    };
    use ::windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode, THREAD_ERROR_MODE};
    use ::windows::Win32::System::IO::DeviceIoControl;
    use ::windows::core::PCWSTR;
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
        StorageVolume {
            id: uuid.clone().unwrap_or_else(|| root.to_string()),
            uuid: uuid.or_else(|| mounted.then(|| format!("{:04X}-{:04X}", serial >> 16, serial & 0xFFFF))),
            description,
            directory: Some(root.to_string()),
            is_primary: system.is_some_and(|s| s.eq_ignore_ascii_case(&letter)),
            is_removable: removable,
            is_emulated: false,
            state,
            kind,
            file_system: narrow(&fs),
            total_bytes: total.min(i64::MAX as u64) as i64,
            free_bytes: free.min(i64::MAX as u64) as i64,
            actions: Vec::new(),
        }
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
}
