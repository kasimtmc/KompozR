//! (stage 21) What macOS's answers mean for the volumes' actions: what can be done to a volume, which unmounted
//! disks DiskArbitration has are offered, and the errors of its mounts and of NSFileManager's unmounts. Plain Rust,
//! tested on every host (the calls themselves are macos.rs's).

use crate::{StorageVolumeAction, StorageVolumeError, StorageVolumeKind, StorageVolumeProcess};

/// What can be done to a mounted volume: nothing to the startup volume; a share, a removable or external one
/// unmounted and ejected (the Finder's eject); another internal one (a second APFS volume) unmounted.
pub(crate) fn actions_of(root: bool, local: bool, removable: bool, internal: bool) -> Vec<StorageVolumeAction> {
    use StorageVolumeAction::*;
    match () {
        _ if root => Vec::new(),
        _ if !local || removable || !internal => vec![Unmount, Eject],
        _ => vec![Unmount],
    }
}

/// What DiskArbitration says of a disk.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Disk {
    /// Its BSD name (`disk4s1`).
    pub bsd_name: String,
    /// Where it is mounted (none: it isn't).
    pub path: Option<String>,
    pub name: String,
    /// Its file system (`msdos`, `apfs`, `hfs`, `exfat`, `cd9660`).
    pub kind: String,
    pub uuid: Option<String>,
    pub mountable: bool,
    pub network: bool,
    pub removable: bool,
    pub ejectable: bool,
    pub internal: bool,
    /// Its bus (`USB`, `Secure Digital`, `Thunderbolt`).
    pub protocol: String,
    pub size: u64,
}

/// Whether an unmounted disk is offered to mount: a mountable file system not mounted, not the system's own (the
/// internal disk's other volumes: Recovery, VM, Preboot) nor a share.
pub(crate) fn offered(disk: &Disk) -> bool {
    disk.mountable && disk.path.is_none() && !disk.network && (!disk.internal || disk.removable)
}

/// The kind of an unmounted disk's volume, and whether it can be taken out.
pub(crate) fn kind_of(disk: &Disk) -> (StorageVolumeKind, bool) {
    let removable = disk.removable || disk.ejectable || !disk.internal;
    let kind = match () {
        _ if disk.kind == "cd9660" || disk.kind == "udf" => StorageVolumeKind::Optical,
        _ if disk.protocol == "Secure Digital" || disk.removable && disk.internal => StorageVolumeKind::SdCard,
        _ if disk.protocol == "USB" => StorageVolumeKind::Usb,
        _ if removable => StorageVolumeKind::Other,
        _ => StorageVolumeKind::Internal,
    };
    (kind, removable)
}

/// DiskArbitration's statuses (`kDAReturn…`).
pub(crate) const DA_BUSY: u32 = 0xF8DA_0002;
pub(crate) const DA_NOT_FOUND: u32 = 0xF8DA_0006;
pub(crate) const DA_NOT_MOUNTED: u32 = 0xF8DA_0007;
pub(crate) const DA_NOT_PERMITTED: u32 = 0xF8DA_0008;
pub(crate) const DA_NOT_PRIVILEGED: u32 = 0xF8DA_0009;
pub(crate) const DA_UNSUPPORTED: u32 = 0xF8DA_000C;

/// What a dissenter of a DiskArbitration action means (`text` its status string, empty where it has none).
pub(crate) fn dissenter_error(status: u32, text: &str) -> StorageVolumeError {
    match status {
        DA_BUSY => StorageVolumeError::Busy(Vec::new()),
        DA_NOT_PERMITTED | DA_NOT_PRIVILEGED => StorageVolumeError::NotAuthorized(text.to_string()),
        DA_UNSUPPORTED => StorageVolumeError::NotSupported(text.to_string()),
        DA_NOT_FOUND => StorageVolumeError::NotFound,
        _ if text.is_empty() => StorageVolumeError::Failed(format!("DiskArbitration: 0x{status:08X}")),
        _ => StorageVolumeError::Failed(format!("{text} (0x{status:08X})")),
    }
}

/// Foundation's error codes an unmount answers with.
pub(crate) const COCOA_DOMAIN: &str = "NSCocoaErrorDomain";
pub(crate) const POSIX_DOMAIN: &str = "NSPOSIXErrorDomain";
pub(crate) const NO_SUCH_FILE: isize = 4;
pub(crate) const USER_CANCELLED: isize = 3072;
pub(crate) const WRITE_NO_PERMISSION: isize = 513;
/// `EBUSY`.
pub(crate) const BUSY: isize = 16;

/// What NSFileManager's unmount error means: `dissenter` the process macOS names as keeping it busy (its pid and
/// name), `domain` and `code` the error's (or its underlying error's, where that is POSIX's).
pub(crate) fn unmount_error(
    dissenter: Option<(u32, String)>,
    domain: &str,
    code: isize,
    description: &str,
) -> StorageVolumeError {
    if let Some((pid, name)) = dissenter {
        return StorageVolumeError::Busy(vec![StorageVolumeProcess { pid, name, command_line: String::new() }]);
    }
    match (domain, code) {
        (POSIX_DOMAIN, BUSY) => StorageVolumeError::Busy(Vec::new()),
        (COCOA_DOMAIN, NO_SUCH_FILE) => StorageVolumeError::NotFound,
        (COCOA_DOMAIN, USER_CANCELLED) => StorageVolumeError::Cancelled,
        (COCOA_DOMAIN, WRITE_NO_PERMISSION) => StorageVolumeError::NotAuthorized(description.to_string()),
        _ => StorageVolumeError::Failed(description.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_macos_says_is_told() {
        use StorageVolumeAction::*;
        assert!(actions_of(true, true, false, true).is_empty());
        assert_eq!(actions_of(false, true, true, false), [Unmount, Eject]);
        assert_eq!(actions_of(false, false, false, false), [Unmount, Eject]);
        assert_eq!(actions_of(false, true, false, true), [Unmount]);
        let stick = Disk {
            bsd_name: "disk4s1".into(),
            kind: "msdos".into(),
            mountable: true,
            removable: true,
            protocol: "USB".into(),
            ..Default::default()
        };
        assert!(offered(&stick));
        assert_eq!(kind_of(&stick), (StorageVolumeKind::Usb, true));
        let recovery = Disk { internal: true, removable: false, protocol: "PCI-Express".into(), ..stick.clone() };
        assert!(!offered(&recovery));
        assert!(!offered(&Disk { path: Some("/Volumes/STICK".into()), ..stick.clone() }));
        let card = Disk { internal: true, protocol: "Secure Digital".into(), ..stick.clone() };
        assert_eq!((offered(&card), kind_of(&card)), (true, (StorageVolumeKind::SdCard, true)));
        assert_eq!(dissenter_error(DA_BUSY, ""), StorageVolumeError::Busy(vec![]));
        assert_eq!(dissenter_error(DA_NOT_PRIVILEGED, "no"), StorageVolumeError::NotAuthorized("no".into()));
        assert_eq!(dissenter_error(1, ""), StorageVolumeError::Failed("DiskArbitration: 0x00000001".into()));
        let busy = unmount_error(Some((42, "Preview".into())), COCOA_DOMAIN, 0, "in use");
        assert!(matches!(&busy, StorageVolumeError::Busy(p) if p[0].pid == 42 && p[0].name == "Preview"));
        assert_eq!(unmount_error(None, POSIX_DOMAIN, BUSY, ""), StorageVolumeError::Busy(vec![]));
        assert_eq!(unmount_error(None, COCOA_DOMAIN, USER_CANCELLED, ""), StorageVolumeError::Cancelled);
        assert_eq!(unmount_error(None, COCOA_DOMAIN, 1, "odd"), StorageVolumeError::Failed("odd".into()));
    }
}
